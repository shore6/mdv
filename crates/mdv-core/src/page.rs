//! Assembling a complete HTML document around a rendered fragment.

use std::fmt::Write as _;

use crate::assets;
use crate::markdown::Rendered;
use crate::theme::Theme;

/// Where the page is going to be shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Interactive viewer window (keyboard shortcuts, live reload, IPC).
    View,
    /// Hidden page that is printed to PDF.
    Print,
    /// Self-contained `.html` file (fonts embedded, no IPC).
    Export,
}

impl Mode {
    fn name(self) -> &'static str {
        match self {
            Mode::View => "view",
            Mode::Print => "print",
            Mode::Export => "export",
        }
    }
}

pub struct PageOptions<'a> {
    /// `<title>`.
    pub title: &'a str,
    pub theme: Theme,
    pub mode: Mode,
    /// CSP nonce for our own scripts. Use [`nonce`] to make one per page.
    pub nonce: &'a str,
    /// Extra stylesheet appended after the built-in one (user customisation).
    pub user_css: Option<&'a str>,
    /// Use the full window width instead of a centred column.
    pub wide: bool,
}

/// A fresh, unpredictable nonce (128 bits, hex).
pub fn nonce() -> String {
    use std::collections::hash_map::RandomState;
    use std::hash::{BuildHasher, Hasher};
    let mut s = String::with_capacity(32);
    for i in 0..2u64 {
        let mut h = RandomState::new().build_hasher();
        h.write_u64(i);
        if let Ok(t) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            h.write_u128(t.as_nanos());
        }
        let _ = write!(s, "{:016x}", h.finish());
    }
    s
}

/// Escape text for HTML element content and attribute values.
pub fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// Content-Security-Policy: our own scripts only (by nonce); styles, images,
/// media and fonts may come from the document's folder, the web or data: URLs.
pub fn content_security_policy(nonce: &str, mode: Mode) -> String {
    let files = if mode == Mode::Export { " file:" } else { "" };
    format!(
        "default-src 'none'; \
         script-src 'nonce-{nonce}'; \
         style-src 'self' 'unsafe-inline' mdv: https: http:{files}; \
         img-src 'self' mdv: https: http: data: blob:{files}; \
         media-src 'self' mdv: https: http: data: blob:{files}; \
         font-src 'self' mdv: https: http: data:{files}; \
         connect-src 'self' mdv:; \
         base-uri 'self'; form-action 'none'"
    )
}

/// Build the full HTML document.
pub fn build(r: &Rendered, o: &PageOptions) -> String {
    let n = o.nonce;
    let mut cap = r.html.len() + assets::MDV_CSS.len() + assets::MDV_JS.len() + 4096;
    if r.has_code {
        cap += assets::HLJS.len() + 32 * 1024;
    }
    if r.has_math {
        cap += assets::KATEX_JS.len() + 32 * 1024;
    }
    let mut s = String::with_capacity(cap);

    s.push_str("<!DOCTYPE html>\n<html");
    if let Some(lang) = r.lang {
        let _ = write!(s, " lang=\"{lang}\"");
    }
    // `auto` is resolved by the inline head script before first paint.
    let initial = o.theme.resolve(false).name();
    let _ = write!(
        s,
        " data-mode=\"{}\" data-theme-pref=\"{}\" data-theme=\"{}\" data-assets=\"{}\"",
        o.mode.name(),
        o.theme.name(),
        initial,
        r.asset_key()
    );
    if o.wide {
        s.push_str(" class=\"wide\"");
    }
    s.push_str(">\n<head>\n<meta charset=\"utf-8\">\n");
    let _ = writeln!(
        s,
        "<meta http-equiv=\"Content-Security-Policy\" content=\"{}\">",
        content_security_policy(n, o.mode)
    );
    s.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    s.push_str("<meta name=\"color-scheme\" content=\"light dark\">\n");
    let _ = writeln!(s, "<title>{}</title>", escape_html(o.title));
    // Resolve the theme before anything is painted.
    let _ = writeln!(
        s,
        "<script nonce=\"{n}\">(function(r){{if(r.dataset.themePref==='auto'&&matchMedia('(prefers-color-scheme: dark)').matches)r.dataset.theme='dark'}})(document.documentElement)</script>"
    );
    s.push_str("<style>\n");
    s.push_str(assets::MDV_CSS);
    s.push_str("</style>\n");
    if r.has_math {
        s.push_str("<style>");
        match o.mode {
            Mode::Export => s.push_str(&assets::katex_css_embedded()),
            _ => s.push_str(assets::katex_css_served()),
        }
        s.push_str("</style>\n");
    }
    if let Some(css) = o.user_css.filter(|c| !c.trim().is_empty()) {
        s.push_str("<style id=\"mdv-user-css\">\n");
        // A stray "</style" would end the element early.
        s.push_str(&css.replace("</style", "<\\/style"));
        s.push_str("\n</style>\n");
    }
    s.push_str("</head>\n<body>\n<main id=\"mdv-content\" class=\"markdown-body\">\n");
    s.push_str(&r.html);
    s.push_str("</main>\n");

    if r.has_code {
        let _ = write!(s, "<script nonce=\"{n}\">");
        s.push_str(assets::HLJS);
        for lang in &r.extra_languages {
            if let Some(js) = assets::hljs_language(lang) {
                s.push('\n');
                s.push_str(js);
            }
        }
        s.push_str("</script>\n");
    }
    if r.has_math {
        let _ = write!(s, "<script nonce=\"{n}\">");
        s.push_str(assets::KATEX_JS);
        s.push_str("</script>\n");
    }
    let _ = write!(s, "<script nonce=\"{n}\">");
    s.push_str(assets::MDV_JS);
    s.push_str("</script>\n</body>\n</html>\n");
    s
}

/// A minimal themed page for errors (missing file, unreadable file…).
pub fn error_page(title: &str, message: &str, detail: &str, theme: Theme, nonce: &str) -> String {
    let body = format!(
        "<div class=\"mdv-error\"><h1>{}</h1><p>{}</p><p><code>{}</code></p></div>\n",
        escape_html(title),
        escape_html(message),
        escape_html(detail)
    );
    let r = Rendered {
        html: body,
        ..Rendered::default()
    };
    build(
        &r,
        &PageOptions {
            title,
            theme,
            mode: Mode::View,
            nonce,
            user_css: None,
            wide: false,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::markdown::render;

    fn opts(nonce: &str) -> PageOptions<'_> {
        PageOptions {
            title: "a <b>.md",
            theme: Theme::Auto,
            mode: Mode::View,
            nonce,
            user_css: Some("body{color:red}</style><script>"),
            wide: false,
        }
    }

    #[test]
    fn page_includes_only_needed_assets() {
        let plain = build(&render("# hi"), &opts("n1"));
        assert!(plain.contains("<title>a &lt;b&gt;.md</title>"));
        assert!(!plain.contains("Highlight.js"));
        assert!(!plain.contains("KaTeX_Main-Regular"));
        assert!(!plain.contains(&crate::assets::KATEX_JS[..80]));
        assert!(plain.contains("data-theme-pref=\"auto\""));
        assert!(plain.contains("script-src 'nonce-n1'"));
        assert!(!plain.contains("</style><script>"));

        let code = build(&render("```verilog\nmodule m; endmodule\n```\n$x$"), &opts("n2"));
        assert!(code.contains("Highlight.js"));
        assert!(code.contains("`verilog` grammar"));
        assert!(code.contains("KaTeX_Main-Regular.woff2"));
        assert!(code.contains("data-assets=\"hljs+verilog,katex\""));
    }

    #[test]
    fn every_script_has_the_nonce() {
        let mut o = opts("abc");
        o.user_css = None;
        let page = build(&render("```rust\nx\n```\n$x$"), &o);
        let scripts = page.matches("<script ").count() + page.matches("<script>").count();
        let with_nonce = page.matches("<script nonce=\"abc\">").count();
        assert_eq!(scripts, with_nonce);
        assert_eq!(with_nonce, 4); // theme, hljs, katex, mdv.js
    }

    /// Inlined scripts must not be able to end (or hide the end of) their
    /// `<script>` element: no `</script`, and every `<!--` closed by `-->`
    /// before any `<script`.
    #[test]
    fn vendored_scripts_are_safe_to_inline() {
        let mut all: Vec<(&str, &str)> = vec![
            ("highlight.js", crate::assets::HLJS),
            ("katex", crate::assets::KATEX_JS),
            ("mdv.js", crate::assets::MDV_JS),
        ];
        for name in crate::highlight::extra_grammars() {
            all.push((name, crate::assets::hljs_language(name).unwrap()));
        }
        for (name, js) in all {
            let lower = js.to_ascii_lowercase();
            assert!(!lower.contains("</script"), "{name}");
            let mut rest = lower.as_str();
            while let Some(i) = rest.find("<!--") {
                rest = &rest[i + 4..];
                let close = rest.find("-->").unwrap_or(usize::MAX);
                let script = rest.find("<script").unwrap_or(usize::MAX);
                assert!(close < script, "{name}: unbalanced <!-- before <script");
            }
        }
    }

    #[test]
    fn nonces_differ() {
        assert_ne!(nonce(), nonce());
        assert_eq!(nonce().len(), 32);
    }
}
