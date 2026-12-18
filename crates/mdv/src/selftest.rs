//! `mdv --self-test <dir> <file.md>`: open the file, then check that the page
//! rendered, take a screenshot, switch the theme with the keyboard and edit
//! the file to see live reload work. Timings and results go to
//! `<dir>/result.txt` (used by CI on real Windows machines).
//!
//! The file is modified during the test and restored afterwards: use a copy.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use mdv_core::Theme;
use wry::WebView;

const STEP_TIMEOUT: Duration = Duration::from_secs(30);
const MARKER: &[u8] = b"\n\nmdv self-test: live reload works.\n";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Loading,
    Capturing,
    Theming,
    Reloading,
    Done,
}

pub struct SelfTest {
    dir: PathBuf,
    document: PathBuf,
    started: Instant,
    log: Vec<String>,
    step: Step,
    deadline: Instant,
    original: Option<Vec<u8>>,
    chars_before: Option<f64>,
}

fn ms(d: Duration) -> u128 {
    d.as_millis()
}

/// A number field from the page's stats JSON (`{"chars":123,…}`).
fn json_number(json: &str, key: &str) -> Option<f64> {
    let at = json.find(&format!("\"{key}\":"))? + key.len() + 3;
    let rest = &json[at..];
    let end = rest.find([',', '}']).unwrap_or(rest.len());
    rest[..end].trim().parse().ok()
}

impl SelfTest {
    pub fn new(dir: PathBuf, document: PathBuf, started: Instant, window: Duration, webview: Duration) -> SelfTest {
        SelfTest {
            dir,
            document,
            started,
            log: vec![
                format!("window_shown_ms={}", ms(window)),
                format!("webview_created_ms={}", ms(webview)),
            ],
            step: Step::Loading,
            deadline: Instant::now() + STEP_TIMEOUT,
            original: None,
            chars_before: None,
        }
    }

    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    fn next(&mut self, step: Step) {
        self.step = step;
        self.deadline = Instant::now() + STEP_TIMEOUT;
    }

    /// The page reported that it finished rendering.
    pub fn ready(
        &mut self,
        stats: &str,
        webview: &WebView,
        on_captured: impl FnOnce(Result<(), String>) + 'static,
    ) -> Option<i32> {
        if self.step != Step::Loading {
            return None;
        }
        self.log.push(format!("page_ready_ms={}", ms(self.started.elapsed())));
        self.log.push(format!("stats={stats}"));
        self.chars_before = json_number(stats, "chars");
        if json_number(stats, "brokenImages").unwrap_or(0.0) > 0.0 {
            return Some(self.fail("some images did not load"));
        }
        self.next(Step::Capturing);
        let _ = std::fs::create_dir_all(&self.dir);
        if let Err(e) = capture(webview, self.dir.join("screenshot.png"), on_captured) {
            return Some(self.fail(&format!("cannot take a screenshot: {e}")));
        }
        None
    }

    pub fn captured(&mut self, result: Result<(), String>, webview: &WebView) -> Option<i32> {
        if self.step != Step::Capturing {
            return None;
        }
        if let Err(e) = result {
            return Some(self.fail(&format!("screenshot failed: {e}")));
        }
        self.log.push("screenshot=ok".into());
        self.next(Step::Theming);
        // Press "t" like a user would.
        let _ =
            webview.evaluate_script("document.dispatchEvent(new KeyboardEvent('keydown', {key: 't', bubbles: true}))");
        None
    }

    pub fn theme_changed(&mut self, pref: Theme, effective: Theme) -> Option<i32> {
        if self.step != Step::Theming {
            return None;
        }
        self.log
            .push(format!("theme_after_t={}/{}", pref.name(), effective.name()));
        let original = match std::fs::read(&self.document) {
            Ok(b) => b,
            Err(e) => return Some(self.fail(&format!("cannot read the document: {e}"))),
        };
        let mut changed = original.clone();
        changed.extend_from_slice(MARKER);
        self.original = Some(original);
        self.next(Step::Reloading);
        self.log.push(format!("edited_at_ms={}", ms(self.started.elapsed())));
        if let Err(e) = std::fs::write(&self.document, changed) {
            return Some(self.fail(&format!("cannot edit the document: {e}")));
        }
        None
    }

    pub fn reloaded(&mut self, stats: &str) -> Option<i32> {
        if self.step != Step::Reloading {
            return None;
        }
        self.log.push(format!("reloaded_ms={}", ms(self.started.elapsed())));
        self.restore();
        let before = self.chars_before.unwrap_or(0.0);
        match json_number(stats, "chars") {
            Some(after) if after > before => {
                self.step = Step::Done;
                self.log.push("result=ok".into());
                self.write();
                Some(0)
            }
            _ => Some(self.fail("the reloaded page does not show the edit")),
        }
    }

    /// Record a failure; returns the exit code.
    pub fn fail(&mut self, why: &str) -> i32 {
        self.restore();
        self.log.push(format!("step={:?}", self.step));
        self.log.push(format!("result=FAIL: {why}"));
        self.write();
        1
    }

    fn restore(&mut self) {
        if let Some(original) = self.original.take() {
            let _ = std::fs::write(&self.document, original);
        }
    }

    fn write(&self) {
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(self.dir.join("result.txt"), self.log.join("\n") + "\n");
    }
}

#[cfg(windows)]
fn capture(webview: &WebView, path: PathBuf, done: impl FnOnce(Result<(), String>) + 'static) -> Result<(), String> {
    use webview2_com::CapturePreviewCompletedHandler;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG;
    use windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL;
    use windows::Win32::System::Com::{STGM_CREATE, STGM_WRITE};
    use windows::Win32::UI::Shell::SHCreateStreamOnFileEx;
    use windows_core::HSTRING;
    use wry::WebViewExtWindows;

    let stream = unsafe {
        SHCreateStreamOnFileEx(
            &HSTRING::from(path.as_path()),
            (STGM_CREATE | STGM_WRITE).0,
            FILE_ATTRIBUTE_NORMAL.0,
            true,
            None,
        )
    }
    .map_err(|e| e.message())?;
    let keep = stream.clone();
    let handler = CapturePreviewCompletedHandler::create(Box::new(move |result| {
        // Release the file before reporting, so it is complete on disk.
        drop(keep);
        done(result.map_err(|e| e.message()));
        Ok(())
    }));
    unsafe {
        webview
            .webview()
            .CapturePreview(COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG, &stream, &handler)
    }
    .map_err(|e| e.message())
}

#[cfg(not(windows))]
fn capture(_webview: &WebView, _path: PathBuf, done: impl FnOnce(Result<(), String>) + 'static) -> Result<(), String> {
    // No screenshot support outside WebView2; carry on with the other checks.
    done(Ok(()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::json_number;

    #[test]
    fn reads_stats() {
        let s = r#"{"chars":2376,"images":1,"brokenImages":0,"theme":"dark","scrollHeight":3408}"#;
        assert_eq!(json_number(s, "chars"), Some(2376.0));
        assert_eq!(json_number(s, "scrollHeight"), Some(3408.0));
        assert_eq!(json_number(s, "missing"), None);
    }
}
