//! Markdown → HTML fragment conversion.
//!
//! The renderer is GitHub-flavoured (tables, task lists, autolinks, footnotes,
//! alerts, emoji shortcodes, math) with raw HTML passed through, plus a few
//! tweaks for CJK text:
//!
//! * CJK-friendly emphasis (`**「重要」**です` becomes bold).
//! * A soft line break between two CJK characters is removed instead of being
//!   rendered as a space (what CSS Text 3 asks for, but Chromium does not do).

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use comrak::adapters::{SyntaxHighlightMeta, SyntaxHighlighterAdapter};
use comrak::nodes::{AstNode, NodeValue};
use comrak::options::Plugins;
use comrak::{Arena, Options};

use crate::highlight;

/// The result of rendering a Markdown document.
#[derive(Debug, Clone, Default)]
pub struct Rendered {
    /// The HTML fragment (no `<html>`/`<body>` wrapper).
    pub html: String,
    /// Plain text of the first level-1 heading, if any.
    pub title: Option<String>,
    /// Best-effort document language (`"ja"`, `"ko"`), used for font selection.
    pub lang: Option<&'static str>,
    /// The document contains math (`$…$`, `$$…$$`, ```` ```math ````).
    pub has_math: bool,
    /// The document contains fenced code with a language tag.
    pub has_code: bool,
    /// Optional highlight.js grammars (outside the common bundle) the document uses.
    pub extra_languages: BTreeSet<&'static str>,
}

impl Rendered {
    /// A short, stable description of the scripts this page needs. Used to decide
    /// whether a live reload can patch the DOM or needs a full page load.
    pub fn asset_key(&self) -> String {
        let mut key = String::new();
        if self.has_code {
            key.push_str("hljs");
            for lang in &self.extra_languages {
                key.push('+');
                key.push_str(lang);
            }
        }
        if self.has_math {
            if !key.is_empty() {
                key.push(',');
            }
            key.push_str("katex");
        }
        key
    }
}

/// comrak options used for every document.
pub fn options() -> Options<'static> {
    let mut o = Options::default();
    let e = &mut o.extension;
    e.strikethrough = true;
    e.table = true;
    e.autolink = true;
    e.tasklist = true;
    e.footnotes = true;
    e.header_id_prefix = Some(String::new());
    e.front_matter_delimiter = Some("---".to_string());
    e.alerts = true;
    e.math_dollars = true;
    e.math_dollars_block = true;
    e.math_code = true;
    e.shortcodes = true;
    e.cjk_friendly_emphasis = true;
    let r = &mut o.render;
    r.r#unsafe = true;
    r.tasklist_classes = true;
    o
}

/// Render Markdown source to an HTML fragment plus metadata.
pub fn render(markdown: &str) -> Rendered {
    let markdown = markdown.strip_prefix('\u{feff}').unwrap_or(markdown);
    let options = options();
    let arena = Arena::new();
    let root = comrak::parse_document(&arena, markdown, &options);

    let mut out = Rendered::default();
    analyze(root, &mut out);

    let adapter = CodeBlockAdapter;
    let mut plugins = Plugins::default();
    plugins.render.codefence_syntax_highlighter = Some(&adapter);

    let mut html = String::with_capacity(markdown.len() + markdown.len() / 2 + 256);
    comrak::format_html_with_plugins(root, &options, &mut html, &plugins)
        .expect("formatting into a String cannot fail");
    out.html = html;
    out
}

/// Walk the AST once: collect metadata and apply the CJK soft-break fix.
fn analyze<'a>(root: &'a AstNode<'a>, out: &mut Rendered) {
    let mut soft_breaks_to_drop = Vec::new();
    let mut saw_kana = false;
    let mut saw_hangul = false;

    for node in root.descendants() {
        let data = node.data.borrow();
        match &data.value {
            NodeValue::Math(_) | NodeValue::MathBlock(_) => out.has_math = true,
            NodeValue::CodeBlock(cb) => {
                let lang = info_language(&cb.info);
                if cb.fenced && lang.eq_ignore_ascii_case("math") {
                    out.has_math = true;
                } else if !lang.is_empty() {
                    let lang = lang.to_ascii_lowercase();
                    if let Some(canonical) = highlight::canonical(&lang) {
                        out.has_code = true;
                        if let Some(extra) = highlight::extra_grammar(canonical) {
                            out.extra_languages.insert(extra);
                        }
                    }
                }
            }
            NodeValue::Heading(h) if h.level == 1 && out.title.is_none() => {
                let text = collect_text(node);
                let text = text.trim();
                if !text.is_empty() {
                    out.title = Some(text.to_string());
                }
            }
            NodeValue::Text(t) if !(saw_kana && saw_hangul) => {
                for c in t.chars() {
                    saw_kana |= is_kana(c);
                    saw_hangul |= is_hangul(c);
                }
            }
            NodeValue::SoftBreak => {
                let before = node.previous_sibling().and_then(last_char);
                let after = node.next_sibling().and_then(first_char);
                if let (Some(b), Some(a)) = (before, after) {
                    if is_cjk_wide(b) && is_cjk_wide(a) {
                        soft_breaks_to_drop.push(node);
                    }
                }
            }
            _ => {}
        }
    }

    for node in soft_breaks_to_drop {
        node.data.borrow_mut().value = NodeValue::Text(Cow::Borrowed(""));
    }

    out.lang = if saw_kana {
        Some("ja")
    } else if saw_hangul {
        Some("ko")
    } else {
        None
    };
}

/// The language token of a code fence info string (`rust`, `{.python}`, …).
pub(crate) fn info_language(info: &str) -> &str {
    let first = info.split_ascii_whitespace().next().unwrap_or("");
    let first = first.strip_prefix('{').unwrap_or(first);
    let first = first.strip_prefix('.').unwrap_or(first);
    let first = first.split(['}', ',', '{']).next().unwrap_or("");
    first
}

fn collect_text<'a>(node: &'a AstNode<'a>) -> String {
    let mut s = String::new();
    for n in node.descendants() {
        match &n.data.borrow().value {
            NodeValue::Text(t) => s.push_str(t),
            NodeValue::Code(c) => s.push_str(&c.literal),
            NodeValue::SoftBreak | NodeValue::LineBreak => s.push(' '),
            _ => {}
        }
    }
    s
}

fn last_char<'a>(node: &'a AstNode<'a>) -> Option<char> {
    match &node.data.borrow().value {
        NodeValue::Text(t) => t.chars().next_back(),
        NodeValue::Code(c) => c.literal.chars().next_back(),
        NodeValue::SoftBreak | NodeValue::LineBreak | NodeValue::HtmlInline(_) => None,
        NodeValue::Math(_) | NodeValue::Image(_) => None,
        _ => node.last_child().and_then(last_char),
    }
}

fn first_char<'a>(node: &'a AstNode<'a>) -> Option<char> {
    match &node.data.borrow().value {
        NodeValue::Text(t) => t.chars().next(),
        NodeValue::Code(c) => c.literal.chars().next(),
        NodeValue::SoftBreak | NodeValue::LineBreak | NodeValue::HtmlInline(_) => None,
        NodeValue::Math(_) | NodeValue::Image(_) => None,
        _ => node.first_child().and_then(first_char),
    }
}

fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F)
}

fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F)
}

/// Characters whose East Asian Width is Wide/Fullwidth (Hangul excluded, since
/// Korean separates words with spaces).
fn is_cjk_wide(c: char) -> bool {
    matches!(c as u32,
        0x2E80..=0x2FDF        // CJK radicals, Kangxi radicals
        | 0x2FF0..=0x303E      // ideographic description, CJK symbols & punctuation
        | 0x3040..=0x30FF      // Hiragana, Katakana
        | 0x3100..=0x312F      // Bopomofo
        | 0x3190..=0x31FF      // Kanbun, Bopomofo ext, CJK strokes, Katakana ext
        | 0x3200..=0x33FF      // Enclosed CJK, CJK compatibility
        | 0x3400..=0x4DBF      // CJK ext A
        | 0x4E00..=0x9FFF      // CJK unified ideographs
        | 0xF900..=0xFAFF      // CJK compatibility ideographs
        | 0xFE30..=0xFE4F      // CJK compatibility forms
        | 0xFF01..=0xFF60      // Fullwidth forms
        | 0xFFE0..=0xFFE6      // Fullwidth signs
        | 0x1B000..=0x1B16F    // Kana supplement / extended
        | 0x20000..=0x3FFFD    // CJK ext B…
    )
}

/// Emits code blocks as `<pre data-lang="…"><code class="language-…">`.
/// The language class is normalised to a name highlight.js knows, while
/// `data-lang` keeps what the author wrote (shown in the code block toolbar).
struct CodeBlockAdapter;

impl SyntaxHighlighterAdapter for CodeBlockAdapter {
    fn write_highlighted(&self, output: &mut dyn fmt::Write, meta: &SyntaxHighlightMeta<'_>) -> fmt::Result {
        comrak::html::escape(output, meta.code)
    }

    fn write_pre_tag(
        &self,
        output: &mut dyn fmt::Write,
        meta: &SyntaxHighlightMeta<'_>,
        attributes: BTreeMap<&str, Cow<'_, str>>,
    ) -> fmt::Result {
        output.write_str("<pre")?;
        for (k, v) in &attributes {
            write_attr(output, k, v)?;
        }
        let lang = info_language(meta.lang);
        if !lang.is_empty() {
            write_attr(output, "data-lang", lang)?;
        }
        output.write_str(">")
    }

    fn write_code_tag(
        &self,
        output: &mut dyn fmt::Write,
        meta: &SyntaxHighlightMeta<'_>,
        attributes: BTreeMap<&str, Cow<'_, str>>,
    ) -> fmt::Result {
        output.write_str("<code")?;
        let lang = info_language(meta.lang).to_ascii_lowercase();
        for (k, v) in &attributes {
            if *k == "class" {
                continue;
            }
            write_attr(output, k, v)?;
        }
        if !lang.is_empty() {
            let class = match highlight::canonical(&lang) {
                Some(c) => format!("language-{c}"),
                None => format!("language-{lang} nohighlight"),
            };
            write_attr(output, "class", &class)?;
        }
        output.write_str(">")
    }
}

fn write_attr(output: &mut dyn fmt::Write, key: &str, value: &str) -> fmt::Result {
    output.write_char(' ')?;
    output.write_str(key)?;
    output.write_str("=\"")?;
    comrak::html::escape(output, value)?;
    output.write_char('"')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gfm_basics() {
        let r = render("# Title\n\n| a | b |\n|:-:|--|\n| 1 | 2 |\n\n- [x] done\n");
        assert_eq!(r.title.as_deref(), Some("Title"));
        assert!(r.html.contains("<th align=\"center\">a</th>"), "{}", r.html);
        assert!(r.html.contains("task-list-item-checkbox"));
        assert!(r.html.contains("id=\"title\""));
    }

    #[test]
    fn cjk_soft_break_is_removed() {
        let r = render("これは\nテストです。\nEnglish\nwords\n");
        assert!(r.html.contains("これはテストです。\nEnglish\nwords"), "{}", r.html);
        assert_eq!(r.lang, Some("ja"));
    }

    #[test]
    fn cjk_soft_break_inside_emphasis() {
        let r = render("**強調**\nされた文\n");
        assert!(r.html.contains("<strong>強調</strong>された文"), "{}", r.html);
    }

    #[test]
    fn cjk_friendly_emphasis() {
        let r = render("**「重要」**です。");
        assert!(r.html.contains("<strong>「重要」</strong>です。"), "{}", r.html);
    }

    #[test]
    fn raw_html_passes_through() {
        let r = render(
            "<div align=\"center\"><kbd>Ctrl</kbd></div>\n\n<details><summary>more</summary>\n\nhidden\n\n</details>\n",
        );
        assert!(r.html.contains("<div align=\"center\"><kbd>Ctrl</kbd></div>"));
        assert!(r.html.contains("<details><summary>more</summary>"));
    }

    #[test]
    fn code_blocks_are_classified() {
        let r = render("```rust\nfn main() {}\n```\n\n```verilog\nmodule m; endmodule\n```\n\n```asm\nmov eax, 1\n```\n\n```unknownlang\nx\n```\n");
        assert!(r.has_code);
        assert!(
            r.html
                .contains("<pre data-lang=\"rust\"><code class=\"language-rust\">"),
            "{}",
            r.html
        );
        assert!(
            r.html
                .contains("<pre data-lang=\"asm\"><code class=\"language-x86asm\">"),
            "{}",
            r.html
        );
        assert!(
            r.html.contains("class=\"language-unknownlang nohighlight\""),
            "{}",
            r.html
        );
        assert!(r.extra_languages.contains("verilog"));
        assert!(r.extra_languages.contains("x86asm"));
        assert!(!r.has_math);
    }

    #[test]
    fn plain_code_needs_no_highlighter() {
        let r = render("```\nplain\n```\n\n    indented\n");
        assert!(!r.has_code);
        assert!(r.html.contains("<pre><code>plain\n</code></pre>"), "{}", r.html);
    }

    #[test]
    fn math_is_detected() {
        assert!(render("inline $x^2$ math").has_math);
        assert!(render("$$\na\n\nb\n$$\n").has_math);
        assert!(render("```math\nx\n```\n").has_math);
        assert!(!render("costs $5 and $10").has_math);
    }

    #[test]
    fn front_matter_is_hidden_and_bom_stripped() {
        let r = render("\u{feff}---\ntitle: x\n---\n# Doc\n");
        assert!(!r.html.contains("title: x"));
        assert_eq!(r.title.as_deref(), Some("Doc"));
    }

    #[test]
    fn info_language_variants() {
        assert_eq!(info_language("rust ignore"), "rust");
        assert_eq!(info_language("{.python}"), "python");
        assert_eq!(info_language("js,linenums"), "js");
        assert_eq!(info_language(""), "");
    }

    #[test]
    fn alerts_and_footnotes() {
        let r = render("> [!NOTE]\n> hi\n\nx[^a]\n\n[^a]: foot\n");
        assert!(r.html.contains("markdown-alert-note"));
        assert!(r.html.contains("class=\"footnotes\""));
    }
}
