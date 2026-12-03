//! Raw registry reads for discovering installs (currently Steam).

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
    KEY_READ,
};

/// A predefined registry hive to read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hive {
    /// `HKEY_CURRENT_USER`.
    CurrentUser,
    /// `HKEY_LOCAL_MACHINE`.
    LocalMachine,
}

fn handle(hive: Hive) -> HKEY {
    match hive {
        Hive::CurrentUser => HKEY_CURRENT_USER,
        Hive::LocalMachine => HKEY_LOCAL_MACHINE,
    }
}

/// Reads a `REG_SZ` string value from `hive\subkey\value_name`.
///
/// Returns `None` when the key or value is missing, or the value is not a
/// string. Reads nothing but the requested value, so the caller decides what a
/// missing value means.
pub fn read_string(hive: Hive, subkey: &str, value_name: &str) -> Option<String> {
    let subkey = to_wide_null(subkey);
    let mut key: HKEY = std::ptr::null_mut();
    // SAFETY: `subkey` is a NUL-terminated UTF-16 buffer that outlives the call;
    // `key` is written with the opened handle on success. KEY_READ is the least
    // privilege needed for RegQueryValueExW.
    let result = unsafe { RegOpenKeyExW(handle(hive), subkey.as_ptr(), 0, KEY_READ, &mut key) };
    if result != ERROR_SUCCESS {
        return None;
    }
    let value = read_value(key, value_name);
    // SAFETY: `key` is a valid open handle returned by RegOpenKeyExW.
    unsafe { RegCloseKey(key) };
    value
}

/// Reads one value from an already-open key (the `RegQueryValueExW` two-call
/// size-then-read pattern).
fn read_value(key: HKEY, value_name: &str) -> Option<String> {
    let value_name = to_wide_null(value_name);
    let mut size: u32 = 0;
    let mut kind: u32 = 0;
    // SAFETY: both pointers are NUL-terminated buffers that outlive the call;
    // a null data buffer with a size pointer asks RegQueryValueExW only for the
    // byte length of the value.
    let result = unsafe {
        RegQueryValueExW(
            key,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            std::ptr::null_mut(),
            &mut size,
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    // `size` is in bytes; the +1 keeps room for a terminator if the value is
    // not NUL-terminated.
    let mut buffer: Vec<u16> = vec![0u16; (size as usize / 2) + 1];
    // SAFETY: `buffer` is a writable `[u16]` of the size RegQueryValueExW
    // reported (plus slack) that outlives the call; `size` is updated with the
    // actual bytes written.
    let result = unsafe {
        RegQueryValueExW(
            key,
            value_name.as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            buffer.as_mut_ptr() as *mut _,
            &mut size,
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}

/// Encodes `text` as a NUL-terminated UTF-16 buffer for the `*W` Win32 APIs.
fn to_wide_null(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
