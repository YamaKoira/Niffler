use crate::paths;
use serde::{Deserialize, Serialize};
use std::fs;
use toml_edit::{value, Array, ArrayOfTables, DocumentMut, Item, Table, Value};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct General {
    /// Which gallery-dl to run. "bin\gallery-dl.exe" is relative to the Niffler folder,
    /// a bare name like "gallery-dl" is looked up on PATH.
    pub gallery_dl: String,
    /// Where downloads go. gallery-dl adds its own sub-folders (site, artist, ...) below it,
    /// unless `flat_folders` is on.
    pub default_dir: String,
    /// Extra gallery-dl options, added to every download, e.g. "--sleep 1".
    pub extra_args: String,
    /// gallery-dl's file name format, e.g. "{id}_{num}.{extension}". Empty = gallery-dl's own default.
    pub filename: String,
    /// true = no sub-folders: every file goes directly into the download folder.
    pub flat_folders: bool,
    /// What a plain "Download" does with a Pixiv ugoira (animation): "auto" (small ones become an
    /// animated image, larger ones a video), "video", "image" or "zip" (keep the frames).
    /// "gif" is the older name of "image" and still works.
    pub ugoira: String,
    /// Which video format "video" means: "webm" or "mp4".
    pub ugoira_video: String,
    /// Which format "image" (an animated image) means: "apng" (full colour, saved as .png) or "gif".
    pub ugoira_image: String,
    /// "auto": an ugoira at most this many pixels on its longest side ...
    pub ugoira_small_size: u32,
    /// ... and with at most this many frames becomes an animated image; anything bigger a video.
    pub ugoira_small_frames: u32,
    /// The folder with ffmpeg, needed for ugoira. Relative = next to Niffler; empty = look on PATH.
    pub ffmpeg_dir: String,
    /// "Folder" shows the file in Yile (when it's installed) instead of Explorer / the file manager.
    pub use_yile: bool,
    /// false = leave out gallery-dl's site folder ("pixiv", "e621"...) and keep the rest (the artist, the tags...),
    /// so the download folder you choose holds the artists directly. No effect with `flat_folders`.
    pub site_folder: bool,
}

impl Default for General {
    fn default() -> Self {
        General {
            gallery_dl: paths::GALLERY_DL_SETTING.into(),
            default_dir: paths::default_download_setting(),
            extra_args: String::new(),
            filename: String::new(),
            flat_folders: false,
            ugoira: "auto".into(),
            ugoira_video: "webm".into(),
            ugoira_image: "apng".into(),
            ugoira_small_size: 500,
            ugoira_small_frames: 60,
            ffmpeg_dir: paths::FFMPEG_DIR_SETTING.into(),
            use_yile: false,
            site_folder: true,
        }
    }
}

/// One site rule. The first rule whose pattern matches the link decides.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Site {
    pub patterns: Vec<String>,
    /// Empty = the default folder.
    pub dir: String,
    pub args: String,
    /// true = this rule's flags are added on top of the default flags.
    pub inherit_args: bool,
    /// Empty = follow the general setting.
    pub filename: String,
    /// None = follow the general setting; Some(true/false) = this site decides.
    pub flat_folders: Option<bool>,
    /// None = follow the general setting; Some(true/false) = this site decides.
    pub site_folder: Option<bool>,
    /// Empty = follow the general setting; otherwise "auto", "video", "image" or "zip".
    pub ugoira: String,
}

impl Default for Site {
    fn default() -> Self {
        Site {
            patterns: vec![],
            dir: String::new(),
            args: String::new(),
            inherit_args: true,
            filename: String::new(),
            flat_folders: None,
            site_folder: None,
            ugoira: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Settings {
    pub general: General,
    pub site: Vec<Site>,
}

/// What a link resolves to after matching it against the site rules.
#[derive(Debug, PartialEq)]
pub struct Resolved {
    pub dir: String,
    pub flat: bool,
    /// Keep gallery-dl's site folder (only matters without `flat`).
    pub site_folder: bool,
    pub filename: String,
    pub args: Vec<String>,
    pub matched: Option<String>,
    /// "auto", "video", "image" or "zip": what a plain Download does with ugoira.
    pub ugoira: String,
    /// "webm" or "mp4": what "video" means.
    pub ugoira_video: String,
    /// "apng" or "gif": what "image" means.
    pub ugoira_image: String,
    /// "auto": the limits for an animated image (longest side in pixels, frames).
    pub ugoira_small_size: u32,
    pub ugoira_small_frames: u32,
}

/// What becomes of a Pixiv ugoira (animation).
#[derive(Debug, PartialEq)]
pub enum Ugoira {
    /// Keep the frames as a ZIP.
    Zip,
    /// A video: "webm" or "mp4".
    Video(String),
    /// An animated image: "apng" or "gif".
    Image(String),
    /// Small ones (at most `size` pixels on the longest side and `frames` frames) become
    /// `image`, everything else `video`.
    Auto { video: String, image: String, size: u32, frames: u32 },
}

impl Resolved {
    /// `choice` is what was picked in the menu ("video", "image", or "" = the default for this link).
    pub fn ugoira_plan(&self, choice: &str) -> Ugoira {
        let pick = if choice.is_empty() { self.ugoira.as_str() } else { choice };
        match pick {
            "zip" => Ugoira::Zip,
            "image" | "gif" => Ugoira::Image(self.ugoira_image.clone()),
            "video" => Ugoira::Video(self.ugoira_video.clone()),
            _ => Ugoira::Auto {
                video: self.ugoira_video.clone(),
                image: self.ugoira_image.clone(),
                size: self.ugoira_small_size,
                frames: self.ugoira_small_frames,
            },
        }
    }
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

    /// Everything that applies to one link: folder, flags, file names.
    pub fn resolve(&self, url: &str) -> Resolved {
        let g = &self.general;
        let lower = url.to_lowercase();
        let matched = self
            .site
            .iter()
            .find_map(|site| site.patterns.iter().find(|p| wildcard(&p.to_lowercase(), &lower)).map(|p| (site, p)));
        match matched {
            Some((site, pattern)) => {
                let dir = if site.dir.trim().is_empty() { &g.default_dir } else { &site.dir };
                let mut args = if site.inherit_args { split_args(&g.extra_args) } else { vec![] };
                args.extend(split_args(&site.args));
                let filename = if site.filename.trim().is_empty() { &g.filename } else { &site.filename };
                Resolved {
                    dir: expand_dir(dir),
                    flat: site.flat_folders.unwrap_or(g.flat_folders),
                    site_folder: site.site_folder.unwrap_or(g.site_folder),
                    filename: filename.trim().to_string(),
                    args,
                    matched: Some(pattern.clone()),
                    ugoira: if site.ugoira.is_empty() { g.ugoira.clone() } else { site.ugoira.clone() },
                    ugoira_video: g.ugoira_video.clone(),
                    ugoira_image: g.ugoira_image.clone(),
                    ugoira_small_size: g.ugoira_small_size,
                    ugoira_small_frames: g.ugoira_small_frames,
                }
            }
            None => Resolved {
                dir: expand_dir(&g.default_dir),
                flat: g.flat_folders,
                site_folder: g.site_folder,
                filename: g.filename.trim().to_string(),
                args: split_args(&g.extra_args),
                matched: None,
                ugoira: g.ugoira.clone(),
                ugoira_video: g.ugoira_video.clone(),
                ugoira_image: g.ugoira_image.clone(),
                ugoira_small_size: g.ugoira_small_size,
                ugoira_small_frames: g.ugoira_small_frames,
            },
        }
    }
}

/// A folder setting with %VARIABLES% filled in (empty means Downloads).
fn expand_dir(setting: &str) -> String {
    let dir = setting.trim();
    if dir.is_empty() {
        paths::default_download_dir()
    } else {
        paths::expand_env(dir)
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

/// `*` and `?` wildcards, nothing else.
pub fn wildcard(pat: &str, text: &str) -> bool {
    let p: Vec<char> = pat.chars().collect();
    let t: Vec<char> = text.chars().collect();
    let (mut pi, mut ti) = (0, 0);
    let (mut star, mut mark) = (None, 0);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

// ---------------------------------------------------------------- saving
//
// The settings page sends the whole settings object. We do NOT regenerate the
// file: we edit the current file in place, so your comments, spacing and any
// keys the page doesn't know about survive.

/// What `ugoira` may be ("gif" is the older name of "image").
const UGOIRA_CHOICES: [&str; 5] = ["auto", "video", "image", "gif", "zip"];

fn check(settings: &Settings) -> Result<(), String> {
    let bad = |s: &str| s.contains('\n') || s.contains('\r');
    let g = &settings.general;
    if g.default_dir.trim().is_empty() {
        return Err("The default download folder can't be empty.".into());
    }
    for (name, v) in [
        ("gallery-dl path", &g.gallery_dl),
        ("default folder", &g.default_dir),
        ("default flags", &g.extra_args),
        ("file name format", &g.filename),
    ] {
        if bad(v) {
            return Err(format!("The {name} can't contain line breaks."));
        }
    }
    if !UGOIRA_CHOICES.contains(&g.ugoira.as_str()) {
        return Err("Ugoira must be auto, video, image or zip.".into());
    }
    if !["mp4", "webm"].contains(&g.ugoira_video.as_str()) {
        return Err("The ugoira video format must be webm or mp4.".into());
    }
    if !["apng", "gif"].contains(&g.ugoira_image.as_str()) {
        return Err("The ugoira animated image format must be apng or gif.".into());
    }
    if g.ugoira_small_size == 0 || g.ugoira_small_frames == 0 {
        return Err("The small ugoira limits (ugoira_small_size, ugoira_small_frames) must be above 0.".into());
    }
    if bad(&g.ffmpeg_dir) {
        return Err("The ffmpeg folder can't contain line breaks.".into());
    }
    for (i, site) in settings.site.iter().enumerate() {
        let n = i + 1;
        if !site.ugoira.is_empty() && !UGOIRA_CHOICES.contains(&site.ugoira.as_str()) {
            return Err(format!("Site #{n}: ugoira must be auto, video, image or zip."));
        }
        if site.patterns.is_empty() || site.patterns.iter().any(|p| p.trim().is_empty()) {
            return Err(format!("Site #{n} needs at least one pattern (and no empty ones)."));
        }
        if bad(&site.dir) || bad(&site.args) || bad(&site.filename) || site.patterns.iter().any(|p| bad(p)) {
            return Err(format!("Site #{n} contains a line break."));
        }
    }
    Ok(())
}

/// Sets a key, but leaves the line exactly as the user wrote it when nothing changed,
/// and keeps a trailing comment when it did.
fn set_value(t: &mut Table, key: &str, new: Value, same: bool) {
    if same {
        return;
    }
    let mut v = new;
    if let Some(old) = t.get(key).and_then(Item::as_value) {
        *v.decor_mut() = old.decor().clone();
    }
    t[key] = Item::Value(v);
}

fn set_str(t: &mut Table, key: &str, val: &str) {
    set_value(t, key, Value::from(val), t.get(key).and_then(Item::as_str) == Some(val));
}

fn set_int(t: &mut Table, key: &str, val: u32) {
    set_value(t, key, Value::from(val as i64), t.get(key).and_then(Item::as_integer) == Some(val as i64));
}

fn set_bool(t: &mut Table, key: &str, val: bool) {
    set_value(t, key, Value::from(val), t.get(key).and_then(Item::as_bool) == Some(val));
}

/// Writes the value, or removes the key when the value is empty.
fn set_or_remove(t: &mut Table, key: &str, val: &str) {
    if val.trim().is_empty() {
        t.remove(key);
    } else {
        set_str(t, key, val);
    }
}

/// Pure text-in, text-out, so it can be tested without touching any file.
pub fn apply(current: &str, new: &Settings) -> Result<String, String> {
    let mut doc: DocumentMut = current
        .parse()
        .map_err(|e| format!("settings.toml is not valid TOML, so it was left untouched: {e}"))?;

    if !doc.contains_key("general") {
        doc["general"] = Item::Table(Table::new());
    }
    let general = doc["general"].as_table_mut().ok_or("[general] in settings.toml is not a table")?;
    let g = &new.general;
    set_str(general, "gallery_dl", &g.gallery_dl);
    set_str(general, "default_dir", &g.default_dir);
    set_str(general, "extra_args", &g.extra_args);
    // These keys are only written when they are already in the file or differ from the
    // default, so saving never adds lines you didn't ask for.
    let d = General::default();
    if general.contains_key("filename") || g.filename != d.filename {
        set_str(general, "filename", &g.filename);
    }
    if general.contains_key("flat_folders") || g.flat_folders != d.flat_folders {
        set_bool(general, "flat_folders", g.flat_folders);
    }
    if general.contains_key("ugoira") || g.ugoira != d.ugoira {
        set_str(general, "ugoira", &g.ugoira);
    }
    if general.contains_key("ugoira_video") || g.ugoira_video != d.ugoira_video {
        set_str(general, "ugoira_video", &g.ugoira_video);
    }
    if general.contains_key("ugoira_image") || g.ugoira_image != d.ugoira_image {
        set_str(general, "ugoira_image", &g.ugoira_image);
    }
    if general.contains_key("ugoira_small_size") || g.ugoira_small_size != d.ugoira_small_size {
        set_int(general, "ugoira_small_size", g.ugoira_small_size);
    }
    if general.contains_key("ugoira_small_frames") || g.ugoira_small_frames != d.ugoira_small_frames {
        set_int(general, "ugoira_small_frames", g.ugoira_small_frames);
    }
    if general.contains_key("ffmpeg_dir") || g.ffmpeg_dir != d.ffmpeg_dir {
        set_str(general, "ffmpeg_dir", &g.ffmpeg_dir);
    }
    if general.contains_key("site_folder") || g.site_folder != d.site_folder {
        set_bool(general, "site_folder", g.site_folder);
    }
    if general.contains_key("use_yile") || g.use_yile != d.use_yile {
        set_bool(general, "use_yile", g.use_yile);
    }

    if new.site.is_empty() {
        doc.remove("site");
    } else {
        if !doc.contains_key("site") {
            doc["site"] = Item::ArrayOfTables(ArrayOfTables::new());
        }
        let sites = doc["site"].as_array_of_tables_mut().ok_or("'site' in settings.toml is not a list of [[site]] tables")?;
        for (i, site) in new.site.iter().enumerate() {
            if i >= sites.len() {
                sites.push(Table::new());
            }
            let t = sites.get_mut(i).expect("just ensured it exists");
            let wanted: Vec<&str> = site.patterns.iter().map(|p| p.trim()).collect();
            let unchanged = t
                .get("patterns")
                .and_then(Item::as_array)
                .map(|a| a.iter().map(|v| v.as_str().unwrap_or("")).eq(wanted.iter().copied()))
                .unwrap_or(false);
            if !unchanged {
                let mut patterns = Array::new();
                for p in &wanted {
                    patterns.push(*p);
                }
                let mut v = Value::from(patterns);
                if let Some(old) = t.get("patterns").and_then(Item::as_value) {
                    *v.decor_mut() = old.decor().clone();
                }
                t["patterns"] = Item::Value(v);
            }
            set_or_remove(t, "dir", &site.dir);
            set_or_remove(t, "args", &site.args);
            set_or_remove(t, "filename", &site.filename);
            set_or_remove(t, "ugoira", &site.ugoira);
            for (key, choice) in [("flat_folders", site.flat_folders), ("site_folder", site.site_folder)] {
                match choice {
                    None => {
                        t.remove(key); // absent = follow the general setting
                    }
                    Some(b) => set_bool(t, key, b),
                }
            }
            if site.inherit_args {
                t.remove("inherit_args"); // true is the default
            } else if t.get("inherit_args").and_then(Item::as_bool) != Some(false) {
                t["inherit_args"] = value(false);
            }
        }
        while sites.len() > new.site.len() {
            sites.remove(sites.len() - 1);
        }
    }
    Ok(doc.to_string())
}

/// Validates, edits settings.toml in place, keeps a backup in the Niffler data folder.
pub fn save(new: &Settings) -> Result<(), String> {
    check(new)?;
    let path = paths::settings_path();
    let current = match fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => starter_file(),
        // It's there but can't be read right now: a fresh one written over it would lose your comments.
        Err(e) => return Err(format!("cannot read {}: {e}", path.display())),
    };
    let updated = apply(&current, new)?;
    // Never write something we couldn't read back.
    toml::from_str::<Settings>(&updated).map_err(|e| format!("internal error, nothing saved: {e}"))?;

    if path.exists() {
        let _ = fs::create_dir_all(paths::data_dir());
        let _ = fs::copy(&path, paths::data_dir().join("settings.backup.toml"));
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, updated).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| format!("cannot replace {}: {e}", path.display()))
}

/// What Niffler's own gallery-dl.conf starts as. gallery-dl reads JSON; logins and
/// tokens go under "extractor" -> the site's name.
const GALLERY_CONF_STARTER: &str = "{\n    \"extractor\": {}\n}\n";

fn starter_file() -> String {
    format!(
        r#"# Niffler settings. Save the file and the next download uses it.
# Paths use 'single quotes' so backslashes are taken literally.
# The Niffler settings page (toolbar icon, Settings tab) edits this file and keeps your comments.

[general]
# Relative paths are relative to the Niffler folder; a bare name is looked up on PATH.
gallery_dl = '{gallery_dl}'
{vars_note}
default_dir = '{downloads}'
extra_args = ""             # extra gallery-dl options for every download, e.g. "--sleep 1"
# filename = ""             # gallery-dl file name format, e.g. "{{id}}_{{num}}.{{extension}}" (empty = gallery-dl's default)
# flat_folders = false      # true = no sub-folders: everything goes directly into the download folder
# site_folder = true       # false = leave out gallery-dl's site folder (pixiv, e621 ...) and keep the artist folder
# ugoira = "auto"           # what a plain Download does with a Pixiv ugoira (animation): "auto" (small = animated image, larger = video), "video", "image" or "zip" (keep the frames)
# ugoira_video = "webm"     # which video format "video" means: "webm" or "mp4"
# ugoira_image = "apng"     # which animated image "image" means: "apng" (full colour, saved as .png) or "gif"
# ugoira_small_size = 500   # "auto": at most this many pixels on the longest side ...
# ugoira_small_frames = 60  # ... and this many frames makes an animated image, anything bigger a video
# ffmpeg_dir = '{ffmpeg_dir}'   # where ffmpeg is, for ugoira: relative to the Niffler folder; empty = look on PATH

# Site rules: the first rule whose pattern matches the link wins. Patterns match the whole
# link, * = anything, ? = one character. Example:
# [[site]]
# patterns = ["*pixiv.net*"]
# dir = '{example_dir}'
# args = "--sleep 2"
"#,
        gallery_dl = paths::GALLERY_DL_SETTING,
        ffmpeg_dir = paths::FFMPEG_DIR_SETTING,
        downloads = paths::default_download_setting(),
        example_dir = if cfg!(windows) { r"%USERPROFILE%\Pictures\Pixiv" } else { "%HOME%/Pictures/Pixiv" },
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

    fn site(patterns: &[&str]) -> Site {
        Site { patterns: patterns.iter().map(|s| s.to_string()).collect(), ..Site::default() }
    }

    #[test]
    fn the_starter_file_loads_and_says_what_the_defaults_say() {
        let s: Settings = toml::from_str(&starter_file()).unwrap();
        assert_eq!(s, Settings::default());
        assert_eq!(s.general.extra_args, "");
        assert!(s.site.is_empty(), "the example rule is commented out");
    }

    #[test]
    fn missing_keys_fall_back_to_the_defaults() {
        let s: Settings = toml::from_str("[general]\ndefault_dir = \"D\"\n").unwrap();
        assert_eq!(s.general.default_dir, "D");
        let empty: Settings = toml::from_str("").unwrap();
        assert_eq!(empty, Settings::default());
    }

    #[test]
    fn a_0_1_0_settings_file_still_loads() {
        let old = "[general]\ngallery_dl = 'gallery-dl'\ndefault_dir = '%HOME%/Downloads'\nuse_archive = true\nextra_args = \"--sleep 1\"\n";
        let s: Settings = toml::from_str(old).unwrap();
        assert_eq!(s.general.extra_args, "--sleep 1");
        assert!(s.site.is_empty());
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

    #[test]
    fn wildcards_match_the_whole_link() {
        assert!(wildcard("*pixiv.net*", "https://www.pixiv.net/en/artworks/1"));
        assert!(wildcard("https://x.test/?", "https://x.test/a"));
        assert!(!wildcard("https://x.test/?", "https://x.test/ab"));
        assert!(!wildcard("pixiv.net", "https://www.pixiv.net/"), "no stars: must match everything");
        assert!(wildcard("*", ""));
        assert!(wildcard("a**", "a"));
        assert!(!wildcard("*.png", "https://x.test/a.png?x=1"));
    }

    #[test]
    fn the_first_matching_rule_wins_and_decides_everything() {
        std::env::set_var("NIFFLER_TEST_PICS", "/home/p");
        let mut s = Settings::default();
        s.general.default_dir = "/dl".into();
        s.general.extra_args = "--sleep 1".into();
        s.general.filename = "{id}.{extension}".into();
        let mut first = site(&["*pixiv.net*", "*fanbox.cc*"]);
        first.dir = "%NIFFLER_TEST_PICS%/Pixiv".into();
        first.args = "--cookies-from-browser firefox".into();
        first.flat_folders = Some(true);
        let mut second = site(&["*pixiv*"]);
        second.dir = "/never".into();
        s.site = vec![first, second];

        let r = s.resolve("https://WWW.Pixiv.net/en/artworks/1");
        assert_eq!(r.dir, "/home/p/Pixiv");
        assert_eq!(r.args, ["--sleep", "1", "--cookies-from-browser", "firefox"], "default flags come first");
        assert!(r.flat);
        assert_eq!(r.filename, "{id}.{extension}", "no site filename: follows the general one");
        assert_eq!(r.matched.as_deref(), Some("*pixiv.net*"));

        let other = s.resolve("https://example.org/gallery/1");
        assert_eq!(other.dir, "/dl");
        assert_eq!(other.args, ["--sleep", "1"]);
        assert!(!other.flat);
        assert_eq!(other.matched, None);
    }

    #[test]
    fn a_rule_can_start_from_scratch_and_override_the_file_name() {
        let mut s = Settings::default();
        s.general.extra_args = "--sleep 1".into();
        s.general.filename = "{id}.{extension}".into();
        let mut rule = site(&["*x.test*"]);
        rule.inherit_args = false;
        rule.args = "--no-mtime".into();
        rule.filename = " {filename}.{extension} ".into();
        s.site = vec![rule];
        let r = s.resolve("https://x.test/a");
        assert_eq!(r.args, ["--no-mtime"]);
        assert_eq!(r.filename, "{filename}.{extension}");
        assert_eq!(r.dir, expand_dir(&s.general.default_dir), "no folder in the rule: the default one");
    }

    #[test]
    fn ugoira_follows_the_menu_choice_then_the_site_then_the_general_setting() {
        let mut s = Settings::default();
        let auto = Ugoira::Auto { video: "webm".into(), image: "apng".into(), size: 500, frames: 60 };
        let plain = s.resolve("https://x.test/a");
        assert_eq!(plain.ugoira_plan(""), auto, "default: Niffler decides, webm or APNG");
        assert_eq!(plain.ugoira_plan("video"), Ugoira::Video("webm".into()));
        assert_eq!(plain.ugoira_plan("image"), Ugoira::Image("apng".into()));
        assert_eq!(plain.ugoira_plan("gif"), Ugoira::Image("apng".into()), "older add-on: GIF entry = animated image");
        s.general.ugoira_video = "mp4".into();
        s.general.ugoira_image = "gif".into();
        assert_eq!(s.resolve("https://x.test/a").ugoira_plan("video"), Ugoira::Video("mp4".into()));
        assert_eq!(s.resolve("https://x.test/a").ugoira_plan("image"), Ugoira::Image("gif".into()));
        s.general.ugoira = "zip".into();
        assert_eq!(s.resolve("https://x.test/a").ugoira_plan(""), Ugoira::Zip);
        assert_eq!(s.resolve("https://x.test/a").ugoira_plan("image"), Ugoira::Image("gif".into()), "a menu choice beats the default");
        let mut rule = site(&["*pixiv.net*"]);
        rule.ugoira = "video".into();
        s.site = vec![rule];
        assert_eq!(s.resolve("https://www.pixiv.net/en/artworks/1").ugoira_plan(""), Ugoira::Video("mp4".into()), "the site rule beats the general default");
        assert_eq!(s.resolve("https://other.test/").ugoira_plan(""), Ugoira::Zip);
    }

    #[test]
    fn ugoira_settings_are_saved_and_validated() {
        let mut s: Settings = toml::from_str(HAND_WRITTEN).unwrap();
        let untouched = apply(HAND_WRITTEN, &s).unwrap();
        assert!(!untouched.contains("ugoira") && !untouched.contains("ffmpeg_dir"), "defaults are not written");
        s.general.ugoira = "image".into();
        s.general.ugoira_video = "mp4".into();
        s.general.ugoira_image = "gif".into();
        s.general.ugoira_small_size = 320;
        s.site[0].ugoira = "zip".into();
        let out = apply(HAND_WRITTEN, &s).unwrap();
        assert!(out.contains("ugoira_small_size = 320") && !out.contains("ugoira_small_frames"), "{out}");
        assert_eq!(toml::from_str::<Settings>(&out).unwrap(), s);
        assert!(check(&s).is_ok());
        s.general.ugoira = "gif".into();
        assert!(check(&s).is_ok(), "the older name still loads");
        s.general.ugoira = "avi".into();
        assert!(check(&s).unwrap_err().contains("auto, video, image or zip"));
        s.general.ugoira = "auto".into();
        s.general.ugoira_video = "mov".into();
        assert!(check(&s).unwrap_err().contains("webm or mp4"));
        s.general.ugoira_video = "webm".into();
        s.general.ugoira_image = "webp".into();
        assert!(check(&s).unwrap_err().contains("apng or gif"));
        s.general.ugoira_image = "apng".into();
        s.general.ugoira_small_frames = 0;
        assert!(check(&s).unwrap_err().contains("above 0"));
        s.general.ugoira_small_frames = 60;
        s.site[0].ugoira = "x".into();
        assert!(check(&s).unwrap_err().contains("Site #1"));
    }

    #[test]
    fn an_empty_folder_means_downloads_and_variables_expand() {
        assert_eq!(expand_dir("  "), paths::default_download_dir());
        std::env::set_var("NIFFLER_TEST_HOME", "/home/someone");
        assert_eq!(expand_dir("%NIFFLER_TEST_HOME%/Pics"), "/home/someone/Pics");
    }

    const HAND_WRITTEN: &str = r#"# my own notes
[general]
gallery_dl = 'gallery-dl'   # from pacman
default_dir = '/dl'
extra_args = ""
filename = "{id}.{extension}"  # keep this

# Site rules
[[site]]
patterns = ["*a.test*"]  # first
dir = '/a'
"#;

    #[test]
    fn saving_without_changes_leaves_the_file_byte_for_byte() {
        let s: Settings = toml::from_str(HAND_WRITTEN).unwrap();
        assert_eq!(apply(HAND_WRITTEN, &s).unwrap(), HAND_WRITTEN);
    }

    #[test]
    fn saving_a_change_keeps_comments_and_other_lines() {
        let mut s: Settings = toml::from_str(HAND_WRITTEN).unwrap();
        s.general.default_dir = "/new".into();
        s.general.filename = "{num}.{extension}".into();
        s.site[0].ugoira = "gif".into();
        let out = apply(HAND_WRITTEN, &s).unwrap();
        assert!(out.contains("# my own notes"));
        assert!(out.contains("gallery_dl = 'gallery-dl'   # from pacman"), "untouched lines stay exactly as written");
        assert!(out.contains("default_dir = \"/new\""));
        assert!(out.contains("filename = \"{num}.{extension}\"  # keep this"), "a trailing comment survives a change");
        assert!(out.contains("# Site rules"));
        assert!(out.contains("patterns = [\"*a.test*\"]  # first"));
        let back: Settings = toml::from_str(&out).unwrap();
        assert_eq!(back, s, "what was saved reads back identically");
    }

    #[test]
    fn rules_can_be_added_changed_reordered_and_removed() {
        let mut s: Settings = toml::from_str(HAND_WRITTEN).unwrap();
        let mut b = site(&["*b.test*", "*c.test*"]);
        b.args = "--sleep 2".into();
        b.inherit_args = false;
        b.flat_folders = Some(true);
        b.filename = "{id}.{extension}".into();
        s.site.push(b);
        let out = apply(HAND_WRITTEN, &s).unwrap();
        assert_eq!(toml::from_str::<Settings>(&out).unwrap(), s);
        assert!(out.contains("inherit_args = false"));

        s.site.reverse();
        let out2 = apply(&out, &s).unwrap();
        assert_eq!(toml::from_str::<Settings>(&out2).unwrap(), s);

        s.site.clear();
        let out3 = apply(&out2, &s).unwrap();
        assert!(!out3.contains("[[site]]"));
        assert_eq!(toml::from_str::<Settings>(&out3).unwrap(), s);

        // a rule that goes back to "follow the general setting" loses those keys
        let mut s2: Settings = toml::from_str(&out).unwrap();
        s2.site[1].flat_folders = None;
        s2.site[1].filename = String::new();
        s2.site[1].inherit_args = true;
        let out4 = apply(&out, &s2).unwrap();
        assert!(!out4.contains("flat_folders"));
        assert!(!out4.contains("inherit_args"));
    }

    #[test]
    fn optional_general_keys_are_not_added_unless_they_differ() {
        let mut s = Settings::default();
        let bare = "[general]\ngallery_dl = 'gallery-dl'\ndefault_dir = 'D'\nextra_args = \"\"\n";
        s.general.gallery_dl = "gallery-dl".into();
        s.general.default_dir = "D".into();
        let out = apply(bare, &s).unwrap();
        assert!(!out.contains("filename") && !out.contains("flat_folders") );
        s.general.flat_folders = true;
        assert!(apply(bare, &s).unwrap().contains("flat_folders = true"));
    }

    #[test]
    fn broken_files_and_bad_settings_are_refused() {
        let s = Settings::default();
        assert!(apply("[general\nbroken", &s).unwrap_err().contains("left untouched"));
        assert!(apply("general = 3", &s).is_err());
        assert!(check(&s).is_ok());

        let mut empty_dir = Settings::default();
        empty_dir.general.default_dir = "  ".into();
        assert!(check(&empty_dir).unwrap_err().contains("can't be empty"));

        let mut newline = Settings::default();
        newline.general.filename = "a\nb".into();
        assert!(check(&newline).unwrap_err().contains("line breaks"));

        let mut no_pattern = Settings::default();
        no_pattern.site = vec![Site::default()];
        assert!(check(&no_pattern).unwrap_err().contains("Site #1 needs"));
        no_pattern.site = vec![site(&["*a*", " "])];
        assert!(check(&no_pattern).is_err());
        no_pattern.site = vec![Site { dir: "a\r\nb".into(), ..site(&["*a*"]) }];
        assert!(check(&no_pattern).unwrap_err().contains("line break"));
    }
}
