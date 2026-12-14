//! 权限模型。
//!
//! 权限名同时出现在插件清单（`plugin.json` 的 `permissions`）与授权记录
//! （`plugin-auth.json`）中，因此字符串形式必须稳定；内部用枚举收口，
//! 杜绝魔法字符串散落各处。
//!
//! **兼容策略**：旧版粗粒度名（如 `clipboard`）会自动展开为细粒度集合，
//! 因此老清单与老授权记录都不会失效。

use serde::{Deserialize, Serialize};

/// 细粒度权限
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Permission {
    /// 插件私有 KV 存储
    #[serde(rename = "storage")]
    Storage,
    /// 读取剪贴板
    #[serde(rename = "clipboard:read")]
    ClipboardRead,
    /// 写入剪贴板
    #[serde(rename = "clipboard:write")]
    ClipboardWrite,
    /// 发送系统通知
    #[serde(rename = "notification")]
    Notification,
    /// 注册全局热键
    #[serde(rename = "hotkey")]
    Hotkey,
    /// 启动插件自带 sidecar 子进程
    #[serde(rename = "native")]
    Native,
    /// 读取用户从快捷面板显式粘贴、并交给当前功能的一次性输入
    #[serde(rename = "quick-input:read")]
    QuickInputRead,
    /// 向快捷面板提供当前插件页面的实时搜索结果
    #[serde(rename = "launcher:provide")]
    LauncherProvide,
    /// 向工具箱 / 快捷入口注册运行时动态功能（如场景切换的模式）
    #[serde(rename = "dynamic-features:register")]
    DynamicFeaturesRegister,

    // ---------- 尚未实现（不在 ALL 中，不可用于新清单） ----------
    //
    // 这些变体**必须保留**：老的 plugin-auth.json 与老插件清单里可能存着这些
    // 字符串，删掉枚举变体会让整条授权记录反序列化失败。
    // 但它们不在 `Permission::ALL` 里 → 不再进 SDK schema、不会被迭代校验，
    // 新清单也不该声明。等真正落地实现后再移回上面。
    //
    // ⚠️ 必须同时登记进 `parse_known`：否则清洗会把它们当未知权限丢掉，
    // 结果是 `covers` 恒真 —— 声明了该权限的老插件会在**未经用户同意**的
    // 情况下被判为「已授权」。
    /// **未实现**：操作其他窗口（置顶 / 隐藏 / 移动）。
    ///
    /// 内置的置顶 / 隐藏由宿主对自己的窗口执行（`toolbox::run`），
    /// 不需要经过插件权限；而插件发起窗口操作的执行通道（bridge）尚未开放。
    /// 没有任何 `require(Permission::Window)` 校验它，因此它是幽灵权限 —— 见 `ALL`。
    #[serde(rename = "window")]
    Window,
    /// **未实现**：后台持续监听剪贴板变化
    #[serde(rename = "clipboard:watch")]
    ClipboardWatch,
    /// **未实现**：运行外部脚本 / 进程
    #[serde(rename = "process")]
    Process,
}

impl Permission {
    /// 全部**可用**权限（用于遍历校验与文档）。
    ///
    /// 只收录宿主真正会强制执行的能力 —— 一个权限如果没人 `require` 它，
    /// 就不该出现在这里，否则会变成「用户以为授权了、实际什么也没发生」的幽灵权限。
    pub const ALL: [Permission; 9] = [
        Permission::Storage,
        Permission::ClipboardRead,
        Permission::ClipboardWrite,
        Permission::Notification,
        Permission::Hotkey,
        Permission::Native,
        Permission::QuickInputRead,
        Permission::LauncherProvide,
        Permission::DynamicFeaturesRegister,
    ];

    /// 规范名 —— 写入清单与授权记录的唯一形式
    pub fn as_str(self) -> &'static str {
        match self {
            Permission::Storage => "storage",
            Permission::ClipboardRead => "clipboard:read",
            Permission::ClipboardWrite => "clipboard:write",
            Permission::ClipboardWatch => "clipboard:watch",
            Permission::Notification => "notification",
            Permission::Hotkey => "hotkey",
            Permission::Native => "native",
            Permission::QuickInputRead => "quick-input:read",
            Permission::LauncherProvide => "launcher:provide",
            Permission::DynamicFeaturesRegister => "dynamic-features:register",
            Permission::Process => "process",
            Permission::Window => "window",
        }
    }

    /// 严格解析：只接受**可用**权限名（用于广告与遍历）
    pub fn parse(s: &str) -> Option<Self> {
        Permission::ALL.iter().copied().find(|p| p.as_str() == s)
    }

    /// 宽松解析：额外接受已保留但未实现的权限名。
    ///
    /// 之所以要认这些名字，是为了**不破坏老插件**：如果 `sanitize_permissions`
    /// 把它们当未知权限丢掉，一个声明了 `clipboard:watch` 的老插件会被清洗成
    /// `["storage"]`，于是 `covers([], ["clipboard:watch"])` 恒真 —— 它会在
    /// **未经用户同意**的情况下被判定为「已授权」。保留原名才是安全的行为。
    pub fn parse_known(s: &str) -> Option<Self> {
        if let Some(p) = Permission::parse(s) {
            return Some(p);
        }
        match s {
            "window" => Some(Permission::Window),
            "clipboard:watch" => Some(Permission::ClipboardWatch),
            "process" => Some(Permission::Process),
            _ => None,
        }
    }
}

/// 旧版粗粒度权限名 → 细粒度集合
fn legacy_expand(name: &str) -> &'static [Permission] {
    match name {
        // v0.1 前：clipboard 同时表示读写
        "clipboard" => &[Permission::ClipboardRead, Permission::ClipboardWrite],
        _ => &[],
    }
}

/// 展开单个权限名（含旧名兼容）；未知返回空
pub fn expand(name: &str) -> Vec<Permission> {
    // 用 parse_known：已保留但未实现的权限名也要保留原名，不能当未知丢掉
    if let Some(p) = Permission::parse_known(name) {
        return vec![p];
    }
    legacy_expand(name).to_vec()
}

/// 展开权限名列表：兼容旧名、去重、剔除未知（**不**追加默认值）
pub fn expand_list(names: &[String]) -> Vec<String> {
    let mut out: Vec<Permission> = Vec::new();
    for n in names {
        for p in expand(n) {
            if !out.contains(&p) {
                out.push(p);
            }
        }
    }
    out.iter().map(|p| p.as_str().to_string()).collect()
}

/// 是否为合法权限名（含旧名）
///
/// 注意：**新增权限不是改这里** —— 要改 [`Permission::ALL`]。
/// 这个函数只回答「这个名字认不认识」，不构成「可用」。
pub fn valid_permission(p: &str) -> bool {
    !expand(p).is_empty()
}

/// 清单未声明权限时的默认值
pub fn default_permissions() -> Vec<String> {
    vec![Permission::Storage.as_str().to_string()]
}

/// 清单权限清洗（未知剔除；空则回落到 storage）
pub fn sanitize_permissions(names: &[String]) -> Vec<String> {
    let cleaned = expand_list(names);
    if cleaned.is_empty() {
        default_permissions()
    } else {
        cleaned
    }
}

/// 只判定「已授权集合是否覆盖**某一个**权限」。
///
/// 能力层每次调用都要判一次，而 covers 为此要构造两个 Vec（两侧各一次
/// expand_list）。热路径不需要那份通用性：名字直接相等的命中是最常见的，
/// 先比字符串，命中即返回，未命中才回落到展开比较。
pub fn covers_one(granted: &[String], required: Permission) -> bool {
    let want = required.as_str();
    granted
        .iter()
        .any(|g| g == want || expand(g).contains(&required))
}

/// 已授权集合是否覆盖所需权限（两侧都做旧名兼容展开）
pub fn covers(granted: &[String], required: &[String]) -> bool {
    let granted = expand_list(granted);
    let required = expand_list(required);
    required.iter().all(|p| granted.contains(p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn sanitize_filters_unknown_and_defaults_to_storage() {
        assert_eq!(sanitize_permissions(&[]), s(&["storage"]));
        assert_eq!(
            sanitize_permissions(&s(&["storage", "bogus"])),
            s(&["storage"])
        );
        assert_eq!(
            sanitize_permissions(&s(&["native", "storage"])),
            s(&["native", "storage"])
        );
    }

    #[test]
    fn legacy_clipboard_expands_to_read_write() {
        assert_eq!(
            sanitize_permissions(&s(&["clipboard"])),
            s(&["clipboard:read", "clipboard:write"])
        );
        // 新旧混用应去重
        assert_eq!(
            sanitize_permissions(&s(&["clipboard", "clipboard:read"])),
            s(&["clipboard:read", "clipboard:write"])
        );
    }

    #[test]
    fn granular_permissions_are_preserved() {
        assert_eq!(
            sanitize_permissions(&s(&["clipboard:watch", "window", "process"])),
            s(&["clipboard:watch", "window", "process"])
        );
    }

    #[test]
    fn covers_handles_legacy_and_granular() {
        // 旧授权记录只有 clipboard，应覆盖细粒度读写需求
        assert!(covers(
            &s(&["clipboard"]),
            &s(&["clipboard:read", "clipboard:write"])
        ));
        // 反向亦然
        assert!(covers(
            &s(&["clipboard:read", "clipboard:write"]),
            &s(&["clipboard"])
        ));
        // 缺少 watch 不通过
        assert!(!covers(&s(&["clipboard"]), &s(&["clipboard:watch"])));
        assert!(!covers(
            &s(&["storage"]),
            &s(&["storage", "clipboard:read"])
        ));
        // 未知权限名不构成授权
        assert!(!covers(&s(&["bogus"]), &s(&["storage"])));
    }

    /// 快路径必须与通用判定的结论完全一致，否则会静默放宽或收紧权限
    #[test]
    fn covers_one_agrees_with_covers_for_every_permission() {
        let granted_sets: Vec<Vec<String>> = vec![
            s(&[]),
            s(&["storage"]),
            s(&["clipboard"]),
            s(&["clipboard:read", "clipboard:write"]),
            s(&["clipboard:read"]),
            s(&["bogus"]),
            s(&["storage", "notification", "hotkey", "native"]),
        ];
        for p in Permission::ALL {
            for granted in &granted_sets {
                assert_eq!(
                    covers_one(granted, p),
                    covers(granted, &[p.as_str().to_string()]),
                    "covers_one 与 covers 判定不一致：{granted:?} / {p:?}"
                );
            }
        }
    }

    #[test]
    fn every_permission_roundtrips() {
        for p in Permission::ALL {
            assert_eq!(Permission::parse(p.as_str()), Some(p));
            assert_eq!(Permission::parse_known(p.as_str()), Some(p));
        }
    }

    /// 未实现权限只是**不广告**，但名字必须仍被认出来 —— 否则老清单会被清洗掉，
    /// 导致 `covers` 恒真、老插件在未获同意的情况下被判为已授权。
    #[test]
    fn unimplemented_names_are_recognized_but_not_advertised() {
        for name in ["window", "clipboard:watch", "process"] {
            assert!(
                Permission::parse_known(name).is_some(),
                "'{name}' 必须能被宽松解析认出来（否则老清单会被清洗成 storage）"
            );
            // 严格 parse 不认它们 → 不会出现在 SDK schema / 遍历里
            assert_eq!(Permission::parse(name), None, "'{name}' 不应被严格解析接受");
            // 清洗时必须原样保留，不能静默降级成 storage
            assert_eq!(
                sanitize_permissions(&[name.to_string()]),
                vec![name.to_string()]
            );
        }
    }

    /// 未实现的权限不得出现在 ALL 里 —— 否则会变成「用户以为授权了、实际没人校验」的幽灵权限
    #[test]
    fn launcher_provider_permission_replaces_publish() {
        assert_eq!(Permission::LauncherProvide.as_str(), "launcher:provide");
        assert_eq!(
            Permission::parse("launcher:provide"),
            Some(Permission::LauncherProvide)
        );
        assert_eq!(Permission::parse("launcher:publish"), None);
    }

    #[test]
    fn all_excludes_unimplemented_permissions() {
        for p in [
            Permission::Window,
            Permission::ClipboardWatch,
            Permission::Process,
        ] {
            assert!(
                !Permission::ALL.contains(&p),
                "'{}' 没有 require 校验点，不得进入可用清单",
                p.as_str()
            );
        }
        assert_eq!(Permission::ALL.len(), 9);
        assert!(Permission::ALL.contains(&Permission::DynamicFeaturesRegister));
        // 每个可用权限的名字必须唯一，避免抄错
        let mut names: Vec<&str> = Permission::ALL.iter().map(|p| p.as_str()).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before, "ALL 中存在重复权限名");
    }

    /// 保留未实现变体的唯一理由是兼容旧授权记录：删掉会让整条记录反序列化失败
    #[test]
    fn legacy_unimplemented_permissions_still_deserialize() {
        let raw = r#"["storage","clipboard:watch","process"]"#;
        let parsed: Vec<Permission> = serde_json::from_str(raw).unwrap();
        assert_eq!(parsed.len(), 3);
        assert_eq!(parsed[1], Permission::ClipboardWatch);
        assert_eq!(parsed[2], Permission::Process);
        // 但清洗时未知名不构成有效权限 —— 它们只是能被读出来，不代表会被广告
        assert!(!Permission::ALL.contains(&parsed[1]));
    }
}
