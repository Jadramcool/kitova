//! WebView 运行期导航的 URL 归一化。
//!
//! `WebviewWindowBuilder` 会替 Windows 把 `plugin://localhost/...` 映射为
//! `http://plugin.localhost/...`，但 `WebviewWindow::navigate()` 不会做同样的
//! 映射。所有复用窗口的导航都必须先经过这里。

fn map_navigation_url(url: &tauri::Url, windows: bool) -> Result<tauri::Url, String> {
    if windows && url.scheme() == "plugin" && url.host_str() == Some("localhost") {
        let mut mapped = format!("http://plugin.localhost{}", url.path());
        if let Some(query) = url.query() {
            mapped.push('?');
            mapped.push_str(query);
        }
        if let Some(fragment) = url.fragment() {
            mapped.push('#');
            mapped.push_str(fragment);
        }
        return tauri::Url::parse(&mapped).map_err(|error| error.to_string());
    }

    Ok(url.clone())
}

/// 返回适合传给 `WebviewWindow::navigate()` 的 URL。
///
/// Windows 上只翻译 `plugin://localhost`；非插件 URL 原样返回。其它平台保持
/// `plugin://localhost`，交给 Tauri 的跨平台自定义协议处理。
pub(crate) fn navigation_url(url: &tauri::Url) -> Result<tauri::Url, String> {
    map_navigation_url(url, cfg!(windows))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_mapping_preserves_path_query_and_fragment() {
        let source = tauri::Url::parse(
            "plugin://localhost/local-search/search%20page.html?q=a%20b&theme=dark#results",
        )
        .unwrap();
        let mapped = map_navigation_url(&source, true).unwrap();

        assert_eq!(
            mapped.as_str(),
            "http://plugin.localhost/local-search/search%20page.html?q=a%20b&theme=dark#results"
        );
        assert_eq!(mapped.path(), "/local-search/search%20page.html");
        assert_eq!(mapped.query(), Some("q=a%20b&theme=dark"));
        assert_eq!(mapped.fragment(), Some("results"));
    }

    #[test]
    fn non_windows_mapping_keeps_plugin_localhost_url() {
        let source =
            tauri::Url::parse("plugin://localhost/local-search/index.html?kt_theme=dark").unwrap();
        let mapped = map_navigation_url(&source, false).unwrap();

        assert_eq!(mapped, source);
        assert_eq!(mapped.scheme(), "plugin");
        assert_eq!(mapped.host_str(), Some("localhost"));
        assert_eq!(mapped.path(), "/local-search/index.html");
        assert_eq!(mapped.query(), Some("kt_theme=dark"));
    }

    #[test]
    fn windows_mapping_leaves_non_plugin_urls_unchanged() {
        let source =
            tauri::Url::parse("http://localhost:1420/index.html#/plugin-host?id=hello").unwrap();
        let mapped = map_navigation_url(&source, true).unwrap();

        assert_eq!(mapped, source);
    }
}
