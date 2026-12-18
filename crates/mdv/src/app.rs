//! The viewer window: a tao window holding a wry web view (WebView2 on
//! Windows) that shows documents served by `mdv_core::server`.

use std::borrow::Cow;
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Instant;

use mdv_core::server::{self, Settings, Target};
use mdv_core::{our_url_path, paths, urlpath, Mode, Theme};
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::window::{Fullscreen, Window, WindowBuilder};
use wry::{
    http, DragDropEvent, NewWindowResponse, PageLoadEvent, RequestAsyncResponder, WebContext, WebView, WebViewBuilder,
};

use crate::platform;
use crate::selftest::SelfTest;
use crate::state::State;
use crate::watch::{Change, Watcher};

pub struct Options {
    /// Absolute path of a Markdown file or a folder (shows its README).
    pub document: PathBuf,
    pub theme: Option<Theme>,
    pub wide: Option<bool>,
    /// Run the automated check and write the results into this folder.
    pub self_test: Option<PathBuf>,
    pub started: Instant,
}

#[derive(Debug)]
pub enum UserEvent {
    /// A message from the page script (`window.ipc.postMessage`).
    Ipc(String),
    Changed(Change),
    Title(String),
    /// The web view started showing this URL.
    Loading(String),
    Dropped(Vec<PathBuf>),
    /// The self-test screenshot is written.
    Captured(Result<(), String>),
}

struct Viewer {
    window: Window,
    webview: WebView,
    settings: Arc<RwLock<Settings>>,
    /// What was on disk when we started, to save only what this window changed.
    saved: State,
    state: State,
    document: PathBuf,
    watcher: Watcher,
    proxy: EventLoopProxy<UserEvent>,
    self_test: Option<SelfTest>,
}

pub fn run(opts: Options) -> ! {
    let saved = State::load();
    let mut state = saved.clone();
    let theme = opts.theme.unwrap_or(saved.theme);
    let wide = opts.wide.unwrap_or(saved.wide);
    let effective = theme.resolve(platform::system_prefers_dark());
    let (r, g, b) = effective.background();

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    // Fit the remembered size on the current screen.
    let mut size = LogicalSize::new(state.width, state.height);
    if let Some(monitor) = event_loop.primary_monitor() {
        let screen = monitor.size().to_logical::<f64>(monitor.scale_factor());
        size.width = size.width.min(screen.width * 0.94).max(360.0);
        size.height = size.height.min(screen.height * 0.9).max(240.0);
    }
    state.width = size.width;
    state.height = size.height;

    let builder = WindowBuilder::new()
        .with_title(window_title(&server::display_name(&opts.document)))
        .with_inner_size(size)
        .with_min_inner_size(LogicalSize::new(320.0, 200.0))
        .with_background_color((r, g, b, 255))
        .with_theme(Some(tao_theme(effective)))
        .with_visible(false);
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows};
        match tao::window::Icon::from_resource(1, None) {
            Ok(icon) => builder
                .with_window_icon(Some(icon.clone()))
                .with_taskbar_icon(Some(icon)),
            Err(_) => builder,
        }
    };
    let window = match builder.build(&event_loop) {
        Ok(w) => w,
        Err(e) => fail(&format!("cannot create a window: {e}")),
    };
    set_title_bar(&window, effective);
    fit_on_screen(&window);
    // Show the (theme-coloured) window right away; the page follows.
    window.set_visible(true);
    if saved.maximized {
        window.set_maximized(true);
    }
    window.set_focus();
    bring_to_front(&window);
    let t_window = opts.started.elapsed();

    let settings = Arc::new(RwLock::new(Settings {
        theme,
        user_css: paths::user_css(),
        wide,
    }));
    let webview = match create_webview(&window, &opts.document, (r, g, b), &settings, &proxy) {
        Ok(w) => w,
        Err(e) => fail(&e),
    };
    #[cfg(windows)]
    if (saved.zoom - 1.0).abs() > 0.001 {
        let _ = webview.zoom(saved.zoom);
    }
    let t_webview = opts.started.elapsed();

    let document = resolve_document(&opts.document);
    let style = paths::config_dir().map(|d| d.join("style.css"));
    let watch_proxy = proxy.clone();
    let watcher = Watcher::spawn(document.clone(), style, move |change| {
        let _ = watch_proxy.send_event(UserEvent::Changed(change));
    });

    let self_test = opts
        .self_test
        .map(|dir| SelfTest::new(dir, document.clone(), opts.started, t_window, t_webview));

    let mut viewer = Viewer {
        window,
        webview,
        settings,
        saved,
        state,
        document,
        watcher,
        proxy,
        self_test,
    };

    event_loop.run(move |event, _, control_flow| {
        if *control_flow != ControlFlow::Exit && !matches!(*control_flow, ControlFlow::ExitWithCode(_)) {
            *control_flow = match viewer.self_test.as_ref() {
                Some(t) => ControlFlow::WaitUntil(t.deadline()),
                None => ControlFlow::Wait,
            };
        }
        match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => {
                    viewer.save_state();
                    *control_flow = ControlFlow::Exit;
                }
                WindowEvent::Resized(_) => viewer.remember_size(),
                _ => {}
            },
            Event::UserEvent(event) => {
                if let Some(exit) = viewer.on_event(event) {
                    *control_flow = exit;
                }
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                if let Some(t) = viewer.self_test.as_mut() {
                    if Instant::now() >= t.deadline() {
                        *control_flow = ControlFlow::ExitWithCode(t.fail("timed out"));
                    }
                }
            }
            _ => {}
        }
    })
}

fn create_webview(
    window: &Window,
    document: &Path,
    background: (u8, u8, u8),
    settings: &Arc<RwLock<Settings>>,
    proxy: &EventLoopProxy<UserEvent>,
) -> Result<WebView, String> {
    let mut errors = Vec::new();
    // The shared profile folder makes later windows start faster. If it
    // cannot be used (another program holds it with other options), fall
    // back to a private one rather than failing.
    for data_dir in [
        paths::webview_data_dir(),
        paths::data_dir().map(|d| d.join(format!("WebView2-{}", std::process::id()))),
    ] {
        let mut context = WebContext::new(data_dir);
        match build_webview(window, &mut context, document, background, settings, proxy) {
            Ok(webview) => return Ok(webview),
            Err(e) => errors.push(webview_error(e)),
        }
    }
    Err(errors.into_iter().next().unwrap_or_default())
}

fn build_webview(
    window: &Window,
    context: &mut WebContext,
    document: &Path,
    (r, g, b): (u8, u8, u8),
    settings: &Arc<RwLock<Settings>>,
    proxy: &EventLoopProxy<UserEvent>,
) -> wry::Result<WebView> {
    let protocol_settings = settings.clone();
    let ipc = proxy.clone();
    let title = proxy.clone();
    let loading = proxy.clone();
    let dropped = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(context)
        .with_url(mdv_core::document_url(document))
        .with_background_color((r, g, b, 255))
        .with_asynchronous_custom_protocol(mdv_core::SCHEME.into(), move |_id, request, responder| {
            serve(request, responder, &protocol_settings);
        })
        .with_ipc_handler(move |request: http::Request<String>| {
            let _ = ipc.send_event(UserEvent::Ipc(request.into_body()));
        })
        // Only our own pages load in the window; links are handled by the
        // page script, which asks us to open them elsewhere.
        .with_navigation_handler(|url| our_url_path(&url).is_some())
        .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
        .with_download_started_handler(|_, _| false)
        .with_document_title_changed_handler(move |t| {
            let _ = title.send_event(UserEvent::Title(t));
        })
        .with_on_page_load_handler(move |event, url| {
            if matches!(event, PageLoadEvent::Started) {
                let _ = loading.send_event(UserEvent::Loading(url));
            }
        })
        .with_drag_drop_handler(move |event| {
            if let DragDropEvent::Drop { paths, .. } = event {
                let _ = dropped.send_event(UserEvent::Dropped(paths));
            }
            true
        })
        .with_hotkeys_zoom(true)
        .with_devtools(cfg!(debug_assertions) || std::env::var_os("MDV_DEVTOOLS").is_some())
        .with_focused(true);

    #[cfg(windows)]
    {
        use wry::{ScrollBarStyle, WebViewBuilderExtWindows};
        // Must match mdv-pdf: processes sharing the profile folder must use
        // identical browser options.
        builder
            .with_additional_browser_args(paths::WEBVIEW2_BROWSER_ARGS)
            .with_scroll_bar_style(ScrollBarStyle::FluentOverlay)
            .build(window)
    }
    #[cfg(target_os = "linux")]
    {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window.default_vbox().ok_or(wry::Error::UnsupportedWindowHandle)?;
        builder.build_gtk(vbox)
    }
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        builder.build(window)
    }
}

/// Answer a request from the page through the shared core handler. Local
/// files (images…) are read on a worker thread so a slow disk cannot stall
/// the window.
fn serve(request: http::Request<Vec<u8>>, responder: RequestAsyncResponder, settings: &Arc<RwLock<Settings>>) {
    let uri = request.uri().to_string();
    let Some(path) = our_url_path(&uri).map(str::to_owned) else {
        responder.respond(to_http(server::Response {
            status: 400,
            content_type: "text/plain".into(),
            headers: Vec::new(),
            body: Cow::Borrowed(b"bad request"),
        }));
        return;
    };
    let settings = settings.read().map(|s| s.clone()).unwrap_or_default();
    if matches!(server::classify(&path), Target::File(_)) {
        std::thread::spawn(move || responder.respond(to_http(server::respond(&path, Mode::View, &settings))));
    } else {
        responder.respond(to_http(server::respond(&path, Mode::View, &settings)));
    }
}

fn to_http(r: server::Response) -> http::Response<Cow<'static, [u8]>> {
    let mut builder = http::Response::builder()
        .status(r.status)
        .header(http::header::CONTENT_TYPE, r.content_type.as_ref());
    for (name, value) in &r.headers {
        builder = builder.header(*name, value.as_ref());
    }
    builder
        .body(r.body)
        .unwrap_or_else(|_| http::Response::new(Cow::Borrowed(&b""[..])))
}

impl Viewer {
    /// Handle one of our events; `Some` ends the program.
    fn on_event(&mut self, event: UserEvent) -> Option<ControlFlow> {
        match event {
            UserEvent::Ipc(message) => return self.on_message(&message),
            UserEvent::Changed(Change::Document) => {
                let _ = self.webview.evaluate_script("window.mdv && window.mdv.reload()");
            }
            UserEvent::Changed(Change::Style) => {
                if let Ok(mut s) = self.settings.write() {
                    s.user_css = paths::user_css();
                }
                let _ = self.webview.evaluate_script("location.reload()");
            }
            UserEvent::Title(title) => self.window.set_title(&window_title(&title)),
            UserEvent::Loading(url) => {
                if let Some(path) = our_url_path(&url).and_then(urlpath::url_path_to_path) {
                    self.document = resolve_document(&path);
                    self.watcher.watch(self.document.clone());
                }
            }
            UserEvent::Dropped(paths) => {
                if let Some(path) = paths.into_iter().find(|p| is_document(p)) {
                    self.navigate(&path);
                }
            }
            UserEvent::Captured(result) => {
                if let Some(t) = self.self_test.as_mut() {
                    return t.captured(result, &self.webview).map(ControlFlow::ExitWithCode);
                }
            }
        }
        None
    }

    fn on_message(&mut self, message: &str) -> Option<ControlFlow> {
        let mut parts = message.split('\t');
        match parts.next().unwrap_or("") {
            "ready" => {
                let stats = parts.next().unwrap_or("{}");
                if let Some(t) = self.self_test.as_mut() {
                    let proxy = self.proxy.clone();
                    return t
                        .ready(stats, &self.webview, move |r| {
                            let _ = proxy.send_event(UserEvent::Captured(r));
                        })
                        .map(ControlFlow::ExitWithCode);
                }
            }
            "reloaded" => {
                let stats = parts.next().unwrap_or("{}");
                if let Some(t) = self.self_test.as_mut() {
                    return t.reloaded(stats).map(ControlFlow::ExitWithCode);
                }
            }
            "theme" => {
                let pref = parts.next().and_then(Theme::parse);
                let effective = parts.next().and_then(Theme::parse);
                if let (Some(pref), Some(effective)) = (pref, effective) {
                    self.set_theme(pref, effective);
                    if let Some(t) = self.self_test.as_mut() {
                        return t.theme_changed(pref, effective).map(ControlFlow::ExitWithCode);
                    }
                }
            }
            "wide" => {
                let on = parts.next() == Some("1");
                if let Ok(mut s) = self.settings.write() {
                    s.wide = on;
                }
                if self.self_test.is_none() {
                    self.state.wide = on;
                    self.state.save(&self.saved);
                    self.saved.wide = on;
                }
            }
            "open" => {
                let url = parts.next().unwrap_or("");
                let kind = parts.next().unwrap_or("");
                self.open(url, kind);
            }
            "open-dialog" => {
                let start = self.document.parent().map(Path::to_path_buf);
                if let Some(path) = platform::open_file_dialog(window_handle(&self.window), start.as_deref()) {
                    self.navigate(&path);
                }
            }
            "fullscreen" => {
                let full = self.window.fullscreen().is_some();
                self.window
                    .set_fullscreen(if full { None } else { Some(Fullscreen::Borderless(None)) });
            }
            "close" => {
                self.save_state();
                return Some(ControlFlow::Exit);
            }
            _ => {}
        }
        None
    }

    fn set_theme(&mut self, pref: Theme, effective: Theme) {
        if let Ok(mut s) = self.settings.write() {
            s.theme = pref;
        }
        let (r, g, b) = effective.background();
        self.window.set_background_color(Some((r, g, b, 255)));
        let _ = self.webview.set_background_color((r, g, b, 255));
        self.window.set_theme(Some(tao_theme(effective)));
        set_title_bar(&self.window, effective);
        if self.state.theme != pref && self.self_test.is_none() {
            // Save right away so the next window opens with this theme.
            self.state.theme = pref;
            self.state.save(&self.saved);
            self.saved.theme = pref;
        }
    }

    /// Show another document in this window.
    fn navigate(&mut self, path: &Path) {
        let path = std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf());
        let _ = self.webview.load_url(&mdv_core::document_url(&path));
    }

    /// A link the page did not handle itself.
    fn open(&mut self, url: &str, kind: &str) {
        if let Some(path) = our_url_path(url).and_then(urlpath::url_path_to_path) {
            if kind == "window" {
                let _ =
                    platform::spawn_detached(&[OsString::from("--child"), OsString::from("--"), path.into_os_string()]);
            } else {
                open_local(&path);
            }
            return;
        }
        let lower = url.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:") {
            platform::shell_open(OsStr::new(url));
        } else if let Some(path) = file_url_to_path(url) {
            if is_document(&path) && path.exists() {
                if kind == "window" {
                    let _ = platform::spawn_detached(&[
                        OsString::from("--child"),
                        OsString::from("--"),
                        path.into_os_string(),
                    ]);
                } else {
                    self.navigate(&path);
                }
            } else {
                open_local(&path);
            }
        }
        // Anything else (javascript:, custom app schemes…) is ignored.
    }

    fn remember_size(&mut self) {
        if self.window.is_maximized() || self.window.fullscreen().is_some() || self.window.is_minimized() {
            return;
        }
        let size = self.window.inner_size().to_logical::<f64>(self.window.scale_factor());
        if size.width >= 200.0 && size.height >= 150.0 {
            self.state.width = size.width;
            self.state.height = size.height;
        }
    }

    fn save_state(&mut self) {
        if self.self_test.is_some() {
            return;
        }
        self.state.maximized = self.window.is_maximized();
        #[cfg(windows)]
        {
            use wry::WebViewExtWindows;
            let mut zoom = 1.0f64;
            if unsafe { self.webview.controller().ZoomFactor(&mut zoom) }.is_ok() && zoom.is_finite() {
                self.state.zoom = (zoom * 100.0).round() / 100.0;
            }
        }
        self.state.save(&self.saved);
    }
}

/// A folder shows its README; anything else is shown as given.
fn resolve_document(path: &Path) -> PathBuf {
    if path.is_dir() {
        server::readme_in(path).unwrap_or_else(|| path.to_path_buf())
    } else {
        path.to_path_buf()
    }
}

/// Something we render (rather than hand to another program).
pub fn is_document(path: &Path) -> bool {
    path.is_dir() || urlpath::has_markdown_extension(path) || urlpath::mime_for(path).is_none()
}

/// Files that could run code if "opened": show them in Explorer instead.
fn is_dangerous(path: &Path) -> bool {
    const RISKY: &str = "\
        exe com scr pif bat cmd ps1 psm1 psd1 ps1xml vbs vbe js jse wsf wsh ws msc msi msp mst hta cpl \
        lnk url reg inf scf jar dll sys ocx chm appx appxbundle msix msixbundle appinstaller application \
        appref-ms gadget settingcontent-ms library-ms search-ms searchconnector-ms website xll iqy slk \
        py pyw pyc rb pl sh bash vb wsc sct diagcab diagpkg mof";
    match path.extension().and_then(OsStr::to_str) {
        Some(ext) => RISKY.split_ascii_whitespace().any(|r| r.eq_ignore_ascii_case(ext)),
        None => false,
    }
}

fn open_local(path: &Path) {
    if !path.exists() {
        return;
    }
    if path.is_dir() || is_dangerous(path) {
        platform::reveal_in_explorer(path);
    } else {
        platform::shell_open(path.as_os_str());
    }
}

/// `file:///C:/x/y.md` → `C:\x\y.md` (also `C:/x` written as a link).
fn file_url_to_path(url: &str) -> Option<PathBuf> {
    let rest = if url.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:")) {
        let r = &url[5..];
        let r = r.strip_prefix("//").unwrap_or(r);
        r.strip_prefix("localhost").unwrap_or(r)
    } else if cfg!(windows) && url.len() > 2 && url.as_bytes()[1] == b':' && url.as_bytes()[0].is_ascii_alphabetic() {
        url
    } else {
        return None;
    };
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let decoded = urlpath::percent_decode(rest)?;
    if cfg!(windows) {
        let trimmed = decoded.trim_start_matches('/');
        if trimmed.as_bytes().get(1) == Some(&b':') {
            Some(PathBuf::from(trimmed.replace('/', "\\")))
        } else if !trimmed.is_empty() {
            Some(PathBuf::from(format!("\\\\{}", trimmed.replace('/', "\\"))))
        } else {
            None
        }
    } else {
        Some(PathBuf::from(decoded))
    }
}

fn window_title(name: &str) -> String {
    format!("{name} - mdv")
}

fn tao_theme(theme: Theme) -> tao::window::Theme {
    if theme.is_dark() {
        tao::window::Theme::Dark
    } else {
        tao::window::Theme::Light
    }
}

fn window_handle(window: &Window) -> Option<isize> {
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        Some(window.hwnd())
    }
    #[cfg(not(windows))]
    {
        let _ = window;
        None
    }
}

fn set_title_bar(window: &Window, theme: Theme) {
    if let Some(hwnd) = window_handle(window) {
        platform::set_title_bar(hwnd, theme.background(), theme.foreground(), theme.is_dark());
    }
}

/// Keep the window inside the usable part of its monitor: a remembered size
/// from a bigger screen, or the default position, could put its bottom under
/// the taskbar.
fn fit_on_screen(window: &Window) {
    let Some((left, top, right, bottom)) = window_handle(window).and_then(platform::work_area) else {
        return;
    };
    let Ok(pos) = window.outer_position() else {
        return;
    };
    let outer = window.outer_size();
    let (max_w, max_h) = ((right - left).max(1) as u32, (bottom - top).max(1) as u32);
    if outer.width > max_w || outer.height > max_h {
        let inner = window.inner_size();
        let w = inner.width.saturating_sub(outer.width.saturating_sub(max_w));
        let h = inner.height.saturating_sub(outer.height.saturating_sub(max_h));
        window.set_inner_size(PhysicalSize::new(w.max(320), h.max(200)));
    }
    let outer = window.outer_size();
    let x = pos.x.min(right - outer.width as i32).max(left);
    let y = pos.y.min(bottom - outer.height as i32).max(top);
    if (x, y) != (pos.x, pos.y) {
        window.set_outer_position(PhysicalPosition::new(x, y));
    }
}

fn bring_to_front(window: &Window) {
    if let Some(hwnd) = window_handle(window) {
        platform::bring_to_front(hwnd);
    }
}

fn webview_error(e: wry::Error) -> String {
    let text = e.to_string();
    if text.contains("80070002") {
        "Microsoft Edge WebView2 Runtime is not installed.\n\
         Get it from https://developer.microsoft.com/microsoft-edge/webview2/"
            .into()
    } else {
        format!("cannot start the web view: {text}")
    }
}

fn fail(message: &str) -> ! {
    platform::message_box(&format!("mdv: {message}"), true);
    std::process::exit(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_urls() {
        if cfg!(windows) {
            assert_eq!(
                file_url_to_path("file:///C:/a%20b/c.md"),
                Some(PathBuf::from(r"C:\a b\c.md"))
            );
            assert_eq!(
                file_url_to_path("file://server/share/x.md"),
                Some(PathBuf::from(r"\\server\share\x.md"))
            );
            assert_eq!(file_url_to_path("C:/x.md"), Some(PathBuf::from(r"C:\x.md")));
        } else {
            assert_eq!(
                file_url_to_path("file:///home/a%20b/c.md#x"),
                Some(PathBuf::from("/home/a b/c.md"))
            );
        }
        assert_eq!(file_url_to_path("https://example.com"), None);
    }

    #[test]
    fn risky_files_are_not_run() {
        assert!(is_dangerous(Path::new("setup.EXE")));
        assert!(is_dangerous(Path::new("x.ps1")));
        assert!(!is_dangerous(Path::new("photo.png")));
        assert!(!is_dangerous(Path::new("report.pdf")));
        assert!(is_document(Path::new("notes.md")));
        assert!(is_document(Path::new("notes.txt")));
        assert!(!is_document(Path::new("photo.png")));
    }
}
