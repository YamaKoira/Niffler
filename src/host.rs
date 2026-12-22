//! Host mode: the browser started us. We speak its stdin/stdout protocol and start
//! each download as a separate background process, so it carries on by itself.

use crate::settings::{self, Settings};
use crate::{jobs, logins, paths, pixiv_login, shell, tools};
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

/// Started by Yarn (Yile's add-on): it may list, open, reveal, cancel, retry and clear downloads, nothing else, and
/// "reveal" always uses Yile.
static FROM_YARN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn from_yarn() -> bool {
    FROM_YARN.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn run(yarn: bool) {
    FROM_YARN.store(yarn, std::sync::atomic::Ordering::Relaxed);
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    loop {
        // Each message = 4-byte length (native byte order) + JSON bytes.
        let mut len_buf = [0u8; 4];
        if stdin.read_exact(&mut len_buf).is_err() {
            break; // Firefox closed the pipe
        }
        let len = u32::from_ne_bytes(len_buf) as usize;
        if len > 64 << 20 {
            break; // nothing the add-on sends comes near this: the line is out of step
        }
        let mut msg = vec![0u8; len];
        if stdin.read_exact(&mut msg).is_err() {
            break;
        }
        let reply = match serde_json::from_slice::<Value>(&msg) {
            Ok(v) if yarn && !matches!(v["type"].as_str(), Some("ping" | "jobs" | "open" | "reveal" | "kill" | "retry" | "clear")) => {
                json!({"ok": false, "error": "Yarn may only list, open, show, cancel, retry and clear downloads"})
            }
            Ok(v) => handle(&v),
            Err(e) => json!({"ok": false, "error": format!("bad message: {e}")}),
        };
        let bytes = serde_json::to_vec(&reply).unwrap_or_default();
        let _ = stdout.write_all(&(bytes.len() as u32).to_ne_bytes());
        let _ = stdout.write_all(&bytes);
        let _ = stdout.flush();
    }
}

/// Whether a plain Download decides by itself what a Pixiv ugoira becomes (a site rule for Pixiv counts).
fn pixiv_ugoira_auto(s: &Settings) -> bool {
    s.resolve("https://www.pixiv.net/en/artworks/1").ugoira == "auto"
}

fn handle(msg: &Value) -> Value {
    match msg["type"].as_str() {
        Some("ping") => json!({"ok": true, "version": env!("CARGO_PKG_VERSION")}),
        // What the right-click menu offers on Pixiv: with "Let Niffler decide" (auto) for Pixiv
        // links there is nothing to pick, so the ugoira entries are hidden.
        Some("menu") => match Settings::load() {
            Ok(s) => json!({"ok": true, "ugoira_auto": pixiv_ugoira_auto(&s)}),
            Err(e) => json!({"ok": false, "error": e}),
        },
        Some("download") => {
            let url = msg["url"].as_str().unwrap_or("");
            // what the menu picked for Pixiv ugoira: "video", "image" ("gif" from older add-ons), or nothing = the default
            let ugoira = msg["ugoira"].as_str().unwrap_or("");
            match jobs::start(url, ugoira) {
                Err(e) => json!({"ok": false, "error": e}),
                Ok(started) => match spawn_runner(started.job.id) {
                    Ok(()) => json!({"ok": true, "id": started.job.id, "dir": started.job.dir}),
                    Err(e) => {
                        jobs::could_not_start(started.job.id, &e.to_string());
                        json!({"ok": false, "error": format!("could not start the download: {e}")})
                    }
                },
            }
        }
        // Recent jobs, newest last. `now` comes from the same clock as the job
        // timestamps, so the extension can tell "finished 3 seconds ago".
        Some("jobs") => {
            let all = jobs::list();
            let start = all.len().saturating_sub(30);
            json!({"ok": true, "now": jobs::now(), "jobs": &all[start..]})
        }
        Some("retry") => match job_id(msg).ok_or_else(|| "missing job id".to_string()).and_then(jobs::retry) {
            Err(e) => json!({"ok": false, "error": e}),
            Ok(started) => match spawn_runner(started.job.id) {
                Ok(()) => json!({"ok": true, "id": started.job.id}),
                Err(e) => {
                        jobs::could_not_start(started.job.id, &e.to_string());
                        json!({"ok": false, "error": format!("could not start the download: {e}")})
                    }
            },
        },
        Some("kill") => match job_id(msg) {
            Some(id) => unit(jobs::cancel(id)),
            None => json!({"ok": false, "error": "missing job id"}),
        },
        Some("clear") => json!({"ok": true, "removed": jobs::clear_finished()}),
        Some("reveal") => match job_id(msg) {
            Some(id) => reveal_job(id),
            None => json!({"ok": false, "error": "missing job id"}),
        },
        Some("open") => match job_id(msg) {
            Some(id) => open_job(id),
            None => json!({"ok": false, "error": "missing job id"}),
        },
        Some("open_settings") => match Settings::load() {
            Err(e) => json!({"ok": false, "error": format!("settings.toml: {e}")}),
            Ok(_) => desktop_result("open_settings", &paths::settings_path(), shell::open(&paths::settings_path())),
        },
        Some("get_settings") => match Settings::load() {
            Ok(s) => json!({
                "ok": true,
                "settings": s,
                "path": paths::settings_path().to_string_lossy(),
                "downloads": paths::default_download_dir(),
                "yile": crate::yile::find().map(|p| p.to_string_lossy().into_owned()),
            }),
            Err(e) => json!({"ok": false, "error": format!("settings.toml: {e}")}),
        },
        Some("save_settings") => {
            let incoming = &msg["settings"];
            // from_value would quietly fill in defaults for anything missing,
            // and a half-empty message must never overwrite real settings.
            if !incoming["general"].is_object() || !incoming["site"].is_array() {
                return json!({"ok": false, "error": "incomplete settings, nothing saved"});
            }
            match serde_json::from_value::<Settings>(incoming.clone()) {
                Err(e) => json!({"ok": false, "error": format!("bad settings: {e}")}),
                Ok(new) => unit(settings::save(&new)),
            }
        }
        Some("pick_folder") => match shell::pick_folder(&paths::expand_env(msg["start"].as_str().unwrap_or(""))) {
            Ok(path) => json!({"ok": true, "path": path}),
            Err(e) => json!({"ok": false, "error": e}),
        },
        // Logins. The token itself never goes back to the page, only whether there is one.
        Some("login_status") => {
            let mut r = json!({"ok": true, "pixiv": logins::logged_in("pixiv")});
            for site in logins::API_SITES {
                r[site] = json!(logins::api_account_of(site)); // the account only, never the key
            }
            r
        }
        Some("save_api_keys") => match (msg["site"].as_str(), msg["values"].as_object()) {
            (Some(site), Some(values)) => unit(logins::save_api_keys(site, values)),
            _ => json!({"ok": false, "error": "missing site or values"}),
        },
        Some("clear_api_keys") => match msg["site"].as_str() {
            Some(site) => unit(logins::remove_api_keys(site)),
            None => json!({"ok": false, "error": "missing site"}),
        },
        Some("save_token") => match (msg["site"].as_str(), msg["token"].as_str()) {
            (Some(site), Some(token)) => unit(logins::save_token(site, token)),
            _ => json!({"ok": false, "error": "missing site or token"}),
        },
        Some("clear_token") => match msg["site"].as_str() {
            Some(site) => unit(logins::remove_token(site)),
            None => json!({"ok": false, "error": "missing site"}),
        },
        Some("pixiv_login_start") => match pixiv_login::start() {
            Ok(url) => json!({"ok": true, "url": url}),
            Err(e) => json!({"ok": false, "error": e}),
        },
        Some("pixiv_login_code") => unit(pixiv_login::submit_code(msg["code"].as_str().unwrap_or(""))),
        Some("pixiv_login_state") => {
            let s = pixiv_login::state();
            json!({"ok": true, "state": s.state, "error": s.error})
        }
        Some("pixiv_login_cancel") => unit(pixiv_login::cancel()),
        Some("status") => json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "build": if crate::DEV_BUILD { "dev" } else { "release" },
            "gallery_dl": tools::gallery_dl_version(),
            "ffmpeg": tools::ffmpeg_version(),
            "settings_path": paths::settings_path().to_string_lossy(),
            "yile": crate::yile::find().map(|p| p.to_string_lossy().into_owned()),
            "use_yile": Settings::load().map(|s| s.general.use_yile).unwrap_or(false),
        }),
        _ => json!({"ok": false, "error": "unknown message type"}),
    }
}

/// Starts `niffler run <id>` detached, so the download carries on by itself.
fn spawn_runner(id: u32) -> io::Result<()> {
    shell::spawn_detached(&["run".to_string(), id.to_string()])
}

fn job_id(msg: &Value) -> Option<u32> {
    msg["id"].as_u64().map(|v| v as u32)
}

fn unit(r: Result<(), String>) -> Value {
    match r {
        Ok(()) => json!({"ok": true}),
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// Where "Folder" should take you: the last saved file (selected in its folder), or
/// the job's download folder. Both come from our own history, never from the page.
/// "Folder": the download's first file, selected in its own folder (gallery-dl puts it in a sub-folder such as
/// e621\artist, not straight in the download folder). Then the last one, then the download folder itself.
fn reveal_target(job: &jobs::Job) -> Result<(PathBuf, bool), String> {
    for f in [&job.first, &job.last] {
        let p = PathBuf::from(f);
        if !f.is_empty() && p.exists() {
            return Ok((p, true));
        }
    }
    let dir = PathBuf::from(&job.dir);
    if dir.is_dir() {
        return Ok((dir, false));
    }
    Err("the folder is gone (moved or deleted)".into())
}

fn reveal_job(id: u32) -> Value {
    let Some(job) = jobs::get(id) else {
        return json!({"ok": false, "error": format!("no job #{id}")});
    };
    match reveal_target(&job) {
        Err(e) => {
            paths::log(&format!("reveal #{id}: {e}"));
            json!({"ok": false, "error": e})
        }
        Ok((path, is_file)) => {
            let wanted = from_yarn() || Settings::load().map(|s| s.general.use_yile).unwrap_or(false);
            let result = match crate::yile::find().filter(|_| wanted) {
                Some(yile) => shell::show_in_yile(&yile, &path),
                None if is_file => shell::reveal(&path),
                None => shell::open(&path),
            };
            desktop_result(&format!("reveal #{id}"), &path, result)
        }
    }
}

/// "Open": the first file of the download (the first new one, or the first you already had), with its own program.
fn open_job(id: u32) -> Value {
    let Some(job) = jobs::get(id) else {
        return json!({"ok": false, "error": format!("no job #{id}")});
    };
    let first = PathBuf::from(&job.first);
    if job.first.is_empty() {
        return json!({"ok": false, "error": "no file yet"});
    }
    if !first.is_file() {
        paths::log(&format!("open #{id}: {} is gone", first.display()));
        return json!({"ok": false, "error": "the file is gone (moved or deleted)"});
    }
    desktop_result(&format!("open #{id}"), &first, shell::open(&first))
}

/// Every attempt to open something is written to data\niffler.log, so "nothing happened" can be traced.
fn desktop_result(name: &str, path: &Path, result: io::Result<()>) -> Value {
    match result {
        Ok(()) => {
            paths::log(&format!("{name}: launched for {}", path.display()));
            json!({"ok": true})
        }
        Err(e) => {
            paths::log(&format!("{name}: failed for {}: {e}", path.display()));
            json!({"ok": false, "error": e.to_string()})
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// make-release names the add-on's zip after the manifest, so the two numbers go up together.
    #[test]
    fn the_add_on_has_the_same_version() {
        let manifest: serde_json::Value = serde_json::from_str(include_str!("../extension/manifest.json")).unwrap();
        assert_eq!(manifest["version"], env!("CARGO_PKG_VERSION"));
    }

    // None of these touch settings.toml or the job history: every message here is
    // answered (or refused) before anything is loaded or saved.

    #[test]
    fn ping_answers_with_the_version() {
        let r = handle(&json!({"type": "ping"}));
        assert_eq!(r["ok"], true);
        assert_eq!(r["version"], env!("CARGO_PKG_VERSION"));
    }

    #[test]
    fn unknown_or_missing_types_are_refused() {
        for msg in [json!({"type": "nope"}), json!({}), json!({"type": 7})] {
            let r = handle(&msg);
            assert_eq!(r["ok"], false);
            assert_eq!(r["error"], "unknown message type");
        }
    }

    #[test]
    fn download_refuses_a_url_that_is_not_http() {
        for url in ["", "blob:https://x.test/abc", "file:///etc/passwd"] {
            let r = handle(&json!({"type": "download", "url": url}));
            assert_eq!(r["ok"], false, "{url}");
            assert_eq!(r["error"], "not an http(s) URL", "{url}");
        }
        let r = handle(&json!({"type": "download"}));
        assert_eq!(r["error"], "not an http(s) URL");
    }

    #[test]
    fn save_settings_refuses_incomplete_or_wrong_settings_before_touching_any_file() {
        for msg in [
            json!({"type": "save_settings"}),
            json!({"type": "save_settings", "settings": {}}),
            json!({"type": "save_settings", "settings": {"general": {}}}),
            json!({"type": "save_settings", "settings": {"site": []}}),
        ] {
            let r = handle(&msg);
            assert_eq!(r["ok"], false);
            assert_eq!(r["error"], "incomplete settings, nothing saved");
        }
        let r = handle(&json!({"type": "save_settings", "settings": {"general": {"flat_folders": "yes"}, "site": []}}));
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().starts_with("bad settings"));
    }

    #[test]
    fn download_refuses_an_unknown_ugoira_choice_and_tokens_need_a_site() {
        let r = handle(&json!({"type": "download", "url": "https://x.test/a", "ugoira": "avi"}));
        assert_eq!(r["ok"], false);
        assert_eq!(r["error"], "ugoira must be video or image");
        for msg in [json!({"type": "save_token"}), json!({"type": "save_token", "site": "pixiv"}), json!({"type": "save_token", "token": "x"})] {
            assert_eq!(handle(&msg)["error"], "missing site or token");
        }
        assert_eq!(handle(&json!({"type": "clear_token"}))["error"], "missing site");
        // refused before any file is touched: wrong site, bad token
        assert!(handle(&json!({"type": "save_token", "site": "twitter", "token": "abcdefghijklmnopqrstuvwxyz"}))["error"].as_str().unwrap().contains("no login"));
        assert!(handle(&json!({"type": "save_token", "site": "pixiv", "token": "nope"}))["error"].as_str().unwrap().contains("refresh token"));
    }

    #[test]
    fn api_key_logins_are_refused_before_any_file_is_touched() {
        assert_eq!(handle(&json!({"type": "save_api_keys", "site": "e621"}))["error"], "missing site or values");
        assert_eq!(handle(&json!({"type": "clear_api_keys"}))["error"], "missing site");
        assert!(handle(&json!({"type": "save_api_keys", "site": "twitter", "values": {}}))["error"].as_str().unwrap().contains("no API key login"));
        assert!(handle(&json!({"type": "save_api_keys", "site": "e621", "values": {"username": "a"}}))["error"].as_str().unwrap().contains("api key"));
    }

    #[test]
    fn a_pixiv_login_code_must_look_like_one_before_anything_happens() {
        for code in ["", "short", "has space in it here", "a/b/c/d/e/f/g/h/i/j", &"x".repeat(201)] {
            let r = handle(&json!({"type": "pixiv_login_code", "code": code}));
            assert_eq!(r["ok"], false, "{code}");
            assert!(r["error"].as_str().unwrap().contains("login code"), "{code}");
        }
        assert_eq!(handle(&json!({"type": "pixiv_login_code"}))["ok"], false);
    }

    #[test]
    fn job_actions_need_a_job_id() {
        for t in ["kill", "reveal", "open", "retry"] {
            let r = handle(&json!({"type": t}));
            assert_eq!(r["ok"], false, "{t}");
            assert_eq!(r["error"], "missing job id", "{t}");
        }
    }

    #[test]
    fn job_id_reads_numbers_only() {
        assert_eq!(job_id(&json!({"id": 12})), Some(12));
        assert_eq!(job_id(&json!({"id": "12"})), None);
        assert_eq!(job_id(&json!({})), None);
    }

    #[test]
    fn unit_turns_a_result_into_a_reply() {
        assert_eq!(unit(Ok(())), json!({"ok": true}));
        assert_eq!(unit(Err("boom".into())), json!({"ok": false, "error": "boom"}));
    }

    #[test]
    fn folder_goes_to_the_first_file_then_the_last_then_the_download_folder() {
        let dir = std::env::temp_dir().join(format!("niffler-reveal-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        std::fs::write(&file, "x").unwrap();
        let mut job = jobs::Job { dir: dir.to_string_lossy().into(), last: file.to_string_lossy().into(), ..jobs::Job::default() };
        assert_eq!(reveal_target(&job), Ok((file.clone(), true)));
        // The first file wins: everything already there (a re-run) leaves "last" empty, "first" still points into the
        // gallery's own sub-folder.
        let sub = dir.join("e621").join("artist");
        std::fs::create_dir_all(&sub).unwrap();
        let first = sub.join("1.png");
        std::fs::write(&first, "x").unwrap();
        job.first = first.to_string_lossy().into();
        assert_eq!(reveal_target(&job), Ok((first.clone(), true)), "the first file, in its own folder");
        job.last = String::new();
        assert_eq!(reveal_target(&job), Ok((first.clone(), true)), "all skipped: still the first file");
        job.first = String::new();
        job.last = file.to_string_lossy().into();
        job.last = dir.join("gone.png").to_string_lossy().into();
        assert_eq!(reveal_target(&job), Ok((dir.clone(), false)), "file moved: open the folder");
        job.last = String::new();
        assert_eq!(reveal_target(&job), Ok((dir.clone(), false)), "nothing saved yet");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(reveal_target(&job).is_err(), "folder gone too");
    }

    #[test]
    fn the_menu_hides_the_ugoira_entries_when_niffler_decides_for_pixiv() {
        let mut s = Settings::default();
        assert!(pixiv_ugoira_auto(&s), "the default decides by itself");
        s.general.ugoira = "video".into();
        assert!(!pixiv_ugoira_auto(&s));
        let mut rule = settings::Site::default();
        rule.patterns = vec!["*pixiv.net*".into()];
        rule.ugoira = "auto".into();
        s.site = vec![rule];
        assert!(pixiv_ugoira_auto(&s), "a Pixiv rule counts");
    }
}
