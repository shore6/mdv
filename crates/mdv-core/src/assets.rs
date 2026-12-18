//! Assets compiled into the binaries: our stylesheet and script, plus the
//! vendored highlight.js and KaTeX builds (see `vendor/*/LICENSE`).

use std::borrow::Cow;
use std::sync::OnceLock;

/// URL path prefix under which built-in assets are served by the viewers.
pub const ASSET_PREFIX: &str = "/__mdv__/";

pub const MDV_CSS: &str = include_str!("../assets/mdv.css");
pub const MDV_JS: &str = include_str!("../assets/mdv.js");
pub const HLJS: &str = include_str!("../vendor/highlight/highlight.min.js");
pub const KATEX_JS: &str = include_str!("../vendor/katex/katex.min.js");
const KATEX_CSS_RAW: &str = include_str!("../vendor/katex/katex.min.css");

/// Third-party license texts, for `--licenses` style output.
pub const LICENSE_HIGHLIGHT_JS: &str = include_str!("../vendor/highlight/LICENSE");
pub const LICENSE_KATEX: &str = include_str!("../vendor/katex/LICENSE");

macro_rules! grammars {
    ($($name:literal),* $(,)?) => {
        &[$(($name, include_str!(concat!("../vendor/highlight/languages/", $name, ".min.js")))),*]
    };
}

const GRAMMARS: &[(&str, &str)] = grammars!(
    "ada",
    "apache",
    "arduino",
    "armasm",
    "autohotkey",
    "avrasm",
    "awk",
    "clojure",
    "cmake",
    "coffeescript",
    "crystal",
    "d",
    "dart",
    "delphi",
    "dockerfile",
    "dos",
    "dts",
    "elixir",
    "elm",
    "erlang",
    "fortran",
    "fsharp",
    "glsl",
    "gradle",
    "groovy",
    "haskell",
    "http",
    "julia",
    "latex",
    "lisp",
    "llvm",
    "matlab",
    "mipsasm",
    "nginx",
    "nim",
    "nix",
    "ocaml",
    "pgsql",
    "powershell",
    "prolog",
    "properties",
    "protobuf",
    "qml",
    "scala",
    "scheme",
    "scilab",
    "sml",
    "tcl",
    "verilog",
    "vhdl",
    "vim",
    "x86asm",
);

macro_rules! fonts {
    ($($name:literal),* $(,)?) => {
        &[$((concat!($name, ".woff2"), include_bytes!(concat!("../vendor/katex/fonts/", $name, ".woff2")) as &[u8])),*]
    };
}

const KATEX_FONTS: &[(&str, &[u8])] = fonts!(
    "KaTeX_AMS-Regular",
    "KaTeX_Caligraphic-Bold",
    "KaTeX_Caligraphic-Regular",
    "KaTeX_Fraktur-Bold",
    "KaTeX_Fraktur-Regular",
    "KaTeX_Main-Bold",
    "KaTeX_Main-BoldItalic",
    "KaTeX_Main-Italic",
    "KaTeX_Main-Regular",
    "KaTeX_Math-BoldItalic",
    "KaTeX_Math-Italic",
    "KaTeX_SansSerif-Bold",
    "KaTeX_SansSerif-Italic",
    "KaTeX_SansSerif-Regular",
    "KaTeX_Script-Regular",
    "KaTeX_Size1-Regular",
    "KaTeX_Size2-Regular",
    "KaTeX_Size3-Regular",
    "KaTeX_Size4-Regular",
    "KaTeX_Typewriter-Regular",
);

/// An extra highlight.js grammar by name.
pub fn hljs_language(name: &str) -> Option<&'static str> {
    GRAMMARS.iter().find(|(n, _)| *n == name).map(|(_, js)| *js)
}

/// A KaTeX font file (`KaTeX_Main-Regular.woff2`).
pub fn katex_font(file: &str) -> Option<&'static [u8]> {
    KATEX_FONTS.iter().find(|(n, _)| *n == file).map(|(_, b)| *b)
}

/// KaTeX's stylesheet with font URLs pointing at `ASSET_PREFIX` (woff2 only).
pub fn katex_css_served() -> &'static str {
    static CSS: OnceLock<String> = OnceLock::new();
    CSS.get_or_init(|| {
        rewrite_katex_fonts(KATEX_CSS_RAW, |file| {
            Cow::Owned(format!("{ASSET_PREFIX}katex/fonts/{file}"))
        })
    })
}

/// KaTeX's stylesheet with the fonts embedded as data: URIs (for standalone HTML).
pub fn katex_css_embedded() -> String {
    rewrite_katex_fonts(KATEX_CSS_RAW, |file| match katex_font(file) {
        Some(bytes) => Cow::Owned(format!("data:font/woff2;base64,{}", base64(bytes))),
        None => Cow::Owned(String::new()),
    })
}

/// Replace every `src:url(fonts/X.woff2) format("woff2"),url(fonts/X.woff)…` list
/// with a single woff2 source produced by `url_for`.
fn rewrite_katex_fonts(css: &str, url_for: impl Fn(&str) -> Cow<'static, str>) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find("src:url(fonts/") {
        out.push_str(&rest[..i]);
        let after = &rest[i + "src:url(fonts/".len()..];
        let name_end = after.find(')').unwrap_or(after.len());
        let file = &after[..name_end];
        // The source list ends at the end of the declaration.
        let decl_end = after.find(['}', ';']).unwrap_or(after.len());
        out.push_str("src:url(");
        out.push_str(&url_for(file));
        out.push_str(") format(\"woff2\")");
        rest = &after[decl_end..];
    }
    out.push_str(rest);
    out
}

/// Look up a built-in asset by its URL path below `ASSET_PREFIX`.
pub fn lookup(path: &str) -> Option<(Cow<'static, [u8]>, &'static str)> {
    let path = path.strip_prefix(ASSET_PREFIX)?;
    if let Some(file) = path.strip_prefix("katex/fonts/") {
        return katex_font(file).map(|b| (Cow::Borrowed(b), "font/woff2"));
    }
    match path {
        "mdv.css" => Some((Cow::Borrowed(MDV_CSS.as_bytes()), "text/css; charset=utf-8")),
        "mdv.js" => Some((Cow::Borrowed(MDV_JS.as_bytes()), "text/javascript; charset=utf-8")),
        "highlight.js" => Some((Cow::Borrowed(HLJS.as_bytes()), "text/javascript; charset=utf-8")),
        "katex.js" => Some((Cow::Borrowed(KATEX_JS.as_bytes()), "text/javascript; charset=utf-8")),
        "katex.css" => Some((Cow::Borrowed(katex_css_served().as_bytes()), "text/css; charset=utf-8")),
        _ => {
            let name = path.strip_prefix("hljs/")?.strip_suffix(".js")?;
            hljs_language(name).map(|js| (Cow::Borrowed(js.as_bytes()), "text/javascript; charset=utf-8"))
        }
    }
}

/// Standard base64 (with padding).
pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

/// Decode standard base64, ignoring ASCII whitespace. Returns `None` on bad input.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    fn val(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        } as u32)
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let mut acc = 0u32;
    let mut bits = 0;
    for &c in text.as_bytes() {
        if c.is_ascii_whitespace() {
            continue;
        }
        if c == b'=' {
            break;
        }
        acc = (acc << 6) | val(c)?;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        for s in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            let enc = base64(s.as_bytes());
            assert_eq!(base64_decode(&enc).unwrap(), s.as_bytes(), "{enc}");
        }
        assert_eq!(base64(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64(b"fo"), "Zm8=");
    }

    #[test]
    fn katex_css_points_at_served_fonts() {
        let css = katex_css_served();
        assert!(!css.contains("url(fonts/"));
        assert!(!css.contains(".ttf"));
        assert!(css.contains("url(/__mdv__/katex/fonts/KaTeX_Main-Regular.woff2) format(\"woff2\")"));
        // every referenced font is embedded
        for part in css.split("katex/fonts/").skip(1) {
            let file = &part[..part.find(')').unwrap()];
            assert!(katex_font(file).is_some(), "{file}");
        }
    }

    #[test]
    fn lookup_assets() {
        assert!(lookup("/__mdv__/katex/fonts/KaTeX_Main-Regular.woff2").is_some());
        assert!(lookup("/__mdv__/hljs/verilog.js").is_some());
        assert!(lookup("/__mdv__/nope").is_none());
        assert!(lookup("/C:/x.md").is_none());
    }
}
