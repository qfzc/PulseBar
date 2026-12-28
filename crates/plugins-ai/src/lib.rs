pub mod accounts;
pub mod codex_forecast;
mod exporter;
pub mod subscriptions;
mod usage;
use jsonpath_rust::JsonPath;
use pulsebar_core::*;
use reqwest::Client;
use serde_json::Value;
use std::time::{Duration, SystemTime};
use tokio::time::Instant;
pub fn credential(name: &str, value: Option<&str>) -> Result<(), &'static str> {
    let cfg = Config::read().ok_or("Configuration missing or invalid.")?;
    let (s, cookie) = accounts::declaration(&cfg, name)?;
    if let Some(secret) = value {
        if name.starts_with("pb1-") {
            return Err("Use Edit for desktop-managed credentials.");
        }
        if secret.trim().is_empty() || reqwest::header::HeaderValue::from_str(secret).is_err() {
            return Err("Invalid credential value.");
        }
        let raw = serde_json::to_string(&(&s.kind, &s.url, cookie, secret))
            .map_err(|_| "Invalid credential value.")?;
        keyring::Entry::new(accounts::service(name), name)
            .and_then(|e| e.set_password(&raw))
            .map_err(|_| accounts::Issue::Storage.message(cookie))
    } else {
        accounts::secret(s, name, cookie)
            .map(drop)
            .map_err(|e| e.message(cookie))
    }
}
pub fn plugins(cfg: &Config) -> Vec<Plugin> {
    Session::default().plugins(cfg)
}

// Keep just the account deadlines, never credentials or response bodies.
// Dropping a job must cancel its timer without resetting the provider limit.
#[derive(Default)]
pub struct Session {
    subscriptions: subscriptions::Providers,
    gates: std::collections::HashMap<(String, String), SharedGate>,
    // Older CLI references have no destination metadata in the credential store.
    // Bind them to their first configured target for the lifetime of this session.
    destinations: std::collections::HashMap<String, (String, String, bool)>,
}
type SharedGate = std::sync::Arc<std::sync::Mutex<Option<(Instant, u32)>>>;
impl Session {
    pub fn plugins(&mut self, cfg: &Config) -> Vec<Plugin> {
        let now = Instant::now();
        self.gates.retain(|_, gate| {
            std::sync::Arc::strong_count(gate) > 1
                || gate.lock().unwrap().is_some_and(|(at, _)| at > now)
        });
        cfg.sources
            .iter()
            .cloned()
            .map(|s| match s.kind.as_str() {
                "claude" | "codex" | "cursor" | "opencode" => {
                    Box::new(usage::Usage::new(s)) as Plugin
                }
                _ => {
                    let duplicate = cfg.duplicate_plan(&s);
                    let mut p = Http::new(s);
                    if duplicate {
                        p.blocked = Some("Plan and CLI profile already added.");
                        return Box::new(p) as Plugin;
                    }
                    // Do not register ambiguous references as session destinations.
                    if let Err(reason) = accounts::validate(cfg, &p.s) {
                        p.blocked = Some(reason);
                        return Box::new(p) as Plugin;
                    }
                    for (reference, cookie) in [(&p.s.key_ref, false), (&p.s.cookie_ref, true)] {
                        if let Some(name) = reference
                            && !name.starts_with("pb1-")
                        {
                            let dest = (p.s.kind.clone(), p.s.url.clone(), cookie);
                            if self
                                .destinations
                                .entry(name.clone())
                                .or_insert_with(|| dest.clone())
                                != &dest
                            {
                                p.blocked = Some("Address changed. Re-enter credentials.")
                            }
                        }
                    }
                    p.gate = self
                        .gates
                        .entry((
                            p.s.rate_id.clone().unwrap_or_else(|| p.id.clone()),
                            format!(
                                "{}#{}",
                                p.s.url.trim_end_matches('/'),
                                p.s.plan_profile.as_deref().unwrap_or_default()
                            ),
                        ))
                        .or_default()
                        .clone();
                    Box::new(p) as Plugin
                }
            })
            .chain(self.subscriptions.plugins(cfg))
            .collect()
    }
}
fn number(x: &Value) -> Option<f64> {
    x.as_f64()
        .or_else(|| x.as_str()?.trim().parse().ok())
        .filter(|n| n.is_finite())
}
// Keep integer quotas exact and preserve precision supplied as decimal text.
fn amount(x: &Value) -> Option<String> {
    number(x)?;
    Some(match x {
        Value::String(v) => v.trim().to_owned(),
        _ => x.to_string(),
    })
}
struct Http {
    preview_key: Option<String>,
    s: Source,
    id: String,
    client: std::sync::OnceLock<Result<Client, &'static str>>,
    gate: SharedGate,
    sent: bool,
    auth_error: Option<&'static str>,
    blocked: Option<&'static str>,
    manual_at: Option<Instant>,
    waiting: bool,
    backoff: u32,
    retry_after: u64,
    next: Option<Instant>,
    last: Vec<Card>,
}
impl Http {
    fn new(s: Source) -> Self {
        Self {
            preview_key: None,
            id: format!(
                "{}/{}",
                match s.kind.as_str() {
                    "ollama" | "vllm" | "mlx" => "llm-local",
                    "exporter" => "remote-node",
                    k if plan_url(k).is_some() => "plan",
                    _ => "ai-proxy",
                },
                s.name
            ),
            s,
            client: Default::default(),
            gate: Default::default(),
            sent: false,
            auth_error: None,
            blocked: None,
            manual_at: None,
            waiting: false,
            backoff: 1,
            retry_after: 0,
            next: None,
            last: vec![],
        }
    }
    fn client(&self) -> Result<&Client, &'static str> {
        self.client
            .get_or_init(|| {
                Client::builder()
                    .timeout(Duration::from_secs(8))
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .map_err(|_| "HTTP client unavailable")
            })
            .as_ref()
            .map_err(|e| *e)
    }
    fn base(&self) -> u64 {
        match self.s.kind.as_str() {
            "ollama" | "vllm" | "mlx" => 10,
            "exporter" => 15,
            _ => self.s.seconds.unwrap_or(60).clamp(
                30,
                if self.id.starts_with("plan/") {
                    240
                } else {
                    86400
                },
            ),
        }
    }
    fn authorized(
        &mut self,
        method: reqwest::Method,
        suffix: &str,
    ) -> Result<reqwest::RequestBuilder, &'static str> {
        if let Some(reason) = self.blocked {
            self.auth_error = Some(reason);
            return Err(reason);
        }
        let s = &self.s;
        let url = reqwest::Url::parse(&format!("{}{suffix}", s.url.trim_end_matches('/')))
            .map_err(|_| "Invalid URL")?;
        if !url.username().is_empty()
            || url.password().is_some()
            || !(url.scheme() == "https"
                || url.scheme() == "http"
                    && matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]")))
        {
            return Err("HTTPS required");
        }
        let configured = reqwest::Url::parse(&s.url).map_err(|_| "Invalid URL")?;
        if configured.origin() != url.origin()
            || (!suffix.is_empty() && configured.query().is_some())
        {
            return Err("Invalid service base URL");
        }
        let mut r = self.client()?.request(method, url);
        let [token, cookie] = if let Some(k) = self.preview_key.take() {
            [Ok(Some(k)), Ok(None)]
        } else {
            accounts::resolve(s)
        };
        if let Some(err) = accounts::problem(
            token.as_ref().err().copied(),
            cookie.as_ref().err().copied(),
        ) {
            self.auth_error = Some(err);
            return Err(err);
        }
        if let Ok(Some(key)) = token {
            r = if s.kind == "glm-cn" {
                r.header("Authorization", key)
            } else if s.kind == "anthropic" {
                r.header("x-api-key", key)
                    .header("anthropic-version", "2023-06-01")
            } else {
                r.bearer_auth(key)
            }
        }
        if let Ok(Some(value)) = cookie {
            r = r.header("cookie", value)
        }
        if let Some(id) = &s.user_id
            && matches!(s.kind.as_str(), "new-api" | "one-api")
        {
            r = r.header("New-Api-User", id)
        }
        Ok(r)
    }
    async fn request(&mut self, endpoint: Option<&str>) -> Result<Value, &'static str> {
        let s = &self.s;
        let suffix = match s.kind.as_str() {
            "new-api" | "one-api" => "/api/user/self",
            "sub2api" => "/api/v1/auth/me",
            "ollama" => "/api/ps",
            "vllm" | "mlx" => "/v1/models",
            "exporter" | "custom" | "openai" | "anthropic" => "",
            k if plan_url(k).is_some() && s.valid_plan() && !plan_cli(k) && s.key_ref.is_some() => {
                ""
            }
            _ => return Err("Unknown provider"),
        };
        let suffix = endpoint.unwrap_or(suffix);
        let r = self.authorized(reqwest::Method::GET, suffix)?;
        let request = r.build().map_err(|_| "Invalid request headers")?;
        if endpoint.is_none() && (self.id.starts_with("ai-proxy/") || self.id.starts_with("plan/"))
        {
            self.sent = true;
            *self.gate.lock().unwrap() =
                Some((Instant::now() + Duration::from_secs(30), self.backoff));
        }
        let mut resp = self
            .client()?
            .execute(request)
            .await
            .map_err(|_| "Connection failed")?;
        if resp.status().as_u16() == 429 {
            self.retry_after = resp
                .headers()
                .get(reqwest::header::RETRY_AFTER)
                .and_then(|h| h.to_str().ok())
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0) as u64;
            return Err("Rate limited");
        }
        if !resp.status().is_success() {
            return Err(match resp.status().as_u16() {
                301..=308 => "Redirect refused",
                401 => "Authentication required",
                403 => "Access denied",
                404 => "Endpoint not found",
                500..=599 => "Provider unavailable",
                _ => "HTTP error",
            });
        }
        let mut buf = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(|_| "Read failed")? {
            if buf.len() + chunk.len() > 1048576 {
                return Err("Response too large");
            }
            buf.extend_from_slice(&chunk)
        }
        if self.s.kind == "exporter" {
            return String::from_utf8(buf)
                .map(Value::String)
                .map_err(|_| "Invalid metrics");
        }
        let v: Value = serde_json::from_slice(&buf).map_err(|_| "Invalid JSON")?;
        if self.id.starts_with("plan/") {
            return Ok(v);
        }
        if v["success"] == false || v["code"].as_i64().is_some_and(|x| x != 0 && x != 200) {
            return Err("Request rejected");
        }
        Ok(v)
    }
    fn parse(&self, v: &Value) -> Vec<Card> {
        if self.s.kind == "exporter" {
            return exporter::dcgm(v.as_str().unwrap_or_default());
        }
        let s = &self.s;
        if self.id.starts_with("llm-local/") {
            let ollama = s.kind == "ollama";
            let Some(models) = v[if ollama { "models" } else { "data" }].as_array() else {
                return unknown("Model list unavailable");
            };
            if models.is_empty() {
                return vec![metric("Models", "None", "")];
            }
            let items: Vec<Item> = models
                .iter()
                .filter_map(|m| {
                    let title = m[if ollama { "name" } else { "id" }].as_str()?.to_string();
                    Some(Item {
                        subtitle: m["size_vram"]
                            .as_f64()
                            .map(|n| format!("{:.2} GiB VRAM", n / 1073741824.))
                            .unwrap_or("VRAM unknown".into()),
                        badge: String::new(),
                        action_id: ollama.then(|| title.clone()),
                        title,
                    })
                })
                .collect();
            if items.is_empty() {
                return unknown("Invalid model list");
            }
            return vec![Card::StatusList { items }];
        }
        let quota = matches!(s.kind.as_str(), "new-api" | "one-api");
        let field = |p: &str| v.query(p).ok()?.first().copied();
        let balance = field(s.balance.as_deref().unwrap_or(if quota {
            "$.data.quota"
        } else {
            "$.data.balance"
        }));
        let show = |x: Option<&Value>| x.and_then(amount).unwrap_or("Unknown".into());
        let reset = s
            .reset
            .as_deref()
            .and_then(field)
            .and_then(number)
            .map(|ts| {
                let d = (ts as u64).saturating_sub(
                    SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs(),
                );
                format!("{}h {}m", d / 3600, d % 3600 / 60)
            })
            .unwrap_or("Unknown".into());
        vec![
            metric("Balance", show(balance), if quota { "quota" } else { "" }),
            metric(
                "Today",
                show(s.today.as_deref().and_then(field)),
                if quota && s.today.as_deref() == Some("$.data.quota") {
                    "quota"
                } else {
                    ""
                },
            ),
            metric("Reset", reset, ""),
        ]
    }
}
#[async_trait]
impl MonitorPlugin for Http {
    fn credential_failure(&self) -> Option<&'static str> {
        self.auth_error
    }
    fn id(&self) -> &str {
        &self.id
    }
    fn name(&self) -> &str {
        &self.s.name
    }
    fn interval(&self) -> Duration {
        Duration::from_secs((self.base() * self.backoff as u64).max(self.retry_after))
    }
    fn delay(&self) -> Duration {
        self.next
            .map(|t| t.saturating_duration_since(Instant::now()))
            .unwrap_or_else(|| self.interval())
    }
    fn tray_summary(&self, cards: &[Card]) -> String {
        match cards.first() {
            Some(Card::MetricValue { value, unit, .. }) => {
                format!("{} {value} {unit}", self.name()).trim().into()
            }
            _ => self.name().into(),
        }
    }
    fn take_expiry(&mut self) -> Option<(std::time::Instant, Vec<Card>)> {
        if !std::mem::take(&mut self.waiting) {
            return None;
        }
        Some((self.manual_at?.into_std(), self.last.clone()))
    }
    async fn on_action(&mut self, id: &str) {
        if id.is_empty() {
            self.waiting = self.manual_at.is_some_and(|at| at > Instant::now());
            if !self.waiting {
                self.next = None
            }
            return;
        }
        let listed = self.last.iter().any(|card| match card {
            Card::StatusList { items } => items.iter().any(|i| i.action_id.as_deref() == Some(id)),
            _ => false,
        });
        if self.s.kind != "ollama" || !listed {
            return;
        }
        let result = match self.authorized(reqwest::Method::POST, "/api/generate") {
            Ok(req) => req
                .json(&serde_json::json!({"model":id,"keep_alive":0,"stream":false}))
                .send()
                .await
                .map_err(|_| "Unload failed")
                .and_then(|resp| {
                    if resp.status().is_success() {
                        Ok(())
                    } else {
                        Err("Unload rejected")
                    }
                }),
            Err(reason) => Err(reason),
        };
        if let Err(reason) = result {
            self.last.truncate(1);
            self.last.push(metric("Unload", reason, ""));
            self.next = Some(Instant::now() + self.interval());
        } else {
            self.next = None
        }
    }
    async fn collect(&mut self) -> Vec<Card> {
        if let Some(reason) = self.blocked {
            self.auth_error = Some(reason);
            if self.id.starts_with("plan/") {
                return self.collect_plan().await;
            }
            return vec![warning("Unknown", reason)];
        }
        if self.last.is_empty()
            && let Some((until, factor)) = *self.gate.lock().unwrap()
        {
            self.backoff = factor;
            if until > Instant::now() {
                self.next = Some(until);
                self.manual_at = Some(until);
                self.waiting = true;
                self.last = unknown("Awaiting refresh");
            }
        }
        if self.next.is_some_and(|t| t > Instant::now()) {
            let mut cards = self.last.clone();
            if self.waiting
                && let Some(at) = self.manual_at
                && at > Instant::now()
            {
                let now = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default();
                let deadline = (now + at.saturating_duration_since(Instant::now())).as_secs() + 1;
                let days = deadline / 86400 - now.as_secs() / 86400;
                let suffix = if days > 0 {
                    format!(" +{days}d")
                } else {
                    String::new()
                };
                cards.push(metric(
                    "Retry at",
                    format!(
                        "{:02}:{:02}:{:02} UTC{suffix}",
                        deadline / 3600 % 24,
                        deadline / 60 % 60,
                        deadline % 60
                    ),
                    "",
                ));
            }
            return cards;
        }
        self.waiting = false;
        self.retry_after = 0;
        self.auth_error = None;
        self.sent = false;
        if self.id.starts_with("plan/") {
            return self.collect_plan().await;
        }
        let result = self.request(None).await;
        let mut limited = matches!(result, Err("Rate limited"));
        let mut daily = None;
        if result.is_ok() && self.s.today.is_none() {
            let now = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let endpoint = match self.s.kind.as_str() {
                "new-api" | "one-api" => Some((
                    format!(
                        "/api/log/self/stat?start_timestamp={}&end_timestamp={now}",
                        now - now % 86400
                    ),
                    "quota",
                    "quota",
                )),
                "sub2api" => Some((
                    "/api/v1/usage/dashboard/stats".into(),
                    "today_actual_cost",
                    "",
                )),
                _ => None,
            };
            if let Some((path, key, unit)) = endpoint {
                let label = if key == "quota" {
                    "Today (UTC)"
                } else {
                    "Today"
                };
                daily = Some(match self.request(Some(&path)).await {
                    Ok(v) => match v["data"].get(key) {
                        None | Some(Value::Null) => metric(label, "Not supplied", ""),
                        Some(value) => amount(value)
                            .map(|n| metric(label, n, unit))
                            .unwrap_or_else(|| warning(label, "Invalid amount")),
                    },
                    Err(reason) => {
                        limited = reason == "Rate limited";
                        warning(label, reason)
                    }
                });
            }
        }
        self.backoff = if limited {
            (self.backoff * 2).min(32)
        } else {
            1
        };
        let now = Instant::now();
        self.next = Some(now + self.interval());
        self.manual_at = if limited {
            self.next
        } else if self.sent {
            Some(now + Duration::from_secs(30))
        } else {
            None
        };
        *self.gate.lock().unwrap() = self.manual_at.map(|at| (at, self.backoff));
        self.last = match result {
            Ok(v) => {
                let mut cards = self.parse(&v);
                if let Some(today) = daily {
                    cards[1] = today
                }
                cards
            }
            Err(e) => vec![warning("Unknown", e)],
        };
        self.last.clone()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use keyring::credential::*;
    use std::{
        io::{Read, Write},
        net::TcpListener,
    };
    #[derive(Debug)]
    struct Local(String);
    impl CredentialBuilderApi for Local {
        fn build(&self, t: Option<&str>, s: &str, u: &str) -> keyring::Result<Box<Credential>> {
            assert_eq!(s, "pulsebar.bound");
            let c = keyring::mock::default_credential_builder().build(t, s, u)?;
            match u {
                "dummy" => c.set_password(
                    &serde_json::to_string(&("ollama", &self.0, false, "sample")).unwrap(),
                )?,
                "session" => c.set_password(
                    &serde_json::to_string(&("ollama", &self.0, true, "session=fake")).unwrap(),
                )?,
                "missing" => (),
                _ => panic!(),
            }
            Ok(c)
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    }
    #[tokio::test]
    async fn unload_only_on_request() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        keyring::set_default_credential_builder(Box::new(Local(format!(
            "http://{}",
            l.local_addr().unwrap()
        ))));
        let mut p = Http::new(Source {
            kind: "ollama".into(),
            cookie_ref: Some("session".into()),
            key_ref: Some("dummy".into()),
            url: format!("http://{}", l.local_addr().unwrap()),
            ..Default::default()
        });
        let foreign = TcpListener::bind("127.0.0.1:0").unwrap();
        foreign.set_nonblocking(true).unwrap();
        let destination = foreign.local_addr().unwrap();
        let t = std::thread::spawn(move || {
            for (index, method) in ["GET /api/ps ", "POST /api/generate ", "POST /api/generate "]
                .into_iter()
                .enumerate()
            {
                let (mut c, _) = l.accept().unwrap();
                let mut b = [0; 4096];
                let n = c.read(&mut b).unwrap();
                assert!(b[..n].starts_with(method.as_bytes()));
                let headers = String::from_utf8_lossy(&b[..n]).to_lowercase();
                assert!(headers.contains("cookie: session=fake"));
                assert!(headers.contains("authorization: bearer sample"));
                if method.starts_with("POST") {
                    assert!(String::from_utf8_lossy(&b[..n]).contains(r#""keep_alive":0"#))
                }
                if index == 1 {
                    write!(c,"HTTP/1.1 307 Temporary Redirect\r\nLocation: http://{destination}/trap\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
                    continue;
                }
                let body = r#"{"models":[{"name":"sample","size_vram":1024}]}"#;
                write!(
                    c,
                    "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .unwrap()
            }
        });
        p.collect().await;
        p.on_action("other").await;
        p.on_action("sample").await;
        assert!(
            matches!(p.last.as_slice(),[Card::StatusList{..},Card::MetricValue{value,..}] if value=="Unload rejected")
        );
        assert_eq!(
            foreign.accept().unwrap_err().kind(),
            std::io::ErrorKind::WouldBlock
        );
        p.on_action("sample").await;
        t.join().unwrap();
        assert!(p.next.is_none())
    }
    #[tokio::test]
    async fn daily_usage() {
        for (kind, first, second, amount) in [
            (
                "new-api",
                "/api/user/self",
                "/api/log/self/stat?start_timestamp=",
                "quota",
            ),
            (
                "one-api",
                "/api/user/self",
                "/api/log/self/stat?start_timestamp=",
                "quota",
            ),
            (
                "sub2api",
                "/api/v1/auth/me",
                "/api/v1/usage/dashboard/stats",
                "today_actual_cost",
            ),
        ] {
            let l = TcpListener::bind("127.0.0.1:0").unwrap();
            let mut p = Http::new(Source {
                kind: kind.into(),
                url: format!("http://{}", l.local_addr().unwrap()),
                ..Default::default()
            });
            let server = std::thread::spawn(move || {
                for endpoint in [first, second] {
                    let (mut c, _) = l.accept().unwrap();
                    let mut b = [0; 4096];
                    let n = c.read(&mut b).unwrap();
                    assert!(
                        String::from_utf8_lossy(&b[..n]).starts_with(&format!("GET {endpoint}"))
                    );
                    let body = serde_json::json!({"data":{amount:"7","balance":12}}).to_string();
                    write!(
                        c,
                        "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",
                        body.len()
                    )
                    .unwrap()
                }
            });
            let cards = p.collect().await;
            server.join().unwrap();
            assert!(matches!(&cards[1],Card::MetricValue{value,..} if value=="7"))
        }
    }
    #[tokio::test]
    async fn backoff_redacts_and_recovers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut p = Http::new(Source {
            kind: "custom".into(),
            url: format!("http://{}/private-path", listener.local_addr().unwrap()),
            seconds: Some(2),
            balance: Some("$.team.credit".into()),
            ..Default::default()
        });
        let server = std::thread::spawn(move || {
            for (code, delay) in [(429, 95), (429, 0), (200, 0)] {
                let (mut c, _) = listener.accept().unwrap();
                let mut buf = [0; 4096];
                let _ = c.read(&mut buf).unwrap();
                let body = r#"{"team":{"credit":"24.5"},"message":"private-body"}"#;
                write!(c,"HTTP/1.1 {code} Test\r\nConnection: close\r\nRetry-After: {delay}\r\nContent-Length: {}\r\n\r\n{body}",body.len()).unwrap()
            }
        });
        for expected in [95, 120, 30] {
            p.next = None;
            let first = p.snapshot().await;
            let next = p.next;
            p.on_action("").await;
            let cached = p.snapshot().await;
            assert!(
                matches!(cached.cards.last(),Some(Card::MetricValue{label,..}) if label=="Retry at")
            );
            assert_eq!(next, p.next);
            assert_eq!(p.interval().as_secs(), expected);
            assert_eq!(first.summary, cached.summary);
            assert!(!serde_json::to_string(&first).unwrap().contains("private-"));
        }
        assert_eq!(p.tray_summary(&p.last), "24.5");
        server.join().unwrap();
    }
    async fn stub(code: u16, body: &'static str) -> Http {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let mut p = Http::new(Source {
            name: "test".into(),
            kind: "new-api".into(),
            seconds: Some(1),
            url: format!("http://{}", l.local_addr().unwrap()),
            ..Default::default()
        });
        let t = std::thread::spawn(move || {
            let (mut c, _) = l.accept().unwrap();
            let mut b = [0; 4096];
            let n = c.read(&mut b).unwrap();
            assert!(b[..n].starts_with(b"GET /api/user/self "));
            write!(
                c,
                "HTTP/1.1 {code} Test\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
            .unwrap()
        });
        p.collect().await;
        t.join().unwrap();
        p
    }
    #[tokio::test]
    async fn protocol() {
        let mut p = stub(200, r#"{"data":{"quota":42,"used_quota":23}}"#).await;
        assert_eq!(p.tray_summary(&p.last), "test 42 quota");
        assert!(matches!(
            &p.last[0],
            Card::MetricValue {
                status: Status::Normal,
                ..
            }
        ));
        assert!(
            matches!(&p.last[1],Card::MetricValue{value,status:Status::Warn,..} if value=="Connection failed")
        );
        assert_eq!(p.collect().await.len(), 3);
        p.manual_at = Some(Instant::now());
        p.on_action("").await;
        assert!(p.next.is_none());
        assert_eq!(stub(429, "").await.interval().as_secs(), 60);
        for (code, reason) in [
            (302, "Redirect refused"),
            (401, "Authentication required"),
            (429, "Rate limited"),
            (403, "Access denied"),
            (404, "Endpoint not found"),
            (500, "Provider unavailable"),
        ] {
            let p = stub(code, "credential-marker").await;
            assert!(
                matches!(&p.last[0],Card::MetricValue{value,status:Status::Warn,..} if value==reason)
            );
        }
        assert_eq!(stub(200, "bad").await.last.len(), 1)
    }

    fn cached(name: &str, wait: u64) -> Http {
        let mut p = Http::new(Source {
            name: name.into(),
            kind: "custom".into(),
            ..Default::default()
        });
        p.last = vec![metric("Balance", 42, "")];
        p.next = Some(Instant::now() + Duration::from_secs(120));
        p.manual_at = Some(Instant::now() + Duration::from_secs(wait));
        p
    }
    #[tokio::test(start_paused = true)]
    async fn expiry_is_per_job_and_does_not_restart_poll() {
        use tokio::{sync::mpsc, time::advance};
        let (tx, mut rx) = mpsc::unbounded_channel();
        let a = start(Box::new(cached("A", 30)), tx.clone());
        let b = start(Box::new(cached("B", 70)), tx.clone());
        for _ in 0..2 {
            assert_eq!(rx.recv().await.unwrap().cards.len(), 1);
        }
        for j in [&a, &b] {
            j.tx.send(String::new()).await.unwrap();
            assert_eq!(rx.recv().await.unwrap().cards.len(), 2);
        }
        advance(Duration::from_secs(20)).await;
        a.tx.send(String::new()).await.unwrap();
        let again = rx.recv().await.unwrap();
        assert!(matches!(&again.cards[1],Card::MetricValue{value,..} if value.contains("UTC")));
        let t = Instant::now();
        let clean = rx.recv().await.unwrap();
        assert_eq!(clean.name, "A");
        assert_eq!(clean.cards.len(), 1);
        assert_eq!(Instant::now() - t, Duration::from_secs(10));
        drop(b);
        let replacement = start(Box::new(cached("B", 80)), tx);
        assert_eq!(rx.recv().await.unwrap().name, "B");
        replacement.tx.send(String::new()).await.unwrap();
        assert_eq!(rx.recv().await.unwrap().cards.len(), 2);
        let clean = rx.recv().await.unwrap();
        assert_eq!(clean.name, "B");
        assert_eq!(Instant::now() - t, Duration::from_secs(90));
        assert_eq!(clean.cards.len(), 1);
    }
    #[tokio::test(start_paused = true)]
    async fn reenable_preserves_extended_retry_after() {
        let mut p = cached("B", 30);
        let until = Instant::now() + Duration::from_secs(150);
        *p.gate.lock().unwrap() = Some((until, 4));
        p.last.clear();
        let mut new = Http::new(p.s.clone());
        new.gate = p.gate.clone();
        drop(p);
        assert_eq!(new.collect().await.len(), 2);
        assert_eq!(new.backoff, 4);
        tokio::time::advance(Duration::from_secs(31)).await;
        new.on_action("").await;
        assert!(
            matches!(&new.collect().await[1],Card::MetricValue{value,..} if value.contains("UTC"))
        );
        assert_eq!(new.next, Some(until));
        assert_eq!(new.take_expiry().unwrap().0, until.into_std());
    }
}

#[test]
fn dashboard_amounts_do_not_round_large_quotas() {
    assert_eq!(
        amount(&Value::from(123456789012345678u64)).as_deref(),
        Some("123456789012345678")
    );
    assert_eq!(amount(&Value::from(" 142.70 ")).as_deref(), Some("142.70"));
    assert!(amount(&Value::from("infinity")).is_none());
}

#[tokio::test]
async fn refuse_legacy_reference_retarget_before_keyring_access() {
    let mut session = Session::default();
    let mut c = Config {
        sources: vec![Source {
            name: "A".into(),
            kind: "new-api".into(),
            key_ref: Some("old".into()),
            url: "http://127.0.0.1:1".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    drop(session.plugins(&c));
    c.sources[0].url = "http://127.0.0.1:2".into();
    assert!(
        matches!(&session.plugins(&c)[0].collect().await[0],Card::MetricValue{value,..}if value.starts_with("Address changed"))
    );
}
