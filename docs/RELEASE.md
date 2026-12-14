# 发布与更新

## 当前约束

- 仅支持 Windows x64 和 NSIS。
- 当前不配置 Windows Authenticode 证书，Beta 安装包会显示为未签名。
- Tauri updater 签名必须启用；它与 Authenticode 相互独立。
- Beta 工作流只允许从受保护的 `master` 分支手动触发。
- 自动更新只面向 NSIS 安装版，便携版不在支持范围内。

## 版本规则

应用版本必须同时写入：

- `package.json`
- `src-tauri/Cargo.toml`
- `src-tauri/tauri.conf.json`

Beta 版本格式：

```text
x.y.z-beta.N
```

提交前执行：

```powershell
pnpm run check:versions
```

## 市场产物锁

`plugin-sdk/market/artifact.json` 固定宿主版本、`index.json` 的 SHA-256 和每个
在架插件的源码摘要。插件源码变化后必须运行 `pnpm run build:market`，并提交
ZIP、`index.json` 与 `artifact.json`；宿主构建前会自动执行
`check_versions.py --scope host`，锁不一致时构建失败。

只提升宿主版本、没有改插件源码时不需要重建市场；锁只要求不是由更新宿主生成。

## 更新签名密钥

公钥存放在 `src-tauri/tauri.conf.json` 的 `plugins.updater.pubkey`。

私钥和密码不得提交到仓库，GitHub 使用 `release` Environment Secrets：

```text
TAURI_SIGNING_PRIVATE_KEY
TAURI_SIGNING_PRIVATE_KEY_PASSWORD
```

私钥必须离线备份。丢失私钥或密码后，已安装客户端无法接受后续更新。

## Beta 通道

Beta 客户端读取固定地址：

```text
https://github.com/Jadramcool/kitova/releases/download/updater-beta/latest.json
```

每个 Beta 版本创建独立的 GitHub Pre-release：

```text
v0.2.0-beta.4
```

发布工作流会在 tauri-action 上传后重写 `latest.json`，把
`api.github.com/.../releases/assets/<id>` 替换为
`github.com/.../releases/download/<tag>/<asset>`。部分代理环境只放行
`github.com`，旧客户端请求 API 资产地址会收到 403。

安装包、`.sig` 和 `latest.json` 上传到版本化 Release。工作流最后把
`latest.json` 复制到 `updater-beta` Release，客户端只通过该固定入口更新。

版本化 Release 内容不可覆盖；`updater-beta` 只维护可变清单。

## 发布 Beta

1. 在 `master` 更新三处版本为新的 `x.y.z-beta.N`。
2. 更新 `CHANGELOG.md`。
3. 执行 `pnpm run check`。
4. 提交并推送 `master`，等待 `Windows / full check` 通过。
5. 在 GitHub Actions 手动运行 `Beta Release`。
6. `publish=false` 只创建草稿 Release，用于验证构建和签名。
7. `publish=true` 发布版本化 Pre-release，并更新 `updater-beta/latest.json`。
8. 下载安装包完成一次真实安装和升级验收。

## 应用内更新

设置页的「更新」分区提供：

- 手动检查当前 Beta 通道
- 下载进度与下载取消
- 下载完成后的 NSIS 安装与宿主重启
- 失败重试和错误提示

更新执行在宿主 Rust 侧的后台任务中完成，取消会 abort 当前下载任务；
设置页通过轮询 `updater_status` 获取进度。更新包下载完成后仍需由 Tauri
签名校验通过才会进入安装阶段。

## 后续 Stable

Stable 通道使用：

```text
https://github.com/Jadramcool/kitova/releases/download/updater-stable/latest.json
```

在应用内通道切换与更新 UI 完成前，不发布 Stable 清单。后续增加
Authenticode 时，只需扩展发布签名步骤，不改变 updater 协议或密钥。
