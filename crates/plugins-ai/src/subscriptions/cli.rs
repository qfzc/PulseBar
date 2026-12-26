use super::*;
use std::{env, io, path::Path, process::Stdio};
use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    process::{Child, Command},
};

const FAILED: &str = "cli_failed";
fn io_error(_: io::Error) -> &'static str {
    FAILED
}
pub(super) fn command(name: &str, cwd: &Path) -> Result<Command> {
    let mut paths: Vec<_> = env::split_paths(&env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .collect();
    if let Some(home) = dirs::home_dir() {
        paths.extend(
            [".local/bin", ".npm-global/bin", ".volta/bin", ".bun/bin"].map(|p| home.join(p)),
        );
    }
    #[cfg(unix)]
    paths.extend(
        ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin", "/bin"].map(std::path::PathBuf::from),
    );
    // Finder commonly puts Homebrew ahead of the native Claude install.
    // Keep explicit PATH wrappers, including isolated test executables, first.
    #[cfg(target_os = "macos")]
    if matches!(name, "claude" | "agy")
        && let Some(home) = dirs::home_dir()
    {
        let local = home.join(".local/bin");
        let pos = paths
            .iter()
            .position(|p| p == Path::new("/opt/homebrew/bin") || p == Path::new("/usr/local/bin"))
            .unwrap_or(paths.len());
        paths.insert(pos, local);
    }
    let binary = paths
        .iter()
        .map(|p| p.join(name).with_extension(env::consts::EXE_EXTENSION))
        .find(|p| p.is_file())
        .ok_or("cli_missing")?;
    let mut c = Command::new(binary);
    c.env_remove("PULSEBAR_CLAUDE_CONFIG_DIR")
        .current_dir(cwd)
        .env("PATH", env::join_paths(paths).map_err(|_| FAILED)?)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    #[cfg(unix)]
    c.process_group(0);
    #[cfg(windows)]
    c.creation_flags(0x08000000);
    Ok(c)
}
pub(super) struct Guard(pub Child);
impl Drop for Guard {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.0.id() {
            // Each invocation owns its process group, including any wrapper subprocess.
            unsafe {
                libc::kill(-(pid as i32), libc::SIGKILL);
            }
        }
        let _ = self.0.start_kill();
    }
}
pub(super) async fn query(id: &str) -> Result<Reading> {
    let mut workspace = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        workspace.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let tmp = workspace.prefix("pulsebar-").tempdir().map_err(io_error)?;
    if is_agy(id) {
        return super::agy::query(tmp.path(), id).await;
    }
    if id == CODEX {
        let mut c = command("codex", tmp.path())?;
        c.args(["app-server", "--listen", "stdio://"])
            .stdin(Stdio::piped());
        return rpc(Guard(c.spawn().map_err(io_error)?)).await;
    }
    tokio::time::timeout(Duration::from_secs(16), claude(tmp.path(), None))
        .await
        .map_err(|_| "timeout")?
}
async fn rpc(mut child: Guard) -> Result<Reading> {
    let mut input = child.0.stdin.take().ok_or(FAILED)?;
    let mut lines = BufReader::new(child.0.stdout.take().ok_or(FAILED)?.take(512 * 1024)).lines();
    let init = serde_json::json!({"id":1,"method":"initialize","params":{"clientInfo":{"name":"pulsebar","version":env!("CARGO_PKG_VERSION")}}});
    input
        .write_all(format!("{init}\n").as_bytes())
        .await
        .map_err(io_error)?;
    let mut expected = 1;
    while let Some(line) = lines.next_line().await.map_err(io_error)? {
        let Ok(v) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        if v["id"].as_i64() != Some(expected) || v.get("method").is_some() {
            continue;
        }
        if let Some(error) = v.get("error").filter(|x| !x.is_null()) {
            let msg = error["message"].as_str().unwrap_or_default().to_lowercase();
            return Err(
                if msg.contains("429") || msg.contains("too many requests") || error["code"] == 429
                {
                    "rate_limited"
                } else if msg.contains("401")
                    || msg.contains("login")
                    || msg.contains("not authenticated")
                {
                    "login_required"
                } else if msg.contains("api key") || msg.contains("chatgpt account") {
                    "no_subscription"
                } else {
                    "rpc_failed"
                },
            );
        }
        if !v["result"].is_object() {
            return Err("unsupported_response");
        }
        if expected == 2 {
            return codex(&v["result"], now());
        }
        input.write_all(b"{\"method\":\"initialized\"}\n{\"id\":2,\"method\":\"account/rateLimits/read\",\"params\":null}\n").await.map_err(io_error)?;
        expected = 2;
    }
    Err("unsupported_response")
}
#[cfg(unix)]
async fn claude(cwd: &Path, profile: Option<&Path>) -> Result<Reading> {
    let make = || -> Result<Command> {
        let mut cmd = command("claude", cwd)?;
        if let Some(value) = profile
            .map(|p| p.as_os_str().to_owned())
            .or_else(|| env::var_os("PULSEBAR_CLAUDE_CONFIG_DIR"))
        {
            let dir = std::path::PathBuf::from(value);
            if !dir.is_absolute() || !dir.is_dir() {
                return Err("invalid_profile");
            }
            cmd.env("CLAUDE_CONFIG_DIR", dir);
            for key in [
                "ANTHROPIC_API_KEY",
                "ANTHROPIC_AUTH_TOKEN",
                "ANTHROPIC_BASE_URL",
                "CLAUDE_CODE_OAUTH_TOKEN",
                "CLAUDE_CODE_USE_BEDROCK",
                "CLAUDE_CODE_USE_VERTEX",
                "CLAUDE_CODE_USE_FOUNDRY",
            ] {
                cmd.env_remove(key);
            }
        }
        cmd.env("CLAUDE_CODE_SAFE_MODE", "1")
            .env("DISABLE_AUTOUPDATER", "1")
            .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
            .env_remove("CLAUDECODE");
        Ok(cmd)
    };
    let capture = async |mut cmd: Command, args: &[&str]| -> Result<Vec<u8>> {
        let mut p = Guard(cmd.args(args).spawn().map_err(io_error)?);
        let mut buf = vec![];
        p.0.stdout
            .take()
            .ok_or(FAILED)?
            .take(16384)
            .read_to_end(&mut buf)
            .await
            .map_err(io_error)?;
        Ok(buf)
    };
    let version = capture(make()?, &["--version"]).await?;
    let parts = String::from_utf8_lossy(&version)
        .split_whitespace()
        .next()
        .unwrap_or("")
        .split('.')
        .map(str::parse::<u32>)
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| "unsupported_version")?;
    if !matches!(&parts[..],[2,1,n] if *n>=208) {
        return Err("unsupported_version");
    }
    #[cfg(target_os = "macos")]
    let empty = if parts == [2, 1, 358] {
        match control::query(make()?).await {
            // A null payload can still occur on a direct subscription.
            // Only retain the previous guarded interactive route in that case.
            Err("control_empty") => true,
            other => return other,
        }
    } else {
        false
    };
    let interactive = || {
        #[cfg(target_os = "macos")]
        if empty {
            return control::restricted(make()?);
        }
        make()
    };
    #[cfg(not(target_os = "macos"))]
    let empty = false;
    let unavailable = if empty {
        "control_empty"
    } else {
        "auth_unavailable"
    };
    let auth: Value =
        serde_json::from_slice(&capture(interactive()?, &["auth", "status", "--json"]).await?)
            .map_err(|_| unavailable)?;
    if !auth["loggedIn"].is_boolean() {
        return Err(unavailable);
    }
    if auth["loggedIn"] != true {
        return Err("login_required");
    }
    #[cfg(target_os = "macos")]
    if empty && (auth["authMethod"] != "claude.ai" || auth["apiProvider"] != "firstParty") {
        return Err("control_empty");
    }
    let plan = auth["subscriptionType"].as_str().and_then(tag);
    if auth["apiProvider"]
        .as_str()
        .is_some_and(|v| v != "firstParty")
    {
        return Err("alternate_provider");
    }
    if matches!(
        auth["authMethod"].as_str(),
        Some("api_key" | "apiKey" | "api-key" | "console" | "auth_token" | "authToken")
    ) {
        return Err("api_billing");
    }
    // 2.1.358 also reports oauth_token + firstParty for a proxy bearer token.
    let token = auth["authMethod"] == "oauth_token";
    let direct_plan = plan.as_deref().is_some_and(|p| {
        matches!(
            p.to_ascii_lowercase().as_str(),
            "pro" | "max" | "team" | "enterprise" | "ultra"
        )
    });
    // Only probe a token session with affirmative first-party plan evidence.
    // Never treat that evidence itself as a quota.
    if token && !direct_plan {
        return Err("token_login");
    }
    if (!token && auth["authMethod"] != "claude.ai") || auth["apiProvider"] != "firstParty" {
        return Err("unsupported_auth");
    }
    if profile.is_none()
        && env::var_os("PULSEBAR_CLAUDE_CONFIG_DIR").is_none()
        && [
            "ANTHROPIC_BASE_URL",
            "ANTHROPIC_AUTH_TOKEN",
            "ANTHROPIC_API_KEY",
            "CLAUDE_CODE_USE_BEDROCK",
            "CLAUDE_CODE_USE_VERTEX",
            "CLAUDE_CODE_USE_FOUNDRY",
        ]
        .iter()
        .any(|k| env::var_os(k).is_some_and(|v| !v.is_empty()))
    {
        return Err("alternate_provider");
    }
    drop(auth);
    let mut cmd = interactive()?;
    // An empty allow-list does not disable the built-in tools.
    cmd.args([
        "--safe-mode",
        "--ax-screen-reader",
        "--tools",
        "",
        "--strict-mcp-config",
        "--setting-sources",
        "user",
    ])
    .env("CLAUDE_CODE_SKIP_PROMPT_HISTORY", "1")
    .env("TERM", "xterm-256color")
    .env("TZ", "UTC");
    let mut r = tokio::time::timeout(Duration::from_secs(7), terminal::run(cmd))
        .await
        .map_err(|_| "timeout")??;
    r.plan = plan;
    Ok(r)
}
#[cfg(not(unix))]
async fn claude(_: &Path, _: Option<&Path>) -> Result<Reading> {
    Err("pty_unavailable")
}

#[cfg(all(test, unix))]
#[tokio::test]
async fn cancelled_rpc_reaps_silent_child() {
    let mut cmd = Command::new("/bin/sleep");
    cmd.arg("30")
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true);
    let child = Guard(cmd.spawn().unwrap());
    let pid = child.0.id().unwrap() as i32;
    assert!(
        tokio::time::timeout(Duration::from_millis(40), rpc(child))
            .await
            .is_err()
    );
    // Tokio may reap a dropped child asynchronously.
    for _ in 0..50 {
        if unsafe { libc::kill(pid, 0) } != 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("collector process survived cancellation")
}

pub(super) async fn profile(dir: &Path) -> Result<Reading> {
    let tmp = tempfile::tempdir().map_err(io_error)?;
    tokio::time::timeout(Duration::from_secs(16), claude(tmp.path(), Some(dir)))
        .await
        .map_err(|_| "timeout")?
}
