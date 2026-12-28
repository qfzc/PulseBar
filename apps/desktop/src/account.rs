use super::*;
use pulsebar_plugins_ai::accounts;
type Checks = [std::result::Result<bool, accounts::Issue>; 2];
#[derive(Clone)]
pub enum Event {
    Edit(Option<String>),
    Provider(&'static str),
    Input(usize, String),
    #[cfg(target_os = "macos")]
    History(usize, bool),
    Confirm(bool),
    Checked(u64, Checks),
    Preview,
    Previewed(u64, std::result::Result<String, &'static str>),
    Save,
    Saved(std::result::Result<(), &'static str>),
    Cancel,
    Next(bool),
    Reveal(usize),
}
impl std::fmt::Debug for Event {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Account event")
    }
}
#[derive(Clone)]
pub struct Draft {
    generation: u64,
    pub checks: Option<Checks>,
    pub before: Option<Source>,
    #[cfg(target_os = "macos")]
    history: [history::History; 6],
    pub fields: [String; 6],
    pub provider: String,
    pub confirm: bool,
    pub busy: bool,
    pub preview: Option<String>,
    preview_id: u64,
    pub pending: Option<std::sync::Arc<iced::task::Handle>>,
    pub error: Option<&'static str>,
}
impl Draft {
    fn new(before: Option<Source>) -> Self {
        let s = before.clone().unwrap_or_else(|| Source {
            kind: "new-api".into(),
            ..Default::default()
        });
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Self {
            generation: NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
            checks: None,
            before,
            #[cfg(target_os = "macos")]
            history: Default::default(),
            fields: [
                s.name,
                s.url,
                s.plan_profile.or(s.user_id).unwrap_or_default(),
                String::new(),
                String::new(),
                s.balance_alert.map(|x| x.to_string()).unwrap_or_default(),
            ],
            provider: s.kind,
            confirm: false,
            busy: false,
            preview: None,
            preview_id: 0,
            pending: None,
            error: None,
        }
    }
    pub fn conflict(&self, c: &Config) -> bool {
        self.before.as_ref().is_some_and(|v| !c.sources.contains(v))
    }
    fn clear_auth(&mut self) {
        self.fields[3].clear();
        self.fields[4].clear();
    }
    fn save(self) -> std::result::Result<(), &'static str> {
        if self.confirm {
            return accounts::remove(self.before.as_ref().ok_or("Missing account")?);
        }
        let [name, url, user, key, cookie, limit] = self.fields;
        let mut next = self.before.clone().unwrap_or_default();
        next.name = name.trim().into();
        if next.kind != self.provider {
            next.balance = None;
            next.today = None;
            next.reset = None;
        }
        next.kind = self.provider;
        next.url = url.trim().into();
        let value = (!user.trim().is_empty()).then(|| user.trim().to_string());
        if plan_cli(&next.kind) {
            next.plan_profile = value;
            next.user_id = None
        } else {
            next.user_id = value;
            next.plan_profile = None
        }
        next.balance_alert = if limit.trim().is_empty() {
            None
        } else {
            Some(
                limit
                    .trim()
                    .parse()
                    .map_err(|_| "Enter a numeric balance threshold.")?,
            )
        };
        accounts::save(self.before.as_ref(), next, key.trim(), cookie.trim())
    }
}
pub(super) fn event(a: &mut App, event: Event) -> Task<Msg> {
    if let Event::Edit(name) = event {
        if !a.editing
            && let Some(d) = &a.editor
        {
            if d.before.as_ref().map(|s| &s.name) == name.as_ref() {
                a.editing = true;
                return handle(a, Msg::Scroll(0.));
            }
            return Task::none();
        }
        let before = match name {
            Some(name) => {
                let Some(s) = a
                    .config
                    .sources
                    .iter()
                    .find(|s| s.name == name && accounts::supported(s))
                else {
                    return Task::none();
                };
                Some(s.clone())
            }
            None => None,
        };
        let draft = Draft::new(before);
        let generation = draft.generation;
        let check = match draft.before.clone() {
            Some(src) if src.key_ref.is_some() || src.cookie_ref.is_some() => Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || accounts::inspect(&src))
                        .await
                        .unwrap_or([Err(accounts::Issue::Storage); 2])
                },
                move |result| Msg::Account(Event::Checked(generation, result)),
            ),
            _ => Task::none(),
        };
        a.editing = true;
        a.editor = Some(draft);
        return Task::batch([
            handle(a, Msg::Scroll(0.)),
            widget::text_input::focus("field-0"),
            check,
        ]);
    }
    if !a.editing && !matches!(event, Event::Checked(..) | Event::Saved(_)) {
        return Task::none();
    }
    let Some(d) = &mut a.editor else {
        return Task::none();
    };
    if let Event::Checked(generation, checks) = event {
        if generation == d.generation {
            d.checks = Some(checks)
        }
        return Task::none();
    }
    if d.busy != matches!(event, Event::Saved(_)) {
        return Task::none();
    }
    if matches!(
        event,
        Event::Input(..) | Event::Provider(_) | Event::Confirm(_) | Event::Save
    ) {
        d.pending = None;
        d.preview = None;
    }
    match event {
        Event::Preview if d.pending.is_none() && !d.confirm => {
            static PREVIEW: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
            let generation = PREVIEW.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            d.preview_id = generation;
            let kind = d.provider.clone();
            let key = d.fields[3].trim().to_owned();
            let old = d.before.clone();
            let profile = (!d.fields[2].trim().is_empty()).then(|| d.fields[2].trim().to_owned());
            let (task, handle) = Task::perform(
                async move {
                    let r =
                        pulsebar_plugins_ai::subscriptions::plans::preview(kind, profile, key, old)
                            .await?;
                    Ok(r.windows()
                        .map(|(k, w)| format!("{} {:.1}%", tr(k), w.remaining_percent))
                        .collect::<Vec<_>>()
                        .join("   "))
                },
                move |result| Msg::Account(Event::Previewed(generation, result)),
            )
            .abortable();
            d.pending = Some(std::sync::Arc::new(handle.abort_on_drop()));
            d.preview = None;
            d.error = None;
            return task;
        }
        Event::Previewed(id, result) if id == d.preview_id && d.pending.is_some() => {
            d.pending = None;
            d.preview = Some(
                result.unwrap_or_else(|e| tr(pulsebar_plugins_ai::subscriptions::issue(e)).into()),
            );
        }
        #[cfg(target_os = "macos")]
        Event::History(i, redo) if matches!(i, 0 | 1 | 2 | 5) && !d.confirm => {
            if d.history[i].apply(&mut d.fields[i], redo) {
                if i == 1 {
                    d.clear_auth();
                }
                d.error = None;
                return widget::text_input::move_cursor_to_end(format!("field-{i}"));
            }
        }
        Event::Input(i, s) if i < 6 => {
            #[cfg(target_os = "macos")]
            if i == 1 && (s.contains(['@', '?', '#']) || d.fields[i].contains(['@', '?', '#'])) {
                // Never retain a URL containing userinfo, query or fragment.
                d.history[i] = Default::default();
            } else if matches!(i, 0 | 1 | 2 | 5) {
                d.history[i].edit(&d.fields[i], &s);
            }
            if i == 1 && d.fields[i] != s {
                d.clear_auth()
            }
            d.fields[i] = s;
            d.error = None;
        }
        Event::Provider(kind) => {
            if d.provider != kind {
                d.clear_auth();
                #[cfg(target_os = "macos")]
                {
                    d.history = Default::default();
                }
                if plan_url(&d.provider).is_some() || plan_url(kind).is_some() {
                    d.fields[1] = plan_url(kind).unwrap_or_default().into();
                    if d.before.is_none()
                        && (d.fields[0].is_empty() || PLANS.iter().any(|p| tr(p.1) == d.fields[0]))
                    {
                        d.fields[0] = PLANS
                            .iter()
                            .find(|p| p.0 == kind)
                            .map_or("", |p| tr(p.1))
                            .into();
                    }
                }
                d.provider = kind.into();
                d.fields[2].clear();
                d.fields[5].clear();
                d.error = None;
            }
        }
        Event::Next(back) => {
            use iced::advanced::widget::{Id, operate, operation::focusable::find_focused};
            let change = if back {
                widget::focus_previous()
            } else {
                widget::focus_next()
            };
            return change.chain(operate(find_focused()).map(|id| {
                let i = (0..6)
                    .find(|i| id == Id::new(format!("field-{i}")))
                    .unwrap_or(0);
                Msg::Account(Event::Reveal(i))
            }));
        }
        Event::Reveal(i) => {
            if diagnostic("--probe") {
                eprintln!("Field focus {i}")
            }
            return handle(a, Msg::Scroll(i as f32 / 5.));
        }
        Event::Confirm(value) => {
            d.confirm = value;
            d.error = None;
            return handle(a, Msg::Scroll(0.));
        }
        Event::Save => {
            if d.conflict(&a.config) || a.error {
                return Task::none();
            }
            #[cfg(target_os = "macos")]
            {
                d.history = Default::default();
            }
            d.busy = true;
            let draft = d.clone();
            return Task::perform(
                async move {
                    tokio::task::spawn_blocking(move || draft.save())
                        .await
                        .unwrap_or(Err("Cannot save. Please retry."))
                },
                |r| Msg::Account(Event::Saved(r)),
            );
        }
        Event::Saved(Err(err)) => {
            d.busy = false;
            d.error = Some(err);
            if diagnostic("--temporary-credentials") {
                eprintln!("Account save failed: {err}");
            }
            return handle(a, Msg::Scroll(0.));
        }
        Event::Cancel | Event::Saved(Ok(())) => {
            a.editing = false;
            a.editor = None;
            return handle(a, Msg::Scroll(0.));
        }
        _ => {}
    }
    Task::none()
}

#[cfg(all(test, target_os = "macos"))]
#[test]
fn field_history_is_local_and_never_restores_auth() {
    let (mut a, _) = boot(std::time::Instant::now());
    for name in ["first", "second"] {
        a.config.sources.push(Source {
            name: name.into(),
            kind: "new-api".into(),
            ..Default::default()
        });
    }
    let send = |a: &mut App, e| {
        let _ = event(a, e);
    };
    send(&mut a, Event::Edit(Some("first".into())));
    send(&mut a, Event::Input(0, "edited".into()));
    send(&mut a, Event::Input(1, "https://example.invalid".into()));
    for i in [3, 4] {
        send(&mut a, Event::Input(i, "fixture".into()));
        send(&mut a, Event::History(i, false));
        assert_eq!(a.editor.as_ref().unwrap().fields[i], "fixture");
    }
    send(&mut a, Event::History(1, false));
    send(&mut a, Event::History(1, true));
    for i in [3, 4] {
        send(&mut a, Event::History(i, true));
        assert!(a.editor.as_ref().unwrap().fields[i].is_empty());
    }
    assert_eq!(a.editor.as_ref().unwrap().fields[0], "edited");
    send(&mut a, Event::Edit(Some("second".into())));
    send(&mut a, Event::History(0, false));
    assert_eq!(a.editor.as_ref().unwrap().fields[0], "second");
    send(&mut a, Event::Input(0, "other".into()));
    send(&mut a, Event::Cancel);
    send(&mut a, Event::Edit(None));
    send(&mut a, Event::History(0, false));
    assert!(a.editor.as_ref().unwrap().fields[0].is_empty());
}
