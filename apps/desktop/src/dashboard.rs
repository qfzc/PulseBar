mod overview;
pub(crate) mod quota_navigation;
mod tray;
use overview::{divider, overview, pin};
pub(crate) mod connection;
pub(crate) mod forecast;
mod subscriptions;
pub(crate) use subscriptions::plan_labels;
pub(super) fn is_subscription(id: &str) -> bool {
    subscriptions::matches_id(id)
}
use subscriptions::{AGY, AGY_B, CLAUDE, CODEX};
mod accounts;
use super::*;
use iced::font::Weight;
use iced::widget::canvas::{Frame, Path, Stroke};
use iced::widget::text::Shaping;
use iced::widget::{Column, Space, toggler, tooltip};
use iced::widget::{button, canvas, column, container, row};
fn text<'a>(v: impl iced::advanced::text::IntoFragment<'a>) -> widget::Text<'a> {
    styled_text(v, false)
}
fn strong<'a>(v: impl iced::advanced::text::IntoFragment<'a>) -> widget::Text<'a> {
    styled_text(v, true)
}
fn styled_text<'a>(
    v: impl iced::advanced::text::IntoFragment<'a>,
    emphasis: bool,
) -> widget::Text<'a> {
    let content = v.into_fragment();
    let font = label_font(&content, emphasis);
    widget::text(content).font(font).shaping(Shaping::Advanced)
}
fn label_font(content: &str, emphasis: bool) -> Font {
    // cosmic-text 0.12 requires an exact weight match for script fallback.
    // PingFang SC ends at 600. Requesting 700 can split one word across
    // unrelated serif and sans faces, even in the English language picker.
    if cfg!(target_os = "macos") && content.chars().any(is_cjk) {
        return Font {
            weight: if emphasis {
                Weight::Semibold
            } else {
                Weight::Normal
            },
            ..Font::with_name("PingFang SC")
        };
    }
    if emphasis { bold() } else { regular() }
}

fn is_cjk(c: char) -> bool {
    matches!(
        c,
        '\u{3000}'..='\u{303f}' // CJK punctuation
        | '\u{3400}'..='\u{4dbf}'
        | '\u{4e00}'..='\u{9fff}'
        | '\u{f900}'..='\u{faff}'
        | '\u{ff01}'..='\u{ff60}' // Full-width forms
        | '\u{20000}'..='\u{323af}'
    )
}

type El<'a> = Element<'a, Msg>;

const BODY_TOP: f32 = 40.;
const TAB_HEIGHT: f32 = 29.;
const TAB_GAP: f32 = 3.;
#[derive(Clone, Copy)]
struct Ink {
    scroll_top: f32,
    light: bool,
    fg: Color,
    sub: Color,
    green: Color,
    orange: Color,
    amber: Color,
    cyan: Color,
    link: Color,
    violet: Color,
    warn: Color,
    base: Color,
    pane: Color,
    line: Color,
}
fn alpha(c: Color, a: f32) -> Color {
    Color { a, ..c }
}
fn rgb(n: u32) -> Color {
    Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
impl Ink {
    fn new(light: bool) -> Self {
        let pick = |d, l| rgb(if light { l } else { d });
        Self {
            light,
            scroll_top: BODY_TOP,
            fg: pick(0xf6f7fd, 0x1c2234),
            sub: pick(0xbfc1d3, 0x4c526a),
            green: pick(0x51cbb0, 0x18816f),
            orange: pick(0xf59871, 0xc35728),
            amber: pick(0xffbb49, 0x803c00),
            cyan: pick(0x76a8ee, 0x2157ac),
            link: pick(0x95bdff, 0x173d85),
            violet: pick(0xad93f1, 0x7758d7),
            warn: pick(0xff9185, 0x9e2724),
            base: pick(0x20202a, 0xedeef5),
            pane: pick(0x302f3b, 0xffffff),
            line: pick(0x4a495a, 0xd9dce7),
        }
    }
    fn card(self, tint: Option<Color>) -> container::Style {
        container::Style {
            background: Some(
                alpha(
                    tint.unwrap_or(self.pane),
                    if tint.is_some() { 0.08 } else { 0.76 },
                )
                .into(),
            ),
            border: border::rounded(13)
                .width(0.6)
                .color(alpha(Color::WHITE, if self.light { 0.82 } else { 0.09 })),
            ..Default::default()
        }
    }
}
fn regular() -> Font {
    Font {
        weight: Weight::Normal,
        ..bold()
    }
}
fn bold() -> Font {
    Font {
        weight: Weight::Bold,
        family: if cfg!(target_os = "macos") {
            iced::font::Family::Name("Helvetica Neue")
        } else {
            iced::font::Family::SansSerif
        },
        ..Font::DEFAULT
    }
}
#[derive(Clone, Copy)]
enum Icon {
    Terminal(Color),
    Orbit,
    Clock,
    Branch,
    Last,
    Ray,
    Pulse,
    Refresh,
    Gear,
    Back,
    Forward,
    Cpu,
    Gpu,
    Down,
    Up,
    Pin,
    Memory,
    Disk,
    Swap,
    Wallet,
}
struct Symbol(Icon, Color);
impl canvas::Program<Msg> for Symbol {
    type State = ();
    fn draw(
        &self,
        _: &(),
        r: &Renderer,
        _: &Theme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut f = frame(r, b);
        f.scale(b.width / 24.);
        let stroke = Stroke::default()
            .with_color(self.1)
            .with_width(
                if matches!(
                    self.0,
                    Icon::Pin | Icon::Clock | Icon::Disk | Icon::Gear | Icon::Refresh
                ) {
                    1.55
                } else {
                    1.9
                },
            )
            .with_line_cap(canvas::LineCap::Round)
            .with_line_join(canvas::LineJoin::Round);
        let mut line = |points: &[(f32, f32)]| {
            f.stroke(
                &Path::new(|p| {
                    p.move_to(Point::from(points[0]));
                    for &pt in &points[1..] {
                        p.line_to(Point::new(pt.0 + 0.015, pt.1 + 0.015));
                    }
                }),
                stroke,
            )
        };
        use Icon::*;
        match self.0 {
            Terminal(bg) => {
                f.fill(
                    &Path::rounded_rectangle(Point::new(2., 3.5), Size::new(20., 17.), 3.into()),
                    self.1,
                );
                for (a, b) in [
                    ((5., 8.), (9., 11.)),
                    ((9., 11.), (5., 14.)),
                    ((11., 14.), (15., 14.02)),
                ] {
                    f.stroke(&Path::line(a.into(), b.into()), stroke.with_color(bg));
                }
            }
            Orbit => {
                f.stroke(
                    &Path::new(|p| {
                        p.move_to(Point::new(2., 18.));
                        p.bezier_curve_to(
                            Point::new(9., 17.),
                            Point::new(6., 4.),
                            Point::new(12., 4.),
                        );
                        p.bezier_curve_to(
                            Point::new(18., 4.),
                            Point::new(15., 17.),
                            Point::new(22., 18.),
                        );
                    }),
                    stroke.with_width(3.6),
                );
                f.stroke(
                    &Path::line(Point::new(8., 19.), Point::new(16., 19.02)),
                    stroke.with_color(rgb(0x16b79c)).with_width(2.6),
                );
            }
            Clock => {
                line(&[(12., 7.), (12., 12.), (15., 15.)]);
                line(&[(1., 10.), (3., 13.), (6., 10.)]);
                f.stroke(
                    &Path::new(|p| {
                        p.arc(canvas::path::Arc {
                            center: Point::new(12., 12.),
                            radius: 9.,
                            start_angle: Radians(std::f32::consts::PI),
                            end_angle: Radians(8.9),
                        })
                    }),
                    stroke,
                );
            }
            Branch | Last => {
                line(&[(12., -6.), (12., 12.), (22., 12.)]);
                if matches!(self.0, Branch) {
                    line(&[(12., 12.), (12., 30.)])
                }
            }
            Ray => {
                for i in 0..6 {
                    let a = i as f32 * std::f32::consts::PI / 6.;
                    let (x, y) = (9. * a.cos(), 9. * a.sin());
                    line(&[(12. - x, 12. - y), (12. + x, 12. + y)]);
                }
            }
            Pulse => line(&[
                (1., 13.),
                (6., 13.),
                (10., 4.),
                (14., 20.),
                (17., 11.),
                (23., 11.),
            ]),
            Forward => line(&[(9., 5.), (16., 12.), (9., 19.)]),
            Back => line(&[(15., 5.), (8., 12.), (15., 19.)]),
            Refresh => {
                line(&[(20., 4.), (20., 10.), (14., 10.)]);
                f.stroke(
                    &Path::new(|p| {
                        p.arc(canvas::path::Arc {
                            center: Point::new(12., 12.),
                            radius: 8.,
                            start_angle: Radians(0.38),
                            end_angle: Radians(5.94),
                        })
                    }),
                    stroke,
                );
            }
            Gear => {
                for i in 0..8 {
                    let (s, c) = (std::f32::consts::FRAC_PI_4 * i as f32).sin_cos();
                    line(&[
                        (12. + 7.5 * c, 12. + 7.5 * s),
                        (12. + 10. * c, 12. + 10. * s),
                    ])
                }
                for radius in [7.5, 2.6] {
                    f.stroke(&Path::circle(Point::new(12., 12.), radius), stroke)
                }
            }
            Cpu => {
                for n in [9., 15.] {
                    line(&[(n, 2.), (n, 5.)]);
                    line(&[(n, 19.), (n, 22.)]);
                    line(&[(2., n), (5., n)]);
                    line(&[(19., n), (22., n)])
                }
                for n in [5., 9.] {
                    f.stroke(
                        &Path::rectangle(Point::new(n, n), Size::new(24. - 2. * n, 24. - 2. * n)),
                        stroke,
                    );
                }
            }
            Gpu => {
                line(&[(2., 5.), (22., 5.), (22., 18.), (2., 18.), (2., 5.)]);
                line(&[(6., 21.), (14., 21.)]);
                line(&[(16., 9.), (19., 9.)]);
                line(&[(16., 13.), (19., 13.)]);
                f.stroke(&Path::circle(Point::new(9., 11.5), 3.3), stroke);
            }
            Down | Up => {
                let (a, z) = if matches!(self.0, Down) {
                    (4., 20.)
                } else {
                    (20., 4.)
                };
                line(&[(12., a), (12., z)]);
                line(&[(5., 12.), (12., z), (19., 12.)])
            }
            Pin => {
                line(&[
                    (8., 3.),
                    (16., 3.),
                    (15., 10.),
                    (19., 14.),
                    (5., 14.),
                    (9., 10.),
                    (8., 3.),
                ]);
                line(&[(12., 14.), (12., 22.)])
            }
            Memory => {
                line(&[(2., 6.), (22., 6.), (22., 17.), (2., 17.), (2., 6.)]);
                for x in [7., 12., 17.] {
                    line(&[(x, 10.), (x, 13.)]);
                    line(&[(x, 17.), (x, 20.)])
                }
            }
            Disk => {
                line(&[
                    (2., 14.),
                    (6., 5.),
                    (18., 5.),
                    (22., 14.),
                    (22., 20.),
                    (2., 20.),
                    (2., 14.),
                    (22., 14.),
                ]);
                line(&[(16., 17.), (18., 17.)])
            }
            Swap => {
                line(&[(3., 8.), (20., 8.), (16., 4.)]);
                line(&[(21., 16.), (4., 16.), (8., 20.)])
            }
            Wallet => {
                line(&[
                    (20., 7.),
                    (20., 20.),
                    (3., 20.),
                    (3., 6.),
                    (17., 3.),
                    (17., 7.),
                    (3., 7.),
                ]);
                line(&[(21., 11.), (14., 11.), (14., 16.), (21., 16.), (21., 11.)])
            }
        }
        vec![f.into_geometry()]
    }
}
impl Ink {
    fn icon(self, i: Icon, c: Color, size: f32) -> El<'static> {
        Graphic(
            Symbol(i, c),
            Length::Fixed(size),
            Length::Fixed(size),
            self.scroll_top,
        )
        .into()
    }
}
fn icon_button(p: Ink, i: Icon, cmd: Option<Msg>, on: bool) -> El<'static> {
    let color = if on || matches!(i, Icon::Back) {
        p.cyan
    } else if cmd.is_none() {
        alpha(p.sub, 0.5)
    } else {
        p.sub
    };
    button(p.icon(i, color, 18.))
        .padding(6)
        .style(move |_, s| button::Style {
            background: Some(
                alpha(
                    if on { p.cyan } else { p.fg },
                    match s {
                        button::Status::Hovered => 0.07,
                        button::Status::Pressed => 0.16,
                        _ if on => 0.11,
                        _ => 0.,
                    },
                )
                .into(),
            ),
            border: border::rounded(9),
            ..Default::default()
        })
        .on_press_maybe(cmd)
        .into()
}
fn action(p: Ink, i: Icon, label: &'static str, cmd: Option<Msg>, on: bool) -> El<'static> {
    let btn = icon_button(p, i, cmd, on);
    if matches!(i, Icon::Back) {
        return btn;
    }
    tooltip(
        btn,
        text(label).size(12).color(p.fg),
        tooltip::Position::Bottom,
    )
    .gap(3)
    .padding(6)
    .style(move |_| container::Style {
        background: Some(p.pane.into()),
        ..p.card(None)
    })
    .into()
}
struct Chart<'a>(Vec<f32>, Color, &'a [std::time::Instant], bool, Color);
impl canvas::Program<Msg> for Chart<'_> {
    type State = ();
    fn draw(
        &self,
        _: &(),
        r: &Renderer,
        _: &Theme,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if diagnostics() {
            eprintln!("Canvas draw")
        }
        let mut f = frame(r, b);
        let points = &self.0;
        let c = self.1;
        let h = b.height - 6.;
        let w = b.width - 6.;
        for i in 0..4 {
            let y = 23. + (h - 23.) * i as f32 / 3.;
            f.fill_rectangle(Point::new(0., y), Size::new(w, 0.55), alpha(c, 0.17));
        }
        if !points.is_empty() {
            let peak = points
                .iter()
                .copied()
                .fold(if self.3 { 1. } else { 20. }, f32::max);
            let y = |v: f32| h - (h - 29.) * (v / peak).clamp(0., 1.);
            let times = self
                .2
                .get(self.2.len().saturating_sub(points.len())..)
                .unwrap_or_default();
            let xpos = |i: usize| {
                if points.len() <= 1 {
                    return w;
                }
                if times.len() == points.len() {
                    let span = (times[times.len() - 1] - times[0]).as_secs_f32();
                    if span > 0. {
                        return w * (times[i] - times[0]).as_secs_f32() / span;
                    }
                }
                w * i as f32 / (points.len() - 1) as f32
            };
            let last = Point::new(w, y(*points.last().unwrap()));
            if points.len() > 1 && points.iter().all(|v| *v == points[0]) {
                f.fill_rectangle(Point::new(0., last.y - 0.8), Size::new(w, 1.6), c);
            } else if points.len() > 1 {
                let path = |fill| {
                    Path::new(|p| {
                        p.move_to(Point::new(0., y(points[0])));
                        for (i, &v) in points.iter().enumerate().skip(1) {
                            p.line_to(Point::new(xpos(i), y(v)))
                        }
                        if fill {
                            p.line_to(Point::new(w, b.height));
                            p.line_to(Point::new(0., b.height));
                            p.close()
                        }
                    })
                };
                let grad = canvas::gradient::Linear::new(Point::ORIGIN, Point::new(0., b.height))
                    .add_stop(0., alpha(c, 0.20))
                    .add_stop(1., alpha(c, 0.01));
                f.fill(&path(true), canvas::Gradient::Linear(grad));
                f.stroke(
                    &path(false),
                    Stroke::default().with_color(c).with_width(1.8),
                );
            }
            f.fill(&Path::circle(last, 5.5), alpha(c, 0.22));
            f.fill(&Path::circle(last, 2.8), self.4);
            if w > 85.
                && self.2.len() >= points.len()
                && let Some(pos) = cursor.position_in(b)
            {
                let idx = (0..points.len())
                    .min_by(|&i, &j| (xpos(i) - pos.x).abs().total_cmp(&(xpos(j) - pos.x).abs()))
                    .unwrap();
                let x = xpos(idx);
                let age = elapsed_label(times[times.len() - 1] - times[idx]);
                let value = if self.3 {
                    rate(points[idx], false)
                } else {
                    format!("{:.1}%", points[idx])
                };
                f.fill_rectangle(Point::new(x, 0.), Size::new(1., h), alpha(c, 0.7));
                f.fill(&Path::circle(Point::new(x, y(points[idx])), 3.), c);
                let width = if self.3 { 148. } else { 104. };
                let x = (x - width / 2.).clamp(0., (w - width).max(0.));
                f.fill(
                    &Path::rounded_rectangle(Point::new(x, 0.), Size::new(width, 21.), 6.into()),
                    rgb(0x253349),
                );
                f.fill_text(canvas::Text {
                    shaping: Shaping::Advanced,
                    content: format!("{age}   {value}"),
                    position: Point::new(x + width / 2., 3.),
                    horizontal_alignment: iced::alignment::Horizontal::Center,
                    color: Color::WHITE,
                    size: Pixels(12.),
                    font: label_font(&age, true),
                    ..Default::default()
                });
            }
        }
        probe::mark("geometry");
        vec![f.into_geometry()]
    }
}

pub(super) fn load(s: &Snapshot) -> Option<f32> {
    s.cards.iter().find_map(|c| match c {
        Card::MetricValue {
            label, value, unit, ..
        } if label.starts_with("GPU") && (unit == "%" || value.ends_with('%')) => value
            .trim_end_matches('%')
            .parse::<f32>()
            .ok()
            .filter(|v| v.is_finite()),
        _ => None,
    })
}
fn elapsed_label(d: std::time::Duration) -> String {
    let v = d.as_secs_f32();
    if d.is_zero() {
        tr("Latest").into()
    } else if v < 0.1 {
        format!("-{}ms", d.as_millis().max(1))
    } else if v < 10. {
        format!("-{v:.1}s")
    } else if v > 999. {
        format!("-{:.0}m", v / 60.)
    } else {
        format!("-{v:.0}s")
    }
}
fn history_axis(stamps: &[std::time::Instant], count: usize, p: Ink) -> El<'static> {
    let span = stamps
        .len()
        .checked_sub(count)
        .and_then(|i| Some(*stamps.last()? - *stamps.get(i)?));
    match span {
        Some(sec) if !sec.is_zero() => row![
            text(elapsed_label(sec)).size(12).color(p.sub).width(Fill),
            text(elapsed_label(sec / 2))
                .size(12)
                .color(p.sub)
                .width(Fill)
                .center(),
            text(tr("Latest"))
                .size(12)
                .color(p.sub)
                .width(Fill)
                .align_x(Alignment::End)
        ],
        _ => row![
            text(if count == 1 {
                tr("First sample").into()
            } else {
                msg("{} samples", &[&count.to_string()])
            })
            .size(12)
            .color(p.sub)
        ],
    }
    .into()
}
fn hero<'a>(a: &'a App, p: Ink, cpu: bool, pts: &[f32]) -> El<'a> {
    let (title, c) = if cpu {
        (tr("CPU usage"), p.cyan)
    } else {
        (tr("GPU usage"), p.violet)
    };
    let Some(v) = pts.last() else {
        return wrap(
            p,
            text(msg("{} unavailable", &[title])).size(13).color(p.sub),
        );
    };
    let stamps = &a.stamps[usize::from(!cpu)];
    let avg = pts.iter().sum::<f32>() / pts.len() as f32;
    let peak = pts.iter().copied().fold(0., f32::max);
    let stat = |title: &'static str, value: f32, main: bool| {
        column![
            text(title).size(12).color(p.sub),
            strong(format!("{value:.1}%"))
                .size(if main { 25 } else { 17 })
                .color(if main {
                    overview::load_color(p, value, p.fg)
                } else {
                    p.fg
                })
        ]
        .spacing(3)
        .align_x(if main {
            Alignment::Start
        } else {
            Alignment::End
        })
        .width(if main { Length::Fixed(105.) } else { Fill })
    };
    let axis = history_axis(stamps, pts.len(), p);
    wrap(
        p,
        column![
            row![
                stat(title, *v, true),
                stat(tr("Average"), avg, false),
                stat(tr("Peak"), peak, false)
            ],
            graphic(Chart(
                pts.to_vec(),
                c,
                stamps,
                false,
                overview::load_color(p, *v, c)
            ))
            .width(Fill)
            .height(91),
            axis
        ]
        .spacing(3),
    )
}
fn cores<'a>(items: &'a [pulsebar_core::Item], p: Ink) -> El<'a> {
    let mut grid = widget::Row::new().spacing(20);
    for (j, chunk) in items.chunks(items.len().div_ceil(2).max(1)).enumerate() {
        let mut col = Column::new().width(Fill);
        for (i, item) in chunk.iter().enumerate() {
            let n = item
                .badge
                .trim_end_matches('%')
                .parse::<f32>()
                .unwrap_or_default();
            let index = j * items.len().div_ceil(2) + i + 1;
            let line = row![
                text(format!("C{index}")).size(12).color(p.sub).width(27),
                graphic(Meter(n / 100., overview::load_color(p, n, p.cyan), p.line))
                    .height(6)
                    .width(Fill),
                text(&item.badge).size(12).width(38).align_x(Alignment::End)
            ]
            .align_y(Alignment::Center)
            .spacing(3);
            col = col.push(container(line).center_y(27))
        }
        grid = grid.push(col)
    }
    wrap(
        p,
        column![
            row![
                strong(tr("Core activity")).size(13).width(Fill),
                text(if items.len() == 1 {
                    tr("1 core").to_owned()
                } else {
                    msg("{} cores", &[&items.len().to_string()])
                })
                .size(12)
                .color(p.sub)
            ],
            grid
        ]
        .spacing(6),
    )
}
const CPU: &str = "sys-core";
const GPU: &str = "gpu-local";
const MEM: &str = "@memory";
const DISK: &str = "@disk";
const NET: &str = "@network";
pub(super) fn source(key: &str) -> &str {
    match key {
        MEM | DISK | NET => CPU,
        _ if key.starts_with("@quota:") => key[7..].split_once(':').map_or(key, |(_, id)| id),
        _ if key.starts_with("@agy-a:") => AGY,
        _ if key.starts_with("@agy-b:") => AGY_B,
        _ => key
            .strip_prefix("@today:")
            .or_else(|| key.strip_prefix("@week:"))
            .unwrap_or(key),
    }
}
fn name(key: &str) -> String {
    match key {
        AGY => "Antigravity A",
        AGY_B => "Antigravity B",
        CODEX => "Codex",
        CLAUDE => "Claude",
        CPU => "CPU",
        GPU => "GPU",
        MEM => tr("Memory"),
        DISK => tr("Disk"),
        NET => tr("Network"),
        "ai-cli-usage" => tr("Tool usage"),
        _ => {
            return if let Some(id) = key.strip_prefix("@today:") {
                msg("{} · Today", &[&name(id)])
            } else {
                key.split_once('/').map_or(key, |(_, n)| n).into()
            };
        }
    }
    .into()
}
fn friendly(key: &str) -> String {
    match key {
        CPU => tr("System"),
        GPU => tr("Graphics"),
        _ => return name(key),
    }
    .into()
}
fn ids(a: &App) -> Vec<String> {
    let mut v: Vec<_> = a
        .senders
        .keys()
        .chain(a.config.disabled.iter())
        .cloned()
        .collect();
    v.sort();
    v.dedup();
    v
}
pub(super) fn ordered(a: &App) -> Vec<String> {
    let mut v: Vec<_> = [CPU, GPU, MEM, NET, DISK]
        .into_iter()
        .map(str::to_owned)
        .collect();
    let all = ids(a);
    for k in [CODEX, CLAUDE, AGY, AGY_B] {
        if all.iter().any(|x| x == k) {
            v.push(k.into())
        }
    }
    v.extend(all.into_iter().filter(|k| {
        k != CPU && k != GPU && (!subscriptions::matches_id(k) || k.starts_with("plan/"))
    }));
    v.sort_by_key(|k| {
        a.config
            .panel_order
            .iter()
            .position(|i| i == k)
            .unwrap_or(usize::MAX)
    });
    v
}
fn visible(a: &App) -> Vec<String> {
    ordered(a)
        .into_iter()
        .filter(|k| !a.config.panel_hidden.contains(k) && a.senders.contains_key(source(k)))
        .collect()
}
pub(super) fn height(a: &App) -> f32 {
    if a.editing {
        return 554.;
    }
    if a.settings {
        return 480.;
    }
    if let Some(key) = &a.detail {
        return match key.as_str() {
            _ if is_subscription(key) => subscriptions::height(a, key),
            MEM if a
                .data
                .get(CPU)
                .and_then(|s| bar(s, "Swap"))
                .is_some_and(|(_, t, _)| t == 0.) =>
            {
                244.
            }
            MEM => 324.,
            DISK => 211.,
            NET if a.net[0].is_empty() => 202.,
            NET => 382.,
            GPU => 392.,
            CPU => 458.,
            _ if key.starts_with("ai-proxy/") => 226.,
            _ => 480.,
        };
    }
    overview::height(a)
}
pub(super) fn memory_load(s: &Snapshot) -> Option<f32> {
    bar(s, "Memory")
        .filter(|(u, t, _)| *t > 0. && (0.0..=*t).contains(u))
        .map(|(u, t, _)| (100. * u / t) as f32)
}
fn cpu(s: &Snapshot) -> &[f32] {
    s.cards
        .iter()
        .find_map(|c| {
            if let Card::Sparkline { points, label, .. } = c
                && label == "CPU"
            {
                Some(points.as_slice())
            } else {
                None
            }
        })
        .unwrap_or_default()
}
pub(super) fn rates(s: &Snapshot) -> Option<[f32; 2]> {
    s.cards.iter().find_map(|c| {
        if let Card::MetricValue { label, value, .. } = c
            && label == "Down / Up"
        {
            let (d, u) = value.split_once(" / ")?;
            Some([d.parse().ok()?, u.parse().ok()?])
        } else {
            None
        }
    })
}
fn rate(v: f32, short: bool) -> String {
    let (n, unit) = if v >= 1023.5 * 1024. {
        (v / 1048576., "G")
    } else if v >= 1023.5 {
        (v / 1024., "M")
    } else {
        (v, "K")
    };
    let num = if n >= 100. {
        format!("{n:.0}")
    } else {
        format!("{n:.1}")
    };
    if short {
        format!("{num}{unit}")
    } else {
        format!("{num} {unit}iB/s")
    }
}
fn capacity_key(key: &str) -> &'static str {
    if key == MEM { "Memory" } else { "Disk" }
}
fn bar<'a>(s: &'a Snapshot, target: &str) -> Option<(f64, f64, &'a str)> {
    s.cards.iter().find_map(|c| match c {
        Card::ProgressBar {
            label,
            used,
            total,
            unit,
            ..
        } if label == target => Some((*used, *total, unit.as_str())),
        _ => None,
    })
}
fn trim(s: &str, max: usize) -> String {
    if s.chars().count() > max {
        format!("{}…", s.chars().take(max - 1).collect::<String>())
    } else {
        s.into()
    }
}
fn compact_amount(value: &str, unit: &str) -> String {
    let Ok(v) = value.parse::<f64>() else {
        return match value {
            "Unknown" | "Not supplied" | "Awaiting refresh" => "—",
            "Authentication required" => "!401",
            "Access denied" => "!403",
            "Rate limited" => "!429",
            _ => "!",
        }
        .into();
    };
    if !v.is_finite() {
        return "!".into();
    }
    let mut result = if value.len() > 9 {
        format!("{v:.2e}")
    } else {
        value.to_owned()
    };
    if unit == "quota" {
        result.push('Q')
    }
    result
}
fn account_amount(s: &Snapshot, today: bool) -> String {
    for c in &s.cards {
        if let Card::MetricValue {
            label, value, unit, ..
        } = c
        {
            if label == "Unknown" {
                return compact_amount(value, "");
            }
            if (today && label.starts_with("Today")) || (!today && label == "Balance") {
                return compact_amount(value, unit);
            }
        }
    }
    "—".into()
}
fn short_name(value: &str, budget: usize) -> String {
    use unicode_segmentation::UnicodeSegmentation;
    let parts: Vec<_> = value.graphemes(true).collect();
    let width = |g: &&str| if g.is_ascii() { 1 } else { 2 };
    if parts.iter().map(width).sum::<usize>() <= budget {
        return value.to_owned();
    }
    let mut left = budget.saturating_sub(2);
    let mut tail = parts.len();
    while tail > 0 && left >= width(&parts[tail - 1]) + width(&parts[0]) && tail + 2 > parts.len() {
        tail -= 1;
        left -= width(&parts[tail]);
    }
    let head = parts[..tail]
        .iter()
        .take_while(|g| {
            if width(g) > left {
                return false;
            }
            left -= width(g);
            true
        })
        .copied()
        .collect::<String>();
    format!("{}…{}", head.trim_end(), parts[tail..].concat())
}
fn alias(c: &Config, name: &str, budget: usize) -> String {
    let result = short_name(name, budget);
    if c.sources
        .iter()
        .any(|x| x.name != name && short_name(&x.name, budget) == result)
        && let Some(index) = c.sources.iter().position(|x| x.name == name)
    {
        return format!(
            "{}#{}",
            short_name(name, budget.saturating_sub(3)),
            index + 1
        );
    }
    result
}
fn mini(values: &[f32]) -> String {
    let bars: String = values
        .iter()
        .rev()
        .take(6)
        .rev()
        .map(|v| ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][(v.clamp(0., 100.) * 0.079) as usize])
        .collect();
    format!("{bars: >6}")
}
pub(super) use tray::{Display, display as summary};
fn legacy_summary(a: &App) -> String {
    let mut lines = [Vec::new(), Vec::new()];
    let double = a.config.tray.iter().any(|k| k == NET) && a.data.contains_key(CPU);
    // Two charts side by side can exceed the macOS status item's
    // available area. Stack complete readings in the configured order.
    let stack = cfg!(target_os = "macos")
        && a.config.tray.len() == 2
        && (a.config.tray_graphs
            || a.config.tray.iter().any(|key| {
                subscriptions::matches_id(source(key)) || source(key).starts_with("ai-proxy/")
            }));
    for key in &a.config.tray {
        if subscriptions::duplicate_pin(a, key) {
            continue;
        }
        let Some(s) = a.data.get(source(key)) else {
            continue;
        };
        let title = match key.as_str() {
            _ if subscriptions::matches_id(source(key)) => {
                subscriptions::title(a, key, s, a.config.tray_graphs)
            }
            _ if source(key).starts_with("ai-proxy/") => {
                let today = key.starts_with("@today:");
                let amount = account_amount(s, today);
                let sep = if today { " · " } else { " " };
                let limit = if double {
                    7
                } else {
                    7.min(19usize.saturating_sub(sep.chars().count() + amount.chars().count()))
                };
                format!("{}{sep}{amount}", alias(&a.config, &s.name, limit))
            }
            MEM | DISK => {
                let Some((u, t, _)) = bar(s, capacity_key(key)) else {
                    continue;
                };
                let pct = 100. * u / t.max(0.01);
                format!(
                    "{} {pct: >3.0}%{}",
                    if key == MEM { "RAM" } else { tr("Disk") },
                    if a.config.tray_graphs && key == MEM {
                        format!(" {}", mini(&a.memory))
                    } else if a.config.tray_graphs {
                        format!(" {}", mini(&[pct as f32]).trim())
                    } else {
                        String::new()
                    }
                )
            }
            NET => {
                let rates = rates(s);
                for (i, row) in lines.iter_mut().enumerate() {
                    row.push(format!(
                        "{} {: >5}",
                        ["↓", "↑"][i],
                        rates.map(|v| rate(v[i], true)).unwrap_or("—".into())
                    ))
                }
                continue;
            }
            CPU | GPU if a.config.tray_graphs && !double => format!(
                "{} {}",
                status_text(tr(&s.summary)),
                mini(if key == CPU { cpu(s) } else { &a.gpu })
            ),
            GPU => status_text(tr(&s.summary)),
            _ => status_text(&s.summary),
        };
        if double {
            if subscriptions::matches_id(source(key)) {
                let (first, last) = title.split_once(' ').unwrap_or((&title, ""));
                lines[0].push(first.into());
                lines[1].push(last.into());
            } else if a.config.tray_graphs && matches!(key.as_str(), CPU | GPU) {
                lines[0].push(trim(&title, 12));
                let bars = mini(if key == CPU { cpu(s) } else { &a.gpu });
                lines[1].push(format!("  {bars}  "));
            } else {
                let (first, last) = title.rsplit_once(' ').unwrap_or((&title, ""));
                lines[0].push(trim(first, 10));
                lines[1].push(trim(last, 10))
            }
        } else {
            lines[0].push(
                if matches!(source(key), AGY | AGY_B) || source(key).starts_with("ai-proxy/") {
                    title
                } else {
                    trim(&title, 24)
                },
            )
        }
    }
    if double {
        format!("{}\n{}", lines[0].join("  "), lines[1].join("  "))
    } else if stack {
        lines[0].join("\n")
    } else {
        lines[0].join("  ")
    }
}
fn clickable<'a>(content: impl Into<El<'a>>, key: &str, p: Ink) -> El<'a> {
    button(content)
        .on_press(Msg::Detail(Some(key.into())))
        .padding(0)
        .width(Fill)
        .style(move |_, s| button::Style {
            text_color: p.fg,
            background: Some(
                alpha(
                    p.cyan,
                    match s {
                        button::Status::Hovered => 0.07,
                        button::Status::Pressed => 0.17,
                        _ => 0.,
                    },
                )
                .into(),
            ),
            border: border::rounded(9).width(0.6).color(alpha(
                p.cyan,
                if matches!(s, button::Status::Hovered | button::Status::Pressed) {
                    0.20
                } else {
                    0.
                },
            )),
            ..Default::default()
        })
        .into()
}
fn section<'a>(p: Ink, s: &'a str) -> El<'a> {
    strong(s).size(12).color(p.sub).into()
}
fn wrap<'a>(p: Ink, c: impl Into<El<'a>>) -> El<'a> {
    container(c)
        .padding([9, 13])
        .width(Fill)
        .style(move |_| p.card(None))
        .into()
}
struct Ring(f32, Color, Color, Option<(String, Color)>);
impl canvas::Program<Msg> for Ring {
    type State = ();
    fn draw(
        &self,
        _: &(),
        r: &Renderer,
        _: &Theme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut f = frame(r, b);
        let mid = Point::new(b.width / 2., b.height / 2.);
        let stroke = Stroke::default()
            .with_width(b.width * 0.08)
            .with_line_cap(canvas::LineCap::Round);
        f.stroke(
            &Path::circle(mid, b.width * 0.44),
            stroke.with_color(self.2),
        );
        if self.0 > 0. {
            f.stroke(
                &Path::new(|p| {
                    p.arc(canvas::path::Arc {
                        center: mid,
                        radius: b.width * 0.44,
                        start_angle: Radians(-std::f32::consts::FRAC_PI_2),
                        end_angle: Radians(std::f32::consts::TAU * (self.0 - 0.25)),
                    })
                }),
                stroke.with_color(self.1),
            )
        }
        if let Some((label, color)) = &self.3 {
            f.fill_text(canvas::Text {
                content: label.clone(),
                position: Point::new(mid.x, mid.y - 1.5),
                font: bold(),
                size: Pixels(17.),
                color: *color,
                horizontal_alignment: iced::alignment::Horizontal::Center,
                vertical_alignment: iced::alignment::Vertical::Center,
                ..Default::default()
            });
        }
        vec![f.into_geometry()]
    }
}
fn capacity_detail(p: Ink, label: &str, used: f64, total: f64, unit: &str) -> El<'static> {
    if total <= 0. {
        return wrap(
            p,
            row![
                p.icon(
                    match label {
                        "Swap" => Icon::Swap,
                        "Disk" => Icon::Disk,
                        _ => Icon::Memory,
                    },
                    p.sub,
                    16.
                ),
                text(tr(label).to_owned()).size(13).width(Fill),
                text(if label == "Swap" {
                    tr("No allocation")
                } else {
                    tr("Unavailable")
                })
                .size(13)
                .color(p.sub)
            ]
            .align_y(Alignment::Center)
            .spacing(6),
        );
    }
    let ratio = (used / total).clamp(0., 1.) as f32;
    let accent = if label == "Swap" {
        p.violet
    } else {
        overview::load_color(p, ratio * 100., p.green)
    };
    let mut values = Column::new().spacing(7);
    for (key, n) in [
        (tr("Used"), used),
        (tr("Available"), (total - used).max(0.)),
        (tr("Total"), total),
    ] {
        values = values.push(
            row![
                text(key).size(13).color(p.sub).width(Fill),
                text(format!("{n:.2} {unit}"))
                    .font(Font::MONOSPACE)
                    .size(13)
                    .color(p.fg)
            ]
            .align_y(Alignment::Center),
        );
    }

    wrap(
        p,
        column![
            strong(tr(label).to_owned()).size(15).color(p.fg),
            row![
                graphic(Ring(
                    ratio,
                    accent,
                    p.line,
                    Some((format!("{:.0}%", ratio * 100.), p.fg))
                ))
                .width(60)
                .height(60),
                values.width(Fill)
            ]
            .spacing(18)
            .align_y(Alignment::Center)
        ]
        .spacing(12),
    )
}
pub(super) fn shift(order: &mut [String], key: &str, down: bool) -> bool {
    let Some(i) = order.iter().position(|k| k == key) else {
        return false;
    };
    let Some(j) = i
        .checked_add_signed(if down { 1 } else { -1 })
        .filter(|j| *j < order.len())
    else {
        return false;
    };
    order.swap(i, j);
    true
}
fn capacity(p: Ink, title: &str, u: f64, t: f64, unit: &str, localized: bool) -> El<'static> {
    let (i, color) = match title {
        "Disk" => (Icon::Disk, p.cyan),
        "Swap" => (Icon::Swap, p.sub),
        "Unified memory" => (Icon::Gpu, p.violet),
        _ => (Icon::Memory, p.cyan),
    };
    let ratio = (u / t.max(0.01)).clamp(0., 1.) as f32;
    let usage = if localized && title == "Disk" {
        msg("{} {} used", &[&format!("{u:.1}"), unit])
    } else {
        format!("{u:.1} / {t:.1} {unit}")
    };
    row![
        if matches!(title, "Memory" | "Shared memory") {
            graphic(Ring(ratio, color, p.line, None))
                .height(15)
                .width(15)
                .into()
        } else {
            p.icon(i, color, 15.)
        },
        text(if localized { tr(title) } else { title }.to_owned())
            .size(12)
            .width(Fill)
            .color(p.fg),
        text(usage).size(12).font(Font::MONOSPACE).color(p.sub)
    ]
    .spacing(7)
    .align_y(Alignment::Center)
    .height(20)
    .into()
}
struct Meter(f32, Color, Color);
impl canvas::Program<Msg> for Meter {
    type State = ();
    fn draw(
        &self,
        _: &(),
        r: &Renderer,
        _: &Theme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut f = frame(r, b);
        let radius = b.height / 2.;
        for (v, c) in [(1., self.2), (self.0, self.1)] {
            if v > 0. {
                let width = (b.width * v).max(1.);
                f.fill(
                    &Path::rounded_rectangle(
                        Point::ORIGIN,
                        Size::new(width, b.height),
                        radius.min(width / 2.).into(),
                    ),
                    c,
                );
            }
        }
        vec![f.into_geometry()]
    }
}
fn memory_label(label: &str) -> &str {
    if label == "Memory" && pulsebar_plugins_sys::shared_gpu_memory() {
        "Shared memory"
    } else {
        label
    }
}
fn generic<'a>(p: Ink, s: &'a Snapshot, detail: bool, config: &Config) -> El<'a> {
    let account = s.id.starts_with("ai-proxy/");
    let display = |v: &str| pulsebar_core::i18n::card_text(&s.id, v);
    let mut col = column![
        row![
            p.icon(
                if account { Icon::Wallet } else { Icon::Pulse },
                p.violet,
                17.
            ),
            strong(if detail {
                if s.id == GPU {
                    tr(&s.name).to_owned()
                } else {
                    s.name.clone()
                }
            } else {
                alias(config, &s.name, 23)
            })
            .wrapping(iced::widget::text::Wrapping::Glyph)
            .size(14)
            .color(p.fg)
            .width(Fill)
        ]
        .align_y(Alignment::Center)
        .spacing(7)
    ]
    .spacing(7);
    for c in &s.cards {
        match c {
            Card::MetricValue {
                label,
                value,
                unit,
                status,
            } => {
                let muted = !s.id.starts_with("external/")
                    && matches!(value.as_str(), "Unknown" | "Not supplied");
                let v = if muted && !detail {
                    "—".to_owned()
                } else {
                    format!("{} {}", display(value), display(unit))
                        .trim()
                        .to_owned()
                };
                let low = account
                    && label == "Balance"
                    && config
                        .sources
                        .iter()
                        .find(|x| x.name == s.name)
                        .and_then(|x| x.balance_alert)
                        .is_some_and(|limit| {
                            value
                                .parse::<f64>()
                                .is_ok_and(|v| v.is_finite() && v <= limit)
                        });
                let color = if low || !matches!(status, Status::Normal) || label == "Unknown" {
                    p.warn
                } else if muted {
                    p.sub
                } else if label == "Balance" {
                    p.cyan
                } else {
                    p.fg
                };
                let n = if label == "Balance" && v.chars().count() <= 12 {
                    21
                } else {
                    13
                };
                if v.chars().count() > 19 {
                    col = col.push(
                        column![
                            text(display(label)).size(12).color(p.sub),
                            text(v)
                                .wrapping(iced::widget::text::Wrapping::Glyph)
                                .font(Font::MONOSPACE)
                                .size(13)
                                .color(color)
                        ]
                        .spacing(3),
                    );
                    continue;
                }
                col = col.push(
                    row![
                        text(if label == "Unknown" && !s.id.starts_with("external/") {
                            tr("Status").to_owned()
                        } else {
                            display(label)
                        })
                        .size(12)
                        .width(FillPortion(2))
                        .color(p.sub),
                        text(v)
                            .wrapping(iced::widget::text::Wrapping::Glyph)
                            .size(n)
                            .font(Font::MONOSPACE)
                            .color(color)
                            .width(FillPortion(3))
                            .align_x(Alignment::End)
                    ]
                    .align_y(Alignment::Center),
                )
            }
            Card::ProgressBar {
                label,
                used,
                total,
                unit,
                reset_hint,
            } => {
                col = col.push(capacity(
                    p,
                    label,
                    *used,
                    *total,
                    unit,
                    s.id == GPU || s.id == CPU,
                ));
                if s.id == GPU && label == "Unified memory" {
                    col = col.push(
                        text(tr("System memory shared by CPU and GPU"))
                            .size(12)
                            .color(p.sub),
                    );
                }
                if let Some(h) = reset_hint {
                    col = col.push(text(h).size(12).color(p.sub))
                }
            }
            Card::Sparkline {
                label,
                points,
                current_text,
            } => {
                col = col
                    .push(text(format!("{label}  {current_text}")).size(14))
                    .push(
                        graphic(Chart(points.clone(), p.cyan, &[], false, p.cyan))
                            .height(48)
                            .width(Fill),
                    )
            }
            Card::StatusList { items } => {
                for item in items {
                    col = col
                        .push(
                            text(format!("{}  {}", item.title, item.badge))
                                .size(14)
                                .color(p.fg),
                        )
                        .push(text(display(&item.subtitle)).size(12).color(p.sub));
                    if s.id.starts_with("llm-local/")
                        && let Some(id) = &item.action_id
                    {
                        col = col.push(
                            button(text(tr("Unload model")).size(13))
                                .on_press(Msg::Action(s.id.clone(), id.clone())),
                        )
                    }
                }
            }
        }
    }
    wrap(p, col)
}

fn switch(p: Ink, on: bool, msg: Msg) -> El<'static> {
    toggler(on)
        .size(18)
        .on_toggle(move |_| msg.clone())
        .style(move |t, status| {
            let mut s = toggler::default(t, status);
            s.background = if on {
                p.cyan
            } else if p.light {
                rgb(0x65748a)
            } else {
                rgb(0x78879d)
            };
            s.foreground = if on && !p.light { p.base } else { Color::WHITE };
            s
        })
        .into()
}
fn setting(label: impl Into<String>, p: Ink, on: bool, msg: Msg) -> El<'static> {
    row![
        text(short_name(&label.into(), 22))
            .width(Fill)
            .size(14)
            .color(p.fg),
        switch(p, on, msg)
    ]
    .align_y(Alignment::Center)
    .height(26)
    .into()
}
fn picker<T: Copy + PartialEq + 'static>(
    p: Ink,
    current: T,
    options: [(&'static str, T); 3],
    select: fn(T) -> Msg,
) -> El<'static> {
    let mut bar = widget::Row::new().spacing(3);
    for (label, choice) in options {
        let selected = current == choice;
        bar = bar.push(
            button(strong(label).size(13).center().width(Fill))
                .height(26)
                .width(Fill)
                .padding([4, 2])
                .style(move |_, state| {
                    let hover = matches!(state, button::Status::Hovered | button::Status::Pressed);
                    button::Style {
                        text_color: if selected { p.base } else { p.fg },
                        background: Some(
                            if selected {
                                p.cyan
                            } else {
                                alpha(p.fg, if hover { 0.14 } else { 0.05 })
                            }
                            .into(),
                        ),
                        border: border::rounded(8).width(1).color(if hover {
                            p.fg
                        } else {
                            Color::TRANSPARENT
                        }),
                        ..Default::default()
                    }
                })
                .on_press(select(choice)),
        );
    }
    bar.into()
}
fn tabs(a: &App, p: Ink) -> El<'static> {
    let mut tabs = widget::Row::new().spacing(3);
    for (i, title) in [tr("Menu bar"), tr("Overview"), tr("General")]
        .into_iter()
        .enumerate()
    {
        let active = a.tab == i as u8;
        tabs = tabs.push(
            button(styled_text(title, active).size(12).width(Fill).center())
                .width(Fill)
                .height(TAB_HEIGHT)
                .padding([6, 1])
                .on_press(Msg::SettingsTab(i as u8))
                .style(move |_, state| button::Style {
                    text_color: if active { p.fg } else { p.sub },
                    background: Some(
                        alpha(
                            p.fg,
                            if active {
                                0.12
                            } else if state == button::Status::Hovered {
                                0.08
                            } else {
                                0.025
                            },
                        )
                        .into(),
                    ),
                    border: border::rounded(7),
                    ..Default::default()
                }),
        );
    }
    container(tabs).height(TAB_HEIGHT).width(Fill).into()
}
fn settings(a: &App, p: Ink) -> El<'static> {
    let mut col = column![
        section(p, tr("Language")),
        wrap(
            p,
            picker(
                p,
                i18n::preference(&a.config.appearance.language),
                [
                    (tr("System"), "system"),
                    ("简体中文", "zh-CN"),
                    ("English", "en")
                ],
                Msg::Language
            )
        ),
        section(p, tr("Appearance")),
        wrap(
            p,
            column![
                picker(
                    p,
                    a.config.appearance.light,
                    [
                        (tr("System"), None),
                        (tr("Light"), Some(true)),
                        (tr("Dark"), Some(false))
                    ],
                    Msg::SelectTheme
                ),
                setting(
                    tr("Reduce transparency"),
                    p,
                    a.config.appearance.reduce_transparency,
                    Msg::Menu("solid".into())
                )
            ]
            .spacing(7)
        ),
        accounts::list(a, p),
        section(p, tr("Notifications"))
    ]
    .spacing(10);
    let mut notices = Column::new().spacing(8);
    for (key, title, level) in [
        ("cpu", "CPU", a.config.cpu_alert),
        ("alert", "Memory", a.config.memory_alert),
        ("vram", "VRAM", a.config.vram_alert),
    ] {
        if key=="vram" && !a.data.get(GPU).is_some_and(|s|s.cards.iter().any(|c|matches!(c,Card::ProgressBar{label,total,..} if label.ends_with(" VRAM")&& *total>0.))){
        notices=notices.push(text(tr("Dedicated VRAM · unavailable")).size(12).color(p.sub));continue;
        }
        let mut controls = row![text(tr(title)).width(Fill).size(14).color(p.fg)]
            .align_y(Alignment::Center)
            .height(28)
            .spacing(8);
        if let Some(value) = level {
            for (symbol, delta, ok) in [("−", -1, value > 0.), ("+", 1, value < 100.)] {
                controls = controls.push(
                    button(text(symbol).size(14))
                        .padding([2, 7])
                        .style(move |_, st| button::Style {
                            text_color: p.fg,
                            background: Some(
                                alpha(
                                    p.fg,
                                    if st == button::Status::Hovered {
                                        0.19
                                    } else {
                                        0.09
                                    },
                                )
                                .into(),
                            ),
                            border: border::rounded(6),
                            ..Default::default()
                        })
                        .on_press_maybe(ok.then_some(Msg::Adjust(key, delta))),
                );
                if delta < 0 {
                    controls = controls.push(
                        text(format!("{value}%"))
                            .font(Font::MONOSPACE)
                            .size(13)
                            .color(p.fg),
                    )
                }
            }
        } else {
            controls = controls.push(text("90%").size(12).color(p.sub))
        }
        notices = notices.push(controls.push(switch(p, level.is_some(), Msg::Menu(key.into()))))
    }
    col = col.push(wrap(p, notices)).push(section(p, tr("Monitors")));
    let mut monitors = Column::new().spacing(7);
    for key in ids(a) {
        if a.config
            .sources
            .iter()
            .any(|s| pulsebar_plugins_ai::accounts::supported(s) && key == s.account_id())
        {
            continue;
        }
        if subscriptions::matches_id(&key) && a.senders.contains_key(&key) {
            monitors = monitors.push(
                row![
                    button(text(msg("{} · Source", &[&name(&key)])).size(13))
                        .style(button::text)
                        .on_press(Msg::Detail(Some(key.clone()))),
                    Space::with_width(Fill),
                    switch(p, true, Msg::Toggle(key))
                ]
                .align_y(Alignment::Center),
            );
            continue;
        }
        monitors = monitors.push(setting(
            friendly(&key),
            p,
            a.senders.contains_key(&key),
            Msg::Toggle(key),
        ))
    }
    let other = col.push(wrap(p, monitors));
    let col = Column::new().spacing(9);
    if a.tab == 2 {
        return col.push(other).into();
    }

    let tray::Display {
        title: preview,
        omitted,
    } = &a.last_display;
    let omitted = *omitted;
    let mut menu = column![
        container(tray::preview(
            if a.config.tray.is_empty() {
                tr("Icon only").into()
            } else if preview.is_empty() && omitted > 0 {
                tr("Icon only · limited space").into()
            } else if preview.is_empty() {
                tr("Waiting for data").into()
            } else {
                preview.clone()
            },
            p
        ))
        .center_x(Fill)
        .padding([7, 5])
        .style(move |_| container::Style {
            background: Some(alpha(p.fg, 0.07).into()),
            border: border::rounded(8),
            ..Default::default()
        }),
        setting(tr("Mini charts"), p, a.config.tray_graphs, Msg::Graphs)
    ]
    .spacing(2);
    let mut selected_rows = Column::new().spacing(3);
    let mut choices = Vec::<El>::new();
    let mut pins = ordered(a);
    // Missing windows are explanations, never synthetic pin targets.
    let mut unavailable = Vec::new();
    for id in ids(a).into_iter().filter(|id| id.starts_with("plan/")) {
        if let Some(i) = pins.iter().position(|k| k == &id) {
            let r = a
                .data
                .get(&id)
                .and_then(pulsebar_plugins_ai::subscriptions::reading);
            if !r.as_ref().is_some_and(|r| r.available && r.error.is_none()) {
                unavailable.push(id.clone());
                pins.remove(i);
                continue;
            }
            pins.splice(
                i..=i,
                r.iter()
                    .flat_map(|r| r.windows())
                    .filter_map(|(k, _)| subscriptions::pin_key(&id, k)),
            );
        }
    }
    for (id, prefix) in [(AGY, "@agy-a:"), (AGY_B, "@agy-b:")] {
        if let Some(i) = pins.iter().position(|k| k == id) {
            let mut options: Vec<_> = a
                .data
                .get(id)
                .and_then(pulsebar_plugins_ai::subscriptions::reading)
                .into_iter()
                .flat_map(|r| r.additional.into_keys())
                .map(|k| format!("{prefix}{k}"))
                .collect();
            options.sort_by_key(|key| !key[prefix.len()..].starts_with("Gemini"));
            if options.is_empty() {
                unavailable.push(id.to_owned())
            }
            pins.splice(i..=i, options);
        }
    }
    if let Some(i) = pins.iter().position(|k| k == CLAUDE) {
        let reading = a
            .data
            .get(CLAUDE)
            .and_then(pulsebar_plugins_ai::subscriptions::reading);
        let windows = reading
            .iter()
            .filter(|r| r.available && r.error.is_none())
            .flat_map(|r| r.windows())
            .filter_map(|(k, _)| subscriptions::pin_key(CLAUDE, k))
            .collect::<Vec<_>>();
        if windows.is_empty() {
            unavailable.push(CLAUDE.into())
        }
        pins.splice(i..=i, windows);
    }
    let (five, week) = subscriptions::codex_windows(a);
    if let Some(i) = pins.iter().position(|k| k == CODEX) {
        pins.remove(i);
        if !five && !week {
            unavailable.push(CODEX.into())
        }
        if week && !subscriptions::old_week_pin(a) {
            pins.insert(i, format!("@week:{CODEX}"));
        }
        if five {
            pins.insert(i, CODEX.into())
        }
    }
    for id in ids(a).into_iter().filter(|k| k.starts_with("ai-proxy/")) {
        pins.push(format!("@today:{id}"))
    }
    for id in &a.config.tray {
        if !pins.contains(id) {
            pins.push(id.clone())
        }
    }
    pins.sort_by_key(|k| {
        a.config
            .tray
            .iter()
            .position(|v| v == k)
            .unwrap_or(usize::MAX)
    });
    let mut disabled = Vec::<El>::new();
    let mut missing = Vec::<El>::new();
    let mut no_windows = Vec::<El>::new();
    for id in unavailable {
        if a.config.tray.iter().any(|k| source(k) == id) {
            continue;
        }
        let item = container(
            row![
                subscriptions::symbol(a, p, &id),
                text(name(&id))
                    .size(13)
                    .color(p.sub)
                    .wrapping(widget::text::Wrapping::Glyph)
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        )
        .padding([6, 8])
        .into();
        if a.config.disabled.contains(&id) {
            disabled.push(item)
        } else {
            no_windows.push(item)
        }
    }
    let hidden = tray::eligible(a).rev().take(omitted).collect::<Vec<_>>();
    for key in pins {
        let selected = a.config.tray.contains(&key);
        let enabled = selected || a.senders.contains_key(source(&key));
        let label = if source(&key) == CODEX
            && ((!five && !week) || subscriptions::duplicate_pin(a, &key))
        {
            name(CODEX)
        } else if key.starts_with("@quota:") || matches!(source(&key), AGY | AGY_B) {
            subscriptions::pin_label(a, &key)
        } else if subscriptions::matches_id(source(&key)) {
            format!(
                "{} · {}",
                name(source(&key)),
                if key.starts_with("@week:") || (key == CODEX && !five && week) {
                    tr("Weekly")
                } else {
                    tr("5h")
                }
            )
        } else if key.starts_with("ai-proxy/") {
            msg("{} · Balance", &[&name(&key)])
        } else {
            name(&key)
        };
        let label = if let Some(n) = source(&key).strip_prefix("ai-proxy/") {
            format!(
                "{} · {}",
                alias(&a.config, n, 14),
                if key.starts_with("@today:") {
                    tr("Today")
                } else {
                    tr("Balance")
                }
            )
        } else {
            label
        };
        let c = if enabled { p.fg } else { p.sub };
        let mark = if selected {
            tr("Remove")
        } else if enabled {
            "+"
        } else {
            ""
        };
        let symbol = match key.as_str() {
            CPU => p.icon(Icon::Cpu, p.cyan, 16.),
            GPU => p.icon(Icon::Gpu, p.violet, 16.),
            MEM => p.icon(Icon::Memory, p.green, 16.),
            NET => p.icon(Icon::Down, p.cyan, 16.),
            DISK => p.icon(Icon::Disk, p.sub, 16.),
            _ if is_subscription(source(&key)) => subscriptions::symbol(a, p, source(&key)),
            _ => p.icon(Icon::Wallet, p.sub, 16.),
        };
        let label = text(short_name(&label, if selected { 19 } else { 26 }))
            .size(13)
            .width(Fill)
            .color(c);
        let mut title = column![label].width(Fill);
        if selected {
            title = title.push(
                text(if hidden.contains(&key.as_str()) {
                    format!("{} · {}", tray::value(a, &key), tr("Hidden"))
                } else if !a.senders.contains_key(source(&key)) {
                    tr("Disabled").into()
                } else {
                    tray::value(a, &key)
                })
                .size(12)
                .font(Font::MONOSPACE)
                .color(p.sub),
            );
        }
        let content = row![
            symbol,
            title,
            styled_text(mark, !selected)
                .size(12)
                .color(if selected { p.link } else { p.sub })
        ]
        .align_y(Alignment::Center)
        .spacing(6);
        let index = a.config.tray.iter().position(|x| x == &key);
        let up = Msg::MovePin(key.clone(), false);
        let down = Msg::MovePin(key.clone(), true);
        let item = button(content)
            .width(Fill)
            .padding([6, 8])
            .on_press_maybe(enabled.then(|| Msg::Tray(key.clone())))
            .style(move |_, state| button::Style {
                background: Some(
                    alpha(
                        p.cyan,
                        match state {
                            button::Status::Hovered => 0.16,
                            button::Status::Pressed => 0.22,
                            _ if selected => 0.10,
                            _ => 0.,
                        },
                    )
                    .into(),
                ),
                border: border::rounded(7),
                ..Default::default()
            });
        if selected && a.config.tray.len() == 1 {
            selected_rows = selected_rows.push(item)
        } else if let Some(i) = index {
            selected_rows = selected_rows.push(
                row![
                    item,
                    action(
                        p,
                        Icon::Up,
                        tr("Move earlier"),
                        (i > 0).then_some(up),
                        false
                    ),
                    action(
                        p,
                        Icon::Down,
                        tr("Move later"),
                        (i + 1 < a.config.tray.len()).then_some(down),
                        false
                    )
                ]
                .align_y(Alignment::Center),
            )
        } else if a.config.disabled.iter().any(|id| id == source(&key)) {
            disabled.push(item.into())
        } else if !enabled {
            missing.push(item.into())
        } else {
            choices.push(item.into())
        }
    }
    if a.tab == 0 {
        if omitted > 0 {
            menu = menu.push(
                text(msg("Menu bar full · {} hidden", &[&omitted.to_string()]))
                    .size(12)
                    .color(p.sub),
            )
        }

        if let Some((key, _)) = &a.undo_pin
            && !a.config.tray.contains(key)
        {
            menu = menu.push(
                button(text(tr("Undo removal")).size(13).color(p.link))
                    .style(button::text)
                    .on_press(Msg::UndoPin),
            );
        }
        if !a.config.tray.is_empty() {
            menu = menu.push(selected_rows)
        }
        let mut content = col
            .push(section(p, tr("Menu bar preview")))
            .push(wrap(p, menu));
        for (label, items) in [
            ("Available readings", choices),
            ("No windows · Check source in Overview", no_windows),
            ("Disabled · Enable in General", disabled),
            ("Unavailable · Check sources in General", missing),
        ] {
            if !items.is_empty() {
                content = content
                    .push(section(p, tr(label)))
                    .push(wrap(p, Column::with_children(items).spacing(2)))
            }
        }
        return content.into();
    }
    let col = col.push(section(p, tr("Show and reorder metrics")));
    let mut order = Column::new().spacing(4);
    let keys = ordered(a);
    let count = keys.len();
    for (index, k) in keys.into_iter().enumerate() {
        order = order.push(
            row![
                text(alias(&a.config, &name(&k), 15))
                    .width(Fill)
                    .size(13)
                    .color(p.fg),
                action(
                    p,
                    Icon::Up,
                    tr("Move up"),
                    (index > 0).then(|| Msg::MoveRow(k.clone(), false)),
                    false
                ),
                action(
                    p,
                    Icon::Down,
                    tr("Move down"),
                    (index + 1 < count).then(|| Msg::MoveRow(k.clone(), true)),
                    false
                ),
                switch(p, !a.config.panel_hidden.contains(&k), Msg::Panel(k))
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        )
    }
    col.push(wrap(p, order)).into()
}
fn detail<'a>(a: &'a App, k: &str, p: Ink) -> El<'a> {
    if subscriptions::matches_id(k) {
        return subscriptions::detail(a, p, k);
    }
    let Some(s) = a.data.get(source(k)) else {
        return text(tr("Monitor unavailable")).color(p.sub).into();
    };
    let mut col = Column::new().spacing(7);
    match k {
        CPU | GPU => {
            let pts = if k == CPU { cpu(s) } else { &a.gpu };
            col = col.push(hero(a, p, k == CPU, pts));
            if k == CPU {
                for card in &s.cards {
                    if let Card::StatusList { items } = card
                        && !items.is_empty()
                    {
                        col = col.push(cores(items, p))
                    }
                }
            } else {
                col = col.push(generic(p, s, true, &a.config))
            }
        }
        NET => {
            for i in 0..2 {
                let pts = &a.net[i];
                let c = [p.cyan, overview::upload(p)][i];
                let title = row![
                    p.icon([Icon::Down, Icon::Up][i], c, 17.),
                    text([tr("Download"), tr("Upload")][i])
                        .size(13)
                        .color(p.sub)
                        .width(Fill),
                    strong(
                        pts.last()
                            .map_or_else(|| tr("Waiting for data").into(), |v| rate(*v, false))
                    )
                    .size(if pts.is_empty() { 13 } else { 19 })
                    .color(p.fg)
                ]
                .spacing(6)
                .align_y(Alignment::Center);
                let mut card = column![title].spacing(4);
                if !pts.is_empty() {
                    card = card
                        .push(
                            graphic(Chart(pts.clone(), c, &a.stamps[0], true, c))
                                .height(79)
                                .width(Fill),
                        )
                        .push(history_axis(&a.stamps[0], pts.len(), p));
                }
                col = col.push(wrap(p, card))
            }
        }
        MEM | DISK => {
            let mut empty = true;
            for label in if k == MEM {
                vec!["Memory", "Swap"]
            } else {
                vec!["Disk"]
            } {
                if let Some((u, t, unit)) = bar(s, label) {
                    empty = false;
                    col = col.push(capacity_detail(p, memory_label(label), u, t, unit));
                }
            }
            if empty {
                col = col.push(wrap(
                    p,
                    text(tr("Capacity unavailable")).size(13).color(p.sub),
                ))
            }
        }
        _ => col = col.push(generic(p, s, true, &a.config)),
    }
    if matches!(k, CPU | GPU | NET | DISK | MEM) {
        let on = a.config.tray.iter().any(|s| s == k);
        let c = p.link;
        col = col.push(
            button(
                row![
                    p.icon(Icon::Pin, c, 16.),
                    strong(if on {
                        tr("Unpin from menu bar")
                    } else {
                        tr("Pin to menu bar")
                    })
                    .size(12)
                    .color(c)
                ]
                .align_y(Alignment::Center)
                .spacing(6),
            )
            .padding([4, 8])
            .style(button::text)
            .on_press(Msg::Tray(k.into())),
        )
    }
    col.into()
}

// Reserve both header buttons and one full ellipsis. Count non-ASCII
// characters conservatively because fallback fonts can use full-width glyphs.
fn detail_title(c: &Config, title: &str, width: f32) -> String {
    alias(c, title, if width < 340. { 14 } else { 16 })
}
// The fixed title is the only hint surface on the overview. Floating labels
// can obscure the next metric or the usage preview in a short panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HomeHint {
    Account(String),
    Page,
    Pins,
    Refresh,
    Settings,
    History(&'static str),
}
fn home_hint<'a>(content: impl Into<El<'a>>, hint: HomeHint) -> El<'a> {
    widget::mouse_area(content)
        .on_enter(Msg::HomeHint(hint.clone(), true))
        .on_exit(Msg::HomeHint(hint, false))
        .into()
}
fn home_caption(a: &App) -> Option<String> {
    if a.in_section() {
        return None;
    }
    match &a.home_hint {
        Some(HomeHint::Account(id)) => Some(name(id)),
        Some(HomeHint::Page) => {
            // The pointer can remain on the same button when its direction changes.
            let pages = subscriptions::issues(a, &visible(a)).len().div_ceil(3);
            (pages > 1).then(|| {
                tr(if a.issue_page % pages + 1 == pages {
                    "First page"
                } else {
                    "Next page"
                })
                .to_owned()
            })
        }
        Some(HomeHint::Pins) => Some(tr("Menu bar full\nManage pins").into()),
        Some(HomeHint::Refresh) => Some(
            tr(if a.checking.is_empty() {
                "Refresh all"
            } else {
                "Checking…"
            })
            .into(),
        ),
        Some(HomeHint::Settings) => Some(tr("Settings").into()),
        Some(HomeHint::History(_)) => Some(tr("Collecting history…").into()),
        None => a
            .quota_focus
            .as_ref()
            .and_then(|(id, _)| id.strip_prefix("plan/").map(str::to_owned)),
    }
}
pub(super) fn view(a: &App, _: window::Id) -> El<'_> {
    if diagnostic("--blank") {
        return Space::new(Fill, Fill).into();
    }
    if diagnostic("--text") {
        return text("PulseBar").into();
    }
    let p = Ink::new(a.config.appearance.light.unwrap_or(a.system_light));
    let sub = a.settings || a.detail.is_some();
    let caption = home_caption(a);
    let show_name = matches!(a.home_hint, Some(HomeHint::Account(_)))
        || (a.home_hint.is_none() && caption.is_some());
    let title = if let Some(d) = a.editor.as_ref().filter(|_| a.editing) {
        if d.before.is_some() {
            tr("Edit account").into()
        } else {
            tr("Add account").into()
        }
    } else if a.settings {
        tr("Settings").into()
    } else if let Some(k) = &a.detail {
        if k.starts_with("plan/") {
            subscriptions::account_label(a, k)
        } else {
            detail_title(&a.config, &name(k), a.panel_limit.width)
        }
    } else {
        caption.as_deref().unwrap_or("PulseBar").to_owned()
    };
    let choosing = a.detail.as_ref().is_some_and(|id| a.connection.editing(id));
    let mut header = row![
        if sub {
            action(
                p,
                Icon::Back,
                if a.editing {
                    tr("Cancel")
                } else {
                    tr("Back to overview")
                },
                Some(if a.editing || choosing {
                    Msg::Account(account::Event::Cancel)
                } else {
                    Msg::Back
                }),
                false,
            )
        } else {
            p.icon(Icon::Pulse, p.cyan, 21.)
        },
        strong(title)
            .size(if caption.is_some() { 12 } else { 14 })
            .width(Fill)
            .wrapping(widget::text::Wrapping::Glyph)
            .color(p.fg)
    ]
    .align_y(Alignment::Center)
    .spacing(7);
    if let Some(d) = a.editor.as_ref().filter(|_| a.editing) {
        header = header.push(accounts::save(p, d, d.conflict(&a.config) || a.error))
    }
    if !show_name && !sub && !a.config.tray.is_empty() {
        let hidden = a.last_display.omitted;
        if hidden > 0 {
            header = header.push(home_hint(
                button(
                    row![
                        p.icon(Icon::Pin, p.link, 14.),
                        text(msg("{} hidden", &[&hidden.to_string()]))
                            .size(12)
                            .color(p.link)
                    ]
                    .spacing(3)
                    .align_y(Alignment::Center),
                )
                .padding([6, 7])
                .on_press(Msg::AllPins)
                .style(move |_, state| button::Style {
                    border: border::rounded(8),
                    background: Some(
                        alpha(
                            p.cyan,
                            if state == button::Status::Hovered {
                                0.16
                            } else {
                                0.08
                            },
                        )
                        .into(),
                    ),
                    ..Default::default()
                }),
                HomeHint::Pins,
            ));
        }
    }
    if !sub {
        header = header
            .push(home_hint(
                icon_button(
                    p,
                    Icon::Refresh,
                    Some(Msg::Menu("refresh".into())),
                    !a.checking.is_empty(),
                ),
                HomeHint::Refresh,
            ))
            .push(home_hint(
                icon_button(p, Icon::Gear, Some(Msg::Menu("settings".into())), false),
                HomeHint::Settings,
            ))
    } else if !a.settings && !a.editing {
        header = header.push(action(
            p,
            Icon::Gear,
            tr("Settings"),
            Some(Msg::Menu("settings".into())),
            false,
        ))
    }
    if !a.editing
        && let Some(k) = &a.detail
        && !is_subscription(k)
    {
        let id = source(k);
        let busy = a.checking.contains(id);
        header = header.push(action(
            p,
            Icon::Refresh,
            tr("Refresh source"),
            (!busy).then(|| Msg::Action(id.to_owned(), String::new())),
            busy,
        ));
    }
    let mut root = column![container(header.height(30)).padding([0, 7])].spacing(TAB_GAP);
    let show_tabs = a.settings && !a.editing;
    if show_tabs {
        root = root.push(tabs(a, p));
    }

    let mut content = Column::new().spacing(8);
    if a.error || a.save_error {
        content = content.push(
            text(if a.error {
                tr("Invalid configuration · using last valid settings")
            } else {
                tr("Could not save settings. Check file permissions.")
            })
            .size(12)
            .color(p.warn),
        )
    }
    if !a.settings
        && !a.editing
        && a.detail
            .as_ref()
            .map_or(!a.refresh_failed.is_empty(), |id| {
                a.refresh_failed.contains(source(id))
            })
    {
        content = content.push(
            text(tr("Refresh could not start. Try again."))
                .color(p.warn)
                .size(12),
        )
    }
    let body = if let Some(d) = a.editor.as_ref().filter(|_| a.editing) {
        accounts::editor(a, p, d)
    } else if a.settings {
        settings(
            a,
            Ink {
                scroll_top: BODY_TOP + TAB_HEIGHT + TAB_GAP,
                ..p
            },
        )
    } else if let Some(k) = &a.detail {
        detail(a, k, p)
    } else {
        overview(a, p)
    };
    let scroll = scrollable(
        container(content.push(body))
            .width(Fill)
            .padding(if show_tabs {
                iced::Padding::default().right(6).left(2).bottom(6)
            } else {
                iced::Padding::ZERO
            }),
    )
    .direction(scrollable::Direction::Vertical(
        scrollable::Scrollbar::new().width(2).scroller_width(2),
    ))
    .height(Fill)
    .width(Fill)
    .id(scrollable::Id::new("dashboard"));
    let scroll = if sub {
        scroll
    } else {
        scroll.on_scroll(|v| Msg::Scrolled(v.absolute_offset().y))
    };
    let footer = if sub {
        None
    } else {
        subscriptions::footer(a, p, &visible(a)).map(|f| column![divider(p), f].spacing(2))
    };
    root = root.push(column![scroll].height(Fill).push_maybe(footer));
    let opacity = if !a.glass || a.config.appearance.reduce_transparency || system_solid() {
        1.
    } else {
        0.94
    };
    container(root)
        .padding([7, 9])
        .width(Fill)
        .height(Fill)
        .style(move |_| container::Style {
            text_color: Some(p.fg),
            background: Some(
                iced::gradient::Linear::new(std::f32::consts::PI)
                    .add_stop(
                        0.,
                        alpha(
                            if p.light {
                                rgb(0xe2e8fb)
                            } else {
                                rgb(0x24243b)
                            },
                            opacity,
                        ),
                    )
                    .add_stop(0.47, alpha(p.base, opacity))
                    .add_stop(1., alpha(p.base, opacity))
                    .into(),
            ),
            border: border::rounded(20).width(1).color(alpha(p.fg, 0.17)),
            ..Default::default()
        })
        .into()
}
// In iced_tiny_skia 0.13 the canvas translation is applied after the
// display scale. Bake the origin into each path before scaling instead.
// This dashboard has one vertical scroll viewport under a fixed header.
struct Graphic<P>(P, Length, Length, f32);
fn graphic<P>(p: P) -> Graphic<P> {
    Graphic(p, Fill, Fill, BODY_TOP)
}
impl<P> Graphic<P> {
    fn width(mut self, w: impl Into<Length>) -> Self {
        self.1 = w.into();
        self
    }
    fn height(mut self, h: impl Into<Length>) -> Self {
        self.2 = h.into();
        self
    }
}
impl<P: canvas::Program<Msg, State = ()>> iced::advanced::Widget<Msg, Theme, Renderer>
    for Graphic<P>
{
    fn size(&self) -> Size<Length> {
        Size::new(self.1, self.2)
    }
    fn layout(
        &self,
        _: &mut iced::advanced::widget::Tree,
        _: &Renderer,
        l: &iced::advanced::layout::Limits,
    ) -> iced::advanced::layout::Node {
        iced::advanced::layout::atomic(l, self.1, self.2)
    }
    fn draw(
        &self,
        _: &iced::advanced::widget::Tree,
        r: &mut Renderer,
        t: &Theme,
        _: &iced::advanced::renderer::Style,
        layout: iced::advanced::Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced::advanced::{Renderer as _, graphics::geometry::Renderer as _};
        let b = layout.bounds();
        if b.intersection(viewport).is_none() {
            return;
        }
        let dy = (viewport.y - self.3).max(0.);
        let shifted = b - Vector::new(0., dy);
        let mouse = cursor
            .position()
            .map(|point| mouse::Cursor::Available(point - Vector::new(0., dy)))
            .unwrap_or(mouse::Cursor::Unavailable);
        r.with_translation(Vector::new(0., dy), |r| {
            for g in self.0.draw(&(), r, t, shifted, mouse) {
                r.draw_geometry(g)
            }
        });
    }
}
impl<'a, P: canvas::Program<Msg, State = ()> + 'a> From<Graphic<P>> for El<'a> {
    fn from(w: Graphic<P>) -> Self {
        Element::new(w)
    }
}
fn frame(r: &Renderer, b: Rectangle) -> Frame {
    let mut f = Frame::new(r, Size::new(360., 500.));
    f.translate(Vector::new(b.x, b.y));
    f
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn label_typography() {
        assert_eq!(label_font("42.0%", false), regular());
        assert_eq!(label_font("English", true), bold());
        for label in [
            "设置",
            "简体中文",
            "添加账号",
            "访问令牌",
            "AI 账号",
            "Demo 示例",
        ] {
            if cfg!(target_os = "macos") {
                let normal = Font::with_name("PingFang SC");
                assert_eq!(label_font(label, false), normal);
                assert_eq!(
                    label_font(label, true),
                    Font {
                        weight: Weight::Semibold,
                        ..normal
                    }
                );
            } else {
                assert_eq!(label_font(label, false), regular());
                assert_eq!(label_font(label, true), bold());
            }
        }
    }

    #[test]
    fn agy_pins_follow_profile_group_and_window() {
        let (mut a, _) = boot(std::time::Instant::now());
        a.config.tray = vec![
            "@agy-a:Gemini Models · 5h".into(),
            "@agy-b:Claude and GPT models · 7d".into(),
        ];
        for (id, key, used) in [
            (AGY, "Gemini Models · 5h", 25.),
            (AGY_B, "Claude and GPT models · 7d", 80.),
        ] {
            a.data.insert(
                id.into(),
                Snapshot {
                    id: id.into(),
                    name: id.into(),
                    summary: String::new(),
                    cards: vec![
                        pulsebar_core::metric("Source", "agy-usage", ""),
                        pulsebar_core::metric("Sampled", subscriptions::now(), "unix"),
                        Card::ProgressBar {
                            label: key.into(),
                            used,
                            total: 100.,
                            unit: "%".into(),
                            reset_hint: None,
                        },
                    ],
                },
            );
        }
        // Windows fits these pins in two compact rows. Check both formats
        // independently of the host, then verify the platform selection.
        let full = legacy_summary(&a);
        assert!(full.contains("AG-A Gemini 5h 75%") && full.contains("AG-B Claude/GPT 7d 20%"));
        let line = summary(&a);
        assert_eq!(line.omitted, 0);
        if cfg!(windows) {
            assert_eq!(
                line.title.split_whitespace().collect::<Vec<_>>(),
                ["A", "Gem", "5h", "75%", "B", "C/G", "7d", "20%"]
            );
        } else {
            assert_eq!(line.title, full);
        }
        a.config.tray[0] = "@agy-a:Gemini Models · 7d".into();
        assert!(legacy_summary(&a).contains("AG-A Gemini 7d —"));
        assert_eq!(tray::value(&a, &a.config.tray[0]), "—");
        assert_eq!(tray::value(&a, &a.config.tray[1]), "20%");
    }
    #[test]
    fn independent_overview_and_metric_pins() {
        let (mut a, _) = boot(std::time::Instant::now());
        let (tx, _) = tokio::sync::mpsc::channel(1);
        a.senders.insert(CPU.into(), tx);
        a.config.panel_hidden = vec![CPU.into()];
        a.config.panel_order = vec![NET.into(), DISK.into()];
        a.config.tray = vec![CPU.into(), MEM.into()];
        a.data.insert(
            CPU.into(),
            Snapshot {
                id: CPU.into(),
                name: "System".into(),
                summary: "CPU 72%".into(),
                cards: vec![Card::ProgressBar {
                    label: "Memory".into(),
                    used: 4.,
                    total: 8.,
                    unit: "GiB".into(),
                    reset_hint: None,
                }],
            },
        );
        assert_eq!(visible(&a), [NET, DISK, MEM]);
        assert_eq!(summary(&a).title, "CPU \u{2007}72%  RAM \u{2007}50%");
        a.config.tray.clear();
        assert!(summary(&a).title.is_empty());
    }
    #[test]
    fn reorder_is_bounded_and_reversible() {
        let mut rows = vec![CPU.into(), GPU.into(), NET.into()];
        let start = rows.clone();
        assert!(!shift(&mut rows, CPU, false));
        assert!(!shift(&mut rows, NET, true));
        assert!(!shift(&mut rows, "absent", true));
        assert!(shift(&mut rows, CPU, true));
        assert_eq!(rows, [GPU, CPU, NET]);
        assert!(shift(&mut rows, CPU, false));
        assert_eq!(rows, start);
    }
    #[test]
    fn compact_numbers_keep_order_of_magnitude() {
        assert_eq!(rate(1023.9, true), "1.0M");
        assert_eq!(compact_amount("1234567890123456789", "quota"), "1.23e18Q");
        assert_eq!(compact_amount("12.50", ""), "12.50");
        assert_eq!(compact_amount("42500", "quota"), "42500Q");
        assert_eq!(mini(&[1.]).trim().chars().count(), 1);
    }
    #[test]
    fn detail_title_reserves_visible_ellipsis() {
        assert_eq!(short_name("甲组", 7), "甲组");
        assert_eq!(short_name("StudioAlpha", 7), "Stu…ha");
        assert_eq!(short_name("团队测试乙", 7), "团…乙");
        assert!(short_name("ABCDEFxe\u{301}", 7).ends_with("xe\u{301}"));
        assert_eq!(compact_amount("Access denied", ""), "!403");
        assert_eq!(compact_amount("Not supplied", ""), "—");
    }
    #[test]
    fn network_and_account_units() {
        assert_eq!(rate(1024., false), "1.0 MiB/s");
        assert_eq!(rate(1048576., true), "1.0G");
        assert_eq!(source("@today:ai-proxy/A"), "ai-proxy/A");
        assert_eq!(trim("Long name", 5), "Long…");
        assert_eq!(mini(&[0., 25., 75., 100.]).trim().chars().count(), 4);
    }
}
