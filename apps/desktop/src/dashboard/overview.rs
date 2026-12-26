use super::*;

pub(super) fn divider(p: Ink) -> El<'static> {
    iced::widget::horizontal_rule(1)
        .style(move |_| iced::widget::rule::Style {
            color: p.line,
            width: 1,
            radius: 0.into(),
            fill_mode: iced::widget::rule::FillMode::Full,
        })
        .into()
}
pub(super) fn pin(a: &App, p: Ink, key: &str) -> El<'static> {
    let on = a.config.tray.iter().any(|s| s == key);
    action(
        p,
        Icon::Pin,
        if on {
            tr("Unpin")
        } else {
            tr("Pin to menu bar")
        },
        Some(Msg::Tray(key.into())),
        on,
    )
}
pub(super) fn load_color(p: Ink, v: f32, c: Color) -> Color {
    if v >= 90. {
        p.warn
    } else if v >= 80. {
        p.amber
    } else {
        c
    }
}
fn dial(a: &App, p: Ink, key: &str) -> El<'static> {
    let (v, c) = match key {
        CPU => (a.data.get(CPU).and_then(|s| cpu(s).last()).copied(), p.cyan),
        GPU => (a.gpu.last().copied(), p.violet),
        _ => (
            a.data
                .get(CPU)
                .and_then(|s| bar(s, "Memory"))
                .filter(|(_, t, _)| *t > 0.)
                .map(|(u, t, _)| (100. * u / t) as f32),
            p.green,
        ),
    };
    let label = v.map_or_else(|| "—".into(), |n| format!("{n:.0}%"));
    let n = v.unwrap_or_default().clamp(0., 100.);
    let c = load_color(p, n, c);
    // A Stack clips its viewport to the dial bounds, losing the scroll
    // origin needed by Graphic. Keep the value and arc in one frame.
    let ring = graphic(Ring(
        n / 100.,
        c,
        mix(p.pane, c, if p.light { 0.16 } else { 0.22 }),
        Some((label, p.fg)),
    ))
    .width(69)
    .height(69);
    let body = widget::column![ring, text(name(key)).font(regular()).size(13).color(p.fg)]
        .spacing(2)
        .align_x(Alignment::Center);
    clickable(container(body).center_x(Fill).center_y(106), key, p)
}

struct Traffic<'a>(&'a [Vec<f32>; 2], Ink);
impl canvas::Program<Msg> for Traffic<'_> {
    type State = ();
    fn draw(
        &self,
        _: &(),
        r: &Renderer,
        _: &Theme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if diagnostics() {
            eprintln!("Canvas draw")
        }
        let mut f = frame(r, b);
        let h = b.height / 2.;
        let peak = self.0.iter().flatten().copied().fold(1., f32::max);
        let pitch = b.width / 60.;
        f.fill_rectangle(
            Point::new(0., h - 0.25),
            Size::new(b.width, 0.5),
            self.1.line,
        );
        for (i, series) in self.0.iter().enumerate() {
            for (j, &v) in series.iter().rev().take(60).enumerate() {
                if v <= 0. {
                    continue;
                }
                let size = (v / peak * (h - 1.)).max(1.);
                let x = b.width - (j + 1) as f32 * pitch;
                let y = if i == 0 { h - 0.75 - size } else { h + 0.75 };
                f.fill(
                    &Path::rounded_rectangle(
                        Point::new(x, y),
                        Size::new((pitch - 1.).max(1.), size),
                        0.55.into(),
                    ),
                    [self.1.cyan, self.1.orange][i],
                );
            }
        }
        vec![f.into_geometry()]
    }
}
fn network(a: &App, p: Ink) -> El<'_> {
    let mut labels = Column::new().spacing(4);
    for (i, (symbol, c)) in [(Icon::Down, p.cyan), (Icon::Up, p.orange)]
        .into_iter()
        .enumerate()
    {
        let s = a.net[i]
            .last()
            .map_or_else(|| "—".into(), |v| rate(*v, false));
        let (n, u) = s.split_once(' ').unwrap_or((&s, ""));
        labels = labels.push(
            row![
                p.icon(symbol, c, 15.),
                text(n.to_owned())
                    .size(13)
                    .font(bold())
                    .width(41)
                    .align_x(Alignment::End),
                text(u.to_owned()).size(12).color(p.sub)
            ]
            .spacing(4)
            .align_y(Alignment::Center),
        );
    }
    clickable(
        container(
            row![labels, graphic(Traffic(&a.net, p)).height(39).width(Fill)]
                .spacing(10)
                .align_y(Alignment::Center),
        )
        .center_y(50)
        .padding([0, 12]),
        NET,
        p,
    )
}
fn disk(a: &App, p: Ink) -> El<'static> {
    let (n, label) = a
        .data
        .get(CPU)
        .and_then(|s| bar(s, "Disk"))
        .filter(|(_, t, _)| *t > 0.)
        .map_or((0., "—".into()), |(u, t, unit)| {
            let size = |v: f64| {
                if unit == "GiB" && v >= 1024. {
                    format!("{:.1} TiB", v / 1024.)
                } else {
                    format!("{v:.0} {unit}")
                }
            };
            (
                (u / t).clamp(0., 1.) as f32,
                format!("{} / {}", size(u), size(t)),
            )
        });
    clickable(
        container(
            row![
                p.icon(Icon::Disk, p.sub, 16.),
                text(tr("Disk used")).size(12),
                graphic(Meter(n, load_color(p, n * 100., p.green), p.line))
                    .height(4.5)
                    .width(Fill),
                text(label).size(12)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .center_y(32)
        .padding([0, 12]),
        DISK,
        p,
    )
}

#[derive(PartialEq, Eq)]
enum Group {
    System,
    Quota,
    Other,
}
fn group(k: &str) -> Group {
    match k {
        CPU | GPU | MEM | NET | DISK => Group::System,
        _ if is_subscription(k) => Group::Quota,
        _ => Group::Other,
    }
}
fn dials(k: &str) -> bool {
    matches!(k, CPU | GPU | MEM)
}
fn system_rows(keys: &[String]) -> impl Iterator<Item = &[String]> {
    keys.chunk_by(|x, y| dials(x) && dials(y))
}
fn shared(a: &App) -> Option<(f64, f64, &str)> {
    if a.senders.contains_key(CPU) {
        return None;
    }
    a.data.get(GPU).and_then(|s| bar(s, "Unified memory"))
}
fn system<'a>(a: &'a App, p: Ink, keys: &[String]) -> El<'a> {
    let mut body = Column::new();
    for (i, keys) in system_rows(keys).enumerate() {
        if i != 0 {
            body = body.push(container(divider(p)).padding([0, 13]))
        }
        body = match keys[0].as_str() {
            NET => body.push(network(a, p)),
            DISK => body.push(disk(a, p)),
            _ => body.push(widget::Row::with_children(
                keys.iter().map(|k| dial(a, p, k)),
            )),
        };
    }
    if let Some((u, t, unit)) = shared(a) {
        body = body.push(clickable(
            container(capacity(p, "Shared memory", u, t, unit, true)).padding([6, 12]),
            GPU,
            p,
        ))
    }
    container(body)
        .width(Fill)
        .style(move |_| p.card(None))
        .into()
}
fn sections(keys: &[String]) -> impl Iterator<Item = &[String]> {
    keys.chunk_by(|x, y| group(x) == group(y) && group(x) != Group::Other)
}
pub(super) fn height(a: &App) -> f32 {
    let keys = visible(a);
    let mut h = 44.;
    for (i, part) in sections(&keys).enumerate() {
        if i > 0 {
            h += 8.
        }
        h += match group(&part[0]) {
            Group::System => {
                system_rows(part)
                    .enumerate()
                    .map(|(i, k)| {
                        let line = if i == 0 { 0. } else { 1. };
                        line + match k[0].as_str() {
                            NET => 50.,
                            DISK => 32.,
                            _ => 106.,
                        }
                    })
                    .sum::<f32>()
                    + if shared(a).is_some() { 32. } else { 0. }
            }
            Group::Quota => subscriptions::table_height(a, part),
            Group::Other => {
                if a.data.get(&part[0]).is_some_and(|s| s.cards.len() > 3) {
                    164.
                } else {
                    145.
                }
            }
        };
    }
    h += if keys.iter().any(|k| is_subscription(k)) {
        38.
    } else {
        10.
    };
    h.clamp(180., 480.)
}
pub(super) fn overview(a: &App, p: Ink) -> El<'_> {
    let keys = visible(a);
    if keys.is_empty() {
        return container(
            widget::column![
                p.icon(Icon::Pulse, p.cyan, 32.),
                text(if a.senders.is_empty() {
                    tr("No monitors enabled")
                } else {
                    tr("No visible metrics")
                })
                .size(15),
                button(text(tr("Open settings")))
                    .on_press(Msg::Menu("settings".into()))
                    .style(button::text)
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .center_x(Fill)
        .into();
    }
    let mut body = Column::new().spacing(8);
    for part in sections(&keys) {
        let key = &part[0];
        body = body.push(match group(key) {
            Group::System => system(a, p, part),
            Group::Quota => subscriptions::table(a, p, part),
            Group::Other => {
                if let Some(s) = a.data.get(key) {
                    let content = generic(p, s, false, &a.config);
                    if key.starts_with("llm-local/") {
                        content
                    } else {
                        clickable(content, key, p)
                    }
                } else {
                    text(msg("{} · Collecting…", &[&name(key)]))
                        .size(13)
                        .color(p.sub)
                        .into()
                }
            }
        })
    }
    body.into()
}
