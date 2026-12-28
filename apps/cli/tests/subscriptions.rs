#![cfg(unix)]
use serde_json::Value;
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command};

fn stub(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\nset -eu\n{body}\n")).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
}
fn run(dir: &Path, disabled: &str, json: bool) -> String {
    localized(dir, disabled, json, "en")
}
fn localized(dir: &Path, disabled: &str, json: bool, language: &str) -> String {
    fs::write(
        dir.join("config.toml"),
        format!(
            r#"disabled=["sys-core","gpu-local","antigravity-subscription",{disabled}]
[appearance]
language="{language}""#
        ),
    )
    .unwrap();
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_pulsebar"));
    cmd.env_clear()
        .env("PULSEBAR_HOME", dir)
        .env("PATH", dir)
        .env("HOME", dir)
        .arg("status");
    if json {
        cmd.arg("--json");
    }
    let out = cmd.output().unwrap();
    assert!(out.status.success() && out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(!text.contains("SENSITIVE"));
    text
}
#[test]
fn readonly_protocol_and_independent_disable() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    stub(
        d,
        "codex",
        r#"
test "$1" = app-server
IFS= read -r line
case "$line" in *initialize*) ;; *) exit 1;; esac
echo '{"id":1,"result":{"private":"SENSITIVE"}}'
IFS= read -r line
case "$line" in *initialized*) ;; *) exit 1;; esac
IFS= read -r line
case "$line" in *account/rateLimits/read*) ;; *) exit 1;; esac
echo '{"method":"notice"}'
echo '{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":0,"windowDurationMins":10080,"resetsAt":2100000000},"secondary":{"usedPercent":21,"windowDurationMins":300}}}}'
"#,
    );
    stub(
        d,
        "claude",
        r#"
case "$1" in
 --version) echo '2.1.357 (Claude Code)';;
 auth) echo '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","subscriptionType":"pro","email":"SENSITIVE"}';;
 --safe-mode)
 test -t 0
 test "$CLAUDE_CODE_SKIP_PROMPT_HISTORY" = 1
 test "$3" = --tools && test -z "$4" && test "$5" = --strict-mcp-config
 test "$PWD" != "$HOME"
 printf 'Claude Code v2.1.357\n>\n'
 IFS= read -r line
 test "$line" = /usage
 printf 'Current session\n32%% used\nResets 3pm (UTC)\nCurrent week (all models)\n83%% left\n'
 sleep 3;;
 *) exit 1;;
esac
"#,
    );
    let rows: Value = serde_json::from_str(&run(d, "", true)).unwrap();
    assert!(rows[1].get("reset_forecast").is_none());
    assert_eq!(rows[0]["subscription"]["seven_day"]["used_percent"], 17.);
    assert_eq!(
        rows[0]["subscription"]["five_hour"]["remaining_percent"],
        68.
    );
    assert!(rows[0]["subscription"]["five_hour"]["resets_at"].is_number());
    assert_eq!(rows[1]["subscription"]["seven_day"]["used_percent"], 0.);
    assert_eq!(
        rows[1]["subscription"]["five_hour"]["remaining_percent"],
        79.
    );
    let table = run(d, "\"claude-subscription\"", false);
    assert!(
        table.contains("21.00% used, 79.00% remaining")
            && table.contains("2100000000")
            && !table.contains("Claude")
    );
    let table = localized(d, r#""claude-subscription""#, false, "zh-CN");
    assert!(
        table.contains("已用 21.00%，剩余 79.00%")
            && table.contains("5 小时")
            && table.contains("每周"),
        "{table}"
    );
    let data: Value =
        serde_json::from_str(&localized(d, r#""claude-subscription""#, true, "zh-CN")).unwrap();
    assert_eq!(
        data[0]["subscription"]["five_hour"]["remaining_percent"],
        79.
    );
    assert_eq!(data[0]["id"], "codex-subscription");
}
#[test]
fn errors_redacted_and_legacy_files_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    stub(
        d,
        "codex",
        r#"IFS= read -r request
case "$request" in *initialize*) ;; *) exit 1;; esac
echo '{"id":1,"error":{"code":429,"message":"SENSITIVE"}}'"#,
    );
    stub(d, "claude", "echo 1.0.0");
    let trap = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    trap.set_nonblocking(true).unwrap();
    let port = trap.local_addr().unwrap().port().to_string();
    let binding = serde_json::json!({"target":port,"account":"synthetic"}).to_string();
    for provider in ["claude", "codex"] {
        fs::write(d.join(format!("token-monitor-{provider}.json")), &binding).unwrap();
    }
    let rejected = Command::new(env!("CARGO_BIN_EXE_pulsebar"))
        .env_clear()
        .env("PATH", d)
        .env("HOME", d)
        .env("PULSEBAR_HOME", d)
        .args(["token-monitor", "claude", "off"])
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    fs::write(
        d.join("claude-statusline.json"),
        r#"{"rate_limits":{"five_hour":{"used_percentage":0,"resets_at":2100000000}}}"#,
    )
    .unwrap();
    let rows: Value = serde_json::from_str(&run(d, "", true)).unwrap();
    assert_eq!(
        trap.accept().unwrap_err().kind(),
        std::io::ErrorKind::WouldBlock
    );
    assert_eq!(
        fs::read_to_string(d.join("token-monitor-claude.json")).unwrap(),
        binding
    );
    assert_eq!(rows[0]["subscription"]["error"], "unsupported_version");
    assert_eq!(rows[1]["subscription"]["error"], "rate_limited");
    assert_eq!(rows[1]["subscription"]["available"], false);
    assert_eq!(
        run(d, "\"codex-subscription\",\"claude-subscription\"", true).trim(),
        "[]"
    );
}

#[test]
fn never_accept_trust_or_reuse_old_snapshot() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    stub(
        d,
        "claude",
        r#"
case "$1" in
 --version) echo '2.1.357';;
 auth) echo '{"loggedIn":true,"authMethod":"claude.ai","apiProvider":"firstParty","subscriptionType":"pro"}';;
 --safe-mode)
 printf 'Claude Code v2.1.357\nDo you trust this folder?\n>\n'
 if read -r line; then touch "$HOME/accepted"; fi;;
esac
"#,
    );
    let path = d.join("claude-statusline.json");
    fs::write(
        &path,
        r#"{"rate_limits":{"five_hour":{"used_percentage":22}}}"#,
    )
    .unwrap();
    fs::File::open(&path)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000))
        .unwrap();
    let rows: Value = serde_json::from_str(&run(d, "\"codex-subscription\"", true)).unwrap();
    assert_eq!(rows[0]["subscription"]["error"], "trust_required");
    assert!(!d.join("accepted").exists());
}

#[test]
fn explicit_profile_only_reaches_claude_and_unrecognized_auth_never_sends_usage() {
    let home = tempfile::tempdir().unwrap();
    let d = home.path();
    let profile = d.join("profile");
    fs::create_dir(&profile).unwrap();
    fs::write(
        d.join("config.toml"),
        "disabled=['sys-core','gpu-local','antigravity-subscription']",
    )
    .unwrap();
    stub(
        d,
        "codex",
        r#"
test -z "${PULSEBAR_CLAUDE_CONFIG_DIR:-}" && test -z "${CLAUDE_CONFIG_DIR:-}" || exit 1
IFS= read -r request
case "$request" in *initialize*) ;; *) exit 1;; esac
echo '{"id":1,"error":{"code":429}}'
"#,
    );
    stub(
        d,
        "claude",
        r#"
test "$CLAUDE_CONFIG_DIR" = "$HOME/profile"
test -z "${ANTHROPIC_API_KEY:-}"
case "$1" in
 --version) echo 2.1.357;;
 auth) echo "$TEST_LOGIN";;
 --safe-mode)
 echo started >"$HOME/session"
 printf 'Claude Code v2.1.357\n>\n'
 IFS= read -r line
 test "$line" = /usage
 printf 'Current session\n32%% used\nResets 3pm (UTC)\nCurrent week (all models)\n83%% left\n'
 /bin/sleep 2;;
esac
"#,
    );
    for (auth, provider, logged_in, error) in [
        ("api_key", "firstParty", true, "api_billing"),
        ("claude.ai", "other", true, "alternate_provider"),
        ("oauth_token", "firstParty", true, "token_login"),
        ("unknown", "firstParty", true, "unsupported_auth"),
        ("claude.ai", "firstParty", false, "login_required"),
        ("claude.ai", "firstParty", true, ""),
    ] {
        let res = Command::new(env!("CARGO_BIN_EXE_pulsebar"))
            .env_clear()
            .env("PATH", d)
            .env("HOME", d)
            .env("PULSEBAR_HOME", d)
            .env("ANTHROPIC_API_KEY", "SENSITIVE")
            .env("PULSEBAR_CLAUDE_CONFIG_DIR", &profile)
            .env(
                "TEST_LOGIN",
                serde_json::json!({"authMethod":auth,"apiProvider":provider,"loggedIn":logged_in})
                    .to_string(),
            )
            .args(["status", "--json"])
            .output()
            .unwrap();
        assert!(res.status.success() && res.stderr.is_empty());
        let out = String::from_utf8(res.stdout).unwrap();
        assert!(!out.contains("SENSITIVE"));
        let rows: Value = serde_json::from_str(&out).unwrap();
        assert_eq!(rows[1]["subscription"]["error"], "rate_limited");
        let r = &rows[0]["subscription"];
        assert_eq!(d.join("session").exists(), error.is_empty());
        if error.is_empty() {
            assert_eq!(r["five_hour"]["remaining_percent"], 68.);
        } else {
            assert_eq!(r["error"], error);
        }
    }
}

#[test]
fn oauth_plan_still_requires_explicit_quota_and_direct_route() {
    for (mode, expected) in [
        ("weekly", ""),
        ("billing", "no_current_windows"),
        ("proxy", "alternate_provider"),
        ("timeout", "timeout"),
    ] {
        let home = tempfile::tempdir().unwrap();
        let d = home.path();
        fs::write(
            d.join("config.toml"),
            "disabled=['sys-core','gpu-local','antigravity-subscription','codex-subscription']",
        )
        .unwrap();
        stub(
            d,
            "claude",
            r#"
case "$1" in
 --version) echo '2.1.357';;
 auth) echo '{"loggedIn":true,"authMethod":"oauth_token","apiProvider":"firstParty","subscriptionType":"max"}';;
 --safe-mode)
 test "$CLAUDE_CODE_SAFE_MODE" = 1
 echo called > "$HOME/started"
 printf 'Claude Code v2.1.357\n>\n'
 IFS= read -r line
 test "$line" = /usage
 case "$MODE" in
 weekly) printf 'Current week (all models)\n82%% used\n';;
 billing) printf 'Current session cost\n80%% used\n';;
 esac
 exec /bin/sleep 12;;
 *) exit 2;;
esac
"#,
        );
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pulsebar"));
        cmd.env_clear()
            .env("PATH", d)
            .env("HOME", d)
            .env("PULSEBAR_HOME", d)
            .env("MODE", mode);
        if mode == "proxy" {
            cmd.env("ANTHROPIC_BASE_URL", "http://127.0.0.1:1");
        }
        let out = cmd.args(["status", "--json"]).output().unwrap();
        let rows: Value = serde_json::from_slice(&out.stdout).unwrap();
        let r = &rows[0]["subscription"];
        assert_eq!(d.join("started").exists(), mode != "proxy");
        if expected.is_empty() {
            assert_eq!(r["seven_day"]["remaining_percent"], 18.);
            assert!(r["five_hour"].is_null());
        } else {
            assert_eq!(r["error"], expected);
        }
    }
}

#[test]
fn agy_scoped_profiles_and_safe_errors() {
    let temp = tempfile::tempdir().unwrap();
    let d = temp.path();
    let b = d.join("second");
    fs::create_dir_all(b.join(".gemini/antigravity-cli")).unwrap();
    fs::write(
        d.join("config.toml"),
        "disabled=['sys-core','gpu-local','codex-subscription','claude-subscription']\n[appearance]\nlanguage='en'",
    )
    .unwrap();
    stub(
        d,
        "agy",
        r#"
case "$*" in
 --help) echo '  usage   Show account quota usage' >&2;;
 'usage --help') echo '--json';;
 'usage --json')
 case "$HOME" in */second) left=0.25;; *) left=1;; esac
 case "$MODE" in
  429|login|'API key') echo "SENSITIVE $MODE" >&2;exit 1;;
  switch) left=0;;
 esac
 echo '{"status":"SUCCESS","num_turns":0,"response":"SENSITIVE","command":{"data":{"groups":[{"name":"Gemini Models","buckets":[{"id":"g","window":"5h","remaining_fraction":'$left'},{"window":"weekly","remaining_fraction":0}]},{"name":"Claude and GPT models","buckets":[{"window":"5h","remaining_count":0,"total_count":12},{"window":"weekly","remaining_count":"8"}]}]}}}';;
 *) exit 5;;
esac"#,
    );
    let read = |mode: &str, json: bool| {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_pulsebar"));
        cmd.env_clear()
            .env("PATH", d)
            .env("HOME", d)
            .env("PULSEBAR_AGY_HOME_B", &b)
            .env("PULSEBAR_HOME", d)
            .env("MODE", mode)
            .arg("status");
        if json {
            cmd.arg("--json");
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success() && out.stderr.is_empty());
        let text = String::from_utf8(out.stdout).unwrap();
        assert!(!text.contains("SENSITIVE"));
        text
    };
    let rows = |mode| serde_json::from_str::<Value>(&read(mode, true)).unwrap();
    let r = rows("");
    for (i, left) in [100., 25.].into_iter().enumerate() {
        let w = &r[i]["subscription"]["additional"];
        assert_eq!(w.as_object().unwrap().len(), 4);
        assert_eq!(w["Gemini Models · 5h"]["remaining_percent"], left);
        assert_eq!(w["Claude and GPT models · 5h"]["used_percent"], 100.);
        assert_eq!(w["Claude and GPT models · 7d"]["remaining_count"], 8);
        assert!(w["Claude and GPT models · 7d"]["remaining_percent"].is_null());
    }
    assert_eq!(
        rows("switch")[0]["subscription"]["additional"]["Gemini Models · 5h"]["remaining_percent"],
        0.
    );
    assert!(read("", false).contains("8 remaining"));
    for (mode, error) in [
        ("429", "rate_limited"),
        ("login", "login_required"),
        ("API key", "api_billing"),
    ] {
        assert_eq!(rows(mode)[0]["subscription"]["error"], error);
    }
}

#[test]
fn agy_disabled_or_unsupported_never_invokes_usage() {
    let tmp = tempfile::tempdir().unwrap();
    let d = tmp.path();
    stub(
        d,
        "agy",
        r#"
echo "$*" >> "$HOME/calls"
case "$*" in
 --help) echo '  login   Sign in';;
 *) exit 1;;
esac"#,
    );
    let query = |disabled: &str| {
        fs::write(d.join("config.toml"),format!("disabled=['sys-core','gpu-local','codex-subscription','claude-subscription',{disabled}]")).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_pulsebar"))
            .env_clear()
            .env("PATH", d)
            .env("HOME", d)
            .env("PULSEBAR_HOME", d)
            .args(["status", "--json"])
            .output()
            .unwrap();
        assert!(out.status.success());
        serde_json::from_slice::<Value>(&out.stdout).unwrap()
    };
    assert_eq!(query("'antigravity-subscription'"), serde_json::json!([]));
    assert!(!d.join("calls").exists());
    assert_eq!(query("")[0]["subscription"]["error"], "unsupported_version");
    assert_eq!(fs::read_to_string(d.join("calls")).unwrap(), "--help\n");
}

#[test]
fn language_changes_only_human_output() {
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_pulsebar"))
            .env_clear()
            .env("PULSEBAR_HOME", d)
            .env("HOME", d)
            .env("PATH", d)
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap()
    };
    for (lang, help, empty) in [
        ("zh_CN.UTF-8", "用法", "没有启用的监控项目"),
        ("en", "Usage", "No active monitors"),
        ("xx", "Usage", "No active monitors"),
    ] {
        fs::write(d.join("config.toml"),format!("disabled=['sys-core','gpu-local','claude-subscription','codex-subscription','antigravity-subscription','antigravity-subscription-b']\n[appearance]\nlanguage='{lang}'")).unwrap();
        assert!(run(&["--help"]).contains(help));
        assert_eq!(run(&["status"]).trim(), empty);
        assert_eq!(run(&["status", "--json"]).trim(), "[]");
    }
}

#[test]
fn core_titles_are_localized_only_in_the_human_table() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    fs::write(d.join("config.toml"),"disabled=['gpu-local','codex-subscription','claude-subscription','antigravity-subscription','antigravity-subscription-b']\n[appearance]\nlanguage='zh-CN'").unwrap();
    let status = |args: &[&str]| {
        let result = Command::new(env!("CARGO_BIN_EXE_pulsebar"))
            .env_clear()
            .env("HOME", d)
            .env("PULSEBAR_HOME", d)
            .env("PATH", d)
            .arg("status")
            .args(args)
            .output()
            .unwrap();
        assert!(result.status.success());
        String::from_utf8(result.stdout).unwrap()
    };
    assert!(status(&[]).contains("核心 1"));
    let json = status(&["--json"]);
    assert!(json.contains("Core 1") && !json.contains("核心"));
}
#[test]
fn codex_week_only_primary_has_no_placeholder() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path();
    stub(
        dir,
        "codex",
        r#"
read -r line
echo '{"id":1,"result":{}}'
read -r line
read -r line
echo '{"id":2,"result":{"rateLimitsByLimitId":{"codex":{"planType":"pro","primary":{"windowDurationMins":10080,"usedPercent":100,"resetsAt":2100000000}}}}}'"#,
    );
    let off = r#""claude-subscription""#;
    let rows: Value = serde_json::from_str(&run(dir, off, true)).unwrap();
    assert_eq!(rows[0]["subscription"]["five_hour"], Value::Null);
    assert_eq!(
        rows[0]["subscription"]["seven_day"]["remaining_percent"],
        0.
    );
    for lang in ["zh-CN", "en"] {
        let text = localized(dir, off, false, lang);
        assert!(
            text.contains("2100000000") && !text.contains("5h") && !text.contains("5 小时"),
            "{text}"
        );
    }
}
