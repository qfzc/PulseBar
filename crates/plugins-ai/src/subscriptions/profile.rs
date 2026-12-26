//! Pin a trusted CLI profile by directory identity. Never read its contents.
use super::*;
use serde::Deserialize;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
const IO: &str = "profile_storage";
pub(super) const SOURCE: &str = "claude-profile";
fn path() -> PathBuf {
    root().join("claude-profile.json")
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Selection {
    directory: PathBuf,
    identity: String,
}

pub(super) async fn binding(id: &str) -> Result<Option<Selection>> {
    if id != CLAUDE {
        return Ok(None);
    }
    tokio::task::spawn_blocking(|| {
        let p = path();
        match p.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Ok(m) if m.is_file() && m.len() <= 8192 => {
                serde_json::from_slice(&fs::read(p).map_err(|_| IO)?)
                    .map(Some)
                    .map_err(|_| IO)
            }
            _ => Err(IO),
        }
    })
    .await
    .map_err(|_| IO)?
}
#[cfg(unix)]
fn identity(dir: &Path) -> Result<String> {
    use std::os::unix::fs::MetadataExt;
    let bad = "invalid_profile";
    let m = dir.symlink_metadata().map_err(|_| bad)?;
    if !dir.is_absolute()
        || !m.is_dir()
        || ![".claude.json", "settings.json"]
            .iter()
            .any(|f| dir.join(f).symlink_metadata().is_ok_and(|m| m.is_file()))
    {
        return Err(bad);
    }
    Ok(format!("profile:{}:{}", m.dev(), m.ino()))
}
#[cfg(not(unix))]
fn identity(_: &Path) -> Result<String> {
    Err("pty_unavailable")
}

const STALE: &str = "preview_changed";
const CONFLICT: &str = "profile_conflict";
#[derive(Clone, PartialEq)]
struct Revision {
    config: Option<Vec<u8>>,
    binding: Option<Vec<u8>>,
    markers: Vec<Option<(u64, std::time::SystemTime)>>,
}
fn snapshot(p: PathBuf) -> Result<Option<Vec<u8>>> {
    match p.symlink_metadata() {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Ok(m) if m.is_file() && m.len() <= 1024 * 1024 => fs::read(p).map(Some).map_err(|_| IO),
        _ => Err(IO),
    }
}
impl Selection {
    fn check(&self) -> Result<()> {
        if identity(&self.directory)? != self.identity {
            return Err("invalid_profile");
        }
        Ok(())
    }
    fn revision(&self) -> Result<Revision> {
        self.check()?;
        Ok(Revision {
            config: snapshot(root().join("config.toml"))?,
            binding: snapshot(path())?,
            markers: [".claude.json", "settings.json"]
                .iter()
                .map(|name| {
                    self.directory
                        .join(name)
                        .symlink_metadata()
                        .ok()
                        .and_then(|m| Some((m.len(), m.modified().ok()?)))
                })
                .collect(),
        })
    }
    async fn fresh(&self) -> Result<Reading> {
        self.check()?;
        let mut limits = LIMITS.lock().await;
        limits.retain(|_, until| *until > Instant::now());
        if limits.contains_key(&self.identity) {
            return Err("rate_limited");
        }
        drop(limits);
        let r = cli::profile(&self.directory).await;
        if matches!(r, Err("rate_limited" | "control_rate_limited")) {
            LIMITS.lock().await.insert(
                self.identity.clone(),
                Instant::now() + Duration::from_secs(300),
            );
            return Err("rate_limited");
        }
        self.check()?;
        r
    }
    pub(super) async fn query(&self) -> Result<Reading> {
        self.check()?;
        let cached = CONFIRMED.lock().unwrap().take();
        let mut r = match cached {
            Some((s, r)) if s == *self && current(&r, now()) => r,
            _ => self.fresh().await?,
        };
        r.source = SOURCE.into();
        Ok(r)
    }
}
static LIMITS: Mutex<std::collections::BTreeMap<String, Instant>> =
    Mutex::const_new(std::collections::BTreeMap::new());
// Only a successful commit can hand a revalidated reading to the next poll.
static CONFIRMED: std::sync::Mutex<Option<(Selection, Reading)>> = std::sync::Mutex::new(None);

#[derive(Clone)]
pub struct Preview {
    selection: Selection,
    revision: Revision,
    reading: Reading,
    until: Instant,
}
#[derive(Clone)]
pub struct Verified(Preview);
fn current(r: &Reading, at: i64) -> bool {
    r.available
        && (0..30).contains(&(at - r.sampled_at))
        && r.windows().all(|(_, w)| w.resets_at.is_none_or(|t| t > at))
}
pub async fn prepare(path: &str) -> Result<Preview> {
    let directory = PathBuf::from(path);
    let selection = Selection {
        identity: identity(&directory)?,
        directory,
    };
    let revision = selection.revision()?;
    let reading = selection.fresh().await?;
    let p = Preview {
        selection,
        revision,
        reading,
        until: Instant::now() + Duration::from_secs(30),
    };
    p.check()?;
    Ok(p)
}
impl Preview {
    pub fn reading(&self) -> &Reading {
        &self.reading
    }
    pub fn lifetime(&self) -> Duration {
        let at = now();
        self.until
            .saturating_duration_since(Instant::now())
            .min(Duration::from_secs(
                self.reading
                    .windows()
                    .filter_map(|(_, w)| w.resets_at)
                    .chain([self.reading.sampled_at + 30])
                    .min()
                    .unwrap_or(at)
                    .saturating_sub(at)
                    .max(0) as u64,
            ))
    }
    fn check(&self) -> Result<()> {
        if self.until <= Instant::now() || !current(&self.reading, now()) {
            return Err(STALE);
        }
        if self.revision != self.selection.revision()? {
            return Err(CONFLICT);
        }
        Ok(())
    }
    pub async fn verify(mut self) -> Result<Verified> {
        self.check()?;
        let r = self.selection.fresh().await?;
        self.check()?;
        self.reading.sampled_at = r.sampled_at;
        if self.reading != r {
            return Err(STALE);
        }
        Ok(Verified(self))
    }
}
impl Verified {
    pub fn commit(self) -> Result<()> {
        let p = self.0;
        let data = serde_json::to_vec(&p.selection).map_err(|_| IO)?;
        if data.len() > 8192 {
            return Err(IO);
        }
        fs::create_dir_all(root()).map_err(|_| IO)?;
        let mut f = tempfile::NamedTempFile::new_in(root()).map_err(|_| IO)?;
        f.write_all(&data).map_err(|_| IO)?;
        p.check()?;
        f.persist(path()).map_err(|_| IO)?;
        *CONFIRMED.lock().unwrap() = Some((p.selection, p.reading));
        Ok(())
    }
}
pub fn restore() -> Result<()> {
    match fs::remove_file(path()) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(IO),
        _ => Ok(()),
    }
}
#[cfg(all(test, unix))]
#[test]
fn replaced_profile_cannot_be_saved() {
    let d = tempfile::tempdir().unwrap();
    let directory = d.path().join("profile");
    fs::create_dir(&directory).unwrap();
    assert!(identity(&directory).is_err());
    fs::write(directory.join("settings.json"), "{}").unwrap();
    let selection = Selection {
        identity: identity(&directory).unwrap(),
        directory: directory.clone(),
    };
    fs::rename(&directory, d.path().join("old")).unwrap();
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("settings.json"), "{}").unwrap();
    assert!(selection.check().is_err());
}

#[test]
fn preview_clock_is_bounded_by_reset_and_freshness() {
    let mut r = Reading::at("claude-control", 100);
    r.seven_day = Window::new(5., Some(110), None, 100);
    let mut r = r.finish().unwrap();
    assert!(current(&r, 109));
    assert!(!current(&r, 110));
    r.seven_day.as_mut().unwrap().resets_at = None;
    assert!(current(&r, 129));
    assert!(!current(&r, 130));
    assert!(!current(&r, 99));
}
