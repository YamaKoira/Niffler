// Niffler: one binary, two modes.
//  * Started by Firefox (native messaging)  -> host mode, see host.rs
//  * Started by you or by a background job  -> command line

mod host;
mod jobs;
mod logins;
mod paths;
mod pixiv_login;
mod settings;
mod shell;
mod tools;
mod yile;

use settings::Settings;
use std::env;
use std::process::ExitCode;

// The add-on that may start us. A development build (setup.bat) is compiled with
// NIFFLER_EXT_ID set, so it answers to the dev add-on and not to the installed one.
/// True for the development copy (setup.bat), false for the real release build.
const DEV_BUILD: bool = match option_env!("NIFFLER_EXT_ID") {
    Some(id) => !id.is_empty(),
    None => false,
};

fn build_label() -> String {
    if DEV_BUILD {
        format!("Niffler {VERSION} (dev build, answers to add-on {EXTENSION_ID})")
    } else {
        format!("Niffler {VERSION} (release)")
    }
}

const EXTENSION_ID: &str = match option_env!("NIFFLER_EXT_ID") {
    Some(id) if !id.is_empty() => id,
    _ => "niffler@niffler-yamakoira",
};
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How Firefox starts a native host: it passes the manifest path and the add-on ID.
/// Which add-ons may start Niffler is decided by Firefox, from the allowed_extensions in
/// the host's manifest file.
fn is_host_launch(args: &[String]) -> bool {
    args.iter().any(|a| a == EXTENSION_ID || YARN_IDS.contains(&a.as_str()))
}

/// Yarn (Yile's Firefox add-on) may start us too, to list our downloads in its popup and open, show (in Yile),
/// cancel or clear them. The installer lists it in allowed_extensions; anything else it asks is refused (host::run).
/// The real Yarn, and its test copy (Yile's yarn-dev.bat), which only the dev setup here lets in.
const YARN_IDS: [&str; 2] = ["yarn@yile-yamakoira", "yarn-dev@yile-yamakoira"];

fn started_by_yarn(args: &[String]) -> bool {
    args.iter().any(|a| YARN_IDS.contains(&a.as_str()))
}

fn main() -> ExitCode {
    // Firefox launches native hosts as: niffler <manifest path> <extension id>
    let launch_args: Vec<String> = env::args().collect();
    if is_host_launch(&launch_args) {
        host::run(started_by_yarn(&launch_args));
        return ExitCode::SUCCESS;
    }

    let args: Vec<String> = env::args().skip(1).collect();
    let rest = &args[args.len().min(1)..];
    let result = match args.first().map(String::as_str) {
        Some("download") => cmd_download(rest),
        Some("run") => cmd_run(rest),
        // Started in the background by the Firefox add-on's "Log in to Pixiv": see pixiv_login.rs
        Some("pixiv-login") => pixiv_login::run_helper(rest.first().map(String::as_str).unwrap_or("")),
        Some("jobs") => cmd_jobs(),
        Some("kill") => cmd_kill(rest),
        Some("clear") => cmd_clear(),
        Some("settings") => cmd_settings(),
        Some("version") | Some("--version") => {
            println!("{}", build_label());
            Ok(())
        }
        _ => {
            help();
            Ok(())
        }
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn help() {
    println!("{}", build_label());
    println!();
    println!("  niffler download <url> [--ugoira video|image]   download now, with a live count");
    println!("  niffler jobs             list downloads and their status");
    println!("  niffler kill <id>        stop a download (gallery-dl)");
    println!("  niffler clear            forget finished downloads");
    println!("  niffler settings         show where settings.toml is (creates it if missing)");
    println!("  niffler version          show which build this is (release or dev)");
    println!();
    println!("Right-click downloads from Firefox start the same jobs in the background.");
}

fn parse_id(rest: &[String]) -> Result<u32, String> {
    rest.first()
        .and_then(|s| s.trim_start_matches('#').parse().ok())
        .ok_or_else(|| "give a job number, e.g. 3".to_string())
}

fn cmd_download(rest: &[String]) -> Result<(), String> {
    let url = rest.first().ok_or("give a URL")?;
    // optional: --ugoira video|image (what to make of Pixiv ugoira; default = your setting)
    let ugoira = match rest.get(1).map(String::as_str) {
        Some("--ugoira") => rest.get(2).map(String::as_str).ok_or("--ugoira needs video or image")?,
        Some(other) => return Err(format!("unknown option {other}")),
        None => "",
    };
    let started = jobs::start(url, ugoira)?;
    println!("Job #{} -> {}", started.job.id, started.job.dir);
    jobs::run(started.job.id, true)?;
    let job = jobs::get(started.job.id).ok_or("job vanished")?;
    match job.status.as_str() {
        "done" => {
            println!("Done: {}", job.progress);
            if !job.note.is_empty() {
                println!("{}", job.note);
            }
        }
        "cancelled" => println!("Cancelled."),
        _ => return Err(job.error),
    }
    Ok(())
}

/// Used by the background process Firefox starts. No terminal output.
fn cmd_run(rest: &[String]) -> Result<(), String> {
    let id = parse_id(rest)?;
    let result = jobs::run(id, false);
    if let Err(e) = &result {
        paths::log(&format!("run #{id}: {e}"));
    }
    result
}

fn cmd_jobs() -> Result<(), String> {
    let list = jobs::list();
    if list.is_empty() {
        println!("No downloads yet.");
    }
    for j in list {
        println!("#{:<4} {:<9} {}", j.id, j.status, j.url);
        let detail = match j.status.as_str() {
            "done" | "cancelled" | "running" => j.progress,
            "error" => j.error,
            _ => String::new(),
        };
        if !detail.is_empty() {
            println!("      {detail}");
        }
    }
    Ok(())
}

fn cmd_kill(rest: &[String]) -> Result<(), String> {
    let id = parse_id(rest)?;
    jobs::cancel(id)?;
    println!("Job #{id} cancelled.");
    Ok(())
}

fn cmd_clear() -> Result<(), String> {
    println!("Removed {} finished job(s).", jobs::clear_finished());
    Ok(())
}

fn cmd_settings() -> Result<(), String> {
    Settings::load()?;
    println!("{}", paths::settings_path().display());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_build_says_what_it_is() {
        let label = super::build_label();
        assert!(label.starts_with("Niffler "));
        if super::DEV_BUILD {
            assert!(label.contains("dev build"));
        } else {
            assert!(label.ends_with("(release)"));
        }
    }

    #[test]
    fn extension_id_looks_like_an_addon_id() {
        assert!(super::EXTENSION_ID.contains('@'));
        assert!(!super::EXTENSION_ID.contains(' '));
    }

    #[test]
    fn firefox_starts_the_host_with_the_addon_id() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(super::is_host_launch(&a(&["niffler", "/x/io.niffler.host.json", super::EXTENSION_ID])));
        // normal command line use is not a host launch
        assert!(!super::is_host_launch(&a(&["niffler"])));
        assert!(!super::is_host_launch(&a(&["niffler", "download", "https://x.test/v"])));
        assert!(!super::is_host_launch(&a(&["niffler", "version"])));
    }
}

#[cfg(test)]
mod yarn_tests {
    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn yarn_may_start_the_host_but_only_as_yarn() {
        let args = a(&["x", "/x/host.json", super::YARN_IDS[0]]);
        assert!(super::started_by_yarn(&a(&["x", "/x/host.json", super::YARN_IDS[1]])));
        assert!(super::is_host_launch(&args));
        assert!(super::started_by_yarn(&args));
        assert!(!super::started_by_yarn(&a(&["x", "/x/host.json", super::EXTENSION_ID])));
    }
}
