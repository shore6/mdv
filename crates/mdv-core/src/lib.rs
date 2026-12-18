//! Shared core of `mdv` (viewer) and `mdv-pdf` (exporter): Markdown rendering,
//! the HTML page template with its themes, and request handling for web views.
//!
//! Nothing in here depends on a GUI toolkit, so both binaries stay small and
//! the rendering can be tested anywhere.

pub mod assets;
pub mod export;
pub mod highlight;
pub mod markdown;
pub mod page;
pub mod paths;
pub mod print;
pub mod server;
pub mod theme;
pub mod urlpath;

pub use markdown::{render, Rendered};
pub use page::Mode;
pub use theme::Theme;

/// The custom URL scheme documents are served from.
pub const SCHEME: &str = "mdv";

/// Origin of served pages as the web view reports it. WebView2 cannot use a
/// custom scheme directly, so wry maps `mdv://localhost/…` to
/// `http://mdv.localhost/…` there.
pub const fn origin() -> &'static str {
    if cfg!(windows) {
        "http://mdv.localhost"
    } else {
        "mdv://localhost"
    }
}

/// URL to load a document at, in the form the web view itself uses
/// (`http://mdv.localhost/C:/x.md` on Windows, `mdv://localhost/…` elsewhere).
/// wry only rewrites `mdv://` URLs given at build time, not later navigations.
pub fn document_url(path: &std::path::Path) -> String {
    format!("{}{}", origin(), urlpath::path_to_url_path(path))
}

/// If `url` is one of ours (either form), its path without query or fragment.
pub fn our_url_path(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("http://mdv.localhost")
        .or_else(|| url.strip_prefix("https://mdv.localhost"))
        .or_else(|| url.strip_prefix("mdv://localhost"))?;
    if !rest.starts_with('/') {
        return None;
    }
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    Some(&rest[..end])
}

/// Version string shown by `--version`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_our_urls() {
        assert_eq!(our_url_path("http://mdv.localhost/C:/a.md#x"), Some("/C:/a.md"));
        assert_eq!(our_url_path("mdv://localhost/a/b.md?x=1"), Some("/a/b.md"));
        assert_eq!(our_url_path("http://mdv.localhost.evil.com/a"), None);
        assert_eq!(our_url_path("https://example.com/"), None);
    }
}
