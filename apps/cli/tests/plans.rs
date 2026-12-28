#![cfg(unix)]
use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};
fn fixture(d: &Path, body: &str) {
    let bin = d.join("bl");
    fs::write(
        &bin,
        format!("#!/bin/sh\nset -eu\necho start >> \"$HOME/calls\"\n{body}\n"),
    )
    .unwrap();
    fs::set_permissions(bin, fs::Permissions::from_mode(0o700)).unwrap();
}
fn status(d: &Path, disabled: &str, json: bool) -> String {
    fs::write(d.join("config.toml"),format!(r#"disabled=["sys-core","gpu-local","codex-subscription","claude-subscription","antigravity-subscription",{disabled}]
[appearance]
language="en"
[[sources]]
name="personal"
kind="bl-token"
url="https://bailian.console.aliyun.com"
[[sources]]
name="coding"
kind="bl-coding"
url="https://bailian.console.aliyun.com"
"#)).unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pulsebar"));
    cmd.env_clear()
        .env("PULSEBAR_HOME", d)
        .env("HOME", d)
        .env("PATH", d)
        .env("BAILIAN_API_KEY", "PRIVATE_FIXTURE")
        .arg("status");
    if json {
        cmd.arg("--json");
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    let body = String::from_utf8(out.stdout).unwrap();
    assert!(!body.contains("PRIVATE_FIXTURE"));
    body
}
#[test]
fn simultaneous_accounts_cli_and_disabled() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    fixture(
        d,
        r#"test -z "${BAILIAN_API_KEY:-}"
test "$NO_UPDATE_NOTIFIER" = 1
case "$*" in
 "usage token-plan --output json --console-site domestic") echo '{"hasQuotaData":true,"per1MonthPercentage":0.25}';;
 "usage coding-plan --output json --console-site domestic") echo '{"perWeek":{"percentage":1}}';;
 *) exit 1;;
esac"#,
    );
    assert_eq!(
        status(d, r#""plan/personal","plan/coding""#, true).trim(),
        "[]"
    );
    assert!(!d.join("calls").exists());
    let data: Value = serde_json::from_str(&status(d, "", true)).unwrap();
    assert_eq!(
        data[0]["subscription"]["seven_day"]["remaining_percent"],
        0.
    );
    assert_eq!(
        data[1]["subscription"]["additional"]["1mo"]["remaining_percent"],
        75.
    );
    let table = status(d, "", false);
    assert!(table.contains("75.00%") && table.contains("100.00%"));
    assert_eq!(
        fs::read_to_string(d.join("calls")).unwrap().lines().count(),
        4
    );
}
#[test]
fn no_stderr_leaks_and_deadline_kills_subprocess() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    for (body, code) in [
        ("echo PRIVATE_FIXTURE login >&2; exit 2", "cli_auth"),
        ("echo PRIVATE_FIXTURE 429 >&2; exit 1", "rate_limited"),
        ("echo PRIVATE_FIXTURE", "invalid_quota"),
        ("echo $$ > $HOME/pid; exec /bin/sleep 60", "timeout"),
    ] {
        fixture(d, body);
        let data: Value = serde_json::from_str(&status(d, r#""plan/coding""#, true)).unwrap();
        assert_eq!(data[0]["subscription"]["error"], code);
    }
    let pid = fs::read_to_string(d.join("pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(150));
    assert_eq!(unsafe { libc::kill(pid, 0) }, -1);
}
#[test]
fn named_profiles_are_isolated_and_duplicates_are_not_called() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fixture(
        d,
        r#"echo "$*" >> "$HOME/argv"
echo '{"hasQuotaData":true,"per5HourPercentage":0.1}'"#,
    );
    fs::copy(d.join("bl"), d.join("arkcli")).unwrap();
    let mut cfg = String::from(
        "disabled=['sys-core','gpu-local','codex-subscription','claude-subscription','antigravity-subscription']\n",
    );
    for (name, kind, profile) in [
        ("A", "bl-token", "work"),
        ("B", "bl-token", "personal"),
        ("C", "bl-token", "work"),
        ("D", "ark-agent", "test"),
    ] {
        cfg += &format!(
            "[[sources]]\nname='{name}'\nkind='{kind}'\nplan_profile='{profile}'\nurl='{}'\n",
            pulsebar_core::plan_url(kind).unwrap()
        );
    }
    fs::write(d.join("config.toml"), cfg).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_pulsebar"))
        .env_clear()
        .env("PULSEBAR_HOME", d)
        .env("HOME", d)
        .env("PATH", d)
        .args(["status", "--json"])
        .output()
        .unwrap();
    let data: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(data[2]["subscription"]["error"], "duplicate_cli");
    let calls = fs::read_to_string(d.join("argv")).unwrap();
    assert_eq!(calls.lines().count(), 3);
    for flag in ["--config work", "--config personal", "--profile test"] {
        assert!(calls.contains(flag))
    }
}
