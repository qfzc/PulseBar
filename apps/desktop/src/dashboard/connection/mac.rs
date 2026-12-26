//! macOS profile selection and explicitly requested official sign-in.
use super::*;
use std::{
    path::{Path, PathBuf},
    process::Stdio,
};
use tokio::process::Command;
type Outcome = std::result::Result<String, &'static str>;
const UNTRUSTED: &str = "Cannot verify Claude Code. Choose a signed-in folder or use Terminal.";
const FAILED: &str = "Sign-in cancelled or failed. Your current source is unchanged.";
const TIMEOUT: &str = "Sign-in timed out. The previous source is still active.";

pub(super) fn browse(id: window::Id, g: u64, start: String) -> Task<Msg> {
    window::run_with_handle(id, move |h| {
        use objc2::{class, msg_send, runtime::AnyObject};
        use objc2_foundation::NSString;
        let (tx, rx) = tokio::sync::oneshot::channel();
        // AppKit copies the completion block. The sheet owns the panel until it closes.
        if let raw_window_handle::RawWindowHandle::AppKit(v) = h.as_raw() {
            unsafe {
                let view = v.ns_view.as_ptr() as *mut AnyObject;
                let w: *mut AnyObject = msg_send![view, window];
                let panel: *mut AnyObject = msg_send![class!(NSOpenPanel), openPanel];
                let _: () = msg_send![panel,setCanChooseDirectories:true];
                let _: () = msg_send![panel,setCanChooseFiles:false];
                let _: () = msg_send![panel,setCanCreateDirectories:false];
                let _: () = msg_send![panel,setShowsHiddenFiles:true];
                let _: () = msg_send![panel,setAllowsMultipleSelection:false];
                let _: () = msg_send![panel,setPrompt:&*NSString::from_str(pulsebar_core::i18n::tr("Choose profile"))];
                if Path::new(&start).is_absolute() {
                    let url:*mut AnyObject=msg_send![class!(NSURL),fileURLWithPath:&*NSString::from_str(&start),isDirectory:true];
                    let _:()=msg_send![panel,setDirectoryURL:url];
                }
                let tx = std::cell::RefCell::new(Some(tx));
                let done = block2::RcBlock::new(move |code: isize| {
                    let mut path = None;
                    if code == 1 {
                        let url: *mut AnyObject = msg_send![panel, URL];
                        if !url.is_null() {
                            let s: *mut NSString = msg_send![url, path];
                            if !s.is_null() {
                                path = Some((*s).to_string());
                            }
                        }
                    }
                    let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
                    let active: bool = msg_send![app, isActive];
                    if let Some(tx) = tx.borrow_mut().take() {
                        let _ = tx.send((path, active));
                    }
                });
                let _: () = msg_send![panel,beginSheetModalForWindow:w, completionHandler:&*done];
            }
        }
        rx
    })
    .then(move |rx| {
        Task::perform(
            async move { rx.await.unwrap_or_default() },
            move |(path, active)| Msg::Connection(Event::Picked(g, path, active)),
        )
    })
}

pub(super) fn settle(id: window::Id, g: u64, active: bool) -> Task<Msg> {
    let check = Task::perform(
        async { tokio::time::sleep(Duration::from_millis(360)).await },
        |_| (),
    )
    .then(move |_| {
        window::run_with_handle(id, move |h| {
            use objc2::{msg_send, runtime::AnyObject};
            let key = if let raw_window_handle::RawWindowHandle::AppKit(v) = h.as_raw() {
                unsafe {
                    let view = v.ns_view.as_ptr() as *mut AnyObject;
                    let w: *mut AnyObject = msg_send![view, window];
                    msg_send![w, isKeyWindow]
                }
            } else {
                false
            };
            Msg::Connection(Event::Settled(g, id, key))
        })
    });
    if active {
        Task::batch([window::gain_focus(id), check])
    } else {
        check
    }
}
fn clean(path: &Path) -> Command {
    let mut cmd = Command::new(path);
    cmd.env_clear()
        .env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin")
        .env("CLAUDE_CODE_SAFE_MODE", "1")
        .env("DISABLE_AUTOUPDATER", "1")
        .env("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::null())
        .kill_on_drop(true);
    for key in [
        "HTTPS_PROXY",
        "HTTP_PROXY",
        "NO_PROXY",
        "https_proxy",
        "http_proxy",
        "no_proxy",
        "LANG",
        "TMPDIR",
    ] {
        if let Some(v) = std::env::var_os(key) {
            cmd.env(key, v);
        }
    }
    cmd
}
async fn official(home: &Path) -> std::result::Result<PathBuf, &'static str> {
    let binary = home
        .join(".local/bin/claude")
        .canonicalize()
        .map_err(|_| UNTRUSTED)?;
    let signature = r#"anchor apple generic and certificate leaf[subject.OU] = "Q6L2SF6YDW" and identifier "com.anthropic.claude-code""#;
    let ok = clean(Path::new("/usr/bin/codesign"))
        .args(["--verify", "--strict", "-R", signature])
        .arg(&binary)
        .status()
        .await
        .map_err(|_| UNTRUSTED)?;
    if !ok.success() {
        return Err(UNTRUSTED);
    }
    Ok(binary)
}
async fn launch(binary: &Path, home: &Path, dir: &Path, limit: Duration) -> Outcome {
    let make = || {
        let mut cmd = clean(binary);
        cmd.env("HOME", home)
            .env("CLAUDE_CONFIG_DIR", dir)
            .current_dir(dir);
        cmd
    };
    let version = make()
        .arg("--version")
        .stdout(Stdio::piped())
        .output()
        .await
        .map_err(|_| UNTRUSTED)?;
    if !version.status.success()
        || version.stdout.split(u8::is_ascii_whitespace).next() != Some(b"2.1.358".as_slice())
    {
        return Err(UNTRUSTED);
    }
    let status = tokio::time::timeout(limit, make().args(["auth", "login"]).status())
        .await
        .map_err(|_| TIMEOUT)?
        .map_err(|_| FAILED)?;
    if !status.success() {
        return Err(FAILED);
    }
    dir.to_str().map(String::from).ok_or(FAILED)
}
pub(super) async fn login(stop: tokio::sync::oneshot::Receiver<()>) -> Outcome {
    let work = async {
        let home = dirs::home_dir().ok_or(UNTRUSTED)?;
        let binary = official(&home).await?;
        // Never reuse an earlier profile or delete CLI-owned state after cancellation.
        let dir = tempfile::Builder::new()
            .prefix(".pulsebar-claude-")
            .permissions(std::os::unix::fs::PermissionsExt::from_mode(0o700))
            .tempdir_in(&home)
            .map_err(|_| FAILED)?
            .keep();
        let path = launch(&binary, &home, &dir, Duration::from_secs(180)).await?;
        // Some successful CLI builds store the entire login in the Keychain.
        // Supply the empty profile marker only in this freshly allocated directory.
        if !dir.join(".claude.json").exists() && !dir.join("settings.json").exists() {
            use std::io::Write;
            std::fs::File::create_new(dir.join("settings.json"))
                .and_then(|mut f| f.write_all(b"{}"))
                .map_err(|_| FAILED)?;
        }
        Ok(path)
    };
    tokio::select! {
       biased;
       _=stop=>Err(FAILED),
       result=tokio::time::timeout(Duration::from_secs(190),work)=>result.unwrap_or(Err(TIMEOUT))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::PermissionsExt};

    #[tokio::test]
    async fn login_only_runs_fixed_subcommand_in_private_directory() {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join("profile");
        fs::create_dir(&dir).unwrap();
        let file = root.path().join(".local/bin/claude");
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        let script = |body: &str| {
            fs::write(
                &file,
                format!(
                    r#"#!/bin/sh
set -eu
if test "$1" = --version; then echo 2.1.358; exit; fi
test "$#" = 2 && test "$1" = auth && test "$2" = login || exit 8
test "$CLAUDE_CONFIG_DIR" = "$HOME/profile"
test -z "${{ANTHROPIC_AUTH_TOKEN:-}}${{CLAUDE_CODE_OAUTH_TOKEN:-}}${{ANTHROPIC_API_KEY:-}}"
test "$CLAUDE_CODE_SAFE_MODE" = 1
echo private-output
{body}
"#
                ),
            )
            .unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o700)).unwrap();
        };
        script("touch ran");
        assert_eq!(official(root.path()).await, Err(UNTRUSTED));
        assert!(!dir.join("ran").exists());
        assert_eq!(
            launch(&file, root.path(), &dir, Duration::from_secs(2))
                .await
                .unwrap(),
            dir.to_str().unwrap()
        );
        assert!(dir.join("ran").is_file());
        script("exit 1");
        assert_eq!(
            launch(&file, root.path(), &dir, Duration::from_secs(2)).await,
            Err(FAILED)
        );
        script("exec /bin/sleep 8");
        assert_eq!(
            launch(&file, root.path(), &dir, Duration::from_millis(50)).await,
            Err(TIMEOUT)
        );
    }
}
