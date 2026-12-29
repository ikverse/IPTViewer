//! Touch screens (PC addition, 2026-12-29): the feel of the Android app on a laptop's touch
//! screen. The app hands every finger event here before Slint sees it (`Screens::touch`), so
//! the mouse and the keys never pass through this file.
//!
//! - A tap is handed on as an ordinary click, so every control works as it does with the mouse.
//! - A drag scrolls the area or sideways row under the finger with the mouse wheel's own
//!   function, then glides on with Android's own slow-down curve. A touch stops the glide.
//! - Holding a sign-in field is a right click (the Paste menu).
//! - On Home a sideways swipe turns the banner; in the player a tap shows or hides the
//!   controls, a double tap jumps 10 seconds, an up or down swipe changes the live channel,
//!   and the time and volume bars follow the finger.
//!
//! Which area is under the finger is asked of the screens themselves: a tiny wheel turn is
//! sent there and `Nav.wheel` notes the area instead of scrolling it (`Shared::probe`).
//!
//! Distances: `dp` is a window pixel at 100% (Slint's logical pixel, Android's dp); the stage
//! has its own pixels, `Nav.stage-scale` dp each.

use crate::controller::{Ev, Shared, SEEK_FID, SKIP_FID, VOL_FID};
use crate::focus::{act_of, scope_of, Item};
use crate::{stage_point, AppWindow, Nav, Vm};
use slint::platform::{PointerEventButton, WindowEvent};
use slint::{ComponentHandle, LogicalPosition, Timer, TimerMode};
use std::rc::Rc;
use std::time::Duration;

/// Android's touch slop: a finger that moved less than this is a tap (dp).
const SLOP: f32 = 8.0;
/// Android's long press time (ms).
const HOLD_MS: u64 = 400;
/// Android's slowest and fastest fling (dp a second).
const FLING_MIN: f32 = 50.0;
const FLING_MAX: f32 = 8000.0;
/// A swipe on live TV changes the channel from this far (dp), as in the Android app.
const ZAP: f32 = 80.0;
/// The smallest comfortable target (dp): a tap just beside a smaller control still hits it.
const TARGET: f32 = 44.0;
/// The banner: how long the next movie takes to slide in (ms).
const HERO_MS: f32 = 300.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Started,
    Moved,
    Ended,
    Cancelled,
}

/// What a finger event did that the app has to answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touched {
    Nothing,
    /// a tap on a sign-in field: show the touch keyboard
    Field,
    /// a tap anywhere else: the touch keyboard is not needed
    Elsewhere,
}

enum Mode {
    /// down, not moved past the slop
    Down,
    /// moved with nothing to scroll that way (yet): no tap any more
    Moved,
    Scroll { zid: String, sideways: bool },
    Banner,
    /// the player's time or volume bar, worked like the mouse at this window height
    Bar(f32),
    /// the long press was used
    Held,
}

struct Finger {
    id: u64,
    start: (f32, f32),
    last: (f32, f32),
    /// (ms, x, y), the last 100 ms
    samples: Vec<(f64, f32, f32)>,
    /// the sideways row and the scrolling area under the finger
    row: Option<String>,
    area: Option<String>,
    banner: bool,
    /// the touch stopped a glide: it scrolls at once and is never a tap
    caught: bool,
    mode: Mode,
}

/// What goes on after the finger left.
enum Glide {
    Fling { zid: String, fling: Fling, began: Option<f64>, done: f32 },
    Hero { from: f32, began: Option<f64> },
}

#[derive(Default)]
pub(crate) struct Touch {
    finger: Option<Finger>,
    glide: Option<Glide>,
    hold: Timer,
}

/// Android's fling (`OverScroller` and Compose's `splineBasedDecay`): how far, how long, and
/// where in between.
#[derive(Clone, Copy, Debug)]
pub struct Fling {
    /// dp, with the direction's sign
    pub distance: f32,
    pub ms: f32,
}

impl Fling {
    /// `v`: dp a second.
    pub fn new(v: f32) -> Fling {
        const FRICTION: f32 = 0.015;
        // gravity (m/s2), inches in a metre, dp in an inch, the look-and-feel tuning
        const PULL: f32 = 9.80665 * 39.37 * 160.0 * 0.84;
        let rate = 0.78f32.ln() / 0.9f32.ln();
        let l = (0.35 * v.abs() / (FRICTION * PULL)).ln();
        Fling {
            distance: v.signum() * FRICTION * PULL * (rate / (rate - 1.0) * l).exp(),
            ms: 1000.0 * (l / (rate - 1.0)).exp(),
        }
    }

    /// How far it has come after `ms`.
    pub fn at(&self, ms: f32) -> f32 {
        let t = (ms / self.ms).clamp(0.0, 1.0);
        if t >= 1.0 {
            return self.distance;
        }
        // the spline: the time curve solved for x, then the distance curve at x
        let (mut lo, mut hi) = (0.0f32, 1.0f32);
        for _ in 0..24 {
            let x = (lo + hi) / 2.0;
            if 3.0 * x * (1.0 - x) * ((1.0 - x) * 0.175 + x * 0.35) + x * x * x > t { hi = x } else { lo = x }
        }
        let x = (lo + hi) / 2.0;
        self.distance * (3.0 * x * (1.0 - x) * ((1.0 - x) * 0.5 + x) + x * x * x)
    }
}

/// The finger's speed when it left (dp a second), one direction: a parabola through the last
/// 100 ms, as Android measures it. 0 when it rested for 40 ms before leaving.
pub fn speed(samples: &[(f64, f32)], now: f64) -> f32 {
    let Some(&(end, _)) = samples.last() else { return 0.0 };
    if now - end > 40.0 {
        return 0.0;
    }
    // back from the last point, up to a rest of 40 ms: what came before it does not count
    let mut from = samples.len() - 1;
    while from > 0 && samples[from].0 - samples[from - 1].0 <= 40.0 && end - samples[from - 1].0 <= 100.0 {
        from -= 1;
    }
    let pts: Vec<(f64, f64)> = samples[from..].iter().map(|s| ((s.0 - end) / 1000.0, s.1 as f64)).collect();
    if pts.len() < 2 {
        return 0.0;
    }
    let n = pts.len() as f64;
    let sum = |f: &dyn Fn(f64, f64) -> f64| pts.iter().map(|p| f(p.0, p.1)).sum::<f64>();
    let (mt, mx) = (sum(&|t, _| t) / n, sum(&|_, x| x) / n);
    // least squares around the middle: x = a + b·t + c·t²
    let (stt, stx) = (sum(&|t, _| (t - mt).powi(2)), sum(&|t, x| (t - mt) * (x - mx)));
    if stt < 1e-9 {
        return 0.0;
    }
    let line = stx / stt;
    let mtt = sum(&|t, _| t * t) / n;
    let (st2, s22, s2x) = (sum(&|t, _| (t - mt) * (t * t - mtt)), sum(&|t, _| (t * t - mtt).powi(2)), sum(&|t, x| (t * t - mtt) * (x - mx)));
    let det = stt * s22 - st2 * st2;
    let v = if pts.len() >= 4 && det > 1e-12 { (stx * s22 - s2x * st2) / det } else { line };
    (v as f32).clamp(-FLING_MAX, FLING_MAX)
}

fn send(w: &AppWindow, e: WindowEvent) {
    let _ = w.window().dispatch_event_with_result(e);
}

/// A click where the finger tapped, handed to Slint as the mouse's; then the "mouse" leaves,
/// so nothing stays highlighted.
fn click(w: &AppWindow, x: f32, y: f32, button: PointerEventButton) {
    let position = LogicalPosition::new(x, y);
    send(w, WindowEvent::PointerMoved { position });
    send(w, WindowEvent::PointerPressed { position, button });
    send(w, WindowEvent::PointerReleased { position, button });
    send(w, WindowEvent::PointerExited);
}

fn scale(w: &AppWindow) -> f32 {
    w.global::<Nav>().get_stage_scale().max(0.0001)
}

/// Window (dp) to stage.
fn stage(w: &AppWindow, x: f32, y: f32) -> (f32, f32) {
    let nav = w.global::<Nav>();
    stage_point(x, y, nav.get_stage_x(), nav.get_stage_y(), nav.get_stage_scale())
}

/// The scrolling area a wheel turn there would reach, if it can take the finger now.
fn probe(sh: &Shared, w: &AppWindow, x: f32, y: f32, sideways: bool) -> Option<String> {
    sh.probe.replace(Some(vec![]));
    let (delta_x, delta_y) = if sideways { (1.0, 0.0) } else { (0.0, 1.0) };
    send(w, WindowEvent::PointerScrolled { position: LogicalPosition::new(x, y), delta_x, delta_y });
    let hit = sh.probe.take().unwrap_or_default();
    send(w, WindowEvent::PointerExited);
    let zid = hit.into_iter().next()?;
    let scopes = sh.ctrl.try_borrow().ok()?.scopes();
    let reg = sh.reg.borrow();
    let z = reg.zones.get(&zid)?;
    let more = if z.horizontal { z.content_w - z.w } else { z.content_h - z.h };
    (z.horizontal == sideways && more > 0.5 && scopes.contains(&scope_of(&zid))).then_some(zid)
}

fn inside(it: &Item, x: f32, y: f32, dx: f32, dy: f32) -> bool {
    x >= it.x - dx && x <= it.x + it.w + dx && y >= it.y - dy && y <= it.y + it.h + dy
}

/// The control at a stage point, or the nearest one whose finger-sized target holds it.
fn control_at(sh: &Shared, x: f32, y: f32, k: f32) -> Option<Item> {
    let ctrl = sh.ctrl.try_borrow().ok()?;
    let scopes = ctrl.scopes();
    let bar = scopes.contains(&"top");
    let reg = sh.reg.borrow();
    let seen: Vec<Item> = reg
        .focusables(&scopes)
        .into_iter()
        // under the top bar only the bar's own; in a scrolling area only what shows of it
        .filter(|i| !bar || (y < 96.0) == (i.zone == "top"))
        .filter(|i| {
            [&i.zone, &i.hzone].iter().all(|z| match reg.zones.get(z.as_str()) {
                Some(z) => x >= z.x && x <= z.x + z.w && y >= z.y && y <= z.y + z.h,
                None => true,
            })
        })
        .collect();
    if let Some(i) = seen.iter().rev().find(|i| inside(i, x, y, 0.0, 0.0)) {
        return Some(i.clone());
    }
    let want = TARGET / k;
    let far = |i: &Item| (x - x.clamp(i.x, i.x + i.w)).hypot(y - y.clamp(i.y, i.y + i.h));
    seen.into_iter()
        .filter(|i| inside(i, x, y, ((want - i.w) / 2.0).max(0.0), ((want - i.h) / 2.0).max(0.0)))
        .min_by(|a, b| far(a).total_cmp(&far(b)))
}

/// A control by its id, when it is drawn now.
fn drawn(sh: &Shared, fid: &str) -> Option<Item> {
    let reg = sh.reg.borrow();
    if reg.is_alive(fid) { reg.item(fid) } else { None }
}

/// The player is open with no panel and no error over it: (live, controls showing).
fn video(sh: &Shared) -> Option<(bool, bool)> {
    let c = sh.ctrl.try_borrow().ok()?;
    let p = c.p.as_ref()?;
    (p.panel.is_none() && !p.error).then(|| (p.id.starts_with("st"), p.ui))
}

fn is_field(fid: &str) -> bool {
    matches!(fid, "login/lg-name" | "login/lg-url" | "login/lg-user" | "login/lg-pass" | "account/ac-email" | "account/ac-pass")
}

/// The finger is up and did not move: what a click there does.
fn tap(sh: &Rc<Shared>, w: &AppWindow, x: f32, y: f32) -> Touched {
    let k = scale(w);
    let (sx, sy) = stage(w, x, y);
    sh.tap_x.set(sx);
    if let Some((_, false)) = video(sh) {
        // the controls are hidden: only the Skip button can be pressed
        if !drawn(sh, SKIP_FID).is_some_and(|i| inside(&i, sx, sy, 0.0, 0.0)) {
            sh.post(Ev::VideoTap(sx));
            return Touched::Elsewhere;
        }
    }
    // the edit menu of a sign-in field is open: the tap is for it alone
    let menu = w.global::<Nav>().get_edit_open();
    let hit = if menu { None } else { control_at(sh, sx, sy, k) };
    let (mut x, mut y) = (x, y);
    if let Some(i) = &hit {
        // beside a small control: on it
        x += (sx.clamp(i.x + 1.0, i.x + i.w - 1.0) - sx) * k;
        y += (sy.clamp(i.y + 1.0, i.y + i.h - 1.0) - sy) * k;
        // the open value row of Movies and Series: a press on the grid only closes it
        let covered = i.zone == "lib/grid" && w.global::<Vm>().get_lib_values_show();
        if !covered {
            // Live TV with the preview: the first tap chooses the channel, the second plays it
            let chooses = act_of(&i.fid).strip_prefix("play:").is_some_and(|id| {
                scope_of(&i.fid) == "live" && sh.ctrl.try_borrow().is_ok_and(|c| c.tap_previews(id))
            });
            sh.post(Ev::Hover(i.fid.clone()));
            if chooses {
                return Touched::Elsewhere;
            }
        }
    }
    let field = hit.as_ref().is_some_and(|i| is_field(&i.fid));
    click(w, x, y, PointerEventButton::Left);
    let nav = w.global::<Nav>();
    if menu {
        return Touched::Nothing;
    }
    // the touch keyboard covers the window's lower part: the field moves above it
    let lift = match &hit {
        Some(i) if field => (nav.get_lift() + i.y + i.h - nav.get_stage_h() * 0.5).max(0.0),
        _ => 0.0,
    };
    nav.set_lift(lift);
    if field { Touched::Field } else { Touched::Elsewhere }
}

/// A finger touched, moved or left, at window position (x, y) in dp; `ms` is any clock that
/// only goes up.
pub(crate) fn event(sh: &Rc<Shared>, w: &AppWindow, id: u64, phase: Phase, x: f32, y: f32, ms: f64) -> Touched {
    match phase {
        Phase::Started => {
            started(sh, w, id, x, y, ms);
            Touched::Nothing
        }
        Phase::Moved => {
            moved(sh, w, id, x, y, ms);
            Touched::Nothing
        }
        Phase::Ended => {
            moved(sh, w, id, x, y, ms);
            ended(sh, w, id, ms, false)
        }
        Phase::Cancelled => ended(sh, w, id, ms, true),
    }
}

fn started(sh: &Rc<Shared>, w: &AppWindow, id: u64, x: f32, y: f32, ms: f64) {
    if sh.touch.borrow().finger.is_some() {
        return; // one finger works the screens; the others are not used
    }
    if let Ok(mut c) = sh.ctrl.try_borrow_mut() {
        c.set_touch(true);
    }
    sh.pump();
    let caught = stop(sh, w);
    let (sx, sy) = stage(w, x, y);
    let mut f = Finger { id, start: (x, y), last: (x, y), samples: vec![(ms, x, y)], row: None, area: None, banner: false, caught, mode: Mode::Down };
    match video(sh) {
        Some((_, ui)) => {
            // the bars: 28 and 48 high, with room for a finger above and below
            let bar = [SEEK_FID, VOL_FID].into_iter().filter(|_| ui).filter_map(|b| drawn(sh, b)).find(|i| inside(i, sx, sy, 10.0, ((TARGET / scale(w) - i.h) / 2.0).max(10.0)));
            if let Some(b) = bar {
                let mid = y + (b.y + b.h / 2.0 - sy) * scale(w);
                sh.bar.set(true);
                let position = LogicalPosition::new(x, mid);
                send(w, WindowEvent::PointerMoved { position });
                send(w, WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
                f.mode = Mode::Bar(mid);
            }
        }
        None => {
            f.row = probe(sh, w, x, y, true);
            f.area = probe(sh, w, x, y, false);
            let hero = {
                let off = sh.reg.borrow().offset("home/main");
                sy >= 96.0 && sy + off < 548.0 && w.global::<Vm>().get_hero().count > 1
            };
            f.banner = hero && f.row.is_none() && sh.ctrl.try_borrow().is_ok_and(|c| c.scopes().contains(&"home"));
            if f.banner {
                if let Ok(mut c) = sh.ctrl.try_borrow_mut() {
                    c.banner_held = true;
                }
            }
        }
    }
    let field = control_at(sh, sx, sy, scale(w)).is_some_and(|i| is_field(&i.fid)) && !w.global::<Nav>().get_edit_open();
    let mut t = sh.touch.borrow_mut();
    t.finger = Some(f);
    if field {
        let (s, win) = (Rc::downgrade(sh), w.as_weak());
        t.hold.start(TimerMode::SingleShot, Duration::from_millis(HOLD_MS), move || {
            let (Some(s), Some(win)) = (s.upgrade(), win.upgrade()) else { return };
            {
                let mut t = s.touch.borrow_mut();
                match &mut t.finger {
                    Some(f) if matches!(f.mode, Mode::Down) => f.mode = Mode::Held,
                    _ => return,
                }
            }
            click(&win, x, y, PointerEventButton::Right);
        });
    }
}

fn moved(sh: &Rc<Shared>, w: &AppWindow, id: u64, x: f32, y: f32, ms: f64) {
    enum Do {
        Nothing,
        Scroll(String, f32),
        Banner(f32),
        Bar(f32),
    }
    let todo = {
        let mut t = sh.touch.borrow_mut();
        let Some(f) = t.finger.as_mut().filter(|f| f.id == id) else { return };
        if (x, y) == f.last && f.samples.last().is_some_and(|s| ms - s.0 < 1.0) {
            return;
        }
        // Windows hands over the points since the last look together: one sample a moment
        match f.samples.last_mut() {
            Some(s) if ms - s.0 < 1.0 => (s.1, s.2) = (x, y),
            _ => f.samples.push((ms, x, y)),
        }
        f.samples.retain(|s| ms - s.0 <= 150.0);
        let (dx, dy) = (x - f.start.0, y - f.start.1);
        if matches!(f.mode, Mode::Down | Mode::Moved) {
            let slop = if f.caught { 0.0 } else { SLOP };
            let across = dx.abs() > slop && dx.abs() >= dy.abs();
            let down = dy.abs() > slop;
            let begin = |d: f32| d - d.signum() * slop.min(d.abs());
            if across && f.row.is_some() {
                f.mode = Mode::Scroll { zid: f.row.clone().unwrap(), sideways: true };
                f.last = (x - begin(dx), y);
            } else if across && f.banner {
                f.mode = Mode::Banner;
                f.start.0 = x - begin(dx);
            } else if down && f.area.is_some() {
                f.mode = Mode::Scroll { zid: f.area.clone().unwrap(), sideways: false };
                f.last = (x, y - begin(dy));
            } else if dx.hypot(dy) > slop {
                f.mode = Mode::Moved;
            }
        }
        let was = std::mem::replace(&mut f.last, (x, y));
        match &f.mode {
            Mode::Scroll { zid, sideways: true } => Do::Scroll(zid.clone(), x - was.0),
            Mode::Scroll { zid, sideways: false } => Do::Scroll(zid.clone(), y - was.1),
            Mode::Banner => Do::Banner(x - f.start.0),
            Mode::Bar(mid) => Do::Bar(*mid),
            _ => Do::Nothing,
        }
    };
    match todo {
        Do::Nothing => {}
        Do::Scroll(zid, d) => {
            scroll(sh, &zid, d / scale(w));
        }
        Do::Banner(d) => w.global::<Nav>().set_hero_dx(d / scale(w)),
        Do::Bar(mid) => send(w, WindowEvent::PointerMoved { position: LogicalPosition::new(x, mid) }),
    }
}

fn ended(sh: &Rc<Shared>, w: &AppWindow, id: u64, ms: f64, cancelled: bool) -> Touched {
    let f = {
        let mut t = sh.touch.borrow_mut();
        if t.finger.as_ref().is_none_or(|f| f.id != id) {
            return Touched::Nothing;
        }
        t.hold.stop();
        t.finger.take().unwrap()
    };
    if f.banner {
        if let Ok(mut c) = sh.ctrl.try_borrow_mut() {
            c.banner_held = false;
        }
    }
    let (x, y) = f.last;
    let one = |across: bool| -> f32 {
        let s: Vec<(f64, f32)> = f.samples.iter().map(|s| (s.0, if across { s.1 } else { s.2 })).collect();
        if cancelled { 0.0 } else { speed(&s, ms) }
    };
    match f.mode {
        Mode::Down if !cancelled && !f.caught => return tap(sh, w, x, y),
        Mode::Down | Mode::Held => {}
        Mode::Moved => {
            // live TV: a swipe up is the next channel, down the one before
            let (dx, dy) = (x - f.start.0, y - f.start.1);
            if !cancelled && dy.abs() > ZAP && dy.abs() > dx.abs() && matches!(video(sh), Some((true, _))) {
                sh.post(Ev::Zap(dy < 0.0));
            }
        }
        Mode::Scroll { zid, sideways } => {
            let v = one(sideways);
            if v.abs() >= FLING_MIN {
                glide(sh, w, Glide::Fling { zid, fling: Fling::new(v), began: None, done: 0.0 });
            }
        }
        Mode::Banner => {
            let k = scale(w);
            let (d, v) = ((x - f.start.0) / k, one(true));
            let width = w.global::<Nav>().get_stage_w();
            // far enough, or flicked the same way
            let turns = !cancelled && (d.abs() > width * 0.25 || (v.abs() > 400.0 && v * d > 0.0));
            if turns {
                sh.post(Ev::Page("home/hero".into(), if d < 0.0 { 1 } else { -1 }));
            }
            // the movie shown slides back, or the next one in from the side it comes from
            glide(sh, w, Glide::Hero { from: if turns { -d.signum() * width * 0.35 } else { d }, began: None });
        }
        Mode::Bar(mid) => {
            let position = LogicalPosition::new(x, mid);
            send(w, WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
            send(w, WindowEvent::PointerExited);
            sh.bar.set(false);
        }
    }
    Touched::Nothing
}

fn scroll(sh: &Rc<Shared>, zid: &str, d: f32) -> bool {
    let moved = sh.ctrl.try_borrow_mut().is_ok_and(|mut c| c.touch_scroll(zid, d));
    sh.pump();
    moved
}

fn glide(sh: &Rc<Shared>, w: &AppWindow, g: Glide) {
    if let Glide::Hero { from, .. } = g {
        w.global::<Nav>().set_hero_dx(from);
    }
    sh.touch.borrow_mut().glide = Some(g);
    // AppWindow calls `frame` before each picture while this is on
    w.global::<Nav>().set_gliding(true);
}

/// Stops what was gliding; true when a list was still moving.
pub(crate) fn stop(sh: &Rc<Shared>, w: &AppWindow) -> bool {
    let g = sh.touch.borrow_mut().glide.take();
    let nav = w.global::<Nav>();
    nav.set_gliding(false);
    nav.set_hero_dx(0.0);
    matches!(g, Some(Glide::Fling { .. }))
}

/// One picture is about to be drawn: move the glide on to `ms` (Slint's animation clock, which
/// starts again from 0 every minute).
pub(crate) fn frame(sh: &Rc<Shared>, w: &AppWindow, ms: f64) {
    let k = scale(w);
    let Some(mut g) = sh.touch.borrow_mut().glide.take() else {
        w.global::<Nav>().set_gliding(false);
        return;
    };
    // the first picture already moves: about half a frame has gone since the finger left
    let since = |began: &mut Option<f64>| (ms - *began.get_or_insert(ms - 8.0)).rem_euclid(60_000.0) as f32;
    let goes_on = match &mut g {
        Glide::Fling { zid, fling, began, done } => {
            let t = since(began);
            let at = fling.at(t);
            let step = at - *done;
            // too small a step to show yet: it is added to the next one
            if step.abs() / k < 0.02 {
                t < fling.ms
            } else {
                *done = at;
                scroll(sh, zid, step / k) && t < fling.ms
            }
        }
        Glide::Hero { from, began } => {
            let t = (since(began) / HERO_MS).clamp(0.0, 1.0);
            w.global::<Nav>().set_hero_dx(*from * (1.0 - t).powi(3));
            t < 1.0
        }
    };
    if goes_on {
        sh.touch.borrow_mut().glide = Some(g);
    } else {
        w.global::<Nav>().set_gliding(false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn android_fling() {
        // Android: 0.35·v / (0.015 · 51,890) and so on; a 2,000 dp/s flick goes about 750 dp
        // in about 1.0 s
        let f = Fling::new(2000.0);
        assert!((600.0..900.0).contains(&f.distance), "{f:?}");
        assert!((800.0..1300.0).contains(&f.ms), "{f:?}");
        assert_eq!(Fling::new(-2000.0).distance, -f.distance);
        // it starts at the finger's speed, only slows down, and ends exactly there
        assert!((f.at(10.0) / 0.010 - 2000.0).abs() < 250.0, "{}", f.at(10.0) / 0.010);
        let mut last = (0.0, f32::MAX);
        for i in 1..=50 {
            let at = f.at(f.ms * i as f32 / 50.0);
            assert!(at >= last.0 && at - last.0 <= last.1 + 0.5, "step {i}");
            last = (at, at - last.0);
        }
        assert_eq!(f.at(f.ms), f.distance);
        // faster goes further, more than in proportion
        assert!(Fling::new(4000.0).distance > 2.5 * f.distance);
    }

    #[test]
    fn finger_speed() {
        let line: Vec<(f64, f32)> = (0..10).map(|i| (i as f64 * 8.0, i as f32 * 8.0)).collect();
        assert!((speed(&line, 74.0) - 1000.0).abs() < 1.0);
        assert_eq!(speed(&line, 200.0), 0.0, "it rested before leaving");
        assert_eq!(speed(&[(0.0, 5.0)], 1.0), 0.0);
        let rested: Vec<(f64, f32)> = line.iter().copied().chain([(160.0, 72.0)]).collect();
        assert_eq!(speed(&rested, 160.0), 0.0, "it rested, then left with one last point");
        // slowing down: the speed at the end, not the average
        let slows: Vec<(f64, f32)> = (0..12).map(|i| (i as f64 * 8.0, 100.0 * (1.0 - (1.0 - i as f32 / 11.0).powi(2)))).collect();
        assert!(speed(&slows, 90.0).abs() < 100.0, "{}", speed(&slows, 90.0));
    }
}
