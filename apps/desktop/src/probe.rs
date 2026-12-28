//! Local, opt-in measurements. Never post events to the system event queue.
use std::{sync::OnceLock, time::Instant};

pub fn mark(name: &str) {
    static START: OnceLock<Option<Instant>> = OnceLock::new();
    if let Some(start) = START.get_or_init(|| super::diagnostic("--timing").then(Instant::now)) {
        eprintln!("Timing {name} {}", start.elapsed().as_micros());
    }
}

#[cfg(target_os = "macos")]
pub fn click(tray: &tray_icon::TrayIcon) -> bool {
    status_event(tray, false)
}
#[cfg(target_os = "macos")]
pub fn status_event(tray: &tray_icon::TrayIcon, right: bool) -> bool {
    use objc2::{msg_send, runtime::AnyObject};
    use objc2_foundation::{NSPoint, NSRect};
    let Some(item) = tray.ns_status_item() else {
        return false;
    };
    // Local action test only. System event dispatch is checked separately.
    unsafe {
        let button: *mut AnyObject = msg_send![&*item, button];
        if button.is_null() {
            return false;
        }
        let frame: NSRect = msg_send![button, bounds];
        let point = NSPoint::new(frame.size.width / 2., frame.size.height / 2.);
        let hit: *mut AnyObject = msg_send![button,hitTest:point];
        if hit != button {
            return false;
        }
        let target: *mut AnyObject = msg_send![button, target];
        if target.is_null()
            || (*target).class()
                != <super::status_button::PulseBarStatusTarget as objc2::ClassType>::class()
        {
            return false;
        }
        mark("hit");
        if right {
            let _: () = msg_send![target,pulseContext:button];
        } else {
            let _: () = msg_send![target,pulseActivate:button];
        }
        true
    }
}

#[cfg(target_os = "macos")]
#[derive(Debug, Clone, Copy)]
pub enum Pointer {
    Hover,
    Press,
    Click,
}

#[cfg(target_os = "macos")]
pub fn pointer(handle: raw_window_handle::WindowHandle<'_>, x: f64, y: f64, action: Pointer) {
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::{NSPoint, NSRect};
    let raw_window_handle::RawWindowHandle::AppKit(v) = handle.as_raw() else {
        return;
    };
    // Opt-in probes only, scoped to this view. No posting to the system queue.
    unsafe {
        let view = v.ns_view.as_ptr() as *mut AnyObject;
        let window: *mut AnyObject = msg_send![view, window];
        if window.is_null() {
            return;
        }
        let bounds: NSRect = msg_send![view, bounds];
        if !(0.0..bounds.size.width).contains(&x) || !(0.0..bounds.size.height).contains(&y) {
            return;
        }
        let point = NSPoint::new(x, bounds.size.height - y);
        let number: isize = msg_send![window, windowNumber];
        for kind in [5usize, 1, 2] {
            let event: *mut AnyObject = msg_send![class!(NSEvent),mouseEventWithType:kind,location:point,modifierFlags:0usize,timestamp:0f64,windowNumber:number,context:std::ptr::null::<AnyObject>(),eventNumber:0isize,clickCount:1isize,pressure:0f32];
            if event.is_null() {
                return;
            }
            let owner: *mut AnyObject = msg_send![event, window];
            if owner != window {
                return;
            }
            match kind {
                5 => {
                    let _: () = msg_send![view,mouseMoved:event];
                }
                1 => {
                    let _: () = msg_send![view,mouseDown:event];
                }
                _ => {
                    let _: () = msg_send![view,mouseUp:event];
                }
            }
            if matches!(action, Pointer::Hover) || (kind == 1 && matches!(action, Pointer::Press)) {
                break;
            }
        }
    }
}

/// Ask only this diagnostic status button for an appearance. macOS still
/// controls the system menu bar and may ignore the view-local override.
#[cfg(target_os = "macos")]
pub fn appearance(button: &objc2::runtime::AnyObject) {
    use objc2::{class, msg_send, runtime::AnyObject};
    use objc2_foundation::ns_string;
    let name = if super::diagnostic("--dark-button") {
        ns_string!("NSAppearanceNameDarkAqua")
    } else if super::diagnostic("--light-button") {
        ns_string!("NSAppearanceNameAqua")
    } else {
        return;
    };
    unsafe {
        let appearance: *mut AnyObject = msg_send![class!(NSAppearance),appearanceNamed:name];
        if !appearance.is_null() {
            let _: () = msg_send![button,setAppearance:appearance];
            let effective: *mut AnyObject = msg_send![button, effectiveAppearance];
            let current: *mut AnyObject = msg_send![effective, name];
            let applied: bool = msg_send![current,isEqual:name];
            eprintln!("Button local appearance applied={applied}");
        }
    }
}
