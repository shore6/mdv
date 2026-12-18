//! Per-user locations (no external crates: plain environment variables).
//!
//! | what                      | Windows                      | elsewhere                         |
//! |---------------------------|------------------------------|-----------------------------------|
//! | settings, `style.css`     | `%APPDATA%\mdv`              | `$XDG_CONFIG_HOME/mdv`            |
//! | web view cache, state     | `%LOCALAPPDATA%\mdv`         | `$XDG_CACHE_HOME/mdv`             |

use std::path::PathBuf;

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn home() -> Option<PathBuf> {
    env_dir(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
}

/// Where the user's `style.css` lives.
pub fn config_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        env_dir("APPDATA").or_else(|| home().map(|h| h.join("AppData").join("Roaming")))
    } else {
        env_dir("XDG_CONFIG_HOME").or_else(|| home().map(|h| h.join(".config")))
    };
    base.map(|b| b.join("mdv"))
}

/// Where machine-local data (web view profile, window state) lives.
pub fn data_dir() -> Option<PathBuf> {
    let base = if cfg!(windows) {
        env_dir("LOCALAPPDATA").or_else(|| home().map(|h| h.join("AppData").join("Local")))
    } else {
        env_dir("XDG_CACHE_HOME").or_else(|| home().map(|h| h.join(".cache")))
    };
    base.map(|b| b.join("mdv"))
}

/// Contents of `style.css` in the config directory, if there is one.
pub fn user_css() -> Option<String> {
    let path = config_dir()?.join("style.css");
    std::fs::read(path).ok().map(|b| crate::server::decode_text(&b))
}

/// The WebView2 user data folder shared by `mdv` and `mdv-pdf`. Sharing one
/// folder (with identical browser arguments, see [`WEBVIEW2_BROWSER_ARGS`])
/// lets every instance reuse a single running browser process, which makes
/// opening a second window much faster.
pub fn webview_data_dir() -> Option<PathBuf> {
    data_dir().map(|d| d.join("WebView2"))
}

/// Browser arguments for WebView2. Must be identical in every process that
/// uses [`webview_data_dir`], or the second one fails to start.
pub const WEBVIEW2_BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=user-gesture-required";
