use super::*;
pub(super) use pulsebar_plugins_ai::subscriptions::{AGY, AGY_B, CLAUDE, CODEX};
use pulsebar_plugins_ai::subscriptions::{Reading, Window, reading};
pub(super) fn matches_id(id: &str) -> bool {
    id.starts_with("plan/") || matches!(id, AGY | AGY_B | CODEX | CLAUDE)
}
pub(super) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
fn local(t: i64) -> String {
    if !(1..=253402300799).contains(&t) {
        return tr("Unknown").into();
    }
    let time = t as libc::time_t;
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        #[cfg(unix)]
        if libc::localtime_r(&time, &mut tm).is_null() {
            return tr("Unknown").into();
        }
        #[cfg(windows)]
        if libc::localtime_s(&mut tm, &time) != 0 {
            return tr("Unknown").into();
        }
        msg(
            "{}/{} {}",
            &[
                &format!("{:02}", tm.tm_mon + 1),
                &format!("{:02}", tm.tm_mday),
                &format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec),
            ],
        )
    }
}
pub(super) fn local_minute(t: i64) -> String {
    local(t)
        .rsplit_once(':')
        .map_or_else(|| tr("Unknown").into(), |(short, _)| short.to_owned())
}
pub(super) fn countdown(seconds: i64) -> String {
    if seconds <= 0 {
        return tr("Expired").into();
    }
    let m = seconds.saturating_add(59) / 60;
    if m >= 1440 && m % 1440 < 60 {
        msg("{}d", &[&(m / 1440).to_string()])
    } else if m >= 1440 {
        msg(
            "{}d {}h",
            &[&(m / 1440).to_string(), &(m % 1440 / 60).to_string()],
        )
    } else if m % 60 == 0 {
        msg("{}h", &[&(m / 60).to_string()])
    } else if m >= 60 {
        msg("{}h {}m", &[&(m / 60).to_string(), &(m % 60).to_string()])
    } else {
        msg("{}m", &[&m.to_string()])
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
#[derive(Debug, PartialEq)]
pub(super) struct Issue {
    id: String,
    key: String,
    description: String,
    rank: u8,
}
pub(super) fn issues(a: &App, keys: &[String]) -> Vec<Issue> {
    let mut result = vec![];
    let clock = now();
    for id in keys.iter().filter(|k| matches_id(k)) {
        let Some(r) = a.data.get(id).and_then(reading) else {
            continue;
        };
        let mut add = |rank, key: &str, description| {
            result.push(Issue {
                id: id.clone(),
                key: key.into(),
                description,
                rank,
            })
        };
        if let Some(code) = r.error.as_deref() {
            let status = match code {
                "plan_auth"
                | "cli_auth"
                | "login_required"
                | "auth_unavailable"
                | "control_unauthorized" => "Check access",
                "expired" => "Expired",
                "rate_limited" => "Rate limited",
                "no_current_windows" | "no_package" => "No quota data",
                _ => "Unavailable",
            };
            add(2, "", tr(status).to_owned());
            continue;
        }
        for (key, w) in r.windows() {
            if !current(&r, w, clock) {
                add(3, key, tr("Expired").to_owned());
            } else if w.remaining_count == Some(0) || w.remaining_percent == 0. {
                add(
                    0,
                    key,
                    if w.count_only() {
                        msg("{} left", &["0"])
                    } else {
                        msg("{} used", &[&pct(w.used_percent)])
                    },
                )
            } else if w.remaining_percent <= 10. {
                add(1, key, msg("{} used", &[&pct(w.used_percent)]))
            }
        }
    }
    result.sort_by_key(|item| item.rank);
    result
}
fn named(id: &str, content: impl Into<El<'static>>, title: &str) -> El<'static> {
    if title != name(id) {
        home_hint(content, HomeHint::Account(id.to_owned()))
    } else {
        content.into()
    }
}
pub(super) fn summary(a: &App, p: Ink, keys: &[String]) -> Option<El<'static>> {
    let list = issues(a, keys);
    if list.is_empty() {
        return None;
    }
    let pages = list.len().div_ceil(3);
    let page = a.issue_page % pages;
    let mut line = widget::Row::new().align_y(Alignment::Center).spacing(3);
    for (index, item) in list.iter().skip(page * 3).take(3).enumerate() {
        let urgent = index == 0 && page == 0;
        if index > 0 {
            line = line.push(
                container(Space::new(1, 24)).style(move |_| container::Style {
                    background: Some(p.line.into()),
                    ..Default::default()
                }),
            )
        }
        let c = if item.rank < 2 && !p.light {
            rgb(0xffafa6)
        } else if item.rank < 2 {
            p.warn
        } else {
            p.amber
        };
        let title = account_label(a, &item.id);
        let period = item.key.rsplit(" · ").next().unwrap_or_default();
        let state = if pages > 1 && item.description == tr("Check access") {
            tr("Auth issue").into()
        } else if period.is_empty() || (item.rank < 2 && tr(period).chars().count() > 3) {
            item.description.clone()
        } else {
            format!("{} {}", tr(period), item.description)
        };
        let content = widget::column![
            text(title.clone())
                .size(12)
                .color(p.fg)
                .wrapping(iced::widget::text::Wrapping::None),
            strong(short_name(&state, if pages > 1 { 13 } else { 14 }))
                .wrapping(iced::widget::text::Wrapping::None)
                .size(12)
                .color(c)
        ]
        .spacing(2);
        line = line.push(named(
            &item.id,
            button(content)
                .padding([4, 4])
                .width(Fill)
                .on_press(Msg::QuotaFocus(item.id.clone(), item.key.clone()))
                .style(move |_, state| button::Style {
                    background: Some(
                        alpha(
                            c,
                            match state {
                                button::Status::Hovered => 0.11,
                                button::Status::Pressed => 0.14,
                                _ if urgent => 0.08,
                                _ => 0.,
                            },
                        )
                        .into(),
                    ),
                    border: border::rounded(7),
                    ..Default::default()
                }),
            &title,
        ));
    }
    if pages > 1 {
        let last = page + 1 == pages;
        line = line.push(home_hint(
            button(
                row![
                    text(format!("{}/{}", page + 1, pages))
                        .color(p.link)
                        .size(12),
                    p.icon(if last { Icon::Back } else { Icon::Forward }, p.link, 14.)
                ]
                .align_y(Alignment::Center),
            )
            .padding([11, 4])
            .style(button::text)
            .on_press(Msg::MoreIssues((page + 1) % pages)),
            HomeHint::Page,
        ));
    }
    Some(
        container(line)
            .center_y(48)
            .width(Fill)
            .padding([0, 4])
            .style(move |_| p.card(None))
            .into(),
    )
}
fn current(r: &Reading, w: &Window, clock: i64) -> bool {
    r.error.is_none()
        && (0..r.display_lifetime()).contains(&clock.saturating_sub(r.sampled_at))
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
        format!("{} {}", trim(&group, 12), tr(duration))
    }
}
pub(super) fn pin_label(a: &App, key: &str) -> String {
    if let Some((k, id)) = key.strip_prefix("@quota:").and_then(|s| s.split_once(':')) {
        return format!("{} {}", account_label(a, id), tr(k));
    }
    let slot = if source(key) == AGY { "A" } else { "B" };
    let name = key.split_once(':').map_or("", |(_, k)| k);
    format!("AG-{slot} {}", compact(name))
}
pub(super) fn codex_windows(a: &App) -> (bool, bool) {
    a.data
        .get(CODEX)
        .and_then(reading)
        .filter(|r| r.error.is_none())
        .map_or((false, false), |r| {
            (r.five_hour.is_some(), r.seven_day.is_some())
        })
}
pub(super) fn old_week_pin(a: &App) -> bool {
    codex_windows(a) == (false, true) && a.config.tray.iter().any(|s| s == CODEX)
}
pub(super) fn duplicate_pin(a: &App, key: &str) -> bool {
    key == CODEX
        && old_week_pin(a)
        && a.config
            .tray
            .iter()
            .any(|s| s == "@week:codex-subscription")
}
pub(super) fn title(a: &App, key: &str, s: &Snapshot, graph: bool) -> String {
    if let Some((k, _)) = key.strip_prefix("@quota:").and_then(|s| s.split_once(':')) {
        let v = reading(s)
            .and_then(|r| {
                r.windows()
                    .find(|(label, w)| *label == k && current(&r, w, now()))
                    .map(|(_, w)| pct(w.remaining_percent))
            })
            .unwrap_or_else(|| "—".into());
        return format!("{} {v}", pin_label(a, key));
    }
    if matches!(source(key), AGY | AGY_B) {
        let value = reading(s)
            .and_then(|r| {
                let w = r.additional.get(key.split_once(':')?.1)?;
                current(&r, w, now())
                    .then(|| w.count_label().unwrap_or_else(|| pct(w.remaining_percent)))
            })
            .unwrap_or_else(|| "—".into());
        return format!("{} {value}", pin_label(a, key));
    }
    let windows = reading(s);
    if source(key) == CODEX
        && windows
            .as_ref()
            .is_none_or(|r| !r.available || r.error.is_some())
    {
        return "Codex —".into();
    }
    let weekly = key.starts_with("@week:")
        || (key == CODEX
            && windows
                .as_ref()
                .is_some_and(|r| r.five_hour.is_none() && r.seven_day.is_some()));
    let label = format!("{} {}", name(source(key)), if weekly { "7d" } else { "5h" });
    let Some(w) = windows.and_then(|r| {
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
pub(super) use pulsebar_plugins_ai::subscriptions::issue;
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
        if id.starts_with("plan/") && !k.contains(" · ") {
            groups[0].other.push((k, w));
            continue;
        }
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
const NAME_UNITS: usize = 8;
pub(super) fn account_label(a: &App, id: &str) -> String {
    a.plan_labels
        .get(id)
        .cloned()
        .unwrap_or_else(|| short_name(&name(id), NAME_UNITS))
}
// Resolve once per source change, outside sampling and drawing. Even a user
// name identical to a generated abbreviation must keep a unique target.
pub(crate) fn plan_labels(config: &Config) -> BTreeMap<String, String> {
    let mut result = BTreeMap::new();
    let mut used = [CODEX, CLAUDE, AGY, AGY_B]
        .map(name)
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>();
    for source in &config.sources {
        let mut label = compact_plan(&config.sources, &source.name);
        let mut n = 1;
        while !used.insert(label.clone()) {
            label = format!("#{n} {}", short_name(&source.name, 4));
            n += 1;
        }
        result.insert(format!("plan/{}", source.name), label);
    }
    result
}
fn compact_plan(sources: &[Source], full: &str) -> String {
    let budget = NAME_UNITS;
    let compact = |s: &str| short_name(&s.replace(" · ", " "), budget);
    let label = compact(full);
    let mut collisions = sources
        .iter()
        .filter(|s| s.name != full && compact(&s.name) == label);
    if let Some(other) = collisions.next() {
        // Prefer the differing part of a pair over an arbitrary serial number.
        use unicode_segmentation::UnicodeSegmentation;
        let mut parts = full.graphemes(true);
        let mut peer = other.name.graphemes(true);
        while let (Some(left), Some(right)) = (parts.next(), peer.next()) {
            if left != right {
                if collisions.next().is_none()
                    && !left.trim().is_empty()
                    && !right.trim().is_empty()
                {
                    let mut left_units = budget.saturating_sub(4);
                    let prefix: String = full
                        .graphemes(true)
                        .take_while(|g| {
                            let width = if g.is_ascii() { 1 } else { 2 };
                            if width > left_units {
                                return false;
                            }
                            left_units -= width;
                            true
                        })
                        .collect();
                    return format!("{}…{left}", prefix.trim_end_matches([' ', '·']));
                }
                break;
            }
        }
        if let Some(index) = sources.iter().position(|s| s.name == full) {
            return format!(
                "#{} {}",
                index + 1,
                short_name(full, budget.saturating_sub(4))
            );
        }
    }
    label
}
fn row_name(a: &App, id: &str) -> String {
    if id.starts_with("plan/") {
        account_label(a, id)
    } else {
        name(id)
    }
}
pub(super) fn symbol(a: &App, p: Ink, id: &str) -> El<'static> {
    if let Some(name) = id.strip_prefix("plan/") {
        let kind = a
            .config
            .sources
            .iter()
            .find(|s| s.name == name)
            .map_or("", |s| s.kind.as_str());
        let (letter, color) = match kind.split('-').next().unwrap_or_default() {
            "tencent" => ("TC", p.cyan),
            "glm" => ("GL", p.link),
            "kimi" => ("K", p.fg),
            "minimax" => ("MM", p.violet),
            "ark" => ("AR", p.green),
            "bl" => ("BL", p.orange),
            _ => ("·", p.sub),
        };
        return container(
            strong(letter)
                .size(match letter {
                    "MM" => 9,
                    _ if letter.len() == 2 => 10,
                    _ => 12,
                })
                .wrapping(widget::text::Wrapping::None)
                .color(color),
        )
        .center_x(18)
        .center_y(18)
        .style(move |_| container::Style {
            background: Some(alpha(color, 0.14).into()),
            border: border::rounded(5),
            ..Default::default()
        })
        .into();
    }
    match id {
        CODEX => p.icon(
            Icon::Terminal(p.pane),
            if p.light { p.fg } else { alpha(p.fg, 0.83) },
            18.,
        ),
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
fn precise_percent(n: f64) -> String {
    if n > 0. && n < 0.01 {
        "<0.01".to_owned()
    } else if n > 99.99 && n < 100. {
        ">99.99".to_owned()
    } else {
        format!("{n:.2}")
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_owned()
    }
}

fn remaining_label(w: &Window) -> String {
    let value = if w.count_only() {
        w.count_label().unwrap()
    } else {
        format!("{}%", precise_percent(w.remaining_percent))
    };
    msg("{} left", &[&value])
}

fn usage_meter(w: &Window, p: Ink) -> Option<Meter> {
    (!w.count_only()).then(|| {
        Meter(
            (w.used_percent / 100.) as f32,
            quota_color(p, w.remaining_percent),
            p.line,
        )
    })
}

fn detail_quota(w: &Window, p: Ink, source: &str) -> (Option<Meter>, String, String) {
    let reset = w.resets_at.map_or_else(
        || tr("Reset not reported").into(),
        |t| msg("Resets {}", &[&local(t)]),
    );
    let Some(meter) = usage_meter(w, p) else {
        return (None, remaining_label(w), reset);
    };
    let title = msg("{}% used", &[&precise_percent(w.used_percent)]);
    let mut left = format!("{}%", precise_percent(w.remaining_percent));
    if let Some(count) = w
        .count_label()
        .filter(|s| s.len() <= 16 || source != "tencent-coding")
    {
        left.push_str(&format!(" ({count})"));
    }
    let remaining = msg("{} left", &[&left]);
    (Some(meter), title, format!("{remaining}  ·  {reset}"))
}
pub(super) fn targets(a: &App, keys: &[String]) -> Vec<(String, String)> {
    let mut cells = Vec::new();
    for id in keys {
        if let Some(r) = a
            .data
            .get(id)
            .and_then(reading)
            .filter(|r| r.available && r.error.is_none())
        {
            for g in groups(id, &r) {
                for (key, _) in g.slots.into_iter().flatten().chain(g.other) {
                    cells.push((id.clone(), key.to_owned()))
                }
            }
        }
    }
    cells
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
    let focused = a.quota_focus.as_ref() == Some(&target);
    let active = focused || (a.quota_focus.is_none() && a.quota_hover.as_ref() == Some(&target));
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
    let body = if focused {
        body.id(container::Id::new("quota-focus"))
    } else {
        body
    };
    if w.is_none() {
        return body.into();
    }
    widget::mouse_area(body)
        .on_enter(Msg::QuotaHover(target.clone(), true))
        .on_exit(Msg::QuotaHover(target, false))
        .into()
}
fn home_quota(w: &Window, p: Ink) -> (Option<Meter>, String) {
    match usage_meter(w, p) {
        Some(meter) => (Some(meter), pct(w.used_percent)),
        None => (None, msg("{} left", &[&trim(&w.count_label().unwrap(), 6)])),
    }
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
        return text(tr("Expired"))
            .size(12)
            .color(p.sub)
            .width(Fill)
            .align_x(Alignment::End)
            .into();
    }
    let n = w.remaining_percent;
    let mut line = widget::Row::new().width(Fill).align_y(Alignment::Center);
    let (meter, label) = home_quota(w, p);
    if let Some(meter) = meter {
        line = line.push(graphic(meter).width(Fill).height(4.5));
    }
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
// Tall multi-account tables have a small gap below the column labels and
// between providers. Keep the compact layout on short screens and single rows.
fn row_gap(a: &App, keys: &[String]) -> f32 {
    // Only spread out long lists whose primary rows alone occupy at least
    // half the available body. Preserve the fit of shorter mixed dashboards.
    if a.panel_limit.height >= 400.
        && keys.len() as f32 * 29. >= (a.panel_limit.height - BODY_TOP) / 2.
    {
        2.
    } else {
        0.
    }
}
pub(super) fn table_height(a: &App, keys: &[String]) -> f32 {
    let mut height = quota_navigation::HEADER + 7. + row_gap(a, keys) * (keys.len() as f32 + 2.);
    for id in keys {
        height += 29.;
        if id == CODEX && a.config.codex_reset_forecast {
            height += forecast::ROW_HEIGHT;
        }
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
    let show_five = keys.iter().any(|id| {
        a.data.get(id).and_then(reading).is_some_and(|r| {
            r.error.is_none() && groups(id, &r).iter().any(|g| g.slots[0].is_some())
        })
    });
    let mut header = row![text(tr("Quota used")).width(width).size(12)];
    if show_five {
        header = header
            .push(text(tr("5 hours")).width(Fill).size(12).center())
            .push(Space::with_width(14));
    }
    if show_five
        || keys.iter().any(|id| {
            a.data
                .get(id)
                .and_then(reading)
                .is_some_and(|r| r.error.is_none() && r.seven_day.is_some())
        })
    {
        header = header.push(text(tr("Weekly")).width(Fill).size(12).center());
    }
    let header = header.align_y(Alignment::Center);
    let heading = container(widget::column![
        container(header)
            .padding([0, 6])
            .center_y(quota_navigation::HEADER - 1.),
        divider(p)
    ])
    .style(move |_| container::Style {
        background: Some(p.pane.into()),
        border: border::rounded(5),
        text_color: Some(p.sub),
        ..Default::default()
    });
    let gap = row_gap(a, keys);
    let mut body = widget::column![Space::with_height(quota_navigation::HEADER + 2. * gap)];
    for id in keys {
        if gap > 0. {
            body = body.push(Space::with_height(gap));
        }
        let mut section = Column::new();
        let short = row_name(a, id);
        let title = || {
            row![
                symbol(a, p, id),
                named(id, text(short.clone()).size(13), &short)
            ]
            .spacing(7)
            .align_y(Alignment::Center)
        };
        let r = a.data.get(id).and_then(reading);
        if let Some(r) = r.as_ref().filter(|r| r.available && r.error.is_none()) {
            let groups = groups(id, r);
            if matches!(id.as_str(), AGY | AGY_B) {
                section = section.push(container(title()).center_y(29))
            }
            for (i, g) in groups.iter().enumerate() {
                let main = g.name.is_empty();
                if main || g.slots.iter().any(Option::is_some) {
                    let label = if main {
                        title()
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
                            text(short_name(&model(g.name), 11)).size(12).color(p.sub)
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center)
                    };
                    let window_cell = |i: usize| {
                        let period = ["5h", "7d"][i];
                        let key = if main {
                            period.to_owned()
                        } else {
                            format!("{} · {period}", g.name)
                        };
                        cell(a, p, id, &key, r, g.slots[i].map(|(_, w)| w), clock)
                    };
                    let single_week = show_five && id == CODEX && main && g.slots[0].is_none();
                    let label = if single_week {
                        label
                            .spacing(2)
                            .push(text(tr("Weekly")).size(12).color(p.sub))
                    } else {
                        label
                    };
                    let mut line = row![container(label).width(width)];
                    if show_five {
                        if single_week {
                            line = line.push(Space::with_width(Fill));
                        } else {
                            line = line.push(window_cell(0));
                        }
                        line = line.push(Space::with_width(14));
                    }
                    section = section.push(
                        container(line.push(window_cell(1)).align_y(Alignment::Center))
                            .center_y(if main { 29 } else { 26 }),
                    );
                }
                for &(k, w) in &g.other {
                    section = section.push(
                        container(
                            row![
                                p.icon(Icon::Last, alpha(p.sub, 0.7), 17.),
                                Space::with_width(8),
                                text(if id.starts_with("plan/") {
                                    format!(
                                        "{} · {}",
                                        row_name(a, id),
                                        short_name(tr(&compact(k)), 9)
                                    )
                                } else {
                                    short_name(tr(&compact(k)), 17)
                                })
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
            let message = r.as_ref().map_or(tr("Checking limits…"), |r| {
                r.error.as_deref().map_or(tr("No limits reported"), issue)
            });
            section = section.push(container(title()).center_y(29)).push(
                container(text(tr(message)).size(12).color(p.sub))
                    .padding(iced::Padding::default().bottom(6)),
            );
        }
        let focused = a.quota_focus.as_ref().is_some_and(|(key, _)| key == id);
        body = body.push(
            button(container(section).padding([0, 6]))
                .width(Fill)
                .padding(0)
                .on_press(Msg::Detail(Some(id.clone())))
                .style(move |_, state| button::Style {
                    text_color: p.fg,
                    background: (state == button::Status::Pressed)
                        .then(|| alpha(p.cyan, 0.09).into()),
                    border: if focused {
                        border::rounded(8).color(alpha(p.cyan, 0.5)).width(1)
                    } else {
                        border::rounded(8)
                    },
                    ..Default::default()
                }),
        );
        if id == CODEX && a.config.codex_reset_forecast {
            body = body.push(forecast::row(a, p, clock));
        }
    }
    container(El::new(quota_navigation::Table([
        body.into(),
        heading.into(),
    ])))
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
                } else if id.starts_with("plan/") {
                    format!("{} {}", account_label(a, id), tr(label))
                } else {
                    format!("{} · {}", name(id), tr(label))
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
    if let Some((id, key)) = a.quota_focus.as_ref().or(a.quota_hover.as_ref())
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
            pin_label(a, &pin_key(id, key)?)
        } else if id.starts_with("plan/") {
            format!("{} {}", account_label(a, id), tr(key))
        } else {
            format!("{} · {}", name(id), tr(key))
        };
        let (remaining, reset) = match window {
            None => (tr("Window not reported").to_owned(), None),
            Some(w) if !current(&r, w, now()) => (tr("Expired · Refresh").to_owned(), None),
            Some(w) => (
                remaining_label(w),
                Some(
                    w.resets_at
                        .map_or_else(|| tr("Not reported").into(), local_minute),
                ),
            ),
        };
        let left = widget::column![
            strong(short_name(&label, 22)).size(12),
            text(remaining).color(p.sub).size(12)
        ]
        .width(Fill);
        let mut line = row![left];
        if let Some(reset) = reset {
            line = line.push(
                widget::column![
                    text(tr("Resets · local")).color(p.sub).size(12),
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
                    tr("Hover a window for usage and reset details")
                } else {
                    tr("Select a provider to check its source")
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
        msg("in {}", &[&countdown(t - now())])
    } else {
        // With only subscription monitors the next sample may be minutes away.
        local_minute(t)
    };
    let line = row![
        widget::column![
            strong(short_name(&label, 22)).size(12),
            text(tr("Earliest reset")).size(12).color(p.sub)
        ]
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
    let extra = if id == CODEX { forecast::height(a) } else { 0. };
    let Some(r) = a.data.get(id).and_then(reading).filter(|r| r.available) else {
        // Plan errors can include a full account name and an edit action.
        return match id {
            CODEX => 190. + extra,
            CLAUDE => 232.,
            _ if id.starts_with("plan/") => 248.,
            _ => 198.,
        };
    };
    let h = groups(id, &r)
        .iter()
        .map(|g| 46. + 56. * (g.slots.iter().flatten().count() + g.other.len()) as f32)
        .sum::<f32>();
    // A wrapped plan title needs a second line above the window controls.
    // Larger names remain scrollable within the work area.
    let title = id.strip_prefix("plan/").map_or(0., |display| {
        if short_name(display, 26) != display {
            24.
        } else {
            0.
        }
    });
    let omitted_title = if !matches!(id, AGY | AGY_B) && row_name(a, id) == name(id) {
        24.
    } else {
        0.
    };
    (h + 142. + extra + title - omitted_title).min(480.)
}
pub(super) fn pin_key(id: &str, key: &str) -> Option<String> {
    match id {
        _ if id.starts_with("plan/") => Some(format!("@quota:{key}:{id}")),
        AGY => Some(format!("@agy-a:{key}")),
        AGY_B => Some(format!("@agy-b:{key}")),
        _ if key == "5h" => Some(id.into()),
        _ if key == "7d" => Some(format!("@week:{id}")),
        _ => None,
    }
}
fn login_help(id: &str, code: &str) -> Option<&'static str> {
    if !matches!(
        code,
        "login_required" | "auth_unavailable" | "cli_auth" | "no_subscription" | "unsupported_auth"
    ) {
        return None;
    }
    match id {
        CODEX => Some("Run codex login, then refresh."),
        AGY_B => Some("Sign in to agy with profile B, then refresh."),
        AGY => Some("Sign in to agy, then refresh."),
        _ => None,
    }
}
pub(super) fn detail(a: &App, p: Ink, id: &str) -> El<'static> {
    if a.connection.editing(id) {
        return connection::picker(a, id, p);
    }
    // Keep the full button hit area when a long name wraps in a short panel.
    let compact = a.panel_limit.height <= 300. && id.starts_with("plan/");
    let mut body = Column::new().spacing(if compact { 4 } else { 8 });
    let reading = a.data.get(id).and_then(reading);
    if let Some(display) = id.strip_prefix("plan/")
        && reading
            .as_ref()
            .is_none_or(|r| r.error.is_some() || !r.available)
    {
        body = body.push(
            row![
                symbol(a, p, id),
                strong(display.to_owned())
                    .size(14)
                    .wrapping(widget::text::Wrapping::Glyph)
                    .width(Fill)
            ]
            .spacing(7),
        );
    }
    let expired = reading.as_ref().is_some_and(|r| {
        r.error.as_deref() == Some("expired")
            || r.error.is_none() && r.windows().any(|(_, w)| !current(r, w, now()))
    });
    if let Some(r) = reading {
        if let Some(code) = r.error.as_deref() {
            let guidance = login_help(id, code).unwrap_or_else(|| issue(code));
            body = body.push(wrap(p, text(tr(guidance)).size(13).color(p.fg)));
            if let Some(display) = id.strip_prefix("plan/")
                && a.config
                    .sources
                    .iter()
                    .any(|s| s.name == display && pulsebar_plugins_ai::accounts::supported(s))
                && matches!(
                    code,
                    "plan_auth"
                        | "cli_auth"
                        | "invalid_profile_name"
                        | "duplicate_cli"
                        | "cli_failed"
                )
            {
                let compatible = a
                    .editor
                    .as_ref()
                    .is_none_or(|d| d.before.as_ref().is_some_and(|s| s.name == display));
                if compatible {
                    body = body.push(accounts::chip(
                        p,
                        tr("Check account settings"),
                        Some(Msg::Account(account::Event::Edit(Some(display.to_owned())))),
                        true,
                    ));
                } else {
                    body = body.push(
                        text(tr("Finish your draft in General first."))
                            .size(12)
                            .color(p.sub),
                    )
                }
            } else if id == CLAUDE
                && (code == "token_login"
                    || code.starts_with("control_")
                    || matches!(
                        code,
                        "login_required"
                            | "auth_unavailable"
                            | "cli_auth"
                            | "alternate_provider"
                            | "unsupported_auth"
                    ))
            {
                body = body.push(
                    text(tr(
                        "Check /usage in Claude Code or choose a signed-in profile.",
                    ))
                    .size(12)
                    .color(p.sub),
                )
            }
        } else {
            let clock = now();
            let focus = a.focus_window.as_deref();
            let mut sections = groups(id, &r);
            sections.sort_by_key(|g| {
                !g.slots
                    .iter()
                    .flatten()
                    .chain(g.other.iter())
                    .any(|(k, _)| Some(*k) == focus)
            });
            for g in sections {
                let title = if g.name.is_empty() {
                    name(id)
                } else {
                    model(g.name)
                };
                let repeat = g.name.is_empty() && row_name(a, id) == title;
                let mut card = if repeat {
                    Column::new()
                } else {
                    widget::column![
                        row![
                            symbol(a, p, id),
                            strong(title)
                                .wrapping(widget::text::Wrapping::Glyph)
                                .size(14)
                                .width(Fill)
                        ]
                        .spacing(7)
                        .align_y(Alignment::Center)
                    ]
                };
                let mut windows: Vec<_> = g.slots.into_iter().flatten().chain(g.other).collect();
                windows.sort_by_key(|(k, _)| Some(*k) != focus);
                for (i, (key, w)) in windows.into_iter().enumerate() {
                    if i > 0 {
                        card = card.push(divider(p))
                    }
                    let label = match key.rsplit_once(" · ").map_or(key, |(_, k)| k) {
                        "5h" => tr("5 hours"),
                        "7d" => tr("Weekly"),
                        other if !key.contains(" · ") && other.len() > 8 => tr("Pool"),
                        other => tr(other),
                    };
                    let mut line = row![
                        text(label.to_owned())
                            .size(13)
                            .color(if focus == Some(key) { p.link } else { p.fg })
                            .width(if matches!(key, "5h" | "7d") { 56 } else { 68 })
                    ]
                    .align_y(Alignment::Center)
                    .spacing(5);
                    if current(&r, w, clock) {
                        let (meter, title, info) = detail_quota(w, p, &r.source);
                        line = line.push(match meter {
                            Some(meter) => El::new(graphic(meter).width(Fill).height(6)),
                            None => El::new(Space::with_width(Fill)),
                        });
                        line = line.push(
                            strong(title)
                                // Keep the track stable even for ">99.99% used".
                                .width(if w.count_only() {
                                    Length::Shrink
                                } else {
                                    Length::Fixed(96.)
                                })
                                .size(14)
                                .color(if w.remaining_percent <= 10. {
                                    p.warn
                                } else {
                                    p.fg
                                })
                                .align_x(Alignment::End),
                        );
                        if let Some(k) = pin_key(id, key) {
                            let legacy = id == CODEX
                                && key == "7d"
                                && old_week_pin(a)
                                && !duplicate_pin(a, CODEX);
                            line = line.push(pin(a, p, if legacy { CODEX } else { &k }))
                        }
                        card = card.push(container(line).center_y(32)).push(
                            container(text(info).size(12).color(p.sub)).padding(
                                iced::Padding::default().bottom(if compact { 2 } else { 8 }),
                            ),
                        );
                    } else {
                        card = card.push(
                            container(
                                line.push(text(tr("Expired · Refresh")).color(p.sub).size(12)),
                            )
                            .center_y(55),
                        )
                    }
                }
                body = body.push(wrap(p, card));
            }
        }
        let source = match r.source.as_str() {
            "agy-usage" => "Antigravity CLI",
            "claude-profile" => tr("Claude Code · selected profile"),
            "claude-control" => "Claude Code · get_usage",
            "claude-usage" => tr("Claude Code · direct CLI"),
            "codex-app-server" => tr("Codex · direct CLI"),
            "tencent-coding" => tr("Tencent Cloud"),
            _ if id.starts_with("plan/") => &r.source,
            _ => tr("Local source"),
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
                    text(tr("Source")).size(12).color(p.sub).width(66),
                    strong(if r.source == "tencent-coding" {
                        format!("{source} · {}", tr("Experimental"))
                    } else {
                        format!("{source}{plan}")
                    })
                    .size(12)
                    .align_x(Alignment::End)
                    .width(Fill)
                ],
                row![
                    text(if r.error.is_some() {
                        tr("Last check")
                    } else {
                        tr("Updated")
                    })
                    .color(p.sub)
                    .size(12)
                    .width(Fill),
                    strong(local(r.sampled_at)).size(12)
                ]
            ]
            .spacing(6),
        ))
    } else {
        body = body.push(wrap(p, text(tr("Checking limits…")).color(p.sub).size(13)))
    }

    let busy = a.checking.contains(id) || !a.data.contains_key(id);
    let waiting = a.connection.waiting(id);

    let mut actions = row![accounts::chip(
        p,
        if busy {
            tr("Checking…")
        } else {
            tr("Refresh source")
        },
        (!busy && waiting.is_none()).then(|| Msg::Action(id.into(), String::new())),
        expired && !busy && waiting.is_none()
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
            text(msg(
                "After {}",
                &[time.split_whitespace().last().unwrap_or("—")],
            ))
            .size(12)
            .color(p.sub),
        )
    }
    body = body.push(actions);
    if id == CODEX {
        body = body.push(forecast::detail(a, p))
    }
    body.into()
}
#[test]
fn tiny_and_empty() {
    assert_eq!(pct(0.), "0%");
    assert_eq!(pct(0.01), "<0.1%");
    assert_eq!(pct(0.4), "0.4%");
    assert_eq!(pct(1.), "1%");
    assert_eq!(countdown(0), "Expired");
    assert_eq!(countdown(61), "2m");
    assert_eq!(countdown(3599), "1h");
    assert_eq!(countdown(3600), "1h");
    assert_eq!(countdown(3601), "1h 1m");
    assert_eq!(countdown(86400), "1d");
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
    fn home_and_detail_fill_from_unrounded_usage_and_warn_on_remaining() {
        let (mut a, _) = boot(std::time::Instant::now());
        let reset = now() + 300;
        for light in [true, false] {
            let p = Ink::new(light);
            for (used, color) in [
                (0., p.cyan),
                (0.001, p.cyan),
                (69.999, p.cyan),
                (70., p.amber),
                (79., p.amber),
                (79.456, p.amber),
                (89.999, p.amber),
                (90., p.warn),
                (99.999, p.warn),
                (100., p.warn),
            ] {
                add(&mut a, CODEX, &[("7d", used, Some(reset))]);
                let r = reading(&a.data[CODEX]).unwrap();
                assert!(r.five_hour.is_none());
                let w = r.seven_day.unwrap();
                let (home, label) = home_quota(&w, p);
                let (detail, title, info) = detail_quota(&w, p, &r.source);
                for meter in [home.unwrap(), detail.unwrap()] {
                    assert_eq!(meter.0, (used / 100.) as f32);
                    assert_eq!(meter.1, color);
                }
                assert_eq!(label, pct(used));
                if used == 79. {
                    assert_eq!(title, msg("{}% used", &["79"]));
                    assert_eq!(remaining_label(&w), msg("{} left", &["21%"]));
                    assert_eq!(
                        info,
                        format!(
                            "{}  ·  {}",
                            remaining_label(&w),
                            msg("Resets {}", &[&local(reset)])
                        )
                    );
                }
            }
        }
        assert_eq!(precise_percent(0.001), "<0.01");
        assert_eq!(precise_percent(99.999), ">99.99");
    }

    #[test]
    fn count_only_stays_remaining_and_summary_orders_by_exhaustion() {
        let (mut a, _) = boot(std::time::Instant::now());
        add(&mut a, CLAUDE, &[("5h", 90., None), ("7d", 100., None)]);
        let list = issues(&a, &[CLAUDE.into()]);
        assert_eq!(list[0].description, msg("{} used", &["100%"]));
        assert_eq!(list[1].description, msg("{} used", &["90%"]));
        add(&mut a, AGY, &[]);
        a.data.get_mut(AGY).unwrap().cards.push(Card::ProgressBar {
            label: "Gemini · 1d".into(),
            used: 23.,
            total: 0.,
            unit: "remaining_count".into(),
            reset_hint: None,
        });
        let r = reading(&a.data[AGY]).unwrap();
        let w = &r.additional["Gemini · 1d"];
        let p = Ink::new(true);
        let (home, label) = home_quota(w, p);
        let (detail, title, info) = detail_quota(w, p, &r.source);
        assert!(home.is_none() && detail.is_none());
        assert_eq!(label, msg("{} left", &["23"]));
        assert_eq!(label, title);
        assert_eq!(info, tr("Reset not reported"));
    }

    #[test]
    fn title_hints_follow_page_and_restore_keyboard_context() {
        let (mut a, _) = boot(std::time::Instant::now());
        for id in ["plan/东区团队订阅", "plan/B", "plan/C", "plan/D"] {
            add(&mut a, id, &[("7d", 100., None)]);
        }
        let focus = ("plan/东区团队订阅".to_owned(), "7d".to_owned());
        a.quota_focus = Some(focus.clone());
        let account = HomeHint::Account(focus.0.clone());
        let _ = handle(&mut a, Msg::HomeHint(account.clone(), true));
        assert_eq!(home_caption(&a).as_deref(), Some("东区团队订阅"));
        let _ = handle(&mut a, Msg::HomeHint(HomeHint::Page, true));
        let _ = handle(&mut a, Msg::HomeHint(account, false));
        assert_eq!(home_caption(&a).as_deref(), Some("Next page"));
        let _ = handle(&mut a, Msg::MoreIssues(1));
        assert_eq!(home_caption(&a).as_deref(), Some("First page"));
        let _ = handle(&mut a, Msg::HomeHint(HomeHint::Page, false));
        assert_eq!(a.quota_focus, Some(focus));
        assert_eq!(home_caption(&a).as_deref(), Some("东区团队订阅"));
        let _ = handle(&mut a, Msg::HomeHint(HomeHint::Settings, true));
        let _ = handle(&mut a, Msg::Scrolled(12.));
        assert!(a.home_hint.is_none());
        assert_eq!(home_caption(&a).as_deref(), Some("东区团队订阅"));
    }
    #[test]
    fn long_tables_allow_air_only_in_tall_panels() {
        let (mut a, _) = boot(std::time::Instant::now());
        let keys = vec![CLAUDE.to_string(); 12];
        a.panel_limit.height = 300.;
        let compact = table_height(&a, &keys);
        let single = table_height(&a, &keys[..1]);
        a.panel_limit.height = 480.;
        assert_eq!(table_height(&a, &keys[..1]), single);
        assert_eq!(table_height(&a, &keys), compact + 28.);
    }
    #[test]
    fn recovery_is_scoped_to_login_failures() {
        assert!(
            login_help(CODEX, "login_required")
                .unwrap()
                .contains("codex login")
        );
        assert!(
            login_help(AGY_B, "auth_unavailable")
                .unwrap()
                .contains("profile B")
        );
        for id in [CODEX, AGY, AGY_B, CLAUDE, "plan/Team"] {
            assert_eq!(login_help(id, "rate_limited"), None);
        }
        assert_eq!(login_help("plan/Team", "cli_auth"), None);
    }
    #[test]
    fn keyboard_uses_rendered_periods_and_restores_context() {
        let (mut a, _) = boot(std::time::Instant::now());
        add(&mut a, CODEX, &[("7d", 32., None)]);
        add(&mut a, "plan/team", &[("5h", 33., None), ("MCP", 5., None)]);
        assert_eq!(
            targets(&a, &visible(&a)),
            [
                (CODEX.into(), "7d".into()),
                ("plan/team".into(), "5h".into()),
                ("plan/team".into(), "MCP".into())
            ]
        );
        let _ = handle(&mut a, Msg::Account(account::Event::Next(false)));
        assert_eq!(a.quota_focus.as_ref().unwrap().1, "7d");
        let _ = handle(&mut a, Msg::Navigate(true));
        let _ = handle(&mut a, Msg::MoreIssues(1));
        let _ = handle(&mut a, Msg::Scrolled(128.));
        let _ = handle(&mut a, Msg::EnterQuota);
        assert_eq!(a.detail.as_deref(), Some("plan/team"));
        assert_eq!(a.focus_window.as_deref(), Some("MCP"));
        let _ = handle(&mut a, Msg::Account(account::Event::Cancel));
        assert!(!a.in_section());
        assert_eq!(a.issue_page, 1);
        assert_eq!(a.home_scroll.y, 128.);
        assert_eq!(a.quota_focus.as_ref().unwrap().1, "MCP");
        a.home();
        assert!(a.quota_focus.is_none() && a.home_scroll.y == 0. && a.issue_page == 0);
    }
    #[test]
    fn codex_pins_follow_observed_windows_without_rewriting_settings() {
        let (mut a, _) = boot(std::time::Instant::now());
        a.config.tray = vec![CODEX.into()];
        add(&mut a, CODEX, &[("5h", 14., None), ("7d", 32., None)]);
        assert!(legacy_summary(&a).contains("5h"));
        let t = now() + 300;
        add(&mut a, CODEX, &[("7d", 100., Some(t))]);
        assert_eq!(codex_windows(&a), (false, true));
        assert!(legacy_summary(&a).contains("7d"));
        assert_eq!(issues(&a, &visible(&a))[0].key, "7d");
        assert_eq!(next(&a, &visible(&a)), Some((t, "Codex · 7d".into())));
        assert!(a.alerts.observe(&a.config, &a.data[CODEX]).is_empty());
        a.config.tray.push(format!("@week:{CODEX}"));
        assert_eq!(legacy_summary(&a).matches("Codex").count(), 1);
        add(&mut a, CODEX, &[]);
        a.data
            .get_mut(CODEX)
            .unwrap()
            .cards
            .push(warning("Availability", "login_required"));
        assert!(!legacy_summary(&a).contains("5h"));
        assert!(next(&a, &visible(&a)).is_none());
        assert_eq!(a.config.tray.len(), 2);
    }
    #[test]
    fn compact_labels_keep_distinct_targets() {
        for names in [
            ["研发中心华东项目组", "研发中心华南项目组"],
            ["GLM · Research 甲 account", "GLM · Research 乙 account"],
        ] {
            let (mut a, _) = boot(std::time::Instant::now());
            let ids = names.map(|name| format!("plan/{name}"));
            for (name, id) in names.iter().zip(&ids) {
                a.config.sources.push(Source {
                    name: name.to_string(),
                    ..Default::default()
                });
                add(&mut a, id, &[("5h", 100., None)]);
            }
            a.plan_labels = plan_labels(&a.config);
            assert_ne!(account_label(&a, &ids[0]), account_label(&a, &ids[1]));
            for id in &ids {
                let short = row_name(&a, id);
                assert!(pin_label(&a, &pin_key(id, "5h").unwrap()).starts_with(&short));
            }
            let list = issues(&a, &ids);
            assert_eq!(list.len(), names.len());
            for (item, expected) in list.into_iter().zip(names) {
                let _ = handle(&mut a, Msg::QuotaFocus(item.id, item.key));
                assert_eq!(name(a.detail.as_ref().unwrap()), expected);
                assert_eq!(a.focus_window.as_deref(), Some("5h"));
            }
        }
    }
    #[test]
    fn issue_priority_recovery_and_no_fabricated_windows() {
        let (mut a, _) = boot(std::time::Instant::now());
        add(&mut a, "plan/Kimi", &[("5h", 95., None)]);
        add(&mut a, "plan/MiniMax B", &[("7d", 100., None)]);
        add(&mut a, "plan/GLM", &[]);
        a.data
            .get_mut("plan/GLM")
            .unwrap()
            .cards
            .push(warning("Availability", "plan_auth"));
        add(&mut a, "plan/Tencent", &[("5h", 8., Some(now() + 600))]);
        add(&mut a, "plan/expired", &[("5h", 100., Some(now() - 2))]);
        let keys = visible(&a);
        let summary = issues(&a, &keys);
        assert_eq!(
            summary
                .iter()
                .map(|i| (i.id.as_str(), i.key.as_str(), i.rank))
                .collect::<Vec<_>>(),
            [
                ("plan/MiniMax B", "7d", 0),
                ("plan/Kimi", "5h", 1),
                ("plan/GLM", "", 2),
                ("plan/expired", "5h", 3)
            ]
        );
        let original = a.config.tray.clone();
        let _ = handle(
            &mut a,
            Msg::QuotaFocus(summary[0].id.clone(), summary[0].key.clone()),
        );
        assert_eq!(a.detail.as_deref(), Some("plan/MiniMax B"));
        assert_eq!(a.focus_window.as_deref(), Some("7d"));
        a.home();
        assert!(a.focus_window.is_none());
        assert_eq!(a.config.tray, original);
        assert_eq!(visible(&a), keys);
        for k in ["plan/Kimi", "plan/MiniMax B", "plan/GLM", "plan/expired"] {
            add(&mut a, k, &[("7d", 0., None)]);
        }
        assert!(issues(&a, &keys).is_empty());
        assert!(next(&a, &keys).unwrap().1.starts_with("Tencent"));
        a.data.remove("plan/Tencent");
        assert!(issues(&a, &keys).is_empty());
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
            assert_eq!(overview::height(&a), 474.);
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
