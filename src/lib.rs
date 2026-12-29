//! Zona Installer library crate. The companion binary (`src/main.rs`) is a thin
//! GUI shell.

pub mod app;
pub mod config;
pub mod error;
pub mod finish;
pub mod gating;
pub mod hashing;
pub mod logging;
pub mod paths;
pub mod pipeline;
pub mod preflight;
pub mod run;
pub mod settings;
pub mod steam;
pub mod template;
pub mod toolout;
pub mod update;
pub mod win32;
pub mod zona_version;
