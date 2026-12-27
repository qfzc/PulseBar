use super::*;
use std::{env, process::Stdio};
use tokio::{io::AsyncReadExt, process::Command};

impl Window {
    pub fn count_only(&self) -> bool {
        self.remaining_count.is_some() && self.total_count.is_none()
    }
    pub fn count_label(&self) -> Option<String> {
        self.remaining_count.map(|left| {
            self.total_count
                .map_or_else(|| left.to_string(), |n| format!("{left}/{n}"))
        })
    }
    pub(super) fn set_count(&mut self, left: u64, total: Option<u64>) {
        self.remaining_count = Some(left);
        self.total_count = total;
        // serde_json emits null when a count has no denominator.
        self.remaining_percent = total.map_or(f64::NAN, |n| 100. * left as f64 / n as f64);
        self.used_percent = 100. - self.remaining_percent;
    }
}
fn bucket(b: &Value, at: i64) -> Option<(String, Window)> {
    let raw = b["window"].as_str()?;
    let (label, minutes) = match raw {
        "weekly" => ("7d".into(), 10080),
        "daily" => ("1d".into(), 1440),
        _ => {
            let unit = raw.chars().last()?;
            let scale = match unit {
                'h' => 60,
                'm' => 1,
                'd' => 1440,
                _ => return None,
            };
            let n = raw.strip_suffix(unit)?.parse::<u32>().ok()?;
            if n == 0 {
                return None;
            }
            (format!("{n}{unit}"), i64::from(n) * scale)
        }
    };
    let reset = match &b["reset_time"] {
        Value::Null => None,
        x => Some(
            chrono::DateTime::parse_from_rfc3339(x.as_str()?)
                .ok()?
                .timestamp(),
        ),
    };
    let mut w = Window::new(0., reset, Some(minutes), at)?;
    let number = |v: &Value| {
        v.as_u64()
            .or_else(|| v.as_str()?.parse().ok())
            .filter(|x| *x < 1 << 53)
    };
    if !b["remaining_count"].is_null() {
        let left = number(&b["remaining_count"])?;
        let total = if b["total_count"].is_null() {
            None
        } else {
            Some(number(&b["total_count"]).filter(|n| *n > 0 && *n >= left)?)
        };
        w.set_count(left, total);
    } else {
        let f = b["remaining_fraction"]
            .as_f64()
            .filter(|x| (0.0..=1.).contains(x))?;
        w = Window::new(100. - 100. * f, reset, Some(minutes), at)?;
    }
    Some((label, w))
}
fn parse(v: &Value, at: i64) -> Result<Reading> {
    let mut r = Reading::at("agy-usage", at);
    let groups = v["command"]["data"]["groups"].as_array().ok_or(EMPTY)?;
    let mut seen = std::collections::HashSet::new();
    for group in groups {
        let Some(name) = group["name"].as_str().map(str::trim).filter(|s| {
            !s.is_empty()
                && s.len() <= 96
                && s.chars()
                    .all(|c| c.is_alphanumeric() || " /-_.+()&".contains(c))
        }) else {
            continue;
        };
        for b in group["buckets"].as_array().into_iter().flatten() {
            let Some((label, w)) = bucket(b, at) else {
                continue;
            };
            if let Some(id) = b["id"].as_str().filter(|id| !id.is_empty())
                && !seen.insert((id, label.clone()))
            {
                continue;
            }
            r.additional.entry(format!("{name} · {label}")).or_insert(w);
        }
    }
    r.available = !r.additional.is_empty();
    r.available.then_some(r).ok_or(EMPTY)
}
fn failure(raw: &[u8]) -> &'static str {
    let msg = String::from_utf8_lossy(raw).to_ascii_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|k| msg.contains(k));
    if has(&[
        "429",
        "rate limit",
        "too many requests",
        "resource_exhausted",
    ]) {
        "rate_limited"
    } else if has(&["api key", "api_key"]) {
        "api_billing"
    } else if has(&[
        "login",
        "sign in",
        "log in",
        "not authenticated",
        "unauthenticated",
        "401",
        "logged out",
        "not logged",
        "credentials expired",
        "token expired",
        "invalid_grant",
    ]) {
        "login_required"
    } else if has(&["unsupported", "unknown command", "not defined"]) {
        "unsupported_version"
    } else {
        "cli_failed"
    }
}
async fn run(c: &mut Command) -> Result<(bool, Vec<u8>, Vec<u8>)> {
    let mut child = cli::Guard(c.stderr(Stdio::piped()).spawn().map_err(|_| "cli_failed")?);
    let mut stdout = child.0.stdout.take().unwrap().take(512 * 1024);
    let mut stderr = child.0.stderr.take().unwrap().take(64 * 1024);
    let (mut out, mut err) = (vec![], vec![]);
    let (_, _, status) = tokio::try_join!(
        stdout.read_to_end(&mut out),
        stderr.read_to_end(&mut err),
        child.0.wait()
    )
    .map_err(|_| "cli_failed")?;
    Ok((status.success(), out, err))
}
fn command(cwd: &std::path::Path, id: &str) -> Result<Command> {
    let mut cmd = cli::command("agy", cwd)?;
    cmd.env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    if id == AGY_B {
        let home = env::var_os("PULSEBAR_AGY_HOME_B")
            .map(std::path::PathBuf::from)
            .ok_or("invalid_agy_home")?;
        if !home.is_absolute()
            || !home.join(".gemini/antigravity-cli").is_dir()
            || home.canonicalize().ok() == dirs::home_dir().and_then(|p| p.canonicalize().ok())
        {
            return Err("invalid_agy_home");
        }
        cmd.env("HOME", &home).env("USERPROFILE", &home);
        for k in [
            "ANTIGRAVITY_APP_DATA_DIR",
            "ANTIGRAVITY_GEMINI_DIR",
            "ANTIGRAVITY_CONFIG_REL_DIR",
            "GEMINI_HOME",
            "XDG_CONFIG_HOME",
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
        ] {
            cmd.env_remove(k);
        }
    }
    Ok(cmd)
}
#[derive(PartialEq)]
struct Binary {
    path: std::path::PathBuf,
    length: u64,
    modified: std::time::SystemTime,
    #[cfg(unix)]
    identity: (u64, u64, i64, i64),
}

fn binary(cmd: &Command) -> Result<Binary> {
    #[cfg(unix)]
    use std::os::unix::fs::MetadataExt;
    let path = std::path::Path::new(cmd.as_std().get_program());
    let meta = path.metadata().map_err(|_| "cli_missing")?;
    Ok(Binary {
        path: path.to_owned(),
        length: meta.len(),
        modified: meta.modified().map_err(|_| "cli_failed")?,
        #[cfg(unix)]
        identity: (meta.dev(), meta.ino(), meta.ctime(), meta.ctime_nsec()),
    })
}

async fn probe(mut cmd: Command, mut help: Command) -> Result<()> {
    // Never pass an unknown subcommand as a positional prompt on an older CLI.
    let (ok, out, err) = run(cmd.arg("--help")).await?;
    if !ok
        || ![out, err].iter().any(|v| {
            String::from_utf8_lossy(v)
                .lines()
                .any(|l| l.split_whitespace().next() == Some("usage"))
        })
    {
        return Err("unsupported_version");
    }
    let (ok, out, err) = run(help.args(["usage", "--help"])).await?;
    if !ok
        || ![out, err].iter().any(|v| {
            String::from_utf8_lossy(v)
                .split_whitespace()
                .any(|arg| arg == "--json")
        })
    {
        return Err("unsupported_version");
    }
    Ok(())
}

pub(super) async fn query(cwd: &std::path::Path, id: &str) -> Result<Reading> {
    // Only cache the capability check, never a login or quota. Keep A and B independent.
    static VERIFIED: [Mutex<Option<Binary>>; 2] = [const { Mutex::const_new(None) }; 2];
    let mut verified = VERIFIED[usize::from(id == AGY_B)].lock().await;
    checked_query(&mut verified, || command(cwd, id)).await
}

async fn checked_query(
    verified: &mut Option<Binary>,
    make: impl Fn() -> Result<Command>,
) -> Result<Reading> {
    let mut usage = make()?;
    let current = binary(&usage)?;
    if verified.as_ref() != Some(&current) {
        *verified = None;
        let root = make()?;
        let help = make()?;
        if binary(&root)? != current || binary(&help)? != current {
            return Err("cli_failed");
        }
        probe(root, help).await?;
        if binary(&usage)? != current {
            return Err("cli_failed");
        }
        // A script can forward to a different CLI without changing its own metadata.
        use std::io::Read;
        let mut magic = [0; 2];
        if std::fs::File::open(&current.path)
            .and_then(|mut f| f.read_exact(&mut magic))
            .is_ok()
            && &magic != b"#!"
        {
            *verified = Some(current);
        }
    }
    let (ok, mut out, err) = run(usage.args(["usage", "--json"])).await?;
    let mut fallback = "cli_failed";
    if ok
        && let Ok(v) = serde_json::from_slice::<Value>(&out)
        && v["status"] == "SUCCESS"
        && v["num_turns"] == 0
        && v["conversation_id"].as_str().is_none_or(str::is_empty)
    {
        if v["command"]["data"]["groups"].is_array() {
            return parse(&v, now());
        }
        fallback = EMPTY;
    }
    out.extend(err);
    let error = failure(&out);
    if error == "unsupported_version" {
        *verified = None;
    }
    Err(if error == "cli_failed" {
        fallback
    } else {
        error
    })
}

#[test]
fn independent_windows_without_inferred_balances() {
    use serde_json::json;
    let payload = json!({"command":{"data":{"groups":[{"name":"新组","buckets":[
        {"window":"weekly","remaining_fraction":1,"reset_time":"1970-01-01T08:00:01+08:00"},
        {"window":"5h"},{"window":"1h","remaining_fraction":1.1},
        {"window":"3h","remaining_fraction":0,"reset_time":"1970-01-01T08:01:00+08:00","id":"shared"},
        {"window":"3h","remaining_fraction":1,"id":"shared"}
    ]}]}}});
    let r = parse(&payload, 2).unwrap();
    assert_eq!(r.additional.len(), 1);
    let w = &r.additional["新组 · 3h"];
    assert_eq!(
        (w.resets_at, w.window_minutes, w.remaining_percent),
        (Some(60), Some(180), 0.)
    );
    assert_eq!(parse(&json!({}), 2), Err(EMPTY));
}

#[cfg(unix)]
#[tokio::test]
async fn probes_once_until_binary_changes() {
    use std::{
        fs,
        os::unix::fs::{PermissionsExt, symlink},
    };
    let tmp = tempfile::tempdir().unwrap();
    let exe = tmp.path().join("agy");
    let calls = tmp.path().join("calls");
    symlink("/bin/sh", &exe).unwrap();
    let exe = &exe;
    let tmp = &tmp;
    let make = |error: &'static str| {
        move || {
            let mut cmd = Command::new(exe);
            cmd.current_dir(tmp.path())
                .stdout(Stdio::piped())
                .process_group(0)
                .env("ERROR", error)
                .args([
                    "-c",
                    r#"
echo "$*" >> calls
case "$*" in
  --help) echo 'usage  Show quota' ;;
  'usage --help') echo --json ;;
  'usage --json') echo "$ERROR" >&2; exit 1 ;;
esac"#,
                    "agy",
                ]);
            Ok(cmd)
        }
    };
    let mut verified = None;
    assert_eq!(
        checked_query(&mut verified, make("token expired")).await,
        Err("login_required")
    );
    assert_eq!(
        checked_query(&mut verified, make("429")).await,
        Err("rate_limited")
    );
    assert_eq!(
        fs::read_to_string(&calls).unwrap(),
        "--help\nusage --help\nusage --json\nusage --json\n"
    );
    fs::remove_file(exe).unwrap();
    fs::write(exe, "#!/bin/sh\necho login\n").unwrap();
    fs::set_permissions(exe, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
        checked_query(&mut verified, make("")).await,
        Err("unsupported_version")
    );
    assert!(verified.is_none());
}
