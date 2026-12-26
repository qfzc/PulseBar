//! Public announcements, deliberately independent of signed-in quota windows.
use chrono::{DateTime, Utc};
use reqwest::{Client, header};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

pub const PAGE: &str = "https://codex-resets.com/";
const STATUS: &str = "https://codex-resets.com/api/v1/status";
const RETRY: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_secs(15 * 60);
const MAX_STALE: i64 = 3600;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Forecast {
    pub source: &'static str,
    pub sampled_at: i64,
    pub stale: bool,
    pub latest_reset: Option<Reset>,
    #[serde(flatten)]
    pub signal: Signal,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
pub struct Reset {
    pub announced_at: i64,
    pub reset_type: Option<ResetType>,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum ResetType {
    Regular,
    Banked,
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    Elevated,
    Strong,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Signal {
    Scheduled {
        scheduled_for: Option<i64>,
        reset_type: Option<ResetType>,
    },
    Watch {
        level: Level,
        reset_chance_percent: Option<u8>,
        forecast_window: Option<String>,
        expires_at: i64,
    },
    Inactive,
    Unavailable,
}

fn timestamp(v: &Value) -> Option<i64> {
    let t = DateTime::parse_from_rfc3339(v.as_str()?).ok()?.timestamp();
    (1..=253402300799).contains(&t).then_some(t)
}

fn kind(v: &Value) -> Option<ResetType> {
    match v["reset_type"].as_str()? {
        "regular" => Some(ResetType::Regular),
        "banked" => Some(ResetType::Banked),
        _ => None,
    }
}

// Only accept the public v1 fields. Never forward post bodies or source URLs.
fn parse(payload: &Value, now: i64) -> Option<Forecast> {
    let data = payload.get("data")?;
    let latest = &data["latest_reset"];
    let latest_reset = timestamp(&latest["announced_at"])
        .filter(|&t| t <= now)
        .map(|announced_at| Reset {
            announced_at,
            reset_type: kind(latest),
        });
    let scheduled = &data["scheduled_reset"];
    let signal = if !scheduled.is_null() {
        if scheduled["status"] != "scheduled" {
            return None;
        }
        // An elapsed deadline alone does not confirm that a reset took place.
        Signal::Scheduled {
            scheduled_for: match &scheduled["scheduled_for"] {
                Value::Null => None,
                v => Some(timestamp(v)?),
            },
            reset_type: kind(scheduled),
        }
    } else {
        match data.get("active_watch")? {
            Value::Null => Signal::Inactive,
            watch => {
                let expires_at = timestamp(&watch["expires_at"])?;
                let level = match watch["level"].as_str()? {
                    "strong" => Level::Strong,
                    "elevated" => Level::Elevated,
                    _ => return None,
                };
                let reset_chance_percent = match &watch["reset_chance_percent"] {
                    Value::Null => None,
                    v => Some(v.as_u64().filter(|&n| n <= 100)? as u8),
                };
                let forecast_window = watch["forecast_window"]
                    .as_str()
                    .map(str::trim)
                    .filter(|s| {
                        !s.is_empty()
                            && s.len() <= 100
                            && s.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
                            && !s.contains("://")
                    })
                    .map(str::to_owned);
                Signal::Watch {
                    level,
                    reset_chance_percent,
                    forecast_window,
                    expires_at,
                }
            }
        }
    };
    Some(
        Forecast {
            source: PAGE,
            sampled_at: now,
            stale: false,
            latest_reset,
            signal,
        }
        .at(now),
    )
}

impl Forecast {
    /// Recheck validity at display time, including after sleep or a failed refresh.
    pub fn at(mut self, now: i64) -> Self {
        if !(0..MAX_STALE).contains(&now.saturating_sub(self.sampled_at)) {
            return Self::unavailable(now);
        }
        if matches!(self.signal, Signal::Watch { expires_at, .. } if expires_at <= now) {
            self.signal = Signal::Inactive;
        }
        self
    }

    fn unavailable(now: i64) -> Self {
        Self {
            source: PAGE,
            sampled_at: now,
            stale: false,
            latest_reset: None,
            signal: Signal::Unavailable,
        }
    }

    pub fn next_boundary(&self, now: i64) -> Option<i64> {
        match self.signal {
            Signal::Scheduled { scheduled_for, .. } => scheduled_for,
            Signal::Watch { expires_at, .. } => Some(expires_at),
            _ => None,
        }
        .filter(|&t| t > now)
    }
}

async fn request(url: &str) -> Result<Forecast, Duration> {
    // No provider client, authentication, cookies, query parameters or redirects.
    let mut response = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .timeout(Duration::from_secs(6))
        .user_agent("PulseBar")
        .build()
        .map_err(|_| RETRY)?
        .get(url)
        .header(header::ACCEPT, "application/json")
        .send()
        .await
        .map_err(|_| RETRY)?;
    if !response.status().is_success() {
        let retry = response
            .headers()
            .get(header::RETRY_AFTER)
            .and_then(|v| v.to_str().ok()?.parse::<u32>().ok())
            .unwrap_or_default();
        return Err(RETRY.max(Duration::from_secs(retry.into())));
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| RETRY)? {
        if bytes.len() + chunk.len() > 64 * 1024 {
            return Err(RETRY);
        }
        bytes.extend_from_slice(&chunk);
    }
    let value = serde_json::from_slice(&bytes).map_err(|_| RETRY)?;
    parse(&value, Utc::now().timestamp()).ok_or(RETRY)
}

fn settle(
    previous: Option<Forecast>,
    result: Result<Forecast, Duration>,
    now: i64,
) -> (Forecast, Duration) {
    match result {
        Ok(report) => {
            let delay = report
                .next_boundary(now)
                .map(|t| POLL.min(Duration::from_secs((t - now) as u64)))
                .unwrap_or(POLL);
            (report, delay)
        }
        Err(retry) => {
            let mut report = previous
                .unwrap_or_else(|| Forecast::unavailable(now))
                .at(now);
            report.stale = report.signal != Signal::Unavailable;
            (report, retry)
        }
    }
}

/// The second value is the delay before the next automatic check.
pub async fn refresh(previous: Option<Forecast>) -> (Forecast, Duration) {
    let result = request(STATUS).await;
    settle(previous, result, Utc::now().timestamp())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{
        io::{BufRead, BufReader, Write},
        net::TcpListener,
    };

    const NOW: i64 = 1_800_000_000;
    fn date(t: i64) -> String {
        DateTime::from_timestamp(t, 0).unwrap().to_rfc3339()
    }
    fn watch(chance: Value) -> Value {
        json!({"data": {"active_watch": {
            "level": "strong", "reset_chance_percent": chance,
            "forecast_window": "by Sunday evening (Pacific time)",
            "expires_at": date(NOW + 45), "text": "SENSITIVE",
            "source": {"url": "https://untrusted.example"}
        }}})
    }

    #[test]
    fn scheduled_takes_priority_and_does_not_promise_completion() {
        let mut data = watch(json!(90));
        data["data"]["latest_reset"] = json!({"announced_at":date(NOW-120),"reset_type":"regular"});
        data["data"]["scheduled_reset"] = json!({
            "status":"scheduled", "scheduled_for":date(NOW+7), "reset_type":"banked"
        });
        let f = parse(&data, NOW).unwrap();
        assert_eq!(f.latest_reset.unwrap().reset_type, Some(ResetType::Regular));
        assert_eq!(
            f.signal,
            Signal::Scheduled {
                scheduled_for: Some(NOW + 7),
                reset_type: Some(ResetType::Banked)
            }
        );
        let (f, delay) = settle(None, Ok(f), NOW);
        assert_eq!(delay, Duration::from_secs(7));
        assert_eq!(f.next_boundary(NOW + 7), None);
        assert_eq!(f.clone().at(NOW + 9), f);
        data["data"]["scheduled_reset"]["scheduled_for"] = Value::Null;
        assert!(matches!(
            parse(&data, NOW).unwrap().signal,
            Signal::Scheduled {
                scheduled_for: None,
                ..
            }
        ));
    }

    #[test]
    fn signal_validity_is_separate_from_schedule_and_probability() {
        for percent in [None, Some(0), Some(1), Some(75), Some(100)] {
            let payload = watch(json!(percent));
            let f = parse(&payload, NOW).unwrap();
            assert!(
                matches!(f.signal, Signal::Watch { reset_chance_percent, .. } if percent==reset_chance_percent)
            );
            let output = serde_json::to_string(&f).unwrap();
            for forbidden in ["SENSITIVE", "untrusted", "scheduled_for", "resets_at"] {
                assert!(!output.contains(forbidden));
            }
            assert_eq!(f.at(NOW + 45).signal, Signal::Inactive);
            assert_eq!(parse(&payload, NOW + 45).unwrap().signal, Signal::Inactive);
        }
    }

    #[test]
    fn absent_and_malformed_are_distinct() {
        let quiet = parse(&json!({"data":{"active_watch":null}}), NOW).unwrap();
        assert_eq!(quiet.signal, Signal::Inactive);
        assert_eq!(settle(None, Ok(quiet), NOW).1, POLL);
        for value in [
            json!({}),
            json!({"data":{}}),
            watch(json!(101)),
            watch(json!(-1)),
            watch(json!(true)),
            watch(json!("75")),
        ] {
            assert!(parse(&value, NOW).is_none());
        }
        let mut payload = watch(Value::Null);
        payload["data"]["active_watch"]["forecast_window"] = json!("Do not display\nthis");
        assert!(matches!(
            parse(&payload, NOW).unwrap().signal,
            Signal::Watch {
                forecast_window: None,
                ..
            }
        ));
        payload["data"]["active_watch"]["expires_at"] = json!("invalid");
        assert!(parse(&payload, NOW).is_none());
    }

    #[test]
    fn outage_preserves_only_bounded_and_valid_data() {
        let f = parse(&watch(Value::Null), NOW).unwrap();
        assert_eq!(settle(None, Ok(f.clone()), NOW).1, Duration::from_secs(45));
        let (cached, retry) = settle(Some(f.clone()), Err(RETRY), NOW + 1);
        assert_eq!(retry, RETRY);
        assert!(cached.stale);
        assert_eq!(cached.sampled_at, NOW);
        assert_eq!(cached.signal, f.signal);
        let (expired, _) = settle(Some(cached), Err(RETRY), NOW + 45);
        assert_eq!(expired.signal, Signal::Inactive);
        assert_eq!(expired.at(NOW + MAX_STALE).signal, Signal::Unavailable);
        assert_eq!(settle(None, Err(RETRY), NOW).0.signal, Signal::Unavailable);
    }

    #[tokio::test]
    async fn anonymous_get_refuses_redirects_and_respects_backoff() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let peer = std::thread::spawn(move || {
            for status in ["302 Found", "429 Too Many Requests", "200 OK"] {
                let (mut socket, _) = listener.accept().unwrap();
                let headers = BufReader::new(&socket)
                    .lines()
                    .map(Result::unwrap)
                    .take_while(|line| !line.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n")
                    .to_lowercase();
                assert!(headers.starts_with("get /api/v1/status http/"));
                assert!(headers.contains("accept: application/json"));
                assert!(!headers.contains("authorization:") && !headers.contains("cookie:"));
                let body = r#"{"data":{"active_watch":null}}"#;
                write!(socket, "HTTP/1.1 {status}\r\nLocation: http://{addr}/bad\r\nRetry-After: 125\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
            }
        });
        let url = format!("http://{addr}/api/v1/status");
        for _ in 0..2 {
            assert_eq!(request(&url).await, Err(Duration::from_secs(125)));
        }
        assert_eq!(request(&url).await.unwrap().signal, Signal::Inactive);
        peer.join().unwrap();
    }
}
