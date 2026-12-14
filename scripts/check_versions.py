#!/usr/bin/env python3
"""版本一致性检查：应用三处版本、插件清单与界面版本、市场索引与产物哈希。

版本号是发布产物的身份。清单、界面、市场索引与 ZIP 内容必须保持一致，
否则编译器与普通单元测试都无法发现产物分叉。

判定规则：
    ① package.json、src-tauri/tauri.conf.json、src-tauri/Cargo.toml
       三处应用版本必须一致（tauri.conf.json 允许缺省，视为由 Tauri 派生）
    ② 插件 plugin.json 的 version 必须等于其前端 APP_VERSION 常量
       （插件没有该常量则跳过 —— 不是每个插件都在界面上显示版本）
    ③ index.json 每条记录：download 文件必须存在、sha256 与实际文件相符、
       文件名含其版本号，且与同目录 *-src/plugin.json 的 version 一致
       （最后一条专治「改了清单没重新打包」）

用法：
    python scripts/check_versions.py                    # 全部检查
    python scripts/check_versions.py --scope host       # 只查主程序版本
    python scripts/check_versions.py --scope plugins    # 插件清单 / 市场 / 兼容性

"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from market_artifact import check_artifact, version_triplet  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
MARKET = ROOT / "plugin-sdk" / "market"
PACKAGES = MARKET / "packages"
INDEX = MARKET / "index.json"

# 前端里形如 const APP_VERSION = "0.4.2";
APP_VERSION_RE = re.compile(r"""APP_VERSION\s*=\s*["']([^"']+)["']""")
# Cargo.toml 的 [package] 段里形如 version = "0.1.0"
CARGO_VERSION_RE = re.compile(r'version\s*=\s*"([^"]+)"')


def read_json(path: Path) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def cargo_package_version(path: Path) -> str | None:
    """只取 [package] 段的 version —— 依赖的版本号也长这样，全文正则必然误抓。"""
    in_package = False
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line.startswith("["):
            in_package = line == "[package]"
            continue
        if in_package:
            m = CARGO_VERSION_RE.search(line)
            if m:
                return m.group(1)
    return None


def check_app_versions() -> tuple[bool, str]:
    """① 三处应用版本一致。"""
    sources: list[tuple[str, str | None]] = [
        ("package.json", read_json(ROOT / "package.json").get("version")),
        (
            "src-tauri/tauri.conf.json",
            read_json(ROOT / "src-tauri" / "tauri.conf.json").get("version"),
        ),
        (
            "src-tauri/Cargo.toml",
            cargo_package_version(ROOT / "src-tauri" / "Cargo.toml"),
        ),
    ]
    declared = [(name, value) for name, value in sources if value]
    if not declared:
        return False, "一处版本号都没读到"
    values = sorted({value for _, value in declared})
    if len(values) > 1:
        return False, "不一致：" + "，".join(f"{n}={v}" for n, v in declared)
    detail = f"{values[0]}（{len(declared)} 处）"
    skipped = [name for name, value in sources if not value]
    if skipped:
        detail += "；未声明：" + "、".join(skipped)
    return True, detail


def check_plugin_versions() -> tuple[bool, str]:
    """② 插件清单版本与前端 APP_VERSION 一致。"""
    problems: list[str] = []
    checked = 0
    for src in sorted(PACKAGES.glob("*-src")):
        manifest_path = src / "plugin.json"
        if not manifest_path.exists():
            continue
        manifest = read_json(manifest_path)
        plugin_id = manifest.get("id", src.name)
        version = manifest.get("version")
        for js in sorted((src / "js").rglob("*.js")):
            for m in APP_VERSION_RE.finditer(js.read_text(encoding="utf-8")):
                checked += 1
                if m.group(1) != version:
                    rel = js.relative_to(src).as_posix()
                    problems.append(
                        f"{plugin_id}：plugin.json={version} 但 {rel} 里 APP_VERSION={m.group(1)}"
                    )
    if problems:
        return False, "；".join(problems)
    if not checked:
        return True, "无插件声明 APP_VERSION（跳过）"
    return True, f"{checked} 处 APP_VERSION 与清单一致"


def check_market() -> tuple[bool, str]:
    """③ 索引与产物一致：文件存在、哈希相符、版本号对齐。"""
    if not INDEX.exists():
        return False, f"缺少 {INDEX.relative_to(ROOT).as_posix()}"
    index = read_json(INDEX)
    entries = index.get("plugins") or []
    if not entries:
        return False, "索引里没有任何插件"
    problems: list[str] = []
    referenced: set[str] = set()
    for entry in entries:
        plugin_id = entry.get("id", "?")
        version = entry.get("version")
        download = entry.get("download") or ""
        if not download:
            problems.append(f"{plugin_id}：缺少 download 字段")
            continue
        path = MARKET / download
        referenced.add(path.name)
        if not path.exists():
            problems.append(f"{plugin_id}：{download} 不存在（先跑 scripts/make_demo_market.py）")
            continue
        actual = hashlib.sha256(path.read_bytes()).hexdigest()
        declared_sha = str(entry.get("sha256") or "")
        if actual != declared_sha:
            problems.append(
                f"{plugin_id}：sha256 不符（索引 {declared_sha[:16]}… / 实际 {actual[:16]}…）"
            )
        if version and str(version) not in path.name:
            problems.append(f"{plugin_id}：{path.name} 的文件名不含版本 {version}")
        manifest_path = PACKAGES / f"{plugin_id}-src" / "plugin.json"
        if manifest_path.exists():
            manifest_version = read_json(manifest_path).get("version")
            if manifest_version != version:
                problems.append(
                    f"{plugin_id}：清单 version={manifest_version} 但索引 version={version}"
                    "（改了清单没重新打包）"
                )
    orphans = sorted(p.name for p in PACKAGES.glob("*.zip") if p.name not in referenced)
    if orphans:
        problems.append("存在未引用包：" + "、".join(orphans))
    if problems:
        return False, "；".join(problems)
    return True, f"{len(entries)} 个插件包齐备且哈希相符"


HOST_API_RE = re.compile(r"pub const PLUGIN_API_VERSION:\s*u32\s*=\s*(\d+)\s*;")


def host_api_version() -> int:
    source = (ROOT / "src-tauri" / "src" / "core" / "plugin.rs").read_text(encoding="utf-8")
    match = HOST_API_RE.search(source)
    if not match:
        raise RuntimeError("无法从 core/plugin.rs 读取 PLUGIN_API_VERSION")
    return int(match.group(1))


def check_plugin_compat() -> tuple[bool, str]:
    """④ 市场插件的 apiVersion / minHostVersion 必须能被当前宿主接受。"""
    index = read_json(INDEX)
    entries = index.get("plugins") or []
    host_version = str(read_json(ROOT / "package.json").get("version") or "")
    host_triplet = version_triplet(host_version)
    if host_triplet is None:
        return False, f"宿主版本 '{host_version}' 无法解析"
    api_version = host_api_version()
    problems: list[str] = []
    for entry in entries:
        plugin_id = entry.get("id", "?")
        manifest_path = PACKAGES / f"{plugin_id}-src" / "plugin.json"
        if not manifest_path.exists():
            problems.append(f"{plugin_id}：缺少源码清单 {manifest_path.relative_to(ROOT).as_posix()}")
            continue
        manifest = read_json(manifest_path)
        declared_api = manifest.get("apiVersion", 1)
        if not isinstance(declared_api, int) or declared_api < 1:
            problems.append(f"{plugin_id}：apiVersion '{declared_api}' 无效")
        elif declared_api > api_version:
            problems.append(
                f"{plugin_id}：要求 API v{declared_api}，宿主只支持到 v{api_version}"
            )
        min_host = manifest.get("minHostVersion")
        if min_host is not None:
            required = version_triplet(str(min_host))
            if required is None:
                problems.append(f"{plugin_id}：minHostVersion '{min_host}' 不是合法的 x.y.z")
            elif host_triplet < required:
                problems.append(
                    f"{plugin_id}：要求宿主 >= {min_host}，当前为 {host_version}"
                )
    if problems:
        return False, "；".join(problems)
    return True, f"{len(entries)} 个插件兼容宿主 {host_version} / API v{api_version}"


def check_market_artifact() -> tuple[bool, str]:
    """⑤ 市场产物锁定：index、宿主版本与插件源码摘要必须与 artifact.json 一致。"""
    version = str(read_json(ROOT / "package.json").get("version") or "")
    problems = check_artifact(MARKET, version)
    if problems:
        return False, "；".join(problems)
    return True, f"artifact.json 已锁定 {len(read_json(INDEX).get('plugins') or [])} 个插件（宿主 {version}）"


def main() -> int:
    # Windows 控制台默认代码页是 GBK，打印 ✓ / ✗ 会 UnicodeEncodeError：
    # 检查全部通过，却因为最后一行 print 崩掉 ⇒ 门禁假红。
    # 只放宽错误处理、不改编码：UTF-8 终端里 ✓ 照常显示，GBK 终端里退化成 "?"。
    try:
        sys.stdout.reconfigure(errors="replace")
    except (AttributeError, OSError):
        pass

    parser = argparse.ArgumentParser(description="Kitova 版本与市场一致性检查")
    parser.add_argument(
        "--scope",
        choices=("all", "host", "plugins"),
        default="all",
        help="host 只查主程序版本；plugins 查插件清单、市场产物与兼容性",
    )
    args = parser.parse_args()

    results = []
    if args.scope in ("all", "host"):
        results.append(("① 应用三处版本一致", check_app_versions()))
    if args.scope in ("all", "plugins"):
        results.extend(
            [
                ("② 插件清单与 APP_VERSION 一致", check_plugin_versions()),
                ("③ 市场索引与产物一致", check_market()),
                ("④ 插件兼容当前宿主", check_plugin_compat()),
            ]
        )
    results.append(("⑤ 市场产物锁定一致", check_market_artifact()))
    failed = False
    for title, (ok, detail) in results:
        print(f"{'✓' if ok else '✗'} {title}：{detail}")
        failed = failed or not ok
    print()
    if failed:
        print("版本一致性检查未通过")
        return 1
    print("版本一致性检查通过")
    return 0


if __name__ == "__main__":
    sys.exit(main())
