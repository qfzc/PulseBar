//! Translation is confined to presentation. Snapshots and config IDs stay canonical.
use std::sync::atomic::{AtomicBool, Ordering};
static CHINESE: AtomicBool = AtomicBool::new(false);

fn resolve(tag: &str) -> bool {
    let tag = tag
        .trim()
        .split(['.', '@'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    let mut parts = tag.split(['-', '_']);
    parts.next() == Some("zh") && matches!(parts.next(), None | Some("cn" | "hans" | "sg" | "my"))
}
/// Canonical preference for both the settings picker and CLI.
pub fn preference(pref: &str) -> &'static str {
    match pref.trim() {
        "" | "system" => "system",
        tag if resolve(tag) => "zh-CN",
        _ => "en",
    }
}

fn system_language() -> bool {
    // CFLocaleCopyPreferredLanguages and GetUserPreferredUILanguages work
    // without an inherited shell environment.
    #[cfg(any(target_os = "macos", windows))]
    {
        resolve(&sys_locale::get_locale().unwrap_or_default())
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let get = |name: &str| std::env::var(name).ok().filter(|s| !s.is_empty());
        let locale = get("LC_ALL")
            .or_else(|| get("LC_MESSAGES"))
            .or_else(|| get("LANG"));
        let lang = get("LANGUAGE");
        let selected = locale.as_deref().unwrap_or_default();
        if matches!(selected, "C" | "POSIX") {
            return false;
        }
        resolve(
            lang.as_deref()
                .and_then(|v| v.split(':').find(|s| !s.is_empty()))
                .unwrap_or(selected),
        )
    }
}
pub fn select(pref: &str) -> bool {
    let pref = preference(pref);
    let zh = if pref == "system" {
        static SYSTEM: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *SYSTEM.get_or_init(system_language)
    } else {
        pref == "zh-CN"
    };
    CHINESE.swap(zh, Ordering::Relaxed) != zh
}
fn catalogue(key: &str, zh: bool) -> &str {
    if !zh {
        return key;
    }
    macro_rules! messages {
        ($($en:literal => $cn:literal,)*) => {
            match key { $($en => $cn,)* _ => key }
        }
    }
    include!("messages.in")
}
pub fn tr(key: &str) -> &str {
    catalogue(key, CHINESE.load(Ordering::Relaxed))
}
pub fn msg(key: &str, args: &[&str]) -> String {
    let mut parts = tr(key).split("{}");
    debug_assert_eq!(key.matches("{}").count(), args.len());
    let mut result = parts.next().unwrap_or_default().to_owned();
    for (arg, tail) in args.iter().zip(parts) {
        result.push_str(arg);
        result.push_str(tail)
    }
    result
}
/// Translate only PulseBar-owned card fields, never names or external payloads.
pub fn card_text(id: &str, value: &str) -> String {
    if id.starts_with("external/") && value != "Plugin failed or timed out" {
        return value.to_owned();
    }
    if let Some(gpu) = value
        .strip_suffix(" temperature")
        .filter(|g| g.starts_with("GPU "))
    {
        return msg("{} temperature", &[gpu]);
    }
    tr(value).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn variants() {
        for tag in ["zh", "zh_CN.UTF-8", "zh-Hans-HK", "ZH_sg"] {
            assert!(resolve(tag))
        }
        for tag in ["zh-Hant-CN", "zh_TW", "en", "fr", "zhx", "C", ""] {
            assert!(!resolve(tag))
        }
    }
    #[test]
    fn resources() {
        macro_rules! messages {($($en:literal => $cn:literal,)*)=>{[$(($en,$cn)),*]}}
        let rows = include!("messages.in");
        let mut keys = std::collections::HashSet::new();
        for (en, cn) in rows {
            assert!(keys.insert(en));
            assert!(!cn.is_empty());
            assert_eq!(en.matches("{}").count(), cn.matches("{}").count(), "{en}");
            assert_eq!(catalogue(en, false), en);
            assert_eq!(catalogue(en, true), cn)
        }
    }
}
