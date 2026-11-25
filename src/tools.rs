//! gallery-dl housekeeping: which version is installed.

use crate::{paths, settings::Settings};
use std::process::{Command, Stdio};

pub fn gallery_dl_version() -> Option<String> {
    let settings = Settings::load().ok()?;
    let mut cmd = Command::new(paths::resolve_tool(&settings.general.gallery_dl));
    cmd.arg("--version").env("PYTHONIOENCODING", "utf-8").stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let v = text.lines().next().unwrap_or("").trim().to_string();
    if v.is_empty() { None } else { Some(v) }
}

/// ffmpeg turns Pixiv ugoira into video or GIF. Only needed for that.
pub fn ffmpeg_version() -> Option<String> {
    let settings = Settings::load().ok()?;
    let dir = settings.general.ffmpeg_dir.trim();
    let exe = if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" };
    let program = if dir.is_empty() { std::path::PathBuf::from(exe) } else { paths::resolve_dir(&paths::expand_env(dir)).join(exe) };
    let mut cmd = Command::new(program);
    cmd.arg("-version").stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    // "ffmpeg version 7.1 Copyright ..." -> "7.1"
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next()?;
    let word = first.split_whitespace().nth(2)?;
    Some(word.to_string())
}
