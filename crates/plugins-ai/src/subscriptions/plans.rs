//! Read-only, opt-in subscriptions. Protocol references in docs/coding-plans.md.
use super::*;
use crate::Http;
mod command;
mod tencent;
const BAD: &str = "invalid_quota";
const AUTH: &str = "plan_auth";
const RATE: &str = "rate_limited";

fn num(x: &Value) -> Option<f64> {
    x.as_f64()
        .or_else(|| x.as_str()?.trim().trim_end_matches('%').parse().ok())
        .filter(|v| v.is_finite())
}
fn timestamp(x: &Value) -> Option<i64> {
    if let Some(n) = x.as_i64().or_else(|| x.as_str()?.parse().ok()) {
        return Some(if n >= 1_000_000_000_000 { n / 1000 } else { n });
    }
    chrono::DateTime::parse_from_rfc3339(x.as_str()?)
        .ok()
        .map(|t| t.timestamp())
}
fn ratio(used: f64, total: f64) -> Option<f64> {
    (total > 0. && (0.0..=total).contains(&used)).then(|| used / total * 100.)
}
fn items(v: &Value) -> Result<&[Value]> {
    v.as_array()
        .map(Vec::as_slice)
        .filter(|a| a.len() <= 128)
        .ok_or(BAD)
}
impl Reading {
    fn add_plan(&mut self, key: &str, pct: Option<f64>, reset: &Value) -> Result<()> {
        let Some(pct) = pct else { return Ok(()) };
        let t = if reset.is_null() || timestamp(reset) == Some(0) {
            None
        } else {
            Some(timestamp(reset).ok_or(BAD)?)
        };
        if t.is_some_and(|v| v <= self.sampled_at) {
            self.error = Some("expired".into());
            return Ok(());
        }
        let minutes = match key.rsplit(" · ").next() {
            Some("5h") => Some(300),
            Some("7d") => Some(10080),
            Some("1d") => Some(1440),
            _ => None,
        };
        let w = Window::new(pct, t, minutes, self.sampled_at).ok_or(BAD)?;
        let prev = match key {
            "5h" => self.five_hour.replace(w),
            "7d" => self.seven_day.replace(w),
            _ => self.additional.insert(key.into(), w),
        };
        if prev.is_some() {
            return Err(BAD);
        }
        Ok(())
    }
}
fn period(n: i64, unit: &str) -> Option<String> {
    if !(1..=10080).contains(&n) {
        return None;
    }
    let m = n * match unit.trim_start_matches("TIME_UNIT_").trim_end_matches('S') {
        "MINUTE" => 1,
        "HOUR" => 60,
        "DAY" => 1440,
        "WEEK" => 10080,
        "MONTH" => return Some(format!("{n}mo")),
        _ => return None,
    };
    Some(if m % 1440 == 0 {
        format!("{}d", m / 1440)
    } else if m % 60 == 0 {
        format!("{}h", m / 60)
    } else {
        format!("{m}m")
    })
}
fn glm(r: &mut Reading, v: &Value) -> Result<()> {
    if v["success"] == false {
        return Err(AUTH);
    }
    for row in items(&v["data"]["limits"])? {
        let unit = match num(&row["unit"]).map(|n| n as i64) {
            Some(1) => "DAY",
            Some(3) => "HOUR",
            Some(5) => "MINUTE",
            Some(6) => "WEEK",
            _ => "",
        };
        let p = period(num(&row["number"]).unwrap_or_default() as i64, unit);
        let key = match row["type"].as_str() {
            Some("TIME_LIMIT") => p
                .filter(|p| p != "1m")
                .map_or_else(|| "MCP".into(), |p| format!("MCP · {p}")),
            Some("TOKENS_LIMIT" | "CREDIT_LIMIT") => {
                let Some(key) = p else { continue };
                key
            }
            _ => continue,
        };
        let pct = num(&row["percentage"])
            .or_else(|| ratio(num(&row["currentValue"])?, num(&row["usage"])?));
        r.add_plan(&key, pct, &row["nextResetTime"])?;
    }
    Ok(())
}
fn mini(r: &mut Reading, v: &Value) -> Result<()> {
    if let Some(code) = num(&v["base_resp"]["status_code"])
        && code != 0.
    {
        return Err(match code as i64 {
            1016 | 1003 => AUTH,
            1002 => RATE,
            _ => BAD,
        });
    }
    let rows = items(
        v.pointer("/data/model_remains")
            .unwrap_or(&v["model_remains"]),
    )?;
    for row in rows {
        let old = r.source == "minimax-coding";
        let model = row["model_name"].as_str().unwrap_or_default();
        if !old && model != "general" {
            continue;
        }
        for (prefix, key, time) in [
            ("current_interval", "5h", "end_time"),
            ("current_weekly", "7d", "weekly_end_time"),
        ] {
            let field = |s: &str| num(&row[format!("{prefix}_{s}")]);
            let status = field("status");
            let pct = match r.source.as_str() {
                "minimax-cn" => match status {
                    Some(3.) => continue,
                    Some(2.) => Some(100.),
                    _ => field("used_percent")
                        .and_then(|n| ratio(n, field("total_percent").unwrap_or(100.))),
                },
                "minimax-token" => field("remaining_percent")
                    .filter(|n| status != Some(3.) || *n < 100.)
                    .map(|n| 100. - n),
                _ => field("usage_count").and_then(|left| {
                    let total = field("total_count")?;
                    ratio(total - left, total)
                }),
            };
            let key = if old && rows.len() > 1 {
                format!("{} · {key}", tag(model).ok_or(BAD)?)
            } else {
                key.into()
            };
            r.add_plan(&key, pct, &row[time])?;
        }
    }
    Ok(())
}
fn kimi(r: &mut Reading, v: &Value) -> Result<()> {
    let limits = if v["limits"].is_null() {
        &[][..]
    } else {
        items(&v["limits"])?
    };
    for (summary, row) in limits
        .iter()
        .map(|row| (false, row))
        .chain(v.get("usage").map(|row| (true, row)))
    {
        let d = row.get("detail").unwrap_or(row);
        let w = row.get("window").unwrap_or(row);
        let label = ["name", "title", "scope"]
            .iter()
            .find_map(|k| row[*k].as_str().or(d[*k].as_str()))
            .unwrap_or_default()
            .to_lowercase();
        let p = period(
            num(&w["duration"]).unwrap_or_default() as i64,
            w["timeUnit"].as_str().unwrap_or_default(),
        );
        let key = if label.contains("extra") || label.contains("加油包") {
            "Extra".into()
        } else if let Some(p) = p {
            p
        } else if (r.source == "kimi-legacy" && summary && label.is_empty())
            || label.contains("week")
            || label.contains('周')
        {
            "7d".into()
        } else if label.contains("month") || label.contains('月') {
            "1mo".into()
        } else if summary {
            "Summary".into()
        } else {
            continue;
        };
        let Some(limit) = num(&d["limit"]) else {
            continue;
        };
        let pct = num(&d["used"])
            .or_else(|| Some(limit - num(&d["remaining"])?))
            .and_then(|n| ratio(n, limit));
        let t = ["resetTime", "resetAt", "reset_at", "reset_time"]
            .iter()
            .find_map(|k| d.get(*k))
            .unwrap_or(&Value::Null);
        r.add_plan(&key, pct, t)?;
    }
    Ok(())
}
fn bailian(r: &mut Reading, v: &Value) -> Result<()> {
    if r.source == "bl-coding" {
        for (field, key) in [
            ("per5Hour", "5h"),
            ("perWeek", "7d"),
            ("perBillMonth", "1mo"),
        ] {
            let w = &v[field];
            if !w.is_null() && !w.is_object() {
                return Err(BAD);
            }
            let p = w["percentage"]
                .as_f64()
                .map(|n| 100. * n)
                .or_else(|| ratio(w["usedQuota"].as_f64()?, w["totalQuota"].as_f64()?));
            r.add_plan(key, p, &w["resetTime"])?;
        }
    } else {
        if !v["hasQuotaData"].as_bool().ok_or(BAD)? {
            return Err(EMPTY);
        }
        for (k, value) in v.as_object().ok_or(BAD)? {
            let Some(prefix) = k.strip_suffix("Percentage") else {
                continue;
            };
            let raw = prefix.strip_prefix("per").ok_or(BAD)?;
            let (digits, unit) = raw.split_at(raw.find(|c: char| !c.is_ascii_digit()).ok_or(BAD)?);
            let key =
                period(digits.parse().map_err(|_| BAD)?, &unit.to_ascii_uppercase()).ok_or(BAD)?;
            r.add_plan(
                &key,
                Some(value.as_f64().ok_or(BAD)? * 100.),
                &v[format!("{prefix}ResetTime")],
            )?;
        }
    }
    Ok(())
}
fn ark(r: &mut Reading, v: &Value) -> Result<()> {
    let product = if r.source == "ark-coding" {
        "coding-plan"
    } else {
        "agent-plan"
    };
    let item = items(&v["items"])?
        .iter()
        .find(|x| x["product"] == product)
        .ok_or(EMPTY)?;
    if !item["error"].is_null() {
        return Err("plan_connection");
    }
    if !item["subscribed"].as_bool().ok_or(BAD)? {
        return Err(EMPTY);
    }
    for w in items(&item["periods"])? {
        let key = match w["label"].as_str() {
            Some("session" | "5h") => "5h",
            Some("weekly") => "7d",
            Some("monthly") => "1mo",
            Some("daily") => "1d",
            _ => continue,
        };
        let p = match (num(&w["total"]), num(&w["used"])) {
            (Some(t), Some(u)) => ratio(u, t),
            _ => num(&w["percent"]),
        };
        r.add_plan(key, p, &w["reset_at"])?;
    }
    Ok(())
}
fn decode(kind: &str, v: &Value, at: i64) -> Result<Reading> {
    if let Some(code) = num(&v["code"]).or_else(|| num(&v["error"]["code"])) {
        match code as i64 {
            401 | 403 | 1000 | 1001 | 1002 | 1003 | 1004 => return Err(AUTH),
            429 | 1302 | 1305 => return Err(RATE),
            0 | 200 => {}
            _ => return Err(BAD),
        }
    }
    if !v.is_object() || !v["error"].is_null() {
        return Err(BAD);
    }
    let mut r = Reading::at(kind, at);
    match kind {
        "tencent-coding" => tencent::parse(&mut r, v)?,
        "glm-cn" => glm(&mut r, v)?,
        "kimi-code" | "kimi-legacy" => kimi(&mut r, v)?,
        "minimax-cn" | "minimax-token" | "minimax-coding" => mini(&mut r, v)?,
        "bl-coding" | "bl-token" => bailian(&mut r, v)?,
        "bl-team" => command::team(&mut r, v)?,
        "ark-coding" | "ark-agent" => ark(&mut r, v)?,
        _ => return Err(BAD),
    }
    if r.windows().next().is_none() {
        return Err(if r.error.is_some() { "expired" } else { EMPTY });
    }
    r.error = None;
    r.available = true;
    Ok(r)
}
impl Http {
    async fn read_plan(&mut self) -> Result<Reading> {
        if self.blocked == Some("Plan and CLI profile already added.") {
            return Err("duplicate_cli");
        }
        if !self.s.valid_plan() {
            return Err(if plan_cli(&self.s.kind) {
                "invalid_profile_name"
            } else {
                AUTH
            });
        }
        if self.blocked.is_some() {
            return Err(AUTH);
        }
        let v = if plan_cli(&self.s.kind) {
            self.sent = true;
            tokio::time::timeout(
                Duration::from_secs(10),
                command::query(&self.s.kind, self.s.plan_profile.as_deref()),
            )
            .await
            .map_err(|_| "timeout")??
        } else {
            if self.s.key_ref.is_none() {
                return Err(AUTH);
            }
            self.request(None).await.map_err(|e| match e {
                "Authentication required" | "Access denied" => AUTH,
                "Rate limited" => RATE,
                "Invalid JSON" | "Response too large" => BAD,
                _ if self.auth_error.is_some() => AUTH,
                _ => "plan_connection",
            })?
        };
        decode(&self.s.kind, &v, now())
    }
    pub(crate) async fn collect_plan(&mut self) -> Vec<Card> {
        let result = self.read_plan().await;
        self.backoff = if result.is_err() {
            (self.backoff * 2).min(16)
        } else {
            1
        };
        let clock = Instant::now();
        self.next = Some(clock + self.interval());
        self.manual_at = if matches!(result, Err(RATE)) {
            self.next
        } else {
            Some(clock + Duration::from_secs(30))
        };
        *self.gate.lock().unwrap() = self.manual_at.map(|t| (t, self.backoff));
        let r = result.unwrap_or_else(|code| Reading {
            error: Some(code.into()),
            ..Reading::at(&self.s.kind, now())
        });
        self.last = r.cards();
        if let Some(at) = self.manual_at {
            let deadline = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                + at.saturating_duration_since(clock);
            self.last
                .push(metric("Refresh at", deadline.as_millis(), "unix-ms"));
        }
        self.last.clone()
    }
}

/// A preview never stages or updates a system credential.
pub async fn preview(
    kind: String,
    plan_profile: Option<String>,
    key: String,
    before: Option<Source>,
) -> Result<Reading> {
    let url = plan_url(&kind).ok_or(BAD)?;
    let mut s = Source {
        plan_profile,
        kind,
        url: url.into(),
        ..Default::default()
    };
    if plan_cli(&s.kind)
        && Config::read().is_some_and(|cfg| {
            cfg.sources
                .iter()
                .any(|x| Some(x) != before.as_ref() && x.same_cli(&s))
        })
    {
        return Err("duplicate_cli");
    }
    let fresh = !key.is_empty();
    if fresh {
        s.key_ref = Some("preview".into())
    } else if let Some(old) = before.filter(|v| v.kind == s.kind && v.url == url) {
        crate::accounts::validate(&Config::read().ok_or(AUTH)?, &old).map_err(|_| AUTH)?;
        s.key_ref = old.key_ref;
    }
    let mut p = Http::new(s);
    p.preview_key = fresh.then_some(key);
    p.read_plan().await
}

#[cfg(test)]
mod tests;
