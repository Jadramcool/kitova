#!/usr/bin/env python3
"""比较两份 artifact.json 的源码锁，判断市场产物是否过期。

ZIP 字节会受原生 sidecar 构建环境影响，不能直接 diff；`sourceSha256`
只反映插件源码，是跨机器稳定的新鲜度信号。Market Build 在构建前保存
已提交的锁，构建后与刚生成的锁比较：

    python scripts/check_market_source_lock.py <before> <after>
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path


def source_lock(path: Path) -> dict[str, str]:
    artifact = json.loads(path.read_text(encoding="utf-8"))
    return {
        str(plugin.get("id")): str(plugin.get("sourceSha256"))
        for plugin in artifact.get("plugins") or []
    }


def main() -> int:
    try:
        sys.stdout.reconfigure(errors="replace")
    except (AttributeError, OSError):
        pass

    parser = argparse.ArgumentParser(description="比较市场 artifact 的源码锁")
    parser.add_argument("before", help="构建前保存的 artifact.json")
    parser.add_argument("after", help="构建后生成的 artifact.json")
    args = parser.parse_args()

    before_path = Path(args.before)
    if not before_path.is_file():
        print("没有已提交的 artifact.json，跳过源码锁比较")
        return 0

    before = source_lock(before_path)
    after = source_lock(Path(args.after))
    if before != after:
        changed = [
            plugin_id
            for plugin_id in sorted(set(before) | set(after))
            if before.get(plugin_id) != after.get(plugin_id)
        ]
        print("artifact.json 源码锁已过期，请重新运行 pnpm run build:market：")
        print("、".join(changed))
        return 1

    print(f"源码锁一致：{len(after)} 个插件")
    return 0


if __name__ == "__main__":
    sys.exit(main())
