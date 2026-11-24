use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct General {
    /// Which gallery-dl to run. "bin\gallery-dl.exe" is relative to the Niffler folder,
    /// a bare name like "gallery-dl" is looked up on PATH.
    pub gallery_dl: String,
    /// Where downloads go. gallery-dl adds its own sub-folders (site, artist, ...) below it.
    pub default_dir: String,
    /// Remember what was downloaded, so the next run of the same gallery only fetches what is new.
    pub use_archive: bool,
    /// Extra gallery-dl options, added to every download, e.g. "--sleep 1".
    pub extra_args: String,
}

impl Default for General {
    fn default() -> Self {
        General {
            gallery_dl: paths::GALLERY_DL_SETTING.into(),
            default_dir: paths::default_download_setting(),
            use_archive: true,
            extra_args: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub general: General,
}

impl Settings {
    /// Loads settings.toml, creating a commented starter file on first use.
    /// Niffler's own gallery-dl.conf is created next to it the same way.
    pub fn load() -> Result<Settings, String> {
        let path = paths::settings_path();
        if !path.exists() {
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            fs::write(&path, starter_file()).map_err(|e| format!("cannot create {}: {e}", path.display()))?;
        }
        let conf = paths::gallery_conf_path();
        if !conf.exists() {
            // best effort: gallery-dl works without it
            let _ = fs::write(&conf, GALLERY_CONF_STARTER);
        }
        let text = fs::read_to_string(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        toml::from_str(&text).map_err(|e| e.to_string())
    }

    /// The download folder with %VARIABLES% filled in (an empty setting means Downloads).
    pub fn download_dir(&self) -> String {
        let dir = self.general.default_dir.trim();
        if dir.is_empty() {
            paths::default_download_dir()
        } else {
            paths::expand_env(dir)
        }
    }
}

/// Splits on spaces, keeps "quoted parts" together. Backslashes are literal,
/// so Windows paths survive.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut has_token = false;
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                has_token = true;
            }
            c if c.is_whitespace() && !quoted => {
                if has_token {
                    out.push(std::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

/// What Niffler's own gallery-dl.conf starts as. gallery-dl reads JSON; logins and
/// tokens go under "extractor" -> the site's name.
const GALLERY_CONF_STARTER: &str = "{\n    \"extractor\": {}\n}\n";

fn starter_file() -> String {
    format!(
        r#"# Niffler settings. Save the file and the next download uses it.
# Paths use 'single quotes' so backslashes are taken literally.

[general]
# Relative paths are relative to the Niffler folder; a bare name is looked up on PATH.
gallery_dl = '{gallery_dl}'
{vars_note}
default_dir = '{downloads}'
use_archive = true          # true = remember what was downloaded, so re-running a gallery only fetches what is new
extra_args = ""             # extra gallery-dl options for every download, e.g. "--sleep 1"
"#,
        gallery_dl = paths::GALLERY_DL_SETTING,
        downloads = paths::default_download_setting(),
        vars_note = if cfg!(windows) {
            "# Folders can use Windows variables such as %USERPROFILE%, so no user name is stored here."
        } else {
            "# Folders can use variables such as %HOME%, so no user name is stored here."
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_starter_file_loads_and_says_what_the_defaults_say() {
        let s: Settings = toml::from_str(&starter_file()).unwrap();
        assert_eq!(s, Settings::default());
        assert!(s.general.use_archive);
        assert_eq!(s.general.extra_args, "");
    }

    #[test]
    fn missing_keys_fall_back_to_the_defaults() {
        let s: Settings = toml::from_str("[general]\ndefault_dir = \"D\"\n").unwrap();
        assert_eq!(s.general.default_dir, "D");
        assert!(s.general.use_archive);
        let empty: Settings = toml::from_str("").unwrap();
        assert_eq!(empty, Settings::default());
    }

    #[test]
    fn an_empty_folder_means_downloads_and_variables_expand() {
        let mut s = Settings::default();
        s.general.default_dir = "  ".into();
        assert_eq!(s.download_dir(), paths::default_download_dir());
        std::env::set_var("NIFFLER_TEST_HOME", "/home/someone");
        s.general.default_dir = "%NIFFLER_TEST_HOME%/Pics".into();
        assert_eq!(s.download_dir(), "/home/someone/Pics");
    }

    #[test]
    fn arguments_split_on_spaces_and_keep_quotes_together() {
        assert_eq!(split_args("--sleep 1 --filename \"a b.{extension}\""), vec!["--sleep", "1", "--filename", "a b.{extension}"]);
        assert_eq!(split_args(r"-c C:\Users\x\y.conf"), vec!["-c", r"C:\Users\x\y.conf"]);
        assert!(split_args("   ").is_empty());
        assert_eq!(split_args("\"\""), vec![""]);
    }

    #[test]
    fn the_gallery_conf_starter_is_valid_json() {
        let v: serde_json::Value = serde_json::from_str(GALLERY_CONF_STARTER).unwrap();
        assert!(v["extractor"].is_object());
    }
}
