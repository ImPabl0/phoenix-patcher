/// Discord Phoenix installation detection.

use std::env;
use std::fs;
use std::path::PathBuf;

pub struct DiscordInstall {
    pub exe_path: PathBuf,
    pub version: String,
}

/// Scan `%LOCALAPPDATA%\Discord\` for `phoenix-*` folders and return the latest.
pub fn find_discord_phoenix() -> Option<DiscordInstall> {
    let local = env::var("LOCALAPPDATA").ok()?;
    let discord_dir = PathBuf::from(&local).join("Discord");
    if !discord_dir.exists() {
        return None;
    }

    let mut dirs: Vec<(String, PathBuf)> = fs::read_dir(&discord_dir)
        .ok()?
        .filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("phoenix-") {
                Some((name, e.path()))
            } else {
                None
            }
        })
        .collect();

    // Sort descending so the newest build comes first.
    dirs.sort_by(|a, b| b.0.cmp(&a.0));

    let (name, path) = dirs.into_iter().next()?;
    let exe = path.join("Discord.exe");
    if !exe.exists() {
        return None;
    }

    Some(DiscordInstall {
        exe_path: exe,
        version: name.strip_prefix("phoenix-").unwrap_or(&name).to_string(),
    })
}
