//! New secrets are staged under fresh, endpoint-bound references. Existing
//! credentials may be shared with other apps or configs, so never delete them.
use pulsebar_core::{Config, Source, safe_endpoint};
use std::{
    collections::HashMap,
    sync::{Mutex, OnceLock},
};
type Result<T> = std::result::Result<T, &'static str>;
const PREFIX: &str = "pb1-";
const STORE: &str = "Credential store unavailable. Unlock it and retry.";
static TEMP: OnceLock<Mutex<HashMap<String, String>>> = OnceLock::new();

/// Opt-in isolated diagnostic process. Never fall through to the OS backend.
pub fn temporary_credentials() {
    TEMP.get_or_init(Default::default);
}
pub(super) fn service(name: &str) -> &'static str {
    if name.starts_with(PREFIX) {
        "pulsebar"
    } else {
        "pulsebar.bound"
    }
}
/// Validate the complete document, including paused accounts. Ordinary
/// user-chosen CLI names must be unique. Desktop IDs are immutable handles
/// and may be shared only by declarations with the same binding.
pub(super) fn declaration<'a>(cfg: &'a Config, name: &str) -> Result<(&'a Source, bool)> {
    if name.trim().is_empty() || name.trim() != name || name.chars().any(char::is_control) {
        return Err("Invalid credential reference.");
    }
    let managed = name.starts_with(PREFIX);
    if managed
        && (name.len() != PREFIX.len() + 32
            || !name[PREFIX.len()..]
                .bytes()
                .all(|c| c.is_ascii_digit() || matches!(c, b'a'..=b'f')))
    {
        return Err("Invalid desktop credential reference. Re-enter it in Edit.");
    }
    let mut refs = cfg
        .sources
        .iter()
        .flat_map(|s| {
            [
                (s, false, s.key_ref.as_deref()),
                (s, true, s.cookie_ref.as_deref()),
            ]
        })
        .filter(|(_, _, r)| *r == Some(name));
    let (s, cookie, _) = refs
        .next()
        .ok_or("Reference is not declared in config.toml.")?;
    if !safe_endpoint(&s.url)
        || matches!(s.kind.as_str(), "claude" | "codex" | "cursor" | "opencode")
    {
        return Err("Invalid credential target.");
    }
    if refs.any(|(other, header, _)| {
        !managed
            || other.kind != s.kind
            || other.url != s.url
            || header != cookie
            || other.user_id != s.user_id
    }) {
        return Err("Reference declared more than once. Use separate credentials.");
    }
    Ok((s, cookie))
}
pub fn validate(cfg: &Config, s: &Source) -> Result<()> {
    for (r, header) in [(&s.key_ref, false), (&s.cookie_ref, true)] {
        if let Some(name) = r {
            let (target, cookie) = declaration(cfg, name)?;
            if target.kind != s.kind || target.url != s.url || cookie != header {
                return Err("Credential binding mismatch. Re-enter credentials.");
            }
        }
    }
    Ok(())
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Issue {
    Missing,
    Conflict,
    Mismatch,
    Invalid,
    Storage,
}
impl Issue {
    pub fn hint(self) -> &'static str {
        match self {
            Self::Missing => "No binding · enter again",
            Self::Conflict => "Check reference in config",
            Self::Mismatch => "Wrong target · re-enter",
            Self::Invalid => "Invalid entry · re-enter",
            Self::Storage => "Store unavailable · retry",
        }
    }
    pub fn message(self, cookie: bool) -> &'static str {
        match (self, cookie) {
            (Self::Missing, false) => "Token missing or unbound. Re-enter in Edit.",
            (Self::Missing, true) => "Cookie missing or unbound. Re-enter in Edit.",
            (Self::Conflict, false) => "Check token declarations in config.toml.",
            (Self::Conflict, true) => "Check Cookie declarations in config.toml.",
            (Self::Mismatch, false) => "Token exists. Binding mismatch. Re-enter token.",
            (Self::Mismatch, true) => "Cookie exists. Binding mismatch. Re-enter Cookie.",
            (Self::Invalid, false) => "Token exists but is invalid. Re-enter token.",
            (Self::Invalid, true) => "Cookie exists but is invalid. Re-enter Cookie.",
            (Self::Storage, false) => "Token store unavailable. Unlock and retry.",
            (Self::Storage, true) => "Cookie store unavailable. Unlock and retry.",
        }
    }
}
type Check<T> = std::result::Result<T, Issue>;
fn read(name: &str) -> Check<String> {
    if let Some(m) = TEMP.get() {
        return m.lock().unwrap().get(name).cloned().ok_or(Issue::Missing);
    }
    match keyring::Entry::new(service(name), name).and_then(|e| e.get_password()) {
        Ok(raw) => Ok(raw),
        // get_attributes on some backends reads the secret. Never probe the
        // unbound legacy service, even to distinguish absent from legacy.
        Err(keyring::Error::NoEntry) => Err(Issue::Missing),
        Err(_) => Err(Issue::Storage),
    }
}
pub(super) fn secret(s: &Source, name: &str, cookie: bool) -> Check<String> {
    unpack(s, cookie, &read(name)?)
}
fn unpack(s: &Source, cookie: bool, raw: &str) -> Check<String> {
    let (kind, url, is_cookie, value): (String, String, bool, String) =
        serde_json::from_str(raw).map_err(|_| Issue::Invalid)?;
    if kind != s.kind || url != s.url || is_cookie != cookie {
        return Err(Issue::Mismatch);
    }
    if value.trim().is_empty() || reqwest::header::HeaderValue::from_str(&value).is_err() {
        return Err(Issue::Invalid);
    }
    Ok(value)
}
pub(super) fn resolve(s: &Source) -> [Check<Option<String>>; 2] {
    [
        s.key_ref.as_ref().map(|r| secret(s, r, false)).transpose(),
        s.cookie_ref
            .as_ref()
            .map(|r| secret(s, r, true))
            .transpose(),
    ]
}
pub fn inspect(s: &Source) -> [Check<bool>; 2] {
    // Inspect declarations before opening any entry, including from Edit.
    let Some(cfg) = Config::read() else {
        return [Err(Issue::Conflict); 2];
    };
    if validate(&cfg, s).is_err() {
        return [Err(Issue::Conflict); 2];
    }
    resolve(s).map(|result| result.map(|v| v.is_some()))
}
pub(super) fn problem(token: Option<Issue>, cookie: Option<Issue>) -> Option<&'static str> {
    match (token, cookie) {
        (Some(Issue::Conflict), _) | (_, Some(Issue::Conflict)) => {
            Some("Check credential declarations in config.toml.")
        }
        (Some(a), Some(b)) if [a, b].contains(&Issue::Storage) => {
            Some("Token and Cookie unavailable. Unlock store and retry.")
        }
        (Some(_), Some(_)) => Some("Re-enter both token and Cookie in Edit."),
        (Some(issue), None) => Some(issue.message(false)),
        (None, Some(issue)) => Some(issue.message(true)),
        _ => None,
    }
}
fn write(s: &Source, value: &str, cookie: bool) -> Result<String> {
    if value.len() > 16384 || value.chars().any(char::is_control) {
        return Err("Use a single line for each credential.");
    }
    let mut random = [0; 16];
    getrandom::fill(&mut random).map_err(|_| STORE)?;
    let name = format!("{PREFIX}{:032x}", u128::from_ne_bytes(random));
    let data = serde_json::to_string(&(&s.kind, &s.url, cookie, value)).map_err(|_| STORE)?;
    if let Some(m) = TEMP.get() {
        m.lock().unwrap().insert(name.clone(), data);
    } else {
        keyring::Entry::new("pulsebar", &name)
            .and_then(|e| e.set_password(&data))
            .map_err(|_| STORE)?;
    }
    Ok(name)
}
fn rollback(name: &str) {
    if let Some(m) = TEMP.get() {
        m.lock().unwrap().remove(name);
    } else if let Ok(entry) = keyring::Entry::new(service(name), name) {
        let _ = entry.delete_credential();
    }
}
pub fn supported(s: &Source) -> bool {
    pulsebar_core::plan_url(&s.kind).is_some()
        || matches!(s.kind.as_str(), "new-api" | "one-api" | "sub2api")
}
fn persist(before: Option<&Source>, after: Option<&Source>) -> Result<()> {
    Config::account(before, after).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "Name already in use.",
        std::io::ErrorKind::WouldBlock => "Account changed on disk. Cancel and reopen.",
        _ => "Cannot save. Check config and permissions, then retry.",
    })
}
pub fn remove(before: &Source) -> Result<()> {
    persist(Some(before), None)
}
pub fn save(before: Option<&Source>, mut s: Source, key: &str, cookie: &str) -> Result<()> {
    if !supported(&s) || s.name.is_empty() || s.name.chars().any(char::is_control) {
        return Err("Enter a unique account name.");
    }
    if !safe_endpoint(&s.url)
        || s.url.contains(['?', '#', '\\'])
        || s.url.chars().any(char::is_whitespace)
    {
        return Err("Use an HTTPS base URL without query or credentials.");
    }
    if s.user_id
        .as_ref()
        .is_some_and(|v| !v.bytes().all(|b| b.is_ascii_digit()))
    {
        return Err("User ID must contain digits only.");
    }
    if s.balance_alert.is_some_and(|v| !v.is_finite() || v < 0.) {
        return Err("Enter a nonnegative balance threshold.");
    }
    if let Some(old) = before
        && old.name != s.name
        && old.rate_id.is_none()
    {
        s.rate_id = Some(old.account_id());
    }
    let same = before.filter(|v| v.url == s.url && v.kind == s.kind);
    s.key_ref = same.and_then(|v| v.key_ref.clone());
    s.cookie_ref = same.and_then(|v| v.cookie_ref.clone());
    if pulsebar_core::plan_url(&s.kind).is_some() {
        if Config::read().is_some_and(|cfg| {
            cfg.sources
                .iter()
                .any(|x| Some(x) != before && x.same_cli(&s))
        }) {
            return Err("Plan and CLI profile already added.");
        }
        if !s.valid_plan()
            && pulsebar_core::plan_cli(&s.kind)
            && s.balance_alert.is_none_or(|n| n <= 100.)
        {
            return Err("Check the CLI profile name");
        }
        if !s.valid_plan() || !cookie.is_empty() {
            return Err("Check plan settings and threshold (0–100%).");
        }
        if pulsebar_core::plan_cli(&s.kind) {
            if !key.is_empty() {
                return Err("Unexpected key");
            }
        } else if key.is_empty() && s.key_ref.is_none() {
            return Err("Enter a subscription key.");
        }
    }
    if !pulsebar_core::plan_cli(&s.kind)
        && same.is_none()
        && before.is_some_and(|v| v.key_ref.is_some() || v.cookie_ref.is_some())
        && key.is_empty()
        && cookie.is_empty()
    {
        return Err("New destination. Enter fresh credentials.");
    }
    // Validate every retained entry before staging anything. A partial
    // migration leaves both original references and the editor draft intact.
    if !key.is_empty() {
        s.key_ref = None
    }
    if !cookie.is_empty() {
        s.cookie_ref = None
    }
    let [token_state, cookie_state] = inspect(&s);
    if let Some(err) = problem(token_state.err(), cookie_state.err()) {
        return Err(err);
    }
    let mut staged = Vec::new();
    let result = (|| {
        for (value, is_cookie) in [(key, false), (cookie, true)] {
            if !value.is_empty() {
                let name = write(&s, value, is_cookie)?;
                staged.push(name.clone());
                if is_cookie {
                    s.cookie_ref = Some(name)
                } else {
                    s.key_ref = Some(name)
                }
            }
        }
        persist(before, Some(&s))
    })();
    if result.is_err() {
        for name in staged {
            rollback(&name)
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_and_invalid_are_not_verified() {
        let s = Source::default();
        assert_eq!(unpack(&s, false, "broken"), Err(Issue::Invalid));
        let raw = serde_json::to_string(&("", "", false, "bad\nheader")).unwrap();
        assert_eq!(unpack(&s, false, &raw), Err(Issue::Invalid));
        assert_ne!(Issue::Missing.message(true), Issue::Conflict.message(true));
        assert_ne!(
            Issue::Invalid.message(false),
            Issue::Mismatch.message(false)
        );
    }
    #[test]
    fn binding_prevents_retargeting() {
        let s = Source {
            name: "A".into(),
            kind: "one-api".into(),
            url: "https://example.org".into(),
            ..Default::default()
        };
        let mut other = s.clone();
        other.url = "https://other.example.org".into();
        // Verify binding without a native keychain or changing the process backend.
        let raw = serde_json::to_string(&(&s.kind, &s.url, false, "sample")).unwrap();
        assert_eq!(unpack(&s, false, &raw).unwrap(), "sample");
        assert_eq!(unpack(&other, false, &raw), Err(Issue::Mismatch));
        assert!(unpack(&s, true, &raw).is_err());
        other.url = s.url.clone();
        other.kind = "sub2api".into();
        assert!(unpack(&other, false, &raw).is_err());
    }
}

#[cfg(test)]
#[test]
fn failed_write_never_replaces_shared_secret() {
    // A separate process keeps the mock vault independent of other HTTP tests.
    const CHILD: &str = "PULSEBAR_ACCOUNT_TEST";
    if std::env::var_os(CHILD).is_none() {
        let dir = tempfile::tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "accounts::failed_write_never_replaces_shared_secret",
            ])
            .env(CHILD, "1")
            .env("PULSEBAR_HOME", dir.path())
            .status()
            .unwrap();
        assert!(result.success());
        return;
    }
    temporary_credentials();
    Config::initialize().unwrap();
    let mut s = Source {
        name: "Local".into(),
        kind: "one-api".into(),
        url: "https://example.org".into(),
        ..Default::default()
    };
    save(None, s.clone(), "alpha", "beta").unwrap();
    s = Config::read().unwrap().sources.remove(0);
    let key = s.key_ref.as_ref().unwrap();
    let file = pulsebar_core::root().join("config.toml");
    let saved = std::fs::read(&file).unwrap();
    for index in 0..2 {
        let mut partial = s.clone();
        if index == 0 {
            partial.key_ref = Some("missing".into())
        } else {
            partial.cookie_ref = Some("missing".into())
        }
        let state = resolve(&partial).map(|r| r.map(|v| v.is_some()));
        assert_eq!(state[index], Err(Issue::Missing));
        assert_eq!(state[1 - index], Ok(true));
        assert!(save(Some(&partial), partial.clone(), "", "").is_err());
        assert_eq!(saved, std::fs::read(&file).unwrap());
    }
    assert_eq!(secret(&s, key, false).unwrap(), "alpha");
    let mut clone = s.clone();
    clone.name = "Other".into();
    Config::account(None, Some(&clone)).unwrap();
    assert!(save(Some(&s), clone.clone(), "other", "").is_err());
    assert!(save(Some(&s), s.clone(), "other", "bad\nvalue").is_err());
    assert_eq!(TEMP.get().unwrap().lock().unwrap().len(), 2);
    assert_eq!(secret(&s, key, false).unwrap(), "alpha");
    let mut moved = s.clone();
    moved.url = "https://different.example.org".into();
    assert!(save(Some(&s), moved.clone(), "", "").is_err());
    save(Some(&s), moved, "fresh", "").unwrap();
    let moved = Config::read().unwrap().sources.remove(0);
    assert!(moved.cookie_ref.is_none());
    assert!(secret(&moved, key, false).is_err());
    assert_eq!(
        secret(&moved, moved.key_ref.as_ref().unwrap(), false).unwrap(),
        "fresh"
    );
    remove(&moved).unwrap();
    assert_eq!(secret(&clone, key, false).unwrap(), "alpha");
}

#[test]
fn declarations_are_order_independent_and_only_managed_ids_can_be_shared() {
    let mut a = Source {
        name: "A".into(),
        kind: "new-api".into(),
        url: "https://example.org".into(),
        key_ref: Some("team".into()),
        ..Default::default()
    };
    let mut b = a.clone();
    b.name = "B".into();
    let check = |left: &Source, right: &Source, valid: bool| {
        for sources in [
            vec![left.clone(), right.clone()],
            vec![right.clone(), left.clone()],
        ] {
            let c = Config {
                sources,
                ..Default::default()
            };
            for src in &c.sources {
                assert_eq!(validate(&c, src).is_ok(), valid)
            }
        }
    };
    check(&a, &b, false);
    a.key_ref = Some(format!("pb1-{}", "a".repeat(32)));
    b.key_ref = a.key_ref.clone();
    check(&a, &b, true);
    let mut target = b.clone();
    target.url.push_str("/other");
    check(&a, &target, false);
    let mut header = b.clone();
    header.cookie_ref = header.key_ref.take();
    check(&a, &header, false);
    let mut provider = b.clone();
    provider.kind = "one-api".into();
    check(&a, &provider, false);
    let mut user = b.clone();
    user.user_id = Some("42".into());
    check(&a, &user, false);
    assert!(declaration(&Config::default(), "pb1-short").is_err());
}
