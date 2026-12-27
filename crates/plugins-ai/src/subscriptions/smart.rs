use super::*;
use std::{path::Path, sync::LazyLock, time::UNIX_EPOCH};
use tokio::sync::watch;

pub(super) static SLEEP: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::channel(false).0);

pub fn agy_sleep(asleep: bool) {
    SLEEP.send_if_modified(|old| {
        let changed = *old != asleep;
        *old = asleep;
        changed
    });
}

pub(super) const IDLE: i64 = 3600;
const ACTIVE: i64 = 600;

fn recent(root: &Path, clock: i64) -> bool {
    // These two metadata records can change on prompt entry or task creation.
    // usage itself touches logs, summaries and the conversations directory.
    ["history.jsonl", "brain"].iter().any(|name| {
        root.join(name)
            .symlink_metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .is_some_and(|t| (0..=ACTIVE).contains(&(clock - t.as_secs() as i64)))
    })
}

fn active(id: &str, clock: i64) -> bool {
    let home = if id == AGY_B {
        std::env::var_os("PULSEBAR_AGY_HOME_B").map(std::path::PathBuf::from)
    } else {
        dirs::home_dir()
    };
    home.is_some_and(|p| p.is_absolute() && recent(&p.join(".gemini/antigravity-cli"), clock))
}

#[derive(Default, Clone, Copy)]
pub(super) enum Trigger {
    #[default]
    Timer,
    Panel,
    Manual(Instant),
}

fn wait(r: &Reading, clock: i64, active: bool, trigger: Trigger, completed: Instant) -> Duration {
    let age = clock.saturating_sub(r.sampled_at);
    if age < 0
        || matches!(trigger, Trigger::Manual(t) if t >= completed)
        || matches!(trigger, Trigger::Panel) && age > 300
    {
        return Duration::ZERO;
    }
    let period = if active { ACTIVE } else { IDLE };
    let reset = r
        .windows()
        .filter_map(|(_, w)| w.resets_at)
        .min()
        .unwrap_or(i64::MAX);
    Duration::from_secs((period - age).min(reset.saturating_sub(clock)).max(0) as u64)
}

pub(super) fn delay(id: &str, r: &Reading, trigger: Trigger, completed: Instant) -> Duration {
    let clock = now();
    wait(r, clock, active(id, clock), trigger, completed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule_boundaries_and_transition() {
        let completed = Instant::now();
        let mut r = Reading::at("agy-usage", 100);
        let delay =
            |age: i64, active, trigger| wait(&r, 100 + age, active, trigger, completed).as_secs();
        assert_eq!(delay(0, false, Trigger::Timer), 3600);
        assert_eq!(delay(599, true, Trigger::Timer), 1);
        assert_eq!(delay(600, true, Trigger::Timer), 0);
        assert_eq!(delay(600, false, Trigger::Timer), 3000);
        assert_eq!(delay(3599, false, Trigger::Timer), 1);
        assert_eq!(delay(3600, false, Trigger::Timer), 0);
        assert_eq!(delay(300, false, Trigger::Panel), 3300);
        assert_eq!(delay(301, false, Trigger::Panel), 0);
        assert_eq!(delay(0, false, Trigger::Manual(completed)), 0);
        assert_ne!(
            delay(
                0,
                false,
                Trigger::Manual(completed - Duration::from_secs(1))
            ),
            0
        );
        for (id, t) in [("A", 500), ("B", 120)] {
            r.additional
                .insert(id.into(), Window::new(50., Some(t), None, 100).unwrap());
        }
        assert_eq!(
            wait(&r, 110, false, Trigger::Timer, completed).as_secs(),
            10
        );
        assert_eq!(
            wait(&r, 120, false, Trigger::Panel, completed),
            Duration::ZERO
        );
    }

    #[test]
    fn activity_excludes_cli_side_effects() {
        let a = tempfile::tempdir().unwrap();
        let b = tempfile::tempdir().unwrap();
        let clock = now();
        for path in [
            "cli.log",
            "conversation_summaries.db",
            "conversations",
            "daemon",
        ] {
            std::fs::write(a.path().join(path), "").unwrap();
        }
        assert!(!recent(a.path(), clock + 1));
        std::fs::create_dir(a.path().join("brain")).unwrap();
        assert!(recent(a.path(), clock + 1));
        assert!(!recent(b.path(), clock + 1));
        assert!(!recent(a.path(), clock + 602));
        std::fs::write(b.path().join("history.jsonl"), "").unwrap();
        assert!(recent(b.path(), clock + 1));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cli_job() {
        use std::{env, fs, os::unix::fs::PermissionsExt};
        use tokio::time::{sleep, timeout};
        // Keep PATH, HOME, power events and fixtures private to one child test process.
        if env::var_os("PB_SMART_FIXTURE").is_none() {
            let temp = tempfile::tempdir().unwrap();
            let home = temp.path();
            let exe = home.join("agy");
            fs::write(
                &exe,
                r#"#!/bin/sh
case "$*" in
 --help) echo 'usage Show quota';;
 'usage --help') echo '--json';;
 'usage --json')
   echo 1 >> "$HOME/calls"
   if [ -f "$HOME/hold" ]; then /bin/sleep 10; fi
   if [ -f "$HOME/limit" ]; then echo 429 >&2; exit 1; fi
   /bin/cat "$HOME/response";;
 *) exit 1;;
esac
"#,
            )
            .unwrap();
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o700)).unwrap();
            assert!(
                std::process::Command::new(env::current_exe().unwrap())
                    .args(["--exact", "subscriptions::smart::tests::cli_job"])
                    .env_clear()
                    .env("PB_SMART_FIXTURE", "1")
                    .env("PATH", home)
                    .env("HOME", home)
                    .env("PULSEBAR_AGY_HOME_B", home.join("B"))
                    .status()
                    .unwrap()
                    .success()
            );
            return;
        }
        let home = dirs::home_dir().unwrap();
        let b = home.join("B");
        fs::create_dir_all(b.join(".gemini/antigravity-cli")).unwrap();
        let calls = || {
            fs::read_to_string(home.join("calls"))
                .unwrap_or_default()
                .lines()
                .count()
        };
        let response = |reset: Option<i64>| {
            serde_json::json!({"status":"SUCCESS","num_turns":0,"command":{"data":{"groups":[
                {"name":"Test","buckets":[{"window":"5h","remaining_fraction":0.5,
                "reset_time":reset.map(|t|chrono::DateTime::from_timestamp(t,0).unwrap().to_rfc3339())}]}]}}}).to_string()
        };
        for root in [&home, &b] {
            fs::write(root.join("response"), response(None)).unwrap();
        }
        let mut providers = Providers::default();
        let mut plugins = providers.plugins(&Config::default());
        let mut second = plugins.remove(3);
        let first = plugins.remove(2);
        let cache = providers.0[2].clone();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let short = Duration::from_millis(100);
        let long = Duration::from_secs(5);
        agy_sleep(true);
        let job = start(first, tx);
        sleep(short).await;
        assert_eq!(calls(), 0);
        agy_sleep(false);
        let recv = async |rx: &mut tokio::sync::mpsc::UnboundedReceiver<Snapshot>| {
            reading(&timeout(long, rx.recv()).await.unwrap().unwrap()).unwrap()
        };
        assert_eq!(recv(&mut rx).await.display_lifetime(), 3600);
        assert!(reading(&second.snapshot().await).unwrap().available);
        assert!(b.join("calls").is_file());
        job.tx.send("panel".into()).await.unwrap();
        assert!(recv(&mut rx).await.available);
        assert_eq!(calls(), 1);
        cache.lock().await.last.as_mut().unwrap().1.sampled_at -= 301;
        for action in ["panel", "", "panel"] {
            job.tx.send(action.into()).await.unwrap();
        }
        assert!(recv(&mut rx).await.available);
        sleep(short).await;
        assert_eq!(calls(), 2);
        agy_sleep(true);
        cache.lock().await.last.as_mut().unwrap().1.sampled_at -= 7200;
        sleep(short).await;
        assert_eq!(calls(), 2);
        agy_sleep(false);
        agy_sleep(false);
        assert!(recv(&mut rx).await.available);
        assert_eq!(calls(), 3);
        // One actual timer reset. The fixture repeats the old timestamp forever.
        fs::write(home.join("response"), response(Some(now() + 2))).unwrap();
        job.tx.send(String::new()).await.unwrap();
        assert!(recv(&mut rx).await.available);
        assert_eq!(calls(), 4);
        assert_eq!(recv(&mut rx).await.error.as_deref(), Some("expired"));
        assert_eq!(recv(&mut rx).await.error.as_deref(), Some(EMPTY));
        job.tx.send("panel".into()).await.unwrap();
        assert_eq!(recv(&mut rx).await.error.as_deref(), Some(EMPTY));
        assert_eq!(calls(), 5);
        fs::write(home.join("limit"), "").unwrap();
        job.tx.send(String::new()).await.unwrap();
        assert_eq!(recv(&mut rx).await.error.as_deref(), Some("rate_limited"));
        job.tx.send(String::new()).await.unwrap();
        assert_eq!(recv(&mut rx).await.error.as_deref(), Some("rate_limited"));
        assert_eq!(calls(), 6);
        // A suspended or disabled job must drop the running process group too.
        fs::remove_file(home.join("limit")).unwrap();
        fs::write(home.join("response"), response(None)).unwrap();
        fs::write(home.join("hold"), "").unwrap();
        cache.lock().await.last = None;
        job.tx.send(String::new()).await.unwrap();
        let wait_calls = async |n| {
            timeout(long, async {
                while calls() < n {
                    sleep(Duration::from_millis(10)).await;
                }
            })
            .await
            .unwrap()
        };
        wait_calls(7).await;
        agy_sleep(true);
        timeout(long, async {
            drop(cache.lock().await);
        })
        .await
        .unwrap();
        assert!(rx.try_recv().is_err());
        fs::remove_file(home.join("hold")).unwrap();
        agy_sleep(false);
        assert!(recv(&mut rx).await.available);
        assert_eq!(calls(), 8);
        fs::write(home.join("hold"), "").unwrap();
        job.tx.send(String::new()).await.unwrap();
        wait_calls(9).await;
        drop(job);
        providers.plugins(&Config {
            disabled: vec![AGY.into()],
            ..Default::default()
        });
        assert!(!Arc::ptr_eq(&cache, &providers.0[2]));
        assert!(timeout(long, rx.recv()).await.unwrap().is_none());
        agy_sleep(true);
        agy_sleep(false);
        sleep(short).await;
        assert_eq!(calls(), 9);
    }
}
