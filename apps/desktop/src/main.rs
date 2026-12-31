mod account;
mod alerts;
mod appearance;
use pulsebar_core::i18n::{self, msg, tr};
mod dashboard;
#[cfg(target_os = "macos")]
mod history;
use dashboard::{connection, forecast, view};
mod position;
mod probe;
#[cfg(target_os = "macos")]
mod status_button;
#[cfg(target_os = "macos")]
mod surface;
use iced::{futures::SinkExt, widget::scrollable, *};
use pulsebar_core::*;
use std::collections::BTreeMap;
use tokio::sync::mpsc;
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem},
};
#[derive(Debug, Clone)]
enum Msg {
    Open,
    QuotaFocus(String, String),
    MoreIssues(usize),
    HomeHint(dashboard::HomeHint, bool),
    Present,
    Connection(connection::Event),
    Forecast(forecast::Event),
    Displays,
    #[cfg(windows)]
    Positioned,
    Menu(String),
    Hide,
    ProbeBlur,
    ProbeSize,
    #[cfg(target_os = "macos")]
    ProbeClick,
    #[cfg(target_os = "macos")]
    ProbeMenu,
    #[cfg(target_os = "macos")]
    Context,
    #[cfg(target_os = "macos")]
    HideOthers,
    #[cfg(target_os = "macos")]
    Highlight(bool),
    #[cfg(target_os = "macos")]
    Pointer(f64, f64, probe::Pointer),
    #[cfg(target_os = "macos")]
    PointerEnd,
    Flush,
    #[cfg(target_os = "macos")]
    Trim(window::Id),
    Detail(Option<String>),
    Panel(String),
    MoveRow(String, bool),
    Graphs,
    SettingsTab(u8),
    QuotaHover((String, String), bool),
    Back,
    Navigate(bool),
    EnterQuota,
    Scrolled(f32),
    ScrollApplied,
    RevealQuota(f32),
    UndoPin,
    Scroll(f32),
    CheckFocus(window::Id, u64),
    Focus(window::Id, bool),
    Ready,
    SystemTheme(bool),
    SelectTheme(Option<bool>),
    Language(&'static str),
    #[cfg(target_os = "macos")]
    ProbeTheme(bool),
    #[cfg(not(target_os = "linux"))]
    Material(window::Id, bool, bool),
    Data(Snapshot, bool),
    Loaded(Config, BTreeMap<String, mpsc::Sender<String>>, bool),
    Invalid,
    Preferences(Config),
    Toggle(String),
    Tray(String),
    MovePin(String, bool),
    AllPins,
    Adjust(&'static str, i8),
    Account(account::Event),
    Action(String, String),
}
struct App {
    started: std::time::Instant,
    tray: Option<Indicator>,
    last_display: dashboard::Display,
    tray_width: f32,
    pending: bool,
    last_hardware_write: Option<std::time::Instant>,
    #[cfg(target_os = "macos")]
    closed_panel: Option<window::Id>,
    id: Option<window::Id>,
    data: BTreeMap<String, Snapshot>,
    config: Config,
    senders: BTreeMap<String, mpsc::Sender<String>>,
    system_light: bool,
    #[cfg(target_os = "macos")]
    observer: Option<objc2::rc::Retained<appearance::Observer>>,
    glass: bool,
    focused: bool,
    focus_epoch: u64,
    quota_focus: Option<(String, String)>,
    home_scroll: scrollable::AbsoluteOffset,
    home_snap: Option<f32>,
    undo_pin: Option<(String, usize)>,
    refresh_failed: std::collections::BTreeSet<String>,
    connection: connection::State,
    forecast: forecast::State,
    checking: std::collections::BTreeSet<String>,
    memory: Vec<f32>,
    issue_page: usize,
    home_hint: Option<dashboard::HomeHint>,
    plan_labels: BTreeMap<String, String>,
    focus_window: Option<String>,
    quota_hover: Option<(String, String)>,
    panel_limit: Size,
    layout: position::Layout,
    gpu: Vec<f32>,
    stamps: [Vec<std::time::Instant>; 2],
    net: [Vec<f32>; 2],
    detail: Option<String>,
    settings: bool,
    tab: u8,
    save_error: bool,
    error: bool,
    alerts: alerts::Alerts,
    editor: Option<account::Draft>,
    editing: bool,
}
#[cfg(not(target_os = "linux"))]
struct Indicator(
    TrayIcon,
    Vec<(MenuItem, &'static str)>,
    #[cfg(target_os = "macos")] objc2::rc::Retained<status_button::PulseBarStatusTarget>,
);
#[cfg(target_os = "linux")]
struct Indicator(tokio::sync::watch::Sender<String>);
impl Indicator {
    fn translate(&self) {
        #[cfg(not(target_os = "linux"))]
        for (item, key) in &self.1 {
            item.set_text(tr(key));
        }
        #[cfg(target_os = "linux")]
        self.0.send_modify(|_| {});
    }
    fn new() -> Self {
        #[cfg(not(target_os = "linux"))]
        {
            let (tray, _, items) = build_tray();
            #[cfg(target_os = "macos")]
            let target = status_button::attach(&tray);
            Self(
                tray,
                items,
                #[cfg(target_os = "macos")]
                target,
            )
        }
        #[cfg(target_os = "linux")]
        {
            let (tx, mut rx) = tokio::sync::watch::channel(String::new());
            let (ready, wait) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                gtk::init().expect("GTK display unavailable");
                let _appearance = appearance::watch();
                position::watch();
                // A launcher-friendly one-shot panel does not require an indicator host or library.
                let indicator = (!panel_only()).then(build_tray);
                gtk::glib::MainContext::default().spawn_local(async move {
                    while rx.changed().await.is_ok() {
                        let title = rx.borrow_and_update();
                        if let Some((_, summary, items)) = &indicator {
                            for (item, key) in items {
                                item.set_text(tr(key));
                            }
                            summary.set_text(if title.is_empty() { "PulseBar" } else { &title });
                        }
                    }
                    gtk::main_quit();
                });
                ready.send(()).unwrap();
                gtk::main()
            });
            wait.recv().expect("Tray initialization failed");
            Self(tx)
        }
    }
    fn summary(&self, title: &str, _resize: bool) {
        probe::mark("write");
        #[cfg(not(target_os = "linux"))]
        {
            #[cfg(target_os = "macos")]
            {
                if _resize && let Some(item) = self.0.ns_status_item() {
                    unsafe {
                        use objc2::{class, msg_send, runtime::AnyObject};
                        let b: *mut AnyObject = msg_send![&*item, button];
                        if !b.is_null() {
                            let size = if title.contains('\n') { 9f64 } else { 13f64 };
                            let font: *mut AnyObject = if title.contains('\n') {
                                msg_send![class!(NSFont),monospacedSystemFontOfSize:size,weight:0f64]
                            } else {
                                msg_send![class!(NSFont),monospacedDigitSystemFontOfSize:size,weight:0f64]
                            };
                            let _: () = msg_send![b,setFont:font];
                            let alignment: isize = if title.contains('\n') { 0 } else { 1 };
                            let _: () = msg_send![b,setAlignment:alignment];
                        }
                    }
                }
                self.0.set_title(Some(title));
            }
            #[cfg(windows)]
            let _ = self.0.set_tooltip(Some(title));
        }
        #[cfg(target_os = "linux")]
        {
            let _ = self.0.send(title.into());
        }
    }
}
fn build_tray() -> (TrayIcon, MenuItem, Vec<(MenuItem, &'static str)>) {
    let mut items = vec![];
    probe::mark("menu");
    let menu = Menu::new();
    let summary = MenuItem::new("PulseBar", false, None);
    #[cfg(target_os = "linux")]
    menu.append(&summary).unwrap();
    for (id, label) in [
        #[cfg(target_os = "linux")]
        ("show", "Show PulseBar"),
        ("refresh", "Refresh all"),
        ("settings", "Settings"),
        ("quit", "Quit"),
    ] {
        let item = MenuItem::with_id(id, tr(label), true, None);
        menu.append(&item).unwrap();
        items.push((item, label));
    }
    let mut rgba = vec![0; 32 * 32 * 4];
    // Antialiased template, matching the pulse in the dashboard toolbar.
    let pulse = [
        (2., 17.),
        (9., 17.),
        (14., 5.),
        (20., 27.),
        (24., 15.),
        (30., 15.),
    ];
    for (i, pixel) in rgba.chunks_exact_mut(4).enumerate() {
        let (x, y) = ((i % 32) as f32, (i / 32) as f32);
        let distance = pulse
            .windows(2)
            .map(|pair| {
                let [(a, b), (c, d)] = [pair[0], pair[1]];
                let (u, v) = (c - a, d - b);
                let t = (((x - a) * u + (y - b) * v) / (u * u + v * v)).clamp(0., 1.);
                (x - a - u * t).hypot(y - b - v * t)
            })
            .fold(f32::INFINITY, f32::min);
        pixel.copy_from_slice(&[255, 255, 255, (255. * (2.1 - distance).clamp(0., 1.)) as u8]);
    }
    #[cfg(not(target_os = "macos"))]
    {
        // Hosts on these platforms need not tint template icons.
        let mask = rgba.clone();
        for i in 0usize..1024 {
            if mask[4 * i + 3] == 0
                && [i.wrapping_sub(1), i + 1, i.wrapping_sub(32), i + 32]
                    .into_iter()
                    .any(|n| n < 1024 && mask[n * 4 + 3] > 0)
            {
                rgba[4 * i..4 * i + 4].copy_from_slice(&[23, 40, 55, 255]);
            }
        }
    }
    let tray = TrayIconBuilder::new()
        .with_icon(tray_icon::Icon::from_rgba(rgba, 32, 32).unwrap())
        .with_icon_as_template(true)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .unwrap();
    #[cfg(target_os = "macos")]
    if let Some(item) = tray.ns_status_item() {
        // Match the advance of the figure spaces used by status_text.
        unsafe {
            use objc2::{class, msg_send, runtime::AnyObject};
            let button: *mut AnyObject = msg_send![&*item, button];
            if !button.is_null() {
                let font: *mut AnyObject =
                    msg_send![class!(NSFont),monospacedDigitSystemFontOfSize:13f64,weight:0f64];
                let _: () = msg_send![button,setFont:font];
                if diagnostic("--probe") {
                    probe::appearance(&*button);
                }
            }
        }
    }
    (tray, summary, items)
}
fn panel_only() -> bool {
    cfg!(target_os = "linux") && std::env::args().any(|v| v == "--panel")
}
fn diagnostics() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::args().any(|arg| arg == "--diagnostics"))
}
fn diagnostic(flag: &str) -> bool {
    diagnostics()
        && std::env::var_os("PULSEBAR_HOME").is_some()
        && std::env::args().any(|v| v == flag)
}
fn main() -> iced::Result {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--version")) {
        println!("pulsebar-desktop {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    probe::mark("main");
    if diagnostic("--temporary-credentials") {
        pulsebar_plugins_ai::accounts::temporary_credentials();
    }
    let now = std::time::Instant::now();

    #[cfg(target_os = "macos")]
    if diagnostic("--tray-only") {
        let _tray = Indicator::new();
        eprintln!("Tray created in {:?}", now.elapsed());
        unsafe {
            use objc2::{class, msg_send, runtime::AnyObject};
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let policy: isize = msg_send![app, activationPolicy];
            if policy != 1 {
                let _: bool = msg_send![app,setActivationPolicy:1isize];
            }
            let _: () = msg_send![app, run];
        }
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    return surface::run(now);
    #[cfg(not(target_os = "macos"))]
    iced::daemon("PulseBar", update, view)
        .subscription(|_| subscription())
        .theme(|a, _| theme_for(a))
        .style(|a, t| iced::daemon::Appearance {
            background_color: if !a.glass || a.config.appearance.reduce_transparency {
                t.palette().background
            } else {
                Color::TRANSPARENT
            },
            text_color: t.palette().text,
        })
        .run_with(move || boot(now))
}
// The Accessory app does not install winit's application menu. Keep its
// key equivalents local to the open panel, including while editing text.
#[cfg(target_os = "macos")]
fn app_shortcut(key: &str, mods: keyboard::Modifiers) -> Option<Msg> {
    use keyboard::Modifiers as M;
    match key {
        "q" if mods == M::COMMAND => Some(Msg::Menu("quit".into())),
        "h" if mods == M::COMMAND => Some(Msg::Hide),
        "h" if mods == M::COMMAND | M::ALT => Some(Msg::HideOthers),
        _ => None,
    }
}
#[cfg(all(test, target_os = "macos"))]
#[test]
fn accessory_shortcuts() {
    use keyboard::Modifiers as M;
    assert!(matches!(app_shortcut("q",M::COMMAND),Some(Msg::Menu(id)) if id=="quit"));
    assert!(matches!(app_shortcut("h", M::COMMAND), Some(Msg::Hide)));
    assert!(matches!(
        app_shortcut("h", M::COMMAND | M::ALT),
        Some(Msg::HideOthers)
    ));
    for key in ["a", "c", "v", "x", "z", "中", "˙"] {
        assert!(app_shortcut(key, M::COMMAND).is_none());
    }
    for mods in [
        M::empty(),
        M::ALT,
        M::COMMAND | M::SHIFT,
        M::COMMAND | M::CTRL,
        M::COMMAND | M::ALT | M::SHIFT,
    ] {
        assert!(app_shortcut("h", mods).is_none());
    }
    assert!(app_shortcut("q", M::empty()).is_none());
    assert!(app_shortcut("q", M::COMMAND | M::SHIFT).is_none());
}

fn subscription() -> Subscription<Msg> {
    Subscription::batch([
        Subscription::run(events),
        event::listen_raw(|e, _, id| match e {
            Event::Mouse(_) => {
                probe::mark("mouse");
                None
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Tab),
                modifiers,
                ..
            }) => Some(Msg::Account(account::Event::Next(modifiers.shift()))),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => Some(Msg::Account(account::Event::Cancel)),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(k),
                modifiers,
                ..
            }) if modifiers.is_empty() => {
                use keyboard::key::Named::*;
                match k {
                    ArrowLeft | ArrowUp => Some(Msg::Navigate(true)),
                    ArrowRight | ArrowDown => Some(Msg::Navigate(false)),
                    Enter => Some(Msg::EnterQuota),
                    _ => None,
                }
            }
            Event::Window(window::Event::RedrawRequested(_)) => {
                if diagnostics() {
                    probe::mark("redraw");
                    eprintln!("Redraw")
                }
                None
            }
            #[cfg(not(target_os = "macos"))]
            Event::Window(window::Event::CloseRequested) => Some(Msg::Hide),
            Event::Window(window::Event::FileDropped(path)) => path
                .to_str()
                .map(|path| Msg::Connection(connection::Event::Input(path.into()))),
            Event::Window(window::Event::Unfocused) => {
                if diagnostics() {
                    eprintln!("Blur")
                }
                Some(Msg::Focus(id, false))
            }
            Event::Window(window::Event::Focused) => {
                if diagnostics() {
                    eprintln!("Focus")
                }
                Some(Msg::Focus(id, true))
            }
            _ => None,
        }),
    ])
}
fn theme_for(a: &App) -> Theme {
    if a.config.appearance.light.unwrap_or(a.system_light) {
        Theme::Light
    } else {
        Theme::Dark
    }
}
fn boot(now: std::time::Instant) -> (App, Task<Msg>) {
    probe::mark("boot");
    (
        App {
            started: now,
            tray: None,
            last_display: Default::default(),
            tray_width: 240.,
            pending: false,
            last_hardware_write: None,
            #[cfg(target_os = "macos")]
            closed_panel: None,
            id: None,
            data: BTreeMap::new(),
            config: Config::default(),
            senders: BTreeMap::new(),
            system_light: false,
            #[cfg(target_os = "macos")]
            observer: None,
            glass: false,
            focused: false,
            focus_epoch: 0,
            quota_focus: None,
            home_scroll: Default::default(),
            home_snap: None,
            undo_pin: None,
            refresh_failed: Default::default(),
            connection: Default::default(),
            forecast: Default::default(),
            checking: Default::default(),
            memory: Vec::new(),
            issue_page: 0,
            home_hint: None,
            plan_labels: Default::default(),
            focus_window: None,
            quota_hover: None,
            panel_limit: position::DEFAULT,
            layout: Default::default(),
            gpu: Vec::new(),
            stamps: Default::default(),
            net: Default::default(),
            detail: None,
            settings: false,
            tab: 0,
            save_error: false,
            error: false,
            alerts: Default::default(),
            editor: None,
            editing: false,
        },
        Task::none(),
    )
}
fn events() -> impl iced::futures::Stream<Item = Msg> {
    stream::channel(64, |mut output| async move {
        probe::mark("subscribe");
        let (ui, mut input) = mpsc::unbounded_channel();
        let _ = appearance::SENDER.set(ui.clone());
        #[cfg(windows)]
        appearance::watch();
        if diagnostic("--probe") {
            let commands = ui.clone();
            std::thread::spawn(move || {
                for line in std::io::stdin().lines().map_while(std::result::Result::ok) {
                    let event = match line.as_str() {
                        _ if line.starts_with("field ")
                            && diagnostic("--temporary-credentials") =>
                        {
                            let Some((n, value)) = line[6..].split_once(' ') else {
                                continue;
                            };
                            let Ok(n) = n.parse() else { continue };
                            Msg::Account(account::Event::Input(n, value.into()))
                        }
                        #[cfg(target_os = "macos")]
                        "app-dark" | "app-light" => Msg::ProbeTheme(line == "app-light"),
                        "toggle" => Msg::Open,
                        "blur" => Msg::ProbeBlur,
                        "size" => Msg::ProbeSize,
                        #[cfg(target_os = "macos")]
                        "status-click" => Msg::ProbeClick,
                        #[cfg(target_os = "macos")]
                        "status-menu" => Msg::ProbeMenu,
                        #[cfg(target_os = "macos")]
                        "highlight" | "unhighlight" => Msg::Highlight(line == "highlight"),
                        "displays" => Msg::Displays,
                        _ if line.starts_with("target ")
                            && diagnostic("--temporary-credentials") =>
                        {
                            Msg::Connection(connection::Event::Input(line[7..].into()))
                        }
                        "next-field" => Msg::Account(account::Event::Next(false)),
                        "prev-field" => Msg::Account(account::Event::Next(true)),
                        #[cfg(target_os = "macos")]
                        _ if line.starts_with("click ")
                            || line.starts_with("hover ")
                            || line.starts_with("press ") =>
                        {
                            let Some((x, y)) = line[6..].split_once(' ') else {
                                continue;
                            };
                            let (Ok(x), Ok(y)) = (x.parse(), y.parse()) else {
                                continue;
                            };
                            Msg::Pointer(
                                x,
                                y,
                                match &line[..5] {
                                    "click" => probe::Pointer::Click,
                                    "press" => probe::Pointer::Press,
                                    _ => probe::Pointer::Hover,
                                },
                            )
                        }
                        _ if line.starts_with("sample ") && diagnostic("--replay") => {
                            let Some((key, value)) = line[7..].split_once(' ') else {
                                continue;
                            };
                            let Ok(value) = value.parse::<u8>() else {
                                continue;
                            };
                            let label = match key {
                                "a" => "CPU",
                                "b" => "GPU",
                                _ => continue,
                            };
                            Msg::Data(
                                Snapshot {
                                    id: key.into(),
                                    name: label.into(),
                                    summary: format!("{label} {value}%"),
                                    cards: vec![],
                                },
                                true,
                            )
                        }
                        _ if line.starts_with("frame ")
                            && (diagnostic("--layout-replay") || diagnostic("--plan-replay")) =>
                        {
                            let Ok(snapshot) = serde_json::from_str::<Snapshot>(&line[6..]) else {
                                continue;
                            };
                            if snapshot.id.starts_with("plan/")
                                && diagnostic("--temporary-credentials")
                            {
                                Msg::Data(snapshot, false)
                            } else {
                                if !diagnostic("--layout-replay")
                                    || !matches!(snapshot.id.as_str(), "sys-core" | "gpu-local")
                                {
                                    continue;
                                }
                                Msg::Data(snapshot, true)
                            }
                        }
                        "pin-system" => Msg::Tray("sys-core".into()),
                        "pin-gpu" => Msg::Tray("gpu-local".into()),
                        "cpu-minus" => Msg::Adjust("cpu", -1),
                        _ if line.starts_with("scroll ") => {
                            let Ok(y) = line[7..].parse::<f32>() else {
                                continue;
                            };
                            if !(0.0..=1.0).contains(&y) {
                                continue;
                            }
                            Msg::Scroll(y)
                        }
                        _ if line.starts_with("detail ") => Msg::Detail(Some(line[7..].into())),
                        _ if line.starts_with("panel ") => Msg::Panel(line[6..].into()),
                        _ if line.starts_with("raise ") => Msg::MoveRow(line[6..].into(), false),
                        _ if line.starts_with("lower ") => Msg::MoveRow(line[6..].into(), true),
                        _ if line.starts_with("pin ") => Msg::Tray(line[4..].into()),
                        _ if line.starts_with("toggle ") => Msg::Toggle(line[7..].into()),
                        "graphs" => Msg::Graphs,
                        "hide" => Msg::Hide,
                        "show" | "refresh" | "settings" | "light" | "solid" | "quit" => {
                            Msg::Menu(line)
                        }
                        _ => continue,
                    };
                    if commands.send(event).is_err() {
                        break;
                    }
                }
            });
        }
        let u = ui.clone();
        if panel_only() || std::env::args().any(|arg| arg == "--show") {
            let _ = ui.send(Msg::Open);
        }
        TrayIconEvent::set_event_handler(Some(move |e| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = e
            {
                probe::mark("callback");
                let _ = u.send(Msg::Open);
            }
        }));
        MenuEvent::set_event_handler(Some(move |e: MenuEvent| {
            #[cfg(target_os = "linux")]
            if matches!(e.id.0.as_str(), "show" | "settings") && gtk::is_initialized_main_thread() {
                position::capture();
            }
            let _ = ui.send(Msg::Menu(e.id.0));
        }));
        probe::mark("handlers");
        if !root().join("config.toml").exists() {
            let _ = Config::initialize();
        }
        let (tx, mut reload) = mpsc::unbounded_channel();
        let _watch = watch(tx.clone());
        if _watch.is_err() {
            eprintln!("Configuration watcher unavailable");
        }
        probe::mark("watch");
        let initial = Config::read();
        probe::mark("read");
        let mut invalid = initial.is_none();
        let mut cfg = initial.unwrap_or_default();
        let (out, mut data) = mpsc::unbounded_channel::<(u64, Snapshot, bool)>();
        let mut jobs = BTreeMap::<String, (u64, Option<(Source, bool)>, Job)>::new();
        let replay = diagnostic("--probe") && diagnostic("--layout-replay");
        let mut providers = pulsebar_plugins_ai::Session::default();
        let mut version = 0u64;
        loop {
            let mut senders = BTreeMap::new();
            let mut pending = BTreeMap::new();
            for p in pulsebar_plugins_sys::plugins()
                .into_iter()
                .chain(providers.plugins(&cfg))
                .chain(external(&cfg))
            {
                let id = p.id().to_owned();
                if cfg.disabled.contains(&id)
                    || (diagnostic("--probe")
                        && !diagnostic("--subscriptions")
                        && dashboard::is_subscription(id.as_str()))
                {
                    continue;
                }
                let source = match id.split_once('/') {
                    Some((prefix, name)) if prefix != "external" => cfg
                        .sources
                        .iter()
                        .find(|s| s.name == name)
                        .cloned()
                        .map(|mut s| {
                            s.balance_alert = None;
                            let valid = pulsebar_plugins_ai::accounts::validate(&cfg, &s).is_ok()
                                && !cfg.duplicate_plan(&s);
                            (s, valid)
                        }),
                    _ => None,
                };
                pending.insert(id, (source, p));
            }
            probe::mark("providers");
            // Keep offsets, rate limits and timers when unrelated settings change.
            jobs.retain(|id, (_, old, _)| pending.get(id).is_some_and(|(new, _)| new == old));
            for (id, (source, p)) in pending {
                let (_, _, job) = jobs.entry(id.clone()).or_insert_with(|| {
                    version += 1;
                    let token = version;
                    let tx = out.clone();
                    let job = start_observed(p, move |s, fresh| tx.send((token, s, fresh)).is_ok());
                    (token, source, job)
                });
                senders.insert(id, job.tx.clone());
            }
            probe::mark("configured");
            let _ = output
                .send(Msg::Loaded(cfg.clone(), senders, invalid))
                .await;
            loop {
                tokio::select! {
                Some(m)=input.recv()=>{if output.send(m).await.is_err(){return}},
                Some((token,s,fresh))=data.recv()=>{
                    if replay && matches!(s.id.as_str(),"sys-core"|"gpu-local"){continue;}
                    if jobs.get(&s.id).is_some_and(|(active,_,_)| *active==token) && output.send(Msg::Data(s,fresh)).await.is_err(){return}
                },
                Some(_)=reload.recv()=>{
                        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                        while reload.try_recv().is_ok(){}
                        if let Some(c)=Config::read(){
                            invalid=false;
                            if c.sources==cfg.sources && c.disabled==cfg.disabled && c.external==cfg.external{
                                cfg=c;let _=output.send(Msg::Preferences(cfg.clone())).await;
                            }else{cfg=c;break}
                        }else{let _=output.send(Msg::Invalid).await;}
                    }
                }
            }
        }
    })
}
fn update(a: &mut App, m: Msg) -> Task<Msg> {
    let before = a.id.map(|_| dashboard::height(a));
    let id = a.id;
    let deadline = |a: &App| {
        a.detail.as_ref().and_then(|key| {
            a.connection
                .deadlines
                .get(key)
                .copied()
                .map(|t| (key.clone(), t))
        })
    };
    let old = deadline(a);
    let configured = matches!(m, Msg::Loaded(..) | Msg::Preferences(_));
    let mut task = handle(a, m);
    if configured
        && a.quota_focus
            .as_ref()
            .is_some_and(|(id, _)| !a.data.contains_key(id) || a.config.panel_hidden.contains(id))
    {
        a.quota_focus = None;
    }
    if configured {
        task = Task::batch([task, forecast::configure(a)]);
    }
    if let Some((ref key, _)) = deadline(a)
        && deadline(a) != old
    {
        task = Task::batch([task, a.connection.wake(key)]);
    }
    if let Some(window) = id
        && a.id == id
        && before != Some(dashboard::height(a))
    {
        return Task::batch([
            task,
            position::reposition(window, a.layout, dashboard::height(a)),
        ]);
    }
    task
}
fn request_refresh(a: &mut App, id: &str) {
    let subscription = dashboard::is_subscription(id);
    if a.checking.contains(id)
        || (subscription && (!a.data.contains_key(id) || a.connection.waiting(id).is_some()))
    {
        return;
    }
    if a.senders
        .get(id)
        .is_none_or(|s| s.try_send(String::new()).is_err())
    {
        a.refresh_failed.insert(id.into());
        return;
    }
    a.refresh_failed.remove(id);
    a.checking.insert(id.into());
    if matches!(id, "sys-core" | "gpu-local") {
        a.last_hardware_write = None;
    }
    if id == pulsebar_plugins_ai::subscriptions::CODEX {
        a.forecast.refresh();
    }
}
impl App {
    fn home(&mut self) {
        if let Some(d) = self.editor.as_mut() {
            d.pending = None;
        }
        self.settings = false;
        self.detail = None;
        self.quota_hover = None;
        self.issue_page = 0;
        self.home_hint = None;
        self.home_scroll = Default::default();
        self.home_snap = None;
        self.quota_focus = None;
        self.focus_window = None;
        self.connection.suspend();
        self.editing = false;
    }
    fn in_section(&self) -> bool {
        self.settings || self.detail.is_some() || self.editing
    }
}
fn handle(a: &mut App, m: Msg) -> Task<Msg> {
    #[cfg(not(target_os = "linux"))]
    let old_solid = a.config.appearance.reduce_transparency;
    if matches!(
        m,
        Msg::Detail(_)
            | Msg::Menu(_)
            | Msg::Hide
            | Msg::Scroll(_)
            | Msg::Loaded(..)
            | Msg::Preferences(_)
            | Msg::Focus(_, false)
    ) {
        a.quota_hover = None;
        a.home_hint = None;
    }
    match m {
        Msg::HomeHint(hint, inside) => {
            if inside && !a.in_section() {
                a.home_hint = Some(hint)
            } else if a.home_hint.as_ref() == Some(&hint) {
                a.home_hint = None
            }
        }
        Msg::Account(account::Event::Next(back)) | Msg::Navigate(back) if !a.in_section() => {
            a.home_hint = None;
            return dashboard::quota_navigation::advance(a, back);
        }
        Msg::Navigate(_) => {}
        Msg::EnterQuota => {
            if !a.in_section()
                && let Some((id, key)) = a.quota_focus.clone()
            {
                return handle(a, Msg::QuotaFocus(id, key));
            }
        }
        // Iced widget operations alone do not invalidate a subscription-only panel.
        Msg::ScrollApplied => {}
        Msg::Scrolled(y) => {
            if !a.in_section() {
                a.home_scroll.y = y;
                a.home_snap = None;
                a.quota_hover = None;
                a.home_hint = None;
            }
        }
        Msg::RevealQuota(y) => {
            if !a.in_section() {
                a.home_scroll.y = y;
                a.home_snap = None;
                return scrollable::scroll_to(
                    scrollable::Id::new("dashboard"),
                    scrollable::AbsoluteOffset { x: 0., y },
                )
                .chain(Task::done(Msg::ScrollApplied));
            }
        }
        Msg::Back => {
            if a.detail.is_some() {
                a.detail = None;
                a.focus_window = None;
                a.quota_hover = None;
                a.connection.suspend();
                return handle(
                    a,
                    a.home_snap
                        .map_or(Msg::RevealQuota(a.home_scroll.y), Msg::Scroll),
                );
            }
            return handle(a, Msg::Menu("show".into()));
        }
        Msg::QuotaHover(key, inside) => {
            probe::mark("hover");
            // Crossing columns can dispatch the new enter before the old exit.
            if inside && !a.in_section() {
                a.quota_focus = None;
                a.home_hint = None;
                a.quota_hover = Some(key)
            } else if a.quota_hover.as_ref() == Some(&key) {
                a.quota_hover = None
            }
        }
        Msg::Connection(e) => return connection::handle(a, e),
        Msg::Forecast(e) => return forecast::handle(a, e),
        Msg::SystemTheme(light) => {
            a.system_light = light;
            if diagnostic("--probe") {
                eprintln!("System light={light}")
            }
        }
        Msg::SettingsTab(tab) => {
            a.tab = tab;
            return handle(a, Msg::Scroll(0.));
        }
        Msg::Language(v) => {
            a.save_error = Config::edit(|c| c.appearance.language = v.into()).is_err()
        }
        Msg::SelectTheme(v) => a.save_error = Config::edit(|c| c.appearance.light = v).is_err(),
        #[cfg(target_os = "macos")]
        Msg::ProbeTheme(light) => appearance::probe(light),
        Msg::Account(account::Event::Cancel)
            if !a.editing && a.detail.as_ref().is_some_and(|id| a.connection.editing(id)) =>
        {
            a.connection.close();
        }
        Msg::Account(account::Event::Cancel) if !a.editing && a.in_section() => {
            return handle(a, Msg::Back);
        }
        Msg::Account(e) => return account::event(a, e),
        Msg::MoreIssues(page) => a.issue_page = page,
        Msg::QuotaFocus(id, k) => {
            let task = handle(a, Msg::Detail(Some(id)));
            a.focus_window = Some(k);
            return task;
        }
        Msg::Detail(id) => {
            a.focus_window = None;
            a.settings = false;
            a.editing = false;
            a.connection.suspend();
            a.detail = id;
            return handle(a, Msg::Scroll(0.));
        }
        Msg::Panel(id) => {
            a.save_error = Config::edit(|c| {
                if c.panel_hidden.contains(&id) {
                    c.panel_hidden.retain(|x| x != &id)
                } else {
                    c.panel_hidden.push(id)
                }
            })
            .is_err();
        }
        Msg::MoveRow(id, down) => {
            let mut order = dashboard::ordered(a);
            if dashboard::shift(&mut order, &id, down) {
                a.save_error = Config::edit(|c| c.panel_order = order).is_err();
            }
        }
        Msg::Graphs => a.save_error = Config::edit(|c| c.tray_graphs ^= true).is_err(),
        Msg::Scroll(y) => {
            if !a.in_section() {
                a.home_snap = Some(y);
            }
            probe::mark("scroll");
            return scrollable::snap_to(
                scrollable::Id::new("dashboard"),
                scrollable::RelativeOffset { x: 0., y },
            )
            .chain(Task::done(Msg::ScrollApplied));
        }
        #[cfg(windows)]
        Msg::Positioned => {}
        Msg::Displays => {
            refresh_summary(a);
            if let Some(id) = a.id {
                a.layout = position::current(a.tray.as_ref());
                a.panel_limit = a.layout.fit(position::DEFAULT.height).1;
                #[cfg(target_os = "linux")]
                {
                    a.glass = a.layout.composite;
                }
                return position::reposition(id, a.layout, dashboard::height(a));
            }
        }
        Msg::Open => {
            probe::mark("toggle");
            if a.id.is_some() && !a.in_section() {
                return handle(a, Msg::Hide);
            }
            a.home();
            return handle(a, Msg::Present);
        }
        Msg::Present => {
            if !a.settings {
                for (id, sender) in &a.senders {
                    if pulsebar_plugins_ai::subscriptions::is_agy(id) {
                        let _ = sender.try_send("panel".into());
                    }
                }
            }
            if let Some(id) = a.id {
                a.focus_epoch = a.focus_epoch.wrapping_add(1);
                return Task::batch([handle(a, Msg::Scroll(0.)), window::gain_focus(id)]);
            }
            let layout = position::current(a.tray.as_ref());
            a.layout = layout;
            a.panel_limit = layout.fit(position::DEFAULT.height).1;
            let height = dashboard::height(a);
            let (position, size) = layout.fit(height);
            let (id, t) = window::open(window::Settings {
                size,
                position,
                #[cfg(not(target_os = "macos"))]
                exit_on_close_request: false,
                decorations: false,
                resizable: false,
                transparent: layout.composite,
                level: window::Level::AlwaysOnTop,
                ..Default::default()
            });
            a.id = Some(id);
            a.glass = cfg!(target_os = "linux") && layout.composite;
            let solid = a.config.appearance.reduce_transparency || system_solid();
            return t.then(move |id| {
                window::run_with_handle(id, move |h| {
                    #[cfg(target_os = "linux")]
                    let _ = (h, solid);
                    #[cfg(target_os = "macos")]
                    unsafe {
                        use objc2::{msg_send, runtime::AnyObject};
                        if let raw_window_handle::RawWindowHandle::AppKit(v) = h.as_raw() {
                            let view = v.ns_view.as_ptr() as *mut AnyObject;
                            let w: *mut AnyObject = msg_send![view, window];
                            let _: () = msg_send![w,setCollectionBehavior:257usize];
                            use objc2::class;
                            let app: *mut AnyObject =
                                msg_send![class!(NSApplication), sharedApplication];
                            let _: () = msg_send![app,activateIgnoringOtherApps:true];
                            let _: () =
                                msg_send![w,makeKeyAndOrderFront:std::ptr::null::<AnyObject>()];
                            let ws: *mut AnyObject =
                                msg_send![class!(NSWorkspace), sharedWorkspace];
                            let reduced: bool =
                                msg_send![ws, accessibilityDisplayShouldReduceMotion];
                            if !reduced {
                                // Do not animate a captured frame. A quota result arriving during
                                // the fade can already have resized and reanchored the panel.
                                let _: () = msg_send![w,setAlphaValue:0.0f64];
                                let _: () = msg_send![class!(NSAnimationContext), beginGrouping];
                                let context: *mut AnyObject =
                                    msg_send![class!(NSAnimationContext), currentContext];
                                let _: () = msg_send![context,setDuration:0.14f64];
                                let animator: *mut AnyObject = msg_send![w, animator];
                                let _: () = msg_send![animator,setAlphaValue:1.0f64];
                                let _: () = msg_send![class!(NSAnimationContext), endGrouping];
                            }
                            if diagnostics() {
                                let visible: bool = msg_send![w, isVisible];
                                let app: *mut AnyObject =
                                    msg_send![class!(NSApplication), sharedApplication];
                                let policy: isize = msg_send![app, activationPolicy];
                                probe::mark("window");
                                eprintln!("Panel visible={visible} activationPolicy={policy}");
                            }
                        }
                        Msg::Material(id, material(h, solid), true)
                    }
                    #[cfg(windows)]
                    {
                        position::apply(h, layout, height, true);
                        Msg::Material(
                            id,
                            !solid
                                && layout.composite
                                && window_vibrancy::apply_acrylic(h, None).is_ok(),
                            true,
                        )
                    }
                    #[cfg(target_os = "linux")]
                    Msg::Ready
                })
            });
        }
        #[cfg(not(target_os = "linux"))]
        Msg::Material(id, glass, initial) => {
            if a.id == Some(id) {
                a.glass = glass;
                if diagnostics() {
                    eprintln!("Glass {glass}")
                }
                if initial {
                    return update(a, Msg::Ready);
                }
            }
        }
        Msg::Ready => {
            if let Some(id) = a.id {
                #[cfg(target_os = "linux")]
                return Task::batch([
                    window::gain_focus(id),
                    position::reposition(id, a.layout, dashboard::height(a)),
                ]);
                #[cfg(not(target_os = "linux"))]
                return window::gain_focus(id);
            }
        }
        Msg::Focus(id, focused) => {
            // AppKit can deliver an initial blur before the first focus.
            if a.id == Some(id) {
                a.focus_epoch = a.focus_epoch.wrapping_add(1);
                let epoch = a.focus_epoch;
                a.focused = focused;
                if !focused {
                    return Task::perform(
                        async { tokio::time::sleep(std::time::Duration::from_millis(120)).await },
                        move |_| Msg::CheckFocus(id, epoch),
                    );
                }
            }
        }
        #[cfg(target_os = "macos")]
        Msg::PointerEnd => {}
        #[cfg(target_os = "macos")]
        Msg::Pointer(x, y, action) => {
            if let Some(id) = a.id {
                return window::run_with_handle(id, move |h| {
                    probe::pointer(h, x, y, action);
                    Msg::PointerEnd
                });
            }
        }
        Msg::ProbeBlur => {
            if let Some(id) = a.id {
                return update(a, Msg::Focus(id, false));
            }
        }
        Msg::CheckFocus(id, epoch) => {
            if diagnostic("--pin") || a.connection.browsing() {
                return Task::none();
            }
            if a.id == Some(id) && epoch == a.focus_epoch && !a.focused {
                return update(a, Msg::Hide);
            }
        }
        #[cfg(target_os = "macos")]
        Msg::HideOthers => unsafe {
            use objc2::{class, msg_send, runtime::AnyObject};
            let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![app,hideOtherApplications:std::ptr::null::<AnyObject>()];
        },
        Msg::Hide => {
            a.home();
            a.focused = false;
            if panel_only() {
                return iced::exit();
            }
            if let Some(id) = a.id.take() {
                if diagnostic("--probe") {
                    eprintln!("Closed")
                }
                #[cfg(target_os = "macos")]
                {
                    a.closed_panel = Some(id);
                    return Task::batch([
                        window::close(id),
                        Task::perform(
                            async { tokio::time::sleep(std::time::Duration::from_secs(5)).await },
                            move |_| Msg::Trim(id),
                        ),
                    ]);
                }
                #[cfg(not(target_os = "macos"))]
                return window::close(id);
            }
        }
        #[cfg(target_os = "macos")]
        Msg::Highlight(active) => {
            if let Some(item) = a.tray.as_ref().and_then(|t| t.0.ns_status_item()) {
                unsafe {
                    use objc2::{msg_send, runtime::AnyObject};
                    let button: *mut AnyObject = msg_send![&*item, button];
                    if !button.is_null() {
                        let _: () = msg_send![button,highlight:active];
                        let state: bool = msg_send![button, isHighlighted];
                        eprintln!("Highlighted {state}");
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        Msg::Context => {
            if let Some(tray) = &a.tray {
                tray.2.popup();
            }
        }
        #[cfg(target_os = "macos")]
        Msg::ProbeMenu => {
            if let Some(tray) = &a.tray {
                probe::status_event(&tray.0, true);
            }
        }
        #[cfg(target_os = "macos")]
        Msg::ProbeClick => {
            if let Some(tray) = &a.tray {
                eprintln!("Local status hit {}", probe::click(&tray.0));
            }
        }
        Msg::ProbeSize =>
        {
            #[cfg(target_os = "macos")]
            if let Some(r) = a.tray.as_ref().and_then(|t| t.0.rect()) {
                eprintln!("Width {}", r.size.width);
                if let Some(item) = a.tray.as_ref().and_then(|t| t.0.ns_status_item()) {
                    unsafe {
                        use objc2::{msg_send, runtime::AnyObject};
                        let b: *mut AnyObject = msg_send![&*item, button];
                        if !b.is_null() {
                            let w: *mut AnyObject = msg_send![b, window];
                            if !w.is_null() {
                                let scale: f64 = msg_send![w, backingScaleFactor];
                                let visible: bool = msg_send![w, isVisible];
                                if visible && scale > 0. {
                                    eprintln!(
                                        "Tray rect {:.0},{:.0},{:.0},{:.0}",
                                        r.position.x / scale,
                                        r.position.y / scale,
                                        r.size.width as f64 / scale,
                                        r.size.height as f64 / scale
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
        #[cfg(target_os = "macos")]
        Msg::Trim(id) => {
            if a.id.is_none() && a.closed_panel == Some(id) {
                a.closed_panel = None;
                surface::release_idle_memory();
                probe::mark("trim");
            }
        }
        Msg::Flush => {
            probe::mark("flush");
            a.pending = false;
            refresh_summary(a)
        }
        Msg::Loaded(c, s, invalid) => {
            probe::mark("loaded");
            #[cfg(target_os = "macos")]
            unsafe {
                use objc2::{class, msg_send, runtime::AnyObject};
                let app: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
                let policy: isize = msg_send![app, activationPolicy];
                if policy != 1 {
                    let _: bool = msg_send![app,setActivationPolicy:1isize];
                }
            }

            if diagnostic("--probe") {
                eprintln!(
                    "Config light={} disabled={}",
                    c.appearance.light.unwrap_or(false),
                    c.disabled.len()
                )
            }
            a.save_error = false;
            a.alerts.retain(&a.config, &c);
            if i18n::select(&c.appearance.language)
                && let Some(t) = &a.tray
            {
                t.translate();
            }
            if a.config.sources != c.sources {
                a.undo_pin = None;
                a.plan_labels = dashboard::plan_labels(&c);
            }
            a.config = c;
            a.data.retain(|id, _| {
                a.senders
                    .get(id)
                    .zip(s.get(id))
                    .is_some_and(|(old, new)| old.same_channel(new))
            });
            if !a.data.contains_key("gpu-local") {
                a.gpu.clear();
                a.stamps[1].clear();
            }
            if !a.data.contains_key("sys-core") {
                a.net = Default::default();
                a.stamps[0].clear();
                a.memory.clear();
            }
            a.checking.retain(|id| a.data.contains_key(id));
            a.refresh_failed.retain(|id| a.data.contains_key(id));
            a.connection
                .deadlines
                .retain(|key, _| a.data.contains_key(key));
            if a.detail
                .as_ref()
                .is_some_and(|k| !s.contains_key(dashboard::source(k)))
            {
                a.detail = None;
                a.connection.close();
            }
            a.senders = s;
            a.error = invalid;
            probe::mark("activated");
            // A click can arrive as soon as AppKit exposes the item. Publish
            // only after event handlers and the configuration snapshot exist.
            if a.tray.is_none() {
                #[cfg(target_os = "macos")]
                {
                    a.observer = Some(appearance::watch());
                }
                a.tray = Some(Indicator::new());
                probe::mark("created");
                eprintln!("Tray created in {:?}", a.started.elapsed());
            }
            #[cfg(target_os = "macos")]
            if diagnostic("--local-click") {
                static CLICK: std::sync::Once = std::sync::Once::new();
                CLICK.call_once(|| {
                    if !probe::click(&a.tray.as_ref().unwrap().0) {
                        eprintln!("No native target")
                    }
                });
            }
            refresh_summary(a)
        }
        Msg::Invalid => {
            if diagnostic("--probe") {
                eprintln!("Rejected")
            }
            a.error = true
        }
        Msg::Preferences(c) => {
            if diagnostic("--probe") {
                eprintln!(
                    "Config light={} disabled={}",
                    c.appearance.light.unwrap_or(false),
                    c.disabled.len()
                )
            }
            a.save_error = false;
            a.alerts.retain(&a.config, &c);
            if i18n::select(&c.appearance.language)
                && let Some(t) = &a.tray
            {
                t.translate();
            }
            a.config = c;
            a.error = false;
            refresh_summary(a)
        }
        Msg::AllPins => {
            a.tab = 0;
            return handle(a, Msg::Menu("settings".into()));
        }
        Msg::MovePin(key, down) => {
            a.save_error = Config::edit(|c| {
                dashboard::shift(&mut c.tray, &key, down);
            })
            .is_err()
        }
        Msg::Tray(id) => {
            let mut removed = None;
            a.save_error = Config::edit(|c| {
                removed = c
                    .tray
                    .iter()
                    .position(|k| k == &id)
                    .map(|i| (id.clone(), i));
                toggle_summary(&mut c.tray, id)
            })
            .is_err();
            if !a.save_error {
                a.undo_pin = removed;
            }
        }
        Msg::UndoPin => {
            if let Some((key, index)) = a.undo_pin.clone() {
                a.save_error = Config::edit(|c| restore_pin(&mut c.tray, key, index)).is_err();
                if !a.save_error {
                    a.undo_pin = None;
                }
            }
        }
        Msg::Adjust(key, delta) => {
            a.save_error = Config::edit(move |c| {
                let limit = if key == "vram" {
                    &mut c.vram_alert
                } else if key == "cpu" {
                    &mut c.cpu_alert
                } else {
                    &mut c.memory_alert
                };
                if let Some(value) = limit {
                    *value = (*value + f64::from(delta)).clamp(0., 100.)
                }
            })
            .is_err();
        }
        Msg::Toggle(id) => {
            if let Some(d) = a.editor.as_mut()
                && d.before.as_ref().is_some_and(|s| s.account_id() == id)
            {
                d.pending = None;
                d.preview = None;
            }
            if a.connection.editing(&id) {
                a.connection.close();
            }
            a.save_error = Config::edit(move |c| {
                if c.disabled.contains(&id) {
                    c.disabled.retain(|x| x != &id)
                } else {
                    c.disabled.push(id)
                }
            })
            .is_err();
        }
        Msg::Action(id, act) => {
            if act.is_empty() {
                request_refresh(a, &id)
            } else if let Some(s) = a.senders.get(&id) {
                let _ = s.try_send(act);
            }
        }
        Msg::Menu(id) => match id.as_str() {
            "quit" => {
                a.connection.close();
                return iced::exit();
            }
            "refresh" => {
                for id in a.senders.keys().cloned().collect::<Vec<_>>() {
                    request_refresh(a, &id)
                }
            }
            "settings" | "show" => {
                a.home();
                a.settings = id == "settings";
                return handle(a, Msg::Present);
            }
            "light" | "solid" | "cpu" | "alert" | "vram" => {
                a.save_error = Config::edit(|c| match id.as_str() {
                    "light" => c.appearance.light = Some(!c.appearance.light.unwrap_or(false)),
                    "solid" => c.appearance.reduce_transparency ^= true,
                    _ => {
                        let v = if id == "vram" {
                            &mut c.vram_alert
                        } else if id == "cpu" {
                            &mut c.cpu_alert
                        } else {
                            &mut c.memory_alert
                        };
                        *v = if v.is_some() { None } else { Some(90.) }
                    }
                })
                .is_err()
            }
            _ => {}
        },
        Msg::Data(s, fresh) => {
            if matches!(a.home_hint,Some(dashboard::HomeHint::History(id)) if id==s.id) {
                a.home_hint = None;
            }
            a.checking.remove(&s.id);
            a.refresh_failed.remove(&s.id);
            for target in [&mut a.quota_focus, &mut a.quota_hover] {
                if let Some((id, key)) = target
                    && id == &s.id
                    && !pulsebar_plugins_ai::subscriptions::reading(&s).is_some_and(|r| {
                        r.available && r.error.is_none() && r.windows().any(|(k, _)| k == key)
                    })
                {
                    *target = None;
                }
            }
            if dashboard::is_subscription(s.id.as_str()) {
                a.connection.observe(&s);
            }
            if diagnostics() {
                probe::mark(match s.id.as_str() {
                    "sys-core" => "cpu",
                    "gpu-local" => "gpu",
                    id if id.starts_with("plan/") => "plan",
                    _ => "other",
                });
                eprintln!("Snapshot open={}", a.id.is_some())
            }
            if s.id == "gpu-local" {
                if let Some(value) = dashboard::load(&s) {
                    a.stamps[1].push(std::time::Instant::now());
                    a.gpu.push(value);
                    if a.gpu.len() > 40 {
                        a.gpu.remove(0);
                        a.stamps[1].remove(0);
                    }
                } else {
                    a.gpu.clear();
                    a.stamps[1].clear()
                }
            }
            if s.id == "sys-core" {
                if let Some(n) = dashboard::memory_load(&s) {
                    a.memory.push(n);
                    if a.memory.len() > 60 {
                        a.memory.remove(0);
                    }
                } else {
                    a.memory.clear();
                }
                a.stamps[0].push(std::time::Instant::now());
                if a.stamps[0].len() > 60 {
                    a.stamps[0].remove(0);
                }
                if let Some(values) = dashboard::rates(&s) {
                    for (pts, v) in a.net.iter_mut().zip(values) {
                        pts.push(v);
                        if pts.len() > 60 {
                            pts.remove(0);
                        }
                    }
                } else {
                    a.net = Default::default();
                }
            }
            if fresh {
                for body in a.alerts.observe(&a.config, &s) {
                    if diagnostics() {
                        eprintln!("Simulated threshold notification");
                    } else {
                        std::thread::spawn(move || {
                            let _ = notify_rust::Notification::new()
                                .summary("PulseBar")
                                .body(&body)
                                .show();
                        });
                    }
                }
            }
            let urgent = s.cards.iter().any(|c| {
                matches!(
                    c,
                    Card::MetricValue {
                        status: pulsebar_core::Status::Alert,
                        ..
                    }
                )
            });
            let changed = a.config.tray.iter().any(|k| dashboard::source(k) == s.id);
            // Only pace background hardware title writes. Samples, history,
            // notifications and subscription updates always run at full rate.
            let pace = cfg!(target_os = "macos")
                && a.id.is_none()
                && a.tray.is_some()
                && defer_title(
                    a.data.get(&s.id),
                    &s,
                    a.last_hardware_write.map(|t| t.elapsed()),
                );
            a.data.insert(s.id.clone(), s);
            if !changed || pace {
                return Task::none();
            }
            // A visible macOS panel already redraws on Data. A second Flush
            // would rebuild the same view solely to update the tray.
            let visible_panel = cfg!(target_os = "macos") && a.id.is_some();
            if !visible_panel && a.config.tray.len() > 1 && !urgent {
                if !a.pending {
                    a.pending = true;
                    return Task::perform(
                        async { tokio::time::sleep(std::time::Duration::from_millis(12)).await },
                        |_| Msg::Flush,
                    );
                }
            } else {
                refresh_summary(a);
            }
        }
    }
    #[cfg(windows)]
    if old_solid != a.config.appearance.reduce_transparency
        && let Some(id) = a.id
    {
        let solid = a.config.appearance.reduce_transparency;
        return window::run_with_handle(id, move |h| {
            let glass = if solid {
                let _ = window_vibrancy::clear_acrylic(h);
                false
            } else {
                window_vibrancy::apply_acrylic(h, None).is_ok()
            };
            Msg::Material(id, glass, false)
        });
    }
    #[cfg(target_os = "macos")]
    if old_solid != a.config.appearance.reduce_transparency
        && let Some(id) = a.id
    {
        let solid = a.config.appearance.reduce_transparency || system_solid();
        return window::run_with_handle(id, move |h| Msg::Material(id, material(h, solid), false));
    }
    Task::none()
}
fn system_solid() -> bool {
    #[cfg(target_os = "macos")]
    unsafe {
        use objc2::{class, msg_send, runtime::AnyObject};
        let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let v: bool = msg_send![ws, accessibilityDisplayShouldReduceTransparency];
        v
    }
    #[cfg(not(target_os = "macos"))]
    false
}
fn status_text(raw: &str) -> String {
    // A figure space occupies the width of a digit in the status bar font.
    if let Some((label, percent)) = raw.split_once(' ')
        && matches!(label, "CPU" | "GPU")
        && let Some(value) = percent.strip_suffix('%')
        && value.len() < 3
        && !value.is_empty()
        && value.bytes().all(|c| c.is_ascii_digit())
    {
        return format!("{label} {value: >3}%");
    }
    raw.to_owned()
}
fn defer_title(
    previous: Option<&Snapshot>,
    next: &Snapshot,
    elapsed: Option<std::time::Duration>,
) -> bool {
    if !matches!(next.id.as_str(), "sys-core" | "gpu-local")
        || elapsed.is_none_or(|t| t.as_secs() >= 6)
    {
        return false;
    }
    let normal = |s: &Snapshot| {
        !s.cards.is_empty()
            && !s.cards.iter().any(|c| {
                matches!(
                    c,
                    Card::MetricValue {
                        status: Status::Alert | Status::Warn,
                        ..
                    }
                )
            })
    };
    previous.is_some_and(|old| {
        normal(old)
            && normal(next)
            && old.cards.len() == next.cards.len()
            && old.summary.contains("Unknown") == next.summary.contains("Unknown")
    })
}

#[test]
fn background_title_only_coalesces_routine_hardware() {
    let mut s = Snapshot {
        id: "sys-core".into(),
        name: String::new(),
        summary: "CPU 32%".into(),
        cards: vec![metric("CPU", 32, "%")],
    };
    let recent = Some(std::time::Duration::from_secs(2));
    assert!(defer_title(Some(&s), &s, recent));
    assert!(!defer_title(Some(&s), &s, None));
    assert!(!defer_title(None, &s, recent));
    assert!(!defer_title(
        Some(&s),
        &s,
        Some(std::time::Duration::from_secs(6))
    ));
    let ok = s.clone();
    if let Card::MetricValue { status, .. } = &mut s.cards[0] {
        *status = Status::Alert;
    }
    assert!(!defer_title(Some(&ok), &s, recent));
    assert!(!defer_title(Some(&s), &ok, recent));
    s = ok;
    s.id = "plan/account".into();
    assert!(!defer_title(Some(&s), &s, recent));
}

fn refresh_summary(a: &mut App) {
    #[cfg(target_os = "macos")]
    if let Some(tray) = &a.tray {
        a.tray_width = position::tray_width(tray);
        if diagnostic("--small-tray") {
            a.tray_width = a.tray_width.min(108.);
        }
    }
    let display = dashboard::summary(a);
    let title = &display.title;
    if let Some(tray) = &a.tray
        && &a.last_display.title != title
    {
        a.last_hardware_write = Some(std::time::Instant::now());
        tray.summary(
            title,
            title.contains('\n') != a.last_display.title.contains('\n'),
        );
    }
    a.last_display = display;
}

fn restore_pin(ids: &mut Vec<String>, key: String, index: usize) {
    if !ids.contains(&key) {
        ids.insert(index.min(ids.len()), key)
    }
}
fn toggle_summary(ids: &mut Vec<String>, id: String) {
    if ids.contains(&id) {
        ids.retain(|item| item != &id)
    } else {
        ids.push(id)
    }
}
#[test]
fn tray_multiple_and_middle_removal() {
    let mut tray = vec![];
    for id in ["first", "second", "third"] {
        toggle_summary(&mut tray, id.into())
    }
    assert_eq!(tray, ["first", "second", "third"]);
    toggle_summary(&mut tray, "second".into());
    assert_eq!(tray, ["first", "third"]);
    for id in ["first", "third"] {
        toggle_summary(&mut tray, id.into())
    }
    assert!(tray.is_empty());
}

// softbuffer renders into a sublayer of WinitView. A visual-effect subview
// there covers the pixels and intercepts clicks. Install on the parent so
// window-vibrancy orders it below the whole content view instead.
#[cfg(target_os = "macos")]
fn material(h: raw_window_handle::WindowHandle<'_>, solid: bool) -> bool {
    use objc2::{msg_send, runtime::AnyObject};
    use raw_window_handle::{AppKitWindowHandle, RawWindowHandle, WindowHandle};
    let RawWindowHandle::AppKit(v) = h.as_raw() else {
        return false;
    };
    // Called synchronously on AppKit's main thread. The window owns both
    // views for the duration of this handle callback.
    unsafe {
        let view = v.ns_view.as_ptr() as *mut AnyObject;
        let parent: *mut AnyObject = msg_send![view, superview];
        let Some(ptr) = std::ptr::NonNull::new(parent) else {
            return false;
        };
        let host =
            WindowHandle::borrow_raw(RawWindowHandle::AppKit(AppKitWindowHandle::new(ptr.cast())));
        if window_vibrancy::clear_vibrancy(host).is_err() || solid {
            return false;
        }
        window_vibrancy::apply_vibrancy(
            host,
            window_vibrancy::NSVisualEffectMaterial::HudWindow,
            None,
            Some(20.),
        )
        .is_ok()
    }
}

#[test]
fn quota_hover_crossing_and_navigation() {
    let (mut app, _) = boot(std::time::Instant::now());
    let left = ("codex-subscription".to_owned(), "5h".to_owned());
    let right = (left.0.clone(), "7d".to_owned());
    for (key, enter) in [(&right, true), (&left, true), (&right, false)] {
        let _ = handle(&mut app, Msg::QuotaHover(key.clone(), enter));
    }
    assert_eq!(app.quota_hover.as_ref(), Some(&left));
    let _ = handle(&mut app, Msg::QuotaHover(left.clone(), false));
    assert_eq!(app.quota_hover, None);
    let _ = handle(&mut app, Msg::QuotaHover(left, true));
    let _ = handle(&mut app, Msg::Detail(Some(right.0)));
    assert_eq!(app.quota_hover, None);
}

#[test]
fn opening_the_overview_only_signals_cli_antigravity() {
    use pulsebar_plugins_ai::subscriptions::{AGY, AGY_B, CODEX, is_agy};
    let (mut a, _) = boot(std::time::Instant::now());
    let (tx, mut agy) = mpsc::channel(4);
    let (other, mut codex) = mpsc::channel(4);
    a.senders.insert(AGY.into(), tx.clone());
    a.senders.insert(AGY_B.into(), tx);
    a.senders.insert(CODEX.into(), other);
    a.id = Some(window::Id::unique());
    let _ = handle(&mut a, Msg::Menu("settings".into()));
    assert!(agy.try_recv().is_err());
    let _ = handle(&mut a, Msg::Open);
    for id in [AGY, AGY_B] {
        if is_agy(id) {
            assert_eq!(agy.try_recv().unwrap(), "panel");
        }
    }
    let _ = handle(&mut a, Msg::Open);
    assert!(agy.try_recv().is_err());
    assert!(codex.try_recv().is_err());
}

#[test]
fn tray_returns_home_and_keeps_draft_private() {
    let (mut a, _) = boot(std::time::Instant::now());
    let id = window::Id::unique();
    a.id = Some(id);
    let _ = handle(&mut a, Msg::Menu("settings".into()));
    assert!(a.settings);
    let _ = handle(&mut a, Msg::Account(account::Event::Edit(None)));
    let _ = handle(
        &mut a,
        Msg::Account(account::Event::Input(0, "Draft".into())),
    );
    let _ = handle(&mut a, Msg::Focus(id, false));
    let epoch = a.focus_epoch;
    let _ = handle(&mut a, Msg::Open);
    let _ = handle(&mut a, Msg::CheckFocus(id, epoch));
    assert!(a.id.is_some());
    assert!(!a.in_section());
    let _ = handle(&mut a, Msg::Account(account::Event::Cancel));
    let _ = handle(&mut a, Msg::Menu("settings".into()));
    assert!(!a.editing);
    let _ = handle(&mut a, Msg::Account(account::Event::Edit(None)));
    assert!(a.editing);
    assert_eq!(a.editor.as_ref().unwrap().fields[0], "Draft");
    let _ = handle(&mut a, Msg::Hide);
    assert!(!a.in_section() && a.editor.is_some());
    a.id = Some(id);
    let _ = handle(&mut a, Msg::Detail(Some("sys-core".into())));
    let _ = handle(&mut a, Msg::Open);
    assert!(!a.in_section() && a.id.is_some());
    let _ = handle(&mut a, Msg::Open);
    assert!(a.id.is_none());
}

#[test]
fn language_switch_keeps_live_state() {
    // Isolate process-wide locale from tests asserting English UI strings.
    if std::env::var_os("PULSEBAR_LANGUAGE_TEST").is_none() {
        assert!(
            std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "language_switch_keeps_live_state"])
                .env("PULSEBAR_LANGUAGE_TEST", "1")
                .status()
                .unwrap()
                .success()
        );
        return;
    }
    let (mut app, _) = boot(std::time::Instant::now());
    let (tx, mut rx) = mpsc::channel(1);
    app.senders.insert("codex-subscription".into(), tx);
    app.config.tray = vec!["@memory".into(), "@disk".into()];
    app.config.memory_alert = Some(50.);
    let s = Snapshot {
        id: "sys-core".into(),
        name: "System".into(),
        summary: String::new(),
        cards: ["Memory", "Disk"]
            .map(|label| Card::ProgressBar {
                label: label.into(),
                used: 3.,
                total: 4.,
                unit: "GiB".into(),
                reset_hint: None,
            })
            .into(),
    };
    assert_eq!(app.alerts.observe(&app.config, &s).len(), 1);
    app.data.insert(s.id.clone(), s);
    let _ = handle(&mut app, Msg::Account(account::Event::Edit(None)));
    let _ = handle(
        &mut app,
        Msg::Account(account::Event::Input(0, "Memory".into())),
    );
    for (lang, label) in [("zh-CN", "磁盘"), ("en", "Disk")] {
        let mut config = app.config.clone();
        config.appearance.language = lang.into();
        let _ = handle(&mut app, Msg::Preferences(config));
        assert!(app.editing);
        assert_eq!(app.editor.as_ref().unwrap().fields[0], "Memory");
        assert!(app.last_display.title.contains(label));
        assert_eq!(app.last_display.title.matches("75%").count(), 2);
        assert!(
            app.alerts
                .observe(&app.config, &app.data["sys-core"])
                .is_empty()
        );
        assert_eq!(rx.try_recv(), Err(mpsc::error::TryRecvError::Empty));
    }
}

#[test]
fn refresh_scope_backoff_and_delivery() {
    use pulsebar_plugins_ai::subscriptions::{CLAUDE, CODEX};
    let (mut a, _) = boot(std::time::Instant::now());
    let (tx, mut cli) = mpsc::channel(1);
    let (other, mut rest) = mpsc::channel(1);
    a.senders.insert(CODEX.into(), tx);
    a.senders.insert(CLAUDE.into(), other);
    request_refresh(&mut a, CODEX);
    assert!(cli.try_recv().is_err());
    for id in [CODEX, CLAUDE] {
        a.data.insert(
            id.into(),
            Snapshot {
                id: id.into(),
                name: id.into(),
                summary: String::new(),
                cards: vec![],
            },
        );
    }
    let _ = handle(&mut a, Msg::Detail(Some(CODEX.into())));
    for _ in 0..3 {
        let _ = handle(&mut a, Msg::Action(CODEX.into(), String::new()));
    }
    assert_eq!(cli.try_recv().unwrap(), "");
    assert!(rest.try_recv().is_err());
    request_refresh(&mut a, CODEX);
    assert!(cli.try_recv().is_err());
    let mut response = a.data[CODEX].clone();
    let due = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis()
        + 60_000;
    response.cards = vec![
        warning("Availability", "rate_limited"),
        metric("Refresh at", due, "unix-ms"),
    ];
    let _ = handle(&mut a, Msg::Data(response, true));
    assert!(!a.checking.contains(CODEX));
    let _ = handle(&mut a, Msg::Back);
    let _ = handle(&mut a, Msg::Menu("refresh".into()));
    assert!(cli.try_recv().is_err());
    assert_eq!(rest.try_recv().unwrap(), "");
    a.connection.deadlines.clear();
    a.senders[CODEX].try_send("busy".into()).unwrap();
    request_refresh(&mut a, CODEX);
    assert!(a.refresh_failed.contains(CODEX) && !a.checking.contains(CODEX));
    assert_eq!(cli.try_recv().unwrap(), "busy");
    request_refresh(&mut a, CODEX);
    assert!(!a.refresh_failed.contains(CODEX) && a.checking.contains(CODEX));
}

#[test]
fn restore_pin_is_bounded_and_idempotent() {
    let mut ids = vec!["cpu".into(), "gpu".into()];
    restore_pin(&mut ids, "net".into(), 1);
    restore_pin(&mut ids, "net".into(), 1);
    restore_pin(&mut ids, "disk".into(), 20);
    assert_eq!(ids, ["cpu", "net", "gpu", "disk"]);
}

#[test]
fn undo_only_consumed_after_persistence() {
    // Config::edit reads the process environment. Never change it in the test runner.
    if std::env::var_os("PULSEBAR_UNDO_FIXTURE").is_none() {
        let folder = std::env::temp_dir().join(format!("pulsebar-undo-{}", std::process::id()));
        std::fs::create_dir(&folder).unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "undo_only_consumed_after_persistence"])
            .env("PULSEBAR_UNDO_FIXTURE", "1")
            .env("PULSEBAR_HOME", &folder)
            .status()
            .unwrap();
        std::fs::remove_dir_all(folder).unwrap();
        assert!(result.success());
        return;
    }
    let file = root().join("config.toml");
    assert!(!file.exists());
    let (mut a, _) = boot(std::time::Instant::now());
    let remove = Msg::Tray("gpu-local".into());
    let _ = handle(&mut a, remove.clone());
    assert!(a.save_error && a.undo_pin.is_none());
    std::fs::write(&file, "tray=['sys-core','gpu-local','@disk']").unwrap();
    let _ = handle(&mut a, remove);
    let saved = std::fs::read(&file).unwrap();
    assert_eq!(Config::read().unwrap().tray, ["sys-core", "@disk"]);
    std::fs::write(&file, "tray=[").unwrap();
    let _ = handle(&mut a, Msg::UndoPin);
    assert!(a.save_error && a.undo_pin.is_some());
    std::fs::write(&file, saved).unwrap();
    let _ = handle(&mut a, Msg::UndoPin);
    assert!(!a.save_error && a.undo_pin.is_none());
    assert_eq!(
        Config::read().unwrap().tray,
        ["sys-core", "gpu-local", "@disk"]
    );
}
