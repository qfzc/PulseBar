//! Experimental Claude Code stream protocol. Only used on the verified build.
//! A lone control frame (no prompt, no initialize, no user turn).
use super::*;
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::Command,
};
const UNKNOWN: &str = "control_unsupported";
const FAILED: &str = "control_unavailable";
const REQUEST:&[u8]=b"{\"type\":\"control_request\",\"request_id\":\"pb\",\"request\":{\"subtype\":\"get_usage\",\"skip_behaviors\":true}}\n";

fn parse(v: &Value, at: i64) -> Result<Reading> {
    let r = &v["response"];
    if r["subtype"] == "error" {
        let e = r["error"].to_string().to_ascii_lowercase();
        return Err(
            if e.contains("429") || e.contains("rate limit") || e.contains("too many requests") {
                "control_rate_limited"
            } else if [
                "401",
                "403",
                "unauthorized",
                "not logged in",
                "not authenticated",
            ]
            .iter()
            .any(|s| e.contains(s))
            {
                "control_unauthorized"
            } else if e.contains("unsupported")
                || e.contains("unknown")
                || e.contains("unrecognized")
            {
                UNKNOWN
            } else {
                FAILED
            },
        );
    }
    if r["subtype"] != "success" {
        return Err(UNKNOWN);
    }
    let d = &r["response"];
    if d["rate_limits_available"] == false {
        return Err("control_not_available");
    }
    let limits = d.get("rate_limits").ok_or(UNKNOWN)?;
    if limits.is_null() {
        return Err("control_empty");
    }
    if !limits.is_object() {
        return Err(UNKNOWN);
    }
    let slot = |key: &str, minutes| {
        let row = &limits[key];
        let reset = &row["resets_at"];
        let ts = if reset.is_null() {
            None
        } else if let Some(n) = reset.as_i64() {
            Some(n)
        } else {
            Some(
                chrono::DateTime::parse_from_rfc3339(reset.as_str()?)
                    .ok()?
                    .timestamp(),
            )
        };
        Window::new(row["utilization"].as_f64()?, ts, Some(minutes), at)
    };
    let mut reading = Reading::at("claude-control", at);
    use std::hash::{BuildHasher, RandomState};
    static HASH: std::sync::LazyLock<RandomState> = std::sync::LazyLock::new(RandomState::new);
    let ids = [
        "account_id",
        "accountId",
        "account_uuid",
        "organization_id",
        "organization_uuid",
        "user_id",
    ]
    .map(|k| d.get(k));
    if ids.iter().any(Option::is_some) {
        reading.principal = Some(HASH.hash_one(ids));
    }
    reading.five_hour = slot("five_hour", 300);
    reading.seven_day = slot("seven_day", 10080);
    reading.plan = d["subscription_type"].as_str().and_then(tag);
    reading.finish().map_err(|_| "control_empty")
}

// Safe mode alone still invokes apiKeyHelper. Keep the CLI's actual settings
// and endpoint, but forbid launching helpers, reading transcripts and writing
// home/config data. Never retry outside this sandbox on failure.
pub(super) fn restricted(cmd: Command) -> Result<Command> {
    let c = cmd.as_std();
    let bad = "control_sandbox";
    let literal = |path: &std::path::Path| {
        let s = path.to_str().ok_or(bad)?;
        if !path.is_absolute() || s.contains(['"', '\\']) || s.chars().any(char::is_control) {
            return Err(bad);
        }
        Ok(s.to_owned())
    };
    let binary = literal(&std::fs::canonicalize(c.get_program()).map_err(|_| bad)?)?;
    let home = dirs::home_dir()
        .ok_or(bad)?
        .canonicalize()
        .map_err(|_| bad)?;
    let cfg = c
        .get_envs()
        .find_map(|(k, v)| {
            (k == "CLAUDE_CONFIG_DIR")
                .then_some(v)
                .flatten()
                .map(std::path::PathBuf::from)
        })
        .or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(Into::into))
        .unwrap_or_else(|| home.join(".claude"));
    if !cfg.is_absolute() {
        return Err(bad);
    }
    let cfg = literal(&cfg.canonicalize().map_err(|_| bad)?)?;
    let home = literal(&home)?;
    let policy = format!(
        r#"(version 1)(allow default)(deny process-fork)(deny process-exec (require-not (literal "{binary}")))(deny file-read* (subpath "{cfg}/projects") (subpath "{cfg}/transcripts") (literal "{cfg}/history.jsonl"))(deny file-write* (subpath "{home}") (subpath "{cfg}"))"#
    );
    let mut child = Command::new("/usr/bin/sandbox-exec");
    child
        .args(["-p", &policy, &binary])
        .current_dir(c.get_current_dir().ok_or(bad)?)
        .kill_on_drop(true)
        .process_group(0)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .stdin(Stdio::piped());
    for (k, v) in c.get_envs() {
        if let Some(v) = v {
            child.env(k, v);
        } else {
            child.env_remove(k);
        }
    }
    Ok(child)
}
pub(super) async fn query(cmd: Command) -> Result<Reading> {
    let mut cmd = restricted(cmd)?;
    cmd.args([
        "--safe-mode",
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--tools",
        "",
        "--setting-sources",
        "user",
    ])
    .env("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1");
    let mut guard = cli::Guard(cmd.spawn().map_err(|_| "control_sandbox")?);
    let mut input = guard.0.stdin.take().ok_or(FAILED)?;
    input.write_all(REQUEST).await.map_err(|_| FAILED)?;
    let mut lines = BufReader::new(guard.0.stdout.take().ok_or(FAILED)?.take(512 * 1024)).lines();
    while let Some(line) = lines.next_line().await.map_err(|_| FAILED)? {
        let msg: Value = serde_json::from_str(&line).map_err(|_| UNKNOWN)?;
        match msg["type"].as_str() {
            Some("system") => continue,
            Some("control_response") if msg["response"]["request_id"] == "pb" => {
                return parse(&msg, now());
            }
            _ => return Err(UNKNOWN),
        }
    }
    Err(FAILED)
}
#[test]
fn control_contract() {
    use serde_json::json;
    let test = |d: Value| {
        parse(
            &json!({"response":{"subtype":"success","response":d}}),
            1704067200,
        )
    };
    let r=test(json!({"rate_limits":{"five_hour":{"utilization":0,"resets_at":"2024-01-01T03:00:00Z"},"seven_day":{"utilization":99.5,"resets_at":1704100000}}})).unwrap();
    assert_eq!(r.five_hour.unwrap().remaining_percent, 100.);
    assert_eq!(r.seven_day.unwrap().remaining_percent, 0.5);
    assert!(test(json!({"rate_limits":{"five_hour":{"utilization":23,"resets_at":1},"seven_day":{"utilization":20}}})).unwrap().five_hour.is_none());
    assert_eq!(
        test(json!({"session":{"cost":42},"rate_limits":null})),
        Err("control_empty")
    );
    assert_eq!(
        test(json!({"rate_limits_available":false,"rate_limits":null})),
        Err("control_not_available")
    );
    assert_eq!(
        test(json!({"rate_limits":{"five_hour":{"utilization":101}}})),
        Err("control_empty")
    );
    assert_eq!(test(json!({"tokens":35})), Err(UNKNOWN));
    for (msg, e) in [
        ("429", "control_rate_limited"),
        ("401", "control_unauthorized"),
        ("unknown request", UNKNOWN),
        ("503", FAILED),
    ] {
        assert_eq!(
            parse(&json!({"response":{"subtype":"error","error":msg}}), 0),
            Err(e)
        );
    }
}

#[test]
fn principal_change_is_detected_without_exporting_identity() {
    let make = |account: &str| {
        parse(&serde_json::json!({"response":{"subtype":"success","response":{"account_id":account,"rate_limits":{"seven_day":{"utilization":4}}}}}),10).unwrap()
    };
    let a = make("synthetic-a");
    let b = make("synthetic-b");
    assert_ne!(a, b);
    assert_eq!(a, make("synthetic-a"));
    assert_eq!(
        serde_json::to_value(a).unwrap(),
        serde_json::to_value(b).unwrap()
    );
}
