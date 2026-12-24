//! Where Niffler keeps things. Rule: everything lives next to niffler.exe,
//! except settings.toml and gallery-dl.conf (%APPDATA%\Niffler) and the downloads themselves.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub fn exe_dir() -> PathBuf {
    env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// History and logs.
pub fn data_dir() -> PathBuf {
    exe_dir().join("data")
}

/// Portable mode: a file named portable.txt next to niffler.exe means "keep
/// settings.toml here too", instead of in %APPDATA%\Niffler. The development copy
/// uses this so it never touches the settings of an installed Niffler.
pub fn portable_settings_in(dir: &Path) -> Option<PathBuf> {
    if dir.join("portable.txt").exists() {
        Some(dir.join("settings.toml"))
    } else {
        None
    }
}

/// How the gallery-dl setting is written by default. The Windows value is pinned by a test.
pub const GALLERY_DL_WINDOWS: &str = r"bin\gallery-dl.exe";
/// On Linux gallery-dl comes from the package manager, so it is looked up on PATH.
pub const GALLERY_DL_LINUX: &str = "gallery-dl";
pub const GALLERY_DL_SETTING: &str = if cfg!(windows) { GALLERY_DL_WINDOWS } else { GALLERY_DL_LINUX };

/// Where ffmpeg lives (it turns Pixiv ugoira into a video or an animated image). On Windows the installer puts it
/// next to gallery-dl; on Linux it comes from the package manager, so an empty value means "on PATH".
pub const FFMPEG_DIR_SETTING: &str = if cfg!(windows) { "bin" } else { "" };

/// A folder setting: absolute as is, otherwise relative to the Niffler folder.
pub fn resolve_dir(p: &str) -> PathBuf {
    let path = Path::new(p);
    if path.is_absolute() { path.to_path_buf() } else { exe_dir().join(path) }
}

/// The folder settings.toml lives in (the portable folder, or the per-user config folder).
pub fn settings_folder() -> PathBuf {
    settings_path().parent().map(Path::to_path_buf).unwrap_or_else(|| PathBuf::from("."))
}

pub fn settings_path() -> PathBuf {
    if let Some(local) = portable_settings_in(&exe_dir()) {
        return local;
    }
    settings_dir().join("settings.toml")
}

/// Niffler's own gallery-dl configuration. It is the only gallery-dl config that is read:
/// Niffler never touches your own gallery-dl.conf. Logins and tokens for sites go here later.
pub fn gallery_conf_path() -> PathBuf {
    settings_folder().join("gallery-dl.conf")
}

#[cfg(windows)]
fn settings_dir() -> PathBuf {
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("Niffler")
}

#[cfg(not(windows))]
fn settings_dir() -> PathBuf {
    linux_config_dir(env::var_os("XDG_CONFIG_HOME"), env::var_os("HOME"))
}

/// ~/.config/niffler, or $XDG_CONFIG_HOME/niffler when that is set.
#[allow(dead_code)]
fn linux_config_dir(xdg: Option<std::ffi::OsString>, home: Option<std::ffi::OsString>) -> PathBuf {
    let base = xdg
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| home.map(|h| PathBuf::from(h).join(".config")))
        .unwrap_or_else(|| PathBuf::from("."));
    base.join("niffler")
}

/// How the default download folder is *written* in settings: a variable, so no
/// user name ends up in the file. Niffler expands it when it is used.
pub fn default_download_setting() -> String {
    if cfg!(windows) { r"%USERPROFILE%\Downloads".into() } else { format!("%HOME%/{}", linux_downloads()) }
}

/// Linux: what the download folder is called in the home folder. Desktops name it in your language ("Lataukset") and
/// write that down in ~/.config/user-dirs.dirs.
fn linux_downloads() -> String {
    let config = env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).map(PathBuf::from);
    let file = config.or_else(|| env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"))).unwrap_or_default().join("user-dirs.dirs");
    downloads_in(&fs::read_to_string(file).unwrap_or_default()).unwrap_or_else(|| "Downloads".into())
}

/// XDG_DOWNLOAD_DIR="$HOME/Lataukset" -> "Lataukset". None: not there, or not in the home folder.
fn downloads_in(user_dirs: &str) -> Option<String> {
    let line = user_dirs.lines().find_map(|l| l.trim().strip_prefix("XDG_DOWNLOAD_DIR="))?;
    let name = line.trim().trim_matches('"').strip_prefix("$HOME/")?.trim_end_matches('/');
    (!name.is_empty()).then(|| name.to_string())
}

/// Expands %NAME% the way Windows does, on any OS. Names that don't exist are
/// left exactly as written.
pub fn expand_env(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) if end > 0 => {
                let name = &after[..end];
                match env::var(name) {
                    Ok(value) => out.push_str(&value),
                    Err(_) => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            _ => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn default_download_dir() -> String {
    let home = env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_default();
    home.join(if cfg!(windows) { "Downloads".into() } else { linux_downloads() }).to_string_lossy().into_owned()
}

/// "bin\gallery-dl.exe" is relative to the Niffler folder, a bare name like
/// "gallery-dl" is looked up on PATH, and an absolute path is used as is.
pub fn resolve_tool(p: &str) -> PathBuf {
    let path = Path::new(p);
    if path.is_absolute() {
        path.to_path_buf()
    } else if p.contains('\\') || p.contains('/') {
        exe_dir().join(path)
    } else {
        path.to_path_buf()
    }
}

/// The log is a plain file because stdout belongs to Firefox in host mode.
pub fn log(msg: &str) {
    let dir = data_dir();
    let _ = fs::create_dir_all(&dir);
    let path = dir.join("niffler.log");
    // Kept from growing for good: past 1 MB the old one is set aside (replacing the one before it).
    if fs::metadata(&path).is_ok_and(|m| m.len() > 1 << 20) {
        let _ = fs::rename(&path, dir.join("niffler.old.log"));
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{msg}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_download_folder_has_its_own_name_on_linux() {
        let text = "# comment\nXDG_DESKTOP_DIR=\"$HOME/Työpöytä\"\nXDG_DOWNLOAD_DIR=\"$HOME/Lataukset\"\n";
        assert_eq!(downloads_in(text).as_deref(), Some("Lataukset"));
        assert_eq!(downloads_in("XDG_DOWNLOAD_DIR=\"$HOME/\""), None, "switched off: it points at the home folder");
        assert_eq!(downloads_in("XDG_DOWNLOAD_DIR=\"/mnt/dl\""), None);
        assert_eq!(downloads_in(""), None);
    }

    #[test]
    fn portable_flag_moves_settings_next_to_the_exe() {
        let dir = env::temp_dir().join(format!("niffler-portable-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(portable_settings_in(&dir), None, "no flag file: normal location");
        fs::write(dir.join("portable.txt"), "x").unwrap();
        assert_eq!(portable_settings_in(&dir), Some(dir.join("settings.toml")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn variables_expand_and_unknown_ones_stay() {
        env::set_var("NIFFLER_TEST_DIR", "C:\\Users\\someone");
        assert_eq!(expand_env(r"%NIFFLER_TEST_DIR%\Downloads"), r"C:\Users\someone\Downloads");
        assert_eq!(expand_env(r"D:\x\%NIFFLER_TEST_DIR%\y"), r"D:\x\C:\Users\someone\y");
        assert_eq!(expand_env(r"%NO_SUCH_VARIABLE_XYZ%\a"), r"%NO_SUCH_VARIABLE_XYZ%\a");
        assert_eq!(expand_env("100% sure"), "100% sure");
        assert_eq!(expand_env("%%"), "%%");
        assert_eq!(expand_env("plain"), "plain");
        assert_eq!(expand_env(""), "");
    }

    #[test]
    fn tools_are_found_the_way_the_settings_say() {
        assert_eq!(resolve_tool("gallery-dl"), Path::new("gallery-dl"), "bare name: looked up on PATH");
        assert_eq!(resolve_tool("bin/gallery-dl"), exe_dir().join("bin/gallery-dl"), "relative: next to niffler");
        assert!(resolve_tool("bin/gallery-dl").is_absolute());
    }

    #[test]
    fn linux_settings_live_in_the_xdg_config_folder() {
        use std::ffi::OsString;
        let os = |s: &str| Some(OsString::from(s));
        assert_eq!(linux_config_dir(None, os("/home/u")), PathBuf::from("/home/u/.config/niffler"));
        assert_eq!(linux_config_dir(os("/x/cfg"), os("/home/u")), PathBuf::from("/x/cfg/niffler"));
        assert_eq!(linux_config_dir(os(""), os("/home/u")), PathBuf::from("/home/u/.config/niffler"), "empty XDG is ignored");
    }

    #[test]
    fn folders_are_absolute_or_relative_to_the_niffler_folder() {
        let whole = if cfg!(windows) { r"C:\ffmpeg\bin" } else { "/opt/ffmpeg" };
        assert_eq!(resolve_dir(whole), PathBuf::from(whole));
        assert_eq!(resolve_dir("bin"), exe_dir().join("bin"));
    }

    #[test]
    fn the_windows_defaults_are_pinned() {
        assert_eq!(GALLERY_DL_WINDOWS, r"bin\gallery-dl.exe");
        assert_eq!(GALLERY_DL_LINUX, "gallery-dl");
    }
}
