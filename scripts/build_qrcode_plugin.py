#!/usr/bin/env python3
"""Build the qrcode market plugin: Vue bundle + native sidecar + zip + market index."""

from __future__ import annotations

import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC = ROOT / "plugin-sdk" / "market" / "packages" / "qrcode-src"
DIST = SRC / "dist"
SIDECAR = SRC / "native" / "qr-sidecar"
PACKAGES = ROOT / "plugin-sdk" / "market" / "packages"
INDEX = ROOT / "plugin-sdk" / "market" / "index.json"


def run(cmd: list[str]) -> None:
    print("+", " ".join(cmd))
    subprocess.run(cmd, cwd=ROOT, check=True)


def main() -> int:
    manifest = json.loads((SRC / "plugin.json").read_text(encoding="utf-8"))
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

    dist = DIST
    dist.mkdir(parents=True, exist_ok=True)
    shutil.copy2(SRC / "plugin.json", dist / "plugin.json")
    # `$schema` 只服务于源码编辑器的补全；打包后的目录里没有 schema 文件，
    # 留着会让插件的清单校验看到一条无效路径。发布包去掉它。
    manifest = json.loads((dist / "plugin.json").read_text(encoding="utf-8"))
    manifest.pop("$schema", None)
    (dist / "plugin.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    native_dir = dist / "native"
    native_dir.mkdir(exist_ok=True)
    shutil.copy2(SIDECAR / "target" / "release" / "qr-sidecar.exe", native_dir / "qr-sidecar.exe")

    archive = PACKAGES / f"qrcode-{version}.zip"
    if archive.exists():
        archive.unlink()
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for path in sorted(dist.rglob("*")):
            if path.is_file():
                zf.write(path, path.relative_to(dist).as_posix())

    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    index = json.loads(INDEX.read_text(encoding="utf-8"))
    entry = {
        "id": "qrcode",
        "name": "二维码",
        "version": version,
        "description": "离线生成、识别二维码，支持 PNG / SVG、历史与样式（原生 sidecar）",
        "author": "Kitova",
        "download": f"packages/{archive.name}",
        "sha256": digest,
    }
    plugins = [p for p in index.get("plugins", []) if p.get("id") != "qrcode"]
    plugins.append(entry)
    index["plugins"] = plugins
    INDEX.write_text(json.dumps(index, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

    print(f"built {archive} ({archive.stat().st_size} bytes)")
    print(f"sha256 {digest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
