//! Answering web view requests: rendered documents, local files and built-in
//! assets. Shared by the viewer (`mdv`) and the exporter (`mdv-pdf`); the
//! binaries only translate to and from their web view's request types.

use std::borrow::Cow;
use std::io;
use std::path::{Path, PathBuf};

use crate::markdown::{self, Rendered};
use crate::page::{self, Mode, PageOptions};
use crate::theme::Theme;
use crate::{assets, urlpath};

/// How documents are rendered.
#[derive(Clone, Debug, Default)]
pub struct Settings {
    pub theme: Theme,
    pub user_css: Option<String>,
    pub wide: bool,
}

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub content_type: Cow<'static, str>,
    pub headers: Vec<(&'static str, Cow<'static, str>)>,
    pub body: Cow<'static, [u8]>,
}

impl Response {
    fn new(status: u16, content_type: impl Into<Cow<'static, str>>, body: impl Into<Cow<'static, [u8]>>) -> Self {
        Response {
            status,
            content_type: content_type.into(),
            headers: Vec::new(),
            body: body.into(),
        }
    }

    fn header(mut self, name: &'static str, value: impl Into<Cow<'static, str>>) -> Self {
        self.headers.push((name, value.into()));
        self
    }
}

/// What a URL path refers to.
#[derive(Debug, PartialEq, Eq)]
pub enum Target {
    Asset,
    /// Rendered as a Markdown page.
    Document(PathBuf),
    /// Served as-is.
    File(PathBuf),
    Invalid,
}

/// Classify a request path (`/C:/notes/a.md`, `/__mdv__/…`).
pub fn classify(url_path: &str) -> Target {
    if url_path.starts_with(assets::ASSET_PREFIX) {
        return Target::Asset;
    }
    let Some(path) = urlpath::url_path_to_path(url_path) else {
        return Target::Invalid;
    };
    if url_path.ends_with('/') || urlpath::has_markdown_extension(&path) || urlpath::mime_for(&path).is_none() {
        Target::Document(path)
    } else {
        Target::File(path)
    }
}

/// Answer a GET for `url_path` (the query and fragment already removed).
pub fn respond(url_path: &str, mode: Mode, settings: &Settings) -> Response {
    match classify(url_path) {
        Target::Asset => match assets::lookup(url_path) {
            Some((body, mime)) => {
                Response::new(200, mime, body).header("Cache-Control", "public, max-age=31536000, immutable")
            }
            None => not_found(),
        },
        Target::Document(path) => document(&path, mode, settings),
        Target::File(path) => match std::fs::read(&path) {
            Ok(bytes) => {
                let mime = urlpath::mime_for(&path).unwrap_or("application/octet-stream");
                Response::new(200, mime, bytes)
                    .header("X-Content-Type-Options", "nosniff")
                    // Never let a served file run script in our origin.
                    .header(
                        "Content-Security-Policy",
                        "sandbox; default-src 'none'; img-src 'self' data:; media-src 'self'; style-src 'unsafe-inline'",
                    )
            }
            Err(_) => not_found(),
        },
        Target::Invalid => Response::new(400, "text/plain; charset=utf-8", &b"bad path"[..]),
    }
}

fn not_found() -> Response {
    Response::new(404, "text/plain; charset=utf-8", &b"not found"[..])
}

fn document(path: &Path, mode: Mode, settings: &Settings) -> Response {
    let nonce = page::nonce();
    let html = match load_document(path) {
        Ok((doc_path, rendered)) => {
            // The window shows the file name; printed documents carry their heading.
            let title = match mode {
                Mode::View => display_name(&doc_path),
                Mode::Print | Mode::Export => crate::export::document_title(rendered.title.as_deref(), &doc_path),
            };
            page::build(
                &rendered,
                &PageOptions {
                    title: &title,
                    theme: settings.theme,
                    mode,
                    nonce: &nonce,
                    user_css: settings.user_css.as_deref(),
                    wide: settings.wide,
                },
            )
        }
        Err(e) => {
            let (title, message) = if e.kind() == io::ErrorKind::NotFound {
                (
                    "File not found",
                    "The file does not exist (it may have been moved or deleted).",
                )
            } else {
                ("Cannot open file", "The file could not be read.")
            };
            let page = page::error_page(
                title,
                message,
                &format!("{} ({e})", path.display()),
                settings.theme,
                &nonce,
            );
            return Response::new(404, "text/html; charset=utf-8", page.into_bytes())
                .header("Cache-Control", "no-store");
        }
    };
    Response::new(200, "text/html; charset=utf-8", html.into_bytes()).header("Cache-Control", "no-store")
}

/// The file name to show in titles.
pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Read and render a document. A directory resolves to its README.
pub fn load_document(path: &Path) -> io::Result<(PathBuf, Rendered)> {
    let path = if path.is_dir() {
        readme_in(path).ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no README in folder"))?
    } else {
        path.to_path_buf()
    };
    let bytes = std::fs::read(&path)?;
    let text = decode_text(&bytes);
    Ok((path, markdown::render(&text)))
}

/// `README.md` (or similar) inside `dir`.
pub fn readme_in(dir: &Path) -> Option<PathBuf> {
    const NAMES: &[&str] = &["readme.md", "readme.markdown", "index.md", "readme.txt", "readme"];
    let entries: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).collect();
    NAMES.iter().find_map(|want| {
        entries
            .iter()
            .find(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.eq_ignore_ascii_case(want))
            })
            .cloned()
    })
}

/// Decode a text file: UTF-8 (with or without BOM), UTF-16 with BOM, and on
/// Windows the ANSI code page (e.g. Shift_JIS) as a fallback.
pub fn decode_text(bytes: &[u8]) -> String {
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|&c| u16::from_le_bytes(c)).collect();
        return String::from_utf16_lossy(&units);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest.as_chunks::<2>().0.iter().map(|&c| u16::from_be_bytes(c)).collect();
        return String::from_utf16_lossy(&units);
    }
    match std::str::from_utf8(bytes) {
        Ok(s) => s.to_string(),
        Err(_) => ansi_fallback(bytes).unwrap_or_else(|| String::from_utf8_lossy(bytes).into_owned()),
    }
}

#[cfg(windows)]
fn ansi_fallback(bytes: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MB_ERR_INVALID_CHARS};
    if bytes.is_empty() || bytes.len() > i32::MAX as usize {
        return None;
    }
    unsafe {
        let n = MultiByteToWideChar(
            CP_ACP,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            bytes.len() as i32,
            std::ptr::null_mut(),
            0,
        );
        if n <= 0 {
            return None;
        }
        let mut wide = vec![0u16; n as usize];
        let n = MultiByteToWideChar(
            CP_ACP,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            bytes.len() as i32,
            wide.as_mut_ptr(),
            n,
        );
        if n <= 0 {
            return None;
        }
        wide.truncate(n as usize);
        Some(String::from_utf16_lossy(&wide))
    }
}

#[cfg(not(windows))]
fn ansi_fallback(_bytes: &[u8]) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_boms() {
        assert_eq!(decode_text(b"\xEF\xBB\xBFhi"), "hi");
        assert_eq!(decode_text(b"\xFF\xFEh\0i\0"), "hi");
        assert_eq!(decode_text(b"\xFE\xFF\0h\0i"), "hi");
        assert_eq!(decode_text("日本".as_bytes()), "日本");
    }

    #[test]
    fn classifies_paths() {
        assert_eq!(classify("/__mdv__/mdv.css"), Target::Asset);
        if cfg!(windows) {
            assert_eq!(classify("/C:/a/b.md"), Target::Document(PathBuf::from(r"C:\a\b.md")));
            assert_eq!(classify("/C:/a/b.png"), Target::File(PathBuf::from(r"C:\a\b.png")));
            assert_eq!(classify("/etc/x.md"), Target::Invalid);
        } else {
            assert_eq!(classify("/a/b.md"), Target::Document(PathBuf::from("/a/b.md")));
            assert_eq!(
                classify("/a/notes.txt"),
                Target::Document(PathBuf::from("/a/notes.txt"))
            );
            assert_eq!(classify("/a/b.png"), Target::File(PathBuf::from("/a/b.png")));
        }
    }

    #[test]
    fn serves_documents_files_and_assets() {
        let dir = std::env::temp_dir().join(format!("mdv-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("README.md"), "# Hello\n\n![](pic.png)\n").unwrap();
        std::fs::write(dir.join("pic.png"), b"\x89PNG").unwrap();
        let settings = Settings::default();

        let url = urlpath::path_to_url_path(&dir.join("README.md"));
        let r = respond(&url, Mode::View, &settings);
        assert_eq!(r.status, 200);
        let html = String::from_utf8(r.body.into_owned()).unwrap();
        assert!(html.contains("<title>README.md</title>"));
        assert!(html.contains("<img src=\"pic.png\""));

        let dir_url = format!("{}/", urlpath::path_to_url_path(&dir));
        assert_eq!(respond(&dir_url, Mode::View, &settings).status, 200);

        let r = respond(&urlpath::path_to_url_path(&dir.join("pic.png")), Mode::View, &settings);
        assert_eq!(r.status, 200);
        assert_eq!(r.content_type, "image/png");
        assert!(r
            .headers
            .iter()
            .any(|(k, v)| *k == "Content-Security-Policy" && v.starts_with("sandbox")));

        let r = respond(
            &urlpath::path_to_url_path(&dir.join("missing.md")),
            Mode::View,
            &settings,
        );
        assert_eq!(r.status, 404);
        assert_eq!(
            respond("/__mdv__/katex/fonts/KaTeX_Main-Regular.woff2", Mode::View, &settings).status,
            200
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }
}
