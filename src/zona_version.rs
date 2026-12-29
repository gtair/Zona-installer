//! Installed Zona version detection and version-gated choice filtering.

use std::cmp::Ordering;
use std::path::Path;

use crate::config::{ChoiceNode, VersionGate};
use crate::update::{compare_versions, strip_v};

/// Parses the Zona version out of a profile folder name.
///
/// Profile names follow `ZONA <version> <rest>`, e.g.
/// `ZONA V1.38.5 SSS24 (High Graphics)`. Returns `None` when the name is not a
/// Zona profile or carries no plausible version.
pub fn parse_profile_version(name: &str) -> Option<String> {
    let trimmed = name.trim();
    let rest = strip_prefix_ascii_ci(trimmed, "ZONA")?;
    if !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let token = rest.split_whitespace().next()?;
    let version = strip_v(token);
    if is_version_token(version) {
        Some(version.to_string())
    } else {
        None
    }
}

/// Whether `text` is a dot-separated numeric version (`1.38.5` or `1.38`).
pub(crate) fn is_version_token(text: &str) -> bool {
    if text.is_empty() || !text.starts_with(|c: char| c.is_ascii_digit()) {
        return false;
    }
    text.split('.')
        .all(|segment| !segment.is_empty() && segment.bytes().all(|b| b.is_ascii_digit()))
}

fn strip_prefix_ascii_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}

/// Detects the installed Zona version under `mo2_dir`.
///
/// The profile selected in `ModOrganizer.ini` wins because it is what the game
/// runs. When it carries no Zona version, every profile folder is checked and
/// the highest version found is used.
pub fn detect_installed_zona(mo2_dir: &Path) -> Option<String> {
    selected_profile_version(&mo2_dir.join("ModOrganizer.ini"))
        .or_else(|| highest_profile_version(&mo2_dir.join("profiles")))
}

fn selected_profile_version(ini_path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(ini_path).ok()?;
    let value = text
        .lines()
        .find_map(|line| line.trim().strip_prefix("selected_profile="))?;
    let value = value.trim();
    let profile = value
        .strip_prefix("@ByteArray(")
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(value);
    parse_profile_version(profile)
}

fn highest_profile_version(profiles_dir: &Path) -> Option<String> {
    let entries = std::fs::read_dir(profiles_dir).ok()?;
    let mut best: Option<String> = None;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(version) = parse_profile_version(name) else {
            continue;
        };
        let replace = match &best {
            Some(current) => compare_versions(&version, current) == Ordering::Greater,
            None => true,
        };
        if replace {
            best = Some(version);
        }
    }
    best
}

/// Whether a version gate is satisfied by `installed` against `latest`.
pub fn version_gate_matches(gate: &VersionGate, installed: Option<&str>, latest: &str) -> bool {
    match gate {
        VersionGate::None => installed.is_none(),
        VersionGate::Latest => installed.is_some_and(|v| compare(v, latest) == Ordering::Equal),
        VersionGate::Outdated => is_outdated(installed, latest),
        VersionGate::Exact(target) => {
            installed.is_some_and(|v| compare(v, target) == Ordering::Equal)
        }
    }
}

/// Whether `installed` is strictly older than `latest`.
pub fn is_outdated(installed: Option<&str>, latest: &str) -> bool {
    installed.is_some_and(|v| compare(v, latest) == Ordering::Less)
}

/// Whether the launcher should prompt for a Zona update: an installed version
/// exists and is older than the configured latest.
pub fn update_available(installed: Option<&str>, latest: Option<&str>) -> bool {
    match (installed, latest) {
        (Some(installed), Some(latest)) => is_outdated(Some(installed), latest),
        _ => false,
    }
}

fn compare(a: &str, b: &str) -> Ordering {
    compare_versions(strip_v(a), strip_v(b))
}

/// Filters the choice tree to the branches whose `when` gate matches.
///
/// A hidden node hides its whole subtree. A branch whose children all filter
/// out is dropped as well so the tree never shows a dead branch.
pub fn filter_choices(
    nodes: &[ChoiceNode],
    installed: Option<&str>,
    latest: &str,
) -> Vec<ChoiceNode> {
    nodes
        .iter()
        .filter_map(|node| filter_node(node, installed, latest))
        .collect()
}

fn filter_node(node: &ChoiceNode, installed: Option<&str>, latest: &str) -> Option<ChoiceNode> {
    if let Some(gate) = &node.when {
        if !version_gate_matches(gate, installed, latest) {
            return None;
        }
    }
    let choices = filter_choices(&node.choices, installed, latest);
    if !node.choices.is_empty() && choices.is_empty() {
        return None;
    }
    Some(ChoiceNode {
        choices,
        ..node.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering as AtomicOrdering};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let n = COUNTER.fetch_add(1, AtomicOrdering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "zona_installer_version_{tag}_{}_{}_{}",
            std::process::id(),
            nanos,
            n
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn node(id: &str, when: Option<VersionGate>, children: Vec<ChoiceNode>) -> ChoiceNode {
        ChoiceNode {
            id: id.to_string(),
            label: id.to_string(),
            description: String::new(),
            when,
            choices: children,
        }
    }

    fn leaf(id: &str) -> ChoiceNode {
        node(id, None, Vec::new())
    }

    fn ids(nodes: &[ChoiceNode]) -> Vec<&str> {
        nodes.iter().map(|node| node.id.as_str()).collect()
    }

    #[test]
    fn parses_the_version_from_real_profile_names() {
        assert_eq!(
            parse_profile_version("ZONA V1.38.5 SSS24 (High Graphics)").as_deref(),
            Some("1.38.5")
        );
        assert_eq!(
            parse_profile_version("ZONA V1.38 SSS23.5 (High Graphics)").as_deref(),
            Some("1.38")
        );
        assert_eq!(
            parse_profile_version("ZONA V1.38.5 SSS21 (Low Graphics) No Hud").as_deref(),
            Some("1.38.5")
        );
        assert_eq!(
            parse_profile_version("zona 1.39 potato").as_deref(),
            Some("1.39")
        );
        assert_eq!(
            parse_profile_version("  ZONA V1.38.5 Potato  ").as_deref(),
            Some("1.38.5")
        );
    }

    #[test]
    fn rejects_non_zona_or_malformed_names() {
        for name in [
            "",
            "Default",
            "ZONA",
            "ZONA V",
            "ZONA SSS24",
            "ZONA 1.38.5-SSS24",
            "ZONA .5",
            "ZONA 1..38",
            "ZONA 1.38.",
            "ZONA1.38",
            "Other V1.38.5",
        ] {
            assert_eq!(parse_profile_version(name), None, "name: {name:?}");
        }
    }

    #[test]
    fn detects_the_selected_profile_version_from_modorganizer_ini() {
        let dir = unique_temp_dir("ini");
        std::fs::write(
            dir.join("ModOrganizer.ini"),
            "[General]\nselected_profile=@ByteArray(ZONA V1.38.5 SSS24 (High Graphics))\n",
        )
        .expect("write ini");
        std::fs::create_dir_all(dir.join("profiles").join("ZONA V1.39 Old")).expect("profiles");

        assert_eq!(detect_installed_zona(&dir).as_deref(), Some("1.38.5"));

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn falls_back_to_the_highest_profile_folder_version() {
        let dir = unique_temp_dir("scan");
        let profiles = dir.join("profiles");
        for name in [
            "Default",
            "ZONA V1.38 SSS23.5 (High Graphics)",
            "ZONA V1.38.5 SSS24 (High Graphics)",
            "ZONA V1.9 Old",
        ] {
            std::fs::create_dir_all(profiles.join(name)).expect("profile dir");
        }

        assert_eq!(detect_installed_zona(&dir).as_deref(), Some("1.38.5"));

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn no_zona_profile_means_no_installed_version() {
        let dir = unique_temp_dir("empty");
        std::fs::create_dir_all(dir.join("profiles").join("Default")).expect("default profile");

        assert_eq!(detect_installed_zona(&dir), None);

        std::fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn gates_match_the_expected_installed_versions() {
        assert!(version_gate_matches(&VersionGate::None, None, "1.38.5"));
        assert!(!version_gate_matches(
            &VersionGate::None,
            Some("1.38"),
            "1.38.5"
        ));

        assert!(version_gate_matches(
            &VersionGate::Latest,
            Some("1.38.5"),
            "1.38.5"
        ));
        assert!(version_gate_matches(
            &VersionGate::Latest,
            Some("1.38.5.0"),
            "1.38.5"
        ));
        assert!(!version_gate_matches(
            &VersionGate::Latest,
            Some("1.38"),
            "1.38.5"
        ));
        assert!(!version_gate_matches(&VersionGate::Latest, None, "1.38.5"));

        assert!(version_gate_matches(
            &VersionGate::Outdated,
            Some("1.38"),
            "1.38.5"
        ));
        assert!(!version_gate_matches(
            &VersionGate::Outdated,
            Some("1.38.5"),
            "1.38.5"
        ));
        assert!(!version_gate_matches(
            &VersionGate::Outdated,
            Some("1.39"),
            "1.38.5"
        ));
        assert!(!version_gate_matches(
            &VersionGate::Outdated,
            None,
            "1.38.5"
        ));

        let exact_138 = VersionGate::Exact("1.38".to_string());
        assert!(version_gate_matches(&exact_138, Some("1.38"), "1.38.5"));
        assert!(version_gate_matches(&exact_138, Some("1.38.0"), "1.38.5"));
        assert!(!version_gate_matches(&exact_138, Some("1.38.5"), "1.38.5"));
        assert!(!version_gate_matches(&exact_138, None, "1.38.5"));
    }

    #[test]
    fn update_available_only_when_installed_is_older() {
        assert!(update_available(Some("1.38"), Some("1.38.5")));
        assert!(!update_available(Some("1.38.5"), Some("1.38.5")));
        assert!(!update_available(Some("1.39"), Some("1.38.5")));
        assert!(!update_available(None, Some("1.38.5")));
        assert!(!update_available(Some("1.38"), None));
        assert!(!update_available(None, None));
    }

    #[test]
    fn newer_than_latest_matches_no_gate() {
        let outdated = VersionGate::Outdated;
        let latest = VersionGate::Latest;
        assert!(!version_gate_matches(&outdated, Some("1.39"), "1.38.5"));
        assert!(!version_gate_matches(&latest, Some("1.39"), "1.38.5"));
    }

    #[test]
    fn filter_keeps_only_the_matching_branch_for_each_installed_state() {
        let tree = || {
            vec![
                node(
                    "install_zona",
                    Some(VersionGate::None),
                    vec![leaf("install_leaf")],
                ),
                node(
                    "update_graphics",
                    Some(VersionGate::Latest),
                    vec![leaf("latest_leaf")],
                ),
                node(
                    "update_graphics_legacy",
                    Some(VersionGate::Exact("1.38".to_string())),
                    vec![leaf("legacy_leaf")],
                ),
                node(
                    "update_zona",
                    Some(VersionGate::Outdated),
                    vec![leaf("outdated_leaf")],
                ),
            ]
        };

        let fresh = filter_choices(&tree(), None, "1.38.5");
        assert_eq!(ids(&fresh), vec!["install_zona"]);

        let outdated = filter_choices(&tree(), Some("1.38"), "1.38.5");
        assert_eq!(
            ids(&outdated),
            vec!["update_graphics_legacy", "update_zona"]
        );

        let latest = filter_choices(&tree(), Some("1.38.5"), "1.38.5");
        assert_eq!(ids(&latest), vec!["update_graphics"]);

        let newer = filter_choices(&tree(), Some("1.39"), "1.38.5");
        assert!(newer.is_empty());
    }

    #[test]
    fn filtering_hides_the_whole_subtree_and_drops_empty_branches() {
        let tree = vec![
            node(
                "hidden",
                Some(VersionGate::Latest),
                vec![node("child", None, vec![leaf("grandchild")])],
            ),
            node(
                "empty_branch",
                None,
                vec![node(
                    "gated_leaf",
                    Some(VersionGate::Latest),
                    vec![leaf("gated_grandchild")],
                )],
            ),
            node("visible", None, vec![leaf("visible_leaf")]),
        ];

        let filtered = filter_choices(&tree, Some("1.38"), "1.38.5");
        assert_eq!(ids(&filtered), vec!["visible"]);
        assert_eq!(ids(&filtered[0].choices), vec!["visible_leaf"]);
    }
}
