//! A pending source is local to a detail page. Only confirmation may commit it.
use super::*;
#[cfg(target_os = "macos")]
mod mac;
use iced::widget::{column, text_input};
use pulsebar_plugins_ai::subscriptions::profile::{self, Preview, Verified};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct State {
    pub deadlines: BTreeMap<String, Instant>,
    page: Option<Page>,
    suspended: bool,
    generation: u64,
}
#[derive(Default)]
struct Page {
    id: String,
    input: String,
    #[cfg(target_os = "macos")]
    history: history::History,
    preview: Option<Preview>,
    busy: bool,
    cancel: Option<tokio::sync::oneshot::Sender<()>>,
    copied: bool,
    confirming: bool,
    browsing: bool,
    signed_in: bool,
    login: Option<tokio::sync::oneshot::Sender<()>>,
    message: Option<&'static str>,
}
#[derive(Clone)]
pub(crate) enum Event {
    Open(String),
    Cancel,
    Setup,
    #[cfg(target_os = "macos")]
    Browse,
    #[cfg(target_os = "macos")]
    Picked(u64, Option<String>, bool),
    #[cfg(target_os = "macos")]
    Settled(u64, window::Id, bool),
    #[cfg(target_os = "macos")]
    Confirm,
    #[cfg(target_os = "macos")]
    Login,
    #[cfg(target_os = "macos")]
    Finished(u64, std::result::Result<String, &'static str>),
    #[cfg(target_os = "macos")]
    Stop,
    Input(String),
    #[cfg(target_os = "macos")]
    History(bool),
    Preview,
    Apply,
    Native,
    Done(u64, Box<std::result::Result<Response, &'static str>>),
    Wake,
    Expire(u64),
}
impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Source action")
    }
}
#[derive(Clone)]
pub(crate) enum Response {
    Preview(Box<Preview>),
    Checked(Box<Verified>),
}
enum Request {
    Preview(String),
    Save(Box<Preview>),
}
async fn run(req: Request) -> std::result::Result<Response, &'static str> {
    match req {
        Request::Preview(target) => Ok(Response::Preview(Box::new(
            profile::prepare(&target).await?,
        ))),
        Request::Save(selection) => Ok(Response::Checked(Box::new(selection.verify().await?))),
    }
}
fn saved(a: &mut App) -> Task<Msg> {
    a.connection.close();
    a.connection.deadlines.remove(CLAUDE);
    a.data.remove(CLAUDE);
    refresh_summary(a);
    if let Some(tx) = a.senders.get(CLAUDE) {
        let _ = tx.try_send(String::new());
    }
    Task::none()
}
fn valid(input: &str) -> bool {
    std::path::Path::new(input).is_absolute()
}
impl State {
    pub fn observe(&mut self, s: &Snapshot) {
        let due = s.cards.iter().find_map(|card| match card {
            Card::MetricValue { label, value, .. } if label == "Refresh at" => {
                value.parse::<u64>().ok()
            }
            _ => None,
        });
        self.deadlines.remove(&s.id);
        if let Some(ms) = due {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            if let Some(wait) = Duration::from_millis(ms).checked_sub(now) {
                self.deadlines.insert(
                    s.id.clone(),
                    Instant::now() + wait.min(Duration::from_secs(1921)),
                );
            }
        }
    }
    pub fn height(&self) -> f32 {
        let Some(page) = &self.page else { return 236. };
        if page.confirming || page.login.is_some() {
            return 231.;
        }
        let base = if page.input.is_empty() { 284. } else { 212. };
        base + if page.message.is_some() || page.copied || page.signed_in || page.preview.is_some()
        {
            42.
        } else {
            0.
        }
    }
    pub fn browsing(&self) -> bool {
        self.page.as_ref().is_some_and(|p| p.browsing)
    }
    pub fn suspend(&mut self) {
        if self.resume() {
            self.suspended = true;
        } else {
            self.close();
        }
    }
    fn resume(&self) -> bool {
        self.page.as_ref().is_some_and(|p| {
            p.login.is_some()
                || p.signed_in
                || p.copied
                || !p.input.is_empty()
                || p.message.is_some()
        })
    }
    pub fn close(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.suspended = false;
        self.page = None;
    }
    pub fn editing(&self, id: &str) -> bool {
        !self.suspended && self.page.as_ref().is_some_and(|page| page.id == id)
    }
    pub fn waiting(&self, id: &str) -> Option<Duration> {
        self.deadlines
            .get(id)?
            .checked_duration_since(Instant::now())
    }
    pub fn wake(&self, id: &str) -> Task<Msg> {
        match self.waiting(id) {
            None => Task::none(),
            Some(wait) => Task::perform(async move { tokio::time::sleep(wait).await }, |_| {
                Msg::Connection(Event::Wake)
            }),
        }
    }
}
pub(crate) fn handle(a: &mut App, e: Event) -> Task<Msg> {
    let state = &mut a.connection;
    if let Event::Open(id) = e {
        if a.detail.as_ref() != Some(&id) || id != CLAUDE || !cfg!(unix) {
            return Task::none();
        }
        if state.suspended && state.page.as_ref().is_some_and(|p| p.id == id) {
            state.suspended = false;
            return Task::none();
        }
        state.close();
        state.page = Some(Page {
            id,
            ..Default::default()
        });
        return Task::none();
    }
    if state.suspended && matches!(e, Event::Input(_) | Event::Cancel) {
        return Task::none();
    }
    let Some(page) = state.page.as_mut() else {
        return Task::none();
    };
    let req = match e {
        Event::Done(g, result) if state.generation == g && page.cancel.is_some() => {
            page.busy = false;
            page.cancel = None;
            let error = match *result {
                Ok(Response::Preview(p)) => {
                    let delay = p.lifetime();
                    page.preview = Some(*p);
                    return Task::perform(
                        async move { tokio::time::sleep(delay).await },
                        move |_| Msg::Connection(Event::Expire(g)),
                    );
                }
                Ok(Response::Checked(v)) => match v.commit() {
                    Ok(()) => return saved(a),
                    Err(e) => e,
                },
                Err(e) => e,
            };
            page.message = Some(match error {
                "preview_changed" => "Limits changed or expired. Preview again.",
                "profile_conflict" => "Configuration changed. Preview again.",
                "rate_limited" => "Rate limited. Wait five minutes before retrying.",
                "control_not_available" | "control_empty" | "no_current_windows" => {
                    "No available limits. Check the profile and retry."
                }
                _ => subscriptions::issue(error),
            });
            return Task::none();
        }
        Event::Expire(g) if g == state.generation && page.preview.is_some() => {
            page.preview = None;
            page.message = Some("Preview expired. Preview again.");
            return Task::none();
        }
        Event::Input(_) if page.cancel.is_some() => {
            page.cancel = None;
            page.busy = false;
            state.generation = state.generation.wrapping_add(1);
            return handle(a, e);
        }
        #[cfg(target_os = "macos")]
        Event::Picked(g, path, active) if state.generation == g && page.browsing => {
            if let Some(input) = path {
                page.history.edit(&page.input, &input);
                page.input = input;
                page.preview = None;
                page.message = None;
                page.signed_in = false;
                page.copied = false;
            }
            if let Some(id) = a.id {
                // AppKit completes the sheet before it makes the parent key.
                // Ignore the pending blur check through that transition.
                return mac::settle(id, g, active);
            }
            page.browsing = false;
            page.busy = false;
            return Task::none();
        }
        #[cfg(target_os = "macos")]
        Event::Settled(g, id, key) if state.generation == g && page.browsing => {
            page.browsing = false;
            page.busy = false;
            return Task::done(Msg::Focus(id, key));
        }
        #[cfg(target_os = "macos")]
        Event::Finished(g, result) if state.generation == g && page.login.is_some() => {
            page.login = None;
            page.busy = false;
            match result {
                Ok(path) => {
                    page.history = Default::default();
                    page.input = path;
                    page.signed_in = true;
                    page.message = None;
                    page.preview = None;
                }
                Err(reason) => page.message = Some(reason),
            }
            return Task::none();
        }
        #[cfg(target_os = "macos")]
        Event::Stop => {
            if let Some(tx) = page.login.take() {
                let _ = tx.send(());
            }
            page.busy = false;
            page.confirming = false;
            page.message = Some("Cancelled. Current profile unchanged.");
            return Task::none();
        }
        Event::Cancel => {
            state.close();
            return Task::none();
        }
        _ if page.busy => return Task::none(),
        #[cfg(target_os = "macos")]
        Event::Browse if !page.confirming => {
            if let Some(id) = a.id {
                page.busy = true;
                page.browsing = true;
                state.generation = state.generation.wrapping_add(1);
                return mac::browse(id, state.generation, page.input.clone());
            }
            return Task::none();
        }
        #[cfg(target_os = "macos")]
        Event::Confirm if page.input.is_empty() => {
            page.confirming = true;
            page.message = None;
            return Task::none();
        }
        #[cfg(target_os = "macos")]
        Event::Login if page.confirming && page.input.is_empty() => {
            page.confirming = false;
            page.busy = true;
            state.generation = state.generation.wrapping_add(1);
            let g = state.generation;
            let (tx, rx) = tokio::sync::oneshot::channel();
            page.login = Some(tx);
            return Task::perform(mac::login(rx), move |v| {
                Msg::Connection(Event::Finished(g, v))
            });
        }
        _ if page.confirming => return Task::none(),
        Event::Setup if page.input.is_empty() => {
            #[cfg(target_os = "macos")]
            {
                page.history = Default::default();
            }
            page.copied = true;
            page.input = std::env::var("HOME")
                .map(|v| format!("{v}/.claude-pulsebar"))
                .unwrap_or_default();
            let executable = if std::env::var_os("HOME").is_some_and(|dir| {
                std::path::PathBuf::from(dir)
                    .join(".local/bin/claude")
                    .is_file()
            }) {
                r#""$HOME/.local/bin/claude""#
            } else {
                "claude"
            };
            return iced::clipboard::write(format!(
                r#"CLAUDE_CONFIG_DIR="$HOME/.claude-pulsebar" {executable} auth login"#
            ));
        }
        #[cfg(target_os = "macos")]
        Event::History(redo) => {
            if page.history.apply(&mut page.input, redo) {
                page.preview = None;
                page.message = None;
                page.copied = false;
                page.signed_in = false;
                state.generation = state.generation.wrapping_add(1);
                return text_input::move_cursor_to_end("profile-path");
            }
            return Task::none();
        }
        Event::Input(v) => {
            #[cfg(target_os = "macos")]
            page.history.edit(&page.input, &v);
            page.copied = false;
            page.signed_in = false;
            page.input = v;
            page.preview = None;
            page.message = None;
            return Task::none();
        }
        Event::Preview if valid(page.input.trim()) => Request::Preview(page.input.trim().into()),
        Event::Apply if page.preview.is_some() => {
            Request::Save(Box::new(page.preview.take().unwrap()))
        }
        Event::Native => {
            if profile::restore().is_ok() {
                return saved(a);
            }
            page.message = Some("Cannot restore the default profile.");
            return Task::none();
        }
        _ => return Task::none(),
    };
    page.busy = true;
    page.message = None;
    page.preview = None;
    state.generation = state.generation.wrapping_add(1);
    let g = state.generation;
    let (tx, rx) = tokio::sync::oneshot::channel();
    page.cancel = Some(tx);
    Task::perform(
        async move {
            tokio::select! {
                biased;
                _=rx=>Err("cancelled"),
                r=run(req)=>r
            }
        },
        move |r| Msg::Connection(Event::Done(g, Box::new(r))),
    )
}
pub(super) fn picker(a: &App, id: &str, p: Ink) -> El<'static> {
    use accounts::chip;
    let Some(page) = a
        .connection
        .page
        .as_ref()
        .filter(|_| a.connection.editing(id))
    else {
        return chip(
            p,
            tr("Choose profile"),
            Some(Msg::Connection(Event::Open(id.into()))),
            true,
        );
    };
    let action = |e| (!page.busy).then_some(Msg::Connection(e));
    let ready = valid(page.input.trim());
    #[cfg(target_os = "macos")]
    if page.confirming || page.login.is_some() {
        let running = page.login.is_some();
        let mut body=column![
            text(if running{tr("Waiting for Claude Code")}else{tr("Separate Claude sign-in")}).size(15).font(bold()).color(p.fg),
            text(if running{tr("Complete sign-in in your browser, then reopen PulseBar. The check stops after 3 minutes.")}else{tr("Open the official Claude Code login in your browser. A new private folder keeps your default login unchanged.")}).size(13).color(p.sub),
            text(tr("PulseBar never asks for a code. Only Use profile changes the selected source.")).size(12).color(p.sub)
        ].spacing(10);
        let cancel = chip(p, tr("Cancel"), Some(Msg::Connection(Event::Stop)), false);
        body = if running {
            body.push(cancel)
        } else {
            body.push(
                row![
                    chip(p, tr("Open sign-in"), action(Event::Login), true),
                    cancel
                ]
                .spacing(7),
            )
        };
        return body.into();
    }
    let mut col = column![
        text(tr("Existing profile"))
            .font(bold())
            .size(13)
            .color(p.fg),
        text(tr(
            "Choose or drop a trusted Claude Code folder. Preview won’t switch accounts."
        ))
        .size(12)
        .color(p.sub),
        text_input(tr("Absolute folder path"), &page.input)
            .id("profile-path")
            .padding([8, 10])
            .size(13)
            .on_input_maybe((!page.busy).then_some(|v| Msg::Connection(Event::Input(v))))
            .on_submit_maybe(
                (ready && !page.busy && page.preview.is_none())
                    .then_some(Msg::Connection(Event::Preview))
            )
            .style(move |_, status| text_input::Style {
                background: alpha(p.pane, 0.92).into(),
                border: border::rounded(9).width(1).color(
                    if matches!(status, text_input::Status::Focused) {
                        p.cyan
                    } else {
                        p.sub
                    }
                ),
                icon: p.sub,
                placeholder: p.sub,
                value: p.fg,
                selection: alpha(p.cyan, 0.35)
            })
    ]
    .spacing(9);
    if page.signed_in && page.message.is_none() && page.preview.is_none() {
        col = col.push(
            text(tr("Signed in. Preview limits to check this profile."))
                .size(12)
                .color(p.cyan),
        );
    }
    let primary = if let Some(ticket) = &page.preview {
        let r = ticket.reading();
        let show = |w: &Option<pulsebar_plugins_ai::subscriptions::Window>| {
            w.as_ref()
                .map(|s| subscriptions::pct(s.remaining_percent))
                .unwrap_or_else(|| "—".into())
        };
        col = col.push(
            text(msg(
                "Remaining    5h  {}      7d  {}",
                &[&show(&r.five_hour), &show(&r.seven_day)],
            ))
            .size(13)
            .font(bold())
            .color(p.cyan),
        );
        chip(p, tr("Use profile"), action(Event::Apply), true)
    } else {
        chip(
            p,
            if page.busy {
                tr("Checking…")
            } else {
                tr("Preview limits")
            },
            if ready { action(Event::Preview) } else { None },
            true,
        )
    };
    let actions = row![].spacing(6);
    #[cfg(target_os = "macos")]
    let actions = actions.push(chip(p, tr("Browse…"), action(Event::Browse), !ready));
    col = col.push(actions.push(primary).push(chip(
        p,
        tr("Cancel"),
        Some(Msg::Connection(Event::Cancel)),
        false,
    )));
    if let Some(m) = page.message {
        col = col.push(text(tr(m)).size(12).color(p.warn))
    }
    if a.data
        .get(id)
        .and_then(pulsebar_plugins_ai::subscriptions::reading)
        .is_some_and(|r| r.source == "claude-profile")
    {
        col = col.push(chip(
            p,
            tr("Restore default CLI"),
            action(Event::Native),
            false,
        ));
    }
    if page.input.is_empty() {
        col = col.push(iced::widget::horizontal_rule(1)).push(
            text(tr("Separate sign-in"))
                .size(13)
                .font(bold())
                .color(p.fg),
        );
        #[cfg(target_os = "macos")]
        {
            col = col.push(
                row![
                    chip(p, tr("Sign in…"), action(Event::Confirm), true),
                    chip(p, tr("Copy command"), action(Event::Setup), false)
                ]
                .spacing(6),
            );
        }
        #[cfg(not(target_os = "macos"))]
        {
            col = col.push(chip(
                p,
                tr("Copy setup command"),
                action(Event::Setup),
                false,
            ));
        }
    } else if page.copied && page.message.is_none() && page.preview.is_none() {
        col=col.push(text(tr("Copied. Sign in through Claude Code in Terminal, then preview. PulseBar never asks for your code.")).size(12).color(p.sub));
    }
    col.into()
}

#[cfg(unix)]
#[test]
fn suspended_profile_requires_explicit_reentry() {
    let (mut a, _) = boot(Instant::now());
    a.detail = Some(CLAUDE.into());
    let _ = handle(&mut a, Event::Open(CLAUDE.into()));
    let _ = handle(&mut a, Event::Input("/tmp/example".into()));
    a.home();
    a.detail = Some(CLAUDE.into());
    assert!(!a.connection.editing(CLAUDE));
    let _ = handle(&mut a, Event::Input("/tmp/unrelated".into()));
    let _ = handle(&mut a, Event::Open(CLAUDE.into()));
    assert!(a.connection.editing(CLAUDE));
    assert_eq!(a.connection.page.unwrap().input, "/tmp/example");
}
