# 接入全局快捷面板实时搜索

本能力让插件成为快捷面板的实时结果提供者。用户在全局快捷面板输入关键词时，宿主把当前 query 交给插件，插件返回本次查询结果；用户选中后，再把结果 ID 交回原插件页面。

推荐使用顶层的 `launcherProvider` 声明一个**无界面 provider 页面**。宿主会在插件已授权、已启用且不是加载失败状态时自动创建隐藏 provider WebView，并在每次查询前再次确保它存在。因此，用户**不需要先打开本地搜索或其他完整插件窗口**。

```text
宿主启动 / 用户输入 query
  → 确保已授权插件的隐藏 launcherProvider 页面运行
  → provider.search(query, { signal })
  → 宿主校验、生成 opaque key、聚合并展示
  → 用户选择
  → 宿主定向回传插件自己的结果 id
```

## 1. 声明权限与后台入口

插件级和 Feature 级都要声明 `launcher:provide`；顶层 `launcherProvider` 支持两种模式：

- **原生 sidecar 模式（推荐，零 WebView 内存占用）**：声明 `"launcherProvider": { "native": true }`（同时具备 `native` 权限与 `native.command`）。宿主直接向 sidecar 发送 `launcher_query` / `launcher_activate` / `launcher_clear`，完全不创建隐藏 WebView2；侧车可在 `launcher_activate` 返回 `{ "action": "openWindow", "featureId"?: "...", "initialQuery"?: "..." }` 按需打开完整插件窗口。
- **隐藏页面模式**：声明 `"launcherProvider": { "entry": "provider.html" }`。

```json
{
  "id": "demo-provider",
  "name": "实时候选",
  "version": "0.1.0",
  "apiVersion": 1,
  "entry": "index.html",
  "launcherProvider": {
    "entry": "provider.html"
  },
  "permissions": ["launcher:provide"],
  "features": [
    {
      "id": "search",
      "kind": "module",
      "name": "实时候选",
      "entry": "index.html",
      "permissions": ["launcher:provide"]
    }
  ]
}
```

`launcherProvider.entry` 必须是插件目录内的相对 HTML 路径。它会在后台被宿主自动加载，因此：

- 页面应只初始化 provider 所需的逻辑，不依赖可见尺寸、焦点、窗口控件或用户点击；
- 不要在页面加载时做昂贵扫描；等 `search()` 被调用后再查询；
- 页面仍受插件权限约束；`native`、`storage` 等权限不会因为后台运行而降低风险；
- 插件未授权、停用、加载失败、撤权或卸载后，宿主不得启动或保留它；
- `launcherProvider` 的页面不会作为工具箱功能展示。

升级新增此字段或权限后，用户需要重新授权。

## 2. 注册 provider

`provider.html` 中加载 provider 入口脚本：

```js
const launcher = window.KitovaLauncher;
let disposeProvider = null;
let offActivate = null;

if (!launcher?.registerProvider) {
  // 当前宿主不支持实时 provider。
} else {
  try {
    offActivate = launcher.onActivate((id) => {
      const row = findCurrentRow(id);
      if (row) openCurrentRow(row);
    });

    disposeProvider = await launcher.registerProvider({
      name: "实时候选",
      async search(query, { signal }) {
        const rows = await searchInPlugin(query, signal);
        if (signal.aborted) return [];
        return rows.map((row) => ({
          id: row.id,
          title: row.title,
          subtitle: row.subtitle,
        }));
      },
    });
  } catch (error) {
    console.error("快捷面板 provider 注册失败", error);
  }
}

window.addEventListener(
  "pagehide",
  () => {
    void disposeProvider?.();
    offActivate?.();
    disposeProvider = null;
    offActivate = null;
  },
  { once: true },
);
```

`registerProvider()` 返回 `Promise<() => Promise<void>>`：

- 一个插件页面只有一个 provider；重复注册替换旧 provider。
- 注销函数幂等，只注销自己那次注册。
- provider 名称显示在结果和错误来源中；插件名称由宿主从清单读取。
- `onActivate` 只收到插件自己的结果 ID。

## 3. provider 查询契约

- 宿主只对非空 query 调用 provider；输入先做约 150ms debounce。
- 每次查询都有新的 `queryId`。宿主取消旧 query 时通过 `AbortSignal` 通知；请终止原生调用、网络请求或计算，并在返回前再次检查。
- 单次查询最多等待 **1.5 秒**。超时只把该 provider 记为错误，其他 provider 仍可返回结果。
- 单个 provider 每次最多返回 **50 条**；全局面板总计最多 **256 条**。
- `id` 非空且同一批内不能重复。`id` / `title` / `subtitle` 分别最多 **2048 / 512 / 2048 个 UTF-8 字节**。
- provider 抛错时返回该 provider 的错误，不抹掉其他 provider 的结果；错误消息最多 2048 UTF-8 字节。
- 空数组表示本次 query 没有匹配，不是错误。
- 宿主不执行插件返回的标题、路径或命令；标题和副标题都按纯文本渲染。

面板看到的是宿主生成的 opaque key；用户选择时，宿主只把原来的 `id` 定向交回发布它的页面。插件应在当前 query 的映射中校验该 ID，不要用数组位置猜测结果。

## 4. 生命周期与失效

后台 provider 和可见插件窗口共用 `plugin-{id}` 窗口标签，但页面模式不同：

- 宿主启动或查询时发现符合条件的隐藏 provider 不存在，会创建不可见、不抢焦点、不显示任务栏按钮的 WebView。
- 用户打开完整插件时，宿主会复用该窗口并导航到正常入口；同一个插件不会同时跑两个 WebView。
- 用户关闭完整插件窗口后，下一次快捷面板查询可以再次创建隐藏 provider，不需要用户重新打开完整窗口。
- 页面导航、Reload、Feature/action 切换、插件停用、撤权、卸载或当前清单/Feature 不再声明 `launcher:provide` 时，旧 provider 与结果 key 失效。
- provider 被同一页面重新注册，或调用注销函数时，旧 query 和 key 失效。

不要持久化宿主 key。文件类插件应在激活时再次验证当前候选、路径身份和可用性；高风险文件仍应执行插件自己的确认流程。

## 5. 验收清单

| 操作                                                     | 期望                                                   |
| -------------------------------------------------------- | ------------------------------------------------------ |
| 启动宿主，完全不要打开本地搜索窗口；在快捷面板输入关键词 | 后台 provider 自动运行并返回实时结果                   |
| 快速连续输入多次                                         | 旧查询被 abort/丢弃，不出现旧结果覆盖新结果            |
| 一个 provider 抛错、另一个正常                           | 正常结果仍显示，同时显示出错 provider                  |
| 选中结果                                                 | 只把对应插件内 ID 回传隐藏 provider 页；宿主不执行路径 |
| 关闭完整插件窗口后再次输入                               | provider 能重新以隐藏模式启动并继续查询                |
| 停用、撤权或卸载                                         | 旧结果不能再次激活，后台窗口被回收                     |
| 旧宿主加载页面                                           | 安全降级，不伪造成功                                   |

参考：[插件开发手册](PLUGIN_DEVELOPMENT.md) · [本地搜索实现](modules/local-search.md) · [全局 JS 类型](../plugin-sdk/types/kitova-globals.d.ts)。

## 6. 2026-12-06 Windows 实测记录

真实 `local-search` 0.5.0 市场包已在隔离 Windows WebView2 环境完成以下验证：

- 完整本地搜索窗口从未打开时，隐藏 provider 自动加载并返回 Everything 搜索结果。
- 选中结果后，宿主只回传 opaque key 对应的插件内 ID；插件成功打开对应文件夹。
- 打开完整本地搜索窗口后，同一 WebView 导航到 `index.html`，页面加载完成后才显示窗口。
- 关闭完整窗口后再次查询，宿主重新创建隐藏 provider，结果与激活仍正常。
- provider 查询均返回 `errors=[]`，未出现旧结果覆盖或旧 key 误激活。
