//! Kitova —— Tauri 2 插件化工具框架
//!
//! 架构：Rust 宿主（插件管理器 / 能力桥 / 热键 / `plugin://` 协议）
//!       + Vue3 壳 UI + Web 插件（WebView 独立实例渲染）
//!
//! 宿主组装逻辑放在 lib 而非 bin，遵循 Tauri 2 惯例：
//! 便于集成测试直接复用，也为将来接入移动端预留空间。

pub mod bridge;
pub mod bus;
pub mod capability;
pub mod core;
pub mod dev_metrics;
pub mod dynamic_features;
pub mod feature_scope;
pub mod headless_action;
pub mod launcher;
pub mod launcher_provider;
mod main_window;
pub mod market;
pub mod native;
pub mod platform;
pub mod plugin_manager;
pub mod plugin_window;
pub mod process;
pub mod quick_input;
pub mod quick_note;
pub mod registry;
pub mod runtime_stats;
pub mod script_runner;
pub mod service;
pub mod shutdown;
pub mod store;
pub mod system_info;
pub mod system_plugin;
pub mod timer;
pub mod toolbox;
pub mod tray;
pub mod updater;
pub mod webview_cache;
mod webview_navigation;
pub mod webview_profile;

/// ACL 一致性校验（仅测试）：钉住 commands.txt / generate_handler! / capabilities 三处。
/// 自定义命令的 ACL 权限由 build.rs 依据 commands.txt 生成，三者不一致时
/// 不会编译失败、只在运行时被拒 —— 所以必须由测试兜住。
#[cfg(test)]
mod acl;

use native::NativeManager;
use plugin_manager::serve_plugin_asset;
use registry::PluginRegistry;
use service::Service;

/// 组装并运行 Kitova 宿主。
pub fn run() {
    webview_profile::migrate_legacy_profiles_before_start();
    webview_cache::cleanup_pending_before_start();

    let minimized = std::env::args_os().any(|arg| arg == "--minimized");
    let mut context = tauri::generate_context!();
    if minimized {
        if let Some(main) = context
            .config_mut()
            .app
            .windows
            .iter_mut()
            .find(|w| w.label == "main")
        {
            main.create = false;
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .manage(updater::UpdaterManager::default())
        .manage(market::MarketInstallManager::default())
        .manage(headless_action::HeadlessActionManager::default())
        .manage(dynamic_features::DynamicFeatureStore::default())
        .manage(launcher::CatalogState::default())
        .manage(launcher::LauncherIcons::default())
        .manage(NativeManager::new())
        .manage(tray::AutostartState::default())
        .manage(main_window::MainWindowState::default())
        .manage(feature_scope::FeatureScopeRegistry::default())
        .manage(PluginRegistry::new())
        .manage(capability::launcher::LauncherProviderStore::default())
        .manage(quick_input::QuickInputStore::default())
        .manage(timer::TimerService::default())
        .manage(script_runner::ScriptRunner::default())
        .register_uri_scheme_protocol("launcher-icon", launcher::serve_icon)
        .register_uri_scheme_protocol("quick-note-image", quick_note::serve_image)
        .register_uri_scheme_protocol("plugin", serve_plugin_asset)
        .invoke_handler(tauri::generate_handler![
            plugin_manager::list_plugins,
            runtime_stats::plugin_runtime_status,
            plugin_manager::plugin_runtime_close,
            plugin_window::open_plugin,
            plugin_window::set_host_theme,
            plugin_window::set_host_appearance,
            plugin_manager::open_plugins_dir,
            plugin_manager::grant_plugin,
            plugin_manager::set_plugin_enabled,
            plugin_manager::revoke_plugin,
            plugin_manager::remove_plugin,
            bridge::storage_load,
            bridge::storage_save,
            bridge::clipboard_read,
            bridge::clipboard_write,
            bridge::quick_input_take,
            bridge::notify,
            headless_action::plugin_action_result,
            dynamic_features::dynamic_features_register,
            launcher_provider::launcher_register_provider,
            launcher_provider::launcher_unregister_provider,
            launcher_provider::launcher_page_ready,
            launcher_provider::launcher_query_response,
            launcher_provider::launcher_query_error,
            launcher_provider::launcher_query,
            plugin_window::launcher_activate_result,
            launcher_provider::launcher_clear,
            store::config::get_config,
            store::config::set_config,
            tray::get_autostart,
            tray::set_autostart,
            tray::open_main_page,
            webview_cache::webview_cache_stats,
            webview_cache::clear_webview_cache,
            market::market_fetch,
            market::market_install,
            market::market_install_status,
            market::market_install_cancel,
            native::native_call,
            service::hotkey::reload_hotkeys,
            service::hotkey::set_feature_hotkey,
            toolbox::catalog::toolbox_catalog,
            toolbox::prefs::set_feature_enabled,
            toolbox::run::run_feature,
            quick_input::quick_input_stage,
            toolbox::run::hidden_windows,
            toolbox::run::restore_hidden_window,
            launcher::launcher_apps,
            launcher::launcher_launch_app,
            launcher::launcher_pick_app,
            launcher::launcher_add_app,
            launcher::launcher_remove_manual_app,
            launcher::launcher_set_app_pinned,
            launcher::launcher_set_pinned,
            quick_note::quick_note_load,
            quick_note::quick_note_save,
            quick_note::quick_note_dictate,
            timer::timer_schedule,
            timer::timer_cancel,
            timer::timer_get_schedule,
            script_runner::script_runtime_status,
            script_runner::script_session,
            script_runner::script_run,
            script_runner::script_stop,
            service::clipboard::clipboard_history_list,
            service::clipboard::clipboard_history_text,
            service::clipboard::clipboard_history_copy,
            service::clipboard::clipboard_history_set_pinned,
            service::clipboard::clipboard_history_remove,
            service::clipboard::clipboard_history_clear,
            service::clipboard::close_clipboard_window,
            system_info::system_info_snapshot,
            system_info::network_test::network_speed_test,
            updater::updater_check,
            updater::updater_download,
            updater::updater_status,
            updater::updater_cancel,
            updater::updater_install,
            dev_metrics::dev_metrics
        ])
        .setup(move |app| {
            use tauri::Manager as _;
            // 登记主线程：之后任何在主线程上建窗口的调用都会当场 panic 而不是静默卡死
            plugin_window::mark_main_thread();
            registry::scan::ensure_plugins_dir(app.handle());

            // 默认插件市场：安装包内置索引与 ZIP，启动时同步到应用数据目录。
            match market::ensure_bundled_market(app.handle()) {
                Ok(Some(dir)) => eprintln!("[Kitova] 默认插件市场已就绪: {}", dir.display()),
                Ok(None) => eprintln!("[Kitova] 安装包未包含默认插件市场资源"),
                Err(e) => eprintln!("[Kitova] 默认插件市场初始化失败: {e}"),
            }

            // 系统插件：宿主自带能力的归属插件（清单 + 说明页在编译期内嵌，
            // 启动时物化到 appdata）。必须早于注册表首扫
            match system_plugin::ensure(app.handle()) {
                Ok(dir) => eprintln!("[Kitova] 系统插件已就绪: {}", dir.display()),
                Err(e) => eprintln!("[Kitova] 系统插件物化失败（工具箱将使用内嵌清单兜底）: {e}"),
            }

            // 插件注册表首扫：必须先于热键注册（热键依赖注册表）
            match app.state::<PluginRegistry>().refresh(app.handle()) {
                Ok(n) => eprintln!("[Kitova] 插件注册表已加载：{n} 个插件"),
                Err(e) => eprintln!("[Kitova] 插件注册表初始化失败: {e}"),
            }
            launcher_provider::start_background_providers(app.handle().clone());
            dynamic_features::start_background_features(app.handle().clone());
            native::start_background_sidecars(app.handle().clone());

            // 启动后台服务（失败不影响宿主启动）
            let services: [&dyn Service; 2] = [
                &service::hotkey::HotkeyService,
                &service::clipboard::ClipboardService,
            ];
            service::start_all(app.handle(), &services);

            // 计时器后台线程：隐藏窗口 / 宿主重启后仍要在正确时刻发出 Windows 通知
            timer::start(app.handle().clone());

            // 托盘：常驻入口；主窗口关闭后宿主仍驻留。
            //
            // 只有托盘真的建起来了才允许改「关闭」的语义 —— 否则用户唯一的退出入口
            // （托盘菜单里的「退出 Kitova」）不存在，窗口关不掉、程序退不出，
            // 只能去任务管理器结束进程。
            match tray::setup(app.handle()) {
                Ok(()) => app.state::<main_window::MainWindowState>().enable_tray(),
                Err(e) => {
                    eprintln!("[Kitova] 托盘初始化失败，关闭按钮保持退出行为: {e}");
                    if minimized {
                        main_window::request_show(app.handle());
                    }
                }
            }

            // 记录「最近用过的外部窗口」：工具箱的置顶/隐藏作用于它，
            // 而不是点击那一刻的前台窗口（那时前台是 Kitova 自己）
            platform::win32::start_foreground_watch();

            // 「隐藏窗口」的记录必须落盘：SW_HIDE 之后窗口从任务栏和 Alt-Tab 都消失，
            // 记录只放内存的话，重启宿主就等于把用户的窗口永久弄丢
            match app.path().app_data_dir() {
                Ok(dir) => toolbox::hidden::init(dir.join("hidden-windows.json")),
                Err(e) => eprintln!("[Kitova] 取不到应用数据目录，隐藏窗口记录只存内存: {e}"),
            }

            plugin_manager::start_plugins_watcher(app.handle().clone());
            if minimized {
                launcher::warm_icons_from_disk(app.handle().clone());
            } else {
                launcher::warm_cache(app.handle().clone());
            }
            Ok(())
        })
        .build(context)
        .expect("Kitova 启动失败")
        .run(|app_handle, event| {
            use tauri::Manager as _;
            if let tauri::RunEvent::ExitRequested {
                code: None,
                ref api,
                ..
            } = event
            {
                if app_handle
                    .state::<main_window::MainWindowState>()
                    .has_tray()
                {
                    api.prevent_exit();
                }
            }
            if let tauri::RunEvent::Exit = event {
                // 先把退出标志立起来：后台轮询线程据此结束自己，
                // 不再在退出过程中继续读注册表 / 叫醒 CPU
                shutdown::begin();
                app_handle.state::<timer::TimerService>().shutdown();
                webview_cache::cleanup_pending_on_exit(app_handle);

                // 描边写在目标窗口的 DWM 属性上，退出时不会自己消失，必须先还原
                platform::win32::clear_highlights();

                // 停止后台服务
                let services: [&dyn Service; 2] = [
                    &service::hotkey::HotkeyService,
                    &service::clipboard::ClipboardService,
                ];
                service::stop_all(app_handle, &services);

                // 回收全部原生 sidecar 子进程
                app_handle.state::<NativeManager>().kill_all();
                app_handle.state::<script_runner::ScriptRunner>().shutdown();
            }
        });
}
