//! Windows Firewall rules for the bundled `aria2c.exe`, managed through
//! `netsh advfirewall`. The app runs elevated (see the release manifest), so
//! the rules are created under the real firewall rather than a per-user scope.

use std::path::Path;
use std::process::Command;

use crate::error::{AppError, Result};

/// The fixed rule name for inbound aria2c traffic.
const RULE_IN: &str = "Zona Installer - aria2c inbound";
/// The fixed rule name for outbound aria2c traffic.
const RULE_OUT: &str = "Zona Installer - aria2c outbound";

/// Whether both rules are present (the checkbox's on state).
pub fn enabled() -> bool {
    rule_exists(RULE_IN) && rule_exists(RULE_OUT)
}

/// Sets both rules to the given state.
///
/// Idempotent: enabling deletes any existing rules first, then adds exactly one
/// inbound and one outbound rule, so a partial state (or a stray duplicate)
/// never persists. Disabling removes both, tolerating an already-absent rule.
/// `aria2` is the bundled binary the rules filter on.
pub fn set_enabled(aria2: &Path, enabled: bool) -> Result<()> {
    delete_rule(RULE_IN)?;
    delete_rule(RULE_OUT)?;
    if enabled {
        add_rule(RULE_IN, "in", aria2)?;
        add_rule(RULE_OUT, "out", aria2)?;
    }
    Ok(())
}

/// Whether a single rule of `name` exists (a zero exit from `show rule`).
fn rule_exists(name: &str) -> bool {
    let name_arg = format!("name={name}");
    let output = Command::new("netsh")
        .args([
            "advfirewall",
            "firewall",
            "show",
            "rule",
            name_arg.as_str(),
        ])
        .output();
    matches!(output, Ok(output) if output.status.success())
}

fn add_rule(name: &str, direction: &str, program: &Path) -> Result<()> {
    let name_arg = format!("name={name}");
    let dir_arg = format!("dir={direction}");
    let program_arg = format!("program={}", program.display());
    run_netsh(
        &[
            "advfirewall",
            "firewall",
            "add",
            "rule",
            name_arg.as_str(),
            dir_arg.as_str(),
            "action=allow",
            program_arg.as_str(),
            "enable=yes",
        ],
        "add rule",
    )
}

fn delete_rule(name: &str) -> Result<()> {
    // Removing an already-absent rule is the desired end state (this happens
    // when only one of the two rules is present), so skip it instead of letting
    // netsh fail on the lookup.
    if !rule_exists(name) {
        return Ok(());
    }
    let name_arg = format!("name={name}");
    run_netsh(
        &["advfirewall", "firewall", "delete", "rule", name_arg.as_str()],
        "delete rule",
    )
}

/// Runs a `netsh advfirewall ...` command and requires a zero exit code.
fn run_netsh(args: &[&str], context: &str) -> Result<()> {
    let output = Command::new("netsh")
        .args(args)
        .output()
        .map_err(|source| AppError::Io {
            context: format!("run netsh ({context})"),
            path: None,
            source,
        })?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stderr = stderr.trim();
    Err(AppError::Io {
        context: format!("netsh {context}"),
        path: None,
        source: std::io::Error::other(if stderr.is_empty() {
            "netsh returned a non-zero exit".to_string()
        } else {
            stderr.to_string()
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing rule must report as absent. This only *queries* the firewall,
    /// so it needs no elevation.
    #[test]
    fn a_missing_rule_is_not_enabled() {
        assert!(!rule_exists("Zona Installer - a rule that does not exist"));
    }
}
