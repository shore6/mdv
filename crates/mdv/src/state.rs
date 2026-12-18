//! Settings remembered between runs: theme, layout, window size and zoom.
//! Stored as `key=value` lines in the data folder (`%LOCALAPPDATA%\mdv\state.txt`).

use std::path::PathBuf;

use mdv_core::{paths, Theme};

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub theme: Theme,
    pub wide: bool,
    /// Window client size in logical pixels.
    pub width: f64,
    pub height: f64,
    pub maximized: bool,
    pub zoom: f64,
}

impl Default for State {
    fn default() -> Self {
        State {
            theme: Theme::Auto,
            wide: false,
            width: 960.0,
            height: 1000.0,
            maximized: false,
            zoom: 1.0,
        }
    }
}

fn file() -> Option<PathBuf> {
    paths::data_dir().map(|d| d.join("state.txt"))
}

impl State {
    pub fn load() -> State {
        file()
            .and_then(|f| std::fs::read_to_string(f).ok())
            .map(|text| State::parse(&text))
            .unwrap_or_default()
    }

    pub fn parse(text: &str) -> State {
        let mut s = State::default();
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let value = value.trim();
            let num = |lo: f64, hi: f64| {
                value
                    .parse::<f64>()
                    .ok()
                    .filter(|v| v.is_finite() && (lo..=hi).contains(v))
            };
            match key.trim() {
                "theme" => s.theme = Theme::parse(value).unwrap_or(s.theme),
                "wide" => s.wide = value == "1",
                "width" => s.width = num(200.0, 20000.0).unwrap_or(s.width),
                "height" => s.height = num(150.0, 20000.0).unwrap_or(s.height),
                "maximized" => s.maximized = value == "1",
                "zoom" => s.zoom = num(0.25, 5.0).unwrap_or(s.zoom),
                _ => {}
            }
        }
        s
    }

    pub fn to_text(&self) -> String {
        format!(
            "theme={}\nwide={}\nwidth={:.0}\nheight={:.0}\nmaximized={}\nzoom={:.2}\n",
            self.theme.name(),
            self.wide as u8,
            self.width,
            self.height,
            self.maximized as u8,
            self.zoom
        )
    }

    /// Save, keeping whatever another mdv window saved for the fields this
    /// one did not change.
    pub fn save(&self, before: &State) {
        let Some(path) = file() else { return };
        let mut merged = State::load();
        if self.theme != before.theme {
            merged.theme = self.theme;
        }
        if self.wide != before.wide {
            merged.wide = self.wide;
        }
        if self.zoom != before.zoom {
            merged.zoom = self.zoom;
        }
        // The window that closes last decides the size.
        merged.width = self.width;
        merged.height = self.height;
        merged.maximized = self.maximized;
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let tmp = path.with_extension(format!("tmp{}", std::process::id()));
        if std::fs::write(&tmp, merged.to_text()).is_ok() && std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let s = State {
            theme: Theme::Blue,
            wide: true,
            width: 1200.0,
            height: 800.0,
            maximized: true,
            zoom: 1.25,
        };
        assert_eq!(State::parse(&s.to_text()), s);
        let junk = State::parse("theme=purple\nwidth=-5\nzoom=NaN\nnonsense\n");
        assert_eq!(junk, State::default());
    }
}
