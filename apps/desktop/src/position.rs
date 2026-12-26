//! One coordinate space per layout: AppKit points or native pixels.
//! Keep the anchor across content resizes, never extrapolate a display from a click.
use iced::{Point, Size, window};
pub const DEFAULT: Size = Size::new(352., 480.);
#[derive(Clone, Copy, Debug, Default)]
pub struct Layout {
    work: Option<[f32; 4]>,
    anchor: Option<Point>,
    scale: f32,
    pub composite: bool,
}

pub fn changed() {
    if let Some(tx) = super::appearance::SENDER.get() {
        let _ = tx.send(super::Msg::Displays);
    }
}

impl Layout {
    fn new(work: [f32; 4], anchor: Option<Point>, scale: f32, composite: bool) -> Self {
        let [l, t, r, b] = work;
        if !work.into_iter().all(f32::is_finite)
            || r <= l
            || b <= t
            || !scale.is_finite()
            || scale <= 0.
        {
            return Self::default();
        }
        Self {
            work: Some(work),
            anchor,
            scale,
            composite,
        }
    }

    pub fn fit(self, height: f32) -> (window::Position, Size) {
        let max = if super::diagnostic("--compact-probe") {
            Size::new(320., 300.)
        } else if super::diagnostic("--narrow-probe") {
            Size::new(320., 480.)
        } else if super::diagnostic("--wide-probe") {
            Size::new(360., 480.)
        } else {
            DEFAULT
        };
        let mut size = Size::new(max.width, height.min(max.height));
        let Some([l, t, r, b]) = self.work else {
            return (window::Position::Default, size);
        };
        let s = self.scale;
        size.width = size.width.min((r - l) / s);
        size.height = size.height.min((b - t) / s);
        let Some(p) = self.anchor else {
            return (window::Position::Default, size);
        };
        let (w, h) = ((size.width * s).round(), (size.height * s).round());
        // The nearest work-area edge also handles an auto-hidden taskbar.
        let edges = [
            (p.y - t).abs(),
            (p.y - b).abs(),
            (p.x - l).abs(),
            (p.x - r).abs(),
        ];
        let gap = 5. * s;
        let edge = if p.y < t {
            0
        } else if p.y >= b {
            1
        } else if p.x < l {
            2
        } else if p.x >= r {
            3
        } else {
            (0..4)
                .min_by(|&a, &b| edges[a].total_cmp(&edges[b]))
                .unwrap()
        };
        let (x, y) = match edge {
            0 => (p.x - w / 2., t + gap),
            1 => (p.x - w / 2., b - gap - h),
            2 => (l + gap, p.y - h / 2.),
            _ => (r - gap - w, p.y - h / 2.),
        };
        let point = Point::new(
            x.round().clamp(l, (r - w).max(l)) / s,
            y.round().clamp(t, (b - h).max(t)) / s,
        );
        (window::Position::Specific(point), size)
    }
}

// Status items grow leftward from the button's right edge. Reserve the
// application menus' third of the bar, and respect the camera exclusion zone.
#[cfg(target_os = "macos")]
pub fn tray_width(tray: &super::Indicator) -> f32 {
    use objc2::{msg_send, runtime::AnyObject, sel};
    use objc2_foundation::NSRect;
    let Some(item) = tray.0.ns_status_item() else {
        return 0.;
    };
    unsafe {
        let button: *mut AnyObject = msg_send![&*item, button];
        if button.is_null() {
            return 0.;
        }
        let window: *mut AnyObject = msg_send![button, window];
        if window.is_null() {
            return 0.;
        }
        let screen: *mut AnyObject = msg_send![window, screen];
        if screen.is_null() {
            return 0.;
        }
        let frame: NSRect = msg_send![screen, frame];
        let rect: NSRect = msg_send![window, frame];
        let mut left = frame.origin.x + frame.size.width / 3.;
        let safe: bool = msg_send![screen,respondsToSelector:sel!(auxiliaryTopRightArea)];
        if safe {
            let area: NSRect = msg_send![screen, auxiliaryTopRightArea];
            if area.size.width > 0. {
                left = left.max(area.origin.x)
            }
        }
        let right = (rect.origin.x + rect.size.width).min(frame.origin.x + frame.size.width);
        // Template icon, system padding and a margin for small width changes.
        (right - left - 48.).clamp(0., frame.size.width * 0.21) as f32
    }
}
#[cfg(target_os = "macos")]
pub fn current(tray: Option<&super::Indicator>) -> Layout {
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::{NSPoint, NSRect};
    unsafe {
        let screens: *mut AnyObject = msg_send![class!(NSScreen), screens];
        let n: usize = msg_send![screens, count];
        if n == 0 {
            return Layout::default();
        }
        let first: *mut AnyObject = msg_send![screens, firstObject];
        let primary: NSRect = msg_send![first, frame];
        let h = primary.size.height;
        let mouse: NSPoint = msg_send![class!(NSEvent), mouseLocation];
        let mut item_center = None;
        if let Some(item) = tray.and_then(|t| t.0.ns_status_item()) {
            let button: *mut AnyObject = msg_send![&*item, button];
            if !button.is_null() {
                let w: *mut AnyObject = msg_send![button, window];
                if !w.is_null() {
                    let f: NSRect = msg_send![w, frame];
                    item_center = Some(NSPoint::new(
                        f.origin.x + f.size.width / 2.,
                        f.origin.y + f.size.height / 2.,
                    ));
                }
            }
        }
        // The same item may be mirrored on a secondary menu bar.
        let mut best = (0, Layout::default());
        for i in 0..n {
            let s: *mut AnyObject = msg_send![screens,objectAtIndex:i];
            let f: NSRect = msg_send![s, frame];
            let v: NSRect = msg_send![s, visibleFrame];
            let inside = |p: NSPoint| {
                p.x >= f.origin.x
                    && p.x < f.origin.x + f.size.width
                    && p.y >= f.origin.y
                    && p.y <= f.origin.y + f.size.height
            };
            let center = item_center.filter(|p| inside(*p));
            let menu = inside(mouse) && mouse.y >= v.origin.y + v.size.height;
            let rank = if menu {
                4
            } else if center.is_some() {
                3
            } else if inside(mouse) {
                2
            } else {
                1
            };
            if rank > best.0 {
                let top = (h - v.origin.y - v.size.height) as f32;
                let x = center.unwrap_or(mouse).x as f32;
                best = (
                    rank,
                    Layout::new(
                        [
                            v.origin.x as _,
                            top,
                            (v.origin.x + v.size.width) as _,
                            (h - v.origin.y) as _,
                        ],
                        Some(Point::new(x, top)),
                        1.,
                        true,
                    ),
                );
            }
        }
        best.1
    }
}

#[cfg(windows)]
pub fn current(tray: Option<&super::Indicator>) -> Layout {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        UI::{
            HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
            WindowsAndMessaging::GetCursorPos,
        },
    };
    unsafe {
        let mut p = POINT::default();
        if let Some(r) = tray
            .and_then(|t| t.0.rect())
            .filter(|r| r.size.width > 0 && r.size.height > 0)
        {
            p.x = r.position.x.round() as i32 + r.size.width as i32 / 2;
            p.y = r.position.y.round() as i32 + r.size.height as i32 / 2;
        } else if GetCursorPos(&mut p) == 0 {
            return Layout::default();
        }
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return Layout::default();
        }
        let (mut x, mut y) = (96, 96);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) != 0 {
            x = 96
        }
        let w = info.rcWork;
        Layout::new(
            [w.left, w.top, w.right, w.bottom].map(|v| v as f32),
            Some(Point::new(p.x as _, p.y as _)),
            x as f32 / 96.,
            true,
        )
    }
}

#[cfg(windows)]
pub fn apply(h: raw_window_handle::WindowHandle<'_>, layout: Layout, height: f32, initial: bool) {
    use windows_sys::Win32::{
        Foundation::HWND,
        UI::{Shell::*, WindowsAndMessaging::*},
    };
    unsafe extern "system" fn events(
        hwnd: HWND,
        msg: u32,
        w: usize,
        l: isize,
        id: usize,
        _: usize,
    ) -> isize {
        unsafe {
            if msg == WM_NCDESTROY {
                RemoveWindowSubclass(hwnd, Some(events), id);
            }
            let result = DefSubclassProc(hwnd, msg, w, l);
            if matches!(msg, WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_DPICHANGED) {
                changed();
            }
            result
        }
    }
    if let raw_window_handle::RawWindowHandle::Win32(raw) = h.as_raw() {
        let hwnd = raw.hwnd.get() as HWND;
        unsafe {
            if initial {
                SetWindowSubclass(hwnd, Some(events), 1, 0);
            }
            if let (window::Position::Specific(p), size) = layout.fit(height) {
                // Winit can initially use the primary monitor's DPI.
                let px = |n: f32| (n * layout.scale).round() as i32;
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    px(p.x),
                    px(p.y),
                    px(size.width),
                    px(size.height),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use gtk::{gdk, prelude::*};
    static LAST: std::sync::Mutex<Option<Layout>> = std::sync::Mutex::new(None);
    pub fn current(_: Option<&super::super::Indicator>) -> Layout {
        LAST.lock().unwrap().unwrap_or_default()
    }
    // GDK objects stay on the GTK thread. Only geometry crosses to Iced.
    pub fn capture() {
        let snapshot = sample();
        *LAST.lock().unwrap() = snapshot;
    }
    fn sample() -> Option<Layout> {
        let d = gdk::Display::default()?;
        let screen = d.default_screen();
        let x11 = d.type_().name() == "GdkX11Display"
            && std::env::var_os("WAYLAND_DISPLAY").is_none()
            && std::env::var_os("WAYLAND_SOCKET").is_none();
        let pointer = if x11 {
            d.default_seat()?.pointer().map(|p| p.position())
        } else {
            None
        };
        let m = pointer
            .as_ref()
            .and_then(|(_, x, y)| d.monitor_at_point(*x, *y))
            .or_else(|| d.primary_monitor())
            .or_else(|| d.monitor(0))?;
        let w = m.workarea();
        let s = m.scale_factor().max(1) as f32;
        let p = pointer.map(|(_, x, y)| Point::new(x as f32 * s, y as f32 * s));
        let work = [w.x(), w.y(), w.x() + w.width(), w.y() + w.height()].map(|v| v as f32 * s);
        Some(Layout::new(
            work,
            p,
            s,
            screen.is_composited() && screen.rgba_visual().is_some(),
        ))
    }
    fn refresh() {
        capture();
        changed()
    }
    pub fn watch() {
        capture();
        if let Some(d) = gdk::Display::default() {
            let screen = d.default_screen();
            screen.connect_monitors_changed(|_| refresh());
            screen.connect_composited_changed(|_| refresh());
            for i in 0..d.n_monitors() {
                if let Some(m) = d.monitor(i) {
                    m.connect_workarea_notify(|_| refresh());
                }
            }
            d.connect_monitor_added(|_, m| {
                m.connect_workarea_notify(|_| refresh());
                refresh()
            });
        }
    }
}
#[cfg(target_os = "linux")]
pub use linux::*;

pub fn reposition(id: window::Id, layout: Layout, height: f32) -> iced::Task<super::Msg> {
    #[cfg(windows)]
    if layout.work.is_some() {
        return window::run_with_handle(id, move |h| {
            apply(h, layout, height, false);
            super::Msg::Positioned
        });
    }
    #[cfg(target_os = "linux")]
    if layout.anchor.is_some() {
        return window::get_scale_factor(id).then(move |scale| {
            let (position, size) = Layout {
                scale: scale.max(0.1),
                ..layout
            }
            .fit(height);
            move_panel(id, position, size)
        });
    }
    let (position, size) = layout.fit(height);
    move_panel(id, position, size)
}
fn move_panel(id: window::Id, position: window::Position, size: Size) -> iced::Task<super::Msg> {
    let resize = window::resize(id, size);
    match position {
        window::Position::Specific(p) => iced::Task::batch([resize, window::move_to(id, p)]),
        _ => resize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn coords(layout: Layout, height: f32) -> (Point, Size) {
        let (window::Position::Specific(p), size) = layout.fit(height) else {
            panic!("missing anchor")
        };
        let s = layout.scale;
        let [l, t, r, b] = layout.work.unwrap();
        assert!(p.x * s >= l - 0.01 && p.y * s >= t - 0.01);
        assert!((p.x + size.width) * s <= r + 0.51 && (p.y + size.height) * s <= b + 0.51);
        (p, size)
    }

    #[test]
    fn four_edges_and_resize() {
        let work = [40., 40., 1900., 1040.];
        for (x, y, expected) in [
            (900., 20., (724., 45.)),
            (900., 1060., (724., 555.)),
            (20., 500., (45., 260.)),
            (1920., 500., (1543., 260.)),
            (1899., 1060., (1548., 555.)),
        ] {
            let a = Layout::new(work, Some(Point::new(x, y)), 1., true);
            let (p, _) = coords(a, 554.);
            assert_eq!((p.x, p.y), expected);
            let (small, _) = coords(a, 190.);
            if y > 1040. {
                assert_eq!(small.y + 190., p.y + 480.)
            }
        }
    }

    #[test]
    fn negative_displays_mixed_dpi_and_removal() {
        for scale in [1., 1.25, 1.5, 1.75, 2., 2.5] {
            for work in [
                [-1920., -1080., 0., -42.],
                [100., -220., 430., -4.],
                [0., 22., 1440., 850.],
            ] {
                for (x, y) in [(-1800., -1100.), (-22., -10.), (1390., 10.), (300., -112.)] {
                    for h in [190., 310., 480., 554.] {
                        coords(Layout::new(work, Some(Point::new(x, y)), scale, true), h);
                    }
                }
            }
        }
    }

    #[test]
    fn no_global_position_and_no_compositor() {
        for composite in [false, true] {
            let a = Layout::new([0., 20., 640., 620.], None, 2., composite);
            assert_eq!(
                a.fit(480.),
                (window::Position::Default, Size::new(320., 300.))
            );
            assert_eq!(a.composite, composite);
        }
        for invalid in [[0.; 4], [0., 0., f32::NAN, 4.]] {
            let a = Layout::new(invalid, Some(Point::ORIGIN), 1., true);
            assert!(!a.composite);
            assert_eq!(a.fit(600.), (window::Position::Default, DEFAULT));
        }
    }
}
