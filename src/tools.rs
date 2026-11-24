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
