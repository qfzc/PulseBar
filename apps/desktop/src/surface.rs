//! macOS-only presentation. Keep the Iced renderer and window lifecycle.
use super::{App, Msg};
use iced::{Color, Element, Rectangle, Subscription, Task, Theme, window::Id};
use iced_tiny_skia::{Renderer, window};
use iced_winit::graphics::{
    self, Compositor, Viewport,
    compositor::{Information, SurfaceError, Window},
};
use objc2::{msg_send, rc::Retained, runtime::AnyObject};
use objc2_core_foundation::{CFDictionary, CFNumber};
use objc2_io_surface::*;
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;
use std::time::Instant;

pub(super) fn run(start: Instant) -> iced::Result {
    Ok(iced_winit::program::run::<App, Presenter>(
        Default::default(),
        graphics::Settings {
            default_font: iced::Font::with_name("Helvetica Neue"),
            ..Default::default()
        },
        None,
        start,
    )?)
}

// Collectors are mostly waiting for events. Blocking jobs use Tokio's separate pool.
pub(super) struct DesktopExecutor(tokio::runtime::Runtime);

impl iced::Executor for DesktopExecutor {
    fn new() -> std::io::Result<Self> {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map(Self)
    }
    fn spawn(&self, future: impl Future<Output = ()> + Send + 'static) {
        drop(self.0.spawn(future));
    }
    fn enter<R>(&self, f: impl FnOnce() -> R) -> R {
        let _guard = self.0.enter();
        f()
    }
}

use graphics::text::{
    cosmic_text::{
        FontSystem,
        fontdb::{Database, Source},
    },
    font_system,
};

// There is only one panel. The event thread owns both its renderer and
// the dormant database. Do not rescan system fonts or change their ids.
thread_local! {
    static IDLE_FONTS: std::cell::Cell<Option<Database>> = const { std::cell::Cell::new(None) };
}

fn resume_fonts() {
    if let Some(db) = IDLE_FONTS.take() {
        let mut system = font_system().write().expect("font system");
        let fonts = system.raw();
        *fonts = FontSystem::new_with_locale_and_db(fonts.locale().into(), db);
    }
}

pub(super) fn release_idle_memory() {
    // Preserve font ids, locale and embedded faces. Drop shaping caches and
    // file mappings only after the last panel has stayed closed.
    if let Ok(mut system) = font_system().try_write() {
        let fonts = system.raw();
        let empty = FontSystem::new_with_locale_and_db(fonts.locale().into(), Database::new());
        let (_, mut db) = std::mem::replace(fonts, empty).into_locale_and_db();
        let faces: Vec<_> = db
            .faces()
            .filter(|f| matches!(f.source, Source::SharedFile(..)))
            .map(|f| f.id)
            .collect();
        for id in faces {
            db.make_face_data_unshared(id);
        }
        IDLE_FONTS.set(Some(db));
    }
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    // Darwin malloc.h: a null zone targets all zones, zero asks for unused pages.
    unsafe {
        malloc_zone_pressure_relief(std::ptr::null_mut(), 0);
    }
}

impl iced_winit::Program for App {
    type Message = Msg;
    type Theme = Theme;
    type Executor = DesktopExecutor;
    type Renderer = Renderer;
    type Flags = Instant;
    fn new(start: Instant) -> (Self, Task<Msg>) {
        super::boot(start)
    }
    fn title(&self, _: Id) -> String {
        "PulseBar".into()
    }
    fn update(&mut self, m: Msg) -> Task<Msg> {
        super::update(self, m)
    }
    fn view(&self, id: Id) -> Element<'_, Msg> {
        super::view(self, id)
    }
    fn theme(&self, _: Id) -> Theme {
        super::theme_for(self)
    }
    fn key_equivalent(
        &self,
        key: &str,
        modifiers: iced::keyboard::Modifiers,
        focused: impl FnOnce() -> Option<iced::advanced::widget::Id>,
    ) -> Option<Msg> {
        use iced::{advanced::widget::Id as Field, keyboard::Modifiers as M};
        if key == "z" && (modifiers == M::COMMAND || modifiers == M::COMMAND | M::SHIFT) {
            let id = focused()?;
            let redo = modifiers.shift();
            if id == Field::new("profile-path") {
                return Some(Msg::Connection(super::connection::Event::History(redo)));
            }
            return [0, 1, 2, 5]
                .into_iter()
                .find(|i| id == Field::new(format!("field-{i}")))
                .map(|i| Msg::Account(super::account::Event::History(i, redo)));
        }
        super::app_shortcut(key, modifiers)
    }
    fn subscription(&self) -> Subscription<Msg> {
        super::subscription()
    }
    fn style(&self, t: &Theme) -> iced_winit::program::Appearance {
        iced_winit::program::Appearance {
            background_color: Color::TRANSPARENT,
            text_color: t.palette().text,
        }
    }
}

struct Presenter(window::Compositor);
type MakeSurface = dyn Fn(&mut window::Compositor, u32, u32) -> window::Surface + Send + Sync;
struct Surface {
    direct: Option<Direct>,
    fallback: Option<window::Surface>,
    create: Box<MakeSurface>,
    size: (u32, u32),
}
impl Surface {
    fn fallback(&mut self, compositor: &mut window::Compositor) -> &mut window::Surface {
        self.fallback
            .get_or_insert_with(|| (self.create)(compositor, self.size.0, self.size.1))
    }
}
struct Direct {
    layer: Retained<CALayer>,
    mask: Option<tiny_skia::Mask>,
}
impl Direct {
    fn attach(w: &impl Window) -> Option<Self> {
        let RawWindowHandle::AppKit(handle) = w.window_handle().ok()?.as_raw() else {
            return None;
        };

        // Make the live NSView layer-backed without allocating a second surface. Called
        // synchronously by iced_winit on AppKit's event thread.
        unsafe {
            let _: () = msg_send![handle.ns_view.cast::<AnyObject>().as_ref(), setWantsLayer:true];
        }
        let parent: Option<Retained<CALayer>> =
            unsafe { msg_send![handle.ns_view.cast::<AnyObject>().as_ref(), layer] };
        let layer = CALayer::new();
        layer.setGeometryFlipped(true);
        parent?.addSublayer(&layer);
        Some(Self { layer, mask: None })
    }
    fn draw<T: AsRef<str>>(
        &mut self,
        r: &mut Renderer,
        v: &Viewport,
        bg: Color,
        overlay: &[T],
    ) -> Option<()> {
        let size = v.physical_size();
        let (w, h) = (size.width, size.height);
        // No pool or application queue. One immutable layer content and
        // one private frame under construction. Core Animation owns any
        // in-flight references independently, including across close.
        let keys = unsafe {
            [
                kIOSurfaceWidth,
                kIOSurfaceHeight,
                kIOSurfaceBytesPerElement,
                kIOSurfacePixelFormat,
            ]
        };
        let values =
            [w as i64, h as i64, 4, u32::from_be_bytes(*b"BGRA") as i64].map(CFNumber::new_i64);
        let props = CFDictionary::from_slices(&keys, &values.each_ref().map(|v| &**v));
        // Private, single-plane BGRA. Iced tiny-skia uses premultiplied BGRA.
        let frame = unsafe { IOSurfaceRef::new(props.as_opaque())? };
        if (frame.width(), frame.height()) != (w as usize, h as usize) {
            return None;
        }
        let len = frame_len(w, h, frame.bytes_per_row(), frame.alloc_size())?;
        // Tiny-skia expects tightly packed rows. Treat stride padding as
        // extra columns, clipped by the logical viewport and IOSurface width.
        let pitch = u32::try_from(frame.bytes_per_row() / 4).ok()?;
        if self.mask.as_ref().map(|m| (m.width(), m.height())) != Some((pitch, h)) {
            self.mask = tiny_skia::Mask::new(pitch, h);
        }
        let mask = self.mask.as_mut()?;
        // Fresh surface, never published until unlocked. The mutable slice
        // cannot escape this call.
        unsafe {
            if frame.lock(IOSurfaceLockOptions::empty(), std::ptr::null_mut()) != 0 {
                return None;
            }
            let address = frame.base_address().cast::<u8>().as_ptr();
            // Initialize padding too, before forming an exclusive byte slice.
            address.write_bytes(0, len);
            let bytes = std::slice::from_raw_parts_mut(address, len);
            if let Some(mut pixels) = tiny_skia::PixmapMut::from_bytes(bytes, pitch, h) {
                let start = super::diagnostic("--render-cost").then(Instant::now);
                r.draw(
                    &mut pixels,
                    mask,
                    v,
                    &[Rectangle::with_size(v.logical_size())],
                    bg,
                    overlay,
                );
                if let Some(start) = start {
                    eprintln!("Raster {}", start.elapsed().as_micros());
                }
            } else {
                frame.unlock(IOSurfaceLockOptions::empty(), std::ptr::null_mut());
                return None;
            }
            if frame.unlock(IOSurfaceLockOptions::empty(), std::ptr::null_mut()) != 0 {
                return None;
            }
        }
        let parent = self.layer.superlayer()?;
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.layer.setFrame(parent.bounds());
        self.layer.setContentsScale(parent.contentsScale());
        // CALayer.contents accepts and retains IOSurfaceRef on macOS.
        unsafe {
            self.layer
                .setContents(Some(&*std::ptr::from_ref(&*frame).cast::<AnyObject>()));
        }
        CATransaction::commit();
        if super::diagnostics() {
            eprintln!("Surface bytes={}", frame.alloc_size());
        }
        Some(())
    }
}
fn frame_len(w: u32, h: u32, stride: usize, available: usize) -> Option<usize> {
    let len = stride.checked_mul(h as usize)?;
    (w > 0
        && h > 0
        && stride.is_multiple_of(4)
        && stride >= (w as usize).checked_mul(4)?
        && len <= available
        && len <= isize::MAX as usize)
        .then_some(len)
}
impl Drop for Direct {
    fn drop(&mut self) {
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        unsafe {
            self.layer.setContents(None);
        }
        self.layer.removeFromSuperlayer();
        CATransaction::commit();
    }
}
impl Compositor for Presenter {
    type Renderer = Renderer;
    type Surface = Surface;
    async fn with_backend<W: Window + Clone>(
        s: graphics::Settings,
        w: W,
        b: Option<&str>,
    ) -> Result<Self, graphics::Error> {
        super::probe::mark("compositor");
        window::Compositor::with_backend(s, w, b).await.map(Self)
    }
    fn create_renderer(&self) -> Renderer {
        super::probe::mark("renderer");
        resume_fonts();
        self.0.create_renderer()
    }
    fn create_surface<W: Window + Clone>(&mut self, w: W, x: u32, y: u32) -> Surface {
        let direct = Direct::attach(&w);
        Surface {
            direct,
            fallback: None,
            create: Box::new(move |c, x, y| c.create_surface(w.clone(), x, y)),
            size: (x, y),
        }
    }
    fn configure_surface(&mut self, s: &mut Surface, x: u32, y: u32) {
        s.size = (x, y);
        if let Some(fallback) = &mut s.fallback {
            self.0.configure_surface(fallback, x, y)
        }
    }
    fn fetch_information(&self) -> Information {
        self.0.fetch_information()
    }
    fn present<T: AsRef<str>>(
        &mut self,
        r: &mut Renderer,
        s: &mut Surface,
        v: &Viewport,
        bg: Color,
        o: &[T],
    ) -> Result<(), SurfaceError> {
        if let Some(d) = &mut s.direct {
            if !super::diagnostic("--fallback") && d.draw(r, v, bg, o).is_some() {
                return Ok(());
            }
            s.direct = None;
            if super::diagnostics() {
                eprintln!("Surface fallback");
            }
        }
        let fallback = s.fallback(&mut self.0);
        self.0.present(r, fallback, v, bg, o)
    }
    fn screenshot<T: AsRef<str>>(
        &mut self,
        r: &mut Renderer,
        s: &mut Surface,
        v: &Viewport,
        bg: Color,
        o: &[T],
    ) -> Vec<u8> {
        let fallback = s.fallback(&mut self.0);
        self.0.screenshot(r, fallback, v, bg, o)
    }
}

#[cfg(test)]
mod tests {
    use super::frame_len;
    #[test]
    fn supports_native_and_retina_padded_rows() {
        assert_eq!(frame_len(344, 480, 1376, 660480), Some(660480));
        assert_eq!(frame_len(690, 960, 2816, 2703360), Some(2703360));
    }
    #[test]
    fn invalid_storage_must_fall_back() {
        for stride in [0, 2756, 2761, usize::MAX - 3] {
            assert!(frame_len(690, 960, stride, usize::MAX).is_none());
        }
        assert!(frame_len(690, 960, 2816, 2703359).is_none());
        assert!(frame_len(0, 960, 2816, 2703360).is_none());
    }
}
