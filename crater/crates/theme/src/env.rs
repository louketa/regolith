//! Where we are running: inside WSL (WezTerm and the GPU daemon live on the Windows side) or on native Linux.

use std::path::PathBuf;

/// `HUB_FORCE_NATIVE=1` pretends to be native Linux (tests); `HUB_FORCE_WSL=1` the opposite.
pub fn is_wsl() -> bool {
    let set = |k: &str| std::env::var_os(k).is_some_and(|v| !v.is_empty() && v != "0");
    if set("HUB_FORCE_NATIVE") {
        return false;
    }
    if set("HUB_FORCE_WSL") || std::env::var_os("WSL_DISTRO_NAME").is_some() {
        return true;
    }
    std::fs::read_to_string("/proc/sys/kernel/osrelease")
        .is_ok_and(|s| s.to_ascii_lowercase().contains("microsoft"))
}

/// The directory that holds the WezTerm config and the theme state files:
/// `$WINHOME`, else the Windows profile under `/mnt/c/Users` when in WSL, else `$HOME`.
pub fn default_winhome(home: &std::path::Path) -> PathBuf {
    if !is_wsl() {
        return home.to_path_buf();
    }
    let users = std::path::Path::new("/mnt/c/Users");
    // Windows user is usually not the Linux one: same name first, then the only real profile, then ask Windows.
    if let Some(w) = std::env::var("USER")
        .ok()
        .map(|u| users.join(u))
        .filter(|p| p.is_dir())
    {
        return w;
    }
    let skip = ["Public", "Default", "Default User", "All Users"];
    let profiles: Vec<PathBuf> = std::fs::read_dir(users)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && !skip.iter().any(|s| e.file_name() == *s))
        .map(|e| e.path())
        .collect();
    if profiles.len() == 1 {
        return profiles[0].clone();
    }
    windows_profile()
        .filter(|p| p.is_dir())
        .unwrap_or_else(|| home.to_path_buf())
}

/// `%USERPROFILE%` as a WSL path (only when the profile cannot be guessed: it costs a Windows process).
fn windows_profile() -> Option<PathBuf> {
    let out = std::process::Command::new("cmd.exe")
        .args(["/c", "echo %USERPROFILE%"])
        .current_dir("/mnt/c")
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    let win = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let (drive, rest) = win.split_once(":\\")?;
    Some(PathBuf::from(format!(
        "/mnt/{}/{}",
        drive.to_ascii_lowercase(),
        rest.replace('\\', "/")
    )))
}
