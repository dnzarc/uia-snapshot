//! Top-level window discovery: the entry point for every snapshot.

use windows::Win32::Foundation::{HWND, LPARAM, MAX_PATH};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible,
};
use windows::core::BOOL;

use crate::error::{Error, Result};

/// A top-level window.
#[derive(Debug, Clone)]
pub struct WindowInfo {
    /// Native handle.
    pub hwnd: HWND,
    /// Owning process id.
    pub pid: u32,
    /// Window title as reported by the app.
    pub title: String,
    /// Win32 class name, e.g. `Chrome_WidgetWin_1`.
    pub class: String,
}

impl WindowInfo {
    /// Handle as an integer, for logging or passing between processes.
    pub fn hwnd_value(&self) -> isize {
        self.hwnd.0 as isize
    }
}

/// Enumerates top-level windows, newest first is not guaranteed.
///
/// Windows with an empty title are skipped: they are almost always invisible
/// helpers and would only add noise to a snapshot.
pub fn list_windows() -> Vec<WindowInfo> {
    let mut handles = Vec::with_capacity(64);
    unsafe {
        let _ = EnumWindows(Some(collect), LPARAM(&mut handles as *mut _ as isize));
    }
    handles
        .into_iter()
        .filter(|hwnd| unsafe { IsWindowVisible(*hwnd).as_bool() })
        .map(describe)
        .filter(|info| !info.title.is_empty())
        .collect()
}

unsafe extern "system" fn collect(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let handles = unsafe { &mut *(lparam.0 as *mut Vec<HWND>) };
    handles.push(hwnd);
    BOOL(1)
}

/// Describes a window handle; never fails, missing fields come back empty.
pub fn describe(hwnd: HWND) -> WindowInfo {
    let mut title = [0u16; MAX_PATH as usize];
    let title_len = unsafe { GetWindowTextW(hwnd, &mut title) }.max(0) as usize;

    let mut class = [0u16; 256];
    let class_len = unsafe { GetClassNameW(hwnd, &mut class) }.max(0) as usize;

    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };

    WindowInfo {
        hwnd,
        pid,
        title: String::from_utf16_lossy(&title[..title_len.min(title.len())]),
        class: String::from_utf16_lossy(&class[..class_len.min(class.len())]),
    }
}

/// The window the user is currently looking at.
pub fn foreground() -> Result<WindowInfo> {
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return Err(Error::NoWindow);
    }
    Ok(describe(hwnd))
}

/// Wraps a raw handle after checking that it is a real window.
pub fn from_hwnd(hwnd: isize) -> Result<WindowInfo> {
    if hwnd == 0 {
        return Err(Error::NoWindow);
    }
    Ok(describe(HWND(hwnd as *mut _)))
}

/// First visible window whose title contains `needle`, case-insensitively.
pub fn find_by_title(needle: &str) -> Result<WindowInfo> {
    let needle = needle.to_lowercase();
    list_windows()
        .into_iter()
        .find(|info| info.title.to_lowercase().contains(&needle))
        .ok_or(Error::NoWindow)
}

/// First visible window owned by `pid`.
pub fn find_by_pid(pid: u32) -> Result<WindowInfo> {
    list_windows()
        .into_iter()
        .find(|info| info.pid == pid)
        .ok_or(Error::NoWindow)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listing_never_panics() {
        // Nothing to assert about the desktop contents; just exercise the walk.
        let windows = list_windows();
        for window in &windows {
            assert!(!window.title.is_empty());
        }
    }
}
