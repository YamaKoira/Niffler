//! Host mode: the browser started us. We speak its stdin/stdout protocol and start
//! each download as a separate background process, so it carries on by itself.

use crate::settings::{self, Settings};
use crate::{jobs, paths, shell, tools};
use serde_json::{json, Value};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub fn run() {
    let mut stdin = io::stdin().lock();
    let mut stdout = io::stdout().lock();
    loop {
        // Each message = 4-byte length (native byte order) + JSON bytes.
        let mut len_buf = [0u8; 4];
        if stdin.read_exact(&mut len_buf).is_err() {
            break; // Firefox closed the pipe
        }
        let mut msg = vec![0u8; u32::from_ne_bytes(len_buf) as usize];
        if stdin.read_exact(&mut msg).is_err() {
            break;
        }
        let reply = match serde_json::from_slice::<Value>(&msg) {
            Ok(v) => handle(&v),
            Err(e) => json!({"ok": false, "error": format!("bad message: {e}")}),
        };
        let bytes = serde_json::to_vec(&reply).unwrap_or_default();
        let _ = stdout.write_all(&(bytes.len() as u32).to_ne_bytes());
        let _ = stdout.write_all(&bytes);
        let _ = stdout.flush();
    }
}

fn handle(msg: &Value) -> Value {
    match msg["type"].as_str() {
        Some("ping") => json!({"ok": true, "version": env!("CARGO_PKG_VERSION")}),
        Some("download") => {
            let url = msg["url"].as_str().unwrap_or("");
            match jobs::start(url) {
                Err(e) => json!({"ok": false, "error": e}),
                Ok(started) => match spawn_runner(started.job.id) {
                    Ok(()) => json!({"ok": true, "id": started.job.id, "dir": started.job.dir}),
                    Err(e) => json!({"ok": false, "error": format!("could not start the download: {e}")}),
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
        Some("kill") => match job_id(msg) {
            Some(id) => unit(jobs::cancel(id)),
            None => json!({"ok": false, "error": "missing job id"}),
        },
        Some("clear") => json!({"ok": true, "removed": jobs::clear_finished()}),
        Some("reveal") => match job_id(msg) {
            Some(id) => reveal_job(id),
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
        Some("status") => json!({
            "ok": true,
            "version": env!("CARGO_PKG_VERSION"),
            "build": if crate::DEV_BUILD { "dev" } else { "release" },
            "gallery_dl": tools::gallery_dl_version(),
            "settings_path": paths::settings_path().to_string_lossy(),
        }),
        _ => json!({"ok": false, "error": "unknown message type"}),
    }
}

/// Starts `niffler run <id>` detached, so the download carries on by itself.
fn spawn_runner(id: u32) -> io::Result<()> {
    let mut cmd = Command::new(std::env::current_exe()?);
    cmd.arg("run").arg(id.to_string()).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const DETACHED_PROCESS: u32 = 0x0000_0008;
        const CREATE_BREAKAWAY_FROM_JOB: u32 = 0x0100_0000;
        // Try to leave Firefox's job object so downloads survive the browser
        // closing. If Windows refuses, start without breaking away.
        cmd.creation_flags(DETACHED_PROCESS | CREATE_BREAKAWAY_FROM_JOB);
        if cmd.spawn().is_ok() {
            return Ok(());
        }
        cmd.creation_flags(DETACHED_PROCESS);
    }
    #[cfg(unix)]
    {
        // Own process group: signals aimed at Firefox's group don't reach the download.
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd.spawn().map(|_| ())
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
fn reveal_target(job: &jobs::Job) -> Result<(PathBuf, bool), String> {
    let last = PathBuf::from(&job.last);
    if !job.last.is_empty() && last.exists() {
        return Ok((last, true));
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
            let result = if is_file { shell::reveal(&path) } else { shell::open(&path) };
            desktop_result(&format!("reveal #{id}"), &path, result)
        }
    }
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
        let r = handle(&json!({"type": "save_settings", "settings": {"general": {"use_archive": "yes"}, "site": []}}));
        assert_eq!(r["ok"], false);
        assert!(r["error"].as_str().unwrap().starts_with("bad settings"));
    }

    #[test]
    fn job_actions_need_a_job_id() {
        for t in ["kill", "reveal"] {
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
    fn folder_goes_to_the_last_file_or_else_the_download_folder() {
        let dir = std::env::temp_dir().join(format!("niffler-reveal-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.png");
        std::fs::write(&file, "x").unwrap();
        let mut job = jobs::Job { dir: dir.to_string_lossy().into(), last: file.to_string_lossy().into(), ..jobs::Job::default() };
        assert_eq!(reveal_target(&job), Ok((file.clone(), true)));
        job.last = dir.join("gone.png").to_string_lossy().into();
        assert_eq!(reveal_target(&job), Ok((dir.clone(), false)), "file moved: open the folder");
        job.last = String::new();
        assert_eq!(reveal_target(&job), Ok((dir.clone(), false)), "nothing saved yet");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(reveal_target(&job).is_err(), "folder gone too");
    }
}
