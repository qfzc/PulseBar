mod table;
use pulsebar_core::i18n::{self, msg, tr};
use pulsebar_core::*;
use pulsebar_plugins_ai::{codex_forecast, subscriptions::CODEX};
#[tokio::main]
async fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args == ["--version"] {
        println!("pulsebar {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let config = Config::read();
    i18n::select(config.as_ref().map_or("", |c| &c.appearance.language));
    let help = tr("Usage: pulsebar status [--json] | secret set|check REF");
    if args == ["--help"] || args == ["-h"] {
        println!("{help}");
        return;
    }
    if let [cmd, op, name] = args.as_slice()
        && cmd == "secret"
        && matches!(op.as_str(), "set" | "check")
    {
        use std::io::{IsTerminal, Read};
        let value = if op == "set" {
            let mut s = String::new();
            if std::io::stdin().is_terminal()
                || std::io::stdin().take(16385).read_to_string(&mut s).is_err()
                || s.len() > 16384
            {
                eprintln!(
                    "{}",
                    tr("Provide a single secret through a pipe (max 16 KiB)")
                );
                std::process::exit(2)
            }
            let secret = s.trim_end_matches(['\n', '\r']);
            if secret.is_empty() || secret.contains(['\r', '\n']) {
                eprintln!("{}", tr("Expected one nonempty line"));
                std::process::exit(2)
            }
            Some(secret.to_owned())
        } else {
            None
        };
        if let Err(reason) = pulsebar_plugins_ai::credential(name, value.as_deref()) {
            eprintln!("{}", msg("Credential operation failed. {}", &[tr(reason)]));
            std::process::exit(1)
        }
        println!("{}", tr("Credential available"));
        return;
    }
    if args != ["status"] && args != ["status", "--json"] {
        eprintln!("{help}");
        std::process::exit(2)
    }
    let cfg = config.unwrap_or_else(|| {
        if root().join("config.toml").exists() {
            if args.len() == 2 {
                println!("{}", serde_json::json!({"error":"invalid_config"}))
            } else {
                eprintln!("{}", tr("Invalid configuration"))
            }
            std::process::exit(2)
        }
        Config::default()
    });
    let mut tasks = tokio::task::JoinSet::new();
    let mut forecast = None;
    for mut p in pulsebar_plugins_sys::plugins()
        .into_iter()
        .chain(pulsebar_plugins_ai::plugins(&cfg))
        .chain(external(&cfg))
    {
        if !cfg.disabled.iter().any(|id| id == p.id()) {
            if p.id() == CODEX && cfg.codex_reset_forecast {
                forecast = Some(tokio::spawn(codex_forecast::refresh(None)));
            }
            tasks.spawn(async move { (p.snapshot().await, p.credential_failure()) });
        }
    }
    let mut failed = false;
    let mut data = vec![];
    while let Some(s) = tasks.join_next().await {
        let (snapshot, issue) = s.expect("collector failed");
        if let Some(reason) = issue {
            failed = true;
            eprintln!("{}", msg("Credential operation failed. {}", &[tr(reason)]))
        }
        data.push(snapshot)
    }
    data.sort_by(|a, b| a.id.cmp(&b.id));
    let forecast = match forecast {
        Some(task) => task
            .await
            .ok()
            .map(|(f, _)| f.at(chrono::Utc::now().timestamp())),
        None => None,
    };
    if args.len() == 2 {
        let rows: Vec<_> = data
            .iter()
            .map(|s| {
                let mut row = serde_json::json!(s);
                if let Some(r) = pulsebar_plugins_ai::subscriptions::reading(s) {
                    row["subscription"] = serde_json::json!(r);
                }
                if s.id == CODEX
                    && let Some(f) = &forecast
                {
                    row["reset_forecast"] = serde_json::json!(f);
                }
                row
            })
            .collect();
        println!("{}", serde_json::to_string(&rows).unwrap());
        if failed {
            std::process::exit(1)
        }
        return;
    }
    print!(
        "{}",
        table::render(&data, table::width(), forecast.as_ref())
    );
    if failed {
        std::process::exit(1)
    }
}
