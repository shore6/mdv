//! PDF output on Windows: the documents are loaded into a hidden WebView2 (the
//! same engine and page as the viewer) and printed with Chromium's
//! `Page.printToPDF`, which also writes bookmarks and a tagged PDF. Old
//! WebView2 runtimes fall back to `ICoreWebView2_7::PrintToPdf`.

use std::borrow::Cow;
use std::path::Path;
use std::time::{Duration, Instant};

use mdv_core::print::{self, PrintOptions};
use mdv_core::server::{self, Settings};
use mdv_core::{our_url_path, paths, Mode};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy};
use tao::platform::run_return::EventLoopExtRunReturn;
use tao::platform::windows::WindowBuilderExtWindows;
use tao::window::WindowBuilder;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2, ICoreWebView2Environment, ICoreWebView2Environment6, ICoreWebView2_7,
    COREWEBVIEW2_PRINT_ORIENTATION_LANDSCAPE,
};
use webview2_com::{CallDevToolsProtocolMethodCompletedHandler, PrintToPdfCompletedHandler};
use windows_core::{Interface, HSTRING};
use wry::{http, ScrollBarStyle, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows, WebViewExtWindows};

use crate::{write_file, Job};

enum Msg {
    /// The page has finished rendering (fonts, images, highlighting, math).
    Ready,
    /// `Page.printToPDF` answered.
    Printed(Result<Vec<u8>, String>),
    /// The fallback printer (which writes the file itself) finished.
    PrintedToFile(Result<(), String>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Loading,
    Printing,
    Done,
}

type Report<'a> = &'a mut dyn FnMut(&Job, Result<usize, String>, Duration);

struct Run<'a> {
    jobs: &'a [Job],
    webview: &'a WebView,
    proxy: EventLoopProxy<Msg>,
    params: String,
    options: &'a PrintOptions,
    timeout: Duration,
    index: usize,
    phase: Phase,
    started: Instant,
    deadline: Instant,
    /// `Page.printToPDF` failed once: use the fallback for the rest.
    use_fallback: bool,
    report: Report<'a>,
}

pub fn print_all(
    jobs: &[Job],
    settings: &Settings,
    options: &PrintOptions,
    timeout: Duration,
    report: Report,
) -> Result<(), String> {
    if jobs.is_empty() {
        return Ok(());
    }
    let mut event_loop = EventLoopBuilder::<Msg>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let window = WindowBuilder::new()
        .with_title("mdv-pdf")
        .with_visible(false)
        .with_inner_size(LogicalSize::new(1000.0, 1300.0))
        .with_drag_and_drop(false)
        .build(&event_loop)
        .map_err(|e| format!("cannot create a window: {e}"))?;

    let mut context = WebContext::new(paths::webview_data_dir());
    let protocol_settings = settings.clone();
    let ipc_proxy = proxy.clone();
    let (r, g, b) = settings.theme.resolve(false).background();
    // Browser options must match the viewer's: both share one profile folder.
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_additional_browser_args(paths::WEBVIEW2_BROWSER_ARGS)
        .with_scroll_bar_style(ScrollBarStyle::FluentOverlay)
        .with_background_color((r, g, b, 255))
        .with_custom_protocol(mdv_core::SCHEME.into(), move |_id, request| {
            serve(&request.uri().to_string(), &protocol_settings)
        })
        .with_ipc_handler(move |request: http::Request<String>| {
            if request.body().starts_with("ready") {
                let _ = ipc_proxy.send_event(Msg::Ready);
            }
        })
        .with_navigation_handler(|url| our_url_path(&url).is_some())
        .with_download_started_handler(|_, _| false)
        .with_url(mdv_core::document_url(&jobs[0].input))
        .build(&window)
        .map_err(webview_error)?;

    let now = Instant::now();
    let mut run = Run {
        jobs,
        webview: &webview,
        proxy,
        params: options.cdp_params(settings.theme),
        options,
        timeout,
        index: 0,
        phase: Phase::Loading,
        started: now,
        deadline: now + timeout,
        use_fallback: false,
        report,
    };

    event_loop.run_return(|event, _, control_flow| {
        match event {
            Event::UserEvent(Msg::Ready) if run.phase == Phase::Loading && run.showing_current_job() => {
                run.print();
            }
            Event::UserEvent(Msg::Printed(result)) if run.phase == Phase::Printing => match result {
                Ok(pdf) => {
                    let written = write_file(&run.jobs[run.index].output, &pdf);
                    run.finish(written);
                }
                Err(e) if !run.use_fallback => {
                    run.use_fallback = true;
                    if let Err(e2) = run.print_with_fallback() {
                        run.finish(Err(format!("{e}; {e2}")));
                    }
                }
                Err(e) => run.finish(Err(e)),
            },
            Event::UserEvent(Msg::PrintedToFile(result)) if run.phase == Phase::Printing => {
                let output = &run.jobs[run.index].output;
                let size = std::fs::metadata(output).map(|m| m.len() as usize).unwrap_or(0);
                run.finish(result.map(|()| size));
            }
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => match run.phase {
                Phase::Loading => {
                    eprintln!(
                        "mdv-pdf: {}: the page did not finish loading in time; printing it as it is",
                        run.jobs[run.index].input.display()
                    );
                    run.print();
                }
                Phase::Printing => run.finish(Err("timed out while printing".into())),
                Phase::Done => {}
            },
            _ => {}
        }
        *control_flow = if run.phase == Phase::Done {
            ControlFlow::Exit
        } else {
            ControlFlow::WaitUntil(run.deadline)
        };
    });

    drop(webview);
    drop(window);
    Ok(())
}

impl Run<'_> {
    /// The ready message came from the page of the current job (and not from a
    /// page that was still loading when we moved on).
    fn showing_current_job(&self) -> bool {
        let want = mdv_core::document_url(&self.jobs[self.index].input);
        match self.webview.url() {
            Ok(url) => our_url_path(&url) == our_url_path(&want),
            Err(_) => true,
        }
    }

    fn print(&mut self) {
        self.phase = Phase::Printing;
        self.deadline = Instant::now() + self.timeout;
        let result = if self.use_fallback {
            self.print_with_fallback()
        } else {
            self.print_with_devtools()
        };
        if let Err(e) = result {
            self.finish(Err(e));
        }
    }

    fn print_with_devtools(&self) -> Result<(), String> {
        let proxy = self.proxy.clone();
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |result, json| {
            let msg = match result {
                Ok(()) => print::decode_cdp_pdf(&json),
                Err(e) => Err(format!("Page.printToPDF failed: {} {json}", e.message())),
            };
            let _ = proxy.send_event(Msg::Printed(msg));
            Ok(())
        }));
        let webview: ICoreWebView2 = self.webview.webview();
        unsafe {
            webview.CallDevToolsProtocolMethod(
                &HSTRING::from("Page.printToPDF"),
                &HSTRING::from(self.params.as_str()),
                &handler,
            )
        }
        .map_err(|e| format!("cannot start printing: {}", e.message()))
    }

    /// `ICoreWebView2_7::PrintToPdf`: no bookmarks or page numbers, but works
    /// on runtimes where the DevTools protocol is unavailable.
    fn print_with_fallback(&self) -> Result<(), String> {
        let o = self.options;
        let output = &self.jobs[self.index].output;
        let proxy = self.proxy.clone();
        let webview: ICoreWebView2 = self.webview.webview();
        let env: ICoreWebView2Environment = self.webview.environment();
        unsafe {
            let wv7: ICoreWebView2_7 = webview
                .cast()
                .map_err(|_| "this WebView2 runtime cannot print to PDF; please update it".to_string())?;
            let env6: ICoreWebView2Environment6 = env
                .cast()
                .map_err(|_| "this WebView2 runtime cannot print to PDF; please update it".to_string())?;
            let s = env6.CreatePrintSettings().map_err(|e| e.message())?;
            let set = || -> windows_core::Result<()> {
                if o.landscape {
                    s.SetOrientation(COREWEBVIEW2_PRINT_ORIENTATION_LANDSCAPE)?;
                }
                s.SetPageWidth(o.paper.0)?;
                s.SetPageHeight(o.paper.1)?;
                s.SetMarginTop(o.margins[0])?;
                s.SetMarginRight(o.margins[1])?;
                s.SetMarginBottom(o.margins[2])?;
                s.SetMarginLeft(o.margins[3])?;
                s.SetScaleFactor(o.scale)?;
                s.SetShouldPrintBackgrounds(true)?;
                s.SetShouldPrintHeaderAndFooter(false)?;
                Ok(())
            };
            set().map_err(|e| e.message())?;
            let handler = PrintToPdfCompletedHandler::create(Box::new(move |result, ok| {
                let msg = match result {
                    Ok(()) if ok => Ok(()),
                    Ok(()) => Err("printing failed".to_string()),
                    Err(e) => Err(e.message()),
                };
                let _ = proxy.send_event(Msg::PrintedToFile(msg));
                Ok(())
            }));
            wv7.PrintToPdf(&HSTRING::from(output.as_path()), &s, &handler)
                .map_err(|e| format!("cannot start printing: {}", e.message()))
        }
    }

    /// Report the current job and move on to the next one.
    fn finish(&mut self, result: Result<usize, String>) {
        (self.report)(&self.jobs[self.index], result, self.started.elapsed());
        self.index += 1;
        if self.index >= self.jobs.len() {
            self.phase = Phase::Done;
            return;
        }
        self.phase = Phase::Loading;
        self.started = Instant::now();
        self.deadline = self.started + self.timeout;
        if let Err(e) = self
            .webview
            .load_url(&mdv_core::document_url(&self.jobs[self.index].input))
        {
            self.finish(Err(format!("cannot load the document: {e}")));
        }
    }
}

/// Answer a request from the page through the shared core handler.
fn serve(uri: &str, settings: &Settings) -> http::Response<Cow<'static, [u8]>> {
    let r = match our_url_path(uri) {
        Some(path) => server::respond(path, Mode::Print, settings),
        None => server::Response {
            status: 400,
            content_type: "text/plain".into(),
            headers: Vec::new(),
            body: Cow::Borrowed(b"bad request"),
        },
    };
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

pub fn webview_error(e: wry::Error) -> String {
    let text = e.to_string();
    // 0x80070002: no WebView2 runtime installed.
    if text.contains("80070002") || text.to_ascii_lowercase().contains("cannot find the file") {
        "Microsoft Edge WebView2 Runtime is not installed. Get it from \
         https://developer.microsoft.com/microsoft-edge/webview2/"
            .into()
    } else {
        format!("cannot start WebView2: {text}")
    }
}

/// Open a file with its default application.
pub fn shell_open(path: &Path) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(path);
    unsafe {
        ShellExecuteW(None, &HSTRING::from("open"), &file, None, None, SW_SHOWNORMAL);
    }
}
