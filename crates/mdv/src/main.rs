//! mdv: a fast Markdown viewer. `mdv README.md` opens a window and gives the
//! terminal back at once; the view follows the file as you edit it.

// A GUI program: no console window of its own.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
#[cfg(any(windows, test))]
mod cmdline;
mod platform;
mod selftest;
mod state;
mod watch;

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::Instant;

use mdv_core::Theme;

const USAGE: &str = "\
mdv: a fast Markdown viewer

Usage: mdv [options] [file.md | folder]...

Opens each file in its own window and returns to the terminal right away.
A folder shows its README. Without a file, asks for one.
The window follows the file: save it in your editor and the view updates.

Options:
  -t, --theme <name>  light, dark, blue or auto  (default: the last one used)
  -w, --wide          Use the full window width instead of a centred column
      --wait          Keep the terminal until the window is closed
  -h, --help          Show this help
  -V, --version       Show the version

In the window (press ? for the full list):
  t / T  theme      w  width      r  reload      j / k  scroll
  g / G  top / end  Ctrl+F  find  Ctrl+P  print  q  close

Your own CSS: %APPDATA%\\mdv\\style.css    PDF / HTML export: mdv-pdf --help
";

#[derive(Default, Debug)]
struct Args {
    files: Vec<PathBuf>,
    theme: Option<Theme>,
    wide: bool,
    /// Stay in this process (`--wait`), or we are the detached copy (`--child`).
    stay: bool,
    self_test: Option<PathBuf>,
}

enum Parsed {
    Run(Args),
    Help,
    Version,
}

fn parse_args(raw: Vec<OsString>) -> Result<Parsed, String> {
    let mut a = Args::default();
    let mut raw = raw.into_iter();
    let mut only_files = false;
    while let Some(arg) = raw.next() {
        let text = arg.to_string_lossy().into_owned();
        if !only_files && text == "/?" {
            return Ok(Parsed::Help);
        }
        if only_files || !text.starts_with('-') || text == "-" {
            a.files.push(PathBuf::from(arg));
            continue;
        }
        let (name, inline) = match text.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (text.clone(), None),
        };
        let mut value = |what: &str| -> Result<OsString, String> {
            match &inline {
                Some(v) => Ok(OsString::from(v)),
                None => raw.next().ok_or_else(|| format!("{name} needs {what}")),
            }
        };
        match name.as_str() {
            "--" => only_files = true,
            "-h" | "--help" => return Ok(Parsed::Help),
            "-V" | "--version" => return Ok(Parsed::Version),
            "-t" | "--theme" => {
                let v = value("a theme name")?.to_string_lossy().into_owned();
                a.theme =
                    Some(Theme::parse(&v).ok_or_else(|| format!("unknown theme \"{v}\" (light, dark, blue, auto)"))?);
            }
            "-w" | "--wide" => a.wide = true,
            "--wait" | "--child" => a.stay = true,
            "--self-test" => {
                a.self_test = Some(PathBuf::from(value("a folder for the results")?));
                a.stay = true;
            }
            _ => return Err(format!("unknown option {name}")),
        }
    }
    Ok(Parsed::Run(a))
}

fn main() {
    let started = Instant::now();
    let args = match parse_args(std::env::args_os().skip(1).collect()) {
        Ok(Parsed::Run(a)) => a,
        Ok(Parsed::Help) => {
            platform::print_text(USAGE, false);
            return;
        }
        Ok(Parsed::Version) => {
            platform::print_text(&format!("mdv {}\n", mdv_core::VERSION), false);
            return;
        }
        Err(e) => {
            platform::print_text(&format!("mdv: {e}\nTry 'mdv --help' for more information.\n"), true);
            std::process::exit(2);
        }
    };

    // Check the files here, where errors can still reach the terminal.
    let mut files = Vec::new();
    for f in &args.files {
        let path = std::path::absolute(f).unwrap_or_else(|_| f.clone());
        if !path.exists() {
            platform::print_text(&format!("mdv: {}: no such file or folder\n", f.display()), true);
            std::process::exit(1);
        }
        files.push(path);
    }

    if !args.stay && cfg!(windows) {
        // Hand over to detached copies (one window each) and return at once.
        let mut options = vec![OsString::from("--child")];
        if let Some(t) = args.theme {
            options.push(OsString::from(format!("--theme={}", t.name())));
        }
        if args.wide {
            options.push(OsString::from("--wide"));
        }
        let runs: Vec<Vec<OsString>> = if files.is_empty() {
            vec![options.clone()]
        } else {
            files
                .iter()
                .map(|f| {
                    let mut v = options.clone();
                    v.push(OsString::from("--"));
                    v.push(f.clone().into_os_string());
                    v
                })
                .collect()
        };
        for run in runs {
            if let Err(e) = platform::spawn_detached(&run) {
                platform::print_text(&format!("mdv: {e}\n"), true);
                std::process::exit(1);
            }
        }
        return;
    }

    // Extra files given to a window that stays: open them in windows of their own.
    for extra in files.iter().skip(1) {
        let _ = platform::spawn_detached(&[
            OsString::from("--child"),
            OsString::from("--"),
            extra.clone().into_os_string(),
        ]);
    }
    let document = match files.into_iter().next() {
        Some(f) => f,
        None => match platform::open_file_dialog(None, None) {
            Some(f) => f,
            None => return,
        },
    };
    app::run(app::Options {
        document,
        theme: args.theme,
        wide: args.wide.then_some(true),
        self_test: args.self_test,
        started,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(v: &[&str]) -> Result<Args, String> {
        match parse_args(v.iter().map(OsString::from).collect())? {
            Parsed::Run(a) => Ok(a),
            _ => Err("not run".into()),
        }
    }

    #[test]
    fn arguments() {
        let a = parse(&["--theme=blue", "-w", "a.md", "--", "-b.md"]).unwrap();
        assert_eq!(a.theme, Some(Theme::Blue));
        assert!(a.wide && !a.stay);
        assert_eq!(a.files, vec![PathBuf::from("a.md"), PathBuf::from("-b.md")]);
        assert!(parse(&["--child", "x.md"]).unwrap().stay);
        assert!(parse(&["-t"]).is_err());
        assert!(parse(&["--nope"]).is_err());
        assert!(matches!(parse_args(vec!["/?".into()]), Ok(Parsed::Help)));
    }
}
