#!/usr/bin/env python3
"""Build the Image Toolkit market plugin and update the local market index."""

from __future__ import annotations

import hashlib
import json
import pathlib
import shutil
import subprocess
import sys
import zipfile

ROOT = pathlib.Path(__file__).resolve().parents[1]
SRC = ROOT / "plugin-sdk" / "market" / "packages" / "image-toolkit-src"
DIST = SRC / "dist"
PACKAGES = ROOT / "plugin-sdk" / "market" / "packages"
INDEX = ROOT / "plugin-sdk" / "market" / "index.json"


def main() -> int:
    manifest = json.loads((SRC / "plugin.json").read_text(encoding="utf-8"))
    version = manifest["version"]
    subprocess.run(
        [
            "node",
            str(ROOT / "node_modules" / "vite" / "bin" / "vite.js"),
            "build",
            "--config",
            str(SRC / "vite.config.ts"),
        ],
        cwd=ROOT,
        check=True,
    )

    shutil.copy2(SRC / "plugin.json", DIST / "plugin.json")
    published = json.loads((DIST / "plugin.json").read_text(encoding="utf-8"))
    published.pop("$schema", None)
    (DIST / "plugin.json").write_text(
        json.dumps(published, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )

    archive = PACKAGES / f"image-toolkit-{version}.zip"
    for stale in PACKAGES.glob("image-toolkit-*.zip"):
        if stale != archive:
            stale.unlink()
            print(f"removed stale archive {stale.name}")
    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for path in sorted(DIST.rglob("*")):
            if path.is_file():
                zf.write(path, path.relative_to(DIST).as_posix())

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
    INDEX.write_text(json.dumps(index, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

    print(f"built {archive} ({archive.stat().st_size} bytes)")
    print(f"sha256 {digest}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
