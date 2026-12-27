//! OS callbacks send lightweight messages to the existing event subscription.
use super::{Msg, mpsc};
use std::sync::OnceLock;
pub static SENDER: OnceLock<mpsc::UnboundedSender<Msg>> = OnceLock::new();
fn notify(light: bool) {
    if let Some(tx) = SENDER.get() {
        let _ = tx.send(Msg::SystemTheme(light));
    }
}
#[cfg(target_os = "macos")]
mod mac {
    use objc2::{MainThreadOnly, class, define_class, msg_send, rc::Retained, runtime::AnyObject};
    use objc2_foundation::{MainThreadMarker, NSArray, NSObject, NSString, ns_string};
    use std::ffi::c_void;
    define_class!(
        #[unsafe(super=NSObject)]
        #[thread_kind=MainThreadOnly]
        pub struct Observer;
        impl Observer {
            #[unsafe(method(willSleep:))]
            fn will_sleep(&self,_note:&AnyObject){
                pulsebar_plugins_ai::subscriptions::agy_sleep(true);
            }
            #[unsafe(method(didWake:))]
            fn did_wake(&self,_note:&AnyObject){
                pulsebar_plugins_ai::subscriptions::agy_sleep(false);
            }
            #[unsafe(method(screensChanged:))]
            fn screens_changed(&self,_note:&AnyObject){
                crate::position::changed();
            }
            #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
            fn changed(&self, _key: &NSString, app: &AnyObject,
                       _changes: &AnyObject, _context: *mut c_void) {
                // This observer registers only for NSApplication.effectiveAppearance.
                unsafe {
                    let appearance: *mut AnyObject = msg_send![app, effectiveAppearance];
                    let light = ns_string!("NSAppearanceNameAqua");
                    let names = NSArray::from_slice(&[light,ns_string!("NSAppearanceNameDarkAqua")]);
                    let best: *mut AnyObject = msg_send![appearance, bestMatchFromAppearancesWithNames:&*names];
                    if !best.is_null() {
                        let is_light: bool = msg_send![best, isEqual:light];
                        super::notify(is_light)
                    }
                }
            }
        }
    );
    fn app() -> *mut AnyObject {
        unsafe { msg_send![class!(NSApplication), sharedApplication] }
    }
    unsafe fn workspace_center() -> *mut AnyObject {
        unsafe {
            let ws: *mut AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
            msg_send![ws, notificationCenter]
        }
    }
    pub fn watch() -> Retained<Observer> {
        let mtm = MainThreadMarker::new().expect("AppKit main thread");
        unsafe {
            let observer: Retained<Observer> = msg_send![Observer::alloc(mtm), init];
            let _: () = msg_send![app(),addObserver:&*observer,forKeyPath:ns_string!("effectiveAppearance"),options:4usize,context:std::ptr::null_mut::<c_void>()];
            let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
            let _: () = msg_send![center,addObserver:&*observer,selector:objc2::sel!(screensChanged:),name:ns_string!("NSApplicationDidChangeScreenParametersNotification"),object:std::ptr::null::<AnyObject>()];
            let ws = workspace_center();
            let _: () = msg_send![ws,addObserver:&*observer,selector:objc2::sel!(willSleep:),name:ns_string!("NSWorkspaceWillSleepNotification"),object:std::ptr::null::<AnyObject>()];
            let _: () = msg_send![ws,addObserver:&*observer,selector:objc2::sel!(didWake:),name:ns_string!("NSWorkspaceDidWakeNotification"),object:std::ptr::null::<AnyObject>()];
            observer
        }
    }
    impl Drop for Observer {
        fn drop(&mut self) {
            unsafe {
                let center: *mut AnyObject = msg_send![class!(NSNotificationCenter), defaultCenter];
                let _: () = msg_send![center,removeObserver:&*self];
                let _: () = msg_send![workspace_center(),removeObserver:&*self];
                let _: () = msg_send![app(),removeObserver:&*self,forKeyPath:ns_string!("effectiveAppearance")];
            }
        }
    }
    // Scoped to this isolated diagnostic process. No defaults or system writes.
    pub fn probe(light: bool) {
        let name = if light {
            ns_string!("NSAppearanceNameAqua")
        } else {
            ns_string!("NSAppearanceNameDarkAqua")
        };
        unsafe {
            let appearance: *mut AnyObject = msg_send![class!(NSAppearance),appearanceNamed:name];
            let _: () = msg_send![app(),setAppearance:appearance];
        }
    }
}
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(target_os = "linux")]
pub fn watch() -> Option<gtk::gio::Settings> {
    use gtk::{gio, prelude::*};
    let settings = gtk::Settings::default()?;
    let schema = gio::SettingsSchemaSource::default()
        .and_then(|s| s.lookup("org.gnome.desktop.interface", true))
        .filter(|s| s.has_key("color-scheme"));
    let prefs = schema.map(|_| gio::Settings::new("org.gnome.desktop.interface"));
    let update = |s: &gtk::Settings, p: Option<&gio::Settings>| {
        let dark = match p.map(|v| v.string("color-scheme")).as_deref() {
            Some("prefer-dark") => true,
            Some("prefer-light") => false,
            _ => {
                s.is_gtk_application_prefer_dark_theme()
                    || s.gtk_theme_name()
                        .is_some_and(|n| n.to_lowercase().contains("dark"))
            }
        };
        notify(!dark)
    };
    update(&settings, prefs.as_ref());
    let p = prefs.clone();
    settings.connect_gtk_theme_name_notify(move |s| update(s, p.as_ref()));
    let p = prefs.clone();
    settings.connect_gtk_application_prefer_dark_theme_notify(move |s| update(s, p.as_ref()));
    if let Some(p) = &prefs {
        p.connect_changed(Some("color-scheme"), move |p, _| {
            if let Some(s) = gtk::Settings::default() {
                update(&s, Some(p))
            }
        });
    }
    prefs
}
#[cfg(windows)]
pub fn watch() {
    use std::ptr::null_mut;
    use windows_sys::{Win32::System::Registry::*, core::w};
    // One blocking registry subscription for the process. Only read access.
    std::thread::spawn(|| unsafe {
        let mut key = null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            0,
            KEY_READ,
            &mut key,
        ) != 0
        {
            return;
        }
        loop {
            let mut value = 0u32;
            let mut size = 4;
            if RegGetValueW(
                key,
                std::ptr::null(),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut value as *mut u32).cast(),
                &mut size,
            ) == 0
            {
                notify(value != 0)
            } else {
                notify(true)
            }
            if RegNotifyChangeKeyValue(key, 0, REG_NOTIFY_CHANGE_LAST_SET, null_mut(), 0) != 0 {
                break;
            }
        }
        RegCloseKey(key);
    });
}
