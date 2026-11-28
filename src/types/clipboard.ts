/**
 * 剪贴板历史窗口的数据类型。
 *
 * 与宿主侧结构体一一对应，字段名不得单方面改动（serde `rename_all = "camelCase"`；
 * 契约见 docs/modules/clipboard-history.md §2）：
 * - `ClipEntry`        ↔ 历史库里的单条记录
 * - `ClipboardHistory` ↔ `clipboard_history_list` 的返回值
 *
 * 列表**不携带全文**：`preview` 是宿主算好的前 240 字预览，正文要按 id 走
 * `clipboard_history_text` 单独取。`truncated` 由宿主判定（原文超长只存了前一段），
 * 前端不按长度自己推断，否则「宿主截了但界面以为没截」的偏差永远查不出来。
 */

/** 内容类型：宿主入库时判定一次，前端只用来画图标 / 筛选 / 选预览字体 */
export type ClipKind = "text" | "link" | "email" | "code" | "json" | "color" | "path";

/** 一条剪贴板历史 */
export interface ClipEntry {
  /** 同一份历史内单调递增；去重上移也会换新 id */
  id: number;
  /** 宿主算好的列表预览：空白折叠 + 前 240 个字符（不含全文） */
  preview: string;
  /** 入库文本的 UTF-8 字节数（截断后） */
  textBytes: number;
  /** 原文超长被宿主截断过（列表 / 预览据此提示） */
  truncated: boolean;
  /** 是否固定 */
  pinned: boolean;
  /** 剪贴板 owner 进程名；取不到时为 null */
  source: string | null;
  /** 累计复制次数：首次入库为 1，之后每再复制一次 +1 */
  hits: number;
  /** 内容类型 */
  kind: ClipKind;
  /** 最近一次复制时刻（Unix 毫秒） */
  copiedAt: number;
}

/** `clipboard_history_list` 的返回 */
export interface ClipboardHistory {
  /** 落盘格式版本：只做迁移判断，**不是**内容修订号 */
  version: number;
  /** 内容修订号：每次变更（入库 / 固定 / 删除 / 清空）+1，重启后从文件续写 */
  revision: number;
  /** 按 `copiedAt` 倒序（最新在前）；固定项也按时间序，由前端分组 */
  entries: ClipEntry[];
}
