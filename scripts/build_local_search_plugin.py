#!/usr/bin/env python3
"""Build the Local Search market plugin: Vue bundle + Everything sidecar + ZIP."""

from __future__ import annotations

import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC = ROOT / "plugin-sdk" / "market" / "packages" / "local-search-src"
DIST = SRC / "dist"
SIDECAR = SRC / "native" / "local-search-sidecar"
NATIVE = SRC / "native"
PACKAGES = ROOT / "plugin-sdk" / "market" / "packages"
INDEX = ROOT / "plugin-sdk" / "market" / "index.json"
BACKUPS = ROOT / "_archive" / "market-backups"


def backup_stale_archive(path: pathlib.Path) -> None:
    BACKUPS.mkdir(parents=True, exist_ok=True)
    destination = BACKUPS / path.name
    source_hash = hashlib.sha256(path.read_bytes()).hexdigest()
    if destination.exists():
        destination_hash = hashlib.sha256(destination.read_bytes()).hexdigest()
        if destination_hash != source_hash:
            raise RuntimeError(
                f"refusing to overwrite different backup: {destination}"
            )
        path.unlink()
        print(f"kept existing identical backup {destination}")
        return
    shutil.move(str(path), str(destination))
    print(f"backed up stale archive to {destination}")


def write_utf8_lf(path: pathlib.Path, content: str) -> None:
    with path.open("w", encoding="utf-8", newline="\n") as handle:
        handle.write(content)


def run(cmd: list[str]) -> None:
    print("+", " ".join(cmd))
    subprocess.run(cmd, cwd=ROOT, check=True)


def relative_entry(value: object, label: str) -> str:
    if not isinstance(value, str) or not value.strip():
        raise RuntimeError(f"{label} 必须是非空相对路径")
    entry = value.strip()
    path = pathlib.PurePosixPath(entry)
    if "\\" in entry or path.is_absolute() or ".." in path.parts:
        raise RuntimeError(f"{label} 必须是插件目录内的 POSIX 相对路径：{entry}")
    return entry


def validate_manifest_contract(manifest: dict) -> tuple[str, bool]:
    entry = relative_entry(manifest.get("entry", "index.html"), "entry")
    provider = manifest.get("launcherProvider")
    if not isinstance(provider, dict) or provider.get("native") is not True:
        raise RuntimeError("plugin.json 必须声明 launcherProvider: { \"native\": true }")

    native = manifest.get("native")
    if not isinstance(native, dict) or native.get("keepAlive") is not True:
        raise RuntimeError("plugin.json 必须声明 native.keepAlive: true")

    permissions = manifest.get("permissions")
    if (
        not isinstance(permissions, list)
        or "launcher:provide" not in permissions
        or "native" not in permissions
    ):
        raise RuntimeError("插件级 permissions 必须声明 native 与 launcher:provide")
    features = manifest.get("features")
    if not isinstance(features, list) or not any(
        isinstance(feature, dict)
        and isinstance(feature.get("permissions"), list)
        and "launcher:provide" in feature["permissions"]
        for feature in features
    ):
        raise RuntimeError("至少一个 Feature 必须声明 launcher:provide")
    return entry, True


def verify_archive(
    archive: pathlib.Path,
    published: dict,
    plugin_entry: str,
) -> None:
    native = published.get("native")
    native_command = native.get("command") if isinstance(native, dict) else None
    native_command = relative_entry(native_command, "native.command")
    required = {
        "plugin.json",
        plugin_entry,
        native_command,
        "native/Everything64.dll",
        "native/Everything-License.txt",
    }

    with zipfile.ZipFile(archive) as zf:
        names = zf.namelist()
        if len(names) != len(set(names)):
            raise RuntimeError("ZIP 内存在重复路径")
        for name in names:
            relative_entry(name, "ZIP 条目")
        missing = sorted(required.difference(names))
        if missing:
            raise RuntimeError("ZIP 缺少必需文件：" + "、".join(missing))
        if not any(name.startswith("assets/") and name.endswith((".js", ".css")) for name in names):
            raise RuntimeError("ZIP 缺少 Vite 构建后的 assets 文件")

        archived_manifest = json.loads(zf.read("plugin.json").decode("utf-8"))
        if archived_manifest.get("version") != published.get("version"):
            raise RuntimeError("ZIP 内 plugin.json 版本与构建清单不一致")
        if archived_manifest.get("launcherProvider") != {"native": True}:
            raise RuntimeError("ZIP 内 launcherProvider 配置不正确")
        if archived_manifest.get("native", {}).get("keepAlive") is not True:
            raise RuntimeError("ZIP 内 native.keepAlive 未开启")


def main() -> int:
    manifest = json.loads((SRC / "plugin.json").read_text(encoding="utf-8"))
    plugin_entry, _ = validate_manifest_contract(manifest)
    version = manifest["version"]
    run(
        [
            "cargo",
            "build",
            "--release",
            "--offline",
            "--manifest-path",
            str(SIDECAR / "Cargo.toml"),
        ]
    )
    run(
        [
            "node",
            str(ROOT / "node_modules" / "vite" / "bin" / "vite.js"),
            "build",
            "--config",
            str(SRC / "vite.config.ts"),
        ]
    )

    shutil.copy2(SRC / "plugin.json", DIST / "plugin.json")
    published = json.loads((DIST / "plugin.json").read_text(encoding="utf-8"))
    published.pop("$schema", None)
    write_utf8_lf(
        DIST / "plugin.json",
        json.dumps(published, ensure_ascii=False, indent=2) + "\n",
    )

    native_dir = DIST / "native"
    native_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy2(
        SIDECAR / "target" / "release" / "local-search-sidecar.exe",
        native_dir / "local-search-sidecar.exe",
    )
    shutil.copy2(NATIVE / "Everything64.dll", native_dir / "Everything64.dll")
    shutil.copy2(NATIVE / "Everything-License.txt", native_dir / "Everything-License.txt")

    archive = PACKAGES / f"local-search-{version}.zip"
    if archive.exists():
        archive.unlink()
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for path in sorted(DIST.rglob("*")):
            if path.is_file():
                zf.write(path, path.relative_to(DIST).as_posix())

    verify_archive(archive, published, plugin_entry)

    for stale in PACKAGES.glob(f"{published['id']}-*.zip"):
        if stale != archive:
            backup_stale_archive(stale)

    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    index = json.loads(INDEX.read_text(encoding="utf-8"))
    entry = {
        "id": published["id"],
        "name": published["name"],
        "version": version,
        "description": published["description"],
        "author": "Kitova",
        "download": f"packages/{archive.name}",
        "sha256": digest,
    }
    plugins = [item for item in index.get("plugins", []) if item.get("id") != published["id"]]
    plugins.append(entry)
    index["plugins"] = plugins
    write_utf8_lf(INDEX, json.dumps(index, ensure_ascii=False, indent=2) + "\n")

    print(f"built {archive} ({archive.stat().st_size} bytes)")
    print(f"verified {archive.name}: manifest, assets and native files")
    print(f"sha256 {digest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
