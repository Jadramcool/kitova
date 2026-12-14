#!/usr/bin/env python3
"""把 latest.json 里的 GitHub API asset URL 改成浏览器下载 URL。

tauri-action 生成的 `latest.json` 默认指向
`https://api.github.com/repos/<repo>/releases/assets/<id>`。部分网络环境（例如
经系统代理访问 GitHub）会只允许 `github.com` 域名而拒绝 API 资产地址；旧客户端
更新时会拿到 403。浏览器下载地址跨环境更稳定：

    https://github.com/<repo>/releases/download/<tag>/<asset-name>

用法：
    python scripts/rewrite_updater_json.py latest.json \
        --repo owner/repo --tag v0.1.0 --assets-json assets.json

`assets.json` 是 `{ "<asset-id>": "<asset-name>" }` 的映射。
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path

API_ASSET_RE = re.compile(
    r"^https://api\.github\.com/repos/[^/]+/[^/]+/releases/assets/(\d+)$"
)


def rewrite_manifest(manifest: dict, repo: str, tag: str, assets: dict[str, str]) -> int:
    changed = 0
    for platform in (manifest.get("platforms") or {}).values():
        url = str(platform.get("url") or "")
        match = API_ASSET_RE.match(url)
        if not match:
            continue
        name = assets.get(match.group(1))
        if not name:
            continue
        new_url = f"https://github.com/{repo}/releases/download/{tag}/{name}"
        if new_url != url:
            platform["url"] = new_url
            changed += 1
    return changed


def main() -> int:
    try:
        sys.stdout.reconfigure(errors="replace")
    except (AttributeError, OSError):
        pass

    parser = argparse.ArgumentParser(description="重写 latest.json 的资产下载地址")
    parser.add_argument("manifest", help="latest.json 路径")
    parser.add_argument("--repo", required=True, help="owner/repo")
    parser.add_argument("--tag", required=True, help="发布 tag，例如 v0.2.0-beta.4")
    parser.add_argument("--assets-json", required=True, help="资产 id → 文件名映射")
    args = parser.parse_args()

    manifest_path = Path(args.manifest)
    manifest = json.loads(manifest_path.read_text(encoding="utf-8-sig"))
    assets = json.loads(Path(args.assets_json).read_text(encoding="utf-8-sig"))
    changed = rewrite_manifest(manifest, args.repo, args.tag, assets)
    manifest_path.write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    print(f"rewrote {changed} updater URL(s)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
