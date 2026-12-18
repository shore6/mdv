//! Live reload: poll the open document (and the user's style.css) for changes.
//!
//! Polling a couple of files is cheap and, unlike change notifications, copes
//! with every way editors save (vim writes a new file and renames it over the
//! old one, some editors truncate and rewrite, network drives drop events).

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

const INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Document,
    Style,
}

type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &Path) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), meta.len()))
}

pub struct Watcher {
    document: Arc<Mutex<PathBuf>>,
}

impl Watcher {
    pub fn spawn(document: PathBuf, style: Option<PathBuf>, notify: impl Fn(Change) + Send + 'static) -> Watcher {
        let shared = Arc::new(Mutex::new(document));
        let target = shared.clone();
        let _ = std::thread::Builder::new().name("mdv-watch".into()).spawn(move || {
            let mut path = target.lock().map(|p| p.clone()).unwrap_or_default();
            let mut doc = stamp(&path);
            let mut css = style.as_deref().map(stamp);
            loop {
                std::thread::sleep(INTERVAL);
                let now = target.lock().map(|p| p.clone()).unwrap_or_default();
                if now != path {
                    // Navigated to another document: start over.
                    path = now;
                    doc = stamp(&path);
                    continue;
                }
                let s = stamp(&path);
                if s != doc {
                    doc = s;
                    // A file that is briefly missing mid-save is not news.
                    if s.is_some() {
                        notify(Change::Document);
                    }
                }
                if let Some(style_path) = &style {
                    let s = stamp(style_path);
                    if Some(s) != css {
                        css = Some(s);
                        notify(Change::Style);
                    }
                }
            }
        });
        Watcher { document: shared }
    }

    /// Follow another document (after a link was followed in the window).
    pub fn watch(&self, path: PathBuf) {
        if let Ok(mut p) = self.document.lock() {
            *p = path;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn notices_changes_and_renames() {
        let dir = std::env::temp_dir().join(format!("mdv-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("a.md");
        std::fs::write(&doc, "one").unwrap();
        let (tx, rx) = mpsc::channel();
        let w = Watcher::spawn(doc.clone(), None, move |c| {
            let _ = tx.send(c);
        });
        std::thread::sleep(INTERVAL * 2);
        std::fs::write(&doc, "two!").unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok(Change::Document));
        // Save by writing a new file and renaming it over the old one (vim).
        let tmp = dir.join("a.md.tmp");
        std::fs::write(&tmp, "three!!").unwrap();
        std::fs::rename(&tmp, &doc).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok(Change::Document));
        // Following a link switches files without a spurious reload.
        let other = dir.join("b.md");
        std::fs::write(&other, "b").unwrap();
        w.watch(other.clone());
        std::thread::sleep(INTERVAL * 3);
        assert!(rx.try_recv().is_err());
        std::fs::write(&other, "bb").unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(3)), Ok(Change::Document));
        std::fs::remove_dir_all(&dir).ok();
    }
}
