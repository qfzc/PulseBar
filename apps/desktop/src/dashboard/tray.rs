//! Fit complete readings into the available status-item width, without
//! changing the saved list. Two rows share a monospaced column.
use super::*;

#[derive(Default)]
pub(crate) struct Display {
    pub title: String,
    pub omitted: usize,
}

fn units(s: &str) -> usize {
    s.chars()
        .map(|c| {
            if c.is_ascii() || " ↑↓—▁▂▃▄▅▆▇█━┄·".contains(c) {
                1
            } else {
                2
            }
        })
        .sum()
}

pub(super) fn value(a: &App, key: &str) -> String {
    let Some(s) = a.data.get(source(key)) else {
        return "—".into();
    };
    match key {
        NET => rates(s)
            .map(|[d, u]| format!("↓{} ↑{}", rate(d, true), rate(u, true)))
            .unwrap_or_else(|| "—".into()),
        MEM | DISK => bar(s, capacity_key(key))
            .filter(|(_, t, _)| *t > 0.)
            .map_or_else(|| "—".into(), |(u, t, _)| format!("{:.0}%", 100. * u / t)),
        CPU | GPU => s
            .summary
            .split_whitespace()
            .last()
            .filter(|s| s.ends_with('%'))
            .unwrap_or("—")
            .to_owned(),
        _ if is_subscription(source(key)) => subscriptions::title(a, key, s, false)
            .split_whitespace()
            .last()
            .unwrap_or("—")
            .to_owned(),
        _ if source(key).starts_with("ai-proxy/") => account_amount(s, key.starts_with("@today:")),
        _ => short_name(&s.summary, 16),
    }
}
fn label(a: &App, key: &str) -> String {
    match source(key) {
        _ if key.starts_with("@quota:") => subscriptions::pin_label(a, key),
        AGY | AGY_B => subscriptions::pin_label(a, key)
            .replace("AG-", "")
            .replace("Gemini", "Gem")
            .replace("Claude/GPT", "C/G"),
        CODEX | CLAUDE => format!(
            "{} {}",
            name(source(key)),
            if key.starts_with("@week:") {
                "7d"
            } else {
                "5h"
            }
        ),
        _ if key == MEM => "RAM".into(),
        _ if key.starts_with("@today:") => msg("{} day", &[&short_name(&name(source(key)), 6)]),
        _ => short_name(&name(key), 9),
    }
}
fn reading(a: &App, key: &str, graphs: bool) -> String {
    let value = value(a, key);
    let mut s = format!(
        "{} {: >width$}",
        if source(key) == CODEX {
            match subscriptions::codex_windows(a) {
                (false, true) => "Codex 7d".into(),
                (false, false) => "Codex".into(),
                _ => label(a, key),
            }
        } else {
            label(a, key)
        },
        value,
        width = if is_subscription(source(key)) { 5 } else { 4 }
    );
    if graphs {
        let graph = match key {
            CPU => Some(mini(a.data.get(CPU).map_or(&[], cpu))),
            GPU => Some(mini(&a.gpu)),
            MEM => Some(mini(&a.memory)),
            _ if value.ends_with('%') => value
                .trim_matches(['<', '>', '%'])
                .parse::<f32>()
                .ok()
                .map(|v| mini(&[v]).trim().to_owned()),
            _ => None,
        };
        if let Some(graph) = graph {
            s.push(' ');
            s.push_str(&graph.replace(' ', " "))
        }
    }
    s
}
fn pad(s: &mut String, width: usize) {
    s.extend(std::iter::repeat_n(' ', width.saturating_sub(units(s))));
}
// Use one shared viewport for both lines. Figure spaces in the native
// title align the second line with the first, including the network arrows.
pub(super) fn preview(title: String, p: Ink) -> El<'static> {
    let title = text(title)
        .wrapping(iced::widget::text::Wrapping::None)
        .color(p.fg)
        .font(Font::MONOSPACE)
        .size(12);
    let viewport = scrollable(title)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::new()
                .width(5)
                .scroller_width(5)
                .spacing(3),
        ))
        .style(move |theme, status| {
            let mut style = scrollable::default(theme, status);
            // Iced reserves the rail even when the whole title fits. Only
            // draw the thumb, which exists exactly when there is overflow.
            style.horizontal_rail.background = None;
            style.horizontal_rail.scroller.color = match status {
                scrollable::Status::Active => alpha(p.fg, 0.45),
                _ => p.cyan,
            };
            style
        });
    row![
        container(p.icon(Icon::Pulse, p.cyan, 21.)).padding(iced::Padding::default().bottom(8)),
        viewport
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}
fn compact(a: &App, keys: &[&str], budget: usize, graphs: bool) -> Display {
    let mut rows = [String::new(), String::new()];
    let mut filled = 0;
    for key in keys {
        let mut trial = rows.clone();
        if *key == NET {
            let rates = a.data.get(CPU).and_then(rates);
            let width = units(&trial[0]).max(units(&trial[1]));
            for (i, line) in trial.iter_mut().enumerate() {
                pad(line, width);
                if width > 0 {
                    line.push_str("  ")
                }
                let val = rates.map_or_else(|| "—".into(), |v| rate(v[i], true));
                line.push_str(&format!("{} {val: >5}", ["↓", "↑"][i]));
                if graphs {
                    line.push(' ');
                    let peak = a.net[i].iter().copied().fold(1., f32::max);
                    let history = a.net[i]
                        .iter()
                        .rev()
                        .take(6)
                        .rev()
                        .map(|v| v * 100. / peak)
                        .collect::<Vec<_>>();
                    line.push_str(&mini(&history).replace(' ', " "))
                }
            }
        } else {
            let i = usize::from(units(&trial[0]) > units(&trial[1]));
            if !trial[i].is_empty() {
                trial[i].push_str("  ")
            }
            trial[i].push_str(&reading(a, key, graphs));
        }
        let left = keys.len() - filled - 1;
        let reserve = if left > 0 {
            3 + left.to_string().len()
        } else {
            0
        };
        if trial.iter().map(|s| units(s)).max().unwrap() + reserve > budget {
            break;
        }
        rows = trial;
        filled += 1;
    }
    let omitted = keys.len() - filled;
    if omitted > 0 {
        if filled == 0 {
            return Display {
                title: if budget >= 2 * (omitted.to_string().len() + 1) {
                    format!("+{omitted}")
                } else {
                    String::new()
                },
                omitted,
            };
        }
        let i = usize::from(units(&rows[0]) > units(&rows[1]) && !rows[1].is_empty());
        rows[i].push_str(&format!("  +{omitted}"));
    }
    Display {
        title: rows.join("\n"),
        omitted,
    }
}
pub(super) fn eligible(a: &App) -> impl DoubleEndedIterator<Item = &str> {
    a.config
        .tray
        .iter()
        .map(String::as_str)
        .filter(|key| !subscriptions::duplicate_pin(a, key))
        .filter(|key| a.senders.contains_key(source(key)) || a.data.contains_key(source(key)))
}
pub(crate) fn display(a: &App) -> Display {
    let keys: Vec<_> = eligible(a).collect();
    let width = if cfg!(target_os = "macos") {
        a.tray_width
    } else if cfg!(windows) {
        310.
    } else {
        400.
    };
    // Preserve familiar one- and two-pin formats only when they fit.
    // This is a layout choice, independent of configuration validation.
    if a.config.tray.len() <= 2 {
        let title = legacy_summary(a);
        let advance = if title.contains('\n') { 5.6 } else { 8.5 };
        if title.lines().all(|l| units(l) as f32 * advance <= width) {
            return Display { title, omitted: 0 };
        }
    }
    let budget = (width / 5.6) as usize;
    let result = compact(a, &keys, budget, a.config.tray_graphs);
    if result.omitted > 0 && a.config.tray_graphs {
        let numbers = compact(a, &keys, budget, false);
        if numbers.omitted < result.omitted {
            return numbers;
        }
    }
    result
}
#[test]
fn overflow_keeps_the_full_order() {
    let (a, _) = boot(std::time::Instant::now());
    let keys = [
        CPU,
        GPU,
        MEM,
        NET,
        CODEX,
        CLAUDE,
        "@agy-a:Gemini Models · 5h",
    ];
    let full = compact(&a, &keys, 100, false);
    assert_eq!(full.omitted, 0);
    for label in ["CPU", "GPU", "RAM", "↓", "↑", "Codex", "Claude", "Gem"] {
        assert!(full.title.contains(label))
    }
    for width in 5..40 {
        let view = compact(&a, &keys, width, false);
        assert!(view.title.lines().all(|s| units(s) <= width));
        if view.omitted > 0 {
            assert!(view.title.contains(&format!("+{}", view.omitted)))
        }
    }
}

#[test]
fn numeric_changes_keep_multi_width() {
    let (mut a, _) = boot(std::time::Instant::now());
    let keys = [CPU, GPU, MEM, NET];
    let mut sizes = Vec::new();
    for percent in [0, 9, 57, 100] {
        for key in [CPU, GPU] {
            a.data.insert(
                key.into(),
                Snapshot {
                    id: key.into(),
                    name: name(key),
                    summary: format!("{} {percent}%", name(key)),
                    cards: vec![],
                },
            );
        }
        let view = compact(&a, &keys, 80, true);
        sizes.push(view.title.lines().map(units).collect::<Vec<_>>());
    }
    assert!(sizes.windows(2).all(|s| s[0] == s[1]));
}
