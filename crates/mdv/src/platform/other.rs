//! Fallbacks for non-Windows systems (development and testing only).

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn spawn_detached(args: &[OsString]) -> Result<u32, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Command::new(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|c| c.id())
        .map_err(|e| format!("cannot start mdv: {e}"))
}

pub fn print_text(text: &str, is_error: bool) {
    if is_error {
        eprint!("{text}");
    } else {
        print!("{text}");
    }
}

pub fn message_box(text: &str, _is_error: bool) {
    eprintln!("{text}");
}

pub fn open_file_dialog(_owner: Option<isize>, _start_dir: Option<&Path>) -> Option<PathBuf> {
    None
}

pub fn shell_open(target: &OsStr) {
    let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
    let _ = Command::new(opener).arg(target).spawn();
}

pub fn reveal_in_explorer(path: &Path) {
    if let Some(dir) = path.parent() {
        shell_open(dir.as_os_str());
    }
}

pub fn system_prefers_dark() -> bool {
    false
}

pub fn set_title_bar(_hwnd: isize, _background: (u8, u8, u8), _text: (u8, u8, u8), _dark: bool) {}

pub fn work_area(_hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    None
}

pub fn bring_to_front(_hwnd: isize) {}
