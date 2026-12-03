//! Process-list queries: "is this executable running" and bounded waits for it
//! to exit. Used to coordinate with a running Steam client.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};

/// Whether any running process carries the given executable file name
/// (case-insensitive), e.g. `"steam.exe"`.
pub fn is_running(exe_name: &str) -> bool {
    // SAFETY: CreateToolhelp32Snapshot takes no pointers; the returned handle is
    // checked against INVALID_HANDLE_VALUE and closed below.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return false;
    }

    let mut entry: PROCESSENTRY32W = unsafe { std::mem::zeroed() };
    entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;

    let mut found = false;
    // SAFETY: `entry` is a live, correctly-sized PROCESSENTRY32W that outlives
    // each call; the snapshot handle is a valid toolhelp snapshot. The loop
    // advances with Process32NextW until it returns 0.
    let mut result = unsafe { Process32FirstW(snapshot, &mut entry) };
    while result != 0 {
        let name = wide_to_string(&entry.szExeFile);
        if name.eq_ignore_ascii_case(exe_name) {
            found = true;
            break;
        }
        result = unsafe { Process32NextW(snapshot, &mut entry) };
    }

    // SAFETY: `snapshot` is a valid handle returned by CreateToolhelp32Snapshot.
    unsafe { CloseHandle(snapshot) };
    found
}

/// Waits up to `timeout` for every process named `exe_name` to disappear.
///
/// Returns `true` once none remain (or immediately when none are running).
pub fn wait_until_gone(exe_name: &str, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if !is_running(exe_name) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    !is_running(exe_name)
}

/// Decodes a fixed-size wide `szExeFile` field, stopping at the first NUL.
fn wide_to_string(buffer: &[u16]) -> String {
    let end = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;

    /// Spawns a long-running `ping.exe` and checks that `is_running` detects it
    /// and `wait_until_gone` observes its exit. `ping.exe` is always present on
    /// Windows and does not need elevation.
    #[test]
    fn detects_and_waits_for_a_real_spawned_process() {
        let mut child = Command::new("ping.exe")
            .args(["-n", "60", "127.0.0.1"])
            .spawn()
            .expect("spawn ping");

        assert!(
            is_running("ping.exe"),
            "is_running must detect a just-spawned ping.exe"
        );

        child.kill().expect("kill ping");
        child.wait().expect("reap ping");
        assert!(
            wait_until_gone("ping.exe", Duration::from_secs(5)),
            "wait_until_gone must observe ping.exe exit"
        );
    }

    /// Reports whether `steam.exe` is currently visible to the snapshot. This
    /// is a diagnostic, not an assertion: Steam may legitimately not be
    /// running.
    #[test]
    fn steam_detection_diagnostic() {
        println!("is_running(steam.exe) = {}", is_running("steam.exe"));
    }
}
