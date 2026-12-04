//! Installer-local user-settings persistence.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{AppError, Result};

/// The only `settings.yaml` schema version this build understands.
const SUPPORTED_VERSION: u32 = 1;

/// Installer-local flags that persist across runs.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub version: u32,
    pub desktop_shortcut_created: bool,
    /// Whether the debug console window is shown (settings-sheet "Debug console").
    pub debug_console: bool,
    /// Whether the log file records DEBUG (settings-sheet "Debug log"); otherwise
    /// the file stays at WARN.
    pub log_debug: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SUPPORTED_VERSION,
            desktop_shortcut_created: false,
            debug_console: false,
            log_debug: false,
        }
    }
}

/// Loads `path`, falling back to defaults when it is missing or unreadable,
/// malformed, or carries an unsupported `version`.
pub fn load(path: &Path) -> Settings {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            log::warn!("failed to read settings from {}: {err}", path.display());
            return Settings::default();
        }
    };

    match serde_yaml::from_str::<Settings>(&text) {
        Ok(settings) if settings.version == SUPPORTED_VERSION => settings,
        Ok(settings) => {
            log::warn!(
                "unsupported settings version {} in {}",
                settings.version,
                path.display()
            );
            Settings::default()
        }
        Err(err) => {
            log::warn!("failed to parse settings from {}: {err}", path.display());
            Settings::default()
        }
    }
}

/// Serializes `settings` and atomically replaces `path` via a sibling temp file.
pub fn save(path: &Path, settings: &Settings) -> Result<()> {
    let yaml = serde_yaml::to_string(settings).map_err(|err| AppError::Io {
        context: "serialize settings".to_string(),
        path: Some(path.to_path_buf()),
        source: std::io::Error::other(err.to_string()),
    })?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| AppError::Io {
            context: "create settings directory".to_string(),
            path: Some(parent.to_path_buf()),
            source,
        })?;
    }

    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);

    std::fs::write(&tmp, &yaml).map_err(|source| AppError::Io {
        context: "write settings temp file".to_string(),
        path: Some(tmp.clone()),
        source,
    })?;
    std::fs::rename(&tmp, path).map_err(|source| AppError::Io {
        context: "commit settings file".to_string(),
        path: Some(path.to_path_buf()),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pid = std::process::id();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("zona_installer_settings_{tag}_{pid}_{nanos}_{n}"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn cleanup(path: &Path) {
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn load_missing_file_returns_defaults() {
        let dir = unique_temp_dir("missing");
        let path = dir.join("settings.yaml");

        assert_eq!(load(&path), Settings::default());
        cleanup(&dir);
    }

    #[test]
    fn save_then_load_round_trips() {
        let dir = unique_temp_dir("roundtrip");
        let path = dir.join("nested").join("settings.yaml");
        let settings = Settings {
            version: 1,
            desktop_shortcut_created: true,
            debug_console: true,
            log_debug: true,
        };

        save(&path, &settings).expect("save settings");
        assert_eq!(load(&path), settings);
        cleanup(&dir);
    }

    #[test]
    fn load_invalid_yaml_returns_defaults() {
        let dir = unique_temp_dir("invalid");
        let path = dir.join("settings.yaml");
        std::fs::write(&path, "version: [").expect("write fixture");

        assert_eq!(load(&path), Settings::default());
        cleanup(&dir);
    }
}
