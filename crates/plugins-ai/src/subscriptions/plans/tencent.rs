//! DescribePkg uses China local time for timestamps without an offset.
use super::*;
fn date(v: &Value) -> Result<Option<i64>> {
    if v.is_null() || v == "" {
        return Ok(None);
    }
    timestamp(v)
        .or_else(|| {
            chrono::NaiveDateTime::parse_from_str(v.as_str()?, "%Y-%m-%d %H:%M:%S")
                .ok()?
                .and_local_timezone(chrono_tz::Asia::Shanghai)
                .single()
                .map(|t| t.timestamp())
        })
        .map(Some)
        .ok_or(BAD)
}
pub(super) fn parse(r: &mut Reading, v: &Value) -> Result<()> {
    let body = v.get("Response").ok_or(BAD)?;
    if let Some(e) = body.get("Error") {
        let code = e["Code"].as_str().unwrap_or_default();
        return Err(if code.contains("Limit") {
            RATE
        } else if code.contains("Auth") {
            "cli_auth"
        } else {
            BAD
        });
    }
    let mut active = vec![];
    let mut expired = false;
    for pkg in items(&body["PkgList"])? {
        let kind = pkg["PkgType"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let name = pkg["PkgName"]
            .as_str()
            .unwrap_or_default()
            .to_ascii_lowercase();
        if kind.contains("token")
            || name.contains("token")
            || !(matches!(kind.as_str(), "lite" | "pro")
                || matches!(name.as_str(), "lite" | "pro")
                || name.contains("coding plan"))
        {
            continue;
        }
        if date(&pkg["EndTime"])?.is_some_and(|t| t <= r.sampled_at) || pkg["Status"] == "Expired" {
            expired = true;
            continue;
        }
        if pkg["Status"] != "Normal" || date(&pkg["StartTime"])?.is_some_and(|t| t > r.sampled_at) {
            continue;
        }
        active.push(pkg);
    }
    if active.is_empty() {
        return Err(if expired { "expired" } else { "no_package" });
    }
    // Multiple packages need stable, opaque labels so pins never follow array order.
    if active.len() > 1
        && active
            .iter()
            .any(|p| p["ResourceId"].as_str().is_none_or(str::is_empty))
    {
        return Err(BAD);
    }
    for pkg in &active {
        let group = if active.len() > 1 {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut h = DefaultHasher::new();
            pkg["ResourceId"].as_str().hash(&mut h);
            format!("Pkg {:06x} · ", h.finish() & 0xffffff)
        } else {
            String::new()
        };
        for (field, key) in [
            ("PerFiveHour", "5h"),
            ("PerWeek", "7d"),
            ("PerMonth", "1mo"),
        ] {
            let w = &pkg["UsageDetail"][field];
            if w.is_null() {
                continue;
            }
            let counts = match (w["Used"].as_u64(), w["Total"].as_u64()) {
                (Some(u), Some(t)) if t > 0 && u <= t && t <= 1 << 53 => Some((u, t)),
                (Some(0), Some(0)) => continue,
                _ if w["Used"].is_null() && w["Total"].is_null() => None,
                _ => return Err(BAD),
            };
            let pct = counts
                .map(|(u, t)| 100. * u as f64 / t as f64)
                .or_else(|| num(&w["UsagePercent"]));
            let label = format!("{group}{key}");
            let reset = date(&w["EndTime"])?;
            r.add_plan(&label, pct, &serde_json::json!(reset))?;
            if let Some((u, t)) = counts {
                let window = match label.as_str() {
                    "5h" => r.five_hour.as_mut(),
                    "7d" => r.seven_day.as_mut(),
                    _ => r.additional.get_mut(&label),
                };
                if let Some(window) = window {
                    window.set_count(t - u, Some(t))
                }
            }
        }
    }
    Ok(())
}
