//! What is worth knowing about the PC when something goes wrong: Windows, the
//! part of it that draws DCMM's window, memory, and room on the drives. It is
//! written into the log at every start, and into a report.

use dcmm_core::util;
use std::path::{Path, PathBuf};
use sysinfo::{DiskRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};

/// `Windows 11 Pro 25H2 (26200.7462), WebView2 143.0.3650.80`
pub fn system() -> String {
    let webview = tauri::webview_version().unwrap_or_else(|e| format!("not found ({e})"));
    let kind = if cfg!(windows) { "WebView2" } else { "WebKit" };
    let rights = if is_elevated() { ", DCMM as administrator" } else { "" };
    format!("{}, {kind} {webview}{rights}", windows())
}

/// Whether DCMM was started as an administrator. It works without that, and
/// Windows lets no file be dropped on its window then.
pub fn is_elevated() -> bool {
    #[cfg(windows)]
    return super::windows::is_elevated();
    #[cfg(not(windows))]
    false
}

#[cfg(windows)]
fn windows() -> String {
    use winreg::enums::HKEY_LOCAL_MACHINE;
    let Ok(key) = winreg::RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion") else {
        return "Windows".into();
    };
    let text = |name: &str| key.get_value::<String, _>(name).unwrap_or_default();
    named(&text("ProductName"), &text("DisplayVersion"), &text("CurrentBuildNumber"), key.get_value::<u32, _>("UBR").unwrap_or_default())
}

#[cfg(not(windows))]
fn windows() -> String {
    let about = util::text_of(Path::new("/etc/os-release")).unwrap_or_default();
    let name = about.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|n| n.trim_matches('"').to_string());
    name.unwrap_or_else(|| std::env::consts::OS.to_string())
}

/// Windows 11 still calls itself Windows 10 in this place; its build number
/// tells.
#[cfg(any(windows, test))]
fn named(product: &str, version: &str, build: &str, revision: u32) -> String {
    let eleven = build.parse::<u32>().is_ok_and(|n| n >= 22_000);
    let product = if eleven { product.replacen("Windows 10", "Windows 11", 1) } else { product.to_string() };
    let product = if product.is_empty() { "Windows".to_string() } else { product };
    format!("{product} {version} ({build}.{revision})").replace("  ", " ")
}

/// Memory, and the room on the drives of these folders.
pub fn room(folders: &[PathBuf]) -> Vec<String> {
    let mut lines = Vec::new();
    match System::new_with_specifics(RefreshKind::nothing().with_memory(MemoryRefreshKind::everything())) {
        Ok(system) => lines.push(format!("Memory: {}, {} of it free", util::human_size(system.total_memory()), util::human_size(system.available_memory()))),
        Err(e) => log::debug!("how much memory there is is not known: {e}"),
    }
    let mut seen: Vec<PathBuf> = Vec::new();
    for (drive, free) in folders.iter().filter_map(|folder| drive_of(folder)) {
        if !seen.contains(&drive) {
            lines.push(format!("Free on {}: {}", drive.display(), util::human_size(free)));
            seen.push(drive);
        }
    }
    lines
}

/// The drive a path is on: its mount point and free bytes.
pub fn drive_of(path: &Path) -> Option<(PathBuf, u64)> {
    let path = util::real_path(path);
    let disks = Disks::new_with_refreshed_list_specifics(DiskRefreshKind::nothing().with_storage())
        .inspect_err(|e| log::debug!("could not list the drives: {e}"))
        .ok()?;
    disks
        .iter()
        .filter(|d| on_drive(&path, d.mount_point()))
        .max_by_key(|d| d.mount_point().components().count())
        .map(|d| (d.mount_point().to_path_buf(), d.available_space()))
}

/// Whether a path is below a mount point. Windows writes drive letters in
/// both cases.
fn on_drive(path: &Path, mount: &Path) -> bool {
    if cfg!(windows) {
        let lower = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
        return lower(path).starts_with(lower(mount));
    }
    path.starts_with(mount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_is_called_by_its_name() {
        assert_eq!(named("Windows 10 Pro", "25H2", "26200", 7462), "Windows 11 Pro 25H2 (26200.7462)");
        assert_eq!(named("Windows 10 Home", "22H2", "19045", 1), "Windows 10 Home 22H2 (19045.1)");
        assert_eq!(named("", "", "", 0), "Windows (.0)");
    }

    #[test]
    fn the_pc_is_described_in_a_few_lines() {
        assert!(!system().is_empty());
        let here = std::env::temp_dir();
        let lines = room(&[here.clone(), here.join("somewhere below"), here]);
        assert!(lines.iter().filter(|l| l.starts_with("Free on ")).count() <= 1, "one line for a drive: {lines:?}");
    }

    #[test]
    fn a_path_belongs_to_the_drive_it_is_mounted_on() {
        assert!(on_drive(Path::new("/mnt/games/Deadlock"), Path::new("/mnt/games")));
        assert!(on_drive(Path::new("/mnt/games"), Path::new("/")));
        assert!(!on_drive(Path::new("/mnt/games2/x"), Path::new("/mnt/games")));
    }
}
