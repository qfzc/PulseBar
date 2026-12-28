use super::*;
use tokio::io::AsyncReadExt;

async fn run(profile: Option<&str>, binary: &str, args: &[&str]) -> Result<Value> {
    let dir = tempfile::tempdir().map_err(|_| "cli_failed")?;
    let mut c = cli::command(binary, dir.path()).map_err(|e| {
        if binary.starts_with("python") {
            "tc_sdk"
        } else {
            e
        }
    })?;
    let path = c
        .as_std()
        .get_envs()
        .find_map(|(k, v)| (k == "PATH").then(|| v.map(|s| s.to_owned())))
        .flatten()
        .ok_or("cli_failed")?;
    c.env_clear()
        .env("PATH", path)
        .env("NO_UPDATE_NOTIFIER", "1")
        .env("ARKCLI_NO_UPDATE_NOTIFIER", "1")
        .env("DO_NOT_TRACK", "1")
        .env("CI", "1");
    for k in [
        "HOME",
        "USERPROFILE",
        "APPDATA",
        "LOCALAPPDATA",
        "SystemRoot",
        "TEMP",
        "TMP",
        "XDG_CONFIG_HOME",
        "LANG",
        "TZ",
    ] {
        if let Some(value) = std::env::var_os(k) {
            c.env(k, value);
        }
    }
    if binary == "bl" {
        c.env("BAILIAN_BASE_URL", "https://dashscope.aliyuncs.com")
            .env("DASHSCOPE_BASE_URL", "https://dashscope.aliyuncs.com");
    }
    c.args(args);
    if let Some(profile) = profile {
        c.arg(if binary == "bl" {
            "--config"
        } else {
            "--profile"
        })
        .arg(profile);
    }
    c.stderr(std::process::Stdio::piped());
    let mut guard = cli::Guard(c.spawn().map_err(|_| "cli_missing")?);
    let mut out = guard.0.stdout.take().ok_or(BAD)?.take(1048577);
    let mut err = guard.0.stderr.take().ok_or(BAD)?.take(65537);
    let (mut a, mut b) = (vec![], vec![]);
    tokio::try_join!(out.read_to_end(&mut a), err.read_to_end(&mut b)).map_err(|_| BAD)?;
    if a.len() > 1048576 || b.len() > 65536 {
        return Err(BAD);
    }
    let status = guard.0.wait().await.map_err(|_| BAD)?;
    let json = serde_json::from_slice::<Value>(&a);
    if !status.success()
        || json
            .as_ref()
            .is_ok_and(|v| !v["error"].is_null() || v["Success"] == false)
    {
        b.extend(a);
        let msg = String::from_utf8_lossy(&b).to_lowercase();
        return Err(if msg.contains("tc_sdk") {
            "tc_sdk"
        } else if ["429", "rate limit", "throttl", "限流"]
            .iter()
            .any(|s| msg.contains(s))
        {
            RATE
        } else if [
            "401",
            "403",
            "login",
            "logged in",
            "auth",
            "forbidden",
            "permission",
            "登录",
            "授权",
            "not configured",
        ]
        .iter()
        .any(|s| msg.contains(s))
        {
            "cli_auth"
        } else {
            "cli_failed"
        });
    }
    json.map_err(|_| BAD)
}
pub(super) async fn query(kind: &str, profile: Option<&str>) -> Result<Value> {
    match kind {
        "tencent-coding" => {
            run(
                None,
                if cfg!(windows) { "python" } else { "python3" },
                &[
                    "-I",
                    "-c",
                    include_str!("tencent.py"),
                    profile.ok_or("invalid_profile_name")?,
                ],
            )
            .await
        }
        "bl-token" | "bl-coding" => {
            run(
                profile,
                "bl",
                &[
                    "usage",
                    if kind == "bl-token" {
                        "token-plan"
                    } else {
                        "coding-plan"
                    },
                    "--output",
                    "json",
                    "--console-site",
                    "domestic",
                ],
            )
            .await
        }
        "ark-coding" | "ark-agent" => {
            run(
                profile,
                "arkcli",
                &[
                    "usage",
                    "plan",
                    "--product",
                    if kind == "ark-agent" {
                        "agent-plan"
                    } else {
                        "coding-plan"
                    },
                    "--format",
                    "json",
                ],
            )
            .await
        }
        "bl-team" => {
            let mut pages = Vec::new();
            for i in 1..=20 {
                let page = run(
                    profile,
                    "bl",
                    &[
                        "token-plan",
                        "list-seats",
                        "--page-no",
                        &i.to_string(),
                        "--page-size",
                        "50",
                        "--output",
                        "json",
                    ],
                )
                .await?;
                let total = page["Data"]["Total"].as_u64().ok_or(BAD)?;
                pages.push(page);
                if total <= i * 50 {
                    return Ok(serde_json::json!({"pages":pages}));
                }
            }
            Err(BAD)
        }
        _ => Err(BAD),
    }
}
// Reject incomplete and shifting pages. No seat identifiers leave this scope.
pub(super) fn team(r: &mut Reading, v: &Value) -> Result<()> {
    let mut seen = std::collections::HashSet::new();
    let mut ends = std::collections::BTreeSet::new();
    let (mut total, mut left) = (0., 0.);
    let pages = items(&v["pages"])?;
    let count = pages.first().ok_or(BAD)?["Data"]["Total"]
        .as_u64()
        .ok_or(BAD)?;
    for (i, page) in pages.iter().enumerate() {
        let d = &page["Data"];
        if page["Success"] != true
            || d["PageNo"] != i + 1
            || d["PageSize"] != 50
            || d["Total"] != count
        {
            return Err(BAD);
        }
        for seat in items(&d["Items"])? {
            if !seen.insert(
                seat["SeatId"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .ok_or(BAD)?,
            ) {
                return Err(BAD);
            }
            if seat["Status"].as_str().ok_or(BAD)? != "NORMAL" {
                continue;
            }
            let active = |v: &Value, start: &str, end: &str| -> Result<bool> {
                let a = timestamp(&v[start]).ok_or(BAD)?;
                let b = timestamp(&v[end]).ok_or(BAD)?;
                if a <= 0 || a >= b {
                    return Err(BAD);
                }
                Ok((a..b).contains(&r.sampled_at))
            };
            if !active(seat, "StartTime", "EndTime")? {
                continue;
            }
            let mut credits = items(&seat["EquityList"])?
                .iter()
                .filter(|e| e["EquityType"] == "CREDITS");
            let e = credits.next().ok_or(BAD)?;
            if credits.next().is_some() || !active(e, "CycleStartTime", "CycleEndTime")? {
                return Err(BAD);
            }
            let t = num(&e["CycleTotalValue"]).ok_or(BAD)?;
            let l = num(&e["CycleSurplusValue"]).ok_or(BAD)?;
            if !(0.0..=t).contains(&l) {
                return Err(BAD);
            }
            ends.insert(timestamp(&e["CycleEndTime"]).ok_or(BAD)?);
            total += t;
            left += l;
        }
    }
    if seen.len() as u64 != count {
        return Err(BAD);
    }
    let reset = if ends.len() == 1 {
        Value::from(*ends.first().ok_or(BAD)?)
    } else {
        Value::Null
    };
    r.add_plan("Team", ratio(total - left, total), &reset)
}
