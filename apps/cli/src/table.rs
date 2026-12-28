use pulsebar_core::i18n::{msg, tr};
use pulsebar_core::{Card, Snapshot, Status};
use pulsebar_plugins_ai::{
    codex_forecast::{Forecast, Level, ResetType, Signal},
    subscriptions::CODEX,
};
use std::io::IsTerminal;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

pub fn width() -> usize {
    let mut cols = std::env::var("COLUMNS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(96);
    if std::io::stdout().is_terminal() {
        #[cfg(unix)]
        unsafe {
            let mut size: libc::winsize = std::mem::zeroed();
            if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) == 0 && size.ws_col > 0
            {
                cols = usize::from(size.ws_col)
            }
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Console::*;
            let mut info = std::mem::zeroed();
            if GetConsoleScreenBufferInfo(GetStdHandle(STD_OUTPUT_HANDLE), &mut info) != 0 {
                cols = (info.srWindow.Right - info.srWindow.Left + 1) as usize
            }
        }
    }
    cols.clamp(8, 160)
}
fn wrap(value: &str, limit: usize) -> Vec<String> {
    let mut result = vec![];
    let mut line = String::new();
    for word in value.split_whitespace() {
        if !line.is_empty() {
            if line.width() + 1 + word.width() > limit {
                result.push(std::mem::take(&mut line));
            } else {
                line.push(' ')
            }
        }
        for g in word.graphemes(true) {
            let part = if g.chars().any(char::is_control) {
                " "
            } else {
                g
            };
            if line.width() + part.width() > limit && !line.is_empty() {
                result.push(std::mem::take(&mut line))
            }
            line.push_str(part);
        }
    }
    result.push(line);
    result
}
fn pair(out: &mut String, label: &str, value: &str, w: usize) {
    if w < 26 {
        for x in wrap(label, w) {
            out.push_str(&format!("{x}\n"))
        }
        for x in wrap(value, w - 2) {
            out.push_str(&format!("  {x}\n"))
        }
        return;
    }
    let left = (w / 3).min(w.saturating_sub(28).clamp(10, 26));
    let l = wrap(label, left);
    let r = wrap(value, w - left - 3);
    for i in 0..l.len().max(r.len()) {
        let key = l.get(i).map_or("", String::as_str);
        let val = r.get(i).map_or("", String::as_str);
        out.push_str(&format!(
            "{key}{} | {val}\n",
            " ".repeat(left.saturating_sub(key.width()))
        ))
    }
}
fn forecast_rows(f: &Forecast, mut emit: impl FnMut(&str, String)) {
    let local = |t| {
        chrono::DateTime::from_timestamp(t, 0)
            .map(|dt| {
                dt.with_timezone(&chrono::Local)
                    .format("%Y-%m-%d %H:%M %:z")
                    .to_string()
            })
            .unwrap_or_else(|| tr("Unknown").into())
    };
    match &f.signal {
        Signal::Scheduled {
            scheduled_for,
            reset_type,
        } => {
            let credit = *reset_type == Some(ResetType::Banked);
            let description = match scheduled_for {
                Some(t) if *t > chrono::Utc::now().timestamp() => msg(
                    if credit {
                        "Credit by {}"
                    } else {
                        "Extra reset by {}"
                    },
                    &[&local(*t)],
                ),
                Some(_) => tr("Awaiting confirmation").into(),
                None => tr(if credit {
                    "Credit scheduled"
                } else {
                    "Extra reset scheduled"
                })
                .into(),
            };
            emit(tr("Forecast"), description);
        }
        Signal::Watch {
            level,
            reset_chance_percent,
            forecast_window,
            expires_at,
        } => {
            let level = match level {
                Level::Strong => tr("Strong signal"),
                Level::Elevated => tr("Elevated signal"),
            };
            let summary = reset_chance_percent.map_or_else(
                || level.to_owned(),
                |n| msg("{}, {}% chance", &[level, &n.to_string()]),
            );
            emit(tr("Forecast"), summary);
            if let Some(window) = forecast_window {
                emit(tr("Forecast window"), window.clone());
            }
            emit(tr("Signal expiry"), local(*expires_at));
        }
        Signal::Inactive => emit(tr("Forecast"), tr("No active forecast").into()),
        Signal::Unavailable => emit(tr("Forecast"), tr("Unavailable").into()),
    }
    if let Some(last) = f.latest_reset {
        let what = if last.reset_type == Some(ResetType::Banked) {
            "Last credit"
        } else {
            "Last reset"
        };
        emit(tr(what), local(last.announced_at));
    }
    emit(tr("Third party"), tr(f.source).into());
}

pub fn render(data: &[Snapshot], width: usize, forecast: Option<&Forecast>) -> String {
    let mut out = String::new();
    if data.is_empty() {
        return wrap(tr("No active monitors"), width).join("\n") + "\n";
    }
    for s in data {
        let built_in = !s.id.starts_with("external/");
        let display = |v: &str| pulsebar_core::i18n::card_text(&s.id, v);
        let name = if matches!(
            s.id.as_str(),
            "sys-core" | "gpu-local" | "codex-subscription" | "claude-subscription"
        ) {
            tr(&s.name)
        } else {
            &s.name
        };
        if !out.is_empty() {
            out.push('\n')
        }
        for part in wrap(&format!("[{name}]"), width) {
            out.push_str(&part);
            out.push('\n')
        }
        if width >= 26 {
            pair(&mut out, tr("Metric"), tr("Reading"), width)
        }
        out.push_str(&"-".repeat(width));
        out.push('\n');
        let mut emit = |k: &str, v: String| {
            pair(
                &mut out,
                k,
                if v.trim().is_empty() {
                    tr("Unknown")
                } else {
                    v.trim()
                },
                width,
            )
        };
        if s.cards.is_empty() {
            emit(tr("Status"), tr("Unknown").into())
        }
        if let Some(r) = pulsebar_plugins_ai::subscriptions::reading(s) {
            for (key, w) in [("5h", r.five_hour.as_ref()), ("7d", r.seven_day.as_ref())]
                .into_iter()
                .filter(|(_, w)| {
                    r.source != "agy-usage"
                        && (!(s.id == CODEX || s.id.starts_with("plan/")) || w.is_some())
                })
                .chain(r.additional.iter().map(|(k, w)| (k.as_str(), Some(w))))
            {
                let key = key.rsplit_once(" · ").map_or_else(
                    || tr(key).to_owned(),
                    |(model, period)| format!("{model} · {}", tr(period)),
                );
                let key = &key;
                if let Some(w) = w {
                    if let Some(left) = w.count_label() {
                        emit(key, msg("{} remaining", &[&left]));
                    }
                    if !w.count_only() {
                        emit(
                            key,
                            msg(
                                "{}% used, {}% remaining",
                                &[
                                    &format!("{:.2}", w.used_percent),
                                    &format!("{:.2}", w.remaining_percent),
                                ],
                            ),
                        );
                    }
                    if let Some(t) = w.resets_at {
                        emit(tr("Reset (Unix)"), t.to_string())
                    }
                } else {
                    emit(key, tr("Unavailable").into())
                }
            }
            if let Some(e) = r.error {
                emit(
                    tr("Status"),
                    tr(pulsebar_plugins_ai::subscriptions::issue(&e)).into(),
                )
            }
            if let Some(p) = r.plan {
                emit(tr("Plan"), p)
            }
            emit(tr("Source"), r.source);
            emit(tr("Sampled (Unix)"), r.sampled_at.to_string());
            if s.id == CODEX
                && let Some(f) = forecast
            {
                forecast_rows(f, emit);
            }
            continue;
        }
        for card in &s.cards {
            match card {
                Card::MetricValue {
                    label,
                    value,
                    unit,
                    status,
                } => {
                    let state = match status {
                        Status::Normal => "",
                        Status::Warn => tr("WARN "),
                        Status::Alert => tr("ALERT "),
                    };
                    let value = if value.trim().is_empty() {
                        tr("Unknown")
                    } else {
                        value
                    };
                    emit(
                        &if built_in && label == "Unknown" {
                            tr("Status").to_owned()
                        } else {
                            display(label)
                        },
                        format!("{state}{} {}", display(value), display(unit)),
                    )
                }
                Card::ProgressBar {
                    label,
                    used,
                    total,
                    unit,
                    reset_hint,
                } => {
                    emit(
                        &display(label),
                        if used.is_finite() && total.is_finite() && *total > 0. {
                            format!("{used:.2} / {total:.2} {unit}")
                        } else {
                            tr("Unknown").into()
                        },
                    );
                    if let Some(h) = reset_hint {
                        emit(tr("Reset"), h.clone())
                    }
                }
                Card::Sparkline {
                    label,
                    current_text,
                    ..
                } => emit(&display(label), current_text.clone()),
                Card::StatusList { items } => {
                    if items.is_empty() {
                        emit(tr("Status"), tr("No items").into())
                    }
                    for (index, item) in items.iter().enumerate() {
                        // Only sys-core owns the numbered CPU rows. Other titles
                        // include model names and external plugin text.
                        let core;
                        let title = if s.id == "sys-core" {
                            core = msg("Core {}", &[&(index + 1).to_string()]);
                            &core
                        } else {
                            &item.title
                        };
                        emit(title, format!("{} {}", display(&item.subtitle), item.badge))
                    }
                }
            }
        }
    }
    out
}
#[test]
fn multilingual_wrap_preserves_readings() {
    let data = [Snapshot {
        id: "id".into(),
        summary: String::new(),
        name: "测试账号Alpha".repeat(8),
        cards: vec![
            pulsebar_core::metric("余额", "1234567890123456789", "quota"),
            pulsebar_core::metric("Today", "Unknown", ""),
            pulsebar_core::metric("Unknown", "Authentication required", ""),
        ],
    }];
    for width in [12, 25, 26, 42, 96] {
        let rendered = render(&data, width, None);
        assert!(rendered.lines().all(|l| l.width() <= width));
        let compact = rendered.replace([' ', '\n', '|'], "");
        for expected in [
            "1234567890123456789quota",
            "TodayUnknown",
            "Authenticationrequired",
        ] {
            assert!(compact.contains(expected))
        }
    }
    assert!(render(&data, 42, None).contains("余额           |"));
    assert!(render(&data, 38, None).contains("1234567890123456789 quota"));
}

#[test]
fn forecast_never_fills_missing_personal_windows() {
    let data = [Snapshot {
        id: CODEX.into(),
        name: "Codex".into(),
        summary: String::new(),
        cards: vec![
            pulsebar_core::metric("Source", "codex-app-server", ""),
            pulsebar_core::warning("Availability", "login_required"),
        ],
    }];
    let f = Forecast {
        source: pulsebar_plugins_ai::codex_forecast::PAGE,
        sampled_at: 1_800_000_000,
        latest_reset: None,
        stale: false,
        signal: Signal::Watch {
            level: Level::Strong,
            reset_chance_percent: Some(75),
            forecast_window: None,
            expires_at: 1_800_000_120,
        },
    };
    let output = render(&data, 96, Some(&f));
    for label in [
        "Sign in to the CLI, then refresh",
        "75% chance",
        "Signal expiry",
        f.source,
    ] {
        assert!(output.contains(label));
    }
    assert!(!output.contains("Reset (Unix)"));
    assert!(!render(&data, 96, None).contains("Forecast"));
}
