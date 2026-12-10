//! Raw Win32 wrappers. Each submodule isolates the unsafe FFI.

pub mod console;
pub mod drives;
pub mod firewall;
pub mod job;
pub mod messagebox;
pub mod process;
pub mod registry;
pub mod relocate;
pub mod shortcut;
pub mod single_instance;
pub mod taskbar;
