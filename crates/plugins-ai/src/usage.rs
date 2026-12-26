use super::*;
use std::{
    collections::{HashMap, HashSet},
    fs::File,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};
#[derive(Default)]
struct Cursor {
    offset: u64,
    identity: u64,
    tail: u64,
    modified: Option<SystemTime>,
    session: Option<String>,
}
fn fingerprint(file: &mut File, offset: u64) -> Option<u64> {
    let mut tail = [0; 128];
    let n = offset.min(tail.len() as u64);
    file.seek(SeekFrom::Start(offset - n)).ok()?;
    file.read_exact(&mut tail[..n as usize]).ok()?;
    let mut h = DefaultHasher::new();
    tail.hash(&mut h);
    Some(h.finish())
}
pub struct Usage {
    source: Source,
    id: String,
    cursors: HashMap<PathBuf, Cursor>,
    seen: HashSet<u64>,
    cumulative: HashMap<String, (u64, u64)>,
    input: u64,
    output: u64,
}
impl Usage {
    pub fn new(source: Source) -> Self {
        Self {
            id: format!("ai-cli-usage/{}", source.name),
            source,
            cursors: HashMap::new(),
            seen: HashSet::new(),
            cumulative: HashMap::new(),
            input: 0,
            output: 0,
        }
    }
    async fn scan(&mut self) -> Option<()> {
        let path = PathBuf::from(self.source.path.as_ref()?);
        if path.is_file() {
            return self.scan_file(&path).await;
        }
        if !path.is_dir() {
            return None;
        }
        let mut found = HashSet::new();
        for entry in walkdir::WalkDir::new(path).follow_links(false) {
            let entry = entry.ok()?;
            if !entry.file_type().is_file()
                || entry.path().extension().is_none_or(|ext| ext != "jsonl")
            {
                continue;
            }
            self.scan_file(entry.path()).await?;
            found.insert(entry.into_path());
            tokio::task::yield_now().await;
        }
        self.cursors.retain(|path, _| found.contains(path));
        Some(())
    }
    async fn scan_file(&mut self, path: &Path) -> Option<()> {
        let mut file = File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        #[cfg(unix)]
        let key = {
            use std::os::unix::fs::MetadataExt;
            meta.ino()
        };
        #[cfg(not(unix))]
        let key = meta
            .created()
            .ok()?
            .duration_since(SystemTime::UNIX_EPOCH)
            .ok()?
            .as_nanos() as u64;
        let cursor = self.cursors.entry(path.to_owned()).or_default();
        let modified = meta.modified().ok();
        if key == cursor.identity
            && cursor.offset == meta.len()
            && modified.is_some()
            && cursor.modified == modified
        {
            return Some(());
        }
        // A copy-truncated file can grow beyond its previous length between polls.
        if key != cursor.identity
            || meta.len() < cursor.offset
            || fingerprint(&mut file, cursor.offset)? != cursor.tail
        {
            cursor.offset = 0;
            cursor.session = None;
        }
        cursor.identity = key;
        file.seek(SeekFrom::Start(cursor.offset)).ok()?;
        let mut r = BufReader::new(file);
        let mut line = Vec::new();
        let mut records = 0;
        const MAX_LINE: u64 = 4 * 1024 * 1024;
        loop {
            if records % 128 == 0 {
                tokio::task::yield_now().await
            }
            records += 1;
            line.clear();
            let mut n = (&mut r).take(MAX_LINE).read_until(b'\n', &mut line).ok()?;
            if !line.ends_with(b"\n") {
                if n as u64 == MAX_LINE {
                    // Discard oversized records without keeping their contents in memory.
                    loop {
                        tokio::task::yield_now().await;
                        line.clear();
                        let chunk = (&mut r).take(MAX_LINE).read_until(b'\n', &mut line).ok()?;
                        n += chunk;
                        if line.ends_with(b"\n") {
                            cursor.offset += n as u64;
                            break;
                        }
                        if chunk == 0 {
                            break;
                        }
                    }
                    if line.ends_with(b"\n") {
                        continue;
                    }
                }
                break;
            }
            cursor.offset += n as u64;
            let Ok(v) = serde_json::from_slice::<Value>(&line) else {
                continue;
            };
            if self.source.kind == "codex" {
                if v["type"] == "session_meta" {
                    cursor.session = v["payload"]["id"].as_str().map(str::to_owned);
                    continue;
                }
                let total = &v["payload"]["info"]["total_token_usage"];
                if let (Some(i), Some(o)) = (
                    total["input_tokens"].as_u64(),
                    total["output_tokens"].as_u64(),
                ) {
                    let session = cursor
                        .session
                        .clone()
                        .unwrap_or_else(|| path.display().to_string());
                    let mut hash = DefaultHasher::new();
                    session.hash(&mut hash);
                    line.hash(&mut hash);
                    if !self.seen.insert(hash.finish()) {
                        continue;
                    }
                    let prev = self.cumulative.insert(session, (i, o)).unwrap_or_default();
                    let (di, do_) = if i < prev.0 || o < prev.1 {
                        (i, o)
                    } else {
                        (i - prev.0, o - prev.1)
                    };
                    self.input = self.input.saturating_add(di);
                    self.output = self.output.saturating_add(do_);
                    continue;
                }
            }
            let u = match self.source.kind.as_str() {
                "claude" => &v["message"]["usage"],
                "codex" => &v["payload"]["info"]["last_token_usage"],
                "opencode" => &v["tokens"],
                _ => &v["usage"],
            };
            let Some(i) = u["input_tokens"]
                .as_u64()
                .or_else(|| u["input"].as_u64())
                .or_else(|| u["prompt_tokens"].as_u64())
            else {
                continue;
            };
            let Some(o) = u["output_tokens"]
                .as_u64()
                .or_else(|| u["output"].as_u64())
                .or_else(|| u["completion_tokens"].as_u64())
            else {
                continue;
            };
            let mut h = DefaultHasher::new();
            if let Some(id) = v["message"]["id"].as_str().or(v["id"].as_str()) {
                id.hash(&mut h)
            } else {
                line.hash(&mut h)
            }
            if self.seen.insert(h.finish()) {
                self.input = self.input.saturating_add(i);
                self.output = self.output.saturating_add(o)
            }
        }
        cursor.tail = fingerprint(r.get_mut(), cursor.offset)?;
        cursor.modified = modified;
        Some(())
    }
}
#[async_trait]
impl MonitorPlugin for Usage {
    fn id(&self) -> &str {
        &self.id
    }
    fn interval(&self) -> Duration {
        Duration::from_secs(10)
    }
    async fn collect(&mut self) -> Vec<Card> {
        if self.scan().await.is_none() {
            return unknown("Log unavailable");
        }
        if self.seen.is_empty() {
            return unknown("No usage records");
        }
        let cost = self
            .source
            .input_per_million
            .zip(self.source.output_per_million)
            .map(|(a, b)| {
                format!(
                    "${:.4}",
                    (self.input as f64 * a + self.output as f64 * b) / 1e6
                )
            })
            .unwrap_or("Unknown".into());
        vec![
            metric("Input", self.input, "tokens"),
            metric("Output", self.output, "tokens"),
            metric("Estimate", cost, ""),
        ]
    }
}
#[tokio::test]
async fn rotation() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("usage");
    let mut u = Usage::new(Source {
        kind: "claude".into(),
        path: Some(p.display().to_string()),
        ..Default::default()
    });
    let line = r#"{"message":{"id":"a","usage":{"input_tokens":21,"output_tokens":5}}}"#;
    std::fs::write(&p, format!("{line}\n")).unwrap();
    u.scan().await.unwrap();
    u.scan().await.unwrap();
    assert_eq!(u.input, 21);
    std::fs::rename(&p, dir.path().join("old")).unwrap();
    std::fs::write(&p, format!("{line}\n{}\n", line.replace("\"a\"", "\"b\""))).unwrap();
    u.scan().await.unwrap();
    assert_eq!(u.input, 42);
    u.source.kind = "codex".into();
    std::fs::write(&p,"{\"payload\":{\"info\":{\"last_token_usage\":{\"input_tokens\":2,\"output_tokens\":3}}}}\n").unwrap();
    u.scan().await.unwrap();
    assert_eq!(u.output, 13)
}

#[tokio::test]
async fn directory_partial_and_copy_truncate() {
    let dir = tempfile::tempdir().unwrap();
    let mut monitor = Usage::new(Source {
        kind: "cursor".into(),
        path: Some(dir.path().display().to_string()),
        input_per_million: Some(1.),
        output_per_million: Some(2.),
        ..Default::default()
    });
    let row = |id: &str| {
        format!(
            "{{\"id\":\"{id}\",\"usage\":{{\"prompt_tokens\":1000,\"completion_tokens\":500}}}}"
        )
    };
    let path = dir.path().join("a.jsonl");
    std::fs::write(&path, row("1")).unwrap();
    assert!(matches!(&monitor.collect().await[0],Card::MetricValue{label,..} if label=="Unknown"));
    std::fs::write(&path, format!("{}\n", row("1"))).unwrap();
    monitor.scan().await.unwrap();
    let nested = dir.path().join("nested");
    std::fs::create_dir(&nested).unwrap();
    std::fs::write(
        nested.join("b.jsonl"),
        format!("{}\n{}\n", row("1"), row("2")),
    )
    .unwrap();
    std::fs::write(&path, format!("{}\n", row("three"))).unwrap();
    std::fs::write(dir.path().join("ignore.txt"), format!("{}\n", row("4"))).unwrap();
    monitor.scan().await.unwrap();
    let cards = monitor.collect().await;
    assert_eq!(monitor.input, 3000);
    assert_eq!(monitor.output, 1500);
    assert!(matches!(&cards[2],Card::MetricValue{value,..} if value=="$0.0060"));
}

#[tokio::test]
async fn repeated_codex_totals() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.jsonl");
    let mut u = Usage::new(Source {
        kind: "codex".into(),
        path: Some(path.display().to_string()),
        ..Default::default()
    });
    let mut rows = String::new();
    for (t, i, o) in [(1, 12, 3), (2, 12, 3), (3, 24, 6), (4, 7, 1)] {
        rows += &format!(
            "{}\n",
            serde_json::json!({"timestamp":t,"payload":{"info":{"total_token_usage":{"input_tokens":i,"output_tokens":o},"last_token_usage":{"input_tokens":12,"output_tokens":3}}}})
        );
        std::fs::write(&path, &rows).unwrap();
        u.scan().await.unwrap();
        assert_eq!((u.input, u.output), if t == 4 { (31, 7) } else { (i, o) });
    }
}
