//! PDF page setup: paper sizes, margins, and the parameters for Chromium's
//! `Page.printToPDF` (used by `mdv-pdf` through WebView2's DevTools protocol).

use std::fmt::Write as _;

use crate::theme::Theme;

const MM: f64 = 1.0 / 25.4;

/// Named paper sizes, portrait, in inches. B4/B5 are the Japanese (JIS) sizes.
pub const PAPERS: &[(&str, f64, f64)] = &[
    ("A3", 297.0 * MM, 420.0 * MM),
    ("A4", 210.0 * MM, 297.0 * MM),
    ("A5", 148.0 * MM, 210.0 * MM),
    ("B4", 257.0 * MM, 364.0 * MM),
    ("B5", 182.0 * MM, 257.0 * MM),
    ("Letter", 8.5, 11.0),
    ("Legal", 8.5, 14.0),
    ("Tabloid", 11.0, 17.0),
];

#[derive(Clone, Debug, PartialEq)]
pub struct PrintOptions {
    /// Paper width and height in inches (portrait).
    pub paper: (f64, f64),
    pub landscape: bool,
    /// Top, right, bottom, left, in inches.
    pub margins: [f64; 4],
    /// Content scale, 0.1–2.
    pub scale: f64,
    /// "n / total" at the bottom of every page.
    pub page_numbers: bool,
    /// PDF bookmarks from the headings.
    pub outline: bool,
}

impl Default for PrintOptions {
    fn default() -> Self {
        PrintOptions {
            paper: (210.0 * MM, 297.0 * MM),
            landscape: false,
            margins: [15.0 * MM, 14.0 * MM, 15.0 * MM, 14.0 * MM],
            scale: 1.0,
            page_numbers: true,
            outline: true,
        }
    }
}

impl PrintOptions {
    /// `A4`, `letter`, `b5`… or `WIDTHxHEIGHT` with units (`182mmx257mm`, `8.5inx11in`).
    pub fn set_paper(&mut self, s: &str) -> Result<(), String> {
        let s = s.trim();
        if let Some(&(_, w, h)) = PAPERS.iter().find(|(name, ..)| name.eq_ignore_ascii_case(s)) {
            self.paper = (w, h);
            return Ok(());
        }
        let (w, h) = s.split_once(['x', 'X', '×']).ok_or_else(|| {
            format!("unknown paper size \"{s}\" (use A4, A3, A5, B4, B5, Letter, Legal, Tabloid or e.g. 200mmx300mm)")
        })?;
        let (w, h) = (parse_length(w)?, parse_length(h)?);
        if !(1.0..=200.0).contains(&w) || !(1.0..=200.0).contains(&h) {
            return Err(format!("paper size \"{s}\" is out of range"));
        }
        self.paper = (w, h);
        Ok(())
    }

    /// CSS-like shorthand: `15mm`, `20mm,15mm` (vertical, horizontal) or
    /// `top,right,bottom,left`. Spaces work as separators too.
    pub fn set_margins(&mut self, s: &str) -> Result<(), String> {
        let parts: Vec<f64> = s
            .split([',', ' '])
            .filter(|p| !p.trim().is_empty())
            .map(parse_length)
            .collect::<Result<_, _>>()?;
        self.margins = match parts[..] {
            [a] => [a; 4],
            [v, h] => [v, h, v, h],
            [t, h, b] => [t, h, b, h],
            [t, r, b, l] => [t, r, b, l],
            _ => {
                return Err(format!(
                    "bad margin \"{s}\" (give 1 to 4 lengths, e.g. 15mm or 20mm,15mm)"
                ))
            }
        };
        if self.margins.iter().any(|m| !(0.0..=5.0).contains(m)) {
            return Err(format!("margin \"{s}\" is out of range"));
        }
        Ok(())
    }

    /// The JSON parameters for `Page.printToPDF`.
    pub fn cdp_params(&self, theme: Theme) -> String {
        let (mut w, mut h) = self.paper;
        if self.landscape {
            std::mem::swap(&mut w, &mut h);
        }
        let [top, right, bottom, left] = self.margins;
        let mut s = String::from("{");
        let _ = write!(
            s,
            "\"paperWidth\":{w:.4},\"paperHeight\":{h:.4},\
             \"marginTop\":{top:.4},\"marginRight\":{right:.4},\"marginBottom\":{bottom:.4},\"marginLeft\":{left:.4},\
             \"scale\":{:.3},\"printBackground\":true,\"preferCSSPageSize\":false,\
             \"generateTaggedPDF\":true,\"generateDocumentOutline\":{},\"transferMode\":\"ReturnAsBase64\"",
            self.scale.clamp(0.1, 2.0),
            self.outline
        );
        if self.page_numbers {
            let (r, g, b) = muted(theme);
            let footer = format!(
                "<div style=\"width:100%;padding:0 {left:.3}in 0 {right:.3}in;font:8pt 'Segoe UI',system-ui,sans-serif;\
                 color:#{r:02x}{g:02x}{b:02x};text-align:center\"><span class=\"pageNumber\"></span> / \
                 <span class=\"totalPages\"></span></div>"
            );
            let _ = write!(
                s,
                ",\"displayHeaderFooter\":true,\"headerTemplate\":\"<span></span>\",\"footerTemplate\":{}",
                json_string(&footer)
            );
        } else {
            s.push_str(",\"displayHeaderFooter\":false");
        }
        s.push('}');
        s
    }
}

/// Page-number colour: readable but quiet on the theme's background.
fn muted(theme: Theme) -> (u8, u8, u8) {
    match theme.resolve(false) {
        Theme::Dark => (0x9d, 0x9d, 0x9d),
        Theme::Blue => (0x9a, 0xa7, 0xc4),
        _ => (0x6e, 0x77, 0x81),
    }
}

/// A length in inches from `15mm`, `1.5cm`, `0.6in`, `12pt`, `40px` (a bare
/// number is millimetres).
pub fn parse_length(s: &str) -> Result<f64, String> {
    let t = s.trim().to_ascii_lowercase();
    let split = t.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(t.len());
    let (num, unit) = t.split_at(split);
    let n: f64 = num.parse().map_err(|_| format!("bad length \"{}\"", s.trim()))?;
    let inches = match unit.trim() {
        "" | "mm" => n * MM,
        "cm" => n * 10.0 * MM,
        "in" | "\"" => n,
        "pt" => n / 72.0,
        "px" => n / 96.0,
        u => {
            return Err(format!(
                "unknown unit \"{u}\" in \"{}\" (use mm, cm, in, pt or px)",
                s.trim()
            ))
        }
    };
    Ok(inches)
}

/// A JSON string literal.
pub fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Pull the PDF out of a `Page.printToPDF` result (`{"data":"<base64>",…}`).
pub fn decode_cdp_pdf(json: &str) -> Result<Vec<u8>, String> {
    let key = "\"data\"";
    let at = json
        .find(key)
        .ok_or_else(|| format!("unexpected reply: {}", preview(json)))?;
    let rest = json[at + key.len()..].trim_start();
    let rest = rest.strip_prefix(':').ok_or("malformed reply")?.trim_start();
    let rest = rest.strip_prefix('"').ok_or("malformed reply")?;
    let end = rest.find('"').ok_or("malformed reply")?;
    // JSON may escape '/' as "\/"; base64 has no other characters that need escaping.
    let b64: String = rest[..end].chars().filter(|&c| c != '\\').collect();
    let pdf = crate::assets::base64_decode(&b64).ok_or("invalid base64 in reply")?;
    if !pdf.starts_with(b"%PDF") {
        return Err("the reply is not a PDF".into());
    }
    Ok(pdf)
}

fn preview(s: &str) -> &str {
    let end = s.char_indices().nth(200).map_or(s.len(), |(i, _)| i);
    &s[..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn lengths() {
        assert!(close(parse_length("25.4mm").unwrap(), 1.0));
        assert!(close(parse_length("2.54cm").unwrap(), 1.0));
        assert!(close(parse_length(" 72pt ").unwrap(), 1.0));
        assert!(close(parse_length("96px").unwrap(), 1.0));
        assert!(close(parse_length("1in").unwrap(), 1.0));
        assert!(close(parse_length("10").unwrap(), 10.0 / 25.4));
        assert!(parse_length("10furlongs").is_err());
        assert!(parse_length("mm").is_err());
    }

    #[test]
    fn papers_and_margins() {
        let mut o = PrintOptions::default();
        o.set_paper("b5").unwrap();
        assert!(close(o.paper.0, 182.0 / 25.4));
        o.set_paper("100mmx150mm").unwrap();
        assert!(close(o.paper.1, 150.0 / 25.4));
        assert!(o.set_paper("A9").is_err());
        o.set_margins("10mm, 20mm").unwrap();
        assert!(close(o.margins[1], 20.0 / 25.4) && close(o.margins[2], 10.0 / 25.4));
        o.set_margins("1in 2in 3in 4in").unwrap();
        assert_eq!(o.margins, [1.0, 2.0, 3.0, 4.0]);
        assert!(o.set_margins("1 2 3 4 5").is_err());
    }

    #[test]
    fn params_are_json() {
        let mut o = PrintOptions {
            landscape: true,
            ..Default::default()
        };
        let p = o.cdp_params(Theme::Light);
        assert!(p.starts_with("{\"paperWidth\":11.6929,\"paperHeight\":8.2677"), "{p}");
        assert!(p.contains("\"generateDocumentOutline\":true"));
        assert!(p.contains("class=\\\"pageNumber\\\""));
        o.page_numbers = false;
        assert!(o.cdp_params(Theme::Dark).contains("\"displayHeaderFooter\":false"));
        assert_eq!(json_string("a\"b\\c\n\u{1}"), "\"a\\\"b\\\\c\\n\\u0001\"");
    }

    #[test]
    fn decodes_reply() {
        let b64 = crate::assets::base64(b"%PDF-1.7 hello");
        let json = format!("{{\"data\":\"{}\",\"stream\":null}}", b64.replace('/', "\\/"));
        assert_eq!(decode_cdp_pdf(&json).unwrap(), b"%PDF-1.7 hello");
        assert!(decode_cdp_pdf("{\"code\":-32000}").is_err());
    }
}
