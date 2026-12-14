# 插件市场

> 状态：**仅本地开发市场**。当前不建设线上市场服务、用户账号、评论或审核后台。
> 本页同时记录当前实现与后续规划；标为“规划”的内容尚未落地，不应视为可调用能力。

## 1. 当前形态

当前市场承担四件事：

1. 并发读取多个市场清单。
2. 按用户配置的顺序聚合条目，并对同 ID 插件执行优先级去重。
3. 下载并校验插件 ZIP。
4. 将插件覆盖安装到本地插件目录。

```text
本地 index.json / HTTPS index.json × N
        │
        ├─ packages/<id>-<version>.zip
        │       └─ SHA-256
        ▼
宿主 market_fetch：按顺序聚合、同 ID 先到先得
        ▼
market_install
        ▼
%APPDATA%\app.kitova.desktop\plugins\<id>\
```

市场源以有序数组保存在 `config.json` 的 `marketSources`：

```json
{
  "marketSources": [
    {
      "id": "source-...",
      "name": "主市场",
      "location": "D:/markets/primary/index.json",
      "enabled": true
    },
    {
      "id": "source-...",
      "name": "备用市场",
      "location": "https://plugins.example.com/index.json",
      "enabled": true
    }
  ]
}
```

规则：

1. 只有启用的市场源参与拉取。
2. 数组越靠前优先级越高；同一插件 ID 只保留最先出现的条目。
3. 单个源失败不会清空其它源的结果，前端会按源展示失败原因。
4. 空数组回落到默认本地市场。
5. 旧版单源 `marketSource` 会在读取配置时自动迁移成一条 `marketSources` 记录。

默认市场源是：

```text
%APPDATA%\app.kitova.desktop\market\index.json
```

安装包会把 `plugin-sdk/market/index.json` 与 `packages/*.zip` 作为 Tauri 资源分发，
应用启动时按内容差异原子同步到上述目录，因此干净安装、覆盖升级或删除应用数据后都不会再出现“默认市场为空”。

该目录是本地分发副本，不是市场内容的权威源。仓库中的
`plugin-sdk/market/index.json` 才是当前维护入口；`scripts/make_demo_market.py`
仅用于开发态重建 ZIP、校验哈希并立即同步默认市场。

当前主市场索引上架 `json-formatter@1.0.0`、`image-toolkit@1.0.0`、`file-toolkit@1.0.1`、`network-toolbox@1.4.0`、`api-workbench@1.0.0`、`local-search@0.5.0`、`flutter-packager@2.3.1`、`sys-ai-monitor@1.4.0` 与 `scene-switcher@1.0.0`。其他源码目录可以继续保留，
但不会因为目录存在而自动出现在市场中。

## 2. 当前文件与代码

| 位置                                  | 职责                                        |
| ------------------------------------- | ------------------------------------------- |
| `plugin-sdk/market/index.json`        | 当前上架白名单、版本、下载路径与 SHA-256    |
| `plugin-sdk/market/artifact.json`     | 市场产物锁：宿主版本、index 哈希、源码摘要  |
| `plugin-sdk/market/packages/*-src/`   | 插件源码；存在不代表已上架                  |
| `plugin-sdk/market/packages/*.zip`    | 当前索引引用的发布包                        |
| `src/MarketView.vue`                  | 多源管理、来源筛选、安装状态与安装入口      |
| `src-tauri/src/market.rs`             | 多源聚合、清单读取、下载、校验、解压与安装  |
| `src-tauri/src/store/config.rs`       | `marketSources` 持久化、清洗与旧配置迁移    |
| `src-tauri/tauri.conf.json`           | 打包市场资源；构建前校验 artifact 锁        |
| `scripts/build_market.py`             | 插件 / 市场发布入口：构建全部在架插件并校验 |
| `scripts/market_artifact.py`          | 确定性 ZIP、源码摘要与 artifact.json 读写   |
| `scripts/check_market_source_lock.py` | 构建前后源码锁比较，检测市场产物过期        |
| `scripts/make_demo_market.py`         | 开发态按索引构建当前包并同步本地默认市场    |
| `scripts/check_versions.py`           | 校验索引、版本、ZIP、SHA-256、兼容性与锁    |
| `.github/workflows/market.yml`        | 独立 Market Build：构建并上传市场 artifact  |

当前索引条目格式：

```json
{
  "id": "json-formatter",
  "name": "JSON 工具",
  "version": "1.0.0",
  "description": "JSON 解析、格式化、树形折叠、比对与导出",
  "author": "Kitova",
  "download": "packages/json-formatter-1.0.0.zip",
  "sha256": "<zip 的 SHA-256>"
}
```

### 2.1 发布单元边界（第一阶段）

当前仍是单仓，但按两个发布单元组织检查与构建：

| 单元      | 范围                                                       | 入口命令                                           |
| --------- | ---------------------------------------------------------- | -------------------------------------------------- |
| 主程序    | `src/`、`src-tauri/`、`plugin-sdk/{schema,types,examples}` | `pnpm run check:host`                              |
| 插件/市场 | `plugin-sdk/market/`                                       | `pnpm run check:plugins` / `pnpm run build:market` |

规则：

- `plugin-sdk/schema` 与 `plugin-sdk/types` 是宿主—插件契约，留在主程序仓库，
  不随市场单独发布。
- `index.json`、`artifact.json` 与 `packages/*.zip` 由插件侧构建脚本生成；发布前
  运行 `pnpm run build:market`，不要手工同时修改 ZIP 与哈希。
- `build:market` 会先规范化 ZIP（固定时间戳与文件顺序），再重建索引并写入
  `artifact.json`。`artifact.json` 只在真实构建后生成，不能用它给未重建的源码盖章。
- `check:host` 不运行插件单测、插件构建或插件原生测试；`check:plugins` 不运行
  宿主 Rust 测试。插件回归与宿主回归可以独立定位。
- `pnpm run check` 仍是提交前的聚合门禁，等价于 `check:host && check:plugins`。
- 主程序构建通过 `src-tauri/tauri.conf.json` 的 `beforeBuildCommand` 执行
  `check_versions.py --scope host`；`artifact.json` 与源码 / 索引不一致时构建失败。
  这就是当前单仓阶段的“固定消费市场产物”。
- `.github/workflows/market.yml` 是插件侧独立工作流：在 `plugin-sdk` 变更时运行
  `build:market` 并上传 `plugin-sdk/market` artifact，不与宿主 CI 共用门禁。
  它在构建前保存已提交的 `artifact.json`，构建后比较源码锁；锁过期会直接失败。

## 3. 当前安装流程

```text
读取市场索引（失败时回落到该源最近一次成功缓存）
  → 下载 ZIP（流式进度；下载阶段可取消）
  → 校验 SHA-256
  → 用路径穿越 / ZIP bomb 防护解压到临时目录
  → 校验包内 plugin.json 的 id / version 与市场条目一致
  → 校验 apiVersion / minHostVersion
  → 拒绝未知权限名
  → 关闭旧插件窗口与 sidecar
  → 覆盖插件目录
  → 重建注册表
  → 刷新热键并广播插件变更
```

`market_install` 启动任务后立即返回状态；前端轮询 `market_install_status`
显示进度，`market_install_cancel` 在下载阶段取消。安装后的插件仍是未授权状态，
必须到「插件」页完成授权。

当前限制：

- 没有断点续传；取消后重新安装会从头下载。
- 下载阶段可以取消；校验 / 安装阶段不可取消。
- 没有自动退避重试；失败后由用户重新点击安装或一键更新。
- `minHostVersion` 一类兼容字段只存在插件清单中，市场列表项没有单独携带；
  当前由 `check_versions.py` 的 ④ 在发布前校验，而不是列表页提前提示。
- 市场缓存只保存每个源最近一次成功索引，没有 TTL 或手动清理入口。
- 同 ID 插件按源顺序去重，不比较版本或发布时间；用户需要通过源排序决定优先级。
- 没有插件签名。SHA-256 只能证明文件未变化，不能证明发布者身份。
- 原生 sidecar 等复杂插件仍必须先用各自的专用构建脚本生成预构建 ZIP；
  `make_demo_market.py` 默认复用它，只有 ZIP 缺失时才退回源码打包。

## 4. 本地开发流程

### 4.1 修改已上架插件

```text
修改插件源码
  → 更新 plugin.json.version
  → 构建插件包
  → 重算 SHA-256
  → 确认 index.json 中仍是允许上架的条目
  → 同步默认市场
  → 启动宿主并刷新市场
  → 验证安装 / 覆盖升级 / 授权 / 启动 / 卸载
```

常用命令：

```powershell
pnpm run build:json-plugin
# 或改动哪个插件就运行对应的 build:*-plugin
python scripts/make_demo_market.py
python scripts/check_versions.py
pnpm run tauri dev
```

`make_demo_market.py` 以 `index.json` 为白名单：

- 只发布索引中存在的插件。
- 优先复用 `packages/<id>-<version>.zip`；缺失时才从 `*-src/` 源码打包。
- 需要强制从源码重打包时使用 `python scripts/make_demo_market.py --rebuild`。
- 删除 `packages/` 下未被索引引用的 ZIP。
- 只把 `index.json` 和当前引用的 ZIP 复制到默认市场目录。

### 4.2 下架插件

1. 从 `index.json` 删除条目。
2. 运行 `python scripts/make_demo_market.py`。
3. 刷新宿主市场。

下架只影响新用户的市场展示，不会自动卸载用户本地已有插件。

### 4.3 重新上架插件

1. 恢复或保留 `*-src/` 源码目录。
2. 在 `index.json` 增加条目。
3. 确认索引版本与 `plugin.json.version` 一致。
4. 运行同步与版本检查。
5. 执行一次全新安装和覆盖升级测试。

## 5. 本地阶段的维护规则

- 一个插件 ID 在当前索引中只能出现一次。
- 一个版本号只能对应一份不可变 ZIP；内容变化必须升级版本。
- ZIP 根目录必须直接包含 `plugin.json`。
- 包内 `id`、索引 `id`、安装目录名必须一致。
- 索引版本、ZIP 文件名版本、包内清单版本必须一致。
- 官方本地市场必须提供 SHA-256。
- 插件源码（排除测试 / README / 构建产物）一旦变化，必须运行
  `pnpm run build:market`，让 ZIP、index 和 `artifact.json` 一起更新；
  `check_versions.py` 的 ⑤ 会比对源码摘要，未重建会直接失败。
- ZIP 的时间戳和条目顺序由 `scripts/market_artifact.py` 统一规范化；不要手工
  重打 ZIP 后只改哈希。
- 未上架源码可以保留，但不得自动扫描进市场。
- 已下架插件的本地安装不自动删除。
- 发布包不得包含 `node_modules`、`target`、测试目录和临时文件。
- 包含 `native` 权限的插件必须单独验证 sidecar 的架构、路径、超时与退出行为。

## 6. 后续规划

以下能力参考 ZTools 的市场实现，但**目前明确不实现**。

### P0：先补齐本地市场的可靠性

- **SemVer 更新判断** ✅ 已落地
  - 只有市场版本大于本地版本才显示“可更新”；本地较新时显示“本地较新”，不自动降级。
- **安装事务与回滚** ✅ 已落地
  - 已实现 staging 解压与校验、旧目录备份、rename 失败恢复和备份清理
    （`src-tauri/src/market.rs` 的 `activate_staged_install`）。
  - 安装时已比对包内清单版本与市场索引版本。
- **下载体验** ✅ 已落地
  - 下载阶段提供字节进度、取消和失败后手动重试。
  - 同一时间只允许一个安装任务；新任务开始前会拒绝并提示。
- **市场缓存** ✅ 已落地
  - 每个源保存最近一次成功索引。
  - 刷新失败时继续显示缓存，并在来源列表和提示条标记“缓存”。

### P1：演进为可发布市场

- 将插件源码和市场发布流程迁移到独立仓库。
- 参考 ZTools 的变更检测：只构建本次修改的插件。
- 将不可变 ZIP 放入版本化 GitHub Release 或其他对象存储。
- 由 CI 生成市场索引，禁止手工同时修改 ZIP 与哈希。
- 索引增加：

```json
{
  "schemaVersion": 2,
  "generatedAt": "<ISO-8601>",
  "plugins": [
    {
      "id": "<plugin-id>",
      "version": "<semver>",
      "apiVersion": 1,
      "minHostVersion": "0.1.0",
      "download": "<immutable https URL>",
      "sha256": "<sha256>",
      "size": 12345,
      "channel": "stable",
      "publishedAt": "<ISO-8601>",
      "releaseNotes": "<短说明或 release notes URL>",
      "deprecated": false,
      "replacement": null
    }
  ]
}
```

- 支持 `stable` / `beta` 渠道，但默认只展示 `stable`。
- 保留上一版本用于手动回滚。
- 支持“停止新安装但保留已安装版本”的弃用状态。

### P2：可选线上市场服务

只有在第三方插件数量和审核需求明确后才考虑：

- 发布者账号与身份。
- 插件详情、版本历史和更新日志。
- 分类、推荐、最近更新和排行榜。
- 评论、举报、下架和紧急封禁。
- 市场服务端 API、CDN 和下载统计。

评论、点赞和排行榜本身不是安装链路的一部分，不应早于本地安装可靠性实现。

## 7. 安全边界

本地开发阶段继续依赖：

- HTTPS 或本地可信路径。
- 官方市场条目强制 SHA-256。
- ZIP 路径穿越、条目数、单文件和总解压体积限制。
- 包内插件 ID 与索引 ID 一致。
- 安装后必须由用户单独授权。

公开第三方市场之前必须补充：

- 索引签名或插件包签名。
- 发布者密钥轮换与撤销机制。
- native 插件人工审核。
- 危险权限变更提示。
- 紧急撤回和安全公告能力。

不要把 ZTools 的 `.zpx` / ASAR 格式直接搬到 Kitova。Kitova 是 Tauri + WebView2，
插件还包含 native sidecar，继续使用“目录结构明确的 ZIP”更合适。

## 8. 验收清单

### 当前本地市场

- [ ] 索引中每个条目都有存在的 ZIP 和正确 SHA-256。
- [ ] `packages/` 下没有未引用 ZIP。
- [ ] 全新安装后插件可授权、打开并执行功能。
- [ ] 从旧版本覆盖安装后，插件存储与工具箱配置仍可读取。
- [ ] 下载失败、哈希错误、坏 ZIP 和未知权限都会给出可理解错误。
- [ ] 下架插件不会自动删除本机已安装版本。

### 自动化市场

- [ ] 相同输入生成相同包内容与哈希。
- [ ] 新版本发布不会覆盖旧版本资产。
- [ ] 更新检查按 SemVer 判断。
- [ ] 安装失败可自动恢复旧版本。
- [ ] 市场源不可用时可以使用最近成功索引。
- [ ] 公开市场具备签名校验和撤回路径。
