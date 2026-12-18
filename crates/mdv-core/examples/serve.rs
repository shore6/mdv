//! Development helper: serve documents over plain HTTP so the page (styles,
//! scripts, live reload, print layout) can be tested in any browser.
//!
//!     cargo run -p mdv-core --example serve -- [--port 8123]
//!     open http://127.0.0.1:8123/home/me/notes/README.md?theme=dark
//!
//! Query parameters: `mode=view|print|export`, `theme=light|dark|blue|auto`,
//! `wide=1`. `GET /__print_params__?…` returns the `Page.printToPDF`
//! parameters the exporter would use (same option names as `mdv-pdf`).
//! Only for local testing: it serves any readable file to anyone who can
//! reach the port, so it only listens on 127.0.0.1.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

use mdv_core::print::PrintOptions;
use mdv_core::server::{self, Settings};
use mdv_core::{Mode, Theme};

fn main() {
    let mut port = 8123u16;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == "--port" {
            port = args.next().and_then(|p| p.parse().ok()).expect("--port <number>");
        }
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind");
    println!("listening on http://{}", listener.local_addr().unwrap());
    for stream in listener.incoming().flatten() {
        std::thread::spawn(move || {
            let _ = handle(stream);
        });
    }
}

fn handle(mut stream: TcpStream) -> std::io::Result<()> {
    let mut reader = BufReader::new(stream.try_clone()?);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    // Drain the headers.
    loop {
        let mut h = String::new();
        if reader.read_line(&mut h)? <= 2 {
            break;
        }
    }
    let target = line.split_whitespace().nth(1).unwrap_or("/");
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let param = |name: &str| {
        query
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(k, _)| *k == name)
            .map(|(_, v)| mdv_core::urlpath::percent_decode(v).unwrap_or_default())
    };

    if path == "/__print_params__" {
        let mut o = PrintOptions::default();
        if let Some(p) = param("paper") {
            o.set_paper(&p).map_err(std::io::Error::other)?;
        }
        if let Some(m) = param("margin") {
            o.set_margins(&m).map_err(std::io::Error::other)?;
        }
        o.landscape = param("landscape").is_some();
        o.page_numbers = param("no-page-numbers").is_none();
        o.outline = param("no-outline").is_none();
        if let Some(s) = param("scale") {
            o.scale = s.parse().unwrap_or(1.0);
        }
        let theme = param("theme").and_then(|t| Theme::parse(&t)).unwrap_or(Theme::Light);
        let body = o.cdp_params(theme);
        return write_response(&mut stream, 200, "application/json", &[], body.as_bytes());
    }

    let mode = match param("mode").as_deref() {
        Some("print") => Mode::Print,
        Some("export") => Mode::Export,
        _ => Mode::View,
    };
    let settings = Settings {
        theme: param("theme").and_then(|t| Theme::parse(&t)).unwrap_or_default(),
        user_css: mdv_core::paths::user_css(),
        wide: param("wide").is_some(),
    };
    let r = server::respond(path, mode, &settings);
    let headers: Vec<(&str, &str)> = r.headers.iter().map(|(k, v)| (*k, v.as_ref())).collect();
    write_response(&mut stream, r.status, &r.content_type, &headers, &r.body)
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {status} X\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (k, v) in headers {
        head.push_str(&format!("{k}: {v}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
