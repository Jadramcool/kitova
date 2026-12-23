//! 插件扫描：插件根目录、清单解析、身份校验。
//!
//! **为什么在 `registry/` 而不是 `plugin_manager`**：
//! 「插件从哪来」和「插件缓存在哪」是同一件事的两半。它们原先分居两个模块，
//! 于是 `registry::refresh` 要调 `plugin_manager::scan_plugins_disk`，
//! 而 `plugin_manager` 又要查 `registry` 拿插件目录 —— 形成模块环。
//! 扫描下沉到注册表后，依赖只剩单向：`plugin_manager → registry`。
//!
//! 本模块是**纯磁盘扫描**，不含授权信息（授权记录在 [`super::auth`]，
//! 由注册表在扫描后合并）。

use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, Runtime};

use crate::core::feature::{open_plugin_action, sanitize_features};
use crate::core::permission::sanitize_permissions;
use crate::core::plugin::{PluginManifest, PluginMeta};

/// 插件根目录：%APPDATA%\app.kitova.desktop\plugins
pub fn plugins_dir<R: Runtime>(app: &AppHandle<R>) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("plugins");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// 环境变量：额外的插件根目录（开发用），多个路径用 `;` 分隔
pub const DEV_DIR_ENV: &str = "KITOVA_PLUGIN_DIR";

/// 开发插件根目录（来自 [`DEV_DIR_ENV`]）。
///
/// 解决「开发循环反了」的问题：宿主原本只扫描 appdata，导致插件源码必须
/// 复制出仓库才能调试。设置该变量后可以直接指向仓库里的插件目录。
///
/// 同名插件（ID 相同）时**开发目录优先**，方便用本地版本覆盖已安装版本。
pub fn dev_plugins_dirs<R: Runtime>(app: &AppHandle<R>) -> Vec<PathBuf> {
    let Ok(raw) = std::env::var(DEV_DIR_ENV) else {
        return Vec::new();
    };
    parse_dev_dirs(&raw, plugins_dir(app).ok().as_deref())
}

/// 解析 [`DEV_DIR_ENV`] 的值：按 `;` 分隔、去空、去重，并排除已安装目录
/// （避免同一目录被扫两遍）。抽成纯函数以便直接单测。
fn parse_dev_dirs(raw: &str, installed: Option<&Path>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for part in raw.split(';') {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        let p = PathBuf::from(t);
        if Some(p.as_path()) == installed {
            continue;
        }
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// 插件根目录的类型 —— 决定扫描 / 监控的容错策略与信任级别
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RootKind {
    /// 宿主自带的系统插件根（优先级最高；只有它能提供免授权的 `host` 功能）
    System,
    /// 开发目录（[`DEV_DIR_ENV`]）：目录名不必等于插件 ID
    Dev,
    /// 用户已安装目录（`plugins\`）：目录名必须等于插件 ID
    Installed,
}

impl RootKind {
    /// 稳定的 ASCII 标识：用于拼草稿 ID（不能跟着文案改）
    pub fn slug(self) -> &'static str {
        match self {
            RootKind::System => "system",
            RootKind::Dev => "dev",
            RootKind::Installed => "installed",
        }
    }

    /// 日志里的人类可读标签
    pub fn label(self) -> &'static str {
        match self {
            RootKind::System => "系统",
            RootKind::Dev => "开发",
            RootKind::Installed => "已安装",
        }
    }
}

/// 一个插件根目录
#[derive(Debug, Clone)]
pub struct PluginRoot {
    pub dir: PathBuf,
    pub kind: RootKind,
}

/// 全部插件根目录。**返回顺序即优先级**（同 ID 先到先得）：
/// 系统插件 → 开发目录 → 已安装目录。
///
/// - 系统插件排最前：即便有人装了同 ID 的插件，也顶替不了宿主自带的系统工具
/// - 开发目录排在已安装目录之前 → 本地版本覆盖已装版本
pub fn plugin_roots<R: Runtime>(app: &AppHandle<R>) -> Vec<PluginRoot> {
    let mut roots: Vec<PluginRoot> = Vec::new();

    // 系统插件根由 `system_plugin::ensure` 在启动时物化；这里只负责把它排在首位
    match crate::system_plugin::system_root(app) {
        Ok(dir) => roots.push(PluginRoot {
            dir,
            kind: RootKind::System,
        }),
        Err(e) => eprintln!("[Kitova] 系统插件目录不可用: {e}"),
    }

    roots.extend(dev_plugins_dirs(app).into_iter().map(|dir| PluginRoot {
        dir,
        kind: RootKind::Dev,
    }));

    if let Ok(dir) = plugins_dir(app) {
        roots.push(PluginRoot {
            dir,
            kind: RootKind::Installed,
        });
    }
    roots
}

pub fn ensure_plugins_dir(app: &AppHandle) {
    if let Err(e) = plugins_dir(app) {
        eprintln!("[Kitova] 创建插件目录失败: {e}");
    }
}

/// 扫描全部插件根目录，解析每个 plugin.json（**纯磁盘**，不含授权信息；授权由注册表合并）。
///
/// - 开发目录里的目录名**不必**等于插件 ID（仓库目录名通常不代表 ID）
/// - 系统插件根只接受宿主自带的系统插件（见 [`crate::system_plugin`]）
/// - 清单解析失败会生成一个带 `load_error` 的草稿项，让界面能显示原因，
///   而不是只在 stderr 里打一行日志
pub fn scan_plugins_disk<R: Runtime>(app: &AppHandle<R>) -> Result<Vec<PluginMeta>, String> {
    scan_roots(&plugin_roots(app))
}

fn is_installed_plugin_backup(dir_name: &str, plugin_id: &str) -> bool {
    if dir_name == plugin_id {
        return false;
    }
    let Some(suffix) = dir_name
        .strip_prefix(plugin_id)
        .and_then(|value| value.strip_prefix('-'))
    else {
        return false;
    };
    suffix.starts_with("backup-")
        || suffix.contains("-backup-")
        || suffix.starts_with("bak-")
        || suffix.contains("-bak-")
}

/// 扫描一组插件根目录。
///
/// 与 [`scan_plugins_disk`] 拆开，是为了让「物化 → 扫描 → 身份校验」这条链路
/// 能用临时目录做端到端单测（不需要 AppHandle）。
pub fn scan_roots(roots: &[PluginRoot]) -> Result<Vec<PluginMeta>, String> {
    let mut metas: Vec<PluginMeta> = Vec::new();

    for root in roots {
        let root_dir = &root.dir;
        let kind = root.kind;
        let entries = match fs::read_dir(root_dir) {
            Ok(e) => e,
            Err(e) => {
                // 系统 / 开发目录不存在是常见情形（尚未物化 / 用户还没建），只提示；
                // 已安装目录读不了是真问题
                if kind == RootKind::Installed {
                    return Err(format!("读取插件目录失败 {}: {e}", root_dir.display()));
                }
                eprintln!(
                    "[Kitova] 跳过{}插件目录 {}: {e}",
                    kind.label(),
                    root_dir.display()
                );
                continue;
            }
        };

        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() {
                continue;
            }
            let dir_name = entry.file_name().to_string_lossy().to_string();
            // 跳过隐藏目录（.git / .vscode 等），开发目录里尤其常见
            if dir_name.starts_with('.') {
                continue;
            }
            let manifest_path = dir.join("plugin.json");
            if !manifest_path.is_file() {
                continue;
            }

            let parsed = fs::read_to_string(&manifest_path)
                .map_err(|e| e.to_string())
                .and_then(|s| {
                    serde_json::from_str::<PluginManifest>(&s).map_err(|e| e.to_string())
                });

            let manifest = match parsed {
                Ok(m) => m,
                Err(e) => {
                    eprintln!("[Kitova] 插件清单解析失败 {}: {e}", manifest_path.display());
                    metas.push(draft_entry(&dir, &dir_name, &e, kind));
                    continue;
                }
            };

            // 插件升级可能把旧版本保留为 `<id>-<version>-backup-*`。备份仍在
            // plugins 根目录下，但不是可安装插件，不能进入失败列表。
            if kind == RootKind::Installed && is_installed_plugin_backup(&dir_name, &manifest.id) {
                eprintln!("[Kitova] 跳过已安装插件备份目录：{}", dir.display());
                continue;
            }

            // 已安装 / 系统目录要求「目录名 == 清单 id」，防止装错位；
            // 开发目录放宽，因为仓库里的目录名通常是给人和 git 看的
            if kind != RootKind::Dev && manifest.id != dir_name {
                let e = format!(
                    "目录名 '{dir_name}' 与清单 id '{}' 不一致（{}目录要求两者相同）",
                    manifest.id,
                    kind.label()
                );
                eprintln!("[Kitova] {e}，已跳过");
                metas.push(draft_entry(&dir, &dir_name, &e, kind));
                continue;
            }

            // ---------- 系统插件身份的防伪校验 ----------
            // 免授权 + 能操作窗口是真实特权，所以「系统插件」必须同时满足：
            // 位于系统插件根、id 为保留 ID、清单声明 system: true。
            if let Some(reason) = system_identity_error(&manifest, kind) {
                eprintln!("[Kitova] {reason}（{}）", manifest_path.display());
                metas.push(draft_entry(&dir, &dir_name, &reason, kind));
                continue;
            }

            if let Err(reason) = crate::core::plugin::validate_plugin_api(&manifest) {
                eprintln!("[Kitova] {reason}（{}）", manifest_path.display());
                metas.push(draft_entry(&dir, &dir_name, &reason, kind));
                continue;
            }

            if let Some(provider) = manifest.launcher_provider.as_ref() {
                if let Err(reason) = provider.validate() {
                    eprintln!("[Kitova] {reason}（{}）", manifest_path.display());
                    metas.push(draft_entry(&dir, &dir_name, &reason, kind));
                    continue;
                }
                if provider.native && manifest.native.is_none() {
                    let reason = "声明了 launcherProvider.native 但未配置 native.command";
                    eprintln!("[Kitova] {reason}（{}）", manifest_path.display());
                    metas.push(draft_entry(&dir, &dir_name, reason, kind));
                    continue;
                }
            }
            if let Some(dynamic) = manifest.dynamic_features.as_ref() {
                if let Err(reason) = dynamic.validate() {
                    eprintln!("[Kitova] {reason}（{}）", manifest_path.display());
                    metas.push(draft_entry(&dir, &dir_name, &reason, kind));
                    continue;
                }
            }

            let permissions = sanitize_permissions(&manifest.permissions);
            if manifest.dynamic_features.is_some()
                && !permissions.iter().any(|p| {
                    p == crate::core::permission::Permission::DynamicFeaturesRegister.as_str()
                })
            {
                let reason = "声明了 dynamicFeatures 但缺少 dynamic-features:register 权限";
                eprintln!("[Kitova] {reason}（{}）", manifest_path.display());
                metas.push(draft_entry(&dir, &dir_name, reason, kind));
                continue;
            }
            let is_system = kind == RootKind::System;
            let mut features = sanitize_features(&manifest.features, &permissions, is_system);
            // 没声明任何功能的插件 = 一个独立窗口应用。宿主补一条打开动作，
            // 否则它在工具箱里会彻底消失（装好了，却在「有哪些能力」的目录里找不到）
            if features.is_empty() && !is_system {
                features.push(open_plugin_action(&manifest.name, &manifest.description));
            }
            metas.push(PluginMeta {
                id: manifest.id,
                name: manifest.name,
                version: manifest.version,
                description: manifest.description,
                api_version: manifest.api_version,
                min_host_version: manifest.min_host_version,
                entry: manifest.entry,
                launcher_provider: manifest.launcher_provider,
                dynamic_features: manifest.dynamic_features,
                hotkey: manifest.hotkey,
                permissions,
                features,
                granted: Vec::new(),
                native: manifest.native,
                window: manifest.window,
                dir,
                dev: kind == RootKind::Dev,
                system: is_system,
                // 用户状态（授权 / 工具箱开关）由注册表在扫描后合并
                disabled_features: Vec::new(),
                load_error: None,
            });
        }
    }

    Ok(metas)
}

/// 系统插件身份校验；返回 `Some(原因)` 表示该插件必须被当成加载失败。
///
/// 这条校验是安全边界：`system: true` 一旦被普通插件伪造成功，就能拿到
/// 「免授权 + 宿主代为执行窗口操作」的特权。
fn system_identity_error(manifest: &PluginManifest, kind: RootKind) -> Option<String> {
    match kind {
        RootKind::System => {
            if manifest.id != crate::system_plugin::SYSTEM_PLUGIN_ID {
                return Some(format!(
                    "系统插件目录只接受宿主自带的插件（id 必须为 '{}'）",
                    crate::system_plugin::SYSTEM_PLUGIN_ID
                ));
            }
            if !manifest.system {
                return Some("系统插件清单必须声明 system: true".to_string());
            }
            None
        }
        // 普通目录里声明 system 会被忽略成「加载失败」，而不是静默降级 ——
        // 否则用户复制一份系统插件清单出来会得到一堆「点了没反应」的 host 功能
        RootKind::Dev | RootKind::Installed => manifest
            .system
            .then(|| "清单声明了 system: true，但该字段仅供宿主自带的系统插件使用".to_string()),
    }
}

/// 生成一个「加载失败」的草稿项
fn draft_entry(dir: &Path, dir_name: &str, reason: &str, kind: RootKind) -> PluginMeta {
    PluginMeta {
        // 用不可碰撞的前缀包住：正常插件 ID 只允许 [a-z0-9_-]，冒号不会出现。
        // 再带上根类型：不同插件根下同名的坏目录（开发目录与已安装目录各一个
        // "broken"）此前会生成同一个 ID，被注册表的 HashMap 吞掉一条，
        // 用户只看得到一条错误。
        id: format!("invalid:{}:{dir_name}", kind.slug()),
        name: dir_name.to_string(),
        version: String::new(),
        description: String::new(),
        api_version: 0,
        min_host_version: None,
        entry: String::new(),
        launcher_provider: None,
        dynamic_features: None,
        hotkey: None,
        dir: dir.to_path_buf(),
        permissions: Vec::new(),
        granted: Vec::new(),
        native: None,
        window: None,
        features: Vec::new(),
        dev: kind == RootKind::Dev,
        system: false,
        disabled_features: Vec::new(),
        load_error: Some(reason.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::plugin::valid_plugin_id;

    fn touch(path: &Path) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, b"test-content").unwrap();
    }

    fn manifest(id: &str, system: bool) -> PluginManifest {
        PluginManifest {
            id: id.into(),
            name: "n".into(),
            version: "0.1.0".into(),
            description: String::new(),
            api_version: crate::core::plugin::PLUGIN_API_VERSION,
            min_host_version: None,
            entry: "index.html".into(),
            launcher_provider: None,
            dynamic_features: None,
            hotkey: None,
            permissions: vec![],
            native: None,
            window: None,
            features: vec![],
            system,
        }
    }

    /// 普通插件目录里声明 system 必须被拒绝 —— 否则任何人都能伪造出
    /// 「免授权 + 宿主代为操作窗口」的系统插件
    #[test]
    fn system_flag_is_rejected_outside_system_root() {
        for kind in [RootKind::Installed, RootKind::Dev] {
            assert!(
                system_identity_error(&manifest("system", true), kind).is_some(),
                "{kind:?} 目录里的伪造系统插件必须被拒绝"
            );
            // 不声明 system 的普通插件不受影响
            assert!(system_identity_error(&manifest("hello", false), kind).is_none());
        }
    }

    /// 系统插件根只认宿主自带的那个插件，且清单必须声明 system: true
    #[test]
    fn system_root_requires_reserved_id_and_flag() {
        let reserved = crate::system_plugin::SYSTEM_PLUGIN_ID;
        assert!(system_identity_error(&manifest(reserved, true), RootKind::System).is_none());
        assert!(system_identity_error(&manifest("evil", true), RootKind::System).is_some());
        assert!(system_identity_error(&manifest(reserved, false), RootKind::System).is_some());
    }

    // ---------- 扫描端到端（物化 → 扫描 → 身份校验） ----------

    /// 用真实的内嵌系统插件清单跑一遍扫描，覆盖：
    /// 系统插件被识别、host 功能全部保留、伪造系统插件被拒、普通插件不受影响
    #[test]
    fn scan_roots_end_to_end() {
        let tmp = std::env::temp_dir().join("kitova-test-scan-roots");
        let _ = fs::remove_dir_all(&tmp);
        let sys_root = tmp.join("system-plugins");
        let installed = tmp.join("plugins");

        // 系统插件：与 `system_plugin::ensure` 物化出来的内容完全一致
        let sys_dir = sys_root.join(crate::system_plugin::SYSTEM_PLUGIN_ID);
        fs::create_dir_all(&sys_dir).unwrap();
        fs::write(
            sys_dir.join("plugin.json"),
            crate::system_plugin::MANIFEST_JSON,
        )
        .unwrap();
        fs::write(sys_dir.join("index.html"), crate::system_plugin::INDEX_HTML).unwrap();

        // 已安装目录：一个普通插件 + 一个伪造 system 的插件（目录名==id）
        touch(&installed.join("hello").join("plugin.json"));
        fs::write(
            installed.join("hello").join("plugin.json"),
            r#"{"id":"hello","name":"Hello","version":"0.1.0"}"#,
        )
        .unwrap();
        fs::create_dir_all(installed.join("evil")).unwrap();
        fs::write(
            installed.join("evil").join("plugin.json"),
            r#"{"id":"evil","name":"伪装","version":"0.1.0","system":true}"#,
        )
        .unwrap();

        let metas = scan_roots(&[
            PluginRoot {
                dir: sys_root,
                kind: RootKind::System,
            },
            PluginRoot {
                dir: installed,
                kind: RootKind::Installed,
            },
        ])
        .unwrap();

        // 系统插件被正确识别，且 host 功能全部保留
        // （「清单功能与 host_tools::HOST_TOOLS 一一对应」由 toolbox::run 的单测锁死，
        //   这里不引用 toolbox，保持 registry 不依赖上层）
        let system = metas
            .iter()
            .find(|m| m.id == crate::system_plugin::SYSTEM_PLUGIN_ID)
            .expect("系统插件应被扫描到");
        assert!(system.system);
        assert!(!system.is_draft());
        assert_eq!(
            system.features.len(),
            crate::system_plugin::BUILTIN_FEATURE_COUNT
        );
        assert!(system.features.iter().all(|f| f.host));
        assert!(system.features.iter().all(|f| f.entry.is_none()));
        // 免授权：清单里声明了权限，但没有任何授权记录
        assert!(crate::core::plugin::is_authorized(system));

        // 伪造 system 的普通插件 → 草稿项（界面能看到原因），不是免授权插件
        let evil = metas
            .iter()
            .find(|m| m.name == "evil")
            .expect("伪造项应作为草稿出现");
        assert!(evil.is_draft());
        assert!(!evil.system);
        assert!(evil
            .load_error
            .as_deref()
            .unwrap_or_default()
            .contains("system"));

        // 普通插件不受影响
        let hello = metas.iter().find(|m| m.id == "hello").unwrap();
        assert!(!hello.system && !hello.is_draft());
        assert!(
            !crate::core::plugin::is_authorized(hello),
            "普通插件仍需授权"
        );
        // 没声明 features 的插件由宿主补一条以显示名命名的打开动作，否则它不会出现在工具箱里
        assert_eq!(hello.features.len(), 1);
        let open = &hello.features[0];
        assert_eq!(open.id, "open");
        assert_eq!(open.kind, crate::core::feature::FeatureKind::Action);
        assert!(open.host);
        assert!(open.name.contains("Hello"));

        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn installed_scan_ignores_plugin_backup_directories() {
        let tmp = std::env::temp_dir().join(format!(
            "kitova-test-scan-plugin-backup-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let installed = tmp.join("plugins");
        let active = installed.join("flutter-packager");
        let backup = installed.join("flutter-packager-1.1.0-backup-20261128-174457");
        for dir in [&active, &backup] {
            fs::create_dir_all(dir).unwrap();
            fs::write(
                dir.join("plugin.json"),
                r#"{"id":"flutter-packager","name":"Flutter","version":"1.1.0"}"#,
            )
            .unwrap();
        }

        let metas = scan_roots(&[PluginRoot {
            dir: installed,
            kind: RootKind::Installed,
        }])
        .unwrap();
        assert_eq!(metas.len(), 1);
        assert_eq!(metas[0].id, "flutter-packager");
        assert!(metas[0].load_error.is_none());
        assert_eq!(metas[0].dir, active);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn scan_preserves_launcher_provider_and_rejects_unsafe_entry() {
        let tmp = std::env::temp_dir().join(format!(
            "kitova-test-scan-launcher-provider-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&tmp);
        let installed = tmp.join("plugins");
        let provider = installed.join("provider-plugin");
        let invalid = installed.join("invalid-provider");
        fs::create_dir_all(&provider).unwrap();
        fs::write(
            provider.join("plugin.json"),
            r#"{"id":"provider-plugin","name":"Provider","version":"0.1.0","permissions":["launcher:provide"],"launcherProvider":{"entry":"provider/page.html"}}"#,
        )
        .unwrap();
        fs::create_dir_all(&invalid).unwrap();
        fs::write(
            invalid.join("plugin.json"),
            r#"{"id":"invalid-provider","name":"Invalid","version":"0.1.0","launcherProvider":{"entry":"../provider.html"}}"#,
        )
        .unwrap();

        let metas = scan_roots(&[PluginRoot {
            dir: installed,
            kind: RootKind::Installed,
        }])
        .unwrap();
        let provider = metas
            .iter()
            .find(|meta| meta.id == "provider-plugin")
            .expect("provider plugin should be scanned");
        assert_eq!(
            provider
                .launcher_provider
                .as_ref()
                .and_then(|config| config.entry.as_deref()),
            Some("provider/page.html")
        );
        assert_eq!(provider.permissions, vec!["launcher:provide"]);

        let invalid = metas
            .iter()
            .find(|meta| meta.name == "invalid-provider")
            .expect("invalid provider should be represented as a draft");
        assert!(invalid.is_draft());
        assert!(invalid
            .load_error
            .as_deref()
            .unwrap_or_default()
            .contains("launcherProvider.entry"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn backup_directory_detection_requires_id_prefixed_backup_suffix() {
        assert!(is_installed_plugin_backup(
            "flutter-packager-1.1.0-backup-20261128-174457",
            "flutter-packager"
        ));
        assert!(is_installed_plugin_backup("hello-bak-20261128", "hello"));
        assert!(!is_installed_plugin_backup(
            "flutter-packager",
            "flutter-packager"
        ));
        assert!(!is_installed_plugin_backup("hello-tool", "hello"));
        assert!(!is_installed_plugin_backup("other-backup-1", "hello"));
    }

    // ---------- 开发目录解析 ----------

    #[test]
    fn parse_dev_dirs_splits_trims_dedupes() {
        let got = parse_dev_dirs("  D:\\a ; D:\\b ;; D:\\a ", None);
        assert_eq!(got, vec![PathBuf::from("D:\\a"), PathBuf::from("D:\\b")]);
    }

    #[test]
    fn parse_dev_dirs_excludes_installed_dir() {
        let installed = PathBuf::from("C:\\app\\plugins");
        // 指向已安装目录没有意义（会被扫两遍），应剔除
        let got = parse_dev_dirs("C:\\app\\plugins;D:\\dev", Some(&installed));
        assert_eq!(got, vec![PathBuf::from("D:\\dev")]);
    }

    #[test]
    fn parse_dev_dirs_empty_input_yields_nothing() {
        assert!(parse_dev_dirs("", None).is_empty());
        assert!(parse_dev_dirs(" ; ; ", None).is_empty());
    }

    // ---------- 加载失败的草稿项 ----------

    #[test]
    fn draft_entry_marks_error_and_is_never_a_real_plugin_id() {
        let d = draft_entry(
            Path::new("C:\\p\\broken"),
            "broken",
            "缺少逗号",
            RootKind::Installed,
        );
        assert!(d.is_draft());
        assert_eq!(d.load_error.as_deref(), Some("缺少逗号"));
        assert_eq!(d.name, "broken");
        // 草稿 ID 必须不可能与真实插件 ID 碰撞（真实 ID 只允许 [a-z0-9_-]）
        assert!(!valid_plugin_id(&d.id), "草稿 ID 不应通过合法插件 ID 校验");
        assert!(d.permissions.is_empty());
        assert!(d.features.is_empty());
        // 草稿项永远不是系统插件
        assert!(!d.system);
    }

    #[test]
    fn draft_entries_are_marked_dev_when_from_dev_root() {
        let d = draft_entry(Path::new("D:\\repo\\plug"), "plug", "e", RootKind::Dev);
        assert!(d.dev);
        let d = draft_entry(Path::new("C:\\p"), "plug", "e", RootKind::Installed);
        assert!(!d.dev);
    }
}
