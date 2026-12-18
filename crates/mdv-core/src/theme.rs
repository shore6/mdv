//! Colour themes. The palettes themselves live in `assets/mdv.css`; the
//! background colours are repeated here so native windows can be painted
//! before the web view has rendered anything (no white flash).

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum Theme {
    /// Follow the operating system (light or dark).
    #[default]
    Auto,
    Light,
    Dark,
    /// A deep-blue dark theme in the spirit of "Tomorrow Night Blue".
    Blue,
}

impl Theme {
    /// Order used when cycling with the `t` key.
    pub const CYCLE: [Theme; 4] = [Theme::Light, Theme::Dark, Theme::Blue, Theme::Auto];

    pub fn name(self) -> &'static str {
        match self {
            Theme::Auto => "auto",
            Theme::Light => "light",
            Theme::Dark => "dark",
            Theme::Blue => "blue",
        }
    }

    pub fn parse(s: &str) -> Option<Theme> {
        Some(match s.trim().to_ascii_lowercase().as_str() {
            "auto" | "system" | "os" => Theme::Auto,
            "light" | "white" => Theme::Light,
            "dark" | "black" => Theme::Dark,
            "blue" | "navy" | "tomorrow-night-blue" => Theme::Blue,
            _ => return None,
        })
    }

    /// Resolve `Auto` against the system setting.
    pub fn resolve(self, system_dark: bool) -> Theme {
        match self {
            Theme::Auto if system_dark => Theme::Dark,
            Theme::Auto => Theme::Light,
            t => t,
        }
    }

    pub fn is_dark(self) -> bool {
        matches!(self, Theme::Dark | Theme::Blue)
    }

    /// Page background (`--bg` in mdv.css) of a resolved theme.
    pub fn background(self) -> (u8, u8, u8) {
        match self {
            Theme::Auto | Theme::Light => (0xff, 0xff, 0xff),
            Theme::Dark => (0x1f, 0x1f, 0x1f),
            Theme::Blue => (0x00, 0x24, 0x51),
        }
    }

    /// Text colour (`--fg` in mdv.css) of a resolved theme.
    pub fn foreground(self) -> (u8, u8, u8) {
        match self {
            Theme::Auto | Theme::Light => (0x1f, 0x23, 0x28),
            Theme::Dark => (0xd4, 0xd4, 0xd4),
            Theme::Blue => (0xff, 0xff, 0xff),
        }
    }

    /// The theme after `self` in the `t`-key cycle.
    pub fn next(self) -> Theme {
        let i = Self::CYCLE.iter().position(|&t| t == self).unwrap_or(0);
        Self::CYCLE[(i + 1) % Self::CYCLE.len()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex((r, g, b): (u8, u8, u8)) -> String {
        format!("#{r:02x}{g:02x}{b:02x}")
    }

    /// The colours above must match the stylesheet.
    #[test]
    fn colours_match_stylesheet() {
        let css = crate::assets::MDV_CSS;
        for t in [Theme::Light, Theme::Dark, Theme::Blue] {
            let marker = format!("/* theme:{} */", t.name());
            let start = css.find(&marker).unwrap_or_else(|| panic!("no block for {t:?}"));
            let block = &css[start..start + css[start..].find('}').unwrap()];
            assert!(block.contains(&format!("--bg: {};", hex(t.background()))), "{t:?} bg");
            assert!(block.contains(&format!("--fg: {};", hex(t.foreground()))), "{t:?} fg");
        }
    }

    #[test]
    fn parse_and_cycle() {
        assert_eq!(Theme::parse("Dark"), Some(Theme::Dark));
        assert_eq!(Theme::parse("system"), Some(Theme::Auto));
        assert_eq!(Theme::parse("pink"), None);
        assert_eq!(Theme::Light.next(), Theme::Dark);
        assert_eq!(Theme::Auto.next(), Theme::Light);
        assert_eq!(Theme::Auto.resolve(true), Theme::Dark);
    }
}
