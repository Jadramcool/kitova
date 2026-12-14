#!/usr/bin/env python3
"""Build the JSON formatter market package without touching the installed market."""

from __future__ import annotations

import hashlib
import json
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MARKET = ROOT / "plugin-sdk" / "market"
SRC = MARKET / "packages" / "json-formatter-src"
INDEX = MARKET / "index.json"
EXCLUDE_DIRS = {"target", "node_modules", "__tests__"}


def main() -> int:
    manifest = json.loads((SRC / "plugin.json").read_text(encoding="utf-8"))
    version = manifest["version"]
    archive = MARKET / "packages" / f"{manifest['id']}-{version}.zip"

    with zipfile.ZipFile(archive, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
        for file in sorted(SRC.rglob("*")):
            if file.is_dir():
                continue
            if EXCLUDE_DIRS & set(file.relative_to(SRC).parts):
                continue
            if file == SRC / "plugin.json":
                continue
            zf.write(file, file.relative_to(SRC).as_posix())
        packaged_manifest = dict(manifest)
        packaged_manifest.pop("$schema", None)
        zf.writestr("plugin.json", json.dumps(packaged_manifest, ensure_ascii=False, indent=2) + "\n")

    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    index = json.loads(INDEX.read_text(encoding="utf-8"))
    entry = {
        "id": manifest["id"],
        "name": manifest["name"],
        "version": version,
        "description": manifest.get("description", ""),
        "author": "Kitova",
        "download": f"packages/{archive.name}",
        "sha256": digest,
    }
    plugins = [item for item in index.get("plugins", []) if item.get("id") != manifest["id"]]
    plugins.append(entry)
    index["plugins"] = plugins
    INDEX.write_text(json.dumps(index, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")

    print(f"built {archive} ({archive.stat().st_size} bytes)")
    print(f"sha256 {digest}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
