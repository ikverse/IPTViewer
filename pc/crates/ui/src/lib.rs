//! The IPTViewer big-screen screens, built with Slint after the approved mockup
//! (mockup/index.html). They run on made-up sample data; the app part will fill the same
//! view models from the provider and act on the `Events` callbacks.
//!
//! ```no_run
//! use slint::ComponentHandle;
//! let screens = iptviewer_ui::Screens::new().unwrap();
//! screens.window().run().unwrap();
//! ```

slint::include_modules!();

pub mod controller;
pub mod focus;
pub mod headless;
pub mod library;
pub mod sample;
pub mod search;
pub mod touch;

use controller::{Controller, Ev, Shared};
use focus::{Item, Zone};
use slint::ComponentHandle;
use std::cell::RefCell;
use std::rc::Rc;

/// The window plus the sample controller that drives it.
pub struct Screens {
    window: AppWindow,
    shared: Rc<Shared>,
}

impl Screens {
    /// Build the window on the current Slint platform and show Home on the sample catalogue.
    pub fn new() -> Result<Self, slint::PlatformError> {
        let window = AppWindow::new()?;
        let reg = Rc::new(RefCell::new(focus::Registry::default()));
        let cat = sample::catalogue();
        let shared = Rc::new_cyclic(|me| Shared::new(Controller::new(&window, me.clone(), reg.clone(), cat), reg.clone()));
        wire(&window, &shared);
        let s = Screens { window, shared };
        s.with(|c| {
            c.render_screen(true);
            c.focus_default();
        });
        Ok(s)
    }

    /// Build the window for the app: its catalogue and store instead of the sample ones,
    /// starting on `start` ("login", "sync" or "home"). `hook` receives what the screens ask
    /// of the app (pictures, the sync screen opening); it is called while the controller is
    /// busy, so it must queue its work rather than call back into the screens.
    pub fn with_data(
        cat: sample::Catalogue,
        store: Box<dyn library::Store>,
        start: &str,
        hook: Rc<dyn Fn(controller::Hook)>,
    ) -> Result<Self, slint::PlatformError> {
        let window = AppWindow::new()?;
        let reg = Rc::new(RefCell::new(focus::Registry::default()));
        let shared = Rc::new_cyclic(|me| Shared::new(Controller::new_with(&window, me.clone(), reg.clone(), cat, store, true), reg.clone()));
        wire(&window, &shared);
        let s = Screens { window, shared };
        s.with(|c| {
            c.hook = Some(hook);
            c.go(start, None, false);
        });
        Ok(s)
    }

    /// Like `with`, but returns `None` instead of waiting when the controller is busy
    /// (for example when called from inside one of its callbacks).
    pub fn try_with<R>(&self, f: impl FnOnce(&mut Controller) -> R) -> Option<R> {
        let r = {
            let mut c = self.shared.ctrl.try_borrow_mut().ok()?;
            f(&mut c)
        };
        self.shared.pump();
        Some(r)
    }

    pub fn window(&self) -> &AppWindow {
        &self.window
    }

    /// Run something on the controller, then handle what it queued.
    pub fn with<R>(&self, f: impl FnOnce(&mut Controller) -> R) -> R {
        let r = f(&mut self.shared.ctrl.borrow_mut());
        self.shared.pump();
        r
    }

    /// Press a key, as the keyboard would (`text` as Slint names keys).
    pub fn key(&self, text: &str) -> bool {
        self.with(|c| c.key(text, false, false, false, false, false))
    }

    /// Press the focused control's action, or any action ("go:live", "play:st3").
    pub fn act(&self, a: &str) {
        self.with(|c| c.act(a.to_string()));
    }

    /// Scale the stage with `transform-scale` (FemtoVG, the real app) instead of the window's
    /// scale factor (the software renderer, which ignores transforms). Call before `show()`.
    pub fn use_transform_scaling(&self) {
        self.window.set_scale_by_transform(true);
    }

    /// libmpv draws the video under the window: while the player shows, leave its area
    /// transparent and hide the screens behind it.
    pub fn set_video_underlay(&self, on: bool) {
        self.window.global::<Vm>().set_video_underlay(on);
    }

    /// A finger on a touch screen (see src/touch.rs): `x`, `y` in the window's logical pixels,
    /// `ms` from any clock that only goes up. The caller keeps the event from Slint.
    pub fn touch(&self, id: u64, phase: touch::Phase, x: f32, y: f32, ms: f64) -> touch::Touched {
        touch::event(&self.shared, &self.window, id, phase, x, y, ms)
    }

    /// The mouse moved, clicked or scrolled: today's mouse look comes back.
    pub fn mouse_used(&self) {
        if self.shared.ctrl.try_borrow().is_ok_and(|c| c.touch) {
            touch::stop(&self.shared, &self.window);
            self.with(|c| c.set_touch(false));
        }
    }

    pub fn focused(&self) -> String {
        self.with(|c| c.focused.clone())
    }

    /// Where a control was last drawn, in stage units: (x, y, w, h). For tests.
    pub fn rect_of(&self, fid: &str) -> Option<(f32, f32, f32, f32)> {
        self.shared.reg.borrow().item(fid).map(|i| (i.x, i.y, i.w, i.h))
    }

    /// A scrolling area as last reported (stage units), with its content size. For tests.
    pub fn zone_of(&self, zid: &str) -> Option<focus::Zone> {
        self.shared.reg.borrow().zones.get(zid).cloned()
    }

    /// How far a scrolling area is scrolled (stage units). For tests.
    pub fn offset_of(&self, zid: &str) -> f32 {
        self.shared.reg.borrow().offset(zid)
    }

    /// Where a scrolling area is, in stage units: (x, y, w, h). For tests.
    pub fn zone_rect(&self, zid: &str) -> Option<(f32, f32, f32, f32)> {
        self.shared.reg.borrow().zones.get(zid).map(|z| (z.x, z.y, z.w, z.h))
    }
}

fn wire(w: &AppWindow, sh: &Rc<Shared>) {
    let nav = w.global::<Nav>();
    let s = Rc::downgrade(sh);
    let ww_ = w.as_weak();
    nav.on_report(move |fid, zone, hzone, x, y, ww, h| {
        let Some(s) = s.upgrade() else { return };
        let Some(w) = ww_.upgrade() else { return };
        let (x, y) = to_stage(&w, x, y);
        let it = Item { fid: fid.to_string(), zone: zone.to_string(), hzone: hzone.to_string(), x, y, w: ww, h };
        let pending = s.reg.borrow_mut().add_item(it);
        if pending {
            s.post(Ev::FocusResolved(fid.to_string()));
        }
    });
    let s = Rc::downgrade(sh);
    let ww_ = w.as_weak();
    nav.on_report_zone(move |zid, horizontal, margin, x, y, ww, h, cw, ch| {
        let Some(s) = s.upgrade() else { return };
        let Some(w) = ww_.upgrade() else { return };
        let (x, y) = to_stage(&w, x, y);
        s.reg.borrow_mut().add_zone(Zone { zid: zid.to_string(), horizontal, margin, x, y, w: ww, h, content_w: cw, content_h: ch });
    });
    nav.on_is_arabic(|t| t.chars().any(|c| matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')));
    let s = Rc::downgrade(sh);
    nav.on_scroll_of(move |zid, _rev| s.upgrade().map(|s| s.reg.borrow().offset(&zid)).unwrap_or(0.0));
    let s = Rc::downgrade(sh);
    nav.on_activate(move |fid| {
        if let Some(s) = s.upgrade() {
            s.post(Ev::Activate(fid.to_string()));
        }
    });
    let s = Rc::downgrade(sh);
    nav.on_hover(move |fid| {
        if let Some(s) = s.upgrade() {
            // a finger never hovers (Slint still says so around a tap): touch.rs moves the focus
            if s.ctrl.try_borrow().is_ok_and(|c| c.touch) {
                return;
            }
            s.post(Ev::Hover(fid.to_string()));
        }
    });
    let s = Rc::downgrade(sh);
    let ww_ = w.as_weak();
    nav.on_wheel(move |zid, dx, dy| {
        // touch only asks which area this is
        if let Some(p) = s.upgrade().as_ref().and_then(|s| s.probe.borrow_mut().as_mut().map(|p| p.push(zid.to_string()))) {
            return p;
        }
        let k = ww_.upgrade().map(|w| w.global::<Nav>().get_stage_scale()).unwrap_or(1.0);
        // a sideways row sends its sideways amount as dx
        let d = if dy != 0.0 { dy } else { dx };
        if let Some(s) = s.upgrade() {
            s.post(Ev::Wheel(zid.to_string(), d / k));
        }
    });
    // a drag is measured inside the stage already (design px)
    let s = Rc::downgrade(sh);
    nav.on_drag(move |zid, dx| {
        if let Some(s) = s.upgrade() {
            s.post(Ev::Wheel(zid.to_string(), dx));
        }
    });
    let s = Rc::downgrade(sh);
    nav.on_page(move |zid, dir| {
        if let Some(s) = s.upgrade() {
            s.post(Ev::Page(zid.to_string(), dir));
        }
    });
    let s = Rc::downgrade(sh);
    let ww_ = w.as_weak();
    nav.on_frame(move |ms| {
        if let (Some(s), Some(w)) = (s.upgrade(), ww_.upgrade()) {
            touch::frame(&s, &w, ms as f64);
        }
    });
    let api = w.global::<Api>();
    let s = Rc::downgrade(sh);
    api.on_key(move |text, ctrl, alt, shift, meta, repeat| {
        let Some(s) = s.upgrade() else { return false };
        let r = match s.ctrl.try_borrow_mut() {
            Ok(mut c) => c.key(&text, ctrl, alt, shift, meta, repeat),
            Err(_) => false,
        };
        s.pump();
        r
    });
    let s = Rc::downgrade(sh);
    api.on_field_key(move |fid, text, cursor, anchor| {
        let Some(s) = s.upgrade() else { return false };
        let r = match s.ctrl.try_borrow_mut() {
            Ok(mut c) => c.field_key(&fid, &text, cursor, anchor),
            Err(_) => false,
        };
        s.pump();
        r
    });
    let s = Rc::downgrade(sh);
    api.on_pressed_outside(move || {
        if let Some(s) = s.upgrade() {
            if let Ok(mut c) = s.ctrl.try_borrow_mut() {
                c.close_open();
            }
            s.pump();
        }
    });
    let s = Rc::downgrade(sh);
    api.on_mouse_back(move || {
        if let Some(s) = s.upgrade() {
            if let Ok(mut c) = s.ctrl.try_borrow_mut() {
                c.back();
            }
            s.pump();
        }
    });
    let s = Rc::downgrade(sh);
    api.on_tile_button(move |kind, arg| {
        if let Some(s) = s.upgrade() {
            s.post(Ev::TileButton(kind.to_string(), arg.to_string()));
        }
    });
    let s = Rc::downgrade(sh);
    api.on_seek_fraction(move |f| {
        if let Some(s) = s.upgrade() {
            if let Ok(mut c) = s.ctrl.try_borrow_mut() {
                c.seek_fraction(f);
            }
            s.pump();
        }
    });
    let s = Rc::downgrade(sh);
    api.on_volume_fraction(move |f| {
        if let Some(s) = s.upgrade() {
            if let Ok(mut c) = s.ctrl.try_borrow_mut() {
                c.volume_fraction(f);
            }
            s.pump();
        }
    });
    let s = Rc::downgrade(sh);
    api.on_pointer_moved(move || {
        if let Some(s) = s.upgrade() {
            // a tap is no mouse move: it shows and hides the controls itself
            if s.ctrl.try_borrow().is_ok_and(|c| c.touch) && !s.bar.get() {
                return;
            }
            s.post(Ev::PointerMoved);
        }
    });
    let s = Rc::downgrade(sh);
    api.on_video_clicked(move || {
        if let Some(s) = s.upgrade() {
            let touch = s.ctrl.try_borrow().is_ok_and(|c| c.touch);
            s.post(if touch { Ev::VideoTap(s.tap_x.get()) } else { Ev::VideoClick });
        }
    });
    let s = Rc::downgrade(sh);
    api.on_controls_pressed(move || {
        if let Some(s) = s.upgrade() {
            s.post(Ev::ControlsPressed);
        }
    });
    // The stage fills the window: k = min(w/1440, h/1080), stage = window / k
    // (AppWindow.stage-w and stage-h); 1920x1080 at 16:9.
    let ww = w.as_weak();
    let s = Rc::downgrade(sh);
    w.on_size_changed(move || {
        let Some(w) = ww.upgrade() else { return };
        if let Some(s) = s.upgrade() {
            s.post(Ev::Resized);
        }
        if w.get_scale_by_transform() {
            return; // the stage scales itself (transform-scale)
        }
        let size = w.window().size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        let k = (size.width as f32 / 1440.0).min(size.height as f32 / 1080.0);
        if (k - w.window().scale_factor()).abs() > 0.0001 {
            w.window().dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: k });
        }
    });    // controls made before these callbacks existed report again now
    nav.set_epoch(nav.get_epoch() + 1);
}

/// Window coordinates (what `absolute-position` gives, which includes the stage's
/// transform-scale under FemtoVG) to 1920x1080 stage coordinates.
fn to_stage(w: &AppWindow, x: f32, y: f32) -> (f32, f32) {
    let nav = w.global::<Nav>();
    stage_point(x, y, nav.get_stage_x(), nav.get_stage_y(), nav.get_stage_scale())
}

/// `(p - stage origin) / scale`
pub fn stage_point(x: f32, y: f32, ox: f32, oy: f32, k: f32) -> (f32, f32) {
    let k = if k > 0.0 { k } else { 1.0 };
    ((x - ox) / k, (y - oy) / k)
}

#[cfg(test)]
mod tests {
    #[test]
    fn window_to_stage() {
        // a 1280x800 window: k = min(1280/1920, 800/1080) = 2/3, stage 1280x720 centred
        let k = 2.0 / 3.0;
        let (ox, oy) = (640.0 - 960.0 * k, 400.0 - 540.0 * k);
        let (x, y) = super::stage_point(ox + 1840.0 * k, oy + 96.0 * k, ox, oy, k);
        assert!((x - 1840.0).abs() < 0.01 && (y - 96.0).abs() < 0.01);
        // scale 1 with the window wider than the stage: only the offset
        assert_eq!(super::stage_point(130.0, 0.0, 50.0, 0.0, 1.0), (80.0, 0.0));
    }
}
