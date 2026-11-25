//! Logging in to Pixiv. gallery-dl already knows how: `gallery-dl oauth:pixiv` prints a login
//! address, waits for the `code` that Pixiv hands back after you log in, trades it for a
//! refresh token and prints that. Niffler drives that command in the background, so the
//! client id, the request headers and the exchange are always gallery-dl's own.
//!
//! The add-on opens the address in a tab and catches the code (it appears in the address of the
//! tab's last page load). The Firefox host only lives for one message at a time, so the helper
//! is a separate background process (`niffler pixiv-login <session>`) that talks to the host
//! through two small files in the data folder: the state and the code.

use crate::settings::Settings;
use crate::{jobs, logins, paths};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

const LOGIN_URL_START: &str = "https://app-api.pixiv.net/web/v1/login?";
/// How long Niffler waits for you to log in.
const WAIT_FOR_CODE: Duration = Duration::from_secs(600);

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct State {
    pub session: String,
    /// starting | waiting_code | working | done | error | cancelled | idle
    pub state: String,
    pub url: String,
    pub error: String,
}

fn state_path() -> PathBuf {
    paths::data_dir().join("pixiv-login.json")
}

fn code_path() -> PathBuf {
    paths::data_dir().join("pixiv-login.code")
}

fn oauth_conf_path() -> PathBuf {
    paths::data_dir().join("pixiv-oauth.conf")
}

pub fn state() -> State {
    fs::read_to_string(state_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(State { state: "idle".into(), ..State::default() })
}

fn write_state(s: &State) {
    let _ = fs::create_dir_all(paths::data_dir());
    let tmp = state_path().with_extension("json.tmp");
    if let Ok(text) = serde_json::to_string(s) {
        if fs::write(&tmp, text).is_ok() {
            let _ = fs::rename(&tmp, state_path());
        }
    }
}

// ---------------------------------------------------------------- reading gallery-dl's output

/// The login address is the one line that starts like this.
pub fn find_login_url(line: &str) -> Option<String> {
    let l = line.trim();
    l.starts_with(LOGIN_URL_START).then(|| l.to_string())
}

/// gallery-dl prints "Your 'refresh-token' is", an empty line, then the token.
pub fn find_token(lines: &[String]) -> Option<String> {
    let at = lines.iter().position(|l| l.trim().starts_with("Your 'refresh-token' is"))?;
    let token = lines[at + 1..].iter().map(|l| l.trim()).find(|l| !l.is_empty())?;
    logins::check_token(token).ok().map(|_| token.to_string())
}

/// What went wrong, in words for a person.
pub fn explain_failure(stdout: &[String], stderr: &[String]) -> String {
    let out = stdout.join("\n");
    if out.contains("'code' expired") || out.contains("invalid_grant") || out.contains("invalid_request") {
        return "Pixiv did not accept the login code. It only lasts 30 seconds, so try again and log in right away.".into();
    }
    if let Some(line) = stderr.iter().rev().find(|l| l.contains("HttpError") || l.contains("ConnectionError")) {
        return format!("Could not reach Pixiv: {}", line.trim());
    }
    if let Some(line) = stderr.iter().rev().find(|l| l.contains("[error]")) {
        return line.trim().to_string();
    }
    "gallery-dl stopped before it gave a token.".into()
}

/// A login code is a short URL-safe word. Anything else is a paste mistake.
pub fn check_code(code: &str) -> Result<String, String> {
    let c = code.trim();
    let ok = (8..=200).contains(&c.len()) && c.chars().all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_');
    if ok { Ok(c.to_string()) } else { Err("That doesn't look like a login code.".into()) }
}

// ---------------------------------------------------------------- called from the Firefox host

/// Starts a login and returns the address to open. Replaces a login that was still waiting.
pub fn start() -> Result<String, String> {
    let session = format!("{}-{}", jobs::now(), std::process::id());
    let _ = fs::remove_file(code_path());
    write_state(&State { session: session.clone(), state: "starting".into(), ..State::default() });
    crate::shell::spawn_detached(&["pixiv-login".to_string(), session.clone()]).map_err(|e| format!("could not start the login helper: {e}"))?;

    let began = Instant::now();
    while began.elapsed() < Duration::from_secs(20) {
        let s = state();
        if s.session == session {
            match s.state.as_str() {
                "waiting_code" if !s.url.is_empty() => return Ok(s.url),
                "error" => return Err(s.error),
                _ => {}
            }
        }
        thread::sleep(Duration::from_millis(100));
    }
    Err("gallery-dl did not give a login address in time. Is gallery-dl installed (see Status)?".into())
}

/// Hands the code from the add-on to the helper.
pub fn submit_code(code: &str) -> Result<(), String> {
    let code = check_code(code)?;
    if state().state != "waiting_code" {
        return Err("There is no Pixiv login waiting for a code. Start the login again.".into());
    }
    let tmp = code_path().with_extension("tmp");
    fs::write(&tmp, code).map_err(|e| format!("cannot write the code: {e}"))?;
    fs::rename(&tmp, code_path()).map_err(|e| format!("cannot write the code: {e}"))
}

pub fn cancel() -> Result<(), String> {
    let mut s = state();
    if s.state == "waiting_code" || s.state == "starting" || s.state == "working" {
        s.state = "cancelled".into();
        write_state(&s);
    }
    let _ = fs::remove_file(code_path());
    Ok(())
}

// ---------------------------------------------------------------- the background helper

fn still_mine(session: &str) -> bool {
    let s = state();
    s.session == session && s.state != "cancelled"
}

fn fail(session: &str, msg: String) -> Result<(), String> {
    if state().session == session {
        write_state(&State { session: session.into(), state: "error".into(), error: msg.clone(), ..State::default() });
    }
    Err(msg)
}

fn kill(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

pub fn run_helper(session: &str) -> Result<(), String> {
    if session.is_empty() {
        return Err("pixiv-login is started by the add-on, not by hand".into());
    }
    let settings = Settings::load().map_err(|e| format!("settings.toml: {e}"))?;
    let tool = paths::resolve_tool(&settings.general.gallery_dl);
    let _ = fs::create_dir_all(paths::data_dir());
    // gallery-dl: don't open a browser itself, don't cache the token in its own database,
    // and read the code from stdin even though that is not a terminal.
    fs::write(oauth_conf_path(), "{\"extractor\": {\"oauth\": {\"browser\": false, \"cache\": false, \"input\": true}}}\n")
        .map_err(|e| format!("cannot write {}: {e}", oauth_conf_path().display()))?;

    let mut cmd = Command::new(&tool);
    cmd.args(["--config-ignore", "-c"])
        .arg(oauth_conf_path())
        .arg("oauth:pixiv")
        .current_dir(paths::data_dir())
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUNBUFFERED", "1")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return fail(session, format!("could not start {}: {e}", tool.display())),
    };
    let mut stdin = child.stdin.take().expect("stdin is piped");
    let stdout = child.stdout.take().expect("stdout is piped");
    let stderr = child.stderr.take().expect("stderr is piped");

    let (tx, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        let mut reader = BufReader::new(stdout);
        let mut buf = Vec::new();
        while let Ok(n) = reader.read_until(b'\n', &mut buf) {
            if n == 0 || tx.send(String::from_utf8_lossy(&buf).trim_end().to_string()).is_err() {
                break;
            }
            buf.clear();
        }
    });
    let errs = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let errs_writer = errs.clone();
    thread::spawn(move || {
        use std::io::{BufRead, BufReader};
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            if let Ok(mut v) = errs_writer.lock() {
                v.push(line);
            }
        }
    });

    let started = Instant::now();
    let mut out_lines: Vec<String> = Vec::new();
    let mut url_seen = false;
    let mut code_sent = false;
    loop {
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(line) => {
                if !url_seen {
                    if let Some(url) = find_login_url(&line) {
                        url_seen = true;
                        write_state(&State { session: session.into(), state: "waiting_code".into(), url, ..State::default() });
                    }
                }
                out_lines.push(line);
                if let Some(token) = find_token(&out_lines) {
                    // the token goes straight into Niffler's own gallery-dl.conf and nowhere else
                    return match logins::save_token("pixiv", &token) {
                        Ok(()) => {
                            let _ = child.wait();
                            write_state(&State { session: session.into(), state: "done".into(), ..State::default() });
                            Ok(())
                        }
                        Err(e) => fail(session, e),
                    };
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break, // gallery-dl closed its output
        }

        if !still_mine(session) {
            kill(&mut child); // cancelled, or replaced by a newer login
            let _ = fs::remove_file(code_path());
            return Ok(());
        }
        if url_seen && !code_sent {
            if let Ok(code) = fs::read_to_string(code_path()) {
                let _ = fs::remove_file(code_path());
                if let Ok(code) = check_code(&code) {
                    if writeln!(stdin, "{code}").and_then(|_| stdin.flush()).is_ok() {
                        code_sent = true;
                        write_state(&State { session: session.into(), state: "working".into(), url: String::new(), ..State::default() });
                    }
                }
            } else if started.elapsed() > WAIT_FOR_CODE {
                kill(&mut child);
                return fail(session, "Timed out waiting for you to log in. Try again.".into());
            }
        }
    }

    let _ = child.wait();
    let stderr_lines = errs.lock().map(|v| v.clone()).unwrap_or_default();
    if !still_mine(session) {
        return Ok(());
    }
    fail(session, explain_failure(&out_lines, &stderr_lines))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<String> {
        text.lines().map(String::from).collect()
    }

    #[test]
    fn the_login_address_is_found_in_gallery_dls_output() {
        let url = "https://app-api.pixiv.net/web/v1/login?client=pixiv-android&code_challenge_method=S256&code_challenge=abc";
        assert_eq!(find_login_url(&format!("  {url}  ")), Some(url.to_string()));
        for other in ["", "1) Open your browser's Developer Tools", "https://example.org/login?x", "code:"] {
            assert_eq!(find_login_url(other), None, "{other}");
        }
    }

    #[test]
    fn the_token_is_read_from_the_success_message() {
        let ok = "\nYour 'refresh-token' is\n\nAbc123_-Abc123_-Abc123_-Abc123_-\n\nPut this value into your configuration file as\n'extractor.pixiv.refresh-token'\nto use it.\n";
        assert_eq!(find_token(&lines(ok)).as_deref(), Some("Abc123_-Abc123_-Abc123_-Abc123_-"));
        assert_eq!(find_token(&lines("code: ")), None);
        assert_eq!(find_token(&lines("Your 'refresh-token' is\n")), None, "no token line yet");
        assert_eq!(find_token(&lines("Your 'refresh-token' is\n\nnot a token!\n")), None, "wrong shape: refused");
    }

    #[test]
    fn failures_are_explained() {
        let out = lines("{'error': 'invalid_grant'}\n'code' expired, try again");
        assert!(explain_failure(&out, &[]).contains("30 seconds"));
        let err = lines("[oauth][error] HttpError:  NameResolutionError: Failed to resolve 'oauth.secure.pixiv.net'");
        assert!(explain_failure(&[], &err).starts_with("Could not reach Pixiv"));
        assert_eq!(explain_failure(&[], &lines("[oauth][error] Something odd")), "[oauth][error] Something odd");
        assert_eq!(explain_failure(&[], &[]), "gallery-dl stopped before it gave a token.");
    }

    #[test]
    fn login_codes_are_checked() {
        assert_eq!(check_code("  abcDEF123_-xyz \n").unwrap(), "abcDEF123_-xyz");
        for bad in ["", "short", "has a space inside", "semi;colon;abc;def", &"a".repeat(201), "https://x.test/?code=abcdefghij"] {
            assert!(check_code(bad).is_err(), "{bad}");
        }
    }
}
