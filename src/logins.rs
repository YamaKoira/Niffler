//! Site logins. gallery-dl reads them from Niffler's own gallery-dl.conf (JSON):
//! {"extractor": {"pixiv": {"refresh-token": "..."}}}.
//! The text functions are pure so they can be tested; the file functions add the file handling.

use crate::paths;
use serde_json::{json, Map, Value};
use std::fs;

/// Sites Niffler can log in to, and the gallery-dl setting that holds the login.
fn key_for(site: &str) -> Result<&'static str, String> {
    match site {
        "pixiv" => Ok("refresh-token"),
        other => Err(format!("no login for '{other}'")),
    }
}

/// Sites that log in with an API key: the form's field names, and the gallery-dl setting each
/// one is stored in. The first field is the account (shown back to you), the second the secret.
/// e621 wants your user name and API key (gallery-dl calls the key "password"); Gelbooru and
/// rule34.xxx want your user ID and API key.
fn api_fields(site: &str) -> Result<[(&'static str, &'static str); 2], String> {
    match site {
        "e621" => Ok([("username", "username"), ("api_key", "password")]),
        "gelbooru" | "rule34" => Ok([("user_id", "user-id"), ("api_key", "api-key")]),
        other => Err(format!("no API key login for '{other}'")),
    }
}

/// Names of the sites that have an API key login.
pub const API_SITES: [&str; 3] = ["e621", "gelbooru", "rule34"];

/// Checks what was typed into the form and returns (setting, value) pairs, in field order.
pub fn check_api_values(site: &str, values: &Map<String, Value>) -> Result<Vec<(&'static str, String)>, String> {
    let mut out = Vec::new();
    for (field, setting) in api_fields(site)? {
        let v = values.get(field).and_then(Value::as_str).unwrap_or("").trim().to_string();
        let label = field.replace('_', " ");
        if v.is_empty() {
            return Err(format!("Fill in the {label}."));
        }
        if v.len() > 200 || v.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!("That doesn't look like a {label} (spaces or too long)."));
        }
        if field == "user_id" && !v.chars().all(|c| c.is_ascii_digit()) {
            let name = if site == "rule34" { "rule34.xxx" } else { "Gelbooru" };
            return Err(format!("The {name} user ID is a number (see your account's options page)."));
        }
        out.push((setting, v));
    }
    Ok(out)
}

pub fn set_api_keys(text: &str, site: &str, values: &Map<String, Value>) -> Result<String, String> {
    let pairs = check_api_values(site, values)?;
    let mut root = parse(text)?;
    let table = site_table(&mut root, site)?;
    for (setting, v) in pairs {
        table.insert(setting.into(), Value::String(v));
    }
    Ok(to_text(&root))
}

pub fn clear_api_keys(text: &str, site: &str) -> Result<String, String> {
    let fields = api_fields(site)?;
    let mut root = parse(text)?;
    if let Some(table) = root.get_mut("extractor").and_then(Value::as_object_mut).and_then(|e| e.get_mut(site)).and_then(Value::as_object_mut) {
        for (_, setting) in fields {
            table.remove(setting);
        }
    }
    Ok(to_text(&root))
}

/// The account of a saved API key login (user name / user ID), or None when the login is not
/// complete. The key itself is never handed back.
pub fn api_account(text: &str, site: &str) -> Option<String> {
    let [(_, account), (_, secret)] = api_fields(site).ok()?;
    let v: Value = serde_json::from_str(text).ok()?;
    let get = |k: &str| v["extractor"][site][k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    get(secret)?;
    get(account)
}

/// A Pixiv refresh token is one long URL-safe word. Anything else is a paste mistake.
pub fn check_token(token: &str) -> Result<(), String> {
    let t = token.trim();
    if t.len() < 20 || t.len() > 300 {
        return Err("That doesn't look like a refresh token (wrong length).".into());
    }
    if !t.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err("That doesn't look like a refresh token (unexpected characters).".into());
    }
    Ok(())
}

fn parse(text: &str) -> Result<Map<String, Value>, String> {
    if text.trim().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_str::<Value>(text) {
        Ok(Value::Object(map)) => Ok(map),
        Ok(_) => Err("gallery-dl.conf must contain one JSON object, so it was left untouched.".into()),
        Err(e) => Err(format!("gallery-dl.conf is not valid JSON, so it was left untouched: {e}")),
    }
}

fn site_table<'a>(root: &'a mut Map<String, Value>, site: &str) -> Result<&'a mut Map<String, Value>, String> {
    let extractor = root.entry("extractor").or_insert_with(|| json!({}));
    let extractor = extractor.as_object_mut().ok_or("'extractor' in gallery-dl.conf is not an object")?;
    let table = extractor.entry(site).or_insert_with(|| json!({}));
    table.as_object_mut().ok_or_else(|| format!("'{site}' in gallery-dl.conf is not an object"))
}

pub fn set_token(text: &str, site: &str, token: &str) -> Result<String, String> {
    let key = key_for(site)?;
    check_token(token)?;
    let mut root = parse(text)?;
    site_table(&mut root, site)?.insert(key.into(), Value::String(token.trim().to_string()));
    Ok(to_text(&root))
}

pub fn clear_token(text: &str, site: &str) -> Result<String, String> {
    let key = key_for(site)?;
    let mut root = parse(text)?;
    if let Some(table) = root.get_mut("extractor").and_then(Value::as_object_mut).and_then(|e| e.get_mut(site)).and_then(Value::as_object_mut) {
        table.remove(key);
    }
    Ok(to_text(&root))
}

pub fn has_token(text: &str, site: &str) -> bool {
    let Ok(key) = key_for(site) else { return false };
    serde_json::from_str::<Value>(text)
        .ok()
        .and_then(|v| v["extractor"][site][key].as_str().map(|t| !t.trim().is_empty()))
        .unwrap_or(false)
}

fn to_text(root: &Map<String, Value>) -> String {
    let mut text = serde_json::to_string_pretty(root).unwrap_or_default();
    text.push('\n');
    text
}

// ---- the file ----

fn read_conf() -> String {
    fs::read_to_string(paths::gallery_conf_path()).unwrap_or_default()
}

/// For changing it: a file that's there but can't be read right now must not be taken as empty, or saving one login
/// would throw away all the others (and everything else in it).
fn conf_for_change() -> Result<String, String> {
    let path = paths::gallery_conf_path();
    match fs::read_to_string(&path) {
        Ok(t) => Ok(t),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read {}: {e}", path.display())),
    }
}

fn write_conf(text: &str) -> Result<(), String> {
    let path = paths::gallery_conf_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("conf.tmp");
    let _ = fs::remove_file(&tmp); // (so the mode below counts)
    let mut opts = fs::OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        // a login is a secret: only you may read this file, from the first moment on
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    opts.open(&tmp)
        .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
        .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, &path).map_err(|e| format!("cannot replace {}: {e}", path.display()))
}

pub fn save_token(site: &str, token: &str) -> Result<(), String> {
    write_conf(&set_token(&conf_for_change()?, site, token)?)
}

pub fn remove_token(site: &str) -> Result<(), String> {
    write_conf(&clear_token(&conf_for_change()?, site)?)
}

pub fn logged_in(site: &str) -> bool {
    has_token(&read_conf(), site)
}

pub fn save_api_keys(site: &str, values: &Map<String, Value>) -> Result<(), String> {
    write_conf(&set_api_keys(&conf_for_change()?, site, values)?)
}

pub fn remove_api_keys(site: &str) -> Result<(), String> {
    write_conf(&clear_api_keys(&conf_for_change()?, site)?)
}

pub fn api_account_of(site: &str) -> Option<String> {
    api_account(&read_conf(), site)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: &str = "abcDEF123_-abcDEF123_-abcDEF123_-abcDEF123_-";

    #[test]
    fn tokens_are_checked_before_anything_is_written() {
        assert!(check_token(TOKEN).is_ok());
        assert!(check_token(&format!("  {TOKEN}\n")).is_ok(), "surrounding space is fine");
        for bad in ["", "short", "has space inside has space inside", "quote\"quote\"quote\"quote\"quote", &"a".repeat(301), "https://app-api.pixiv.net/x?y=1abcdefghijklmnop"] {
            assert!(check_token(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_token_goes_into_the_pixiv_section_and_keeps_everything_else() {
        let conf = "{\n    \"extractor\": {\n        \"generic\": {\"enabled\": true},\n        \"base-directory\": \"/x\"\n    },\n    \"output\": {\"mode\": \"auto\"}\n}\n";
        let out = set_token(conf, "pixiv", TOKEN).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["extractor"]["pixiv"]["refresh-token"], TOKEN);
        assert_eq!(v["extractor"]["generic"]["enabled"], true);
        assert_eq!(v["extractor"]["base-directory"], "/x");
        assert_eq!(v["output"]["mode"], "auto");
        let keys: Vec<_> = v.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["extractor", "output"], "the order of your keys is kept");
        assert!(has_token(&out, "pixiv"));
    }

    #[test]
    fn a_token_can_be_added_to_an_empty_or_missing_config_and_replaced() {
        for start in ["", "  \n", "{}", "{\"extractor\": {}}"] {
            let out = set_token(start, "pixiv", TOKEN).unwrap();
            assert!(has_token(&out, "pixiv"), "{start:?}");
        }
        let first = set_token("", "pixiv", TOKEN).unwrap();
        let other = "zzzzzzzzzzzzzzzzzzzzzzzzzzzz";
        let second = set_token(&first, "pixiv", other).unwrap();
        let v: Value = serde_json::from_str(&second).unwrap();
        assert_eq!(v["extractor"]["pixiv"]["refresh-token"], other);
    }

    #[test]
    fn logging_out_removes_only_the_token() {
        let conf = "{\"extractor\": {\"pixiv\": {\"refresh-token\": \"abcDEF123_-abcDEF123_-abcDEF123_-\", \"ugoira\": true}}}";
        let out = clear_token(conf, "pixiv").unwrap();
        assert!(!has_token(&out, "pixiv"));
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["extractor"]["pixiv"]["ugoira"], true);
        // nothing to remove is fine too
        assert!(!has_token(&clear_token("", "pixiv").unwrap(), "pixiv"));
    }

    #[test]
    fn a_config_that_is_not_json_is_never_overwritten() {
        let err = set_token("{ not json", "pixiv", TOKEN).unwrap_err();
        assert!(err.contains("left untouched"));
        assert!(clear_token("[1, 2]", "pixiv").unwrap_err().contains("one JSON object"));
        assert!(set_token("{\"extractor\": 3}", "pixiv", TOKEN).is_err());
    }

    fn vals(a: &str, k: &str) -> Map<String, Value> {
        let mut m = Map::new();
        m.insert(if a.chars().all(|c| c.is_ascii_digit()) { "user_id" } else { "username" }.into(), json!(a));
        m.insert("api_key".into(), json!(k));
        m
    }

    #[test]
    fn e621_and_gelbooru_keys_go_to_the_settings_gallery_dl_reads() {
        let out = set_api_keys("{\"extractor\": {\"e621\": {\"sleep\": 2}}}", "e621", &vals("someone", "KEY123")).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["extractor"]["e621"]["username"], "someone");
        assert_eq!(v["extractor"]["e621"]["password"], "KEY123", "gallery-dl calls the e621 API key 'password'");
        assert_eq!(v["extractor"]["e621"]["sleep"], 2, "other settings are kept");
        let out = set_api_keys(&out, "gelbooru", &vals("12345", "abcdef")).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["extractor"]["gelbooru"]["user-id"], "12345");
        assert_eq!(v["extractor"]["gelbooru"]["api-key"], "abcdef");
        assert_eq!(api_account(&out, "e621").as_deref(), Some("someone"));
        assert_eq!(api_account(&out, "gelbooru").as_deref(), Some("12345"));
    }

    #[test]
    fn rule34_keys_go_to_the_settings_gallery_dl_reads() {
        let out = set_api_keys("{\"extractor\": {\"rule34\": {\"sleep\": 2}}}", "rule34", &vals("67890", "r34key")).unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(v["extractor"]["rule34"]["user-id"], "67890");
        assert_eq!(v["extractor"]["rule34"]["api-key"], "r34key");
        assert_eq!(v["extractor"]["rule34"]["sleep"], 2, "other settings are kept");
        assert!(v["extractor"].get("gelbooru").is_none(), "Gelbooru's login is a separate entry");
        assert_eq!(api_account(&out, "rule34").as_deref(), Some("67890"));
        let mut bad_id = Map::new();
        bad_id.insert("user_id".into(), json!("abc"));
        bad_id.insert("api_key".into(), json!("K"));
        assert!(set_api_keys("", "rule34", &bad_id).unwrap_err().contains("rule34.xxx user ID is a number"));
        let out = clear_api_keys(&out, "rule34").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(api_account(&out, "rule34"), None);
        assert_eq!(v["extractor"]["rule34"]["sleep"], 2);
        assert!(v["extractor"]["rule34"].get("api-key").is_none());
    }

    #[test]
    fn api_keys_are_checked_and_removed_cleanly() {
        assert!(set_api_keys("", "e621", &vals("someone", "")).unwrap_err().contains("api key"));
        assert!(set_api_keys("", "e621", &vals("some one", "K")).is_err());
        let mut bad_id = Map::new();
        bad_id.insert("user_id".into(), json!("abc"));
        bad_id.insert("api_key".into(), json!("K"));
        assert!(set_api_keys("", "gelbooru", &bad_id).unwrap_err().contains("number"));
        assert!(set_api_keys("", "twitter", &vals("a", "b")).unwrap_err().contains("no API key login"));
        let out = set_api_keys("{\"extractor\": {\"e621\": {\"sleep\": 2}}}", "e621", &vals("someone", "K")).unwrap();
        let out = clear_api_keys(&out, "e621").unwrap();
        let v: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(api_account(&out, "e621"), None);
        assert_eq!(v["extractor"]["e621"]["sleep"], 2);
        assert!(v["extractor"]["e621"].get("password").is_none());
        assert!(set_api_keys("{ not json", "e621", &vals("a", "b")).unwrap_err().contains("left untouched"));
    }

    #[test]
    fn only_known_sites_have_logins() {
        assert!(set_token("", "twitter", TOKEN).unwrap_err().contains("no login"));
        assert!(!has_token("{}", "twitter"));
        assert!(!has_token("not json", "pixiv"));
        assert!(!has_token("{\"extractor\": {\"pixiv\": {\"refresh-token\": \"  \"}}}", "pixiv"));
    }
}
