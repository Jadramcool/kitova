#!/usr/bin/env python3
"""市场产物锁定：确定性 ZIP、插件源码摘要与 artifact.json。

主程序构建消费的是 `plugin-sdk/market/` 这一份市场产物，而不是任意工作树状态。
`artifact.json` 记录：

- 生成时对应的宿主版本；
- `index.json` 的 SHA-256；
- 每个在架插件的版本与源码摘要（sourceSha256）。

源码摘要用于发现「源码改了但索引 / ZIP 没重建」。它不依赖 ZIP 字节，
因此原生 sidecar 在不同机器上二进制不完全一致也不会误报。
"""

from __future__ import annotations

import hashlib
import io
import json
import os
import re
import zipfile
from pathlib import Path

SCHEMA_VERSION = 1
ARTIFACT_NAME = "artifact.json"

# 不参与源码摘要的目录：构建产物、依赖、测试与视觉验收材料。
SKIP_DIRS = {"target", "node_modules", "dist", ".visual-qa", "__tests__", "tests", "__pycache__"}
SKIP_FILE_NAMES = {"README.md"}
SKIP_FILE_SUFFIXES = (".test.ts", ".test.js")


TRIPLET_RE = re.compile(r"^(\d+)\.(\d+)\.(\d+)$")


def host_version(root: Path) -> str:
    return str(json.loads((root / "package.json").read_text(encoding="utf-8")).get("version") or "")


def version_triplet(value: str) -> tuple[int, int, int] | None:
    """与宿主 `core::plugin::version_triplet` 一致：去掉 -/+ 后缀后要求恰好三段。"""
    core = re.split(r"[-+]", value.strip(), maxsplit=1)[0]
    match = TRIPLET_RE.match(core)
    if not match:
        return None
    return tuple(int(part) for part in match.groups())  # type: ignore[return-value]


def source_digest(src: Path) -> str:
    """对插件源码做稳定摘要：路径排序 + 跳过构建/测试材料 + 文件内容。

    文本文件统一按 LF 计算：Windows 检出 / 编辑器可能把工作树改成 CRLF，
    但 Git 索引与 CI 检出是 LF；不归一化会让同一份源码在不同机器上摘要不同。
    """
    if not src.is_dir():
        raise SystemExit(f"插件源码目录不存在：{src}")
    digest = hashlib.sha256()
    for root, dirs, files in os.walk(src):
        dirs[:] = sorted(name for name in dirs if name not in SKIP_DIRS)
        for name in sorted(files):
            if name in SKIP_FILE_NAMES or name.endswith(SKIP_FILE_SUFFIXES):
                continue
            path = Path(root) / name
            relative = path.relative_to(src).as_posix()
            data = path.read_bytes()
            try:
                text = data.decode("utf-8")
            except UnicodeDecodeError:
                payload = data
            else:
                payload = text.replace("\r\n", "\n").replace("\r", "\n").encode("utf-8")
            digest.update(relative.encode("utf-8"))
            digest.update(b"\0")
            digest.update(payload)
            digest.update(b"\0")
    return digest.hexdigest()


def normalize_zip(path: Path) -> bool:
    """按固定时间戳与文件名排序重写 ZIP；内容不变时返回 False。"""
    with zipfile.ZipFile(path) as source:
        entries = [
            (info.filename, source.read(info.filename))
            for info in source.infolist()
            if not info.is_dir()
        ]
    entries.sort(key=lambda item: item[0])

    buffer = io.BytesIO()
    with zipfile.ZipFile(
        buffer, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9
    ) as target:
        for name, data in entries:
            info = zipfile.ZipInfo(name, date_time=(1980, 1, 1, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            info.create_system = 0
            info.external_attr = 0o100644 << 16
            target.writestr(info, data)

    normalized = buffer.getvalue()
    if path.read_bytes() == normalized:
        return False
    path.write_bytes(normalized)
    return True


def normalize_market_zips(market: Path) -> int:
    index = json.loads((market / "index.json").read_text(encoding="utf-8"))
    changed = 0
    for entry in index.get("plugins") or []:
        archive = market / str(entry.get("download") or "")
        if archive.is_file() and normalize_zip(archive):
            changed += 1
    return changed


def build_artifact(market: Path, version: str) -> dict:
    index_path = market / "index.json"
    index = json.loads(index_path.read_text(encoding="utf-8"))
    plugins = []
    for entry in index.get("plugins") or []:
        plugin_id = entry.get("id", "?")
        src = market / "packages" / f"{plugin_id}-src"
        plugins.append(
            {
                "id": plugin_id,
                "version": entry.get("version"),
                "sourceSha256": source_digest(src),
            }
        )
    return {
        "schemaVersion": SCHEMA_VERSION,
        "hostVersion": version,
        "indexSha256": hashlib.sha256(index_path.read_bytes()).hexdigest(),
        "plugins": plugins,
    }


def write_artifact(market: Path, version: str) -> Path:
    path = market / ARTIFACT_NAME
    artifact = build_artifact(market, version)
    path.write_text(
        json.dumps(artifact, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    return path


def check_artifact(market: Path, version: str) -> list[str]:
    path = market / ARTIFACT_NAME
    if not path.is_file():
        return [f"缺少 {path.name}（先运行 pnpm run build:market）"]
    try:
        artifact = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        return [f"{path.name} 无法解析：{error}"]

    problems: list[str] = []
    if artifact.get("schemaVersion") != SCHEMA_VERSION:
        problems.append(
            f"{path.name} schemaVersion={artifact.get('schemaVersion')}，期望 {SCHEMA_VERSION}"
        )
    locked_version = str(artifact.get("hostVersion") or "")
    locked_triplet = version_triplet(locked_version)
    current_triplet = version_triplet(version)
    if locked_triplet is None or current_triplet is None:
        problems.append(
            f"{path.name} hostVersion='{locked_version}' 或当前宿主 '{version}' 无法解析"
        )
    elif current_triplet < locked_triplet:
        problems.append(
            f"{path.name} 由更新宿主 {locked_version} 生成，当前 {version} 可能不兼容"
        )

    index_path = market / "index.json"
    actual_index = hashlib.sha256(index_path.read_bytes()).hexdigest()
    if artifact.get("indexSha256") != actual_index:
        problems.append(f"{path.name} indexSha256 与当前 index.json 不一致")

    index = json.loads(index_path.read_text(encoding="utf-8"))
    expected = {entry.get("id"): entry for entry in index.get("plugins") or []}
    locked = artifact.get("plugins") or []
    locked_ids = [item.get("id") for item in locked]
    if len(locked_ids) != len(expected) or set(locked_ids) != set(expected):
        problems.append(
            f"{path.name} 插件列表与 index.json 不一致"
            f"（锁定 {len(locked_ids)} 个 / 索引 {len(expected)} 个）"
        )
        return problems

    for item in locked:
        plugin_id = item.get("id")
        entry = expected[plugin_id]
        if item.get("version") != entry.get("version"):
            problems.append(
                f"{plugin_id}：artifact 版本 {item.get('version')} 与索引 {entry.get('version')} 不一致"
            )
        src = market / "packages" / f"{plugin_id}-src"
        if not src.is_dir():
            problems.append(f"{plugin_id}：源码目录不存在，无法校验源码摘要")
            continue
        actual = source_digest(src)
        if item.get("sourceSha256") != actual:
            problems.append(
                f"{plugin_id}：源码已变化但 artifact.json 未重新生成（先运行 pnpm run build:market）"
            )
    return problems
