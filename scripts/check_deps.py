#!/usr/bin/env python3
"""依赖图检查：验证 src-tauri 的模块依赖**无环**，且叶子模块保持干净。

为什么需要它：Rust 允许 crate 内部循环引用，**编译器不会报错**，
所以「依赖方向」这条约束光靠人看是守不住的（历史上就漏过一次 ——
7 个模块构成一个强连通分量，编译与测试全绿）。

用法：
    python scripts/check_deps.py          # 检查，违反则退出码 1
    python scripts/check_deps.py -v       # 额外打印完整依赖图

判定规则（见 docs/ARCHITECTURE.md §3.1）：
    ① 依赖图必须无环（Acyclic Dependencies Principle）
    ② `core/` 与 `store/` 必须是叶子：除自身外不依赖任何项目内模块
"""

from __future__ import annotations

import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src-tauri" / "src"

# 允许被依赖的「叶子」模块：它们只能依赖自己
LEAF_MODULES = {"core", "store"}

# 这些顶层模块不算依赖目标（入口/组装，不承载可复用的逻辑）
IGNORED_TARGETS = {"lib", "main"}


def module_of(path: Path) -> str:
    """把文件路径映射成顶层模块名（bridge.rs -> bridge, core/plugin.rs -> core）。"""
    rel = path.relative_to(SRC)
    parts = rel.with_suffix("").parts
    if len(parts) == 1:
        return parts[0]
    return parts[0]


def deps_of(path: Path) -> set[str]:
    """提取一个文件里的 `crate::X` 引用（忽略注释行）。"""
    out: set[str] = set()
    for raw in path.read_text(encoding="utf-8").splitlines():
        line = raw.strip()
        if line.startswith("//"):
            continue
        idx = 0
        while True:
            idx = line.find("crate::", idx)
            if idx < 0:
                break
            tail = line[idx + len("crate::") :]
            name = ""
            for ch in tail:
                if ch.isalnum() or ch == "_":
                    name += ch
                else:
                    break
            if name:
                out.add(name)
            idx += len("crate::")
    return out


def build_graph() -> tuple[dict[str, set[str]], dict[str, list[str]]]:
    graph: dict[str, set[str]] = {}
    owners: dict[str, list[str]] = {}
    for path in sorted(SRC.rglob("*.rs")):
        mod = module_of(path)
        rel = str(path.relative_to(SRC)).replace("\\", "/")
        graph.setdefault(mod, set())
        owners.setdefault(mod, []).append(rel)
        for dep in deps_of(path):
            if dep in IGNORED_TARGETS or dep == mod:
                continue
            graph[mod].add(dep)
    return graph, owners


def find_cycles(graph: dict[str, set[str]]) -> list[list[str]]:
    """Tarjan 强连通分量：分量大小 > 1 即为环。"""
    index: dict[str, int] = {}
    low: dict[str, int] = {}
    on_stack: set[str] = set()
    stack: list[str] = []
    counter = 0
    result: list[list[str]] = []

    def strongconnect(v: str) -> None:
        nonlocal counter
        index[v] = low[v] = counter
        counter += 1
        stack.append(v)
        on_stack.add(v)
        for w in sorted(graph.get(v, ())):
            if w not in graph:  # 指向不存在/外部模块，忽略
                continue
            if w not in index:
                strongconnect(w)
                low[v] = min(low[v], low[w])
            elif w in on_stack:
                low[v] = min(low[v], index[w])
        if low[v] == index[v]:
            comp: list[str] = []
            while True:
                w = stack.pop()
                on_stack.discard(w)
                comp.append(w)
                if w == v:
                    break
            if len(comp) > 1:
                result.append(sorted(comp))

    for v in sorted(graph):
        if v not in index:
            strongconnect(v)
    return result


def main() -> int:
    # Windows 控制台默认代码页是 GBK，打印 "✓" / "✗" 会 UnicodeEncodeError：
    # 检查本身全部通过，却因为最后一行 print 崩掉 ⇒ 门禁假红。
    # 只放宽错误处理、不改编码：UTF-8 终端里 ✓ 照常显示，GBK 终端里退化成 "?"。
    try:
        sys.stdout.reconfigure(errors="replace")
    except (AttributeError, OSError):  # 极老的 Python 或被重定向的 stdout
        pass
    verbose = "-v" in sys.argv or "--verbose" in sys.argv
    graph, owners = build_graph()

    if verbose:
        print("模块依赖图（仅列项目内依赖）:")
        for mod in sorted(graph):
            deps = ", ".join(sorted(d for d in graph[mod] if d in graph)) or "—"
            print(f"  {mod:<16} -> {deps}")
        print()

    failed = False

    cycles = find_cycles(graph)
    if cycles:
        failed = True
        print("✗ 依赖图存在环（违反规则① Acyclic Dependencies Principle）:")
        for comp in cycles:
            print(f"    {' ↔ '.join(comp)}")
            for mod in comp:
                for f in owners.get(mod, []):
                    print(f"        {f}")
        print("  提示：把共享状态抽到叶子模块，或把被反向依赖的逻辑下沉。")
    else:
        print("✓ 依赖图无环")

    for leaf in sorted(LEAF_MODULES):
        outside = sorted(d for d in graph.get(leaf, ()) if d in graph and d != leaf)
        if outside:
            failed = True
            print(f"✗ 叶子模块 '{leaf}' 依赖了上层模块（违反规则②）: {', '.join(outside)}")
        else:
            print(f"✓ 叶子模块 '{leaf}' 保持干净（仅依赖自身）")

    if failed:
        print("\n依赖检查未通过。规则说明见 docs/ARCHITECTURE.md §3.1")
        return 1
    print("\n依赖检查通过。")
    return 0


if __name__ == "__main__":
    sys.exit(main())
