//! Native Windows error dialogs.

use windows_sys::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDRETRY, MB_ICONERROR, MB_OK, MB_RETRYCANCEL,
};

/// Shows a modal error message box.
///
/// Returns `true` only when `retry` is set and the user chose Retry
/// (`IDRETRY`); an `MB_OK` box always returns `false`.
pub fn show_error(title: &str, message: &str, retry: bool) -> bool {
    let title = title
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect::<Vec<u16>>();
    let message = message
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect::<Vec<u16>>();
    let flags = MB_ICONERROR | if retry { MB_RETRYCANCEL } else { MB_OK };
    // SAFETY: both buffers are NUL-terminated UTF-16 that outlive the call; a
    // null HWND shows the box unowned.
    let result = unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            flags,
        )
    };
    retry && result == IDRETRY
}
