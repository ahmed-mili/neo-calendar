mod sync;
mod wallpaper_folder;
#[cfg(windows)]
mod window_commands;

use serde::Serialize;
use serde_json::Value;
use std::env;
use std::ffi::OsStr;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::Manager;
#[cfg(desktop)]
use tauri_plugin_updater::UpdaterExt;
#[cfg(target_os = "windows")]
use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE},
        Ole::CF_UNICODETEXT,
    },
    UI::{
        Shell::{
            SHFileOperationW, ShellExecuteW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI,
            FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW,
        },
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};

const PREFERENCES_FILE_NAME: &str = ".neo-calendar.json";
const PREFERENCES_DIRECTORY_NAME: &str = ".neo-calendar";
static PREFERENCES_WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
const PRAYER_TIMETABLES_FILE_NAME: &str = "prayer-timetables.json";
const LEGACY_PREFERENCES_FILE_NAME: &str = ".neo-calendar-desktop.json";
const DEFAULT_CALENDAR_NAME: &str = "Default";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopCalendarFolderDto {
    relative_path: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopEventFileDto {
    relative_path: String,
    calendar_path: String,
    file_name: String,
    contents: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopWorkspaceSnapshotDto {
    calendars: Vec<DesktopCalendarFolderDto>,
    event_files: Vec<DesktopEventFileDto>,
    preferences: Value,
    /// False when no preference file was there to read. The data folder is
    /// synced, so a missing file means "not right now" at least as often as it
    /// means "never had any", and the two must not be confused: adopting empty
    /// defaults over real preferences is what wiped the calendar colours.
    preferences_found: bool,
    prayer_timetables: Value,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DesktopAttachmentDto {
    file_name: String,
    relative_path: String,
    markdown_path: String,
}

#[tauri::command]
fn has_obsidian_config(path: String) -> bool {
    Path::new(&path).join(".obsidian").is_dir()
}

fn root_path(data_folder: &str) -> Result<PathBuf, String> {
    if data_folder.trim().is_empty() {
        return Err("The Neo Calendar data folder is empty.".to_string());
    }

    let root = PathBuf::from(data_folder);
    fs::create_dir_all(&root).map_err(|error| {
        format!(
            "Unable to create the Neo Calendar data folder '{}': {error}",
            root.display()
        )
    })?;
    Ok(root)
}

fn normalized_relative(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn safe_join(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    let relative = Path::new(relative_path);
    let mut result = root.to_path_buf();

    for component in relative.components() {
        match component {
            Component::Normal(value) => result.push(value),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("Invalid relative path: {relative_path}"));
            }
        }
    }

    Ok(result)
}

fn validate_single_name(name: &str, kind: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(format!("The {kind} name cannot be empty."));
    }

    let path = Path::new(trimmed);
    if path.components().count() != 1
        || trimmed == "."
        || trimmed == ".."
        || trimmed.contains('/')
        || trimmed.contains('\\')
    {
        return Err(format!("Invalid {kind} name: {trimmed}"));
    }

    Ok(trimmed.to_string())
}

fn is_markdown_file(path: &Path) -> bool {
    path.extension()
        .and_then(OsStr::to_str)
        .map(|extension| extension.eq_ignore_ascii_case("md"))
        .unwrap_or(false)
}

/// Une copie de conflit Syncthing (`note.sync-conflict-20260101-120000-ABCDEFG.md`) :
/// meme regle que Syncthing et qu'Android (`IgnoredFiles.kt`), le nom contient
/// `.sync-conflict-`. Lue comme une note, elle dedoublerait l'evenement.
fn is_sync_conflict_copy(path: &Path) -> bool {
    path.file_name()
        .and_then(OsStr::to_str)
        .map(|name| name.contains(".sync-conflict-"))
        .unwrap_or(false)
}

/// Reads the preference file, falling back to the pre-Android file name.
///
/// A missing file is fine (first run), but a file that exists and cannot be
/// read or parsed must fail loudly: reporting it as empty would let the app
/// save its defaults over a healthy configuration.
#[cfg(test)]
fn read_preferences(root: &Path) -> Result<Value, String> {
    Ok(read_preferences_found(root)?.0)
}

/// Reads the preference file, and reports whether there was one to read.
fn read_preferences_found(root: &Path) -> Result<(Value, bool), String> {
    let candidates = [
        root.join(PREFERENCES_DIRECTORY_NAME).join(PREFERENCES_FILE_NAME),
        root.join(PREFERENCES_FILE_NAME),
        root.join(LEGACY_PREFERENCES_FILE_NAME),
    ];
    let Some(source) = candidates.iter().find(|path| path.exists()) else {
        return Ok((Value::Object(Default::default()), false));
    };

    let contents = fs::read_to_string(&source)
        .map_err(|error| format!("Unable to read '{}': {error}", source.display()))?;
    // An empty file is a file caught mid-replacement, not a blank slate.
    if contents.trim().is_empty() {
        return Ok((Value::Object(Default::default()), false));
    }
    serde_json::from_str(&contents)
        .map(|value| (value, true))
        .map_err(|error| format!("'{}' is not valid JSON: {error}", source.display()))
}

/// The mosque timetables kept in the data folder, never shipped with the app.
/// Missing or unreadable means no timetable: the grid simply draws no line.
fn read_prayer_timetables(root: &Path) -> Value {
    fs::read_to_string(root.join(PREFERENCES_DIRECTORY_NAME).join(PRAYER_TIMETABLES_FILE_NAME))
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .unwrap_or_else(|| Value::Array(Vec::new()))
}

/// Union of the colour maps, the incoming value winning on shared keys.
///
/// The last barrier before the disk, and the only one that also covers what
/// another device wrote between this app reading the file and writing it back.
/// A colour is never removed by a write: an entry left behind for a calendar
/// that no longer exists costs nothing, losing one costs an evening of redoing
/// them by hand.
fn merge_preserving_colors(stored: &Value, incoming: &Value) -> Value {
    let mut merged = incoming.clone();

    let (Some(stored_colors), Some(merged_object)) =
        (stored.get("colors").and_then(Value::as_object), merged.as_object_mut())
    else {
        return merged;
    };

    let mut colors = merged_object
        .get("colors")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    for (key, value) in stored_colors {
        colors.entry(key.clone()).or_insert_with(|| value.clone());
    }

    merged_object.insert("colors".to_string(), Value::Object(colors));
    merged
}

fn write_preferences(root: &Path, preferences: &Value) -> Result<(), String> {
    // Serialize the entire read/merge/write transaction: concurrent saves used
    // to rename the same temporary file twice and lose each other's colours.
    let _guard = PREFERENCES_WRITE_LOCK.lock()
        .map_err(|error| format!("Unable to lock calendar preferences: {error}"))?;
    let directory = root.join(PREFERENCES_DIRECTORY_NAME);
    fs::create_dir_all(&directory).map_err(|error| {
        format!("Unable to create preferences folder '{}': {error}", directory.display())
    })?;
    let path = directory.join(PREFERENCES_FILE_NAME);

    // Re-read rather than trust the caller's snapshot: the file is in a synced
    // folder, so it may have gained colours from another device since it was
    // loaded. A failed read here must not block saving.
    let preferences = match read_preferences_found(root) {
        Ok((stored, true)) => merge_preserving_colors(&stored, preferences),
        _ => preferences.clone(),
    };
    let preferences = &preferences;

    let json = serde_json::to_string_pretty(preferences)
        .map_err(|error| format!("Unable to serialize calendar preferences: {error}"))?;

    // Write through a temporary file so an interrupted save can never leave a
    // truncated preference file behind.
    let temporary = directory.join(format!("{PREFERENCES_FILE_NAME}.tmp"));
    fs::write(&temporary, format!("{json}\n"))
        .map_err(|error| format!("Unable to write '{}': {error}", temporary.display()))?;
    fs::rename(&temporary, &path)
        .map_err(|error| format!("Unable to write '{}': {error}", path.display()))?;

    // Retire old locations only after the new file has been safely committed.
    for name in [PREFERENCES_FILE_NAME, LEGACY_PREFERENCES_FILE_NAME] {
        let old_path = root.join(name);
        if old_path.exists() {
            let _ = fs::remove_file(old_path);
        }
    }
    Ok(())
}

fn discover_calendar_directories(root: &Path) -> Result<Vec<(String, String, PathBuf)>, String> {
    let mut directories: Vec<(String, String, PathBuf)> = Vec::new();

    for entry in fs::read_dir(root)
        .map_err(|error| format!("Unable to read '{}': {error}", root.display()))?
    {
        let entry = entry.map_err(|error| format!("Unable to read a folder entry: {error}"))?;
        let path = entry.path();
        let file_type = entry
            .file_type()
            .map_err(|error| format!("Unable to inspect '{}': {error}", path.display()))?;

        if file_type.is_dir() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            directories.push((name.clone(), name, path));
        }
    }

    if directories.is_empty() {
        let default_path = root.join(DEFAULT_CALENDAR_NAME);
        fs::create_dir_all(&default_path).map_err(|error| {
            format!(
                "Unable to create the default calendar folder '{}': {error}",
                default_path.display()
            )
        })?;
        directories.push((
            DEFAULT_CALENDAR_NAME.to_string(),
            DEFAULT_CALENDAR_NAME.to_string(),
            default_path,
        ));
    }

    directories.sort_by(|left, right| left.1.to_lowercase().cmp(&right.1.to_lowercase()));
    Ok(directories)
}

/// Recurses into subfolders (an ICS link's own directory, say) so their notes
/// still count toward the calendar whose top-level folder this call started
/// from — every file found gets the SAME `calendar_path`, regardless of how
/// deep it actually sits, which is what keeps a nested ICS folder part of its
/// parent calendar rather than becoming a calendar of its own.
fn read_event_files(
    root: &Path,
    calendar_path: &str,
    absolute_calendar_path: &Path,
) -> Result<Vec<DesktopEventFileDto>, String> {
    let mut files = Vec::new();
    let mut directories = vec![absolute_calendar_path.to_path_buf()];

    while let Some(directory) = directories.pop() {
        for entry in fs::read_dir(&directory).map_err(|error| {
            format!("Unable to read calendar folder '{}': {error}", directory.display())
        })? {
            let entry =
                entry.map_err(|error| format!("Unable to read a calendar entry: {error}"))?;
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|error| format!("Unable to inspect '{}': {error}", path.display()))?;

            if file_type.is_dir() {
                directories.push(path);
                continue;
            }
            if !file_type.is_file() || !is_markdown_file(&path) || is_sync_conflict_copy(&path) {
                continue;
            }

            let bytes = fs::read(&path)
                .map_err(|error| format!("Unable to read '{}': {error}", path.display()))?;
            let contents = String::from_utf8_lossy(&bytes).into_owned();
            let relative_path = path
                .strip_prefix(root)
                .map(normalized_relative)
                .map_err(|_| format!("'{}' is outside the data folder.", path.display()))?;
            let file_name = path
                .file_name()
                .and_then(OsStr::to_str)
                .unwrap_or("event.md")
                .to_string();

            files.push(DesktopEventFileDto {
                relative_path,
                calendar_path: calendar_path.to_string(),
                file_name,
                contents,
            });
        }
    }

    files.sort_by(|left, right| left.file_name.to_lowercase().cmp(&right.file_name.to_lowercase()));
    Ok(files)
}

#[tauri::command(rename_all = "camelCase", async)]
fn load_desktop_workspace(data_folder: String) -> Result<DesktopWorkspaceSnapshotDto, String> {
    let root = root_path(&data_folder)?;
    let discovered = discover_calendar_directories(&root)?;
    let mut calendars = Vec::new();
    let mut event_files = Vec::new();

    for (relative_path, name, absolute_path) in discovered {
        event_files.extend(read_event_files(&root, &relative_path, &absolute_path)?);
        calendars.push(DesktopCalendarFolderDto {
            relative_path,
            name,
        });
    }

    let (preferences, preferences_found) = read_preferences_found(&root)?;

    Ok(DesktopWorkspaceSnapshotDto {
        calendars,
        event_files,
        preferences,
        preferences_found,
        prayer_timetables: read_prayer_timetables(&root),
    })
}

/// Une commande qui écrit dans le dossier de données : à sa sortie (réussie ou non, une partie a pu être écrite), le
/// moteur de synchro scanne tout de suite au lieu d'attendre son surveillant de fichiers.
struct ScanAfterWrite(tauri::AppHandle);

impl Drop for ScanAfterWrite {
    fn drop(&mut self) {
        sync::commands::local_changed(&self.0);
    }
}

#[tauri::command(rename_all = "camelCase", async)]
fn save_desktop_preferences(app: tauri::AppHandle, data_folder: String, preferences: Value) -> Result<(), String> {
    let _scan = ScanAfterWrite(app);
    let root = root_path(&data_folder)?;
    write_preferences(&root, &preferences)
}

fn unique_markdown_path(directory: &Path, requested_name: &str, current: Option<&Path>) -> PathBuf {
    let requested = directory.join(requested_name);
    if !requested.exists() || current.map(|path| path == requested).unwrap_or(false) {
        return requested;
    }

    let stem = Path::new(requested_name)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("Event");
    let extension = Path::new(requested_name)
        .extension()
        .and_then(OsStr::to_str)
        .unwrap_or("md");

    for suffix in 1_u32.. {
        let candidate = directory.join(format!("{stem} ({suffix}).{extension}"));
        if !candidate.exists() || current.map(|path| path == candidate).unwrap_or(false) {
            return candidate;
        }
    }

    unreachable!()
}

#[tauri::command(rename_all = "camelCase", async)]
fn write_desktop_event_file(
    app: tauri::AppHandle,
    data_folder: String,
    calendar_path: String,
    previous_relative_path: Option<String>,
    file_name: String,
    contents: String,
) -> Result<String, String> {
    let _scan = ScanAfterWrite(app);
    let root = root_path(&data_folder)?;
    let directory = safe_join(&root, &calendar_path)?;
    if !directory.is_dir() {
        return Err(format!("Calendar folder '{}' does not exist.", directory.display()));
    }

    let validated_file_name = validate_single_name(&file_name, "event file")?;
    if !validated_file_name.to_lowercase().ends_with(".md") {
        return Err("Event files must use the .md extension.".to_string());
    }

    let previous_path = match previous_relative_path {
        Some(relative) if !relative.trim().is_empty() => Some(safe_join(&root, &relative)?),
        _ => None,
    };
    if let Some(previous) = &previous_path {
        if !is_markdown_file(previous) {
            return Err("Only Markdown event files can be updated.".to_string());
        }
    }

    let target = unique_markdown_path(&directory, &validated_file_name, previous_path.as_deref());

    if let Some(previous) = &previous_path {
        if previous.exists() && previous != &target {
            fs::rename(previous, &target).map_err(|error| {
                format!(
                    "Unable to move event file '{}' to '{}': {error}",
                    previous.display(),
                    target.display()
                )
            })?;
        }
    }

    fs::write(&target, contents)
        .map_err(|error| format!("Unable to write '{}': {error}", target.display()))?;

    target
        .strip_prefix(&root)
        .map(normalized_relative)
        .map_err(|_| format!("'{}' is outside the data folder.", target.display()))
}

#[tauri::command(rename_all = "camelCase", async)]
fn delete_desktop_event_file(app: tauri::AppHandle, data_folder: String, relative_path: String) -> Result<(), String> {
    let _scan = ScanAfterWrite(app);
    let root = root_path(&data_folder)?;
    let path = safe_join(&root, &relative_path)?;
    if !is_markdown_file(&path) {
        return Err("Only Markdown event files can be deleted.".to_string());
    }
    if !path.exists() {
        return Ok(());
    }
    fs::remove_file(&path)
        .map_err(|error| format!("Unable to delete '{}': {error}", path.display()))
}

/// Gives an ICS link its own folder directly under its Full Note calendar's
/// folder. Idempotent for that same name — calling it again for a link whose
/// folder already exists is a no-op rather than an error, since a sync cycle
/// needs to be able to ensure the folder is there without first checking
/// whether some earlier cycle already made it — but a name already taken by
/// something that ISN'T a folder still fails loudly rather than writing into
/// whatever that is.
#[tauri::command(rename_all = "camelCase", async)]
fn ensure_desktop_ics_folder(
    app: tauri::AppHandle,
    data_folder: String,
    calendar_path: String,
    name: String,
) -> Result<String, String> {
    let _scan = ScanAfterWrite(app);
    let root = root_path(&data_folder)?;
    let calendar_directory = safe_join(&root, &calendar_path)?;
    if !calendar_directory.is_dir() {
        return Err(format!(
            "Calendar folder '{}' does not exist.",
            calendar_directory.display()
        ));
    }

    let validated_name = validate_single_name(&name, "ICS link")?;
    let directory = calendar_directory.join(&validated_name);
    if !directory.exists() {
        fs::create_dir(&directory)
            .map_err(|error| format!("Unable to create '{}': {error}", directory.display()))?;
    } else if !directory.is_dir() {
        return Err(format!("'{}' already exists and is not a folder.", directory.display()));
    }

    let relative = directory
        .strip_prefix(&root)
        .map(normalized_relative)
        .map_err(|_| format!("'{}' is outside the data folder.", directory.display()))?;
    Ok(relative)
}

#[tauri::command(rename_all = "camelCase", async)]
fn create_desktop_calendar_folder(app: tauri::AppHandle, data_folder: String, name: String) -> Result<String, String> {
    let _scan = ScanAfterWrite(app);
    let root = root_path(&data_folder)?;
    let validated_name = validate_single_name(&name, "calendar")?;
    let path = root.join(&validated_name);
    if path.exists() {
        return Err(format!("A folder named '{validated_name}' already exists."));
    }
    fs::create_dir(&path)
        .map_err(|error| format!("Unable to create '{}': {error}", path.display()))?;
    Ok(validated_name)
}

#[tauri::command(rename_all = "camelCase", async)]
fn rename_desktop_calendar_folder(
    app: tauri::AppHandle,
    data_folder: String,
    relative_path: String,
    new_name: String,
) -> Result<String, String> {
    let _scan = ScanAfterWrite(app);
    if relative_path.trim().is_empty() {
        return Err("The data-folder calendar itself cannot be renamed here.".to_string());
    }

    let root = root_path(&data_folder)?;
    let old_path = safe_join(&root, &relative_path)?;
    if old_path.parent() != Some(root.as_path()) {
        return Err("Only direct calendar subfolders can be renamed.".to_string());
    }
    if !old_path.is_dir() {
        return Err(format!("Calendar folder '{}' does not exist.", old_path.display()));
    }

    let validated_name = validate_single_name(&new_name, "calendar")?;
    let new_path = root.join(&validated_name);
    if new_path.exists() && new_path != old_path {
        return Err(format!("A folder named '{validated_name}' already exists."));
    }

    if new_path != old_path {
        fs::rename(&old_path, &new_path).map_err(|error| {
            format!(
                "Unable to rename '{}' to '{}': {error}",
                old_path.display(),
                new_path.display()
            )
        })?;
    }

    Ok(validated_name)
}

#[tauri::command(rename_all = "camelCase", async)]
fn delete_desktop_calendar_folder(app: tauri::AppHandle, data_folder: String, relative_path: String) -> Result<(), String> {
    let _scan = ScanAfterWrite(app);
    let root = root_path(&data_folder)?;
    let path = removable_calendar_folder(&root, &relative_path)?;
    if !path.exists() {
        return Ok(());
    }
    move_to_recycle_bin(&path)
}

/// The folder a calendar may be removed with, notes included: a direct,
/// visible subfolder of the data folder and nothing else. Names starting with
/// a dot are the app's preferences and Syncthing's own folders.
fn removable_calendar_folder(root: &Path, relative_path: &str) -> Result<PathBuf, String> {
    if relative_path.trim().is_empty() {
        return Err("The data folder itself cannot be removed as a calendar.".to_string());
    }
    let path = safe_join(root, relative_path)?;
    let hidden = path
        .file_name()
        .is_none_or(|name| name.to_string_lossy().starts_with('.'));
    if path.parent() != Some(root) || hidden {
        return Err("Only direct calendar subfolders can be removed.".to_string());
    }
    if path.exists() && !path.is_dir() {
        return Err(format!("'{}' is not a calendar folder.", path.display()));
    }
    Ok(path)
}

/// Sends a folder to the Recycle Bin, never past it: where there is no bin (a
/// network drive), Windows asks before deleting for good.
#[cfg(target_os = "windows")]
fn move_to_recycle_bin(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;

    let absolute = std::path::absolute(path)
        .map_err(|error| format!("Unable to resolve '{}': {error}", path.display()))?;
    // A list of paths, each ended by a null, the list itself ended by another.
    let from: Vec<u16> = absolute.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut operation = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        fFlags: (FOF_ALLOWUNDO
            | FOF_NOCONFIRMATION
            | FOF_NOERRORUI
            | FOF_SILENT
            | FOF_WANTNUKEWARNING) as u16,
        ..Default::default()
    };
    // SAFETY: `from` is doubly null-terminated and outlives the call.
    let code = unsafe { SHFileOperationW(&mut operation) };
    if code != 0 || operation.fAnyOperationsAborted != 0 || path.exists() {
        return Err(format!(
            "Unable to move '{}' to the Recycle Bin (code {code}).",
            path.display()
        ));
    }
    Ok(())
}

#[cfg(not(target_os = "windows"))]
fn move_to_recycle_bin(_path: &Path) -> Result<(), String> {
    Err("Removing a calendar is only supported by this Windows build.".to_string())
}

#[tauri::command(rename_all = "camelCase")]
fn open_desktop_path(data_folder: String, relative_path: String) -> Result<(), String> {
    let root = root_path(&data_folder)?;
    let path = safe_join(&root, &relative_path)?;
    if !path.exists() {
        return Err(format!("Path '{}' does not exist.", path.display()));
    }

    #[cfg(target_os = "windows")]
    {
        hidden_command("explorer")
            .arg(&path)
            .spawn()
            .map_err(|error| format!("Unable to open '{}': {error}", path.display()))?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        return Err("Opening folders is only supported by this Windows build.".to_string());
    }

    Ok(())
}




#[cfg(target_os = "windows")]
fn split_windows_command_line(value: &str) -> Vec<String> {
    let mut arguments = Vec::new();
    let mut current = String::new();
    let mut quoted = false;

    for character in value.chars() {
        match character {
            '"' => quoted = !quoted,
            character if character.is_whitespace() && !quoted => {
                if !current.is_empty() {
                    arguments.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(character),
        }
    }

    if !current.is_empty() {
        arguments.push(current);
    }

    arguments
}

#[cfg(target_os = "windows")]
fn expand_windows_environment(value: &str) -> String {
    let mut output = String::new();
    let characters: Vec<char> = value.chars().collect();
    let mut index = 0;

    while index < characters.len() {
        if characters[index] != '%' {
            output.push(characters[index]);
            index += 1;
            continue;
        }

        let Some(relative_end) = characters[index + 1..]
            .iter()
            .position(|character| *character == '%')
        else {
            output.push('%');
            index += 1;
            continue;
        };

        let end = index + 1 + relative_end;
        let name: String = characters[index + 1..end].iter().collect();
        if let Ok(replacement) = env::var(&name) {
            output.push_str(&replacement);
        } else {
            output.push('%');
            output.push_str(&name);
            output.push('%');
        }
        index = end + 1;
    }

    output
}

/// Une commande qui ne montre pas de console.
///
/// Une application graphique qui lance un programme console s'en voit allouer
/// une, et Windows la montre : une fenetre noire s'ouvre et se referme
/// aussitot. `curl.exe` part des le demarrage avec la premiere synchro des
/// liens ICS, ce qui la faisait clignoter a chaque lancement.
///
/// `CREATE_NO_WINDOW` (0x0800_0000) est le drapeau qui separe un programme
/// lance d'un programme lance visiblement. Il est pose ici pour toutes les
/// commandes, y compris celles qui ouvrent une fenetre a elles : ce drapeau ne
/// concerne que la console, et une regle sans exception est une regle qu'un
/// test peut garder.
fn hidden_command(program: impl AsRef<OsStr>) -> Command {
    let mut command = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    command
}

#[cfg(target_os = "windows")]
fn registry_protocol_command(scheme: &str) -> Option<String> {
    let keys = [
        format!(r"HKCU\Software\Classes\{scheme}\shell\open\command"),
        format!(r"HKCR\{scheme}\shell\open\command"),
    ];

    for key in keys {
        let output = hidden_command("reg.exe")
            .args(["query", key.as_str(), "/ve"])
            .output()
            .ok()?;
        if !output.status.success() {
            continue;
        }

        let text = String::from_utf8_lossy(&output.stdout);
        for line in text.lines() {
            for marker in ["REG_EXPAND_SZ", "REG_SZ"] {
                let Some(index) = line.find(marker) else {
                    continue;
                };
                let command = line[index + marker.len()..].trim();
                if !command.is_empty() {
                    return Some(command.to_string());
                }
            }
        }
    }

    None
}

#[cfg(target_os = "windows")]
fn launch_registered_protocol(target: &str, scheme: &str) -> Result<bool, String> {
    let Some(command_template) = registry_protocol_command(scheme) else {
        return Ok(false);
    };
    let mut arguments = split_windows_command_line(&command_template);
    if arguments.is_empty() {
        return Ok(false);
    }

    let executable = PathBuf::from(expand_windows_environment(&arguments.remove(0)));
    if !executable.is_file() {
        return Ok(false);
    }

    let mut command = hidden_command(&executable);
    let mut inserted_target = false;
    for argument in arguments {
        let replaced = argument
            .replace("%1", target)
            .replace("%L", target)
            .replace("%l", target);
        if replaced != argument {
            inserted_target = true;
        }
        command.arg(expand_windows_environment(&replaced));
    }
    if !inserted_target {
        command.arg(target);
    }

    command.spawn().map_err(|error| {
        format!(
            "Unable to launch the registered {scheme} protocol handler '{}': {error}",
            executable.display()
        )
    })?;
    Ok(true)
}

#[cfg(target_os = "windows")]
fn find_obsidian_executable() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
        let root = PathBuf::from(local_app_data);
        candidates.push(root.join("Obsidian").join("Obsidian.exe"));
        candidates.push(root.join("Programs").join("Obsidian").join("Obsidian.exe"));
    }
    if let Some(program_files) = env::var_os("PROGRAMFILES") {
        candidates.push(PathBuf::from(program_files).join("Obsidian").join("Obsidian.exe"));
    }

    candidates.into_iter().find(|candidate| candidate.is_file())
}

#[cfg(target_os = "windows")]
fn launch_with_windows_shell(target: &str) -> Result<(), String> {
    let wide_target = nul_terminated_utf16(target);
    // ShellExecuteW hands the URL to the registered browser without asking a
    // command-line parser to interpret it. The old PowerShell bridge parsed
    // `&` in an ordinary query string as source code and rejected the link.
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            std::ptr::null(),
            wide_target.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as isize;

    if shell_execute_succeeded(result) {
        Ok(())
    } else {
        Err(format!(
            "Windows could not open the linked item (ShellExecute error {result})."
        ))
    }
}

#[cfg(target_os = "windows")]
fn shell_execute_succeeded(result: isize) -> bool {
    result > 32
}

#[cfg(target_os = "windows")]
fn nul_terminated_utf16(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn write_windows_clipboard_text(value: &str) -> Result<(), String> {
    let wide = nul_terminated_utf16(value);

    // The clipboard can briefly be held by another process. A few short
    // retries make a click deterministic without blocking the UI noticeably.
    let opened = (0..5).any(|attempt| {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        unsafe { OpenClipboard(std::ptr::null_mut()) != 0 }
    });
    if !opened {
        return Err("Windows could not access the clipboard.".to_string());
    }

    let result = unsafe {
        if EmptyClipboard() == 0 {
            Err("Windows could not clear the clipboard.".to_string())
        } else {
            let byte_len = wide.len() * std::mem::size_of::<u16>();
            let memory = GlobalAlloc(GMEM_MOVEABLE, byte_len);
            if memory.is_null() {
                Err("Windows could not allocate clipboard memory.".to_string())
            } else {
                let destination = GlobalLock(memory) as *mut u16;
                if destination.is_null() {
                    GlobalFree(memory);
                    Err("Windows could not lock clipboard memory.".to_string())
                } else {
                    std::ptr::copy_nonoverlapping(wide.as_ptr(), destination, wide.len());
                    GlobalUnlock(memory);
                    if SetClipboardData(CF_UNICODETEXT as u32, memory).is_null() {
                        GlobalFree(memory);
                        Err("Windows could not write to the clipboard.".to_string())
                    } else {
                        // Ownership of `memory` belongs to the system after a
                        // successful SetClipboardData call.
                        Ok(())
                    }
                }
            }
        }
    };
    unsafe {
        CloseClipboard();
    }
    result
}

#[tauri::command]
fn write_desktop_clipboard_text(value: String) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        return write_windows_clipboard_text(&value);
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = value;
        Err("Writing to the clipboard is only supported by this Windows build.".to_string())
    }
}

#[tauri::command(rename_all = "camelCase")]
fn copy_desktop_path(data_folder: String, relative_path: String) -> Result<(), String> {
    let root = root_path(&data_folder)?;
    let path = safe_join(&root, &relative_path)?;
    if !path.is_file() {
        return Err(format!("File '{}' does not exist.", path.display()));
    }

    #[cfg(target_os = "windows")]
    {
        return write_windows_clipboard_text(&path.to_string_lossy());
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err("Copying file paths is only supported by this Windows build.".to_string())
    }
}

#[tauri::command(rename_all = "camelCase")]
fn open_desktop_external_target(target: String) -> Result<(), String> {
    let trimmed = target.trim();
    let lower = trimmed.to_ascii_lowercase();
    let is_obsidian = lower.starts_with("obsidian://");
    let allowed = lower.starts_with("https://") || lower.starts_with("http://") || is_obsidian;

    if !allowed {
        return Err("Only HTTP, HTTPS and Obsidian links can be opened.".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        if is_obsidian {
            // Use the exact command registered by Obsidian instead of explorer.exe
            // or rundll32.exe. Those generic launchers can misinterpret a custom
            // URI as a filesystem path and open Documents instead of the note.
            if launch_registered_protocol(trimmed, "obsidian")? {
                return Ok(());
            }

            // Portable/non-standard installations may not expose the registry key.
            // Launching Obsidian.exe with the URI is equivalent to its registered
            // protocol command and is handled by Obsidian's single-instance logic.
            if let Some(executable) = find_obsidian_executable() {
                hidden_command(&executable)
                    .arg(trimmed)
                    .spawn()
                    .map_err(|error| {
                        format!("Unable to open Obsidian '{}': {error}", executable.display())
                    })?;
                return Ok(());
            }
        }

        launch_with_windows_shell(trimmed)?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = trimmed;
        return Err("Opening linked items is only supported by this Windows build.".to_string());
    }

    Ok(())
}

#[tauri::command(rename_all = "camelCase")]
fn open_desktop_linked_path(
    data_folder: String,
    event_relative_path: String,
    target: String,
) -> Result<(), String> {
    let root = root_path(&data_folder)?;
    let event_path = safe_join(&root, &event_relative_path)?;
    let event_parent = event_path
        .parent()
        .ok_or_else(|| "The event file has no parent folder.".to_string())?;

    let target_path = Path::new(target.trim());
    if target_path.is_absolute() {
        return Err("Attachment links must use a relative path.".to_string());
    }

    let candidate = event_parent.join(target_path);
    if !candidate.exists() {
        return Err(format!("Linked file '{}' does not exist.", candidate.display()));
    }

    let canonical_root = root
        .canonicalize()
        .map_err(|error| format!("Unable to resolve '{}': {error}", root.display()))?;
    let canonical_candidate = candidate
        .canonicalize()
        .map_err(|error| format!("Unable to resolve '{}': {error}", candidate.display()))?;

    if !canonical_candidate.starts_with(&canonical_root) {
        return Err("The linked file is outside the Neo Calendar data folder.".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        hidden_command("explorer.exe")
            .arg(&canonical_candidate)
            .spawn()
            .map_err(|error| {
                format!("Unable to open '{}': {error}", canonical_candidate.display())
            })?;
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = canonical_candidate;
        return Err("Opening linked files is only supported by this Windows build.".to_string());
    }

    Ok(())
}

fn unique_attachment_path(directory: &Path, file_name: &str) -> PathBuf {
    let requested = directory.join(file_name);
    if !requested.exists() {
        return requested;
    }

    let stem = Path::new(file_name)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or("Attachment");
    let extension = Path::new(file_name).extension().and_then(OsStr::to_str);
    for suffix in 1_u32.. {
        let candidate_name = match extension {
            Some(extension) => format!("{stem} ({suffix}).{extension}"),
            None => format!("{stem} ({suffix})"),
        };
        let candidate = directory.join(candidate_name);
        if !candidate.exists() {
            return candidate;
        }
    }
    unreachable!()
}

#[tauri::command(rename_all = "camelCase", async)]
fn copy_desktop_attachment(
    app: tauri::AppHandle,
    data_folder: String,
    event_relative_path: String,
    source_path: String,
) -> Result<DesktopAttachmentDto, String> {
    let _scan = ScanAfterWrite(app);
    let root = root_path(&data_folder)?;
    let event_path = safe_join(&root, &event_relative_path)?;
    if !is_markdown_file(&event_path) || !event_path.is_file() {
        return Err("The event note does not exist.".to_string());
    }

    let source = PathBuf::from(source_path);
    if !source.is_file() {
        return Err(format!("Attachment '{}' does not exist.", source.display()));
    }
    let file_name = source
        .file_name()
        .and_then(OsStr::to_str)
        .ok_or_else(|| "The attachment file name is invalid.".to_string())?;
    let validated_name = validate_single_name(file_name, "attachment")?;

    let event_directory = event_path
        .parent()
        .ok_or_else(|| "The event note has no parent folder.".to_string())?;
    let attachment_directory = event_directory.join(".attachments");
    fs::create_dir_all(&attachment_directory).map_err(|error| {
        format!(
            "Unable to create attachment folder '{}': {error}",
            attachment_directory.display()
        )
    })?;
    let target = unique_attachment_path(&attachment_directory, &validated_name);
    fs::copy(&source, &target).map_err(|error| {
        format!(
            "Unable to copy attachment '{}' to '{}': {error}",
            source.display(),
            target.display()
        )
    })?;

    let copied_name = target
        .file_name()
        .and_then(OsStr::to_str)
        .map(str::to_string)
        .unwrap_or_else(|| validated_name.clone());
    let relative_path = target
        .strip_prefix(&root)
        .map(normalized_relative)
        .map_err(|_| format!("'{}' is outside the data folder.", target.display()))?;
    let markdown_path = target
        .strip_prefix(event_directory)
        .map(normalized_relative)
        .map_err(|_| format!("'{}' is outside the event folder.", target.display()))?;

    Ok(DesktopAttachmentDto {
        file_name: copied_name,
        relative_path,
        markdown_path,
    })
}

/// Ce qu'une pièce jointe peut peser avant qu'on refuse de la porter en mémoire.
///
/// La vignette voyage encodée en texte à travers le pont : une image de dix
/// mégaoctets en ferait treize à traverser d'un coup, pour un carré de cent
/// pixels. Au-delà, la ligne montre son nom et son icône, ce qu'elle a toujours
/// fait.
const ATTACHMENT_PREVIEW_LIMIT: u64 = 8 * 1024 * 1024;

/// Là où vit le dossier des pièces jointes d'un événement, créé au besoin.
fn attachment_directory(root: &Path, event_relative_path: &str) -> Result<PathBuf, String> {
    let event_path = safe_join(root, event_relative_path)?;
    if !is_markdown_file(&event_path) || !event_path.is_file() {
        return Err("The event note does not exist.".to_string());
    }
    let event_directory = event_path
        .parent()
        .ok_or_else(|| "The event note has no parent folder.".to_string())?;
    let directory = event_directory.join(".attachments");
    fs::create_dir_all(&directory).map_err(|error| {
        format!(
            "Unable to create attachment folder '{}': {error}",
            directory.display()
        )
    })?;
    Ok(directory)
}

/// La pièce jointe telle que la note devra la nommer, une fois écrite.
fn attachment_dto(
    root: &Path,
    event_relative_path: &str,
    target: &Path,
    fallback_name: &str,
) -> Result<DesktopAttachmentDto, String> {
    let event_path = safe_join(root, event_relative_path)?;
    let event_directory = event_path
        .parent()
        .ok_or_else(|| "The event note has no parent folder.".to_string())?;
    let file_name = target
        .file_name()
        .and_then(OsStr::to_str)
        .map(str::to_string)
        .unwrap_or_else(|| fallback_name.to_string());
    let relative_path = target
        .strip_prefix(root)
        .map(normalized_relative)
        .map_err(|_| format!("'{}' is outside the data folder.", target.display()))?;
    let markdown_path = target
        .strip_prefix(event_directory)
        .map(normalized_relative)
        .map_err(|_| format!("'{}' is outside the event folder.", target.display()))?;
    Ok(DesktopAttachmentDto {
        file_name,
        relative_path,
        markdown_path,
    })
}

/// Écrit une pièce jointe à partir de son contenu, et non d'un fichier existant.
///
/// C'est ce que colle le presse-papiers : une capture d'écran n'est nulle part
/// sur le disque, elle n'a que des octets. Le reste — dossier `.attachments`,
/// nom validé, nom rendu unique — est celui de `copy_desktop_attachment`, parce
/// qu'une pièce jointe collée est une pièce jointe comme une autre.
#[tauri::command(rename_all = "camelCase", async)]
fn write_desktop_attachment(
    app: tauri::AppHandle,
    data_folder: String,
    event_relative_path: String,
    file_name: String,
    contents: Vec<u8>,
) -> Result<DesktopAttachmentDto, String> {
    let _scan = ScanAfterWrite(app);
    if contents.is_empty() {
        return Err("The pasted attachment is empty.".to_string());
    }
    let root = root_path(&data_folder)?;
    let validated_name = validate_single_name(&file_name, "attachment")?;
    let directory = attachment_directory(&root, &event_relative_path)?;
    let target = unique_attachment_path(&directory, &validated_name);
    fs::write(&target, &contents).map_err(|error| {
        format!(
            "Unable to write attachment '{}': {error}",
            target.display()
        )
    })?;
    attachment_dto(&root, &event_relative_path, &target, &validated_name)
}

/// Le contenu d'une pièce jointe, encodé pour traverser le pont.
///
/// La WebView ne peut pas ouvrir un `file://` : c'est tout l'intérêt de son
/// isolement. Plutôt qu'ouvrir un protocole d'accès aux fichiers pour toute
/// l'application, ce qu'elle demande arrive ici, un fichier à la fois, et
/// seulement s'il se trouve bien sous le dossier de données.
#[tauri::command(rename_all = "camelCase", async)]
fn read_desktop_attachment(data_folder: String, relative_path: String) -> Result<String, String> {
    let root = root_path(&data_folder)?;
    let path = safe_join(&root, &relative_path)?;
    if !path.is_file() {
        return Err(format!("'{}' does not exist.", path.display()));
    }
    let size = fs::metadata(&path)
        .map(|meta| meta.len())
        .map_err(|error| format!("Unable to read '{}': {error}", path.display()))?;
    if size > ATTACHMENT_PREVIEW_LIMIT {
        return Err("The attachment is too large to preview.".to_string());
    }
    let bytes =
        fs::read(&path).map_err(|error| format!("Unable to read '{}': {error}", path.display()))?;
    Ok(base64_encode(&bytes))
}

/// Base64, écrit ici plutôt qu'ajouté en dépendance.
///
/// Une caisse entière pour soixante-quatre caractères et trois lignes de
/// décalage, dans un binaire qui n'en a aucun autre besoin, coûte plus cher à
/// suivre qu'à écrire.
fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((bytes.len() + 2) / 3 * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(triple >> 18 & 63) as usize] as char);
        out.push(ALPHABET[(triple >> 12 & 63) as usize] as char);
        out.push(if chunk.len() > 1 {
            ALPHABET[(triple >> 6 & 63) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            ALPHABET[(triple & 63) as usize] as char
        } else {
            '='
        });
    }
    out
}

#[tauri::command(rename_all = "camelCase", async)]
fn fetch_desktop_ics(url: String) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("The calendar URL is empty.".to_string());
    }

    let normalized = if let Some(rest) = trimmed.strip_prefix("webcal://") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    };

    if !(normalized.starts_with("https://") || normalized.starts_with("http://")) {
        return Err("Remote calendars must use webcal://, https:// or http://.".to_string());
    }

    let output = hidden_command("curl.exe")
        .args([
            "--location",
            "--fail",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "15",
            "--max-time",
            "45",
            "--user-agent",
            "NeoCalendar/1.0",
            normalized.as_str(),
        ])
        .output()
        .map_err(|error| format!("Unable to start the Windows HTTP client: {error}"))?;

    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if detail.is_empty() {
            format!("Unable to download the remote calendar ({}).", output.status)
        } else {
            detail
        });
    }

    let text = String::from_utf8(output.stdout)
        .map_err(|_| "The remote calendar is not valid UTF-8 text.".to_string())?;
    if text.trim().is_empty() {
        return Err("The remote calendar returned an empty response.".to_string());
    }
    Ok(text)
}

/// Ce qui a ete telecharge et attend qu'on le pose.
///
/// Les octets sont gardes en memoire plutot qu'ecrits quelque part : ils ne
/// survivent pas a la fermeture de l'application, et c'est voulu — au prochain
/// lancement la verification recommence, et une mise a jour encore plus recente
/// aura peut-etre paru entre-temps.
#[cfg(desktop)]
#[derive(Default)]
struct PendingUpdate(std::sync::Mutex<Option<(tauri_plugin_updater::Update, Vec<u8>)>>);

/// L'etat de la surveillance : une recherche a la fois, et pas deux a la
/// minute.
///
/// Une application de bureau reste ouverte des jours. Cherchee au seul
/// demarrage, une version publiee dans l'apres-midi n'etait vue qu'au prochain
/// lancement — c'est-a-dire le lendemain, et c'est ce qui rendait un bouton
/// « rechercher » indispensable. Elle se cherche maintenant toute seule, a
/// intervalle et au retour sur la fenetre.
#[cfg(desktop)]
#[derive(Default)]
struct UpdateWatch {
    busy: std::sync::atomic::AtomicBool,
    last: std::sync::Mutex<Option<std::time::Instant>>,
}

/// L'intervalle entre deux recherches pendant que l'application tourne. Une
/// requete de 240 octets ; ce qui compte est de ne pas la refaire a chaque
/// aller-retour sur la fenetre.
#[cfg(desktop)]
const UPDATE_POLL: std::time::Duration = std::time::Duration::from_secs(30 * 60);

/// Le repos minimal entre deux recherches. Reprendre le focus dix fois en une
/// minute ne doit pas faire dix requetes.
#[cfg(desktop)]
const UPDATE_QUIET: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Le pourcentage descendu, dit a la fenetre. -1 quand personne n'a annonce la
/// taille du fichier : il n'y a alors rien d'honnete a compter.
#[cfg(desktop)]
const UPDATE_PROGRESS_EVENT: &str = "neo-update-progress";

/// La version telechargee et prete a poser.
#[cfg(desktop)]
const UPDATE_READY_EVENT: &str = "neo-update-ready";

/// Descend un installateur en publiant le meme avancement, que le transfert
/// ait commence en arriere-plan ou juste avant l'installation.
#[cfg(desktop)]
async fn download_update(
    app: &tauri::AppHandle,
    update: &tauri_plugin_updater::Update,
) -> tauri_plugin_updater::Result<Vec<u8>> {
    use tauri::Emitter;

    let mut received: u64 = 0;
    let reporter = app.clone();
    update
        .download(
            move |chunk, total| {
                received += chunk as u64;
                let percent = match total {
                    Some(size) if size > 0 => {
                        ((received as f64 / size as f64) * 100.0).round().min(100.0) as i64
                    }
                    _ => -1,
                };
                let _ = reporter.emit(UPDATE_PROGRESS_EVENT, percent);
            },
            || {},
        )
        .await
}

/// Va chercher la mise a jour, et s'arrete la.
///
/// Elle s'installait toute seule au demarrage, puis redemarrait l'application
/// sous les doigts de qui s'en servait. Le telechargement reste automatique —
/// c'est la partie qui prend du temps et qu'on n'a aucune raison de demander —
/// mais poser la nouvelle version est un geste, et il appartient a la personne
/// devant l'ecran.
#[cfg(desktop)]
async fn fetch_available_update(app: tauri::AppHandle) -> tauri_plugin_updater::Result<()> {
    use tauri::Emitter;

    let Some(update) = app.updater()?.check().await? else {
        return Ok(());
    };

    let version = update.version.clone();
    let bytes = download_update(&app, &update).await?;

    app.state::<PendingUpdate>()
        .0
        .lock()
        .map(|mut held| *held = Some((update, bytes)))
        .ok();
    let _ = app.emit(UPDATE_READY_EVENT, version);
    Ok(())
}

/// Ce qu'une recherche de mise a jour a trouve, dit au frontend.
///
/// `ready` : une version attend d'etre posee, deja telechargee. `current` :
/// rien de neuf. `busy` : une autre recherche tournait deja, la sienne n'a
/// rien fait.
#[derive(Serialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum UpdateCheckOutcome {
    Ready,
    Current,
    Busy,
}

/// Chercher, si cela a un sens maintenant.
///
/// Trois raisons de ne rien faire : une version attend deja qu'on la pose (la
/// suivante se cherchera apres l'installation), une recherche est en cours, ou
/// la derniere est trop recente pour qu'une autre apprenne quoi que ce soit.
/// `busy` n'est pose que dans la branche qui cherche reellement, et libere a
/// la sortie de cette meme branche, succes comme erreur : les trois sorties
/// anticipees n'ont donc rien a liberer.
#[cfg(desktop)]
async fn fetch_if_due(app: tauri::AppHandle, force: bool) -> Result<UpdateCheckOutcome, String> {
    use std::sync::atomic::Ordering;

    let held = app
        .state::<PendingUpdate>()
        .0
        .lock()
        .map(|held| held.is_some())
        .unwrap_or(true);
    if held {
        return Ok(UpdateCheckOutcome::Ready);
    }

    let watch = app.state::<UpdateWatch>();
    if !force {
        let recent = watch
            .last
            .lock()
            .map(|last| last.map_or(false, |at| at.elapsed() < UPDATE_QUIET))
            .unwrap_or(true);
        if recent {
            return Ok(UpdateCheckOutcome::Current);
        }
    }
    if watch.busy.swap(true, Ordering::SeqCst) {
        return Ok(UpdateCheckOutcome::Busy);
    }

    if let Ok(mut last) = watch.last.lock() {
        *last = Some(std::time::Instant::now());
    }
    let result = fetch_available_update(app.clone()).await;
    app.state::<UpdateWatch>().busy.store(false, Ordering::SeqCst);

    match result {
        Ok(()) => {
            let ready = app
                .state::<PendingUpdate>()
                .0
                .lock()
                .map(|held| held.is_some())
                .unwrap_or(false);
            Ok(if ready {
                UpdateCheckOutcome::Ready
            } else {
                UpdateCheckOutcome::Current
            })
        }
        Err(error) if force => Err(error.to_string()),
        Err(error) => {
            eprintln!("Automatic update check failed: {error}");
            Ok(UpdateCheckOutcome::Current)
        }
    }
}

/// La recherche manuelle : le meme verrou, force pour ne pas se taire sur un
/// repos recent, mais ne pose jamais la mise a jour elle-meme —
/// `install_pending_update` reste le seul geste qui redemarre l'application.
#[cfg(desktop)]
#[tauri::command]
async fn check_desktop_updates(app: tauri::AppHandle) -> Result<UpdateCheckOutcome, String> {
    fetch_if_due(app, true).await
}

/// Meme raison que le stub de `install_pending_update` juste en dessous : le
/// meme code de fenetre peut appeler la commande sans savoir ou il tourne.
#[cfg(not(desktop))]
#[tauri::command]
fn check_desktop_updates() -> Result<UpdateCheckOutcome, String> {
    Err("No update check available.".to_string())
}

fn latest_replaces_pending(pending_version: Option<&str>, latest_version: &str) -> bool {
    let Some(pending_version) = pending_version else {
        return true;
    };
    match (
        semver::Version::parse(pending_version),
        semver::Version::parse(latest_version),
    ) {
        (Ok(pending), Ok(latest)) => latest > pending,
        _ => pending_version != latest_version,
    }
}

/// Pose la version la plus recente, puis redemarre.
///
/// L'installateur garde normalement les octets descendus en arriere-plan. Mais
/// une nouvelle release peut paraitre entre ce telechargement et le clic : poser
/// aveuglement l'ancien paquet imposait alors un premier redemarrage, puis un
/// second pour la vraie derniere version. Le clic relit donc les metadonnees et,
/// si elles ont change, descend ce dernier paquet puis l'installe dans le meme
/// geste. Sans reseau, le paquet deja verifie reste utilisable.
#[cfg(desktop)]
#[tauri::command]
async fn install_pending_update(app: tauri::AppHandle) -> Result<(), String> {
    let pending = app
        .state::<PendingUpdate>()
        .0
        .lock()
        .map_err(|_| "The pending update is unreadable.".to_string())?
        .take();

    let latest = match app.updater() {
        Ok(updater) => match updater.check().await {
            Ok(update) => update,
            Err(error) if pending.is_some() => {
                eprintln!("Unable to refresh the update before installation: {error}");
                None
            }
            Err(error) => {
                return Err(format!(
                    "Unable to refresh the update before installation: {error}"
                ));
            }
        },
        Err(error) if pending.is_some() => {
            eprintln!("Unable to prepare the updater before installation: {error}");
            None
        }
        Err(error) => {
            return Err(format!(
                "Unable to prepare the updater before installation: {error}"
            ));
        }
    };

    let replace_pending = latest.as_ref().is_some_and(|update| {
        latest_replaces_pending(
            pending.as_ref().map(|(held, _)| held.version.as_str()),
            &update.version,
        )
    });

    let selected = if replace_pending {
        let update = latest.expect("a replacement update was just checked");
        match download_update(&app, &update).await {
            Ok(bytes) => (update, bytes),
            Err(error) => {
                if let Some(pending) = pending {
                    if let Ok(mut held) = app.state::<PendingUpdate>().0.lock() {
                        *held = Some(pending);
                    }
                }
                return Err(format!("Unable to download the latest update: {error}"));
            }
        }
    } else {
        pending.ok_or_else(|| "No update has been downloaded.".to_string())?
    };

    let (update, bytes) = selected;
    // Le moteur de synchronisation s'arrete avant l'installation : l'installateur ne doit trouver aucun processus
    // de l'application. Il repart si l'installation echoue.
    let stopping = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || sync::commands::shutdown(&stopping)).await;
    if let Err(error) = update.install(&bytes) {
        sync::commands::resume(&app);
        if let Ok(mut held) = app.state::<PendingUpdate>().0.lock() {
            *held = Some((update, bytes));
        }
        return Err(format!("Unable to install the update: {error}"));
    }
    app.restart();
}

/// Sur telephone, la coque Android fait tout cela elle-meme : la commande
/// existe pour que le meme code de fenetre puisse l'appeler sans savoir ou il
/// tourne, et repond qu'il n'y a rien a poser.
#[cfg(not(desktop))]
#[tauri::command]
fn install_pending_update() -> Result<(), String> {
    Err("No update has been downloaded.".to_string())
}
// Le webview n'a pas de terminal a lui : ses erreurs et logs restent
// invisibles tant que quelqu'un n'ouvre pas les DevTools et ne les copie pas a
// la main. En debug seulement, `main.tsx` reexpedie console.log/warn/error et
// les erreurs non attrapees ici, qui atterrissent dans le meme terminal que
// `npm run dev` — lisible directement, sans capture d'ecran.
#[cfg(debug_assertions)]
#[tauri::command]
fn debug_log(level: String, message: String) {
    println!("[webview:{level}] {message}");
}
#[cfg(not(debug_assertions))]
#[tauri::command]
fn debug_log(_level: String, _message: String) {}

/// Vrai quand l'application est lancee par l'entree de demarrage de Windows.
///
/// Elle doit alors se construire sans se montrer. L'inverse — une fenetre
/// visible qu'on masque aussitot — ferait clignoter une fenetre a chaque
/// ouverture de session. La comparaison est exacte plutot qu'un prefixe : un
/// futur `--hidden-quelque-chose` ne doit pas emprunter ce chemin par hasard.
fn starts_hidden<I: IntoIterator<Item = String>>(args: I) -> bool {
    args.into_iter().any(|argument| argument == "--hidden")
}

/// Le fichier des reglages de cette machine, celui que `tauriSettingsStore.ts`
/// ecrit dans le dossier de donnees de l'application.
const MACHINE_SETTINGS_FILE_NAME: &str = "desktop-settings.json";

/// Vrai quand les reglages de la machine demandent qu'un lancement par le
/// demarrage de Windows ouvre la fenetre au lieu de rester dans la zone de
/// notification. Un fichier absent, illisible ou sans le drapeau vaut « non » :
/// c'est le comportement de toujours, et celui de qui n'a rien demande.
fn startup_opens_window_in(settings: &str) -> bool {
    serde_json::from_str::<Value>(settings)
        .ok()
        .and_then(|value| value.get("preferences")?.get("startupOpensWindow")?.as_bool())
        .unwrap_or(false)
}

fn startup_opens_window(app: &tauri::AppHandle) -> bool {
    app.path()
        .app_data_dir()
        .ok()
        .and_then(|directory| fs::read_to_string(directory.join(MACHINE_SETTINGS_FILE_NAME)).ok())
        .map(|settings| startup_opens_window_in(&settings))
        .unwrap_or(false)
}

/// Un rectangle en pixels physiques, dans le repere du bureau virtuel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScreenRect {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

/// Un ecran tel que le choix le regarde : son coin, et la part que la barre des
/// taches lui laisse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Screen {
    origin: (i32, i32),
    work_area: ScreenRect,
}

/// La zone ou s'ouvre la fenetre lancee par le demarrage de Windows.
///
/// L'ecran secondaire est reconnu a chaque lancement, jamais retenu : des
/// coordonnees gardees d'une session a l'autre enverraient la fenetre dans le
/// vide le jour ou l'ecran est debranche, ou que l'ordre et les resolutions
/// changent. Le principal est celui que Windows designe (son coin est toujours
/// en 0,0) ; tout autre est secondaire. S'il y en a plusieurs, le plus a gauche
/// puis le plus haut, pour que le choix ne depende pas de l'ordre ou Windows
/// les enumere. S'il n'y en a aucun, le principal.
fn startup_screen(screens: &[Screen], primary_origin: Option<(i32, i32)>) -> Option<ScreenRect> {
    let primary = primary_origin.unwrap_or((0, 0));
    screens
        .iter()
        .filter(|screen| screen.origin != primary)
        .min_by_key(|screen| screen.origin)
        .or_else(|| screens.iter().find(|screen| screen.origin == primary))
        .or_else(|| screens.first())
        .map(|screen| screen.work_area)
}

/// Montrer la fenetre agrandie sur l'ecran secondaire (le principal a defaut).
///
/// Elle est encore invisible : rien ne se voit des etapes. La fenetre est
/// d'abord posee au coin de l'ecran vise et ramenee a une taille qui y tient,
/// parce que Windows agrandit une fenetre sur l'ecran qui en porte la plus
/// grande part, pas sur celui de son coin. Le second `set_position` rattrape le
/// changement d'echelle qu'un ecran d'une autre densite impose en chemin.
fn open_on_startup_screen(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let screens: Vec<Screen> = window
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|monitor| {
                let area = monitor.work_area();
                Screen {
                    origin: (monitor.position().x, monitor.position().y),
                    work_area: ScreenRect {
                        x: area.position.x,
                        y: area.position.y,
                        width: area.size.width,
                        height: area.size.height,
                    },
                }
            })
            .collect();
        let primary = window
            .primary_monitor()
            .ok()
            .flatten()
            .map(|monitor| (monitor.position().x, monitor.position().y));
        if let Some(area) = startup_screen(&screens, primary) {
            let corner = tauri::PhysicalPosition::new(area.x, area.y);
            let _ = window.set_position(corner);
            let _ = window.set_size(tauri::PhysicalSize::new(area.width * 4 / 5, area.height * 4 / 5));
            let _ = window.set_position(corner);
            let _ = window.maximize();
        }
    }
    reveal_main_window(app);
}

/// Ramener la fenetre : le meme geste pour le clic sur l'icone de la zone de
/// notification, pour son entree « Ouvrir », et pour un second lancement que
/// `single-instance` intercepte. Trois portes, une seule serrure.
fn reveal_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

/// « Quitter » : le moteur de synchronisation s'arrete proprement (jusqu'a dix secondes), puis l'application.
/// Sur un fil a part : le menu de l'icone ne gele pas pendant l'arret.
fn quit_app(app: &tauri::AppHandle) {
    let handle = app.clone();
    std::thread::spawn(move || {
        sync::commands::shutdown(&handle);
        handle.exit(0);
    });
}

/// Vrai des que l'icone de la zone de notification existe.
///
/// C'est elle qui rend une fenetre masquee recuperable. Tant qu'elle n'existe
/// pas, masquer la fenetre l'enfermerait hors d'atteinte : le bouton Fermer
/// redevient donc un vrai Fermer.
static TRAY_READY: AtomicBool = AtomicBool::new(false);

/// L'icone de la zone de notification, son infobulle et son menu.
///
/// Elle est desormais ce qui fait vivre l'application quand sa fenetre est
/// fermee — c'est elle qui tient les rappels. Le clic gauche ramene la fenetre ;
/// c'est le clic droit qui ouvre le menu, comme partout ailleurs sur Windows.
fn build_tray(app: &tauri::AppHandle) -> Result<(), String> {
    let open = MenuItem::with_id(app, "open", "Ouvrir", true, None::<&str>)
        .map_err(|error| error.to_string())?;
    let quit = MenuItem::with_id(app, "quit", "Quitter", true, None::<&str>)
        .map_err(|error| error.to_string())?;
    let menu = Menu::with_items(app, &[&open, &quit]).map_err(|error| error.to_string())?;
    let icon = app
        .default_window_icon()
        .cloned()
        .ok_or_else(|| "aucune icone embarquee".to_string())?;

    TrayIconBuilder::with_id("main")
        .icon(icon)
        .tooltip("Neo Calendar")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => reveal_main_window(app),
            "quit" => quit_app(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                reveal_main_window(tray.app_handle());
            }
        })
        .build(app)
        .map_err(|error| error.to_string())?;

    TRAY_READY.store(true, Ordering::Relaxed);
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            reveal_main_window(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .plugin(tauri_plugin_notification::init())
        .register_asynchronous_uri_scheme_protocol(wallpaper_folder::SCHEME, wallpaper_folder::serve)
        .setup(|app| {
            #[cfg(desktop)]
            {
                if let Err(reason) = build_tray(app.handle()) {
                    // Pas fatal : sans icone, la fenetre restera simplement
                    // une fenetre ordinaire, qui se ferme pour de bon.
                    eprintln!("Icone de la zone de notification indisponible : {reason}");
                }

                // La synchro integree : le controleur est pose ici (une lecture de petit fichier), le moteur
                // ne demarre qu'apres le premier ecran (`sync_start`, appele par l'interface).
                if let Err(reason) = sync::commands::setup(app.handle()) {
                    eprintln!("Synchronisation integree indisponible : {reason}");
                }

                // La fenetre est declaree invisible dans tauri.conf.json. Sans
                // cela, un lancement par l'entree de demarrage montrerait une
                // fenetre le temps de la masquer. Elle est aussi montree quand
                // l'icone manque, quel que soit l'argument : mieux vaut une
                // fenetre non demandee qu'une application injoignable.
                // Le lancement manuel garde sa place et sa taille de toujours ;
                // seul celui du demarrage de Windows va sur l'ecran secondaire,
                // et seulement si cette machine l'a demande.
                if !starts_hidden(std::env::args()) || !TRAY_READY.load(Ordering::Relaxed) {
                    reveal_main_window(app.handle());
                } else if startup_opens_window(app.handle()) {
                    open_on_startup_screen(app.handle());
                }

                app.handle()
                    .plugin(tauri_plugin_updater::Builder::new().build())?;

                // Le demarrage automatique inscrit `current_exe()` dans le
                // registre. Un binaire de debug qui s'y inscrit se relance a
                // chaque session sur `localhost:1420` sans Vite derriere, et
                // bloque ensuite `npm run dev` par single-instance. Il n'a
                // donc pas le plugin : `enable` et `isEnabled` echouent, et la
                // fiche lit « non » au lieu d'ecrire un chemin de `target/`.
                #[cfg(not(debug_assertions))]
                app.handle().plugin(tauri_plugin_autostart::init(
                    tauri_plugin_autostart::MacosLauncher::LaunchAgent,
                    Some(vec!["--hidden"]),
                ))?;

                app.manage(PendingUpdate::default());
                app.manage(UpdateWatch::default());

                // Au demarrage, sans attendre le premier battement.
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    let _ = fetch_if_due(handle, true).await;
                });

                // Puis toutes les demi-heures, tant que l'application tourne.
                // Un fil a lui, plutot qu'un minuteur asynchrone : il n'y a
                // rien a annuler et rien a attendre, et le sommeil d'un fil
                // ne demande aucune dependance de plus.
                let ticking = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(UPDATE_POLL);
                    let handle = ticking.clone();
                    let _ = tauri::async_runtime::block_on(fetch_if_due(handle, false));
                });

                // Et au retour sur la fenetre : revenir apres une heure
                // ailleurs est le moment ou l'on s'attend a ce que
                // l'application se soit tenue au courant.
                if let Some(window) = app.get_webview_window("main") {
                    let focused = app.handle().clone();
                    window.on_window_event(move |event| {
                        // Fermer masque : l'application doit continuer de
                        // veiller pour que ses rappels partent. « Quitter »,
                        // dans le menu de l'icone, est le seul vrai depart.
                        // Sans icone, en revanche, Fermer reste Fermer.
                        if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                            if !TRAY_READY.load(Ordering::Relaxed) {
                                return;
                            }
                            api.prevent_close();
                            if let Some(window) = focused.get_webview_window("main") {
                                if window.hide().is_ok() {
                                    use tauri::Emitter;
                                    let _ = focused.emit("nc://window-hidden", ());
                                }
                            }
                            return;
                        }
                        if !matches!(event, tauri::WindowEvent::Focused(true)) {
                            return;
                        }
                        let handle = focused.clone();
                        tauri::async_runtime::spawn(async move {
                            let _ = fetch_if_due(handle, false).await;
                        });
                    });
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            #[cfg(windows)]
            window_commands::reload_desktop,
            #[cfg(windows)]
            window_commands::execute_native_text_command,
            #[cfg(windows)]
            window_commands::toggle_desktop_devtools,
            has_obsidian_config,
            load_desktop_workspace,
            save_desktop_preferences,
            write_desktop_event_file,
            delete_desktop_event_file,
            create_desktop_calendar_folder,
            ensure_desktop_ics_folder,
            rename_desktop_calendar_folder,
            delete_desktop_calendar_folder,
            open_desktop_path,
            open_desktop_external_target,
            open_desktop_linked_path,
            write_desktop_clipboard_text,
            copy_desktop_path,
            copy_desktop_attachment,
            write_desktop_attachment,
            read_desktop_attachment,
            wallpaper_folder::wallpaper_folder,
            wallpaper_folder::choose_wallpaper_folder,
            wallpaper_folder::open_wallpaper_folder,
            install_pending_update,
            check_desktop_updates,
            fetch_desktop_ics,
            debug_log,
            #[cfg(desktop)]
            sync::commands::sync_start,
            #[cfg(desktop)]
            sync::commands::sync_status,
            #[cfg(desktop)]
            sync::commands::sync_enable,
            #[cfg(desktop)]
            sync::commands::sync_disable,
            #[cfg(desktop)]
            sync::commands::sync_retry,
            #[cfg(desktop)]
            sync::commands::sync_pairing_start,
            #[cfg(desktop)]
            sync::commands::sync_pairing_next,
            #[cfg(desktop)]
            sync::commands::sync_add_device,
            #[cfg(desktop)]
            sync::commands::sync_pairing_cancel,
            #[cfg(desktop)]
            sync::commands::sync_accept_device,
            #[cfg(desktop)]
            sync::commands::sync_reject_device,
            #[cfg(desktop)]
            sync::commands::sync_remove_device,
            #[cfg(desktop)]
            sync::commands::sync_repoint_folder,
            #[cfg(desktop)]
            sync::commands::sync_detect,
            #[cfg(desktop)]
            sync::commands::sync_take_over,
            #[cfg(desktop)]
            sync::commands::sync_give_back,
            #[cfg(desktop)]
            sync::commands::sync_log
        ])
        .build(tauri::generate_context!())
        .expect("error while building Neo Calendar")
        .run(|app, event| {
            // Quelle que soit la sortie (Quitter, fin de session, arret), le moteur s'arrete proprement.
            if let tauri::RunEvent::Exit = event {
                sync::commands::shutdown(app);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Une commande Tauri synchrone s'execute sur le thread principal, celui
    /// qui fait tourner la fenetre : tout ce qu'elle attend, la fenetre
    /// l'attend avec elle. `fetch_desktop_ics` attend `curl.exe` jusqu'a
    /// quarante-cinq secondes, et chaque note ecrite sonde le disque pour
    /// trouver un nom libre. Mesure a l'appui : pendant le chargement d'un
    /// calendrier distant, l'application ne repondait plus du tout.
    ///
    /// `async` sur l'attribut ne rend pas la fonction asynchrone : il dit a
    /// Tauri de la porter sur le pool de threads de son runtime au lieu de la
    /// fenetre. C'est la seule chose qui separe une attente d'un gel.
    /// Une application graphique qui lance un programme console lui alloue une
    /// console, et Windows la montre : une fenetre noire s'ouvre et se referme
    /// aussitot. `curl.exe` part des le demarrage, avec la premiere synchro des
    /// liens ICS, et `reg.exe` des qu'un lieu ouvre un protocole — signale a
    /// l'ecran le 2026-09-03, sur l'application installee.
    ///
    /// `CREATE_NO_WINDOW` est ce qui separe un programme lance d'un programme
    /// lance visiblement. Il est pose une fois pour toutes dans
    /// `hidden_command`, et ce test garde la porte : un `Command::new` ecrit
    /// directement echapperait au drapeau sans que rien ne le dise.
    #[test]
    fn console_programs_are_started_without_a_console() {
        let source = include_str!("lib.rs");
        // Le motif est assemble plutot qu'ecrit : ecrit, ce test se compterait
        // lui-meme et resterait rouge apres le dernier appel corrige.
        let needle = format!("{}::new(", "Command");
        let allowed = format!("let mut command = {needle}program);");

        assert_eq!(
            source.matches(&needle).count() - source.matches(&allowed).count(),
            0,
            "toute commande passe par hidden_command, qui pose CREATE_NO_WINDOW"
        );
    }

    #[test]
    fn blocking_commands_are_kept_off_the_window_thread() {
        let source = include_str!("lib.rs");
        for name in [
            // Le reseau, d'abord : c'est la plus longue des attentes.
            "fn fetch_desktop_ics",
            // Les notes d'un lien, ecrites par paquets.
            "fn write_desktop_event_file",
            "fn delete_desktop_event_file",
            "fn ensure_desktop_ics_folder",
            // Le dossier de donnees entier, lu au demarrage et a chaque
            // retour sur la fenetre : la plus lourde lecture de toutes.
            "fn load_desktop_workspace",
            "fn save_desktop_preferences",
            // Les dossiers de calendrier.
            "fn create_desktop_calendar_folder",
            "fn rename_desktop_calendar_folder",
            "fn delete_desktop_calendar_folder",
            // Les pieces jointes, qui se comptent en megaoctets.
            "fn copy_desktop_attachment",
            "fn write_desktop_attachment",
            "fn read_desktop_attachment",
        ] {
            let at = source
                .find(name)
                .unwrap_or_else(|| panic!("{name} est introuvable"));
            let attribute_start = source[..at]
                .rfind("#[tauri::command")
                .unwrap_or_else(|| panic!("{name} n'est pas une commande Tauri"));
            let attribute = &source[attribute_start..at];
            assert!(
                attribute.contains("async"),
                "{name} bloquerait le thread de la fenetre : {attribute}"
            );
        }
    }

    /// L'inverse, et il compte autant.
    ///
    /// Le presse-papier Windows appartient a la fenetre qui l'ouvre, et
    /// `ShellExecute` a besoin du COM initialise par le thread principal.
    /// Porter ces commandes sur le pool ne les rendrait pas plus rapides — il
    /// n'y a rien a y attendre — mais casserait « copier le chemin » et
    /// « ouvrir dans l'explorateur », sans rien dire a l'ecran.
    ///
    /// Ce test existe pour la personne qui, voyant la liste ci-dessus,
    /// voudrait finir le travail.
    #[test]
    fn window_bound_commands_stay_on_the_window_thread() {
        let source = include_str!("lib.rs");
        for name in [
            "fn write_desktop_clipboard_text",
            "fn copy_desktop_path",
            "fn open_desktop_path",
            "fn open_desktop_external_target",
            "fn open_desktop_linked_path",
        ] {
            let at = source
                .find(name)
                .unwrap_or_else(|| panic!("{name} est introuvable"));
            let attribute_start = source[..at]
                .rfind("#[tauri::command")
                .unwrap_or_else(|| panic!("{name} n'est pas une commande Tauri"));
            let attribute = &source[attribute_start..at];
            assert!(
                !attribute.contains("async"),
                "{name} a besoin du thread de la fenetre : {attribute}"
            );
        }
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn windows_shell_accepts_only_success_codes_above_thirty_two() {
        assert!(!shell_execute_succeeded(2));
        assert!(!shell_execute_succeeded(32));
        assert!(shell_execute_succeeded(33));
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn native_text_keeps_query_strings_and_unicode_intact() {
        let value = "https://example.com/recherche?q=été&lang=fr";
        let encoded = nul_terminated_utf16(value);

        assert_eq!(encoded.last(), Some(&0));
        assert_eq!(
            String::from_utf16(&encoded[..encoded.len() - 1]).unwrap(),
            value
        );
    }

    #[test]
    fn a_new_release_replaces_an_older_download_before_installation() {
        assert!(latest_replaces_pending(Some("1.51.2"), "1.51.3"));
        assert!(!latest_replaces_pending(Some("1.51.3"), "1.51.3"));
        assert!(!latest_replaces_pending(Some("1.51.3"), "1.51.2"));
        assert!(latest_replaces_pending(None, "1.51.3"));
    }

    fn temporary_root(name: &str) -> PathBuf {
        let root = env::temp_dir().join(format!("neo-calendar-tests-{name}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("temporary folder");
        root
    }

    #[test]
    fn a_save_never_drops_a_colour_another_device_added() {
        // The data folder is synced: between this app loading the file and
        // saving it back, the phone can have added a calendar colour. Writing
        // the loaded snapshot verbatim would erase it.
        let root = temporary_root("merge-colors");
        write_preferences(&root, &json!({"colors": {"Work": "#ff0000"}})).unwrap();

        write_preferences(&root, &json!({"colors": {"Sport": "#00ff00"}})).unwrap();

        let stored = read_preferences(&root).unwrap();
        assert_eq!(stored["colors"]["Work"], "#ff0000");
        assert_eq!(stored["colors"]["Sport"], "#00ff00");
    }

    #[test]
    fn a_save_still_recolours_a_calendar_on_purpose() {
        let root = temporary_root("recolour");
        write_preferences(&root, &json!({"colors": {"Work": "#ff0000"}})).unwrap();

        write_preferences(&root, &json!({"colors": {"Work": "#0000ff"}})).unwrap();

        assert_eq!(read_preferences(&root).unwrap()["colors"]["Work"], "#0000ff");
    }

    #[test]
    fn the_prayer_timetables_are_read_from_the_data_folder_and_never_fail_the_load() {
        let root = temporary_root("prayer-timetables");
        assert_eq!(read_prayer_timetables(&root), json!([]));

        let directory = root.join(PREFERENCES_DIRECTORY_NAME);
        fs::create_dir_all(&directory).unwrap();
        let file = directory.join(PRAYER_TIMETABLES_FILE_NAME);
        fs::write(&file, r#"[{"id":"nord"}]"#).unwrap();
        assert_eq!(read_prayer_timetables(&root), json!([{ "id": "nord" }]));

        fs::write(&file, "[{").unwrap();
        assert_eq!(read_prayer_timetables(&root), json!([]));
    }

    #[test]
    fn an_absent_file_is_reported_as_absent() {
        let root = temporary_root("absent");

        let (_, found) = read_preferences_found(&root).unwrap();

        assert!(!found);
    }

    #[test]
    fn a_file_caught_empty_mid_replacement_is_not_a_blank_slate() {
        // Syncthing replaces files rather than editing them, so a reader can
        // land on a zero-length file. Reporting that as "no preferences" is
        // what let the defaults be written over real ones.
        let root = temporary_root("empty");
        fs::write(root.join(PREFERENCES_FILE_NAME), "").unwrap();

        let (_, found) = read_preferences_found(&root).unwrap();

        assert!(!found);
    }

    #[test]
    fn a_real_file_is_reported_as_found() {
        let root = temporary_root("present");
        write_preferences(&root, &json!({"colors": {"Work": "#ff0000"}})).unwrap();

        let (_, found) = read_preferences_found(&root).unwrap();

        assert!(found);
    }

    #[test]
    fn reads_the_legacy_file_until_the_new_one_exists() {
        let root = temporary_root("legacy");
        fs::write(
            root.join(LEGACY_PREFERENCES_FILE_NAME),
            r##"{"colors":{"Work":"#ff0000"}}"##,
        )
        .unwrap();

        let preferences = read_preferences(&root).expect("legacy preferences");

        assert_eq!(preferences["colors"]["Work"], json!("#ff0000"));
    }

    #[test]
    fn saving_migrates_the_legacy_file_to_the_new_name() {
        let root = temporary_root("migrate");
        fs::write(root.join(LEGACY_PREFERENCES_FILE_NAME), "{}").unwrap();

        write_preferences(&root, &json!({"colors": {"Work": "#00ff00"}})).unwrap();

        assert!(root.join(PREFERENCES_DIRECTORY_NAME).join(PREFERENCES_FILE_NAME).exists());
        assert!(!root.join(LEGACY_PREFERENCES_FILE_NAME).exists());
        assert_eq!(
            read_preferences(&root).unwrap()["colors"]["Work"],
            json!("#00ff00")
        );
    }

    #[test]
    fn missing_file_reads_as_empty_but_broken_json_fails_loudly() {
        let root = temporary_root("broken");
        assert_eq!(read_preferences(&root).unwrap(), json!({}));

        fs::write(root.join(PREFERENCES_FILE_NAME), "{ not json").unwrap();

        assert!(read_preferences(&root).is_err());
    }

    #[test]
    fn writing_leaves_no_temporary_file_behind() {
        let root = temporary_root("atomic");

        write_preferences(&root, &json!({"a": 1})).unwrap();

        assert_eq!(fs::read_dir(root.join(PREFERENCES_DIRECTORY_NAME)).unwrap().count(), 1);
    }

    /// Une copie de conflit Syncthing n'est pas un evenement : lue comme une
    /// note, chaque cours en conflit s'affichait deux fois cote a cote
    /// (2026-10-04). Android l'ecarte deja (`IgnoredFiles.kt`).
    #[test]
    fn sync_conflict_copies_are_not_read_as_events() {
        let root = temporary_root("sync-conflict");
        let calendar = root.join("Cours");
        fs::create_dir_all(calendar.join("sous")).unwrap();
        fs::write(calendar.join("rdv.md"), "a").unwrap();
        fs::write(calendar.join("rdv.sync-conflict-20261001-064048-BCCIRJ4.md"), "b").unwrap();
        fs::write(calendar.join("sous/n.sync-conflict-20261001-064048-BCCIRJ4.md"), "c").unwrap();

        let files = read_event_files(&root, "Cours", &calendar).unwrap();

        let names: Vec<_> = files.iter().map(|file| file.file_name.as_str()).collect();
        assert_eq!(names, vec!["rdv.md"]);
    }
    #[test]
    fn concurrent_preference_saves_preserve_every_colour() {
        let root = temporary_root("concurrent-preferences");
        let gate = std::sync::Arc::new(std::sync::Barrier::new(12));
        let threads: Vec<_> = (0..12).map(|i| {
            let root = root.clone();
            let gate = gate.clone();
            std::thread::spawn(move || {
                gate.wait();
                write_preferences(&root, &json!({"colors": {format!("calendar-{i}"): "#ff0000"}}))
            })
        }).collect();
        let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        assert!(results.iter().all(Result::is_ok), "{results:?}");
        assert_eq!(read_preferences(&root).unwrap()["colors"].as_object().unwrap().len(), 12);
    }

    #[test]
    fn preferences_migrate_into_the_metadata_directory() {
        let root = temporary_root("preferences-subfolder");
        fs::write(root.join(PREFERENCES_FILE_NAME), r##"{"colors":{"Work":"#ff0000"}}"##).unwrap();
        assert_eq!(read_preferences(&root).unwrap()["colors"]["Work"], "#ff0000");
        write_preferences(&root, &json!({"colors": {"Sport": "#00ff00"}})).unwrap();
        let path = root.join(".neo-calendar").join(PREFERENCES_FILE_NAME);
        let saved: Value = serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
        assert_eq!(saved["colors"].as_object().unwrap().len(), 2);
        assert!(!root.join(PREFERENCES_FILE_NAME).exists());
    }

    /// L'entree de demarrage de Windows lance l'application avec `--hidden`,
    /// et c'est le seul argument qui la fait se construire sans se montrer.
    /// L'inverse — une fenetre visible qu'on masque aussitot — ferait
    /// clignoter une fenetre a chaque ouverture de session.
    #[test]
    fn the_startup_entry_launches_without_showing_a_window() {
        let hidden = vec!["neo-calendar.exe".to_string(), "--hidden".to_string()];
        let plain = vec!["neo-calendar.exe".to_string()];
        let lookalike = vec![
            "neo-calendar.exe".to_string(),
            "--hidden-agenda".to_string(),
        ];

        assert!(starts_hidden(hidden));
        assert!(!starts_hidden(plain));
        assert!(!starts_hidden(lookalike));
    }

    /// Ouvrir la fenetre au demarrage se demande : tout ce qui n'est pas un
    /// vrai `true` dans les preferences de la machine garde l'ancien depart
    /// discret, dans la zone de notification.
    #[test]
    fn only_a_real_true_opens_the_window_at_startup() {
        assert!(startup_opens_window_in(r#"{"preferences":{"startupOpensWindow":true}}"#));
        assert!(!startup_opens_window_in(r#"{"preferences":{"startupOpensWindow":"true"}}"#));
        assert!(!startup_opens_window_in(r#"{"preferences":{"trayHintSeen":true}}"#));
        assert!(!startup_opens_window_in(r#"{"startupOpensWindow":true}"#));
        assert!(!startup_opens_window_in("pas du json"));
    }

    /// Removing a calendar takes its notes along, so the path must be one
    /// calendar and nothing wider.
    #[test]
    fn only_a_direct_visible_subfolder_can_be_removed_as_a_calendar() {
        let root = tempfile::tempdir().unwrap();
        let root = root.path();
        fs::create_dir_all(root.join("One Piece")).unwrap();
        fs::create_dir_all(root.join(".neo-calendar")).unwrap();
        fs::write(root.join("note.md"), "").unwrap();

        assert_eq!(
            removable_calendar_folder(root, "One Piece"),
            Ok(root.join("One Piece"))
        );
        for refused in ["", " ", ".", "..", "../x", "One Piece/x", ".neo-calendar", "note.md"] {
            assert!(removable_calendar_folder(root, refused).is_err(), "{refused:?}");
        }
    }

    fn screen(x: i32, y: i32, width: u32, height: u32) -> Screen {
        Screen {
            origin: (x, y),
            work_area: ScreenRect { x, y, width, height: height - 48 },
        }
    }

    /// L'ecran secondaire est celui qui n'est pas le principal, ou que Windows
    /// l'enumere et quelle que soit sa place ; sans lui, le principal.
    #[test]
    fn the_startup_window_goes_to_the_secondary_screen_or_back_to_the_primary() {
        let primary = screen(0, 0, 2560, 1440);
        let left = screen(-1920, 120, 1920, 1080);
        let right = screen(2560, 0, 1920, 1080);

        assert_eq!(startup_screen(&[primary, left], Some((0, 0))), Some(left.work_area));
        assert_eq!(startup_screen(&[left, primary], Some((0, 0))), Some(left.work_area));
        assert_eq!(startup_screen(&[primary, right], None), Some(right.work_area));
        assert_eq!(startup_screen(&[right, primary, left], Some((0, 0))), Some(left.work_area));
        assert_eq!(startup_screen(&[primary], Some((0, 0))), Some(primary.work_area));
        assert_eq!(startup_screen(&[], Some((0, 0))), None);
    }

}
