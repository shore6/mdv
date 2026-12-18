//! mdv-pdf: export Markdown to PDF (through WebView2, so it looks exactly like
//! the viewer) or to a single self-contained HTML file.

#[cfg(windows)]
mod pdf;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use mdv_core::print::PrintOptions;
use mdv_core::server::{self, Settings};
use mdv_core::{export, paths, Theme};

const USAGE: &str = "\
mdv-pdf: export Markdown to PDF (or standalone HTML), rendered like the mdv viewer

Usage: mdv-pdf [options] <file.md>...

Writes <file>.pdf next to each input unless -o is given.

Options:
  -o, --output <path>    Output file (a folder when there are several inputs)
      --html             Write a self-contained .html file instead of a PDF
                         (also chosen by an .html/.htm output name)
  -t, --theme <name>     light, dark, blue or auto  [PDF: light, HTML: auto]
  -p, --paper <size>     A4, A3, A5, B4, B5 (JIS), Letter, Legal, Tabloid,
                         or WIDTHxHEIGHT such as 182mmx257mm  [A4]
  -l, --landscape        Landscape pages
  -m, --margin <len>     15mm | 20mm,15mm | top,right,bottom,left
                         (units mm, cm, in, pt, px)  [15mm,14mm]
  -s, --scale <factor>   Content scale, 0.1 to 2  [1]
      --no-page-numbers  No \"n / total\" footer
      --no-outline       No PDF bookmarks for headings
      --wide             Full-width layout instead of a centred column (HTML)
      --css <file>       Extra stylesheet, applied after the user style.css
      --open             Open the result when done
      --timeout <secs>   Give up on a document after this long  [60]
  -q, --quiet            Only report errors
  -h, --help             Show this help
  -V, --version          Show the version
";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Pdf,
    Html,
}

#[derive(Debug)]
struct Args {
    inputs: Vec<PathBuf>,
    output: Option<PathBuf>,
    html: bool,
    theme: Option<Theme>,
    print: PrintOptions,
    wide: bool,
    css: Vec<PathBuf>,
    open: bool,
    quiet: bool,
    timeout: Duration,
}

/// One document to convert.
#[derive(Debug, Clone)]
pub struct Job {
    pub input: PathBuf,
    pub output: PathBuf,
}

enum Parsed {
    Run(Args),
    Exit(ExitCode),
}

fn main() -> ExitCode {
    let args = match parse_args(std::env::args_os().skip(1)) {
        Ok(Parsed::Run(a)) => a,
        Ok(Parsed::Exit(code)) => return code,
        Err(msg) => {
            eprintln!("mdv-pdf: {msg}\nTry 'mdv-pdf --help' for more information.");
            return ExitCode::from(2);
        }
    };
    match run(args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            if !msg.is_empty() {
                eprintln!("mdv-pdf: {msg}");
            }
            ExitCode::FAILURE
        }
    }
}

fn parse_args(raw: impl Iterator<Item = OsString>) -> Result<Parsed, String> {
    let mut a = Args {
        inputs: Vec::new(),
        output: None,
        html: false,
        theme: None,
        print: PrintOptions::default(),
        wide: false,
        css: Vec::new(),
        open: false,
        quiet: false,
        timeout: Duration::from_secs(60),
    };
    let mut raw = raw.peekable();
    let mut only_files = false;
    while let Some(arg) = raw.next() {
        let text = arg.to_string_lossy();
        if only_files || !text.starts_with('-') || text == "-" {
            a.inputs.push(PathBuf::from(arg));
            continue;
        }
        if text == "--" {
            only_files = true;
            continue;
        }
        // --name=value and -o<value> forms.
        let (name, inline): (String, Option<OsString>) = if let Some(long) = text.strip_prefix("--") {
            match long.split_once('=') {
                Some((n, v)) => (format!("--{n}"), Some(OsString::from(v))),
                None => (text.to_string(), None),
            }
        } else if text.len() > 2 && text.is_char_boundary(2) {
            (text[..2].to_string(), Some(OsString::from(&text[2..])))
        } else {
            (text.to_string(), None)
        };
        let mut value = |what: &str| -> Result<OsString, String> {
            match inline.clone() {
                Some(v) => Ok(v),
                None => raw.next().ok_or_else(|| format!("{name} needs {what}")),
            }
        };
        let text_value = |v: OsString| v.to_string_lossy().into_owned();
        match name.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                return Ok(Parsed::Exit(ExitCode::SUCCESS));
            }
            "-V" | "--version" => {
                println!("mdv-pdf {}", mdv_core::VERSION);
                return Ok(Parsed::Exit(ExitCode::SUCCESS));
            }
            "-o" | "--output" => a.output = Some(PathBuf::from(value("a path")?)),
            "--html" => a.html = true,
            "-t" | "--theme" => {
                let v = text_value(value("a theme")?);
                a.theme =
                    Some(Theme::parse(&v).ok_or_else(|| format!("unknown theme \"{v}\" (light, dark, blue, auto)"))?);
            }
            "-p" | "--paper" => a.print.set_paper(&text_value(value("a paper size")?))?,
            "-l" | "--landscape" => a.print.landscape = true,
            "-m" | "--margin" => a.print.set_margins(&text_value(value("a length")?))?,
            "-s" | "--scale" => {
                let v = text_value(value("a number")?);
                let s: f64 = v
                    .trim()
                    .trim_end_matches('%')
                    .parse()
                    .map_err(|_| format!("bad scale \"{v}\""))?;
                let s = if v.trim().ends_with('%') { s / 100.0 } else { s };
                if !(0.1..=2.0).contains(&s) {
                    return Err(format!("scale {v} is out of range (0.1 to 2)"));
                }
                a.print.scale = s;
            }
            "--no-page-numbers" => a.print.page_numbers = false,
            "--no-outline" => a.print.outline = false,
            "--wide" => a.wide = true,
            "--css" => a.css.push(PathBuf::from(value("a file")?)),
            "--open" => a.open = true,
            "--timeout" => {
                let v = text_value(value("seconds")?);
                let secs: f64 = v.parse().map_err(|_| format!("bad timeout \"{v}\""))?;
                if !(1.0..=3600.0).contains(&secs) {
                    return Err(format!("timeout {v} is out of range (1 to 3600 seconds)"));
                }
                a.timeout = Duration::from_secs_f64(secs);
            }
            "-q" | "--quiet" => a.quiet = true,
            _ => return Err(format!("unknown option {name}")),
        }
    }
    if a.inputs.is_empty() {
        print!("{USAGE}");
        return Ok(Parsed::Exit(ExitCode::from(2)));
    }
    Ok(Parsed::Run(a))
}

fn is_html_name(p: &Path) -> bool {
    p.extension()
        .and_then(OsStr::to_str)
        .is_some_and(|e| e.eq_ignore_ascii_case("html") || e.eq_ignore_ascii_case("htm"))
}

/// Work out the jobs: resolve folders to their README, and decide where each
/// output goes.
fn plan(args: &Args, format: Format) -> Result<Vec<Job>, String> {
    let ext = match format {
        Format::Pdf => "pdf",
        Format::Html => "html",
    };
    let several = args.inputs.len() > 1;
    let out_dir = match &args.output {
        Some(o) if several || o.is_dir() => {
            std::fs::create_dir_all(o).map_err(|e| format!("cannot create {}: {e}", o.display()))?;
            Some(o.clone())
        }
        _ => None,
    };
    let mut jobs = Vec::new();
    for input in &args.inputs {
        let input = if input.is_dir() {
            server::readme_in(input).ok_or_else(|| format!("{}: no README in this folder", input.display()))?
        } else if input.is_file() {
            input.clone()
        } else {
            return Err(format!("{}: no such file", input.display()));
        };
        let input = std::path::absolute(&input).unwrap_or(input);
        let output = match (&out_dir, &args.output) {
            (Some(dir), _) => dir.join(input.with_extension(ext).file_name().unwrap_or_default()),
            (None, Some(o)) => o.clone(),
            (None, None) => input.with_extension(ext),
        };
        let mut output = std::path::absolute(&output).unwrap_or(output);
        if output == input {
            return Err(format!("{}: refusing to overwrite the input", input.display()));
        }
        // Inputs with the same name from different folders: README (2).pdf…
        let mut n = 2;
        while jobs.iter().any(|j: &Job| same_path(&j.output, &output)) {
            let stem = input.file_stem().unwrap_or_default().to_string_lossy();
            output.set_file_name(format!("{stem} ({n}).{ext}"));
            n += 1;
        }
        jobs.push(Job { input, output });
    }
    Ok(jobs)
}

/// Windows file names ignore case.
fn same_path(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
    } else {
        a == b
    }
}

fn settings(args: &Args, format: Format) -> Result<Settings, String> {
    let mut css = paths::user_css().unwrap_or_default();
    for file in &args.css {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        css.push('\n');
        css.push_str(&server::decode_text(&bytes));
    }
    let default_theme = match format {
        Format::Pdf => Theme::Light,
        Format::Html => Theme::Auto,
    };
    let mut theme = args.theme.unwrap_or(default_theme);
    if format == Format::Pdf && theme == Theme::Auto {
        theme = Theme::Light;
    }
    Ok(Settings {
        theme,
        user_css: (!css.trim().is_empty()).then_some(css),
        wide: args.wide,
    })
}

fn run(args: Args) -> Result<(), String> {
    let format = if args.html || args.output.as_deref().is_some_and(is_html_name) {
        Format::Html
    } else {
        Format::Pdf
    };
    let jobs = plan(&args, format)?;
    let settings = settings(&args, format)?;
    let started = Instant::now();
    let mut failed = 0usize;
    let mut report = |job: &Job, result: Result<usize, String>, took: Duration| match result {
        Ok(bytes) => {
            if !args.quiet {
                println!(
                    "{} -> {} ({}, {:.1}s)",
                    job.input.display(),
                    job.output.display(),
                    human_size(bytes),
                    took.as_secs_f64()
                );
            }
        }
        Err(e) => {
            failed += 1;
            eprintln!("mdv-pdf: {}: {e}", job.input.display());
        }
    };

    match format {
        Format::Html => {
            for job in &jobs {
                let t = Instant::now();
                let result = export::export_html(&job.input, &settings)
                    .map_err(|e| e.to_string())
                    .and_then(|html| write_file(&job.output, html.as_bytes()));
                report(job, result, t.elapsed());
            }
        }
        Format::Pdf => {
            #[cfg(windows)]
            pdf::print_all(&jobs, &settings, &args.print, args.timeout, &mut report)?;
            #[cfg(not(windows))]
            return Err("PDF export needs Windows (Microsoft Edge WebView2). Use --html for an HTML file.".into());
        }
    }

    if failed > 0 {
        return Err(String::new());
    }
    if jobs.len() > 1 && !args.quiet {
        println!("{} files in {:.1}s", jobs.len(), started.elapsed().as_secs_f64());
    }
    if args.open {
        for job in &jobs {
            open_file(&job.output);
        }
    }
    Ok(())
}

/// Write through a temporary file so a viewer never sees half a file.
pub fn write_file(path: &Path, bytes: &[u8]) -> Result<usize, String> {
    let tmp = path.with_extension(format!(
        "{}.part",
        path.extension().and_then(OsStr::to_str).unwrap_or("tmp")
    ));
    std::fs::write(&tmp, bytes)
        .and_then(|()| std::fs::rename(&tmp, path))
        .map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            format!("cannot write {}: {e}", path.display())
        })?;
    Ok(bytes.len())
}

fn human_size(bytes: usize) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1024 * 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

#[cfg(windows)]
fn open_file(path: &Path) {
    pdf::shell_open(path);
}

#[cfg(not(windows))]
fn open_file(path: &Path) {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = std::process::Command::new(opener).arg(path).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Args, String> {
        match parse_args(args.iter().map(OsString::from))? {
            Parsed::Run(a) => Ok(a),
            Parsed::Exit(_) => Err("exit".into()),
        }
    }

    #[test]
    fn parses_options() {
        let a = parse(&[
            "-o",
            "out.pdf",
            "--theme=dark",
            "-pB5",
            "--landscape",
            "-m",
            "10mm,5mm",
            "a.md",
        ])
        .unwrap();
        assert_eq!(a.inputs, vec![PathBuf::from("a.md")]);
        assert_eq!(a.output, Some(PathBuf::from("out.pdf")));
        assert_eq!(a.theme, Some(Theme::Dark));
        assert!(a.print.landscape);
        assert!((a.print.paper.0 - 182.0 / 25.4).abs() < 1e-9);
        let a = parse(&["--scale", "80%", "--", "-weird.md"]).unwrap();
        assert!((a.print.scale - 0.8).abs() < 1e-9);
        assert_eq!(a.inputs, vec![PathBuf::from("-weird.md")]);
        assert!(parse(&["--bogus", "a.md"]).is_err());
        assert!(parse(&["-t"]).is_err());
        assert!(parse(&["-s", "9", "a.md"]).is_err());
    }

    #[test]
    fn plans_outputs() {
        let dir = std::env::temp_dir().join(format!("mdv-pdf-plan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.md"), "# a").unwrap();
        std::fs::write(dir.join("README.md"), "# r").unwrap();
        let a = parse(&[dir.join("a.md").to_str().unwrap()]).unwrap();
        let jobs = plan(&a, Format::Pdf).unwrap();
        assert_eq!(jobs[0].output, dir.join("a.pdf"));
        let out = dir.join("out");
        let a = parse(&[
            "-o",
            out.to_str().unwrap(),
            dir.join("a.md").to_str().unwrap(),
            dir.to_str().unwrap(),
        ])
        .unwrap();
        let jobs = plan(&a, Format::Html).unwrap();
        assert_eq!(jobs[1].input, dir.join("README.md"));
        assert_eq!(jobs[1].output, out.join("README.html"));
        // Same name twice: the second gets a number.
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("sub").join("README.md"), "# s").unwrap();
        let a = parse(&[
            "-o",
            out.to_str().unwrap(),
            dir.to_str().unwrap(),
            dir.join("sub").to_str().unwrap(),
        ])
        .unwrap();
        let jobs = plan(&a, Format::Pdf).unwrap();
        assert_eq!(jobs[0].output, out.join("README.pdf"));
        assert_eq!(jobs[1].output, out.join("README (2).pdf"));
        let a = parse(&[dir.join("missing.md").to_str().unwrap()]).unwrap();
        assert!(plan(&a, Format::Pdf).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn exports_html_end_to_end() {
        let dir = std::env::temp_dir().join(format!("mdv-pdf-html-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("doc.md"), "# Doc\n\n$x^2$\n").unwrap();
        let a = parse(&[
            "-q",
            dir.join("doc.md").to_str().unwrap(),
            "-o",
            dir.join("doc.html").to_str().unwrap(),
        ])
        .unwrap();
        run(a).unwrap();
        let html = std::fs::read_to_string(dir.join("doc.html")).unwrap();
        assert!(html.contains("data-theme-pref=\"auto\""));
        assert!(html.contains("font/woff2;base64"), "KaTeX fonts are embedded");
        std::fs::remove_dir_all(&dir).ok();
    }
}
