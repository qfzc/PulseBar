//! A separate worker keeps a slow public forecast out of the Codex CLI job.
use super::*;
use pulsebar_plugins_ai::codex_forecast::{self, Forecast, Level, PAGE, ResetType, Signal};
use std::time::Duration;
use subscriptions::{countdown, local_minute, now};
use tokio::time::Instant;

#[derive(Default)]
pub(crate) struct State {
    worker: Option<(task::Handle, mpsc::Sender<()>)>,
    generation: u64,
    report: Option<Forecast>,
}

#[derive(Debug, Clone)]
pub(crate) enum Event {
    Toggle,
    Report(u64, Forecast),
    OpenSource,
}

impl State {
    pub(crate) fn refresh(&self) {
        if let Some((_, tx)) = &self.worker {
            let _ = tx.try_send(());
        }
    }
}

pub(crate) fn configure(a: &mut App) -> Task<Msg> {
    let enabled = a.config.codex_reset_forecast && a.senders.contains_key(CODEX);
    let state = &mut a.forecast;
    if enabled == state.worker.is_some() {
        return Task::none();
    }
    state.generation += 1;
    let generation = state.generation;
    if !enabled {
        state.worker = None;
        state.report = None;
        return Task::none();
    }
    let (tx, mut manual) = mpsc::channel(1);
    let reports = stream::channel(1, move |mut out| async move {
        let mut previous = None;
        loop {
            let (report, delay) = codex_forecast::refresh(previous).await;
            let start = Instant::now();
            let poll = start + delay;
            let manual_after = if report.stale || report.signal == Signal::Unavailable {
                poll
            } else {
                start + Duration::from_secs(30)
            };
            // Repaint a countdown even if there are no frequent system samples.
            // A clock tick never triggers an extra network request.
            loop {
                let clock = now();
                let visible = report.clone().at(clock);
                let boundary = visible.next_boundary(clock);
                if out.send(visible).await.is_err() {
                    return;
                }
                // Publish the expired state before waiting on the next request.
                if Instant::now() >= poll {
                    break;
                }
                let tick = boundary.map_or(poll, |t| {
                    let seconds = if matches!(report.signal, Signal::Scheduled { .. }) {
                        (t - clock).min(60)
                    } else {
                        t - clock
                    };
                    poll.min(Instant::now() + Duration::from_secs(seconds as u64))
                });
                tokio::select! {
                    _ = tokio::time::sleep_until(tick) => {}
                    request = manual.recv() => {
                        if request.is_none() { return; }
                        if Instant::now() >= manual_after { break; }
                    }
                }
            }
            previous = Some(report);
        }
    });
    let (task, handle) = Task::run(reports, move |r| {
        Msg::Forecast(Event::Report(generation, r))
    })
    .abortable();
    state.worker = Some((handle.abort_on_drop(), tx));
    task
}

pub(crate) fn handle(a: &mut App, e: Event) -> Task<Msg> {
    match e {
        Event::Toggle => {
            a.save_error = Config::edit(|c| c.codex_reset_forecast ^= true).is_err();
        }
        Event::Report(generation, report) => {
            if a.forecast.generation == generation && a.forecast.worker.is_some() {
                a.forecast.report = Some(report);
            }
        }
        Event::OpenSource => open_source(),
    }
    Task::none()
}

// The destination is fixed by the app. Never open a URL from a response.
fn open_source() {
    let page = tr(PAGE);
    #[cfg(windows)]
    unsafe {
        use std::ptr::null;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let url: Vec<_> = page.encode_utf16().chain([0]).collect();
        ShellExecuteW(
            std::ptr::null_mut(),
            null(),
            url.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
    #[cfg(unix)]
    std::thread::spawn(move || {
        use std::process::{Command, Stdio};
        let opener = if cfg!(target_os = "macos") {
            "/usr/bin/open"
        } else {
            "xdg-open"
        };
        let _ = Command::new(opener)
            .arg(page)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    });
}

fn source_link(p: Ink) -> El<'static> {
    button(text("codex-resets.com ↗").size(12).color(p.link))
        .padding(0)
        .style(button::text)
        .on_press(Msg::Forecast(Event::OpenSource))
        .into()
}

fn summary(signal: &Signal, clock: i64) -> String {
    match signal {
        Signal::Scheduled {
            scheduled_for,
            reset_type,
        } => {
            let credit = *reset_type == Some(ResetType::Banked);
            match scheduled_for {
                Some(t) if *t > clock => msg(
                    if credit {
                        "Credit by {}"
                    } else {
                        "Extra reset by {}"
                    },
                    &[&local_minute(*t)],
                ),
                Some(_) => tr("Awaiting confirmation").into(),
                None => tr(if credit {
                    "Credit scheduled"
                } else {
                    "Extra reset scheduled"
                })
                .into(),
            }
        }
        Signal::Watch {
            reset_chance_percent: Some(n),
            ..
        } => msg("{}% reset chance", &[&n.to_string()]),
        Signal::Watch { level, .. } => match level {
            Level::Elevated => tr("Elevated signal").into(),
            Level::Strong => tr("Strong signal").into(),
        },
        Signal::Inactive => tr("No active forecast").into(),
        Signal::Unavailable => tr("Forecast unavailable").into(),
    }
}

pub(super) const ROW_HEIGHT: f32 = 22.;
pub(super) fn row(a: &App, p: Ink, clock: i64) -> El<'static> {
    let report = a.forecast.report.clone().map(|r| r.at(clock));
    let label = match report {
        None => tr("Checking forecast…").into(),
        Some(r) if r.stale => tr("Cached forecast").into(),
        Some(r) => summary(&r.signal, clock),
    };
    container(
        row![
            source_link(p),
            button(
                text(label)
                    .size(12)
                    .color(p.sub)
                    .width(Fill)
                    .align_x(Alignment::End)
            )
            .width(Fill)
            .padding(0)
            .style(button::text)
            .on_press(Msg::Detail(Some(CODEX.into())))
        ]
        .align_y(Alignment::Center),
    )
    .padding([0, 6])
    .center_y(ROW_HEIGHT)
    .into()
}

pub(super) fn height(a: &App) -> f32 {
    if !a.config.codex_reset_forecast {
        return 66.;
    }
    match a.forecast.report.as_ref().map(|r| &r.signal) {
        Some(Signal::Watch { .. }) => 178.,
        Some(Signal::Scheduled {
            scheduled_for: None,
            ..
        }) => 138.,
        _ => 118.,
    }
}

pub(super) fn detail(a: &App, p: Ink) -> El<'static> {
    let on = a.config.codex_reset_forecast;
    let mut body = widget::column![
        row![
            p.icon(Icon::Clock, p.cyan, 16.),
            text(tr("Extra reset forecast"))
                .color(p.sub)
                .size(13)
                .width(Fill),
            switch(p, on, Msg::Forecast(Event::Toggle))
        ]
        .spacing(7)
        .align_y(Alignment::Center),
    ]
    .spacing(6);
    let clock = now();
    let report = a.forecast.report.clone().map(|r| r.at(clock));
    let stale = report.as_ref().is_some_and(|r| r.stale);
    if on {
        body = body.push(divider(p));
        if let Some(r) = report {
            let mut line = row![strong(summary(&r.signal, clock)).size(13).width(Fill)]
                .align_y(Alignment::Center);
            if let Signal::Scheduled {
                scheduled_for: Some(t),
                ..
            } = r.signal
                && t > clock
            {
                line = line.push(
                    text(format!("≤ {}", countdown(t - clock)))
                        .size(13)
                        .color(p.cyan),
                );
            }
            body = body.push(line);
            match r.signal {
                Signal::Watch {
                    forecast_window,
                    expires_at,
                    ..
                } => {
                    if let Some(window) = forecast_window {
                        body = body.push(text(window).size(12));
                    }
                    body = body.push(
                        text(msg("Signal expires {} local", &[&local_minute(expires_at)]))
                            .size(12)
                            .color(p.sub),
                    );
                }
                Signal::Scheduled {
                    scheduled_for: None,
                    ..
                } => {
                    body = body.push(text(tr("Time pending")).size(12).color(p.sub));
                }
                Signal::Unavailable => {
                    body = body.push(text(tr("Retrying automatically")).size(12).color(p.sub));
                }
                _ => {}
            }
            if let Some(last) = r.latest_reset {
                let label = if last.reset_type == Some(ResetType::Banked) {
                    "Last credit"
                } else {
                    "Last reset"
                };
                body = body.push(
                    text(msg(
                        "{} · {} local",
                        &[tr(label), &local_minute(last.announced_at)],
                    ))
                    .size(12)
                    .color(p.sub),
                );
            }
        } else {
            body = body.push(text(tr("Checking forecast…")).size(13).color(p.sub));
        }
    }
    let caption = if stale {
        tr("Cached · third party")
    } else {
        tr("Third-party data")
    };
    body = body.push(
        row![
            text(caption)
                .size(12)
                .color(if stale { p.amber } else { p.sub })
                .width(Fill),
            source_link(p)
        ]
        .align_y(Alignment::Center),
    );
    container(body).padding([3, 10]).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toggles_only_with_codex_and_drops_late_reports() {
        let (mut app, _) = boot(std::time::Instant::now());
        let (sender, _) = mpsc::channel(1);
        app.senders.insert(CODEX.into(), sender);
        let _off = configure(&mut app);
        assert!(app.forecast.worker.is_none());
        let keys = [CODEX.to_owned()];
        let before = subscriptions::table_height(&app, &keys);
        app.config.codex_reset_forecast = true;
        let _task = configure(&mut app);
        let original = app.forecast.generation;
        assert!(app.forecast.worker.is_some());
        let _unrelated = configure(&mut app);
        assert_eq!(app.forecast.generation, original);
        let clock = now();
        let report = Forecast {
            signal: Signal::Scheduled {
                scheduled_for: Some(clock + 60),
                reset_type: None,
            },
            source: PAGE,
            latest_reset: None,
            sampled_at: clock,
            stale: false,
        };
        let _ = handle(&mut app, Event::Report(original, report.clone()));
        assert!(app.forecast.report.is_some());
        assert_eq!(
            subscriptions::table_height(&app, &keys),
            before + ROW_HEIGHT
        );
        assert_eq!(subscriptions::next(&app, &keys), None);
        assert_eq!(summary(&report.signal, clock + 60), "Awaiting confirmation");
        app.senders.clear();
        let _stopped = configure(&mut app);
        assert!(app.forecast.worker.is_none() && app.forecast.report.is_none());
        let (sender, _) = mpsc::channel(1);
        app.senders.insert(CODEX.into(), sender);
        let _restarted = configure(&mut app);
        let _ = handle(&mut app, Event::Report(original, report));
        assert!(app.forecast.report.is_none());
        app.config.codex_reset_forecast = false;
        let _disabled = configure(&mut app);
        assert!(app.forecast.worker.is_none());
        assert_eq!(subscriptions::table_height(&app, &keys), before);
    }

    #[test]
    fn a_watch_never_advertises_expiry_as_a_reset_time() {
        for (chance, expected) in [
            (None, "Strong signal"),
            (Some(0), "0% reset chance"),
            (Some(75), "75% reset chance"),
        ] {
            let signal = Signal::Watch {
                level: Level::Strong,
                reset_chance_percent: chance,
                forecast_window: None,
                expires_at: 12345,
            };
            assert_eq!(summary(&signal, 12344), expected);
        }
    }
}
