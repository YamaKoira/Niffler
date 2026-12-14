//! gallery-dl housekeeping: which version is installed.

use crate::{paths, settings::Settings};
use std::process::{Command, Stdio};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_category_comes_from_the_extractor_info() {
        let pixiv = "Category / Subcategory\n  \"pixiv\" / \"work\"\n\nFilename format (default):\n  \"{id}_p{num}.{extension}\"\n";
        assert_eq!(parse_category(pixiv).as_deref(), Some("pixiv"));
        let e621 = "Category / Subcategory / Basecategory\n  \"e621\" / \"tag\" / \"E621\"\n";
        assert_eq!(parse_category(e621).as_deref(), Some("e621"));
        assert_eq!(parse_category(""), None);
        assert_eq!(parse_category("No suitable extractor found for 'x'"), None);
    }
}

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

/// The link's "category" (gallery-dl's name for the site, which is also its site folder), from `gallery-dl -E`. That
/// only looks the link up in gallery-dl's own list, nothing goes over the network.
pub fn gallery_dl_category(tool: &std::path::Path, url: &str, conf: Option<&std::path::Path>) -> Option<String> {
    let mut cmd = Command::new(tool);
    cmd.arg("--config-ignore");
    if let Some(conf) = conf {
        cmd.arg("-c").arg(conf);
    }
    cmd.arg("-E").arg(url).env("PYTHONIOENCODING", "utf-8").stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let out = cmd.output().ok()?;
    parse_category(&String::from_utf8_lossy(&out.stdout))
}

/// From `-E` output: the first quoted name under "Category / Subcategory", e.g. `  "pixiv" / "work"`.
pub fn parse_category(text: &str) -> Option<String> {
    let mut lines = text.lines().skip_while(|l| !l.trim_start().starts_with("Category"));
    lines.next()?;
    let line = lines.next()?.trim();
    let name = line.strip_prefix('"')?.split('"').next()?;
    (!name.is_empty()).then(|| name.to_string())
}

/// ffmpeg turns Pixiv ugoira into a video or an animated image. Only needed for that.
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
