"""同步示例市场：
1. 以 index.json 为准；优先复用构建脚本生成的预构建 ZIP，缺失时才从源码打包
2. 校验 ZIP 内 plugin.json 的 id / version，并重算 SHA-256
3. 清理 packages 下所有未引用 ZIP，并把清单与实际引用的包复制到宿主默认市场目录

默认复用预构建包，避免原生插件 ZIP 丢失 sidecar exe。
需要从源码强制重打包时传 --rebuild。
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from market_artifact import normalize_zip  # noqa: E402

ROOT = Path(__file__).resolve().parent.parent
MARKET = ROOT / "plugin-sdk" / "market"
PACKAGES = MARKET / "packages"
DEST = Path.home() / "AppData" / "Roaming" / "app.kitova.desktop" / "market"
EXCLUDE_DIRS = {"target", "node_modules", "__tests__"}


def zip_plugin_dir(src: Path, zip_path: Path) -> None:
    with zipfile.ZipFile(zip_path, "w", zipfile.ZIP_DEFLATED) as zf:
        for file in sorted(src.rglob("*")):
            if file.is_dir():
                continue
            if EXCLUDE_DIRS & set(file.relative_to(src).parts):
                continue
            zf.write(file, file.relative_to(src))


def validate_prebuilt(zip_path: Path, plugin_id: str, version: str) -> None:
    with zipfile.ZipFile(zip_path) as zf:
        names = [name for name in zf.namelist() if name.endswith("plugin.json")]
        root_manifest = "plugin.json" if "plugin.json" in names else (names[0] if names else "")
        if not root_manifest:
            raise SystemExit(f"预构建包 {zip_path.name} 缺少 plugin.json")
        manifest = json.loads(zf.read(root_manifest).decode("utf-8"))
    if manifest.get("id") != plugin_id:
        raise SystemExit(
            f"预构建包 {zip_path.name} 的 id '{manifest.get('id')}' 与市场条目 '{plugin_id}' 不一致"
        )
    if manifest.get("version") != version:
        raise SystemExit(
            f"预构建包 {zip_path.name} 的 version '{manifest.get('version')}' 与市场条目 '{version}' 不一致"
        )


def main() -> None:
    try:
        sys.stdout.reconfigure(errors="replace")
    except (AttributeError, OSError):
        pass

    parser = argparse.ArgumentParser()
    parser.add_argument("--rebuild", action="store_true", help="忽略预构建 ZIP，从源码重新打包")
    args = parser.parse_args()

    index_path = MARKET / "index.json"
    index = json.loads(index_path.read_text(encoding="utf-8"))
    entries = []
    referenced: set[str] = set()
    for current in index.get("plugins", []):
        pid = current["id"]
        src = PACKAGES / f"{pid}-src"
        if not src.is_dir():
            raise SystemExit(f"市场条目 {pid} 缺少源码目录：{src}")

        manifest = json.loads((src / "plugin.json").read_text(encoding="utf-8"))
        version = manifest["version"]
        if manifest["id"] != pid:
            raise SystemExit(f"{src} 的清单 id '{manifest['id']}' 与市场条目 '{pid}' 不一致")
        if version != current["version"]:
            raise SystemExit(
                f"市场条目 {pid} 版本 {current['version']} 与源码版本 {version} 不一致"
            )

        zip_path = PACKAGES / f"{pid}-{version}.zip"
        if args.rebuild or not zip_path.is_file():
            zip_plugin_dir(src, zip_path)
            action = "重新打包"
        else:
            action = "复用预构建包"
        validate_prebuilt(zip_path, pid, version)
        normalize_zip(zip_path)

        sha = hashlib.sha256(zip_path.read_bytes()).hexdigest()
        size_kb = zip_path.stat().st_size / 1024
        print(f"{action} {pid}: {zip_path.name} ({size_kb:.0f} KB) sha256={sha[:16]}…")

        entry = dict(current)
        entry["download"] = f"packages/{zip_path.name}"
        entry["sha256"] = sha
        referenced.add(zip_path.name)
        entries.append(entry)

    for zip_path in PACKAGES.glob("*.zip"):
        if zip_path.name not in referenced:
            zip_path.unlink()
            print(f"清理未引用包: {zip_path.name}")

    index["plugins"] = entries
    index_path.write_text(
        json.dumps(index, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    print(f"index.json：共 {len(entries)} 个插件")

    dest_packages = DEST / "packages"
    dest_packages.mkdir(parents=True, exist_ok=True)
    shutil.copy2(index_path, DEST / "index.json")
    for zip_name in sorted(referenced):
        shutil.copy2(PACKAGES / zip_name, dest_packages / zip_name)
    for stale in dest_packages.glob("*.zip"):
        if stale.name not in referenced:
            stale.unlink()
            print(f"清理默认市场旧包: {stale.name}")
    print("demo market installed at", DEST)


if __name__ == "__main__":
    main()
