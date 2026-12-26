use super::*;
pub(super) use pulsebar_plugins_ai::subscriptions::{AGY, AGY_B, CLAUDE, CODEX};
use pulsebar_plugins_ai::subscriptions::{Reading, Window, reading};
pub(super) fn matches_id(id: &str) -> bool {
    matches!(id, AGY | AGY_B | CODEX | CLAUDE)
}
pub(super) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn local(t: i64) -> String {
    if !(1..=253402300799).contains(&t) {
        return "Unknown".into();
    }
    let time = t as libc::time_t;
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        #[cfg(unix)]
        if libc::localtime_r(&time, &mut tm).is_null() {
            return "Unknown".into();
        }
        #[cfg(windows)]
        if libc::localtime_s(&mut tm, &time) != 0 {
            return "Unknown".into();
        }
        format!(
            "{:02}/{:02} {:02}:{:02}:{:02}",
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }
}
fn countdown(seconds: i64) -> String {
    if seconds <= 0 {
        return "Expired".into();
    }
    let m = seconds.saturating_add(59) / 60;
    if m >= 1440 {
        format!("{}d {}h", m / 1440, m % 1440 / 60)
    } else if m >= 60 {
        format!("{}h {}m", m / 60, m % 60)
    } else {
        format!("{m}m")
    }
}
pub(super) fn pct(v: f64) -> String {
    if v > 0. && v < 0.1 {
        "<0.1%".into()
    } else if (0.1..1.).contains(&v) {
        format!("{v:.1}%")
    } else if v > 99. && v < 100. {
        ">99%".into()
    } else {
        format!("{v:.0}%")
    }
}
fn current(r: &Reading, w: &Window, clock: i64) -> bool {
    r.error.is_none()
        && (0..300).contains(&clock.saturating_sub(r.sampled_at))
        && w.resets_at.is_none_or(|t| t > clock)
}
fn compact(key: &str) -> String {
    let (group, duration) = key.rsplit_once(" · ").unwrap_or((key, ""));
    let group = group
        .strip_suffix(" Models")
        .or_else(|| group.strip_suffix(" models"))
        .unwrap_or(group)
        .replace(" and ", "/");
    if duration.is_empty() {
        group
    } else {
        format!("{} {duration}", trim(&group, 12))
    }
}
pub(super) fn pin_label(key: &str) -> String {
    let slot = if source(key) == AGY { "A" } else { "B" };
    let name = key.split_once(':').map_or("", |(_, k)| k);
    format!("AG-{slot} {}", compact(name))
}
pub(super) fn title(key: &str, s: &Snapshot, graph: bool) -> String {
    if matches!(source(key), AGY | AGY_B) {
        let value = reading(s)
            .and_then(|r| {
                let w = r.additional.get(key.split_once(':')?.1)?;
                current(&r, w, now())
                    .then(|| w.count_label().unwrap_or_else(|| pct(w.remaining_percent)))
            })
            .unwrap_or_else(|| "—".into());
        return format!("{} {value}", pin_label(key));
    }
    let weekly = key.starts_with("@week:");
    let label = format!("{} {}", name(source(key)), if weekly { "7d" } else { "5h" });
    let Some(w) = reading(s).and_then(|r| {
        if weekly {
            r.seven_day.as_ref()
        } else {
            r.five_hour.as_ref()
        }
        .filter(|w| current(&r, w, now()))
        .cloned()
    }) else {
        return format!("{label} —");
    };
    let v = w.remaining_percent;
    let bar = if graph {
        let n = (v / 20.).round() as usize;
        format!(" {}{}", "━".repeat(n), "┄".repeat(5 - n))
    } else {
        String::new()
    };
    format!("{label} {: >4}{bar}", pct(v))
}
pub(super) fn issue(code: &str) -> &'static str {
    match code {
        "control_not_available" => "CLI reports limits unavailable",
        "control_empty" => "CLI returned no plan windows",
        "control_unauthorized" => "CLI access denied · Check sign-in",
        "control_sandbox" => "Cannot isolate the usage check",
        "control_unsupported" => "CLI usage protocol not supported",
        "control_unavailable" => "Usage check failed · Retry later",
        "token_login" => "Token login · Subscription unverified",
        "api_billing" => "API billing · Plan limits unavailable",
        "alternate_provider" => "External provider · Check CLI login",
        "unsupported_auth" => "Unknown login · Check CLI account",
        "invalid_agy_home" => "Check the separate agy home for B",
        "invalid_profile" => "Select an existing Claude Code settings folder",
        "profile_storage" => "Cannot access the saved profile selection",
        "pty_unavailable" => "Interactive CLI unavailable on this system",
        "no_subscription" => "No limits shared · Check CLI login",
        "login_required" => "Sign in to the CLI, then refresh",
        "auth_unavailable" => "Check CLI sign-in, then refresh",
        "cli_missing" => "Install the official CLI, then refresh",
        "unsupported_version" => "Update the CLI, then refresh",
        "rate_limited" => "Rate limited · Retrying automatically",
        "trust_required" => "Open the CLI and check its setup",
        "no_current_windows" => "No current limits · Refresh later",
        "expired" => "Sample expired · Refreshing",
        "timeout" => "CLI timed out · Retry later",
        _ => "Limits unavailable · Check CLI and retry",
    }
}
// Keys remain the plugin's original keys for tray persistence.
#[derive(Default)]
struct Group<'a> {
    name: &'a str,
    slots: [Option<(&'a str, &'a Window)>; 2],
    other: Vec<(&'a str, &'a Window)>,
}
fn groups<'a>(id: &str, r: &'a Reading) -> Vec<Group<'a>> {
    let mut groups: Vec<Group> = vec![];
    if !matches!(id, AGY | AGY_B) {
        groups.push(Group {
            name: "",
            slots: [
                r.five_hour.as_ref().map(|w| ("5h", w)),
                r.seven_day.as_ref().map(|w| ("7d", w)),
            ],
            other: vec![],
        });
    }
    for (k, w) in &r.additional {
        let (title, period) = k.rsplit_once(" · ").unwrap_or((k, ""));
        if groups.last().is_none_or(|g| g.name != title) {
            groups.push(Group {
                name: title,
                ..Default::default()
            })
        }
        let g = groups.last_mut().unwrap();
        match period {
            "5h" => g.slots[0] = Some((k, w)),
            "7d" => g.slots[1] = Some((k, w)),
            _ => g.other.push((k, w)),
        }
    }
    groups.sort_by_key(|g| !g.name.is_empty() && !g.name.starts_with("Gemini"));
    groups
}
fn model(s: &str) -> String {
    s.trim_end_matches(" Models")
        .trim_end_matches(" models")
        .replace(" and ", "/")
}
pub(super) fn symbol(p: Ink, id: &str) -> El<'static> {
    match id {
        CODEX => p.icon(Icon::Terminal(p.pane), p.fg, 18.),
        CLAUDE => p.icon(Icon::Ray, p.orange, 18.),
        _ => p.icon(Icon::Orbit, p.cyan, 18.),
    }
}
fn quota_color(p: Ink, left: f64) -> Color {
    if left <= 10. {
        p.warn
    } else if left <= 30. {
        p.amber
    } else {
        p.cyan
    }
}
fn usage(w: &Window, include_counts: bool) -> String {
    if w.count_only() {
        format!("{} left", w.count_label().unwrap())
    } else {
        let n = w.used_percent;
        let label = if n > 0. && n < 0.01 {
            "<0.01%".to_owned()
        } else if n > 99.99 && n < 100. {
            ">99.99%".to_owned()
        } else {
            format!(
                "{}%",
                format!("{n:.2}")
                    .trim_end_matches('0')
                    .trim_end_matches('.')
            )
        };
        match w.count_label().filter(|_| include_counts) {
            Some(count) => format!("{count} left · {label} used"),
            None => format!("{label} used"),
        }
    }
}
fn info(w: &Window) -> String {
    let used = usage(w, true);
    let reset = w.resets_at.map_or_else(
        || "Reset not reported".into(),
        |t| format!("Resets {}", local(t)),
    );
    format!("{used}  ·  {reset}")
}
fn cell(
    a: &App,
    p: Ink,
    id: &str,
    key: &str,
    r: &Reading,
    w: Option<&Window>,
    clock: i64,
) -> El<'static> {
    let target = (id.to_owned(), key.to_owned());
    let active = a.quota_hover.as_ref() == Some(&target);
    let body = container(cell_value(p, r, w, clock))
        .width(Fill)
        .center_y(25)
        .padding([0, 3])
        .style(move |_| {
            if active {
                container::Style {
                    background: Some(alpha(p.cyan, if p.light { 0.09 } else { 0.15 }).into()),
                    border: border::rounded(6).width(1.).color(alpha(p.cyan, 0.65)),
                    ..Default::default()
                }
            } else {
                container::Style::default()
            }
        });
    widget::mouse_area(body)
        .on_enter(Msg::QuotaHover(target.clone(), true))
        .on_exit(Msg::QuotaHover(target, false))
        .into()
}
fn cell_value(p: Ink, r: &Reading, w: Option<&Window>, clock: i64) -> El<'static> {
    let Some(w) = w else {
        return text("—")
            .size(13)
            .color(p.sub)
            .width(Fill)
            .align_x(Alignment::End)
            .into();
    };
    if !current(r, w, clock) {
        return text("Expired")
            .size(12)
            .color(p.sub)
            .width(Fill)
            .align_x(Alignment::End)
            .into();
    }
    let n = w.remaining_percent;
    let c = quota_color(p, n);
    let mut line = widget::Row::new().width(Fill).align_y(Alignment::Center);
    if !w.count_only() {
        line = line.push(
            graphic(Meter((n / 100.) as f32, c, p.line))
                .width(Fill)
                .height(4.5),
        )
    }
    let label = if w.count_only() {
        trim(&w.count_label().unwrap(), 9)
    } else {
        pct(n)
    };
    let mut number = text(label)
        .size(13)
        .font(if n <= 10. { bold() } else { regular() })
        .align_x(Alignment::End)
        .color(if n <= 10. { p.warn } else { p.fg });
    number = if w.count_only() {
        number.width(Fill)
    } else {
        number.width(43)
    };
    line.push(number).into()
}
fn label_width(a: &App) -> f32 {
    if a.panel_limit.width < 340. {
        106.
    } else {
        116.
    }
}
pub(super) fn table_height(a: &App, keys: &[String]) -> f32 {
    let mut height = 39.;
    for id in keys {
        height += 29.;
        if let Some(r) = a
            .data
            .get(id)
            .and_then(reading)
            .filter(|r| r.available && r.error.is_none())
        {
            for g in groups(id, &r) {
                if !g.name.is_empty() && g.slots.iter().any(Option::is_some) {
                    height += 26.
                }
                height += 26. * g.other.len() as f32;
            }
        } else {
            height += 22.
        }
    }
    height
}
pub(super) fn table(a: &App, p: Ink, keys: &[String]) -> El<'static> {
    let clock = now();
    let width = label_width(a);
    let header = row![
        text("Quota left").width(width).size(12),
        text("5 hours").width(Fill).size(12).center(),
        Space::with_width(14),
        text("Weekly").width(Fill).size(12).center()
    ]
    .align_y(Alignment::Center);
    let mut body = widget::column![
        container(header)
            .padding([0, 6])
            .center_y(31)
            .style(move |_| container::Style {
                text_color: Some(p.sub),
                ..Default::default()
            }),
        divider(p)
    ];
    for id in keys {
        let mut section = Column::new();
        let title = row![symbol(p, id), text(name(id)).font(bold()).size(13)]
            .spacing(7)
            .align_y(Alignment::Center);
        let r = a.data.get(id).and_then(reading);
        if let Some(r) = r.as_ref().filter(|r| r.available && r.error.is_none()) {
            let groups = groups(id, r);
            if matches!(id.as_str(), AGY | AGY_B) {
                section = section.push(container(title).center_y(29))
            }
            for (i, g) in groups.iter().enumerate() {
                let main = g.name.is_empty();
                if main || g.slots.iter().any(Option::is_some) {
                    let label = if main {
                        row![symbol(p, id), text(name(id)).font(bold()).size(13)]
                            .spacing(7)
                            .align_y(Alignment::Center)
                    } else {
                        row![
                            p.icon(
                                if i + 1 == groups.len() {
                                    Icon::Last
                                } else {
                                    Icon::Branch
                                },
                                p.line,
                                17.
                            ),
                            text(short_name(&model(g.name), 11))
                                .size(12)
                                .shaping(text::Shaping::Advanced)
                                .color(p.sub)
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center)
                    };
                    let [left, right] = [0, 1].map(|i| {
                        let period = ["5h", "7d"][i];
                        let key = if main {
                            period.to_owned()
                        } else {
                            format!("{} · {period}", g.name)
                        };
                        cell(a, p, id, &key, r, g.slots[i].map(|(_, w)| w), clock)
                    });
                    section = section.push(
                        container(
                            row![
                                container(label).width(width),
                                left,
                                Space::with_width(14),
                                right
                            ]
                            .align_y(Alignment::Center),
                        )
                        .center_y(if main { 29 } else { 26 }),
                    );
                }
                for &(k, w) in &g.other {
                    section = section.push(
                        container(
                            row![
                                text(short_name(&compact(k), 17))
                                    .shaping(text::Shaping::Advanced)
                                    .color(p.sub)
                                    .size(12)
                                    .width(Fill),
                                cell(a, p, id, k, r, Some(w), clock)
                            ]
                            .align_y(Alignment::Center),
                        )
                        .center_y(26),
                    )
                }
            }
        } else {
            let message = r.as_ref().map_or("Checking limits…", |r| {
                r.error.as_deref().map_or("No limits reported", issue)
            });
            section = section.push(container(title).center_y(29)).push(
                container(text(message).size(12).color(p.sub))
                    .padding(iced::Padding::default().bottom(6)),
            );
        }
        body = body.push(
            button(container(section).padding([0, 6]))
                .width(Fill)
                .padding(0)
                .on_press(Msg::Detail(Some(id.clone())))
                .style(move |_, state| button::Style {
                    text_color: p.fg,
                    background: (state == button::Status::Pressed)
                        .then(|| alpha(p.cyan, 0.09).into()),
                    border: border::rounded(8),
                    ..Default::default()
                }),
        )
    }
    container(body)
        .padding(iced::Padding {
            left: 6.,
            right: 6.,
            bottom: 7.,
            top: 0.,
        })
        .style(move |_| p.card(None))
        .into()
}
pub(super) fn next(a: &App, keys: &[String]) -> Option<(i64, String)> {
    let clock = now();
    let mut next = None;
    for id in keys.iter().filter(|k| matches_id(k)) {
        let Some(r) = a.data.get(id).and_then(reading) else {
            continue;
        };
        for (label, w) in [("5h", r.five_hour.as_ref()), ("7d", r.seven_day.as_ref())]
            .into_iter()
            .filter_map(|(k, w)| Some((k, w?)))
            .chain(r.additional.iter().map(|(k, w)| (k.as_str(), w)))
        {
            if let Some(t) = w.resets_at
                && current(&r, w, clock)
                && next.as_ref().is_none_or(|(time, _)| t < *time)
            {
                let label = if matches!(id.as_str(), AGY | AGY_B) {
                    format!(
                        "AG-{} · {}",
                        if id == AGY { "A" } else { "B" },
                        compact(label)
                    )
                } else {
                    format!("{} · {label}", name(id))
                };
                next = Some((t, label))
            }
        }
    }
    next
}
pub(super) fn footer(a: &App, p: Ink, keys: &[String]) -> Option<El<'static>> {
    if !keys.iter().any(|k| matches_id(k)) {
        return None;
    }
    if let Some((id, key)) = &a.quota_hover
        && keys.contains(id)
        && let Some(r) = a
            .data
            .get(id)
            .and_then(reading)
            .filter(|r| r.available && r.error.is_none())
    {
        let window = match key.as_str() {
            "5h" => r.five_hour.as_ref(),
            "7d" => r.seven_day.as_ref(),
            _ => r.additional.get(key),
        };
        let label = if matches!(id.as_str(), AGY | AGY_B) {
            pin_label(&pin_key(id, key)?)
        } else {
            format!("{} · {key}", name(id))
        };
        let (used, reset) = match window {
            None => ("Window not reported".to_owned(), None),
            Some(w) if !current(&r, w, now()) => ("Expired · Refresh".to_owned(), None),
            Some(w) => (
                usage(w, false),
                Some(w.resets_at.map_or_else(|| "Not reported".into(), local)),
            ),
        };
        let left = widget::column![
            text(short_name(
                &label,
                if a.panel_limit.width < 340. { 18 } else { 20 }
            ))
            .font(bold())
            .shaping(text::Shaping::Advanced)
            .size(12),
            text(used).color(p.sub).size(12)
        ]
        .width(Fill);
        let mut line = row![left];
        if let Some(reset) = reset {
            line = line.push(
                widget::column![
                    text("Resets · local").color(p.sub).size(12),
                    text(reset).size(12)
                ]
                .align_x(Alignment::End),
            )
        }
        return Some(
            container(line)
                .width(Fill)
                .center_y(31)
                .padding([0, 8])
                .into(),
        );
    }
    let Some((t, label)) = next(a, keys) else {
        let available = keys.iter().filter(|k| matches_id(k)).any(|k| {
            a.data
                .get(k)
                .and_then(reading)
                .is_some_and(|r| r.available && r.error.is_none())
        });
        return Some(
            container(
                text(if available {
                    "Hover a window for usage and reset details"
                } else {
                    "Select a provider to check its source"
                })
                .color(p.sub)
                .size(12),
            )
            .center_y(31)
            .center_x(Fill)
            .into(),
        );
    };
    let time = if a.senders.contains_key(CPU) || a.senders.contains_key(GPU) {
        format!("in {}", countdown(t - now()))
    } else {
        // With only subscription monitors the next sample may be minutes away.
        local(t).chars().take(11).collect()
    };
    let line = row![
        p.icon(Icon::Clock, p.sub, 15.),
        text("Next reset").size(12).color(p.sub),
        text(short_name(
            &label,
            if a.panel_limit.width < 340. { 15 } else { 19 }
        ))
        .shaping(text::Shaping::Advanced)
        .size(12)
        .font(bold())
        .center()
        .width(Fill),
        text(time).size(12)
    ]
    .spacing(6)
    .align_y(Alignment::Center);
    Some(container(line).padding([0, 8]).center_y(31).into())
}

pub(super) fn height(a: &App, id: &str) -> f32 {
    if a.connection.editing(id) {
        return a.connection.height() + 36.;
    }
    let Some(r) = a.data.get(id).and_then(reading).filter(|r| r.available) else {
        return 248.;
    };
    let h = groups(id, &r)
        .iter()
        .map(|g| 46. + 56. * (g.slots.iter().flatten().count() + g.other.len()) as f32)
        .sum::<f32>();
    (h + 142.).min(480.)
}
fn pin_key(id: &str, key: &str) -> Option<String> {
    match id {
        AGY => Some(format!("@agy-a:{key}")),
        AGY_B => Some(format!("@agy-b:{key}")),
        _ if key == "5h" => Some(id.into()),
        _ if key == "7d" => Some(format!("@week:{id}")),
        _ => None,
    }
}
pub(super) fn detail(a: &App, p: Ink, id: &str) -> El<'static> {
    if a.connection.editing(id) {
        return connection::picker(a, id, p);
    }
    let mut body = Column::new().spacing(8);
    if let Some(r) = a.data.get(id).and_then(reading) {
        if let Some(code) = r.error.as_deref() {
            body = body.push(wrap(p, text(issue(code)).size(13).color(p.sub)));
            if code == "token_login" || code.starts_with("control_") {
                body = body.push(
                    text("Check /usage in Claude Code or choose a signed-in profile.")
                        .size(12)
                        .color(p.sub),
                )
            }
        } else {
            let clock = now();
            for g in groups(id, &r) {
                let title = if g.name.is_empty() {
                    name(id)
                } else {
                    model(g.name)
                };
                let mut card = widget::column![
                    row![
                        symbol(p, id),
                        text(title)
                            .size(14)
                            .font(bold())
                            .shaping(text::Shaping::Advanced)
                            .width(Fill),
                        text("Remaining").size(12).color(p.sub)
                    ]
                    .spacing(7)
                    .align_y(Alignment::Center)
                ];
                for (i, (key, w)) in g.slots.into_iter().flatten().chain(g.other).enumerate() {
                    if i > 0 {
                        card = card.push(divider(p))
                    }
                    let label = match key.rsplit_once(" · ").map_or(key, |(_, k)| k) {
                        "5h" => "5 hours",
                        "7d" => "Weekly",
                        other if !key.contains(" · ") && other.len() > 8 => "Pool",
                        other => other,
                    };
                    let mut line = row![text(label.to_owned()).size(13).width(68)]
                        .align_y(Alignment::Center)
                        .spacing(5);
                    if current(&r, w, clock) {
                        let n = w.remaining_percent;
                        if !w.count_only() {
                            line = line.push(
                                graphic(Meter((n / 100.) as f32, quota_color(p, n), p.line))
                                    .width(Fill)
                                    .height(6),
                            )
                        }
                        if w.count_only() {
                            line = line.push(Space::with_width(Fill))
                        }
                        let count = w.count_label().filter(|s| w.count_only() || s.len() <= 16);
                        line = line.push(
                            text(count.unwrap_or_else(|| pct(n)))
                                .size(14)
                                .font(bold())
                                .color(if n <= 10. { p.warn } else { p.fg })
                                .align_x(Alignment::End)
                                .width(if w.remaining_count.is_some() {
                                    Length::Shrink
                                } else {
                                    Length::Fixed(51.)
                                }),
                        );
                        if let Some(k) = pin_key(id, key) {
                            line = line.push(pin(a, p, &k))
                        }
                        card = card.push(container(line).center_y(32)).push(
                            container(text(info(w)).size(12).color(p.sub))
                                .padding(iced::Padding::default().bottom(8)),
                        );
                    } else {
                        card = card.push(
                            container(line.push(text("Expired · Refresh").color(p.sub).size(12)))
                                .center_y(55),
                        )
                    }
                }
                body = body.push(wrap(p, card));
            }
        }
        let source = match r.source.as_str() {
            "agy-usage" => "Antigravity CLI",
            "claude-profile" => "Claude Code · selected profile",
            "claude-control" => "Claude Code · get_usage",
            "claude-usage" => "Claude Code · direct CLI",
            "codex-app-server" => "Codex · direct CLI",
            _ => "Local source",
        };
        let plan = r
            .plan
            .as_deref()
            .map(|v| format!(" · {}", trim(v, 18)))
            .unwrap_or_default();
        body = body.push(wrap(
            p,
            widget::column![
                row![
                    text("Source").size(12).color(p.sub).width(66),
                    text(format!("{source}{plan}"))
                        .font(bold())
                        .size(12)
                        .align_x(Alignment::End)
                        .width(Fill)
                ],
                row![
                    text(if r.error.is_some() {
                        "Last check"
                    } else {
                        "Updated"
                    })
                    .color(p.sub)
                    .size(12)
                    .width(Fill),
                    text(local(r.sampled_at)).font(bold()).size(12)
                ]
            ]
            .spacing(6),
        ))
    } else {
        body = body.push(wrap(p, text("Checking limits…").color(p.sub).size(13)))
    }
    let busy = a.checking.contains(id) || !a.data.contains_key(id);
    let waiting = a.connection.waiting(id);
    let mut actions = row![accounts::chip(
        p,
        if busy { "Checking…" } else { "Refresh" },
        (!busy && waiting.is_none()).then(|| Msg::Action(id.into(), String::new())),
        false
    )]
    .align_y(Alignment::Center)
    .spacing(6);
    if cfg!(unix) && id == CLAUDE {
        actions = actions.push(connection::picker(a, id, p))
    }
    if !busy && let Some(d) = waiting {
        let due = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            + d;
        let time = local((due.as_millis().div_ceil(1000)) as i64);
        actions = actions.push(
            text(format!(
                "After {}",
                time.split_whitespace().last().unwrap_or("—")
            ))
            .size(12)
            .color(p.sub),
        )
    }
    body.push(actions).into()
}
#[test]
fn tiny_and_empty() {
    assert_eq!(pct(0.), "0%");
    assert_eq!(pct(0.01), "<0.1%");
    assert_eq!(pct(0.4), "0.4%");
    assert_eq!(pct(1.), "1%");
    assert_eq!(countdown(0), "Expired");
    assert_eq!(countdown(61), "2m");
}

#[cfg(test)]
mod layout_tests {
    use super::*;
    fn add(a: &mut App, id: &str, values: &[(&str, f64, Option<i64>)]) {
        let (tx, _) = tokio::sync::mpsc::channel(1);
        a.senders.insert(id.into(), tx);
        let mut cards = vec![
            pulsebar_core::metric("Source", "fixture", ""),
            pulsebar_core::metric("Sampled", now(), "unix"),
        ];
        for &(label, used, reset) in values {
            cards.push(Card::ProgressBar {
                label: label.into(),
                used,
                total: 100.,
                unit: "%".into(),
                reset_hint: reset.map(|n| n.to_string()),
            })
        }
        a.data.insert(
            id.into(),
            Snapshot {
                id: id.into(),
                name: name(id),
                summary: String::new(),
                cards,
            },
        );
    }
    #[test]
    fn combined_fits_and_custom_order_survives() {
        let (mut a, _) = boot(std::time::Instant::now());
        let t = now() + 90;
        for id in [CPU, GPU] {
            add(&mut a, id, &[])
        }
        add(&mut a, CODEX, &[("5h", 99.5, Some(t)), ("7d", 0., None)]);
        add(&mut a, CLAUDE, &[("7d", 100., Some(t + 5))]);
        add(
            &mut a,
            AGY,
            &[
                ("Gemini Models · 5h", 0., Some(t + 20)),
                ("Claude and GPT models · 7d", 0., None),
            ],
        );
        assert_eq!(visible(&a), [CPU, GPU, MEM, NET, DISK, CODEX, CLAUDE, AGY]);
        for width in [320., 352., 360.] {
            a.panel_limit.width = width;
            assert_eq!(overview::height(&a), 458.);
        }
        assert_eq!(next(&a, &visible(&a)), Some((t, "Codex · 5h".into())));
        a.config.panel_order = [CLAUDE, NET, CODEX, MEM, AGY, CPU, GPU, DISK]
            .map(String::from)
            .into();
        assert_eq!(visible(&a), a.config.panel_order);
        a.config.panel_hidden = vec![CODEX.into()];
        assert_eq!(next(&a, &visible(&a)), Some((t + 5, "Claude · 7d".into())));
    }
    #[test]
    fn sparse_and_extra_windows_preserve_keys() {
        let (mut a, _) = boot(std::time::Instant::now());
        add(
            &mut a,
            AGY_B,
            &[
                ("Research · 1d", 0., None),
                ("Gemini Models · 7d", 0., None),
                ("Research · 5h", 100., None),
            ],
        );
        let r = reading(&a.data[AGY_B]).unwrap();
        let g = groups(AGY_B, &r);
        assert!(g[0].slots[0].is_none());
        assert_eq!(g[1].other.len(), 1);
        assert_eq!(
            pin_key(AGY_B, g[0].slots[1].unwrap().0).unwrap(),
            "@agy-b:Gemini Models · 7d"
        );
        assert_eq!(next(&a, &visible(&a)), None);
        assert_eq!(model("Claude and GPT models"), "Claude/GPT");
    }
    #[test]
    fn expired_and_failed_readings_never_advertise_a_reset() {
        let (mut a, _) = boot(std::time::Instant::now());
        let t = now();
        add(&mut a, CLAUDE, &[("7d", 0., Some(t))]);
        assert!(next(&a, &visible(&a)).is_none());
        add(&mut a, CLAUDE, &[("7d", 0., Some(t + 600))]);
        let mut r = reading(&a.data[CLAUDE]).unwrap();
        let w = r.seven_day.clone().unwrap();
        assert!(!current(&r, &w, t + 301));
        assert!(current(&r, &w, t + 1));
        r.error = Some("rate_limited".into());
        assert!(!current(&r, &w, t + 1));
        assert_ne!(issue("rate_limited"), issue("login_required"));
        assert_eq!(pct(99.99), ">99%");
        assert_eq!(pct(100.), "100%");
        assert_eq!(pct(0.5), "0.5%");
        for light in [true, false] {
            let p = Ink::new(light);
            assert_eq!(quota_color(p, 0.), p.warn);
            assert_eq!(quota_color(p, 26.), p.amber);
            assert_eq!(quota_color(p, 100.), p.cyan);
            assert_eq!(overview::load_color(p, 100., p.cyan), p.warn);
        }
    }
}
