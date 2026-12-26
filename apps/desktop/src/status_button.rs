//! macOS can dispatch directly to NSStatusItem, bypassing tray-icon's overlay.
//! A permanently attached menu therefore also opens on ordinary left clicks.
use objc2::{
    DefinedClass, MainThreadOnly, class, define_class, msg_send, rc::Retained, runtime::AnyObject,
    sel,
};
use objc2_foundation::{MainThreadMarker, NSObject};
pub struct Actions {
    item: Retained<AnyObject>,
    menu: Retained<AnyObject>,
}
define_class!(
    #[unsafe(super=NSObject)]
    #[thread_kind=MainThreadOnly]
    #[ivars=Actions]
    pub struct PulseBarStatusTarget;
    impl PulseBarStatusTarget {
        #[unsafe(method(pulseActivate:))]
        fn activate(&self, sender:&AnyObject) {
            unsafe {
                let app:*mut AnyObject=msg_send![class!(NSApplication),sharedApplication];
                let event:*mut AnyObject=msg_send![app,currentEvent];
                let kind:usize=if event.is_null(){0}else{msg_send![event,type]};
                if kind==3 {
                    let _:()=msg_send![self,pulseContext:sender];
                } else if let Some(tx)=super::appearance::SENDER.get(){
                    super::probe::mark("callback");
                    let _=tx.send(super::Msg::Open);
                }
            }
        }
        #[unsafe(method(pulseContext:))]
        fn context(&self,_sender:&AnyObject) {
            // Finish tracking the status button before starting menu tracking.
            if let Some(tx)=super::appearance::SENDER.get(){
                let _=tx.send(super::Msg::Context);
            }
        }
    }
);
pub fn attach(tray: &tray_icon::TrayIcon) -> Retained<PulseBarStatusTarget> {
    let mtm = MainThreadMarker::new().expect("status item on main thread");
    let item = tray.ns_status_item().unwrap();
    unsafe {
        let button: *mut AnyObject = msg_send![&*item, button];
        let menu: *mut AnyObject = msg_send![&*item, menu];
        let target = PulseBarStatusTarget::alloc(mtm).set_ivars(Actions {
            item: Retained::retain(&*item as *const _ as *mut AnyObject).unwrap(),
            menu: Retained::retain(menu).unwrap(),
        });
        let target: Retained<PulseBarStatusTarget> = msg_send![super(target), init];
        let _: () = msg_send![&*item,setMenu:std::ptr::null::<AnyObject>()];
        let views: *mut AnyObject = msg_send![button, subviews];
        let count: usize = msg_send![views, count];
        for i in 0..count {
            let view: *mut AnyObject = msg_send![views,objectAtIndex:i];
            if (*view).class().name().to_bytes() == b"TaoTrayTarget" {
                let _: () = msg_send![view,setHidden:true];
            }
        }
        let _: () = msg_send![button,setTarget:&*target];
        let _: () = msg_send![button,setAction:sel!(pulseActivate:)];
        // NSEventMaskLeftMouseDown | NSEventMaskRightMouseDown
        let _: usize = msg_send![button,sendActionOn:((1usize<<1)|(1usize<<3))];
        target
    }
}

impl PulseBarStatusTarget {
    pub fn popup(&self) {
        let a = self.ivars();
        unsafe {
            let button: *mut AnyObject = msg_send![&*a.item, button];
            let bounds: objc2_foundation::NSRect = msg_send![button, bounds];
            let flipped: bool = msg_send![button, isFlipped];
            let point = objc2_foundation::NSPoint::new(
                0.,
                if flipped {
                    bounds.size.height + 2.
                } else {
                    -2.
                },
            );
            let _: bool = msg_send![&*a.menu,popUpMenuPositioningItem:std::ptr::null::<AnyObject>(), atLocation:point, inView:button];
        }
    }
}
