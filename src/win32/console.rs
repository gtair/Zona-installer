//! Win32 console allocation for the `debug_console` option.

use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{
    GetLastError, ERROR_ACCESS_DENIED, GENERIC_READ, GENERIC_WRITE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::Console::{AllocConsole, FreeConsole, SetStdHandle, STD_ERROR_HANDLE};

use crate::error::{AppError, Result};

/// Whether this process allocated a console via [`show_console`]. [`hide_console`]
/// only frees a console we created, never a parent terminal the process inherited.
static ALLOCATED: AtomicBool = AtomicBool::new(false);

/// Allocates a real Windows console window for this process and routes stderr
/// into it, so the log mirror actually appears in the window.
///
/// Idempotent: returns `Ok(())` if a console was created, or if the process
/// already had one (`AllocConsole` reports `ERROR_ACCESS_DENIED` in that case,
/// which is a success for this function). Any other `AllocConsole` failure is
/// returned as [`AppError::Win32`].
pub fn show_console() -> Result<()> {
    // SAFETY: AllocConsole takes no arguments; it attaches a new console to the
    // calling process, or fails if one is already attached.
    let ok = unsafe { AllocConsole() };
    if ok != 0 {
        ALLOCATED.store(true, Ordering::Relaxed);
        redirect_stderr();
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

/// Frees a console this process allocated, closing its window.
///
/// No-op when the process never allocated one (so a parent terminal console is
/// left untouched).
pub fn hide_console() {
    if ALLOCATED.swap(false, Ordering::Relaxed) {
        // SAFETY: FreeConsole detaches the console we allocated earlier.
        unsafe {
            FreeConsole();
        }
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
    fn show_console_is_ok_and_idempotent() {
        // Whether the test harness already has a console or not, both paths are
        // a success for `show_console`; the second call must match the first.
        assert!(show_console().is_ok());
        assert!(show_console().is_ok());
    }
}
