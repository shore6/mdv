//! Mapping between filesystem paths and the URL paths the viewers serve them at.
//!
//! A document `C:\notes\a b.md` is served at `/C:/notes/a%20b.md`, so relative
//! links and images inside it resolve exactly like they would on disk.
//! UNC paths (`\\server\share\x.md`) become `//server/share/x.md`.

use std::path::{Path, PathBuf};

/// Percent-encode a filesystem path into an absolute URL path.
pub fn path_to_url_path(path: &Path) -> String {
    let s = path.to_string_lossy();
    let s = normalize_windows(&s);
    let mut out = String::with_capacity(s.len() + 8);
    if !s.starts_with('/') {
        out.push('/');
    }
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/:!$&'()*+,;=@".contains(&b) {
            out.push(b as char);
        } else {
            out.push('%');
            out.push(char::from(b"0123456789ABCDEF"[(b >> 4) as usize]));
            out.push(char::from(b"0123456789ABCDEF"[(b & 15) as usize]));
        }
    }
    out
}

/// `C:\a\b` → `C:/a/b`, `\\?\C:\a` → `C:/a`, `\\server\share` → `//server/share`.
fn normalize_windows(s: &str) -> String {
    if !cfg!(windows) {
        return s.to_string();
    }
    let s = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.to_string()
    };
    s.replace('\\', "/")
}

/// Decode `%XX` escapes. Returns `None` for malformed escapes or non-UTF-8 output.
pub fn percent_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = bytes.get(i + 1..i + 3)?;
            let hex = std::str::from_utf8(hex).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The filesystem path a URL path refers to (inverse of [`path_to_url_path`]).
pub fn url_path_to_path(url_path: &str) -> Option<PathBuf> {
    let decoded = percent_decode(url_path)?;
    if decoded.contains('\0') {
        return None;
    }
    if cfg!(windows) {
        // "/C:/x" → "C:\x", "//server/share/x" → "\\server\share\x"
        let p = if let Some(unc) = decoded.strip_prefix("//") {
            format!(r"\\{}", unc.replace('/', "\\"))
        } else {
            let rest = decoded.strip_prefix('/').unwrap_or(&decoded);
            let b = rest.as_bytes();
            if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
                let mut s = rest.replace('/', "\\");
                if s.len() == 2 {
                    s.push('\\');
                }
                s
            } else {
                return None;
            }
        };
        Some(PathBuf::from(p))
    } else {
        Some(PathBuf::from(decoded))
    }
}

/// File extensions rendered as Markdown when navigated to.
pub const MARKDOWN_EXTENSIONS: &[&str] = &[
    "md", "markdown", "mdown", "mkd", "mkdn", "mdwn", "mdtxt", "mdtext", "rmd", "qmd",
];

pub fn has_markdown_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| MARKDOWN_EXTENSIONS.iter().any(|m| m.eq_ignore_ascii_case(e)))
}

/// MIME type for a file served as-is, or `None` if it is not a known
/// binary/web type (such files are rendered as Markdown text instead).
pub fn mime_for(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" | "pjpeg" | "pjp" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "svg" | "svgz" => "image/svg+xml",
        "bmp" => "image/bmp",
        "ico" | "cur" => "image/x-icon",
        "tif" | "tiff" => "image/tiff",
        "apng" => "image/apng",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" => "video/ogg",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" | "aac" => "audio/mp4",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "css" => "text/css; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "json" => "application/json",
        "pdf" => "application/pdf",
        "html" | "htm" | "xhtml" => "text/html; charset=utf-8",
        "xml" => "application/xml",
        "zip" | "7z" | "gz" | "tgz" | "xz" | "rar" | "tar" => "application/octet-stream",
        "exe" | "dll" | "msi" | "bin" | "o" | "obj" | "a" | "lib" | "so" | "dylib" => "application/octet-stream",
        "doc" | "docx" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "ods" | "odp" => "application/octet-stream",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_unix() {
        if cfg!(windows) {
            return;
        }
        let p = Path::new("/home/u/メモ/a b#1%.md");
        let u = path_to_url_path(p);
        assert_eq!(u, "/home/u/%E3%83%A1%E3%83%A2/a%20b%231%25.md");
        assert_eq!(url_path_to_path(&u).unwrap(), p);
    }

    #[test]
    fn roundtrip_windows() {
        if !cfg!(windows) {
            return;
        }
        for (p, u) in [
            (r"C:\Users\me\a b.md", "/C:/Users/me/a%20b.md"),
            (r"\\server\share\x.md", "//server/share/x.md"),
        ] {
            assert_eq!(path_to_url_path(Path::new(p)), u);
            assert_eq!(url_path_to_path(u).unwrap(), PathBuf::from(p));
        }
        assert_eq!(path_to_url_path(Path::new(r"\\?\C:\a.md")), "/C:/a.md");
        assert!(url_path_to_path("/etc/passwd").is_none());
    }

    #[test]
    fn decoding_rejects_garbage() {
        assert!(percent_decode("%zz").is_none());
        assert!(percent_decode("%e3").is_none());
        assert!(url_path_to_path("/a%00b").is_none());
    }

    #[test]
    fn extensions() {
        assert!(has_markdown_extension(Path::new("README.MD")));
        assert!(!has_markdown_extension(Path::new("a.txt")));
        assert_eq!(mime_for(Path::new("a.PNG")), Some("image/png"));
        assert_eq!(mime_for(Path::new("notes.txt")), None);
    }
}
