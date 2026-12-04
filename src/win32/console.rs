//! Win32 console for the `debug_console` option.
//!
//! A single console window is allocated at startup and kept for the process
//! lifetime; the option only toggles its visibility. Log output always goes to
//! the console, so showing it mid-run reveals the history logged while hidden.

use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{AllocConsole, GetConsoleWindow, SetStdHandle, STD_ERROR_HANDLE};
use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE, SW_SHOW};

use crate::error::{AppError, Result};

/// Whether this process allocated its own console via [`init_console`].
/// [`set_visible`] only manipulates a console we allocated, never a parent
/// terminal the process inherited.
static ALLOCATED: AtomicBool = AtomicBool::new(false);

/// Allocates the single console window (once) and routes stderr into it, then
/// sets its initial visibility.
///
/// Idempotent: when a console already exists (a parent terminal) it is left
/// alone and `visible` is ignored, so a developer's terminal window is never
/// hidden. A fresh allocation is hidden immediately to avoid a flash, then shown
/// only when `visible` is true.
pub fn init_console(visible: bool) -> Result<()> {
    if ALLOCATED.load(Ordering::Relaxed) {
        set_visible(visible);
        return Ok(());
    }
    // SAFETY: AllocConsole attaches a new console to the calling process, or
    // fails if one is already attached.
    let ok = unsafe { AllocConsole() };
    if ok != 0 {
        ALLOCATED.store(true, Ordering::Relaxed);
        redirect_stderr();
        set_window_visible(visible);
        return Ok(());
    }
    // SAFETY: GetLastError reads thread-local state only; it is read immediately
    // after the failing AllocConsole call, before any other Win32 call.
    let code = unsafe { GetLastError() };
    if console_already_present(code) {
        return Ok(());
    }
    Err(AppError::Win32 {
        context: "AllocConsole".to_string(),
        code,
    })
}

/// Shows or hides the console window allocated by [`init_console`].
///
/// No-op when this process never allocated a console (it has a parent terminal,
/// whose visibility is not ours to change).
pub fn set_visible(visible: bool) {
    if !ALLOCATED.load(Ordering::Relaxed) {
        return;
    }
    set_window_visible(visible);
}

/// Shows/hides the current console window (no `ALLOCATED` guard).
fn set_window_visible(visible: bool) {
    // SAFETY: GetConsoleWindow returns the process's console window, or null when
    // there is none (e.g. a redirected, windowless console).
    let hwnd = unsafe { GetConsoleWindow() };
    if hwnd.is_null() {
        return;
    }
    // SAFETY: `hwnd` is the console window handle; `SW_SHOW`/`SW_HIDE` are valid.
    unsafe {
        ShowWindow(hwnd, if visible { SW_SHOW } else { SW_HIDE });
    }
}

/// Points `STD_ERROR_HANDLE` at the just-allocated console screen buffer so the
/// logger's `std::io::stderr()` mirror writes into the window. The opened handle
/// is intentionally kept for the process lifetime (like the leaked run log).
fn redirect_stderr() {
    let name: Vec<u16> = "CONOUT$".encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `name` is a valid null-terminated UTF-16 string for the call's
    // duration; the returned handle is checked before use.
    let handle = unsafe {
        CreateFileW(
            name.as_ptr(),
            GENERIC_WRITE | GENERIC_READ,
            FILE_SHARE_WRITE | FILE_SHARE_READ,
            std::ptr::null_mut(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return;
    }
    // SAFETY: `handle` is a valid console screen buffer handle.
    unsafe {
        SetStdHandle(STD_ERROR_HANDLE, handle);
    }
}

/// Whether `code` means a console already exists (nothing to create).
fn console_already_present(code: u32) -> bool {
    code == ERROR_ACCESS_DENIED
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_denied_means_a_console_already_exists() {
        assert!(console_already_present(ERROR_ACCESS_DENIED));
        // 0 is ERROR_SUCCESS, not an "already present" signal.
        assert!(!console_already_present(0));
        // An unrelated failure must NOT be swallowed as success.
        assert!(!console_already_present(6));
    }

    #[test]
    fn init_console_is_ok_and_idempotent() {
        // Whether the test harness already has a console or not, both calls are a
        // success; the second call must match the first.
        assert!(init_console(false).is_ok());
        assert!(init_console(false).is_ok());
    }
}
