//! Windows specifics: detaching from the terminal, talking to the console
//! from a GUI program, native dialogs, shell integration and title bar colours.

use std::ffi::{c_void, OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows::core::{w, BOOL, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{
    CloseHandle, COLORREF, ERROR_ACCESS_DENIED, ERROR_SUCCESS, GENERIC_READ, GENERIC_WRITE, HANDLE, HWND,
};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, WriteFile, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Console::{
    AttachConsole, FreeConsole, GetConsoleMode, GetStdHandle, WriteConsoleW, ATTACH_PARENT_PROCESS, CONSOLE_MODE,
    STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
use windows::Win32::System::Threading::{
    CreateProcessW, CREATE_BREAKAWAY_FROM_JOB, CREATE_NEW_PROCESS_GROUP, DETACHED_PROCESS, PROCESS_INFORMATION,
    STARTUPINFOW,
};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, MessageBoxW, SetForegroundWindow, MB_ICONERROR, MB_ICONINFORMATION, MB_OK, SW_SHOWNORMAL,
};

use crate::cmdline::push_arg;

fn wide(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain(Some(0)).collect()
}

/// Start this executable again as a detached process (no console, no
/// inherited handles, outside the terminal's job) with `args`, so the
/// terminal (or vim's `:!`, or Git Bash) gets control back immediately.
pub fn spawn_detached(args: &[OsString]) -> Result<u32, String> {
    let exe = std::env::current_exe().map_err(|e| format!("cannot find mdv.exe: {e}"))?;
    let mut cmd: Vec<u16> = Vec::new();
    push_arg(&mut cmd, &exe.as_os_str().encode_wide().collect::<Vec<_>>());
    for a in args {
        push_arg(&mut cmd, &a.encode_wide().collect::<Vec<_>>());
    }
    cmd.push(0);
    let app = wide(exe.as_os_str());
    // Do not keep the terminal's current directory busy.
    let dir = exe.parent().map(|d| wide(d.as_os_str()));
    let startup = STARTUPINFOW {
        cb: std::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let base = DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP;
    // Breaking away from the terminal's job keeps the window open when the
    // terminal closes; some jobs forbid it, so retry without.
    for flags in [base | CREATE_BREAKAWAY_FROM_JOB, base] {
        let mut info = PROCESS_INFORMATION::default();
        let mut cmd_buf = cmd.clone();
        let result = unsafe {
            CreateProcessW(
                PCWSTR(app.as_ptr()),
                Some(PWSTR(cmd_buf.as_mut_ptr())),
                None,
                None,
                false,
                flags,
                None,
                dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
                &startup,
                &mut info,
            )
        };
        match result {
            Ok(()) => unsafe {
                // Let the new window come to the front.
                let _ = AllowSetForegroundWindow(info.dwProcessId);
                let _ = CloseHandle(info.hThread);
                let _ = CloseHandle(info.hProcess);
                return Ok(info.dwProcessId);
            },
            Err(e) if e.code() == ERROR_ACCESS_DENIED.to_hresult() && flags.contains(CREATE_BREAKAWAY_FROM_JOB) => {
                continue
            }
            Err(e) => return Err(format!("cannot start mdv: {}", e.message())),
        }
    }
    Err("cannot start mdv".into())
}

/// Print help or an error message. mdv is a GUI program, so it has no console
/// of its own: write to redirected output if there is some, else to the
/// console of the terminal that started us, else show a message box.
pub fn print_text(text: &str, is_error: bool) {
    unsafe {
        let which = if is_error { STD_ERROR_HANDLE } else { STD_OUTPUT_HANDLE };
        if let Ok(h) = GetStdHandle(which) {
            if !h.0.is_null() && write_handle(h, text) {
                return;
            }
        }
        if AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
            let written = CreateFileW(
                w!("CONOUT$"),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
            .map(|h| {
                // The prompt is usually already back: start on a fresh line.
                let ok = write_handle(h, &format!("\r\n{}", text.replace('\n', "\r\n")));
                let _ = CloseHandle(h);
                ok
            })
            .unwrap_or(false);
            let _ = FreeConsole();
            if written {
                return;
            }
        }
        message_box(text, is_error);
    }
}

unsafe fn write_handle(h: HANDLE, text: &str) -> bool {
    let mut mode = CONSOLE_MODE::default();
    unsafe {
        if GetConsoleMode(h, &mut mode).is_ok() {
            let utf16: Vec<u16> = text.encode_utf16().collect();
            WriteConsoleW(h, &utf16, None, None).is_ok()
        } else {
            WriteFile(h, Some(text.as_bytes()), None, None).is_ok()
        }
    }
}

pub fn message_box(text: &str, is_error: bool) {
    let style = MB_OK | if is_error { MB_ICONERROR } else { MB_ICONINFORMATION };
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("mdv"), style);
    }
}

/// "Open" dialog for Markdown files.
pub fn open_file_dialog(owner: Option<isize>, start_dir: Option<&Path>) -> Option<PathBuf> {
    let filter: Vec<u16> = "Markdown (*.md, *.markdown, …)\0*.md;*.markdown;*.mdown;*.mkd;*.mkdn;*.mdwn;*.mdtxt;*.mdtext;*.rmd;*.qmd;*.txt\0All files (*.*)\0*.*\0\0"
        .encode_utf16()
        .collect();
    let mut file = vec![0u16; 32 * 1024];
    let dir = start_dir.map(|d| wide(d.as_os_str()));
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner.map(|h| HWND(h as *mut c_void)).unwrap_or_default(),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        nFilterIndex: 1,
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrInitialDir: dir.as_ref().map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY,
        ..Default::default()
    };
    if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(PathBuf::from(OsString::from_wide(&file[..len])))
}

/// Open a URL or file with its default handler.
pub fn shell_open(target: &OsStr) {
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(target),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Show a file selected in Explorer (for files we should not run).
pub fn reveal_in_explorer(path: &Path) {
    let mut args = OsString::from("/select,");
    args.push(path.as_os_str());
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            w!("explorer.exe"),
            &HSTRING::from(args.as_os_str()),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

/// Whether apps should use dark mode (Settings > Personalization > Colors).
pub fn system_prefers_dark() -> bool {
    let mut value: u32 = 1;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut c_void),
            Some(&mut size),
        )
    };
    status == ERROR_SUCCESS && value == 0
}

/// Colour the title bar like the page (Windows 11; Windows 10 only takes the
/// dark/light hint).
pub fn set_title_bar(hwnd: isize, background: (u8, u8, u8), text: (u8, u8, u8), dark: bool) {
    let hwnd = HWND(hwnd as *mut c_void);
    let colorref = |(r, g, b): (u8, u8, u8)| COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16);
    let dark = BOOL::from(dark);
    let caption = colorref(background);
    let text = colorref(text);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const BOOL as *const c_void,
            4,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CAPTION_COLOR,
            &caption as *const COLORREF as *const c_void,
            4,
        );
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, &text as *const COLORREF as *const c_void, 4);
    }
}

/// The part of the window's monitor not taken by the taskbar, in physical
/// pixels: (left, top, right, bottom).
pub fn work_area(hwnd: isize) -> Option<(i32, i32, i32, i32)> {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let monitor = MonitorFromWindow(HWND(hwnd as *mut c_void), MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return None;
        }
    }
    let r = info.rcWork;
    Some((r.left, r.top, r.right, r.bottom))
}

pub fn bring_to_front(hwnd: isize) {
    unsafe {
        let _ = SetForegroundWindow(HWND(hwnd as *mut c_void));
    }
}
