//! Account quotas only. No conversation history, credential files or cost estimates.
mod agy;
mod smart;
pub use smart::agy_sleep;
mod cli;
pub mod plans;
pub const AGY: &str = "antigravity-subscription";
pub const AGY_B: &str = "antigravity-subscription-b";
pub fn is_agy(id: &str) -> bool {
    matches!(id, AGY | AGY_B)
}
#[cfg(target_os = "macos")]
mod control;
pub mod profile;
#[cfg(unix)]
mod terminal;
use pulsebar_core::*;
use serde::Serialize;
use serde_json::Value;
use std::{sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::Instant};

pub const CODEX: &str = "codex-subscription";
pub const CLAUDE: &str = "claude-subscription";
type Result<T> = std::result::Result<T, &'static str>;
const EMPTY: &str = "no_current_windows";
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Window {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub remaining_count: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_count: Option<u64>,
    pub used_percent: f64,
    pub remaining_percent: f64,
    pub resets_at: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_minutes: Option<i64>,
}
impl Window {
    fn new(used: f64, reset: Option<i64>, minutes: Option<i64>, at: i64) -> Option<Self> {
        if !(0.0..=100.0).contains(&used) || reset.is_some_and(|r| r <= at || r > 253402300799) {
            return None;
        }
        Some(Self {
            remaining_count: None,
            total_count: None,
            used_percent: used,
            remaining_percent: 100. - used,
            resets_at: reset,
            window_minutes: minutes,
        })
    }
}
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct Reading {
    // Optional provider identity, scoped to the process and never serialized.
    #[serde(skip)]
    principal: Option<u64>,
    #[serde(skip)]
    smart_cache: bool,
    pub source: String,
    pub sampled_at: i64,
    pub available: bool,
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan: Option<String>,
    pub five_hour: Option<Window>,
    pub seven_day: Option<Window>,
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub additional: std::collections::BTreeMap<String, Window>,
}
fn tag(s: &str) -> Option<String> {
    (!s.is_empty()
        && s.len() <= 48
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_. ".contains(&b)))
    .then(|| s.into())
}
impl Reading {
    pub fn display_lifetime(&self) -> i64 {
        if self.smart_cache { smart::IDLE } else { 300 }
    }
    fn at(source: &str, sampled_at: i64) -> Self {
        Self {
            source: source.into(),
            sampled_at,
            ..Default::default()
        }
    }
    fn finish(mut self) -> Result<Self> {
        self.available = self.five_hour.is_some() || self.seven_day.is_some();
        self.available.then_some(self).ok_or(EMPTY)
    }
    pub fn windows(&self) -> impl Iterator<Item = (&str, &Window)> {
        self.five_hour
            .iter()
            .map(|w| ("5h", w))
            .chain(self.seven_day.iter().map(|w| ("7d", w)))
            .chain(self.additional.iter().map(|(k, w)| (k.as_str(), w)))
    }
    fn cards(&self) -> Vec<Card> {
        let mut cards = vec![];
        for (key, w) in self.windows() {
            if let Some(left) = w.remaining_count {
                cards.push(Card::ProgressBar {
                    label: key.into(),
                    used: left as f64,
                    total: w.total_count.unwrap_or_default() as f64,
                    unit: "remaining_count".into(),
                    reset_hint: w.resets_at.map(|t| t.to_string()),
                });
            } else {
                cards.push(Card::ProgressBar {
                    label: key.into(),
                    used: w.used_percent,
                    total: 100.,
                    unit: "%".into(),
                    reset_hint: w.resets_at.map(|t| t.to_string()),
                });
            }
            if let Some(m) = w.window_minutes {
                cards.push(metric(key, m, "min"))
            }
        }
        if let Some(e) = &self.error {
            cards.push(warning("Availability", e))
        }
        if let Some(p) = &self.plan {
            cards.push(metric("Plan", p, ""))
        }
        cards.push(metric("Source", &self.source, ""));
        cards.push(metric("Sampled", self.sampled_at, "unix"));
        cards
    }
}
/// Typed adapter for desktop and CLI. Card labels are internal keys, never parsed from summary text.
pub fn reading(s: &Snapshot) -> Option<Reading> {
    if !s.id.starts_with("plan/") && !matches!(s.id.as_str(), CODEX | CLAUDE | AGY | AGY_B) {
        return None;
    }
    let mut r = Reading::default();
    for card in &s.cards {
        match card {
            Card::MetricValue {
                label, value, unit, ..
            } => match label.as_str() {
                "Plan" => r.plan = Some(value.clone()),
                "Source" => r.source = value.clone(),
                "Smart cache" => r.smart_cache = true,
                "Sampled" => r.sampled_at = value.parse().ok()?,
                "Availability" => r.error = Some(value.clone()),
                key if unit == "min" => {
                    let w = match key {
                        "5h" => r.five_hour.as_mut(),
                        "7d" => r.seven_day.as_mut(),
                        _ => r.additional.get_mut(key),
                    }?;
                    w.window_minutes = value.parse().ok();
                }
                _ => (),
            },
            Card::ProgressBar {
                label,
                used,
                reset_hint,
                total,
                unit,
            } => {
                let count = unit == "remaining_count";
                let mut w = Window::new(
                    if count { 0. } else { *used },
                    reset_hint.as_ref().and_then(|t| t.parse().ok()),
                    None,
                    0,
                )?;
                if count {
                    w.set_count(*used as u64, (*total > 0.).then_some(*total as u64));
                }
                match label.as_str() {
                    "5h" => r.five_hour = Some(w),
                    "7d" => r.seven_day = Some(w),
                    _ => {
                        r.additional.insert(label.clone(), w);
                    }
                }
            }
            _ => (),
        }
    }
    r.available = (is_agy(&s.id) || s.id.starts_with("plan/")) && !r.additional.is_empty()
        || r.five_hour.is_some()
        || r.seven_day.is_some();
    (!r.source.is_empty()).then_some(r)
}

fn codex(v: &Value, at: i64) -> Result<Reading> {
    let pools = &v["rateLimitsByLimitId"];
    let main = if pools["codex"].is_object() {
        &pools["codex"]
    } else {
        &v["rateLimits"]
    };
    let mut r = Reading::at("codex-app-server", at);
    r.plan = main["planType"].as_str().and_then(tag);
    let mut add = |pool: &Value, id: &str| {
        for slot in ["primary", "secondary"] {
            let x = &pool[slot];
            let Some(m) = x["windowDurationMins"].as_i64().filter(|m| *m > 0) else {
                continue;
            };
            let reset = match &x["resetsAt"] {
                Value::Null => None,
                v => match v.as_i64() {
                    Some(t) => Some(t),
                    None => continue,
                },
            };
            let Some(w) = x["usedPercent"]
                .as_f64()
                .and_then(|u| Window::new(u, reset, Some(m), at))
            else {
                continue;
            };
            match (id, m) {
                ("codex", 300) => r.five_hour = Some(w),
                ("codex", 10080) => r.seven_day = Some(w),
                _ => {
                    r.additional.insert(format!("{id} {m}m"), w);
                }
            }
        }
    };
    // Both projections come from this one RPC. Only merge the legacy
    // projection when it identifies the same main pool and identity.
    let legacy = &v["rateLimits"];
    if pools["codex"].is_object()
        && legacy["limitId"] == "codex"
        && main["limitId"].as_str().is_none_or(|id| id == "codex")
        // A single weekly main pool is authoritative. A legacy 300-minute
        // slot cannot add a second window the named pool never declared.
        && (!["primary","secondary"].iter().any(|k| main[*k]["windowDurationMins"] == 10080)
            || ["primary","secondary"].iter().any(|k| main[*k]["windowDurationMins"] == 300))
        // A legacy projection with a missing or different identity must
        // never hydrate another workspace's primary pool.
        && ["planType", "accountId", "userId", "workspaceId"]
            .into_iter()
            .all(|key| legacy[key] == main[key])
        && ["accountId", "userId"].into_iter().any(|key| legacy[key].as_str().is_some_and(|v| !v.is_empty()))
    {
        add(legacy, "codex")
    }
    if main["limitId"].as_str().is_none_or(|id| id == "codex") {
        add(main, "codex")
    }
    if let Some(map) = pools.as_object() {
        for (id, pool) in map.iter().take(32) {
            if id != "codex" && tag(id).is_some() {
                add(pool, id)
            }
        }
    }
    r.finish()
}
#[derive(Default)]
pub(super) struct Providers([Arc<Mutex<Cache>>; 4]);
#[derive(Default)]
struct Cache {
    last: Option<(Instant, Reading)>,
    failures: u32,
    binding: Option<profile::Selection>,
    refresh_after: Option<Instant>,
}
impl Providers {
    pub(super) fn plugins(&mut self, cfg: &Config) -> Vec<Plugin> {
        [CODEX, CLAUDE, AGY, AGY_B]
            .into_iter()
            .zip(&mut self.0)
            .filter(|(id, _)| *id != AGY_B || std::env::var_os("PULSEBAR_AGY_HOME_B").is_some())
            .map(|(id, cache)| {
                if cfg.disabled.iter().any(|key| key == id) {
                    *cache = Arc::default();
                }
                Box::new(Subscription {
                    id,
                    cache: cache.clone(),
                    delay: Duration::ZERO,
                    expiry: None,
                    trigger: Default::default(),
                    queried: false,
                }) as Plugin
            })
            .collect()
    }
}
struct Subscription {
    id: &'static str,
    cache: Arc<Mutex<Cache>>,
    trigger: smart::Trigger,
    queried: bool,
    delay: Duration,
    expiry: Option<(std::time::Instant, Vec<Card>)>,
}
#[async_trait]
impl MonitorPlugin for Subscription {
    fn id(&self) -> &str {
        self.id
    }
    fn name(&self) -> &str {
        if self.id == AGY {
            "Antigravity A"
        } else if self.id == AGY_B {
            "Antigravity B"
        } else if self.id == CODEX {
            "Codex subscription"
        } else {
            "Claude subscription"
        }
    }
    fn interval(&self) -> Duration {
        Duration::from_secs(if is_agy(self.id) {
            smart::IDLE as u64
        } else {
            300
        })
    }
    fn suspension(&self) -> Option<tokio::sync::watch::Receiver<bool>> {
        is_agy(self.id).then(|| smart::SLEEP.subscribe())
    }
    fn covers_pending_actions(&self) -> bool {
        self.queried
    }
    fn delay(&self) -> Duration {
        self.delay
    }
    fn take_expiry(&mut self) -> Option<(std::time::Instant, Vec<Card>)> {
        self.expiry.take()
    }
    fn tray_summary(&self, c: &[Card]) -> String {
        if is_agy(self.id) {
            let count = c
                .iter()
                .filter(|card| matches!(card, Card::ProgressBar { .. }))
                .count();
            return format!("{} · {count} windows", self.name());
        }
        let parts: Vec<_> = c
            .iter()
            .filter_map(|card| match card {
                Card::ProgressBar { label, used, .. } if matches!(label.as_str(), "5h" | "7d") => {
                    Some(format!("{label} {used}% used"))
                }
                _ => None,
            })
            .collect();
        if parts.is_empty() {
            format!("{} —", self.name())
        } else {
            parts.join(" ")
        }
    }
    async fn on_action(&mut self, action: &str) {
        if is_agy(self.id) {
            self.trigger = match action {
                "" => smart::Trigger::Manual(Instant::now()),
                "panel" => smart::Trigger::Panel,
                _ => smart::Trigger::Timer,
            };
            return;
        }
        if !action.is_empty() {
            return;
        }
        let mut cache = self.cache.lock().await;
        // A manual refresh after switching accounts starts a fresh CLI. Preserve server backoff.
        if cache.refresh_after.is_some_and(|t| t <= Instant::now())
            && cache
                .last
                .as_ref()
                .is_some_and(|(_, r)| r.error.as_deref() != Some("rate_limited"))
        {
            cache.last = None;
        }
    }
    async fn collect(&mut self) -> Vec<Card> {
        let smart = is_agy(self.id);
        let trigger = std::mem::take(&mut self.trigger);
        self.queried = false;
        let mut state = self.cache.lock().await;
        let binding = profile::binding(self.id).await;
        if binding.as_ref().ok() != Some(&state.binding) {
            *state = Cache {
                binding: binding.clone().unwrap_or_default(),
                ..Default::default()
            };
        }
        if state.last.as_ref().is_none_or(|(deadline, r)| {
            if smart {
                let completed = state.refresh_after.unwrap_or(*deadline);
                return if r.available {
                    smart::delay(self.id, r, trigger, completed).is_zero()
                } else {
                    *deadline <= Instant::now()
                        || (r.error.as_deref() != Some("rate_limited")
                            && matches!(trigger, smart::Trigger::Manual(t) if t >= completed))
                };
            }
            *deadline <= Instant::now()
                || (r.available && !(0..300).contains(&(now() - r.sampled_at)))
                || r.windows()
                    .any(|(_, w)| w.resets_at.is_some_and(|t| t <= now()))
        }) {
            self.queried = smart;
            let result = tokio::time::timeout(
                Duration::from_secs(if is_agy(self.id) {
                    25
                } else if self.id == CLAUDE {
                    17
                } else {
                    10
                }),
                async {
                    match &binding {
                        Ok(Some(b)) => b.query().await,
                        Ok(None) => cli::query(self.id).await,
                        Err(e) => Err(*e),
                    }
                },
            )
            .await
            .unwrap_or(Err("timeout"));
            let result = result.and_then(|mut r| {
                if smart {
                    let clock = now();
                    r.additional
                        .retain(|_, w| w.resets_at.is_none_or(|t| t > clock));
                    if r.additional.is_empty() {
                        return Err(EMPTY);
                    }
                }
                Ok(r)
            });
            let (r, ttl) = match result {
                Ok(r) => {
                    state.failures = 0;
                    let period = self.interval().as_secs();
                    let mut ttl = period.min((r.sampled_at + period as i64 - now()).max(1) as u64);
                    for (_, w) in r.windows() {
                        if let Some(t) = w.resets_at {
                            ttl = ttl.min((t - now()).max(1) as u64)
                        }
                    }
                    (r, ttl)
                }
                Err(e) => {
                    state.failures = (state.failures + 1).min(6);
                    let source = if is_agy(self.id) {
                        "agy-usage"
                    } else if !matches!(binding, Ok(None)) {
                        profile::SOURCE
                    } else if e.starts_with("control_") {
                        "claude-control"
                    } else if self.id == CODEX {
                        "codex-app-server"
                    } else {
                        "claude-usage"
                    };
                    let e = if e == "control_rate_limited" {
                        "rate_limited"
                    } else {
                        e
                    };
                    (
                        Reading {
                            error: Some(e.into()),
                            ..Reading::at(source, now())
                        },
                        (30 << state.failures).max(if e == "rate_limited" { 300 } else { 0 }),
                    )
                }
            };
            state.refresh_after =
                Some(Instant::now() + Duration::from_secs(if smart { 0 } else { 30 }));
            state.last = Some((Instant::now() + Duration::from_secs(ttl), r));
        }
        let (deadline, r) = state.last.as_ref().unwrap();
        self.delay = deadline.saturating_duration_since(Instant::now());
        if smart && r.available {
            // Recheck activity at most a minute apart without expiring the displayed reading.
            self.delay = smart::delay(self.id, r, smart::Trigger::Timer, Instant::now())
                .min(Duration::from_secs(60));
        }
        self.expiry = r.available.then(|| {
            (
                deadline.into_std(),
                Reading {
                    error: Some("expired".into()),
                    ..Reading::at(&r.source, r.sampled_at)
                }
                .cards(),
            )
        });
        let mut cards = r.cards();
        if smart {
            cards.push(metric("Smart cache", 1, ""));
        }
        let next = if r.error.as_deref() == Some("rate_limited") {
            *deadline
        } else {
            state.refresh_after.unwrap_or(*deadline).min(*deadline)
        };
        let wait = next.saturating_duration_since(Instant::now());
        if !wait.is_zero() {
            let ms = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                + wait;
            cards.push(metric("Refresh at", ms.as_millis(), "unix-ms"));
        }
        cards
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn main_pool_duration_and_card_round_trip() {
        let r=codex(&json!({"rateLimits":{"primary":{"usedPercent":99,"windowDurationMins":300}},
 "rateLimitsByLimitId":{"codex":{"planType":"plus","primary":{"windowDurationMins":10080,"usedPercent":0,"resetsAt":200},"secondary":{"windowDurationMins":300,"usedPercent":99.5}},
 "spark":{"primary":{"windowDurationMins":300,"usedPercent":81}}}}),100).unwrap();
        assert_eq!(r.five_hour.as_ref().unwrap().remaining_percent, 0.5);
        assert_eq!(r.seven_day.as_ref().unwrap().used_percent, 0.);
        assert_eq!(r.additional["spark 300m"].used_percent, 81.);
        let snapshot = Snapshot {
            id: CODEX.into(),
            name: String::new(),
            summary: String::new(),
            cards: r.cards(),
        };
        assert_eq!(reading(&snapshot), Some(r));
    }
    #[test]
    fn weekly_primary_is_not_a_five_hour_or_a_model_pool() {
        let mut v = json!({"rateLimits":{"limitId":"codex","primary":{"windowDurationMins":300,"usedPercent":4}},
        "rateLimitsByLimitId":{"codex":{"primary":{"windowDurationMins":10080,"usedPercent":100}},
        "spark":{"primary":{"windowDurationMins":300,"usedPercent":33}}}});
        for plan in [json!(null), json!("pro")] {
            v["rateLimits"]["accountId"] = json!("A");
            v["rateLimitsByLimitId"]["codex"]["accountId"] = json!("A");
            v["rateLimits"]["planType"] = plan.clone();
            v["rateLimitsByLimitId"]["codex"]["planType"] = plan;
            let r = codex(&v, 10).unwrap();
            assert!(r.five_hour.is_none());
            assert_eq!(r.seven_day.unwrap().remaining_percent, 0.);
            assert_eq!(r.additional["spark 300m"].used_percent, 33.);
            assert_eq!(
                r.plan.as_deref(),
                v["rateLimitsByLimitId"]["codex"]["planType"].as_str()
            );
        }
    }
    #[test]
    fn merge_only_matching_main_pool() {
        let mut v = json!({"rateLimits":{"limitId":"codex","accountId":"A","primary":{"windowDurationMins":300,"usedPercent":4}},"rateLimitsByLimitId":{"codex":{"accountId":"A","secondary":{"windowDurationMins":300,"usedPercent":55,"resetsAt":4},"primary":{"windowDurationMins":10080,"usedPercent":99}}}});
        let r = codex(&v, 10).unwrap();
        assert_eq!(r.five_hour.unwrap().used_percent, 4.);
        assert_eq!(r.seven_day.unwrap().remaining_percent, 1.);
        v["rateLimits"]["accountId"] = json!("B");
        assert!(codex(&v, 10).unwrap().five_hour.is_none());
        v["rateLimits"]["accountId"] = json!("A");
        v["rateLimits"]["limitId"] = json!("other");
        assert!(codex(&v, 10).unwrap().five_hour.is_none());
    }
    #[test]
    fn omitted_expired_and_extra_are_not_zero() {
        for x in [
            json!({}),
            json!({"rateLimits":{"primary":{"usedPercent":120,"windowDurationMins":300}}}),
            json!({"rateLimits":{"primary":{"usedPercent":0,"windowDurationMins":300,"resetsAt":10}}}),
            json!({"rateLimits":{"limitId":"spark","primary":{"usedPercent":4,"windowDurationMins":300}}}),
        ] {
            assert_eq!(codex(&x, 10), Err(EMPTY))
        }
    }
    #[tokio::test(start_paused = true)]
    async fn shared_cache_manual_refresh_expiry_and_disable() {
        let mut providers = Providers::default();
        let cfg = Config::default();
        let mut a = providers.plugins(&cfg).remove(0);
        let mut b = providers.plugins(&cfg).remove(0);
        let at = Instant::now();
        let r = codex(
            &json!({"rateLimits":{"primary":{"usedPercent":2,"windowDurationMins":300}}}),
            now(),
        )
        .unwrap();
        let cache = providers.0[0].clone();
        *cache.lock().await = Cache {
            last: Some((at + Duration::from_secs(300), r.clone())),
            refresh_after: Some(at + Duration::from_secs(30)),
            failures: 0,
            binding: None,
        };
        let (x, y) = tokio::join!(a.snapshot(), b.snapshot());
        assert_eq!(reading(&x), reading(&y));
        assert_eq!(reading(&x), Some(r));
        let (_, cards) = a.take_expiry().unwrap();
        assert_eq!(
            reading(&Snapshot { cards, ..x }).unwrap().error.as_deref(),
            Some("expired")
        );
        a.on_action("").await;
        assert!(cache.lock().await.last.is_some());
        tokio::time::advance(Duration::from_secs(31)).await;
        b.on_action("").await;
        assert!(cache.lock().await.last.is_none());
        providers.plugins(&Config {
            disabled: vec![CODEX.into()],
            ..cfg
        });
        assert!(!Arc::ptr_eq(&cache, &providers.0[0]));
    }
}

#[test]
fn invalid_codex_times_only_discard_the_bad_slot() {
    for t in [
        serde_json::json!("1"),
        serde_json::json!("2000-01-01T00:00:00Z"),
        serde_json::json!("bad"),
        serde_json::json!(1.5),
        serde_json::json!(1),
    ] {
        let v = serde_json::json!({"rateLimits":{"primary":{"usedPercent":24,"windowDurationMins":300,"resetsAt":t},"secondary":{"usedPercent":20,"windowDurationMins":10080}}});
        let r = codex(&v, 100).unwrap();
        assert!(r.five_hour.is_none());
        assert_eq!(r.seven_day.unwrap().resets_at, None);
    }
}

pub fn issue(code: &str) -> &'static str {
    match code {
        "plan_auth" => "Check subscription key and permissions",
        "duplicate_cli" => "Plan and CLI profile already added.",
        "invalid_profile_name" => "Check the CLI profile name",
        "tc_sdk" => "Install tccli in Python 3",
        "no_package" => "No active Coding Plan",
        "cli_auth" => "Check CLI login and permissions",
        "cli_failed" => "CLI query failed · Check version and profile",
        "invalid_quota" => "Invalid quota response",
        "plan_connection" => "Quota service unavailable",
        "control_not_available" => "CLI reports limits unavailable",
        "control_empty" => "CLI returned no plan windows",
        "control_unauthorized" => "CLI access denied · Check sign-in",
        "control_sandbox" => "Cannot isolate the usage check",
        "control_unsupported" => "CLI usage protocol not supported",
        "control_unavailable" => "Usage check failed · Retry later",
        "token_login" => "Token login · Subscription unverified",
        "api_billing" => "API billing · Plan limits unavailable",
        "alternate_provider" => "External provider · Check CLI login",
        "unsupported_auth" => "Unknown login · Check CLI account",
        "invalid_agy_home" => "Check the separate agy home for B",
        "invalid_profile" => "Select an existing Claude Code settings folder",
        "profile_storage" => "Cannot access the saved profile selection",
        "pty_unavailable" => "Interactive CLI unavailable on this system",
        "no_subscription" => "No limits shared · Check CLI login",
        "login_required" => "Sign in to the CLI, then refresh",
        "auth_unavailable" => "Check CLI sign-in, then refresh",
        "cli_missing" => "Install the official CLI, then refresh",
        "unsupported_version" => "Update the CLI, then refresh",
        "rate_limited" => "Rate limited · Retrying automatically",
        "trust_required" => "Open the CLI and check its setup",
        "no_current_windows" => "No current limits · Refresh later",
        "expired" => "Sample expired · Refreshing",
        "timeout" => "CLI timed out · Retry later",
        _ => "Limits unavailable · Check CLI and retry",
    }
}
