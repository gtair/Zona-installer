//! "Add to Steam" as a non-Steam game.
//!
//! Writes one entry into every local Steam user's `shortcuts.vdf` and copies the
//! bundled grid artwork into each user's `config\grid\` folder. The entry points
//! at the installer itself (the launcher), so Steam's Play opens the
//! "Launch installer / Launch Mod Organizer / Launch Zona" window.
//!
//! Steam reads `shortcuts.vdf` at start and rewrites it on exit, so a change
//! made while Steam is running is lost. The add/remove entry points therefore
//! gracefully shut Steam down first (no relaunch); the caller offers a separate
//! "restart Steam" action to bring it back up.

pub(crate) mod vdf;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::error::{AppError, ErrorId, Result};
use crate::win32::{process, registry};

use vdf::{parse, serialize, Document, Entry, Node};

/// The name shown in the Steam library.
pub const APP_NAME: &str = "S.T.A.L.K.E.R. Zona";

const STEAM_EXE: &str = "steam.exe";

/// How long to wait for Steam to exit after a graceful shutdown request.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(20);

/// The bundled artwork (relative to `<installer>\dependencies\steam\`).
const COVER_FILE: &str = "cover_600x900.jpg"; // 600x900 portrait/library tile
const HEADER_FILE: &str = "wide-cover_920x430.jpg"; // 920x430 header capsule
const HERO_FILE: &str = "background_3840x1240.jpg"; // 3840x1240 hero
const LOGO_FILE: &str = "logo_720x720.png"; // 720x720 transparent logo

/// The result of adding/removing a shortcut across all local users.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Outcome {
    /// Number of users whose `shortcuts.vdf` was written.
    pub users: usize,
    /// `true` when Steam was running, had to be closed to apply the change,
    /// and was relaunched afterwards.
    pub steam_restarted: bool,
}

/// Adds the launcher (`exe`) as a non-Steam game for every local user, copying
/// the bundled artwork from `art_dir` into each user's grid folder.
///
/// `exe` is used both as the `Exe` value written to `shortcuts.vdf` and as the
/// input to the appid hash, so the entry and its artwork stay consistent.
pub fn add_shortcut(exe: &Path, art_dir: &Path) -> Result<Outcome> {
    let steam = require_steam()?;
    let steam_closed = ensure_closed(&steam)?;

    let exe_str = exe.display().to_string();
    let ids = grid_ids_for(&exe_str);

    let mut users = 0;
    if let Ok(folders) = user_folders(&steam) {
        for folder in folders {
            let config_dir = steam.join("userdata").join(&folder).join("config");
            match apply_to_user(&config_dir, &exe_str, &ids, art_dir) {
                Ok(()) => users += 1,
                Err(error) => {
                    log::warn!(target: "steam:add", "user {folder} skipped: {error}");
                }
            }
        }
    }

    let steam_restarted = relaunch_if_closed(&steam, steam_closed);

    if users == 0 {
        return Err(AppError::Fatal {
            message: "could not add the shortcut for any Steam user".to_string(),
            error_id: ErrorId::new("E_STEAM_WRITE"),
            log_path: None,
        });
    }
    Ok(Outcome {
        users,
        steam_restarted,
    })
}

/// Removes the launcher shortcut from every local user and deletes the artwork
/// it installed. A missing Steam install counts as "already removed".
pub fn remove_shortcut(exe: &Path) -> Result<Outcome> {
    let steam = match steam_root() {
        Some(steam) => steam,
        None => return Ok(Outcome::default()),
    };
    let steam_closed = ensure_closed(&steam)?;

    let exe_str = exe.display().to_string();
    let ids = grid_ids_for(&exe_str);

    let mut users = 0;
    if let Ok(folders) = user_folders(&steam) {
        for folder in folders {
            let config_dir = steam.join("userdata").join(&folder).join("config");
            match remove_from_user(&config_dir, &exe_str, &ids) {
                Ok(changed) => {
                    if changed {
                        users += 1;
                    }
                }
                Err(error) => {
                    log::warn!(target: "steam:remove", "user {folder} skipped: {error}");
                }
            }
        }
    }

    let steam_restarted = relaunch_if_closed(&steam, steam_closed);
    Ok(Outcome {
        users,
        steam_restarted,
    })
}

/// Relaunches Steam after it was closed to apply a change. Best-effort: a
/// launch failure is logged, never fatal (the file change already persisted).
fn relaunch_if_closed(steam: &Path, steam_closed: bool) -> bool {
    if !steam_closed {
        return false;
    }
    let exe = steam.join(STEAM_EXE);
    match launch_steam(&exe) {
        Ok(()) => true,
        Err(error) => {
            log::warn!(target: "steam:relaunch", "could not relaunch Steam: {error}");
            false
        }
    }
}

pub fn is_running() -> bool {
    process::is_running(STEAM_EXE)
}

// ---------------------------------------------------------------------------
// Steam discovery
// ---------------------------------------------------------------------------

/// Resolves the Steam install folder, registry first, then the usual
/// `%ProgramFiles(x86)%\Steam` location.
fn steam_root() -> Option<PathBuf> {
    let candidates = steam_roots();
    candidates
        .iter()
        .find(|root| root.join(STEAM_EXE).is_file() || root.join("userdata").is_dir())
        .cloned()
        // If none of the candidates look like a real install, still prefer the
        // first one so a later error mentions a plausible path.
        .or_else(|| candidates.into_iter().next())
}

/// Candidate Steam install paths, in preference order: the current user's
/// registry value first, then the 32-bit and 64-bit machine keys, and finally
/// the conventional `%ProgramFiles(x86)%\Steam` location.
fn steam_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for (hive, key, value) in [
        (
            registry::Hive::CurrentUser,
            r"Software\Valve\Steam",
            "SteamPath",
        ),
        (
            registry::Hive::LocalMachine,
            r"SOFTWARE\WOW6432Node\Valve\Steam",
            "InstallPath",
        ),
        (
            registry::Hive::LocalMachine,
            r"SOFTWARE\Valve\Steam",
            "InstallPath",
        ),
    ] {
        if let Some(raw) = registry::read_string(hive, key, value) {
            let path = PathBuf::from(raw.trim().replace('/', "\\"));
            if !path.as_os_str().is_empty() {
                roots.push(path);
            }
        }
    }
    if let Some(program_files) = std::env::var_os("ProgramFiles(x86)") {
        roots.push(PathBuf::from(program_files).join("Steam"));
    }
    roots
}

fn require_steam() -> Result<PathBuf> {
    steam_root().ok_or_else(|| AppError::Fatal {
        message: "Steam was not found on this computer.".to_string(),
        error_id: ErrorId::new("E_STEAM_NOT_FOUND"),
        log_path: None,
    })
}

/// The local user folders under `<steam>\userdata\`, skipping the non-user
/// `0` and `ac` entries.
fn user_folders(steam: &Path) -> Result<Vec<String>> {
    let userdata = steam.join("userdata");
    if !userdata.is_dir() {
        return Err(AppError::Fatal {
            message: format!("Steam userdata folder not found at {}", userdata.display()),
            error_id: ErrorId::new("E_STEAM_USERDATA"),
            log_path: None,
        });
    }

    let mut folders = Vec::new();
    let entries = fs::read_dir(&userdata).map_err(|source| AppError::Io {
        context: "enumerate Steam userdata".to_string(),
        path: Some(userdata.clone()),
        source,
    })?;
    for entry in entries.flatten() {
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name != "0" && name != "ac" {
                folders.push(name);
            }
        }
    }
    folders.sort();

    if folders.is_empty() {
        return Err(AppError::Fatal {
            message: format!("no Steam user directories found in {}", userdata.display()),
            error_id: ErrorId::new("E_STEAM_NO_USERS"),
            log_path: None,
        });
    }
    Ok(folders)
}

// ---------------------------------------------------------------------------
// Steam process coordination
// ---------------------------------------------------------------------------

/// Shuts Steam down if it is running, waiting for it to actually exit.
///
/// Returns `true` when Steam had to be closed, `false` when it was already
/// stopped.
fn ensure_closed(steam: &Path) -> Result<bool> {
    if !is_running() {
        return Ok(false);
    }

    let exe = steam.join(STEAM_EXE);
    if exe.is_file() {
        // `-shutdown` signals the running instance and returns quickly.
        std::process::Command::new(&exe)
            .arg("-shutdown")
            .status()
            .map_err(|source| AppError::Io {
                context: "shut down Steam".to_string(),
                path: Some(exe.clone()),
                source,
            })?;
    }

    if process::wait_until_gone(STEAM_EXE, SHUTDOWN_TIMEOUT) {
        Ok(true)
    } else {
        Err(AppError::Fatal {
            message: "Steam did not exit after the shutdown request; close it and try again."
                .to_string(),
            error_id: ErrorId::new("E_STEAM_RUNNING"),
            log_path: None,
        })
    }
}

/// Starts Steam detached; success only means the process spawned, not that the
/// client fully came up.
fn launch_steam(exe: &Path) -> Result<()> {
    std::process::Command::new(exe).spawn().map_err(|source| AppError::Io {
        context: "launch Steam".to_string(),
        path: Some(exe.to_path_buf()),
        source,
    })?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Appid hash and grid artwork
// ---------------------------------------------------------------------------

/// zlib's CRC-32 over a byte slice.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// The unsigned appid (also the "other" grid id) for a shortcut.
///
/// Matches steam-rom-manager's `generateShortAppId`: `crc32(exe + appname)`
/// with the high bit forced on. `exe` must be the value Steam stores in the
/// `Exe` field - the path **wrapped in double quotes** (Steam's convention;
/// Heroic and SRM hash the quoted string, not the bare path).
fn shortcut_appid(exe: &str, app_name: &str) -> u32 {
    crc32(format!("{exe}{app_name}").as_bytes()) | 0x8000_0000
}

/// The signed appid stored in `shortcuts.vdf`'s `appid` field (negative).
fn signed_appid(exe: &str, app_name: &str) -> i32 {
    shortcut_appid(exe, app_name) as i32
}

/// Wraps a path in double quotes, the form Steam stores in `Exe`/`StartDir`.
fn quote_path(path: &str) -> String {
    format!("\"{path}\"")
}

/// Strips a single pair of surrounding double quotes, when present.
fn unquote(value: &str) -> &str {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 && bytes[0] == b'"' && bytes[bytes.len() - 1] == b'"' {
        &value[1..value.len() - 1]
    } else {
        value
    }
}

/// The two grid id names a shortcut uses.
struct GridIds {
    /// Names most grid images (`<id>.png`, `<id>p.png`, `<id>_hero.png`).
    other: String,
    /// Names the Big Picture grid image (`<full 64-bit id>.png`).
    big_picture: String,
}

impl GridIds {
    fn generate(exe: &str, app_name: &str) -> Self {
        let appid = shortcut_appid(exe, app_name);
        Self {
            other: appid.to_string(),
            big_picture: (((appid as u64) << 32) | 0x0200_0000).to_string(),
        }
    }
}

/// The grid ids for the launcher at `exe` (a bare path).
///
/// The hash input is the quoted path, matching the `Exe` value `build_entry`
/// writes, so the `appid` field and the grid art filenames always agree.
fn grid_ids_for(exe: &str) -> GridIds {
    GridIds::generate(&quote_path(exe), APP_NAME)
}

/// Writes the grid artwork into a user's `grid\` folder using Steam's native
/// naming: `<id>p.jpg` (portrait/library tile), `<id>.jpg` (header capsule),
/// `<id>_hero.jpg` (hero), and `<id>_logo.png` (logo).
fn install_art(config_dir: &Path, ids: &GridIds, art_dir: &Path) -> Vec<String> {
    let grid = config_dir.join("grid");
    let mut errors = Vec::new();
    if let Err(error) = fs::create_dir_all(&grid) {
        return vec![format!("creating {}: {error}", grid.display())];
    }

    let cover = art_dir.join(COVER_FILE);
    let header = art_dir.join(HEADER_FILE);
    let hero = art_dir.join(HERO_FILE);
    let logo = art_dir.join(LOGO_FILE);
    let targets = [
        (grid.join(format!("{}p.jpg", ids.other)), Some(cover.as_path())),
        (grid.join(format!("{}.jpg", ids.other)), Some(header.as_path())),
        (
            grid.join(format!("{}_hero.jpg", ids.other)),
            Some(hero.as_path()),
        ),
        (grid.join(format!("{}_logo.png", ids.other)), Some(logo.as_path())),
    ];

    for (dest, source) in targets {
        if image_exists(&dest) {
            continue;
        }
        if let Some(source) = source {
            if let Err(error) = fs::copy(source, &dest) {
                errors.push(format!(
                    "copying {} to {}: {error}",
                    source.display(),
                    dest.display()
                ));
            }
        }
    }
    errors
}

/// Removes the grid artwork a previous add installed. Deletes both `.png` and
/// `.jpg` variants so an earlier tool's artwork is also cleared.
fn remove_art(config_dir: &Path, ids: &GridIds) -> Vec<String> {
    let grid = config_dir.join("grid");
    if !grid.is_dir() {
        return Vec::new();
    }

    let mut errors = Vec::new();
    for name in [
        format!("{}p", ids.other),
        ids.other.clone(),
        format!("{}_hero", ids.other),
        format!("{}_logo", ids.other),
        ids.big_picture.clone(),
    ] {
        for extension in ["png", "jpg"] {
            let path = grid.join(format!("{name}.{extension}"));
            if path.exists() {
                if let Err(error) = fs::remove_file(&path) {
                    errors.push(format!("removing {}: {error}", path.display()));
                }
            }
        }
    }
    errors
}

/// Whether grid artwork already exists under either extension, so a previous
/// install (ours or another tool's) is left alone rather than overwritten.
fn image_exists(path: &Path) -> bool {
    path.with_extension("png").exists() || path.with_extension("jpg").exists()
}

// ---------------------------------------------------------------------------
// shortcuts.vdf editing
// ---------------------------------------------------------------------------

/// A complete shortcut entry, in the field order Steam writes.
///
/// `exe` is the bare path; it is stored quoted (Steam's convention) and the
/// appid is hashed from that quoted form.
fn build_entry(exe: &str, app_name: &str) -> Vec<Entry> {
    let last_play = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i32)
        .unwrap_or(0);

    let quoted_exe = quote_path(exe);
    let quoted_start_dir = start_dir_of(exe);

    vec![
        Entry::new("appid", Node::Int(signed_appid(&quoted_exe, app_name))),
        Entry::new("AppName", Node::string(app_name)),
        Entry::new("Exe", Node::string(&quoted_exe)),
        Entry::new("StartDir", Node::string(&quoted_start_dir)),
        // An empty icon makes Steam fall back to the exe's embedded icon.
        Entry::new("icon", Node::string("")),
        Entry::new("ShortcutPath", Node::string("")),
        Entry::new("LaunchOptions", Node::string("")),
        Entry::new("IsHidden", Node::Int(0)),
        Entry::new("AllowDesktopConfig", Node::Int(1)),
        Entry::new("AllowOverlay", Node::Int(1)),
        Entry::new("OpenVR", Node::Int(0)),
        Entry::new("Devkit", Node::Int(0)),
        Entry::new("DevkitGameID", Node::string("")),
        Entry::new("DevkitOverrideAppID", Node::Int(0)),
        Entry::new("LastPlayTime", Node::Int(last_play)),
        Entry::new("FlatpakAppID", Node::string("")),
        Entry::new("sortas", Node::string("")),
        Entry::new("tags", Node::Obj(Vec::new())),
    ]
}

/// The quoted `StartDir` for a bare `exe` path (Steam's convention).
fn start_dir_of(exe: &str) -> String {
    Path::new(exe)
        .parent()
        .map(|parent| quote_path(&parent.display().to_string()))
        .unwrap_or_else(|| quote_path(""))
}

/// Adds or updates the shortcut in one user's `shortcuts.vdf`, then installs
/// the artwork. Idempotent: an existing entry matched on `Exe` is replaced in
/// place rather than duplicated.
fn apply_to_user(
    config_dir: &Path,
    exe: &str,
    ids: &GridIds,
    art_dir: &Path,
) -> Result<()> {
    fs::create_dir_all(config_dir).map_err(|source| AppError::Io {
        context: "create Steam config directory".to_string(),
        path: Some(config_dir.to_path_buf()),
        source,
    })?;

    let file = config_dir.join("shortcuts.vdf");
    let mut document = if file.is_file() {
        match read_doc(&file) {
            Ok(document) => document,
            // A text VDF here can only be our earlier buggy output (Steam
            // itself always writes binary shortcuts.vdf); replace it rather
            // than refusing to add.
            Err(error) if is_legacy_text_vdf(&file) => {
                log::warn!(
                    target: "steam:add",
                    "replacing legacy text shortcuts.vdf at {}: {error}",
                    file.display()
                );
                Document::empty_shortcuts()
            }
            Err(error) => return Err(error),
        }
    } else {
        Document::empty_shortcuts()
    };

    let shortcuts = shortcuts_mut(&mut document).ok_or_else(|| AppError::Fatal {
        message: format!("{} is missing its \"shortcuts\" object", file.display()),
        error_id: ErrorId::new("E_STEAM_VDF"),
        log_path: None,
    })?;

    let fields = build_entry(exe, APP_NAME);
    if let Some(index) = shortcuts.iter().position(|entry| is_match(entry, exe)) {
        shortcuts[index].value = Node::Obj(fields);
    } else {
        let key = next_key(shortcuts);
        shortcuts.push(Entry::new(&key, Node::Obj(fields)));
    }

    for error in install_art(config_dir, ids, art_dir) {
        log::warn!(target: "steam:art", "{error}");
    }

    write_doc(&file, &document)
}

/// Removes the shortcut from one user's `shortcuts.vdf` (renumbering the rest)
/// and deletes its artwork. Returns `true` when the file changed.
fn remove_from_user(config_dir: &Path, exe: &str, ids: &GridIds) -> Result<bool> {
    let file = config_dir.join("shortcuts.vdf");
    if !file.is_file() {
        return Ok(false);
    }

    let mut document = read_doc(&file)?;
    let shortcuts = match shortcuts_mut(&mut document) {
        Some(shortcuts) => shortcuts,
        None => return Ok(false),
    };

    let before = shortcuts.len();
    shortcuts.retain(|entry| !is_match(entry, exe));
    let changed = shortcuts.len() != before;
    if changed {
        renumber(shortcuts);
        write_doc(&file, &document)?;
    }

    for error in remove_art(config_dir, ids) {
        log::warn!(target: "steam:art", "{error}");
    }
    Ok(changed)
}

/// The mutable `shortcuts` object's entry list, when the document has one.
fn shortcuts_mut(document: &mut Document) -> Option<&mut Vec<Entry>> {
    document.get_mut("shortcuts").and_then(Node::as_obj_mut)
}

/// Looks up a string field in an object's entries, ignoring key case.
fn field<'a>(fields: &'a [Entry], key: &str) -> Option<String> {
    fields
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case(key.as_bytes()))
        .and_then(|entry| entry.value.as_str())
}

/// Reads an integer field from an object's entries, case-insensitively.
#[cfg(test)]
fn field_int(fields: &[Entry], key: &str) -> Option<i32> {
    fields
        .iter()
        .find(|entry| entry.key.eq_ignore_ascii_case(key.as_bytes()))
        .and_then(|entry| match &entry.value {
            Node::Int(value) => Some(*value),
            _ => None,
        })
}

/// Whether a shortcut entry points at `exe` (slash/case-insensitive).
///
/// `exe` is the bare path; the stored `Exe` value is compared with its quotes
/// stripped, so both Steam's quoted entries and any older unquoted one match.
fn is_match(entry: &Entry, exe: &str) -> bool {
    match &entry.value {
        Node::Obj(fields) => field(fields, "Exe")
            .map(|existing| paths_eq(unquote(&existing), exe))
            .unwrap_or(false),
        _ => false,
    }
}

/// Compares two Windows paths after normalizing `/` to `\` and ignoring case.
fn paths_eq(left: &str, right: &str) -> bool {
    left.replace('/', "\\")
        .eq_ignore_ascii_case(&right.replace('/', "\\"))
}

/// The next integer key after the highest one already present.
fn next_key(shortcuts: &[Entry]) -> String {
    let max = shortcuts
        .iter()
        .filter_map(|entry| entry.key_str().parse::<u64>().ok())
        .max();
    max.map(|max| (max + 1).to_string())
        .unwrap_or_else(|| "0".to_string())
}

/// Renumbers the `"0"`, `"1"`, ... keys contiguously after a removal.
fn renumber(shortcuts: &mut [Entry]) {
    if shortcuts
        .iter()
        .all(|entry| entry.key_str().parse::<u64>().is_ok())
    {
        for (index, entry) in shortcuts.iter_mut().enumerate() {
            entry.key = index.to_string().into_bytes();
        }
    }
}

/// Reads and parses a `shortcuts.vdf` file from disk.
fn read_doc(file: &Path) -> Result<Document> {
    let bytes = fs::read(file).map_err(|source| AppError::Io {
        context: "read Steam shortcuts".to_string(),
        path: Some(file.to_path_buf()),
        source,
    })?;
    parse(&bytes).map_err(|error| AppError::Fatal {
        message: format!("could not parse {}: {error}", file.display()),
        error_id: ErrorId::new("E_STEAM_VDF"),
        log_path: None,
    })
}

/// Whether `file` is a text-VDF file (our earlier buggy output) rather than
/// Steam's binary format. A text VDF starts with a quote or brace; a binary
/// `shortcuts.vdf` always starts with the `0x00` object-type byte.
fn is_legacy_text_vdf(file: &Path) -> bool {
    use std::io::Read;
    let mut first = [0u8; 1];
    match std::fs::File::open(file).and_then(|mut handle| handle.read_exact(&mut first)) {
        Ok(()) => matches!(first[0], b'"' | b'{'),
        Err(_) => false,
    }
}

/// Writes `shortcuts.vdf` via a backup + sibling temp file + atomic rename.
fn write_doc(file: &Path, document: &Document) -> Result<()> {
    if file.is_file() {
        let backup = PathBuf::from(format!("{}.zona-bak", file.display()));
        fs::copy(file, &backup).map_err(|source| AppError::Io {
            context: "back up Steam shortcuts".to_string(),
            path: Some(backup),
            source,
        })?;
    }

    let bytes = serialize(document);
    let mut tmp = file.as_os_str().to_os_string();
    tmp.push(".zona-tmp");
    let tmp = PathBuf::from(tmp);

    fs::write(&tmp, bytes).map_err(|source| AppError::Io {
        context: "write Steam shortcuts".to_string(),
        path: Some(tmp.clone()),
        source,
    })?;
    fs::rename(&tmp, file).map_err(|source| AppError::Io {
        context: "commit Steam shortcuts".to_string(),
        path: Some(file.to_path_buf()),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn unique_temp_dir(tag: &str) -> PathBuf {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let pid = std::process::id();
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("zona_installer_steam_{tag}_{pid}_{nanos}_{n}"));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn cleanup(path: &Path) {
        let _ = std::fs::remove_dir_all(path);
    }

    #[test]
    fn crc32_matches_the_known_standard_vector() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn appid_matches_a_pinned_fixture() {
        // Steam hashes the QUOTED path (see `build_entry`); these values are
        // pinned against Heroic/SRM's `generateShortcutId`/`generateShortAppId`.
        let quoted = r#""C:\Zona\installer\zona-installer.exe""#;
        assert_eq!(shortcut_appid(quoted, APP_NAME), 3_976_996_711);
        assert_eq!(signed_appid(quoted, APP_NAME), -317_970_585);
        assert_eq!(
            GridIds::generate(quoted, APP_NAME).other,
            "3976996711".to_string()
        );
        assert_eq!(
            GridIds::generate(quoted, APP_NAME).big_picture,
            "17081070810078117888".to_string()
        );
    }

    #[test]
    fn build_entry_quotes_exe_and_start_dir_and_hashes_them() {
        let exe = r"C:\Zona\installer\zona-installer.exe";
        let fields = build_entry(exe, APP_NAME);

        assert_eq!(
            field(&fields, "Exe"),
            Some(r#""C:\Zona\installer\zona-installer.exe""#.to_string())
        );
        assert_eq!(
            field(&fields, "StartDir"),
            Some(r#""C:\Zona\installer""#.to_string())
        );
        // `appid` is stored as a signed 32-bit int in the binary format.
        assert_eq!(field_int(&fields, "appid"), Some(-317_970_585));
    }

    #[test]
    fn apply_to_user_writes_and_then_updates_without_duplicating() {
        let root = unique_temp_dir("apply");
        let config = root.join("config");
        let art = root.join("art");
        std::fs::create_dir_all(&art).expect("create art dir");
        for file in [COVER_FILE, HEADER_FILE, HERO_FILE, LOGO_FILE] {
            std::fs::write(art.join(file), b"art").expect("write art");
        }

        let exe = r"C:\Zona\installer\zona-installer.exe";
        let ids = grid_ids_for(exe);

        apply_to_user(&config, exe, &ids, &art).expect("add");
        let file = config.join("shortcuts.vdf");
        assert_eq!(shortcut_count(&file), 1);

        // A second apply must replace the entry, not append a duplicate.
        apply_to_user(&config, exe, &ids, &art).expect("re-apply");
        assert_eq!(shortcut_count(&file), 1);

        // The artwork was copied to the right grid ids.
        assert!(config.join("grid").join(format!("{}p.jpg", ids.other)).exists());
        assert!(config.join("grid").join(format!("{}.jpg", ids.other)).exists());
        assert!(config
            .join("grid")
            .join(format!("{}_hero.jpg", ids.other))
            .exists());
        assert!(config
            .join("grid")
            .join(format!("{}_logo.png", ids.other))
            .exists());

        cleanup(&root);
    }

    /// Appending preserves an existing (Steam-written) entry untouched.
    #[test]
    fn apply_to_user_preserves_existing_shortcuts() {
        let root = unique_temp_dir("preserve");
        let config = root.join("config");
        std::fs::create_dir_all(&config).expect("create config");

        let existing = r"C:\Games\Existing.exe";
        let exe = r"C:\Zona\installer\zona-installer.exe";
        let ids = grid_ids_for(exe);
        let art = root.join("art");
        std::fs::create_dir_all(&art).expect("create art dir");
        for file in [COVER_FILE, HEADER_FILE, HERO_FILE, LOGO_FILE] {
            std::fs::write(art.join(file), b"art").expect("write art");
        }

        // Seed a document with one unrelated entry under key "0".
        {
            let mut document = Document::empty_shortcuts();
            let shortcuts = shortcuts_mut(&mut document).expect("shortcuts");
            shortcuts.push(Entry::new("0", Node::Obj(build_entry(existing, "Existing"))));
            write_doc(&config.join("shortcuts.vdf"), &document).expect("seed");
        }

        apply_to_user(&config, exe, &ids, &art).expect("add");

        let document = read_doc(&config.join("shortcuts.vdf")).expect("read");
        let shortcuts = shortcuts_of(&document);
        assert_eq!(shortcuts.len(), 2);
        // The original entry keeps its key and Exe; ours is appended as "1".
        assert_eq!(shortcuts[0].key_str(), "0");
        assert_eq!(field(shortcuts[0].value.as_obj().expect("obj"), "Exe"), Some(quote_path(existing)));
        assert_eq!(shortcuts[1].key_str(), "1");
        assert_eq!(field(shortcuts[1].value.as_obj().expect("obj"), "Exe"), Some(quote_path(exe)));

        cleanup(&root);
    }

    #[test]
    fn remove_from_user_deletes_the_entry_and_renumbers() {
        let root = unique_temp_dir("remove");
        let config = root.join("config");
        std::fs::create_dir_all(&config).expect("create config");

        // Two entries: ours first, then an unrelated one appended manually.
        let other = r"C:\Games\other.exe";
        let exe = r"C:\Zona\installer\zona-installer.exe";
        let ids = grid_ids_for(exe);
        let art = root.join("art");
        std::fs::create_dir_all(&art).expect("create art dir");
        for file in [COVER_FILE, HEADER_FILE, HERO_FILE, LOGO_FILE] {
            std::fs::write(art.join(file), b"art").expect("write art");
        }

        apply_to_user(&config, exe, &ids, &art).expect("seed ours");
        {
            let mut document = read_doc(&config.join("shortcuts.vdf")).expect("read");
            let shortcuts = shortcuts_mut(&mut document).expect("shortcuts");
            let key = next_key(shortcuts);
            shortcuts.push(Entry::new(
                &key,
                Node::Obj(build_entry(other, "Other Game")),
            ));
            write_doc(&config.join("shortcuts.vdf"), &document).expect("write seed");
        }

        // Removing ours must leave exactly one entry, renumbered to "0".
        assert!(remove_from_user(&config, exe, &ids).expect("remove ours"));

        let document = read_doc(&config.join("shortcuts.vdf")).expect("read after");
        let remaining = shortcuts_of(&document);
        assert_eq!(remaining.len(), 1);
        assert_eq!(remaining[0].key_str(), "0");
        let fields = match &remaining[0].value {
            Node::Obj(fields) => fields,
            _ => panic!("expected an object"),
        };
        assert_eq!(field(fields, "Exe"), Some(quote_path(other)));

        cleanup(&root);
    }

    /// A read-only view of the `shortcuts` object's entries (test helper).
    fn shortcuts_of(document: &Document) -> &[Entry] {
        document
            .get("shortcuts")
            .and_then(Node::as_obj)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// The number of entries in a `shortcuts.vdf` file on disk.
    fn shortcut_count(file: &std::path::Path) -> usize {
        let bytes = std::fs::read(file).expect("read shortcuts");
        let document = parse(&bytes).expect("parse shortcuts");
        shortcuts_of(&document).len()
    }

    #[test]
    fn next_key_counts_up_from_the_highest_integer_key() {
        let entries = vec![
            Entry::new("1", Node::Obj(Vec::new())),
            Entry::new("0", Node::Obj(Vec::new())),
        ];
        assert_eq!(next_key(&entries), "2");
        assert_eq!(next_key(&[]), "0");
    }

    /// A stale text-format `shortcuts.vdf` (from the earlier buggy build) is
    /// replaced with a fresh binary file instead of failing the add.
    #[test]
    fn legacy_text_shortcuts_is_replaced() {
        let root = unique_temp_dir("legacy");
        let config = root.join("config");
        std::fs::create_dir_all(&config).expect("create config");

        let file = config.join("shortcuts.vdf");
        std::fs::write(&file, "\"shortcuts\"\n{\n\t\"0\"\n\t{\n\t}\n}\n")
            .expect("write legacy text file");

        let exe = r"C:\Zona\installer\zona-installer.exe";
        let ids = grid_ids_for(exe);
        let art = root.join("art");
        std::fs::create_dir_all(&art).expect("create art dir");
        for name in [COVER_FILE, HEADER_FILE, HERO_FILE, LOGO_FILE] {
            std::fs::write(art.join(name), b"art").expect("write art");
        }

        apply_to_user(&config, exe, &ids, &art).expect("add over legacy text");

        let bytes = std::fs::read(&file).expect("read shortcuts");
        assert_eq!(bytes.first(), Some(&0x00), "must now be binary VDF");
        assert_eq!(shortcut_count(&file), 1);

        cleanup(&root);
    }
}
