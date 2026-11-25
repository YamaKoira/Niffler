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

fn write_conf(text: &str) -> Result<(), String> {
    let path = paths::gallery_conf_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    #[cfg(unix)]
    {
        // a login is a secret: only you may read this file
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
    }
    fs::rename(&tmp, &path).map_err(|e| format!("cannot replace {}: {e}", path.display()))
}

pub fn save_token(site: &str, token: &str) -> Result<(), String> {
    write_conf(&set_token(&read_conf(), site, token)?)
}

pub fn remove_token(site: &str) -> Result<(), String> {
    write_conf(&clear_token(&read_conf(), site)?)
}

pub fn logged_in(site: &str) -> bool {
    has_token(&read_conf(), site)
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

    #[test]
    fn only_known_sites_have_logins() {
        assert!(set_token("", "twitter", TOKEN).unwrap_err().contains("no login"));
        assert!(!has_token("{}", "twitter"));
        assert!(!has_token("not json", "pixiv"));
        assert!(!has_token("{\"extractor\": {\"pixiv\": {\"refresh-token\": \"  \"}}}", "pixiv"));
    }
}
