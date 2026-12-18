//! Standalone `.html` export: one file that keeps working wherever it is saved
//! (scripts, styles and fonts inline; local images embedded as `data:` URLs).

use std::io;
use std::path::{Path, PathBuf};

use crate::page::{self, Mode, PageOptions};
use crate::server::{self, Settings};
use crate::{assets, urlpath};

/// Images larger than this stay linked instead of being embedded.
const MAX_EMBEDDED_IMAGE: u64 = 32 * 1024 * 1024;

/// Render `path` (a Markdown file or a folder with a README) as a
/// self-contained HTML document.
pub fn export_html(path: &Path, settings: &Settings) -> io::Result<String> {
    let (doc_path, mut rendered) = server::load_document(path)?;
    if let Some(dir) = doc_path.parent() {
        rendered.html = embed_local_images(&rendered.html, dir);
    }
    let title = document_title(rendered.title.as_deref(), &doc_path);
    Ok(page::build(
        &rendered,
        &PageOptions {
            title: &title,
            theme: settings.theme,
            mode: Mode::Export,
            nonce: &page::nonce(),
            user_css: settings.user_css.as_deref(),
            wide: settings.wide,
        },
    ))
}

/// Title for exported documents (and PDF metadata): the first `# heading`,
/// else the file name without its extension.
pub fn document_title(h1: Option<&str>, path: &Path) -> String {
    match h1.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => t.to_string(),
        None => path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| server::display_name(path)),
    }
}

/// Replace `src` of every `<img>` that points at a readable local image with
/// a `data:` URL. Everything else is copied unchanged.
pub fn embed_local_images(html: &str, base_dir: &Path) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = find_tag(rest, "img") {
        let Some(len) = tag_len(&rest[start..]) else { break };
        out.push_str(&rest[..start]);
        let tag = &rest[start..start + len];
        match rewrite_src(tag, base_dir) {
            Some(new_tag) => out.push_str(&new_tag),
            None => out.push_str(tag),
        }
        rest = &rest[start + len..];
    }
    out.push_str(rest);
    out
}

/// Byte offset of the next `<name` start tag (case-insensitive; the name must
/// be followed by a separator, so `<imgx>` is not an `img`).
fn find_tag(s: &str, name: &str) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut from = 0;
    while let Some(i) = s[from..].find('<').map(|i| i + from) {
        let after = i + 1 + name.len();
        if after <= bytes.len()
            && bytes[i + 1..after].eq_ignore_ascii_case(name.as_bytes())
            && bytes
                .get(after)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'/' || *b == b'>')
        {
            return Some(i);
        }
        from = i + 1;
    }
    None
}

/// Length of the tag starting at `s[0] == '<'`, up to and including `>`,
/// skipping over quoted attribute values.
fn tag_len(s: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in s.bytes().enumerate() {
        match quote {
            Some(q) if b == q => quote = None,
            Some(_) => {}
            None if b == b'"' || b == b'\'' => quote = Some(b),
            None if b == b'>' => return Some(i + 1),
            None => {}
        }
    }
    None
}

/// The tag with its `src` value replaced, if it names a local image.
fn rewrite_src(tag: &str, base_dir: &Path) -> Option<String> {
    let (value_start, value_end) = attribute_value(tag, "src")?;
    let raw = &tag[value_start..value_end];
    let path = local_path(&unescape_attr(raw), base_dir)?;
    let mime = urlpath::mime_for(&path).filter(|m| m.starts_with("image/"))?;
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_EMBEDDED_IMAGE {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    let mut new_tag = String::with_capacity(tag.len() + bytes.len() * 4 / 3 + 64);
    new_tag.push_str(&tag[..value_start]);
    new_tag.push_str("data:");
    new_tag.push_str(mime);
    new_tag.push_str(";base64,");
    new_tag.push_str(&assets::base64(&bytes));
    new_tag.push_str(&tag[value_end..]);
    Some(new_tag)
}

/// Byte range of the value of attribute `name` inside a start tag (without quotes).
fn attribute_value(tag: &str, name: &str) -> Option<(usize, usize)> {
    let b = tag.as_bytes();
    // Skip "<tagname".
    let mut i = 1;
    while i < b.len() && !b[i].is_ascii_whitespace() && b[i] != b'>' && b[i] != b'/' {
        i += 1;
    }
    loop {
        while i < b.len() && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= b.len() || b[i] == b'>' {
            return None;
        }
        let name_start = i;
        while i < b.len() && !b[i].is_ascii_whitespace() && !matches!(b[i], b'=' | b'>' | b'/') {
            i += 1;
        }
        let attr = &b[name_start..i];
        while i < b.len() && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && b[i].is_ascii_whitespace() {
                i += 1;
            }
            let (start, end, next) = if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                let start = i + 1;
                let end = start + tag[start..].find(q as char)?;
                (start, end, end + 1)
            } else {
                let start = i;
                let mut end = i;
                while end < b.len() && !b[end].is_ascii_whitespace() && b[end] != b'>' {
                    end += 1;
                }
                (start, end, end)
            };
            if attr.eq_ignore_ascii_case(name.as_bytes()) {
                return Some((start, end));
            }
            i = next;
        }
    }
}

/// Undo the HTML escaping comrak (or an author) applied to an attribute value.
fn unescape_attr(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// The local file a URL refers to: relative paths (against `base_dir`) and
/// `file:` URLs. Web URLs, `data:` and the like give `None`.
fn local_path(url: &str, base_dir: &Path) -> Option<PathBuf> {
    let url = url.trim();
    if url.is_empty() || url.starts_with('#') || url.starts_with("//") {
        return None;
    }
    let end = url.find(['?', '#']).unwrap_or(url.len());
    let url = &url[..end];
    if let Some(rest) = strip_prefix_ci(url, "file:") {
        // file:///C:/x.png, file:///home/x.png, file://server/share/x.png
        let rest = rest.strip_prefix("//").unwrap_or(rest);
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = urlpath::percent_decode(rest)?;
        let path = if cfg!(windows) {
            let trimmed = decoded.trim_start_matches('/');
            if trimmed.as_bytes().get(1) == Some(&b':') {
                PathBuf::from(trimmed.replace('/', "\\"))
            } else {
                PathBuf::from(format!("\\\\{}", trimmed.replace('/', "\\")))
            }
        } else {
            PathBuf::from(decoded)
        };
        return Some(path);
    }
    if has_scheme(url) {
        return None;
    }
    let decoded = urlpath::percent_decode(url)?;
    let rel = Path::new(&decoded);
    Some(if rel.is_absolute() {
        rel.to_path_buf()
    } else {
        base_dir.join(rel)
    })
}

fn strip_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    (s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes()))
        .then(|| &s[prefix.len()..])
}

/// `http:`, `data:`, `mailto:`… but not a Windows drive letter (`C:`).
fn has_scheme(url: &str) -> bool {
    match url.find(':') {
        Some(i) if i >= 2 => url[..i].bytes().enumerate().all(|(n, b)| {
            b.is_ascii_alphabetic() || (n > 0 && (b.is_ascii_digit() || matches!(b, b'+' | b'-' | b'.')))
        }),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_img_tags_only() {
        assert_eq!(find_tag("<p><img src=a></p>", "img"), Some(3));
        assert_eq!(find_tag("<image src=a>", "img"), None);
        assert_eq!(find_tag("<IMG\nsrc=a>", "img"), Some(0));
        assert_eq!(tag_len("<img alt=\"a>b\" src='x'>rest"), Some(23));
    }

    #[test]
    fn reads_attribute_values() {
        let tag = r#"<img alt="srcset" data-src="no" src="pic.png" width=96>"#;
        let (s, e) = attribute_value(tag, "src").unwrap();
        assert_eq!(&tag[s..e], "pic.png");
        let tag = "<img width=96 src=pic.png>";
        let (s, e) = attribute_value(tag, "src").unwrap();
        assert_eq!(&tag[s..e], "pic.png");
        assert_eq!(attribute_value("<img alt=x>", "src"), None);
        assert_eq!(
            attribute_value("<img hidden src='a b.png'>", "src").map(|(s, e)| e - s),
            Some(7)
        );
    }

    #[test]
    fn classifies_urls() {
        let base = Path::new("/docs");
        assert_eq!(local_path("pic.png", base), Some(PathBuf::from("/docs/pic.png")));
        assert_eq!(
            local_path("img/a%20b.png?x#y", base),
            Some(PathBuf::from("/docs/img/a b.png"))
        );
        assert_eq!(local_path("https://example.com/a.png", base), None);
        assert_eq!(local_path("data:image/png;base64,AAAA", base), None);
        assert_eq!(local_path("//cdn.example.com/a.png", base), None);
        assert!(!has_scheme("C:/x.png"));
        assert!(has_scheme("mailto:x@example.com"));
    }

    #[test]
    fn embeds_existing_images() {
        let dir = std::env::temp_dir().join(format!("mdv-export-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("img")).unwrap();
        std::fs::write(dir.join("img").join("a b.png"), b"\x89PNG\r\n").unwrap();
        let html = "<p><img src=\"img/a%20b.png\" alt=\"x\" /> <img src=\"missing.png\"> \
                    <img src=\"https://example.com/x.png\"></p>";
        let out = embed_local_images(html, &dir);
        assert!(
            out.contains("<img src=\"data:image/png;base64,iVBORw0K\" alt=\"x\" />"),
            "{out}"
        );
        assert!(out.contains("<img src=\"missing.png\">"));
        assert!(out.contains("<img src=\"https://example.com/x.png\">"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exports_a_document() {
        let dir = std::env::temp_dir().join(format!("mdv-export-doc-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("doc.md"), "# 見出し\n\n```rust\nfn main() {}\n```\n").unwrap();
        let html = export_html(&dir.join("doc.md"), &Settings::default()).unwrap();
        assert!(html.contains("<title>見出し</title>"));
        assert!(html.contains("data-mode=\"export\""));
        assert!(html.contains("hljs"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
