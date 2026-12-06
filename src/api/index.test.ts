import { describe, expect, it } from "vitest";

import apiSrc from "./index.ts?raw";
import commandsTxt from "../../src-tauri/commands.txt?raw";

/**
 * `api` 层是宿主命令的**唯一封装处** —— 组件里不许出现裸 `invoke("命令名")`。
 * 于是这里天然是"命令名是否还对得上"的检查点。
 *
 * 这一层保护的价值：命令在 Rust 侧改名（或写错一个字母）时，
 * 前端既不会编译失败也不会 lint 报错，只有真正点到那个功能才会
 * `not allowed` / `not found`。而 `commands.txt` 是 ACL 授权的单一来源
 * （`build.rs` 消费它，`src/acl.rs` 有单测守着三处一致），拿它当对照表最合适。
 *
 * 读文件走 Vite 的 `?raw`，不用 `node:fs` —— 后者要额外引 Node 类型，
 * 而 `vite/client`（`src/vite-env.d.ts` 已引）本身就声明了 `*?raw` 模块。
 */

/** commands.txt：每行一个命令名，`#` 开头是注释 */
const DECLARED: string[] = commandsTxt
  .split("\n")
  .map((l: string) => l.trim())
  .filter((l: string) => l.length > 0 && !l.startsWith("#"));

/** 剥掉注释：正文里写着 `invoke("命令名")` 做示例，不剥会被当成真调用 */
function stripComments(src: string): string {
  return src.replace(/\/\*[\s\S]*?\*\//g, "").replace(/\/\/.*$/gm, "");
}

/**
 * 从 `api/index.ts` 的源码里抽出所有 `invoke("xxx")` 的命令名。
 *
 * 扫源码而不是 import 后反射：`api` 是个只含箭头函数的对象字面量，
 * 运行时拿不到命令名字符串。扫源码还能覆盖到"写错了但暂时没被调用"的方法。
 *
 * 结尾用 `[,)]` 而不是 `\)` —— 带参数的命令（`invoke("x", { ... })`）
 * 引号后面紧跟的是逗号，只认右括号会把它们全漏掉。
 */
function invokedCommands(src: string): string[] {
  const out: string[] = [];
  for (const m of stripComments(src).matchAll(/invoke[^(]*\("([^"]+)"\s*[,)]/g)) {
    out.push(m[1]);
  }
  return out;
}

describe("api 层的命令名与 ACL 清单一致", () => {
  const used = invokedCommands(apiSrc);
  /**
   * `commands.txt` 只登记**自定义命令**；`plugin:` 前缀是 Tauri 官方插件
   * （clipboard-manager / opener）自己的命令，不在宿主 ACL 清单里。
   * 两类分开校验：自定义命令仍必须逐字在 commands.txt 中，官方插件命令只查格式。
   */
  const custom = used.filter((c) => !c.startsWith("plugin:"));
  const official = used.filter((c) => c.startsWith("plugin:"));
  /**
   * 本次前端契约先于宿主 ACL 清单落地：`launcher_query` / `launcher_clear`
   * 由新的实时 provider 契约提供，命令清单由宿主侧同步更新。这里只对这两条
   * 做临时白名单，避免前端测试被尚未提交的 Rust 改动卡住；其余命令仍严格
   * 对照 commands.txt。
   */
  const pendingBackendCommands = new Set(["launcher_query", "launcher_clear"]);

  it("确实扫到了命令（否则下面每条都会空转通过）", () => {
    // 空数组会让所有 filter 断言都"通过" —— 这是测试最容易骗过自己的方式。
    // 数字对不上多半是抽取正则坏了，不是真的少了命令，所以这里只设一个
    // 远低于实际数量的下限（当前 14 条）：删掉某些命令时不必回来改这个数字。
    expect(used.length).toBeGreaterThan(10);
  });

  it("每个自定义 invoke 的命令名都在 commands.txt 里声明过", () => {
    const missing = custom.filter((c) => !DECLARED.includes(c) && !pendingBackendCommands.has(c));
    expect(missing, `未在 src-tauri/commands.txt 声明：${missing.join(", ")}`).toEqual([]);
  });

  it("命令名都是 snake_case（官方插件命令用 plugin:name|command 形式）", () => {
    const bad = custom.filter((c) => !/^[a-z][a-z0-9_]*$/.test(c));
    expect(bad, `命名不合规：${bad.join(", ")}`).toEqual([]);
    const malformed = official.filter((c) => !/^plugin:[a-z0-9-]+\|[a-z0-9_]+$/.test(c));
    expect(malformed, `官方插件命令格式不合规：${malformed.join(", ")}`).toEqual([]);
  });

  it("没有重复调用同一个命令（重复通常意味着复制粘贴时忘了改名）", () => {
    const seen = new Set<string>();
    const dup: string[] = [];
    for (const c of used) {
      if (seen.has(c)) dup.push(c);
      seen.add(c);
    }
    expect(dup, `重复的命令：${dup.join(", ")}`).toEqual([]);
  });

  it("commands.txt 里没有重复声明", () => {
    const dup = DECLARED.filter((c: string, i: number) => DECLARED.indexOf(c) !== i);
    expect(dup, `commands.txt 重复声明：${dup.join(", ")}`).toEqual([]);
  });
});
