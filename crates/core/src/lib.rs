pub use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};
use tokio::sync::mpsc;
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Normal,
    Warn,
    Alert,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub title: String,
    pub subtitle: String,
    pub badge: String,
    pub action_id: Option<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Card {
    MetricValue {
        label: String,
        value: String,
        unit: String,
        #[serde(default)]
        status: Status,
    },
    ProgressBar {
        label: String,
        used: f64,
        total: f64,
        unit: String,
        reset_hint: Option<String>,
    },
    Sparkline {
        label: String,
        points: Vec<f32>,
        current_text: String,
    },
    StatusList {
        items: Vec<Item>,
    },
}
pub fn metric(label: &str, value: impl ToString, unit: &str) -> Card {
    Card::MetricValue {
        label: label.into(),
        value: value.to_string(),
        unit: unit.into(),
        status: Status::Normal,
    }
}
/// A collection failure is distinct from a missing optional reading.
pub fn warning(label: &str, reason: &str) -> Card {
    Card::MetricValue {
        label: label.into(),
        value: reason.into(),
        unit: String::new(),
        status: Status::Warn,
    }
}
pub fn unknown(reason: &str) -> Vec<Card> {
    vec![metric("Unknown", reason, "")]
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub cards: Vec<Card>,
}
#[async_trait]
pub trait MonitorPlugin: Send {
    fn credential_failure(&self) -> Option<&'static str> {
        None
    }
    fn id(&self) -> &str;
    fn name(&self) -> &str {
        self.id()
    }
    fn interval(&self) -> Duration;
    fn delay(&self) -> Duration {
        self.interval()
    }
    /// Return a single display-only replacement for the just-collected snapshot.
    /// The job owns this deadline, so refresh, removal and replacement cancel it.
    fn take_expiry(&mut self) -> Option<(std::time::Instant, Vec<Card>)> {
        None
    }
    async fn collect(&mut self) -> Vec<Card>;
    fn tray_summary(&self, c: &[Card]) -> String {
        match c.first() {
            Some(Card::MetricValue {
                label, value, unit, ..
            }) => format!("{label} {value}{unit}"),
            _ => self.name().into(),
        }
    }
    /// Opt in only for collectors whose in-flight work can be cancelled on sleep.
    fn suspension(&self) -> Option<tokio::sync::watch::Receiver<bool>> {
        None
    }
    /// True if this query also satisfied refresh requests queued during it.
    fn covers_pending_actions(&self) -> bool {
        false
    }
    async fn on_action(&mut self, _: &str) {}
    async fn snapshot(&mut self) -> Snapshot {
        let cards = self.collect().await;
        Snapshot {
            id: self.id().into(),
            name: self.name().into(),
            summary: self.tray_summary(&cards),
            cards,
        }
    }
}
pub type Plugin = Box<dyn MonitorPlugin>;
pub struct Job {
    pub tx: mpsc::Sender<String>,
    handle: tokio::task::JoinHandle<()>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.handle.abort()
    }
}
pub fn start(p: Plugin, out: mpsc::UnboundedSender<Snapshot>) -> Job {
    start_with(p, move |snapshot| out.send(snapshot).is_ok())
}
pub fn start_with(p: Plugin, emit: impl Fn(Snapshot) -> bool + Send + 'static) -> Job {
    start_observed(p, move |s, _| emit(s))
}
/// Display-only cached replies and their expiry must not trigger a new notification.
pub fn start_observed(
    mut p: Plugin,
    emit: impl Fn(Snapshot, bool) -> bool + Send + 'static,
) -> Job {
    let (tx, mut rx) = mpsc::channel::<String>(4);
    let handle = tokio::spawn(async move {
        let mut power = p.suspension();
        async fn changed(power: &mut Option<tokio::sync::watch::Receiver<bool>>) {
            if let Some(rx) = power {
                if rx.changed().await.is_ok() {
                    return;
                }
                *power = None;
            }
            std::future::pending::<()>().await
        }
        loop {
            if power.as_mut().is_some_and(|rx| *rx.borrow_and_update()) {
                changed(&mut power).await;
                continue;
            }
            let snapshot = tokio::select! {
                biased;
                _ = changed(&mut power), if power.is_some() => continue,
                s = p.snapshot() => s,
            };
            if p.covers_pending_actions() {
                while rx.try_recv().is_ok() {}
            }
            let delay = p.delay();
            let poll = tokio::time::Instant::now() + delay;
            let mut expiry = p.take_expiry().map(|(at, cards)| {
                (
                    tokio::time::Instant::from_std(at),
                    Snapshot {
                        id: snapshot.id.clone(),
                        name: snapshot.name.clone(),
                        summary: p.tray_summary(&cards),
                        cards,
                    },
                )
            });
            if !emit(snapshot, expiry.is_none()) {
                break;
            }
            // A display expiry does not collect, change the poll schedule or
            // outlive this snapshot. Clear it even when the poll is also due.
            loop {
                tokio::select! {
                    biased;
                    _ = changed(&mut power), if power.is_some() => break,
                    _ = tokio::time::sleep_until(expiry.as_ref().map_or(poll,|pair|pair.0)), if expiry.is_some()=>{
                        if let Some((_,clean))=expiry.take() && !emit(clean,false){return}
                    },
                    _ = tokio::time::sleep_until(poll) => break,
                    action = rx.recv() => match action {
                        Some(id) => {p.on_action(&id).await;break},
                        None => return,
                    }
                }
            }
        }
    });
    Job { tx, handle }
}
#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Appearance {
    pub language: String,
    pub reduce_transparency: bool,
    pub light: Option<bool>,
}
#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct Source {
    pub name: String,
    pub kind: String,
    pub url: String,
    pub rate_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plan_profile: Option<String>,
    pub balance_alert: Option<f64>,
    pub key_ref: Option<String>,
    pub cookie_ref: Option<String>,
    pub user_id: Option<String>,
    pub balance: Option<String>,
    pub today: Option<String>,
    pub reset: Option<String>,
    pub seconds: Option<u64>,
    pub path: Option<String>,
    pub input_per_million: Option<f64>,
    pub output_per_million: Option<f64>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Config {
    pub appearance: Appearance,
    pub tray: Vec<String>,
    pub panel_order: Vec<String>,
    pub panel_hidden: Vec<String>,
    pub tray_graphs: bool,
    pub codex_reset_forecast: bool,
    pub disabled: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    pub external: Vec<String>,
    pub memory_alert: Option<f64>,
    pub vram_alert: Option<f64>,
    pub cpu_alert: Option<f64>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            tray: vec!["sys-core".into()],
            panel_order: vec![],
            panel_hidden: vec![],
            tray_graphs: false,
            codex_reset_forecast: false,
            disabled: vec![],
            sources: vec![],
            external: vec![],
            memory_alert: None,
            cpu_alert: None,
            vram_alert: None,
        }
    }
}
pub fn root() -> PathBuf {
    std::env::var_os("PULSEBAR_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            dirs::home_dir()
                .expect("home directory")
                .join(".config/pulsebar")
        })
}
pub fn safe_endpoint(raw: &str) -> bool {
    let Ok(url) = url::Url::parse(raw) else {
        return false;
    };
    if !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.host().is_none()
    {
        return false;
    }
    if url.scheme() != "https"
        && !(url.scheme() == "http"
            && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
    {
        return false;
    }
    !url.query_pairs().any(|(key, _)| {
        matches!(
            key.to_ascii_lowercase().replace('-', "_").as_str(),
            "key"
                | "api_key"
                | "apikey"
                | "token"
                | "access_token"
                | "authorization"
                | "cookie"
                | "password"
                | "secret"
                | "client_secret"
        )
    })
}
fn set_value(dest: &mut toml_edit::Item, mut value: toml_edit::Item) {
    if let (Some(old), Some(new)) = (dest.as_value(), value.as_value_mut()) {
        *new.decor_mut() = old.decor().clone();
    }
    *dest = value;
}
fn patch_account(
    doc: &mut toml_edit::Document,
    c: &mut Config,
    before: Option<&Source>,
    after: Option<&Source>,
) -> std::io::Result<()> {
    use std::io::ErrorKind;
    use toml_edit::{ArrayOfTables, Item, Table, value};
    let i = match before {
        Some(src) => c
            .sources
            .iter()
            .position(|s| s == src)
            .ok_or(ErrorKind::WouldBlock)?,
        None => c.sources.len(),
    };
    if after.is_some_and(|x| {
        c.sources
            .iter()
            .enumerate()
            .any(|(j, y)| j != i && x.name == y.name)
    }) {
        return Err(ErrorKind::AlreadyExists.into());
    }
    if let Some(next) = after
        && c.sources
            .iter()
            .enumerate()
            .any(|(j, s)| j != i && next.same_cli(s))
    {
        return Err(ErrorKind::AlreadyExists.into());
    }
    if let Some(old) = before {
        let id = old.account_id();
        for ids in [
            &mut c.tray,
            &mut c.disabled,
            &mut c.panel_order,
            &mut c.panel_hidden,
        ] {
            ids.retain_mut(|entry| {
                let prefix = if let Some(rest) = entry.strip_prefix("@quota:") {
                    rest.split_once(':')
                        .map_or("", |(k, _)| &entry[..8 + k.len()])
                } else if entry.starts_with("@today:") {
                    "@today:"
                } else {
                    ""
                };
                if entry[prefix.len()..] != id {
                    return true;
                }
                if let Some(new) = after {
                    if !prefix.is_empty() && old.kind != new.kind {
                        return false;
                    }
                    *entry = format!("{prefix}{}", new.account_id());
                    true
                } else {
                    false
                }
            });
        }
    }
    // Upgrade legacy inline sources on account writes so future [[sources]]
    // examples can be appended. Keep comments outside the inline tables.
    if let Some(array) = doc.get("sources").and_then(Item::as_array) {
        let mut comments = String::new();
        let mut keep = |raw: Option<&toml_edit::RawString>| {
            if let Some(text) = raw.and_then(|s| s.as_str())
                && text.contains('#')
            {
                comments.push_str(text);
                comments.push('\n');
            }
        };
        keep(doc.key_decor("sources").and_then(|d| d.prefix()));
        for elem in array.iter() {
            keep(elem.decor().prefix());
            keep(elem.decor().suffix());
        }
        keep(Some(array.trailing()));
        keep(array.decor().suffix());
        let empty = array.is_empty();
        let old = doc.remove("sources").unwrap();
        if !empty {
            doc["sources"] = Item::ArrayOfTables(
                old.into_array_of_tables()
                    .map_err(|_| ErrorKind::InvalidData)?,
            );
        }
        if !comments.is_empty() {
            doc.set_trailing(format!(
                "{}\n{comments}",
                doc.trailing().as_str().unwrap_or("")
            ))
        }
    }
    if !doc.contains_key("sources") {
        doc["sources"] = Item::ArrayOfTables(ArrayOfTables::new())
    }
    let item = &mut doc["sources"];
    if let Some(tables) = item.as_array_of_tables_mut() {
        if after.is_none() {
            tables.remove(i);
            return Ok(());
        }
        if before.is_none() {
            tables.push(Table::new())
        }
    } else {
        return Err(ErrorKind::InvalidData.into());
    }
    let row = item[i].as_table_like_mut().ok_or(ErrorKind::InvalidData)?;
    let next = after.unwrap();
    let old = before.cloned().unwrap_or_default();
    let mut patch = |key: &str, v: Option<Item>| {
        if let Some(next) = v {
            if let Some(prev) = row.get_mut(key) {
                set_value(prev, next);
            } else {
                row.insert(key, next);
            }
        } else {
            row.remove(key);
        }
    };
    for (key, a, b) in [
        ("name", Some(&old.name), Some(&next.name)),
        ("kind", Some(&old.kind), Some(&next.kind)),
        ("url", Some(&old.url), Some(&next.url)),
        (
            "plan_profile",
            old.plan_profile.as_ref(),
            next.plan_profile.as_ref(),
        ),
        ("rate_id", old.rate_id.as_ref(), next.rate_id.as_ref()),
        ("key_ref", old.key_ref.as_ref(), next.key_ref.as_ref()),
        (
            "cookie_ref",
            old.cookie_ref.as_ref(),
            next.cookie_ref.as_ref(),
        ),
        ("user_id", old.user_id.as_ref(), next.user_id.as_ref()),
        ("balance", old.balance.as_ref(), next.balance.as_ref()),
        ("today", old.today.as_ref(), next.today.as_ref()),
        ("reset", old.reset.as_ref(), next.reset.as_ref()),
    ] {
        if a != b {
            patch(key, b.map(|s| value(s.as_str())))
        }
    }
    if next.balance_alert != old.balance_alert {
        patch("balance_alert", next.balance_alert.map(value))
    }
    Ok(())
}
impl Config {
    pub fn read() -> Option<Self> {
        let path = root().join("config.toml");
        if !path.exists() {
            return None;
        }
        Self::parse(&std::fs::read_to_string(path).ok()?)
    }
    fn parse(text: &str) -> Option<Self> {
        let document: toml::Value = toml::from_str(text).ok()?;
        // Preserve extension fields while rejecting plaintext credential keys.
        let allowed = |v: &toml::Value| {
            v.as_table().is_some_and(|t| {
                !t.keys().any(|k| {
                    matches!(
                        k.to_lowercase().replace('-', "_").as_str(),
                        "key"
                            | "cookie"
                            | "token"
                            | "password"
                            | "secret"
                            | "api_key"
                            | "authorization"
                            | "access_token"
                    )
                })
            })
        };
        if !allowed(&document)
            || document
                .get("sources")
                .and_then(|v| v.as_array())
                .is_some_and(|a| !a.iter().all(allowed))
        {
            return None;
        }
        let c: Self = document.try_into().ok()?;
        let mut names = std::collections::HashSet::new();
        (c.vram_alert.is_none_or(|v| (0.0..=100.).contains(&v))
            && c.cpu_alert.is_none_or(|v| (0.0..=100.0).contains(&v))
            && c.memory_alert.is_none_or(|v| (0.0..=100.0).contains(&v))
            && c.external
                .iter()
                .collect::<std::collections::HashSet<_>>()
                .len()
                == c.external.len()
            && c.sources.iter().all(|s| {
                !s.name.is_empty()
                    && names.insert(&s.name)
                    && s.balance_alert.is_none_or(|v| v.is_finite() && v >= 0.)
                    && match s.kind.as_str() {
                        k if plan_url(k).is_some() => s.valid_plan(),
                        "claude" | "codex" | "cursor" | "opencode" => {
                            s.path.as_deref().is_some_and(|p| !p.is_empty())
                        }
                        "ollama" | "vllm" | "mlx" | "exporter" | "new-api" | "one-api"
                        | "sub2api" | "anthropic" | "openai" | "custom" => safe_endpoint(&s.url),
                        _ => false,
                    }
            })
            && c.external.iter().all(|n| {
                !n.is_empty()
                    && n.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
            }))
        .then_some(c)
    }
    pub fn initialize() -> std::io::Result<()> {
        use std::io::Write;
        std::fs::create_dir_all(root())?;
        let mut file = tempfile::NamedTempFile::new_in(root())?;
        file.write_all(toml::to_string_pretty(&Self::default()).unwrap().as_bytes())?;
        file.persist_noclobber(root().join("config.toml"))?;
        Ok(())
    }
    // Apply preferences to the most recent document without reserializing account tables.
    pub fn edit(change: impl FnOnce(&mut Config)) -> std::io::Result<()> {
        Self::edit_inner(change, None)
    }
    /// Compare the original account against the latest document before saving.
    pub fn account(before: Option<&Source>, after: Option<&Source>) -> std::io::Result<()> {
        Self::edit_inner(|_| {}, Some((before, after)))
    }
    fn edit_inner(
        change: impl FnOnce(&mut Config),
        account: Option<(Option<&Source>, Option<&Source>)>,
    ) -> std::io::Result<()> {
        use std::io::{Error, ErrorKind, Write};
        let path = root().join("config.toml");
        let text = std::fs::read_to_string(&path)?;
        let invalid = || Error::from(ErrorKind::InvalidData);
        let old = Self::parse(&text).ok_or_else(invalid)?;
        let mut new = old.clone();
        change(&mut new);
        let mut doc = text.parse::<toml_edit::Document>().map_err(|_| invalid())?;
        if let Some((before, after)) = account {
            patch_account(&mut doc, &mut new, before, after)?;
        }
        for (key, before, after) in [
            ("tray", &old.tray, &new.tray),
            ("panel_order", &old.panel_order, &new.panel_order),
            ("panel_hidden", &old.panel_hidden, &new.panel_hidden),
        ] {
            if before != after {
                set_value(
                    &mut doc[key],
                    toml_edit::value(
                        after
                            .iter()
                            .map(String::as_str)
                            .collect::<toml_edit::Array>(),
                    ),
                );
            }
        }
        for (key, before, after) in [
            ("tray_graphs", old.tray_graphs, new.tray_graphs),
            (
                "codex_reset_forecast",
                old.codex_reset_forecast,
                new.codex_reset_forecast,
            ),
        ] {
            if before != after {
                set_value(&mut doc[key], toml_edit::value(after));
            }
        }
        if old.disabled != new.disabled {
            set_value(
                &mut doc["disabled"],
                toml_edit::value(
                    new.disabled
                        .iter()
                        .map(String::as_str)
                        .collect::<toml_edit::Array>(),
                ),
            );
        }
        if old.appearance != new.appearance {
            if !doc.contains_key("appearance") {
                doc["appearance"] = toml_edit::table()
            }
            if old.appearance.language != new.appearance.language {
                set_value(
                    &mut doc["appearance"]["language"],
                    toml_edit::value(&new.appearance.language),
                );
            }
            if old.appearance.light != new.appearance.light {
                if let Some(light) = new.appearance.light {
                    set_value(&mut doc["appearance"]["light"], toml_edit::value(light));
                } else if let Some(table) = doc["appearance"].as_table_like_mut() {
                    table.remove("light");
                }
            }
            if old.appearance.reduce_transparency != new.appearance.reduce_transparency {
                set_value(
                    &mut doc["appearance"]["reduce_transparency"],
                    toml_edit::value(new.appearance.reduce_transparency),
                )
            }
        }
        for (key, before, after) in [
            ("vram_alert", old.vram_alert, new.vram_alert),
            ("cpu_alert", old.cpu_alert, new.cpu_alert),
            ("memory_alert", old.memory_alert, new.memory_alert),
        ] {
            if before != after {
                if let Some(n) = after {
                    set_value(&mut doc[key], toml_edit::value(n))
                } else {
                    doc.remove(key);
                }
            }
        }
        let updated = doc.to_string();
        Self::parse(&updated).ok_or_else(invalid)?;
        let mut file = tempfile::NamedTempFile::new_in(root())?;
        file.write_all(updated.as_bytes())?;
        if std::fs::read_to_string(&path)? != text {
            return Err(ErrorKind::WouldBlock.into());
        }
        file.persist(path)?;
        Ok(())
    }
}
pub fn watch(tx: mpsc::UnboundedSender<()>) -> notify::Result<notify::RecommendedWatcher> {
    use notify::Watcher;
    let mut w = notify::recommended_watcher(move |r: notify::Result<notify::Event>| {
        if let Ok(e) = r
            && !e.kind.is_access()
            && e.paths.iter().any(|p| p.ends_with("config.toml"))
        {
            let _ = tx.send(());
        }
    })?;
    w.watch(&root(), notify::RecursiveMode::NonRecursive)?;
    Ok(w)
}
pub fn external(c: &Config) -> Vec<Plugin> {
    c.external
        .iter()
        .map(|n| Box::new(External(n.clone(), format!("external/{n}"))) as Plugin)
        .collect()
}
struct External(String, String);
#[async_trait]
impl MonitorPlugin for External {
    fn id(&self) -> &str {
        &self.1
    }
    fn interval(&self) -> Duration {
        Duration::from_secs(30)
    }
    async fn collect(&mut self) -> Vec<Card> {
        use std::process::Stdio;
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let run = async {
            let mut file = root().join("plugins").join(&self.0);
            if cfg!(windows) {
                file.set_extension("exe");
            }
            let mut command = tokio::process::Command::new(file);
            // No inherited provider tokens, cookies or cloud credentials.
            command.env_clear().env("PULSEBAR_HOME", root());
            for name in [
                "PATH",
                "LANG",
                "LC_ALL",
                "TZ",
                "TMPDIR",
                "TEMP",
                "TMP",
                "SYSTEMROOT",
                "WINDIR",
            ] {
                if let Some(value) = std::env::var_os(name) {
                    command.env(name, value);
                }
            }
            let mut child = command
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .kill_on_drop(true)
                .spawn()
                .ok()?;
            child
                .stdin
                .take()?
                .write_all(b"{\"version\":1,\"method\":\"collect\"}\n")
                .await
                .ok()?;
            let mut buf = vec![];
            child
                .stdout
                .take()?
                .take(65537)
                .read_to_end(&mut buf)
                .await
                .ok()?;
            if buf.len() > 65536 || !child.wait().await.ok()?.success() {
                return None;
            }
            let mut cards = serde_json::from_slice::<Vec<Card>>(&buf).ok()?;
            for c in &mut cards {
                if let Card::StatusList { items } = c {
                    for i in items {
                        i.action_id = None
                    }
                }
            }
            Some(cards)
        };
        tokio::time::timeout(Duration::from_secs(3), run)
            .await
            .ok()
            .flatten()
            .unwrap_or_else(|| unknown("Plugin failed or timed out"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn forecast_requires_explicit_opt_in() {
        assert!(!Config::parse("").unwrap().codex_reset_forecast);
        assert!(
            Config::parse("codex_reset_forecast = true")
                .unwrap()
                .codex_reset_forecast
        );
        assert!(Config::parse("codex_reset_forecast = 'yes'").is_none());
    }
    #[test]
    fn prevent_credential_urls() {
        for bad in [
            "https://user:secret@host/api",
            "https://host/?a=1&API%2DKEY=x",
            "https://host/?token=x",
            "http://example.org",
            "ftp://localhost",
        ] {
            assert!(!safe_endpoint(bad));
        }
        for good in [
            "http://127.0.0.1:11434",
            "http://[::1]",
            "https://host/usage?range=today",
        ] {
            assert!(safe_endpoint(good));
        }
    }
    struct Probe;
    #[async_trait]
    impl MonitorPlugin for Probe {
        fn id(&self) -> &str {
            "probe"
        }
        fn interval(&self) -> Duration {
            Duration::from_secs(60)
        }
        async fn collect(&mut self) -> Vec<Card> {
            vec![metric("Result", 1, "")]
        }
    }
    #[tokio::test]
    async fn refresh_cancel_restart() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let job = start(Box::new(Probe), tx.clone());
        assert_eq!(rx.recv().await.unwrap().id, "probe");
        job.tx.send(String::new()).await.unwrap();
        assert!(rx.recv().await.is_some());
        let command = job.tx.clone();
        drop(job);
        tokio::time::timeout(Duration::from_secs(1), command.closed())
            .await
            .unwrap();
        let _next = start(Box::new(Probe), tx);
        assert!(rx.recv().await.is_some());
    }
}

#[cfg(test)]
mod account_tests {
    use super::*;
    #[test]
    fn targeted_account_edits() {
        for sources in ["sources=[] # empty", ""] {
            let raw =
                format!("future=42 # keep\ntray=['ai-proxy/A','@today:ai-proxy/A']\n{sources}\n");
            let mut c = Config::parse(&raw).unwrap();
            let mut doc = raw.parse().unwrap();
            let src = Source {
                name: "A".into(),
                kind: "one-api".into(),
                url: "https://example.org".into(),
                ..Default::default()
            };
            patch_account(&mut doc, &mut c, None, Some(&src)).unwrap();
            let mut c = Config::parse(&doc.to_string()).unwrap();
            assert_eq!(c.sources[0], src);
            let mut b = src.clone();
            b.name = "B".into();
            b.balance_alert = Some(4.);
            patch_account(&mut doc, &mut c, Some(&src), Some(&b)).unwrap();
            assert_eq!(c.tray, ["ai-proxy/B", "@today:ai-proxy/B"]);
            let mut c = Config::parse(&doc.to_string()).unwrap();
            assert_eq!(c.sources[0], b);
            assert!(patch_account(&mut doc, &mut c, Some(&src), None).is_err());
            patch_account(&mut doc, &mut c, Some(&b), None).unwrap();
            assert!(doc.to_string().contains("future=42 # keep"));
            assert!(Config::parse(&doc.to_string()).unwrap().sources.is_empty());
        }
    }
    #[test]
    fn preserve_source_extension_and_comment() {
        let raw = "[[sources]]\nname='A' # label\nkind='sub2api'\nurl='https://example.org'\nextra=23 # keep\n";
        let mut c = Config::parse(raw).unwrap();
        let mut doc = raw.parse().unwrap();
        let a = c.sources[0].clone();
        let mut b = a.clone();
        b.name = "B".into();
        patch_account(&mut doc, &mut c, Some(&a), Some(&b)).unwrap();
        assert!(doc.to_string().contains("# label"));
        assert!(doc.to_string().contains("extra=23 # keep"));
        assert!(Config::parse(&format!("{raw}cookie='unsafe'")).is_none());
    }
}

#[test]
fn legacy_inline_can_append_table_after_edit() {
    let text = "# before\nsources=[{name='A',kind='new-api',url='https://example.org',future=2}] # after\n[appearance]\nlight=true\n";
    let mut doc = text.parse().unwrap();
    let mut cfg = Config::parse(text).unwrap();
    let old = cfg.sources[0].clone();
    let mut changed = old.clone();
    changed.balance_alert = Some(5.);
    patch_account(&mut doc, &mut cfg, Some(&old), Some(&changed)).unwrap();
    let rendered = doc.to_string();
    assert!(
        rendered.contains("# before")
            && rendered.contains("# after")
            && rendered.contains("future")
    );
    let appended =
        format!("{rendered}\n[[sources]]\nname='B'\nkind='sub2api'\nurl='https://example.org'\n");
    assert_eq!(Config::parse(&appended).unwrap().sources.len(), 2);
}

#[test]
fn tray_order_has_no_count_limit() {
    let tray: Vec<_> = (0..80).map(|i| format!("external/metric-{i}")).collect();
    let raw = format!("tray = {:?}", tray);
    assert_eq!(Config::parse(&raw).unwrap().tray, tray);
}

pub mod i18n;
mod plans;
pub use plans::*;
