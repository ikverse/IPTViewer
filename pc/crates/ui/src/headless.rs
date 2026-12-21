//! Running the screens with no window on screen: a Slint platform that draws into memory
//! with the software renderer, a clock that only moves when told to, key presses sent
//! through the window like a keyboard's, and PNG output. Used by the picture tool
//! (examples/shoot.rs) and the tests.

use slint::platform::software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType};
use slint::platform::{Platform, PointerEventButton, WindowAdapter, WindowEvent};
use slint::{LogicalPosition, PhysicalSize};
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
    clipboard: Rc<RefCell<String>>,
}

impl Platform for Headless {
    // a stand-in clipboard: the tests never touch the real one
    fn set_clipboard_text(&self, text: &str, clipboard: slint::platform::Clipboard) {
        if clipboard == slint::platform::Clipboard::DefaultClipboard {
            *self.clipboard.borrow_mut() = text.to_string();
        }
    }
    fn clipboard_text(&self, clipboard: slint::platform::Clipboard) -> Option<String> {
        (clipboard == slint::platform::Clipboard::DefaultClipboard).then(|| self.clipboard.borrow().clone())
    }
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }
    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

/// The in-memory window. One per thread (Slint's platform is set once per thread).
pub struct Stage {
    pub window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
    /// The stand-in clipboard of this hidden window.
    pub clipboard: Rc<RefCell<String>>,
    pub width: u32,
    pub height: u32,
}

impl Stage {
    /// Install the headless platform for this thread. `width` x `height` is the picture
    /// size; the stage fills it (1920x1080 at 16:9; see AppWindow.stage-w and stage-h).
    pub fn install(width: u32, height: u32) -> Stage {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        let clock = Rc::new(Cell::new(Duration::ZERO));
        let clipboard = Rc::new(RefCell::new(String::new()));
        slint::platform::set_platform(Box::new(Headless { window: window.clone(), clock: clock.clone(), clipboard: clipboard.clone() })).expect("a Slint platform is already set on this thread");
        Stage { window, clock, clipboard, width, height }
    }

    /// Call after the component is shown: size the window and set the scale.
    pub fn fit(&self) {
        let k = (self.width as f32 / 1440.0).min(self.height as f32 / 1080.0);
        self.window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: k });
        self.window.set_size(PhysicalSize::new(self.width, self.height));
        self.settle();
    }

    /// Let `ms` milliseconds pass: timers fire and animations move on.
    pub fn wait(&self, ms: u64) {
        // in steps, 10 ms at a time, so repeating timers keep their period
        let mut left = ms;
        while left > 0 {
            let step = left.min(10);
            self.clock.set(self.clock.get() + Duration::from_millis(step));
            slint::platform::update_timers_and_animations();
            left -= step;
        }
        self.settle();
    }

    /// Draw and run change handlers until the screen stops changing (controls report where
    /// they are when they are created and when they move, and focus can scroll in reply).
    pub fn settle(&self) {
        let mut buf = vec![PremultipliedRgbaColor::default(); (self.width * self.height) as usize];
        for _ in 0..6 {
            slint::platform::update_timers_and_animations();
            self.window.request_redraw();
            self.window.draw_if_needed(|r| {
                r.render(&mut buf, self.width as usize);
            });
        }
        slint::platform::update_timers_and_animations();
    }

    /// Press and release a key (Slint's key text: `slint::platform::Key::DownArrow.into()`,
    /// or the character typed).
    pub fn key(&self, text: &str) {
        let t: slint::SharedString = text.into();
        self.window.dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
        self.window.dispatch_event(WindowEvent::KeyReleased { text: t });
        self.settle();
    }

    /// Hold a key down: one press, then `repeats` presses the keyboard repeats, then let go.
    pub fn hold_key(&self, text: &str, repeats: usize) {
        let t: slint::SharedString = text.into();
        self.window.dispatch_event(WindowEvent::KeyPressed { text: t.clone() });
        self.settle();
        for _ in 0..repeats {
            self.window.dispatch_event(WindowEvent::KeyPressRepeated { text: t.clone() });
            self.settle();
        }
        self.window.dispatch_event(WindowEvent::KeyReleased { text: t });
        self.settle();
    }

    /// Press a key while Ctrl is held.
    pub fn ctrl_key(&self, text: &str) {
        let c: slint::SharedString = slint::platform::Key::Control.into();
        self.window.dispatch_event(WindowEvent::KeyPressed { text: c.clone() });
        self.key(text);
        self.window.dispatch_event(WindowEvent::KeyReleased { text: c });
        self.settle();
    }

    /// Move the mouse to a point on the stage.
    pub fn hover(&self, x: f32, y: f32) {
        self.window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
        self.settle();
    }

    /// Right-click at a point on the stage.
    pub fn right_click(&self, x: f32, y: f32) {
        let p = LogicalPosition::new(x, y);
        self.window.dispatch_event(WindowEvent::PointerMoved { position: p });
        self.window.dispatch_event(WindowEvent::PointerPressed { position: p, button: PointerEventButton::Right });
        self.window.dispatch_event(WindowEvent::PointerReleased { position: p, button: PointerEventButton::Right });
        self.settle();
    }

    /// Type text, one key per character.
    pub fn type_text(&self, s: &str) {
        for c in s.chars() {
            self.key(&c.to_string());
        }
    }

    /// Click at a point on the stage.
    pub fn click(&self, x: f32, y: f32) {
        let p = LogicalPosition::new(x, y);
        self.window.dispatch_event(WindowEvent::PointerMoved { position: p });
        self.window.dispatch_event(WindowEvent::PointerPressed { position: p, button: PointerEventButton::Left });
        self.window.dispatch_event(WindowEvent::PointerReleased { position: p, button: PointerEventButton::Left });
        self.settle();
    }

    /// Press the left button at a point on the stage and keep it down.
    pub fn press(&self, x: f32, y: f32) {
        let p = LogicalPosition::new(x, y);
        self.window.dispatch_event(WindowEvent::PointerMoved { position: p });
        self.window.dispatch_event(WindowEvent::PointerPressed { position: p, button: PointerEventButton::Left });
        self.settle();
    }

    /// Move the mouse with the button held down.
    pub fn drag_to(&self, x: f32, y: f32) {
        self.window.dispatch_event(WindowEvent::PointerMoved { position: LogicalPosition::new(x, y) });
        self.settle();
    }

    /// Turn the mouse wheel over a point (positive `dy` scrolls up, as the wheel's delta does).
    pub fn wheel(&self, x: f32, y: f32, dy: f32) {
        let p = LogicalPosition::new(x, y);
        self.window.dispatch_event(WindowEvent::PointerMoved { position: p });
        self.window.dispatch_event(WindowEvent::PointerScrolled { position: p, delta_x: 0.0, delta_y: dy });
        self.settle();
    }

    /// Turn a sideways wheel (or tilt it) over a point (positive `dx` scrolls left).
    pub fn wheel_x(&self, x: f32, y: f32, dx: f32) {
        let p = LogicalPosition::new(x, y);
        self.window.dispatch_event(WindowEvent::PointerMoved { position: p });
        self.window.dispatch_event(WindowEvent::PointerScrolled { position: p, delta_x: dx, delta_y: 0.0 });
        self.settle();
    }

    /// Turn the mouse wheel over a point while Shift is held.
    pub fn shift_wheel(&self, x: f32, y: f32, dy: f32) {
        let sh: slint::SharedString = slint::platform::Key::Shift.into();
        self.window.dispatch_event(WindowEvent::KeyPressed { text: sh.clone() });
        self.wheel(x, y, dy);
        self.window.dispatch_event(WindowEvent::KeyReleased { text: sh });
        self.settle();
    }

    /// Let go of the left button.
    pub fn release(&self, x: f32, y: f32) {
        self.window.dispatch_event(WindowEvent::PointerReleased { position: LogicalPosition::new(x, y), button: PointerEventButton::Left });
        self.settle();
    }

    /// Draw the window into a fresh, fully transparent buffer and return one pixel
    /// (premultiplied: alpha 0 means nothing was drawn there).
    pub fn pixel(&self, x: u32, y: u32) -> PremultipliedRgbaColor {
        let (w, h) = (self.width, self.height);
        let mut buf = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.render(&mut buf, w as usize);
        });
        buf[(y * w + x) as usize]
    }

    /// Draw the window into a PNG file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let (w, h) = (self.width, self.height);
        let mut buf = vec![PremultipliedRgbaColor::default(); (w * h) as usize];
        self.window.request_redraw();
        self.window.draw_if_needed(|r| {
            r.render(&mut buf, w as usize);
        });
        let mut bytes = Vec::with_capacity((w * h * 3) as usize);
        for p in &buf {
            bytes.extend_from_slice(&[p.red, p.green, p.blue]);
        }
        if let Some(d) = path.parent() {
            std::fs::create_dir_all(d)?;
        }
        let f = std::fs::File::create(path)?;
        let mut e = png::Encoder::new(std::io::BufWriter::new(f), w, h);
        e.set_color(png::ColorType::Rgb);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()?.write_image_data(&bytes)?;
        Ok(())
    }
}

/// Slint's name for a special key, as text.
pub fn k(key: slint::platform::Key) -> String {
    let s: slint::SharedString = key.into();
    s.to_string()
}
