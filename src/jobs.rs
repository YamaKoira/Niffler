//! Download jobs: creating them, running gallery-dl, counting what it saves, killing it,
//! remembering history. History lives in data\history.json. Several Niffler processes can
//! touch it at once (one per running download), so every change goes through a lock file.
//!
//! A running download also holds a lock of its own (data\job-N.alive). The system lets go of it when that
//! process ends, however it ends, so a download cut off by a restart or a crash is noticed and doesn't stay
//! "downloading" for good.

use crate::paths;
use crate::settings::{Resolved, Settings, Ugoira};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const MAX_HISTORY: usize = 200;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Job {
    pub id: u32,
    pub url: String,
    pub dir: String,
    /// The pattern of the per-site rule that matched ("" = none, the general settings).
    pub rule: String,
    /// What was picked in the menu for Pixiv ugoira: "video", "image" ("gif" from older add-ons), or "" = the default for this link.
    pub ugoira: String,
    /// queued | running | done | error | cancelled
    pub status: String,
    /// What the popup shows: "30 so far..." while running, a summary when finished.
    pub progress: String,
    /// Files gallery-dl saved, and files it skipped because you already had them.
    pub saved: u32,
    pub skipped: u32,
    /// The last file that was saved ("" if none yet).
    pub last: String,
    /// What "Open" opens: the first file saved, or, if every file was skipped (you had them all), the first of those.
    pub first: String,
    pub error: String,
    /// A friendly remark on a finished download (nothing new, nothing found).
    pub note: String,
    pub pid: u32,
    /// When it was put in the list (0 in old history).
    pub queued: u64,
    pub started: u64,
    pub finished: u64,
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct History {
    next_id: u32,
    jobs: Vec<Job>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ---------- history file ----------

fn history_path() -> PathBuf {
    paths::data_dir().join("history.json")
}

/// For looking only. Being replaced this very moment (another download reporting its progress) can make it
/// unreadable for an instant: tried again a few times, so a job is never "not there" by accident.
fn read_history() -> History {
    for _ in 0..8 {
        match fs::read_to_string(history_path()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => break,
            Ok(t) => {
                if let Ok(h) = serde_json::from_str(&t) {
                    return h;
                }
            }
            Err(_) => {}
        }
        thread::sleep(Duration::from_millis(15));
    }
    History::default()
}

/// The read inside the lock. A history that exists but can't be read right now (a virus
/// scanner holding it, a half-finished replace) is tried again instead of being taken as
/// empty, which would write an empty history back and lose every job. One that stays
/// unreadable is kept aside as history.json.bad, never silently overwritten.
fn read_history_locked() -> History {
    let path = history_path();
    for _ in 0..20 {
        match fs::read_to_string(&path) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return History::default(),
            Ok(t) => match serde_json::from_str(&t) {
                Ok(h) => return h,
                Err(_) if t.trim().is_empty() => {}
                Err(_) => break, // really broken, not just busy
            },
            Err(_) => {}
        }
        thread::sleep(Duration::from_millis(25));
    }
    if path.exists() {
        paths::log("history.json could not be read; kept as history.json.bad and started a new one");
        let _ = fs::rename(&path, path.with_extension("json.bad"));
    }
    History::default()
}

fn write_history(h: &History) {
    let path = history_path();
    let tmp = path.with_extension("json.tmp");
    if let Ok(text) = serde_json::to_string_pretty(h) {
        if fs::write(&tmp, text).is_ok() {
            // Windows refuses to replace a file someone has open without sharing; try a few times.
            for _ in 0..20 {
                if fs::rename(&tmp, &path).is_ok() {
                    return;
                }
                thread::sleep(Duration::from_millis(25));
            }
            paths::log("could not update history.json (in use?)");
            let _ = fs::remove_file(&tmp);
        }
    }
}

/// Lock, read, change, write, unlock.
fn with_history<R>(f: impl FnOnce(&mut History) -> R) -> R {
    let dir = paths::data_dir();
    let _ = fs::create_dir_all(&dir);
    // A lock of the system's own: it waits as long as it has to (a sleeping hard disk takes seconds to answer, and
    // giving up then would lose the other one's change) and can't be left behind by a crash.
    let lock = open_lock(&dir.join("history.oslock"));
    if let Ok(l) = &lock {
        let _ = l.lock();
    }
    let mut history = read_history_locked();
    let result = f(&mut history);
    write_history(&history);
    drop(lock);
    result
}

fn open_lock(path: &Path) -> io::Result<fs::File> {
    OpenOptions::new().read(true).write(true).create(true).truncate(false).open(path)
}

/// The jobs, newest last. Ones whose process is gone are marked as failed first.
pub fn list() -> Vec<Job> {
    let jobs = read_history().jobs;
    if !jobs.iter().any(is_lost) {
        return jobs;
    }
    with_history(|h| {
        for j in h.jobs.iter_mut().filter(|j| is_lost(j)) {
            j.status = "error".into();
            j.error = CUT_OFF.into();
            j.pid = 0;
            j.finished = now();
        }
        h.jobs.clone()
    })
}

// ---------- is it really still going? ----------

const CUT_OFF: &str = "This download was cut off before it was done (the computer was shut down or restarted, or Niffler was stopped). Retry starts it again.";
/// How long a job may wait for its process to start.
const START_WITHIN: u64 = 60;

fn alive_path(id: u32) -> PathBuf {
    paths::data_dir().join(format!("job-{id}.alive"))
}

/// Held by the process that runs a download, from start to end.
struct Alive(fs::File, PathBuf);

impl Alive {
    fn hold(id: u32) -> Option<Alive> {
        let _ = fs::create_dir_all(paths::data_dir());
        let path = alive_path(id);
        let file = open_lock(&path).ok()?;
        file.lock().ok()?;
        Some(Alive(file, path))
    }
}

impl Drop for Alive {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.1);
        let _ = self.0.unlock();
    }
}

/// Whether the process that runs this job is still there.
fn runner_alive(id: u32) -> bool {
    match OpenOptions::new().read(true).write(true).open(alive_path(id)) {
        Err(e) => e.kind() != io::ErrorKind::NotFound,
        Ok(f) => f.try_lock().is_err(),
    }
}

/// Lock files left behind by downloads that were cut off.
fn sweep_locks(mine: u32) {
    let Ok(rd) = fs::read_dir(paths::data_dir()) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let id = name.strip_prefix("job-").and_then(|n| n.strip_suffix(".alive")).and_then(|n| n.parse::<u32>().ok());
        if id.is_some_and(|id| id != mine && !runner_alive(id)) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// "Queued" or "running" in the history, but nobody is working on it.
fn is_lost(j: &Job) -> bool {
    let since = |t: u64| now().saturating_sub(t);
    let overdue = match j.status.as_str() {
        "queued" => since(j.queued) > START_WITHIN,
        "running" => since(j.started) > 10,
        _ => false,
    };
    overdue && !runner_alive(j.id)
}

/// The background process couldn't even be started.
pub fn could_not_start(id: u32, why: &str) {
    fail(id, format!("could not start the download: {why}"));
}

pub fn get(id: u32) -> Option<Job> {
    read_history().jobs.into_iter().find(|j| j.id == id)
}

fn create(url: &str, dir: &str, rule: &str, ugoira: &str) -> Job {
    with_history(|h| {
        h.next_id = h.next_id.max(1);
        let job = Job { id: h.next_id, url: url.into(), dir: dir.into(), rule: rule.into(), ugoira: ugoira.into(), status: "queued".into(), queued: now(), ..Job::default() };
        h.next_id += 1;
        h.jobs.push(job.clone());
        if h.jobs.len() > MAX_HISTORY {
            let extra = h.jobs.len() - MAX_HISTORY;
            h.jobs.drain(0..extra);
        }
        job
    })
}

fn update(id: u32, f: impl FnOnce(&mut Job)) {
    with_history(|h| {
        if let Some(job) = h.jobs.iter_mut().find(|j| j.id == id) {
            f(job);
        }
    });
}

/// The "Clear downloads" button: forgets everything that is no longer active.
pub fn clear_finished() -> usize {
    with_history(|h| {
        let before = h.jobs.len();
        h.jobs.retain(|j| j.status == "queued" || j.status == "running");
        before - h.jobs.len()
    })
}

// ---------- starting, killing ----------

pub struct Started {
    pub job: Job,
}

pub fn is_http_url(u: &str) -> bool {
    let l = u.trim().to_ascii_lowercase();
    l.starts_with("http://") || l.starts_with("https://")
}

/// Records a queued job. The caller then runs it (CLI) or hands it to a background runner (Firefox).
pub fn start(url: &str, ugoira: &str) -> Result<Started, String> {
    let url = url.trim();
    if !is_http_url(url) {
        return Err("not an http(s) URL".into());
    }
    if !["", "video", "image", "gif"].contains(&ugoira) {
        return Err("ugoira must be video or image".into());
    }
    let settings = Settings::load().map_err(|e| format!("settings.toml: {e}"))?;
    let r = settings.resolve(url);
    Ok(Started { job: create(url, &r.dir, r.matched.as_deref().unwrap_or(""), ugoira) })
}

/// The Retry button: starts a failed or cancelled download again (same link, same ugoira
/// choice, today's settings) and takes the old one off the list, so it is replaced rather
/// than doubled. Files you already have are skipped as usual. The caller runs the new job.
pub fn retry(id: u32) -> Result<Started, String> {
    let old = get(id).ok_or_else(|| format!("no job #{id}"))?;
    if old.status != "error" && old.status != "cancelled" {
        return Err(format!("job #{id} is {}, only a failed or cancelled download can be retried", old.status));
    }
    let started = start(&old.url, &old.ugoira)?;
    with_history(|h| h.jobs.retain(|j| j.id != id));
    Ok(started)
}

/// Kill = stop gallery-dl *and* everything it started.
pub fn cancel(id: u32) -> Result<(), String> {
    let pid = with_history(|h| match h.jobs.iter_mut().find(|j| j.id == id) {
        None => Err(format!("no job #{id}")),
        Some(j) if j.status == "queued" || j.status == "running" => {
            j.status = "cancelled".into();
            j.finished = now();
            Ok(j.pid)
        }
        Some(j) => Err(format!("job #{id} is already {}", j.status)),
    })?;
    // Only while its own process is there: after a restart the number may belong to any other program.
    if pid != 0 && runner_alive(id) {
        kill_tree(pid);
    }
    Ok(())
}

#[cfg(windows)]
fn kill_tree(pid: u32) {
    use std::os::windows::process::CommandExt;
    let pid = pid.to_string();
    let _ = Command::new("taskkill")
        .args(["/PID", pid.as_str(), "/T", "/F"])
        .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(not(windows))]
fn kill_tree(pid: u32) {
    // gallery-dl is started as the leader of its own process group, so one signal to
    // the group (a negative number) stops it and everything it started.
    let group = Command::new("kill").args(["-s", "TERM", "--"]).arg(format!("-{pid}")).stderr(Stdio::null()).status();
    if !group.map(|s| s.success()).unwrap_or(false) {
        let _ = Command::new("kill").arg(pid.to_string()).stderr(Stdio::null()).status();
    }
}

// ---------- reading what gallery-dl says ----------

/// What one line of gallery-dl's output means.
#[derive(Debug, PartialEq)]
pub enum Line {
    /// A file that was just saved (gallery-dl prints its path).
    Saved(String),
    /// A file that was already there (gallery-dl prints "# path").
    Skipped(String),
    /// What an ugoira is going through, from Niffler's own markers: what the popup should say meanwhile.
    Stage(String),
    Other,
}

/// Marker lines Niffler asks gallery-dl to print for an ugoira (see `stage_markers`), never a file path.
const MARK: &str = "NIFFLER|ugoira|";

pub fn parse_line(line: &str) -> Line {
    let l = line.trim();
    if l.is_empty() {
        return Line::Other;
    }
    if let Some(rest) = l.strip_prefix(MARK) {
        return Line::Stage(stage_text(rest));
    }
    match l.strip_prefix("# ") {
        Some(rest) => Line::Skipped(rest.trim().to_string()),
        None => Line::Saved(l.to_string()),
    }
}

/// "download" -> "Downloading the animation...", "convert|apng|48" -> "Making an APNG (48 frames)...".
fn stage_text(marker: &str) -> String {
    let parts: Vec<&str> = marker.split('|').collect();
    match parts.as_slice() {
        ["convert", format, rest @ ..] => {
            let what = match *format {
                "apng" => "an APNG",
                "gif" => "a GIF",
                "mp4" => "an MP4",
                _ => "a WebM",
            };
            match rest.first().and_then(|n| n.parse::<u32>().ok()) {
                Some(n) => format!("Making {what} ({n} frames)..."),
                None => format!("Making {what}..."),
            }
        }
        _ => "Downloading the animation...".into(),
    }
}

/// gallery-dl prints nothing while it downloads an ugoira and ffmpeg converts it, so the popup sat at "Looking for
/// files..." until the end. These print a marker line (`NIFFLER|ugoira|...`) when an ugoira's zip starts downloading
/// (after the check for a finished file, so a skipped one says nothing) and just before each converter runs (same
/// filter, so only the converter that really runs announces itself). They go first in the list, so their "file" step
/// runs before the converter's.
fn stage_markers(converters: &[(&str, Option<String>)]) -> Vec<serde_json::Value> {
    let ugoira = "'_ugoira_frame_data' in locals()";
    let marker = |event: &str, format: String, filter: String| {
        serde_json::json!({
            "name": "metadata",
            "event": event,
            "filename": "-",
            "content-format": format,
            "filter": filter,
            "whitelist": ["pixiv", "danbooru"],
        })
    };
    let mut out = vec![marker("prepare-after", format!("{MARK}download\n"), ugoira.into())];
    for (format, filter) in converters {
        let filter = match filter {
            Some(f) => format!("{ugoira} and ({f})"),
            None => ugoira.into(),
        };
        out.push(marker("file", format!("\x0cF {MARK}convert|{format}|{{len(frames)}}\n"), filter));
    }
    out
}

fn files(n: u32) -> String {
    if n == 1 { "1 file".into() } else { format!("{n} files") }
}

/// While running: "30 so far...", plus how many were skipped.
pub fn running_text(saved: u32, skipped: u32) -> String {
    if skipped > 0 {
        format!("{saved} so far... ({skipped} skipped)")
    } else {
        format!("{saved} so far...")
    }
}

/// When finished: what was saved, and what was skipped.
pub fn summary_text(saved: u32, skipped: u32) -> String {
    match (saved, skipped) {
        (0, 0) => "No files".into(),
        (0, s) => format!("Nothing new ({} skipped)", files(s)),
        (n, 0) => format!("{} saved", files(n)),
        (n, s) => format!("{} saved, {s} skipped", files(n)),
    }
}

/// A friendly remark for a download that finished without saving anything.
pub fn nothing_saved_note(saved: u32, skipped: u32) -> String {
    match (saved, skipped) {
        (0, 0) => "gallery-dl finished but found no files at this address.".into(),
        (0, _) => "Everything here was already in the folder. Delete a file to download it again.".into(),
        _ => String::new(),
    }
}

/// Turns gallery-dl's error lines into something a person can act on.
pub fn explain_error(err_lines: &[String], code: Option<i32>) -> String {
    let all = err_lines.join("\n");
    let has = |s: &str| all.contains(s);
    if has("Unsupported URL") || has("No suitable extractor") {
        return "gallery-dl does not support this link. Try the address of the gallery or post itself.".into();
    }
    if has("AuthenticationError") || has("AuthorizationError") || has("HttpError: '401") || has("HttpError: '403") {
        return "The site refused access. It may need a login: add it to the gallery-dl.conf next to settings.toml.".into();
    }
    if has("HttpError: '404") {
        return "The page was not found (404).".into();
    }
    if has("HttpError: '429") {
        return "The site is rate-limiting you (429). Wait a while, or add \"--sleep 2\" to extra_args in settings.toml.".into();
    }
    if has("NotFoundError") {
        return "gallery-dl could not find anything at this address.".into();
    }
    let last_error = err_lines.iter().rev().find(|l| l.contains("[error]")).or(err_lines.last());
    match (last_error, code) {
        (Some(l), _) => l.clone(),
        (None, Some(c)) => format!("gallery-dl stopped with exit code {c}."),
        (None, None) => "gallery-dl stopped.".into(),
    }
}

/// gallery-dl's ugoira converter for one format: "webm", "mp4", "gif" or "apng". The ffmpeg
/// settings are gallery-dl's own `--ugoira` presets; APNG has no preset, so it is added here
/// (full colour, saved as .png, loops forever). `filter` limits it to some animations.
fn ugoira_pp(format: &str, filter: Option<String>) -> serde_json::Value {
    let mut pp = match format {
        "mp4" => serde_json::json!({
            "extension": "mp4",
            "ffmpeg-args": ["-c:v", "libx264", "-b:v", "5M", "-pix_fmt", "yuv420p", "-an"],
            "libx264-prevent-odd": true,
        }),
        "gif" => serde_json::json!({
            "extension": "gif",
            "ffmpeg-args": ["-filter_complex", "[0:v] split [a][b];[a] palettegen [p];[b][p] paletteuse"],
            "repeat-last-frame": false,
        }),
        "apng" => serde_json::json!({
            "extension": "png",
            "ffmpeg-args": ["-c:v", "apng", "-plays", "0", "-f", "apng"],
            "repeat-last-frame": false,
        }),
        _ => serde_json::json!({
            "extension": "webm",
            "ffmpeg-args": ["-c:v", "libvpx-vp9", "-crf", "12", "-b:v", "0", "-pix_fmt", "yuv420p", "-an"],
        }),
    };
    pp["name"] = "ugoira".into();
    pp["whitelist"] = serde_json::json!(["pixiv", "danbooru"]);
    if let Some(filter) = filter {
        pp["filter"] = filter.into();
    }
    pp
}

/// A gallery-dl filter (Python) that is true for a small animation: at most `size` pixels on
/// its longest side and at most `frames` frames. Pixiv calls the size width/height, Danbooru
/// image_width/image_height; an animation without a size counts as big.
fn small_ugoira(size: u32, frames: u32) -> String {
    format!(
        "max(locals().get('width') or locals().get('image_width') or 99999, \
         locals().get('height') or locals().get('image_height') or 99999) <= {size} \
         and len(locals().get('frames') or ()) <= {frames}"
    )
}

/// The gallery-dl command line for one download. The URL comes last.
pub fn build_args(r: &Resolved, url: &str, dir: &str, ugoira: &str, conf: Option<&Path>) -> Vec<String> {
    // Niffler's own settings are the only source of options: never read the person's own
    // gallery-dl.conf, or one lying in the download folder.
    let mut args: Vec<String> = vec!["--config-ignore".into()];
    if let Some(conf) = conf {
        args.push("-c".into());
        args.push(conf.to_string_lossy().into_owned());
    }
    // -d = "below this folder, gallery-dl makes its own sub-folders"; -D = "exactly this folder"
    args.push(if r.flat { "-D" } else { "-d" }.into());
    args.push(dir.to_string());
    if !r.filename.is_empty() {
        args.push("-f".into());
        args.push(r.filename.clone());
    }
    // Pixiv ugoira: let ffmpeg make a video or an animated image. A --ugoira you wrote yourself
    // in the flags wins, otherwise the animation would be converted twice.
    if !r.args.iter().any(|a| a == "--ugoira" || a.starts_with("--ugoira=")) {
        // (format, filter) of each converter
        let plan: Option<Vec<(String, Option<String>)>> = match r.ugoira_plan(ugoira) {
            Ugoira::Zip => None,
            Ugoira::Video(f) | Ugoira::Image(f) => Some(vec![(f, None)]),
            Ugoira::Auto { video, image, size, frames } => {
                let small = small_ugoira(size, frames);
                Some(vec![(image, Some(small.clone())), (video, Some(format!("not ({small})")))])
            }
        };
        let converters = plan.map(|plan| {
            let named: Vec<(&str, Option<String>)> = plan.iter().map(|(f, filter)| (f.as_str(), filter.clone())).collect();
            let mut pps = stage_markers(&named);
            pps.extend(plan.iter().map(|(f, filter)| ugoira_pp(f, filter.clone())));
            pps
        });
        match converters {
            None => {
                args.push("--ugoira".into());
                args.push("zip".into());
            }
            Some(pps) => {
                args.push("-o".into());
                args.push(format!("extractor.postprocessors={}", serde_json::Value::Array(pps)));
                // gallery-dl downloads frames one by one unless asked for the animation's single zip.
                // Frames can't be skipped (they are deleted after the conversion, so gallery-dl never
                // finds anything it already has). With the zip, gallery-dl looks for the finished video
                // or image (its file name, with the new extension) before downloading anything, so an
                // existing file is skipped, an image does not block a video, and no frames pile up.
                args.push("-o".into());
                args.push("extractor.ugoira=true".into());
            }
        }
    }
    args.extend(r.args.iter().cloned());
    args.push(url.to_string());
    args
}

/// Leaves gallery-dl's site folder out of the path: its `path-sub` turns a folder named exactly `category` into nothing,
/// and gallery-dl skips empty folder names. Everything below it (artist, tags...) stays, and so does skipping files you
/// already have (gallery-dl works out the path before downloading). Goes just before the URL.
pub fn leave_out_site_folder(args: &mut Vec<String>, category: &str) {
    let at = args.len().saturating_sub(1);
    let sub = serde_json::json!({ category: "" }).to_string();
    args.splice(at..at, ["-o".to_string(), format!("path-sub={sub}")]);
}

/// PATH for gallery-dl, with the ffmpeg folder in front. gallery-dl looks for plain "ffmpeg".
pub fn path_with(dir: &Path, current: Option<std::ffi::OsString>) -> std::ffi::OsString {
    let mut parts = vec![dir.to_path_buf()];
    if let Some(cur) = current {
        parts.extend(std::env::split_paths(&cur));
    }
    std::env::join_paths(parts).unwrap_or_default()
}

// ---------- running ----------

fn fail(id: u32, msg: String) -> String {
    update(id, |j| {
        j.status = "error".into();
        j.error = msg.clone();
        j.finished = now();
    });
    msg
}

fn read_lines(reader: impl std::io::Read, mut on_line: impl FnMut(&str)) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf) {
            Ok(0) | Err(_) => break,
            Ok(_) => on_line(String::from_utf8_lossy(&buf).trim()),
        }
    }
}

const HINT_NOT_FOUND: &str = if cfg!(windows) {
    "Run install-local.bat again, or set the right path in settings.toml."
} else {
    "Install it with: sudo pacman -S gallery-dl (or set the right path in settings.toml)."
};

struct Attempt {
    success: bool,
    code: Option<i32>,
    err_lines: Vec<String>,
    saved: u32,
    skipped: u32,
    last: String,
    first: String,
}

/// Runs one queued job to the end. `verbose` prints the count to the terminal.
pub fn run(id: u32, verbose: bool) -> Result<(), String> {
    let job = get(id).ok_or_else(|| format!("no job #{id}"))?;
    if job.status != "queued" {
        return Ok(()); // cancelled before it started
    }
    let _alive = Alive::hold(id);
    sweep_locks(id);
    let settings = Settings::load().map_err(|e| fail(id, format!("settings.toml: {e}")))?;
    let resolved = settings.resolve(&job.url);
    let tool = paths::resolve_tool(&settings.general.gallery_dl);
    let data = paths::data_dir();
    let _ = fs::create_dir_all(&data);
    if let Err(e) = fs::create_dir_all(&job.dir) {
        return Err(fail(id, format!("cannot create the folder {}: {e}", job.dir)));
    }

    let conf = paths::gallery_conf_path();
    let conf = conf.is_file().then_some(conf.as_path());
    let mut args = build_args(&resolved, &job.url, &job.dir, &job.ugoira, conf);
    if !resolved.flat && !resolved.site_folder {
        // gallery-dl names the site folder after the link's "category"; ask it which (offline, instant).
        match crate::tools::gallery_dl_category(&tool, &job.url, conf) {
            Some(category) => leave_out_site_folder(&mut args, &category),
            None => paths::log(&format!("#{id}: couldn't tell the site of {}, keeping its folder", job.url)),
        }
    }

    let mut cmd = Command::new(&tool);
    cmd.current_dir(&data)
        .env("PYTHONIOENCODING", "utf-8")
        // Python holds back what it prints when it is not writing to a terminal. gallery-dl
        // flushes each line itself, but this makes sure the live count can never freeze.
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .args(&args);
    if !settings.general.ffmpeg_dir.trim().is_empty() {
        // ffmpeg is needed for ugoira only; gallery-dl finds it on PATH
        let dir = paths::resolve_dir(&paths::expand_env(settings.general.ffmpeg_dir.trim()));
        cmd.env("PATH", path_with(&dir, std::env::var_os("PATH")));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0); // its own group, so Cancel can stop everything it started
    }

    let Attempt { success, code, err_lines, saved, skipped, last, first } = execute(id, cmd, &tool, verbose)?;

    let error = {
        let base = explain_error(&err_lines, code);
        if saved > 0 { format!("{base} ({} saved before it stopped.)", files(saved)) } else { base }
    };
    update(id, |j| {
        j.saved = saved;
        j.skipped = skipped;
        if !first.is_empty() {
            j.first = first;
        }
        if !last.is_empty() {
            j.last = last;
        }
        if success {
            j.status = "done".into();
            j.progress = summary_text(saved, skipped);
            j.note = nothing_saved_note(saved, skipped);
        } else if j.status != "cancelled" {
            j.status = "error".into();
            j.error = error;
        }
        if j.status == "cancelled" {
            j.progress = format!("{} saved before cancelling", files(saved));
        }
        j.pid = 0;
        j.finished = now();
    });
    Ok(())
}

/// Runs one gallery-dl process to the end, counting files as it prints them.
fn execute(id: u32, mut cmd: Command, tool: &Path, verbose: bool) -> Result<Attempt, String> {
    let mut child = cmd.spawn().map_err(|e| {
        fail(id, format!("could not start {}: {e}. {HINT_NOT_FOUND}", tool.display()))
    })?;
    let pid = child.id();

    let mut cancelled_early = false;
    update(id, |j| {
        if j.status == "cancelled" {
            cancelled_early = true;
        } else {
            j.status = "running".into();
            j.pid = pid;
            j.started = now();
            j.progress = "Looking for files...".into();
        }
    });
    if cancelled_early {
        kill_tree(pid);
    }

    // stderr on its own thread so neither pipe can fill up and stall gallery-dl.
    let stderr = child.stderr.take().expect("stderr is piped");
    let err_thread = thread::spawn(move || {
        let mut lines: Vec<String> = Vec::new();
        read_lines(stderr, |l| {
            if !l.is_empty() {
                lines.push(l.to_string());
                if lines.len() > 20 {
                    lines.remove(0);
                }
            }
        });
        lines
    });

    let stdout = child.stdout.take().expect("stdout is piped");
    let (mut saved, mut skipped) = (0u32, 0u32);
    let mut last = String::new();
    // first saved file, first skipped file
    let (mut first_saved, mut first_skipped) = (String::new(), String::new());
    let mut last_write = Instant::now() - Duration::from_secs(5);
    read_lines(stdout, |line| {
        let mut first_new_now = false;
        match parse_line(line) {
            Line::Saved(path) => {
                saved += 1;
                first_new_now = saved == 1;
                if first_saved.is_empty() {
                    first_saved = path.clone();
                }
                last = path;
            }
            Line::Skipped(path) => {
                skipped += 1;
                if first_skipped.is_empty() {
                    first_skipped = path;
                }
            }
            Line::Stage(text) => {
                // shown at once; the count takes over again with the next file
                let text = if saved + skipped > 0 { format!("{} · {text}", running_text(saved, skipped)) } else { text };
                if verbose {
                    print!("\r{text:<60}");
                    let _ = std::io::stdout().flush();
                }
                update(id, |j| j.progress = text);
                return;
            }
            Line::Other => return,
        }
        let text = running_text(saved, skipped);
        if verbose {
            print!("\r{text:<60}");
            let _ = std::io::stdout().flush();
        }
        // at most one history write a second, but the very first file (and the first new one) shows up at once
        if saved + skipped == 1 || first_new_now || last_write.elapsed() >= Duration::from_secs(1) {
            last_write = Instant::now();
            let (s, k, l) = (saved, skipped, last.clone());
            let f = first_file(&first_saved, &first_skipped);
            update(id, |j| {
                j.saved = s;
                j.skipped = k;
                j.last = l;
                j.first = f;
                j.progress = text;
            });
        }
    });
    if verbose {
        println!();
    }

    let status = child.wait().ok();
    let err_lines = err_thread.join().unwrap_or_default();
    Ok(Attempt {
        success: status.is_some_and(|s| s.success()),
        code: status.and_then(|s| s.code()),
        err_lines,
        saved,
        skipped,
        last,
        first: first_file(&first_saved, &first_skipped),
    })
}

/// The first new file, or the first skipped one if nothing new was saved.
pub fn first_file(first_saved: &str, first_skipped: &str) -> String {
    if first_saved.is_empty() { first_skipped } else { first_saved }.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_and_skipped_lines_are_told_apart() {
        assert_eq!(parse_line("/dl/pixiv/123/p0.png"), Line::Saved("/dl/pixiv/123/p0.png".into()));
        assert_eq!(parse_line("# /dl/pixiv/123/p0.png"), Line::Skipped("/dl/pixiv/123/p0.png".into()));
        assert_eq!(parse_line(r"C:\dl\x y\a.jpg  "), Line::Saved(r"C:\dl\x y\a.jpg".into()));
        assert_eq!(parse_line(""), Line::Other);
        assert_eq!(parse_line("   "), Line::Other);
    }

    #[test]
    fn the_site_folder_is_left_out_just_before_the_url() {
        let mut args = vec!["--config-ignore".to_string(), "-d".into(), "/dl".into(), "https://www.pixiv.net/artworks/1".into()];
        leave_out_site_folder(&mut args, "pixiv");
        assert_eq!(args[3..], ["-o".to_string(), r#"path-sub={"pixiv":""}"#.to_string(), "https://www.pixiv.net/artworks/1".to_string()]);
    }

    #[test]
    fn open_takes_the_first_new_file_or_else_the_first_skipped_one() {
        assert_eq!(first_file("/dl/new.png", "/dl/had.png"), "/dl/new.png");
        assert_eq!(first_file("", "/dl/had.png"), "/dl/had.png", "everything skipped: still something to open");
        assert_eq!(first_file("", ""), "");
    }

    /// In the test program's own data folder: a download whose process is gone is noticed, a running one is left alone.
    #[test]
    fn a_download_that_was_cut_off_is_noticed() {
        let lost = create("https://x.test/a", "/dl", "", "");
        let busy = create("https://x.test/b", "/dl", "", "");
        let fresh = create("https://x.test/c", "/dl", "", "");
        let holding = Alive::hold(busy.id).unwrap();
        for id in [lost.id, busy.id] {
            update(id, |j| {
                j.status = "running".into();
                j.pid = u32::MAX - 7;
                j.started = now() - 3600;
            });
        }
        let jobs = list();
        let of = |id: u32| jobs.iter().find(|j| j.id == id).unwrap().clone();
        assert_eq!((of(lost.id).status.as_str(), of(lost.id).pid), ("error", 0));
        assert!(of(lost.id).error.contains("cut off") && of(lost.id).error.contains("Niffler"));
        assert_eq!(of(busy.id).status, "running");
        assert_eq!(of(fresh.id).status, "queued", "just put in the list: its process is only starting");
        drop(holding);
        assert!(list().iter().any(|j| j.id == busy.id && j.status == "error"));
        with_history(|h| h.jobs.retain(|j| ![lost.id, busy.id, fresh.id].contains(&j.id)));
    }

    #[test]
    fn the_running_text_counts_up() {
        assert_eq!(running_text(0, 0), "0 so far...");
        assert_eq!(running_text(30, 0), "30 so far...");
        assert_eq!(running_text(30, 4), "30 so far... (4 skipped)");
    }

    #[test]
    fn the_summary_says_what_happened() {
        assert_eq!(summary_text(1, 0), "1 file saved");
        assert_eq!(summary_text(41, 0), "41 files saved");
        assert_eq!(summary_text(12, 3), "12 files saved, 3 skipped");
        assert_eq!(summary_text(0, 1), "Nothing new (1 file skipped)");
        assert_eq!(summary_text(0, 8), "Nothing new (8 files skipped)");
        assert_eq!(summary_text(0, 0), "No files");
    }

    #[test]
    fn only_an_empty_run_gets_a_note() {
        assert!(nothing_saved_note(0, 0).contains("no files"));
        assert!(nothing_saved_note(0, 5).contains("already in the folder"));
        assert_eq!(nothing_saved_note(3, 0), "");
        assert_eq!(nothing_saved_note(3, 2), "");
    }

    #[test]
    fn errors_are_explained() {
        let l = |s: &str| vec![s.to_string()];
        assert!(explain_error(&l("[gallery-dl][error] Unsupported URL 'https://x.test/foo'"), Some(64)).contains("does not support"));
        assert!(explain_error(&l("[generic][error] HttpError: '404 File not found' for 'http://x/y'"), Some(4)).contains("404"));
        assert!(explain_error(&l("[pixiv][error] HttpError: '403 Forbidden' for 'x'"), Some(4)).contains("refused access"));
        assert!(explain_error(&l("[x][error] HttpError: '429 Too Many Requests' for 'x'"), Some(4)).contains("rate-limiting"));
        assert!(explain_error(&l("[x][error] AuthenticationError: bad"), Some(16)).contains("login"));
        // anything else: gallery-dl's own last error line, or the exit code
        let lines = vec!["[x][warning] odd".to_string(), "[x][error] Something new".to_string(), "[x][info] tail".to_string()];
        assert_eq!(explain_error(&lines, Some(1)), "[x][error] Something new");
        assert_eq!(explain_error(&[], Some(8)), "gallery-dl stopped with exit code 8.");
        assert_eq!(explain_error(&[], None), "gallery-dl stopped.");
    }

    fn resolved(flat: bool, filename: &str, args: &[&str]) -> Resolved {
        Resolved {
            dir: "/dl".into(),
            flat,
            site_folder: true,
            filename: filename.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            matched: None,
            ugoira: "video".into(),
            ugoira_video: "mp4".into(),
            ugoira_image: "apng".into(),
            ugoira_small_size: 500,
            ugoira_small_frames: 60,
        }
    }

    /// The converters Niffler hands gallery-dl (the JSON after extractor.postprocessors=).
    fn converters(args: &[String]) -> Vec<serde_json::Value> {
        let pp = args.iter().find_map(|a| a.strip_prefix("extractor.postprocessors=")).expect("converters are passed");
        let all = serde_json::from_str::<Vec<serde_json::Value>>(pp).unwrap();
        all.into_iter().filter(|p| p["name"] == "ugoira").collect()
    }

    #[test]
    fn the_command_line_is_built_from_niffler_settings_only() {
        let conf = Path::new("/c/gallery-dl.conf");
        let r = resolved(false, "", &["--sleep", "2"]);
        let args = build_args(&r, "https://x.test/post/1", "/dl", "", Some(conf));
        assert_eq!(args[..5], ["--config-ignore", "-c", "/c/gallery-dl.conf", "-d", "/dl"]);
        assert_eq!(args[args.len() - 3..], ["--sleep", "2", "https://x.test/post/1"], "your flags, then the URL, last");
        assert!(!args.iter().any(|a| a.contains("archive")), "no download list: existing files decide what is skipped");
        let args = build_args(&r, "https://x.test/p", "/dl", "", None);
        assert_eq!(args[..3], ["--config-ignore", "-d", "/dl"]);
    }

    #[test]
    fn flat_folders_and_file_names_change_the_command_line() {
        let r = resolved(true, "{id}_{num}.{extension}", &[]);
        let args = build_args(&r, "https://x.test/p", "/dl", "", None);
        assert_eq!(args[..5], ["--config-ignore", "-D", "/dl", "-f", "{id}_{num}.{extension}"]);
    }

    #[test]
    fn the_menu_choice_decides_the_ugoira_format() {
        let r = resolved(false, "", &[]);
        let ext = |choice: &str| {
            let pps = converters(&build_args(&r, "https://x.test/p", "/dl", choice, None));
            pps.iter().map(|p| p["extension"].as_str().unwrap().to_string()).collect::<Vec<_>>()
        };
        assert_eq!(ext(""), ["mp4"], "the setting (video, mp4 here)");
        assert_eq!(ext("video"), ["mp4"]);
        assert_eq!(ext("image"), ["png"], "APNG is saved as .png");
        assert_eq!(ext("gif"), ["png"], "the older add-on's GIF entry means the animated image setting");
        let mut gif = resolved(false, "", &[]);
        gif.ugoira_image = "gif".into();
        assert_eq!(converters(&build_args(&gif, "https://x.test/p", "/dl", "image", None))[0]["extension"], "gif");
    }

    #[test]
    fn apng_is_full_colour_and_loops() {
        let r = resolved(false, "", &[]);
        let pp = &converters(&build_args(&r, "https://x.test/p", "/dl", "image", None))[0];
        assert_eq!(pp["ffmpeg-args"], serde_json::json!(["-c:v", "apng", "-plays", "0", "-f", "apng"]));
        assert_eq!(pp["repeat-last-frame"], false);
        assert_eq!(pp["name"], "ugoira");
        assert!(pp.get("filter").is_none());
    }

    #[test]
    fn auto_makes_small_ones_an_image_and_the_rest_a_video() {
        let mut r = resolved(false, "", &[]);
        r.ugoira = "auto".into();
        r.ugoira_video = "webm".into();
        let pps = converters(&build_args(&r, "https://x.test/p", "/dl", "", None));
        assert_eq!(pps.len(), 2);
        assert_eq!(pps[0]["extension"], "png");
        assert_eq!(pps[1]["extension"], "webm");
        let small = pps[0]["filter"].as_str().unwrap();
        assert!(small.contains("<= 500") && small.contains("<= 60"), "{small}");
        assert_eq!(pps[1]["filter"].as_str().unwrap(), format!("not ({small})"), "exactly one of them runs");
        // a menu choice still wins
        assert_eq!(converters(&build_args(&r, "https://x.test/p", "/dl", "video", None)).len(), 1);
    }

    #[test]
    fn converting_asks_for_the_zip_so_the_finished_file_can_be_skipped() {
        let mut r = resolved(false, "", &[]);
        for (ugoira, choice) in [("video", ""), ("video", "image"), ("auto", "")] {
            r.ugoira = ugoira.into();
            let args = build_args(&r, "https://x.test/p", "/dl", choice, None);
            let pp = args.iter().position(|a| a.starts_with("extractor.postprocessors=")).unwrap();
            let zip = args.iter().position(|a| a == "extractor.ugoira=true").expect("the zip is asked for");
            assert!(zip > pp);
            assert!(!args.contains(&"--ugoira".to_string()), "no preset: it would ask for the frames");
        }
        // keeping the frames as a ZIP is gallery-dl's own --ugoira zip
        r.ugoira = "zip".into();
        let args = build_args(&r, "https://x.test/p", "/dl", "", None);
        assert!(args.windows(2).any(|w| w == ["--ugoira", "zip"]));
        assert!(!args.contains(&"-o".to_string()));
    }

    #[test]
    fn your_own_ugoira_flag_is_not_doubled() {
        for own in [vec!["--ugoira", "webm"], vec!["--ugoira=gif"]] {
            let r = resolved(false, "", &own);
            let args = build_args(&r, "https://x.test/p", "/dl", "image", None);
            assert_eq!(args.iter().filter(|a| a.starts_with("--ugoira")).count(), 1, "{args:?}");
            assert!(!args.iter().any(|a| a.contains("postprocessors")));
        }
    }

    #[test]
    fn ugoira_stages_are_announced_and_never_counted_as_files() {
        assert_eq!(parse_line("NIFFLER|ugoira|download"), Line::Stage("Downloading the animation...".into()));
        assert_eq!(parse_line("NIFFLER|ugoira|convert|apng|48"), Line::Stage("Making an APNG (48 frames)...".into()));
        assert_eq!(parse_line("NIFFLER|ugoira|convert|webm|"), Line::Stage("Making a WebM...".into()));
        let mut r = resolved(false, "", &[]);
        r.ugoira = "auto".into();
        let args = build_args(&r, "https://x.test/p", "/dl", "", None);
        let pp = args.iter().find_map(|a| a.strip_prefix("extractor.postprocessors=")).unwrap();
        let all: Vec<serde_json::Value> = serde_json::from_str(pp).unwrap();
        let names: Vec<&str> = all.iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["metadata", "metadata", "metadata", "ugoira", "ugoira"], "markers first, so they run before the converters");
        assert_eq!(all[0]["event"], "prepare-after");
        assert!(all[1]["filter"].as_str().unwrap().ends_with(&format!("({})", all[3]["filter"].as_str().unwrap())), "same filter as its converter");
    }

    #[test]
    fn ffmpeg_goes_first_on_the_path() {
        let before = std::env::join_paths(["/usr/bin", "/bin"]).unwrap();
        let joined = path_with(Path::new("/opt/ffmpeg"), Some(before));
        let parts: Vec<_> = std::env::split_paths(&joined).collect();
        assert_eq!(parts[0], Path::new("/opt/ffmpeg"));
        assert_eq!(parts.len(), 3);
        assert_eq!(std::env::split_paths(&path_with(Path::new("/opt/ffmpeg"), None)).count(), 1);
    }

    #[test]
    fn only_http_urls_start_downloads() {
        assert!(is_http_url("https://x.test/a"));
        assert!(is_http_url("  HTTP://x.test/a"));
        for bad in ["", "blob:https://x.test/abc", "file:///etc/passwd", "javascript:alert(1)", "ftp://x/y"] {
            assert!(!is_http_url(bad), "{bad}");
        }
    }
}
