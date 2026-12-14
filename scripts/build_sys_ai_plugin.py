#!/usr/bin/env python3
"""Build the System & AI Monitor market plugin: Vue UI + native sidecar + ZIP."""

from __future__ import annotations

import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC = ROOT / "plugin-sdk" / "market" / "packages" / "sys-ai-monitor-src"
DIST = SRC / "dist"
SIDECAR = SRC / "native" / "sys-ai-sidecar"
PACKAGES = ROOT / "plugin-sdk" / "market" / "packages"
INDEX = ROOT / "plugin-sdk" / "market" / "index.json"


def run(command: list[str]) -> None:
    print("+", " ".join(command))
    subprocess.run(command, cwd=ROOT, check=True)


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

    published = dict(manifest)
    published.pop(chr(36) + "schema", None)
    (DIST / "plugin.json").write_text(
        json.dumps(published, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline=chr(10),
    )

    mobile_source = SRC / "mobile"
    mobile_destination = DIST / "mobile"
    if mobile_destination.exists():
        shutil.rmtree(mobile_destination)
    shutil.copytree(
        mobile_source,
        mobile_destination,
        ignore=shutil.ignore_patterns("tmp*", ".tmp*", "*.bdic"),
    )

    native_dir = DIST / "native"
    native_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy2(
        SIDECAR / "target" / "release" / "sys-ai-sidecar.exe",
        native_dir / "sys-ai-sidecar.exe",
    )

    archive = PACKAGES / f"sys-ai-monitor-{version}.zip"
    if archive.exists():
        archive.unlink()
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for path in sorted(DIST.rglob("*")):
            if path.is_file():
                zf.write(path, path.relative_to(DIST).as_posix())

    for stale in PACKAGES.glob("sys-ai-monitor-*.zip"):
        if stale != archive:
            stale.unlink()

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
    INDEX.write_text(
        json.dumps(index, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline=chr(10),
    )

    print(f"built {archive} ({archive.stat().st_size} bytes)")
    print(f"sha256 {digest}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
