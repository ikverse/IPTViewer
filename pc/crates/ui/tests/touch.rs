//! A finger on the screens (src/touch.rs), simulated in a hidden window: drags and flicks
//! scroll and open nothing, taps work every control, nothing stays highlighted, and the mouse
//! and the keys bring back their own look. Made-up titles only.

use std::cell::Cell;

use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::touch::{Phase, Touched};
use iptviewer_ui::{Nav, Screens, Vm};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

struct F {
    stage: Stage,
    app: Screens,
    ms: Cell<f64>,
}

impl F {
    fn put(&self, p: Phase, x: f32, y: f32) -> Touched {
        self.app.touch(7, p, x, y, self.ms.get())
    }
    fn pass(&self, ms: u64) {
        self.ms.set(self.ms.get() + ms as f64);
        self.stage.wait(ms);
    }
    fn tap(&self, x: f32, y: f32) -> Touched {
        self.put(Phase::Started, x, y);
        self.stage.settle();
        self.ms.set(self.ms.get() + 60.0);
        let r = self.put(Phase::Ended, x, y);
        self.stage.settle();
        r
    }
    /// Drag by (dx, dy) in `n` steps of 10 ms; rest before leaving, or flick.
    fn drag(&self, x: f32, y: f32, dx: f32, dy: f32, n: usize, rest: bool) {
        self.put(Phase::Started, x, y);
        for i in 1..=n {
            self.ms.set(self.ms.get() + 10.0);
            let f = i as f32 / n as f32;
            self.put(Phase::Moved, x + dx * f, y + dy * f);
        }
        if rest {
            self.ms.set(self.ms.get() + 80.0);
        }
        self.put(Phase::Ended, x + dx, y + dy);
        self.stage.settle();
    }
    fn tap_fid(&self, fid: &str) -> Touched {
        let (x, y, w, h) = self.app.rect_of(fid).unwrap_or_else(|| panic!("{fid} is not drawn"));
        self.tap(x + w / 2.0, y + h / 2.0)
    }
    fn vm(&self) -> Vm<'_> {
        self.app.window().global::<Vm>()
    }
    fn nav(&self) -> Nav<'_> {
        self.app.window().global::<Nav>()
    }
    fn off(&self, z: &str) -> f32 {
        self.app.offset_of(z)
    }
    fn screen(&self) -> String {
        self.app.with(|c| c.screen.clone())
    }
    fn act(&self, a: &str) {
        self.app.act(a);
        self.stage.settle();
    }
}

#[test]
fn a_finger_works_the_screens() {
    let stage = Stage::install(1920, 1080);
    let app = Screens::new().unwrap();
    app.window().show().unwrap();
    stage.fit();
    let f = F { stage, app, ms: Cell::new(0.0) };
    home(&f);
    grid(&f);
    live(&f);
    player(&f);
    sign_in(&f);
}

fn home(f: &F) {
    f.app.with(|c| c.focus_default());
    f.stage.settle();
    assert!(!f.nav().get_touch());
    // a slow drag scrolls by the finger's way less the 8 of a tap's room, then stays
    f.drag(900.0, 900.0, 0.0, -308.0, 20, true);
    assert_eq!(f.screen(), "home", "the drag opened nothing");
    assert!((f.off("home/main") - 300.0).abs() < 0.5, "{}", f.off("home/main"));
    assert!(f.nav().get_touch() && !f.nav().get_gliding());
    // a flick glides on, slows down and stops
    f.drag(900.0, 900.0, 0.0, -100.0, 10, false);
    let a = f.off("home/main");
    assert!(f.nav().get_gliding());
    f.pass(100);
    let b = f.off("home/main");
    f.pass(100);
    let c = f.off("home/main");
    assert!(b > a + 20.0 && c > b && c - b < b - a, "glides and slows: {a} {b} {c}");
    // a touch stops it, and is no tap
    f.tap(900.0, 700.0);
    assert_eq!(f.screen(), "home");
    let d = f.off("home/main");
    f.pass(300);
    assert_eq!(f.off("home/main"), d, "stopped");
    // back up past the top: it ends at 0
    for _ in 0..4 {
        f.drag(900.0, 300.0, 0.0, 700.0, 5, false);
        f.pass(3000);
    }
    assert_eq!(f.off("home/main"), 0.0);
    assert!(!f.nav().get_gliding());

    // the banner: a swipe left is the next movie, right the one before; a short pull goes back
    let first = f.vm().get_hero().index;
    let ix = || (f.vm().get_hero().index - first).rem_euclid(5);
    f.drag(1200.0, 300.0, -600.0, 0.0, 20, true);
    f.pass(400);
    assert_eq!((ix(), f.nav().get_hero_dx()), (1, 0.0));
    f.drag(600.0, 300.0, 600.0, 0.0, 20, true);
    f.pass(400);
    assert_eq!(ix(), 0);
    f.drag(1200.0, 300.0, -100.0, 0.0, 20, true);
    f.pass(400);
    assert_eq!((ix(), f.nav().get_hero_dx()), (0, 0.0));
    // it turns by itself, though Play has the (hidden) focus; not under a finger
    f.pass(9000);
    assert_eq!(ix(), 1);
    f.put(Phase::Started, 1200.0, 300.0);
    f.pass(9000);
    assert_eq!(ix(), 1, "held");
    f.put(Phase::Cancelled, 1200.0, 300.0);
    f.stage.settle();

    // a sideways row: across scrolls the row alone, down across it the page alone
    let zid = (0..f.vm().get_rows().row_count()).map(|i| format!("home/r{i}")).find(|z| f.app.zone_of(z).is_some_and(|z| z.content_w > z.w + 400.0)).expect("a long row");
    let y = |f: &F| { let z = f.app.zone_of(&zid).unwrap(); z.y + 150.0 };
    for _ in 0..12 {
        if y(f) < 800.0 { break }
        f.drag(900.0, 900.0, 0.0, -308.0, 20, true);
    }
    let page = f.off("home/main");
    f.drag(1200.0, y(f), -308.0, 20.0, 20, true);
    assert!((f.off(&zid) - 300.0).abs() < 0.5, "{}", f.off(&zid));
    assert_eq!((f.off("home/main"), f.screen().as_str()), (page, "home"));
    let row = f.off(&zid);
    f.drag(1200.0, y(f), 10.0, -58.0, 20, true);
    assert_eq!(f.off(&zid), row);
    assert!(f.off("home/main") > page);

    // the mouse brings its look back
    f.app.mouse_used();
    assert!(!f.nav().get_touch());
    // and a key too
    f.tap(1500.0, 40.0);
    assert!(f.nav().get_touch());
    f.stage.key(&k(Key::DownArrow));
    assert!(!f.nav().get_touch());
}

fn grid(f: &F) {
    f.act("go:movies");
    let tile = f.vm().get_lib_rows().row_data(0).unwrap().items.row_data(1).unwrap();
    let fid = tile.fid.to_string();
    let r = f.app.rect_of(&fid).unwrap();
    f.drag(r.0 + 50.0, r.1 + 250.0, 0.0, -208.0, 20, true);
    assert!((f.off("lib/grid") - 200.0).abs() < 0.5, "{}", f.off("lib/grid"));
    f.drag(r.0 + 50.0, r.1 + 50.0, 0.0, 400.0, 20, true);
    assert_eq!((f.off("lib/grid"), f.screen().as_str()), (0.0, "movies"));
    // the heart shows without a highlight, and a tap just outside it still reaches it
    f.tap(r.0 + r.2 - 12.0 - 22.0, r.1 + 5.0);
    let listed = || f.vm().get_lib_rows().row_data(0).unwrap().items.row_data(1).unwrap().listed;
    assert_eq!((f.screen().as_str(), listed()), ("movies", !tile.listed));
    f.tap(r.0 + r.2 - 34.0, r.1 + 34.0);
    assert_eq!(listed(), tile.listed);
    // a filter opens and a value is picked by taps; a tap on the grid closes the values only
    let name = f.vm().get_lib_filters().row_data(0).unwrap().fid.to_string();
    f.tap_fid(&name);
    f.pass(400);
    assert!(f.vm().get_lib_values_show());
    f.tap(r.0 + 50.0, 800.0);
    f.pass(400);
    assert_eq!((f.vm().get_lib_values_show(), f.screen().as_str()), (false, "movies"));
    // a finger that wobbles a little is still a tap
    f.put(Phase::Started, r.0 + 50.0, r.1 + 150.0);
    f.put(Phase::Moved, r.0 + 54.0, r.1 + 153.0);
    f.put(Phase::Ended, r.0 + 54.0, r.1 + 153.0);
    f.stage.settle();
    assert_eq!(f.screen(), "detail");
    // a second finger does nothing
    f.put(Phase::Started, 900.0, 900.0);
    f.app.touch(8, Phase::Started, 100.0, 40.0, f.ms.get());
    f.app.touch(8, Phase::Ended, 100.0, 40.0, f.ms.get());
    f.put(Phase::Cancelled, 900.0, 900.0);
    assert_eq!(f.screen(), "detail");
}

fn live(f: &F) {
    f.tap_fid("top/go:live");
    assert_eq!(f.screen(), "live");
    f.act("lcat:All");
    // one the preview does not show already
    let shown = f.vm().get_preview().name;
    let at = (2..5).find(|i| f.vm().get_live_rows().row_data(*i).unwrap().name != shown).unwrap();
    let row = f.vm().get_live_rows().row_data(at).unwrap();
    let fid = row.fid.to_string();
    // the first tap shows it, the second plays it
    f.tap_fid(&fid);
    assert_eq!(f.vm().get_preview().name, row.name);
    assert!(!f.vm().get_player().show, "only the preview");
    assert!(f.vm().get_preview().hint.starts_with("Tap the picture"));
    // the star beside it
    f.tap_fid(&row.fav_fid);
    assert_eq!(f.vm().get_live_rows().row_data(at).unwrap().fav, !row.fav);
    f.tap_fid(&row.fav_fid);
    f.tap_fid(&fid);
    assert!(f.vm().get_player().show, "the second tap plays");
    // a swipe up is the next channel, down the one before
    let id = || f.app.with(|c| c.p.as_ref().unwrap().id.clone());
    let (n, i) = f.app.with(|c| { let p = c.p.as_ref().unwrap().id.clone(); (c.cat.stations.len(), c.cat.stations.iter().position(|s| s.id == p).unwrap()) });
    let nth = |i: usize| f.app.with(|c| c.cat.stations[i % n].id.clone());
    f.drag(900.0, 700.0, 0.0, -200.0, 10, true);
    assert_eq!(id(), nth(i + 1));
    f.drag(900.0, 400.0, 0.0, 200.0, 10, true);
    assert_eq!(id(), nth(i));
    f.act("back");
    f.pass(500);
}

fn player(f: &F) {
    let movie = f.app.with(|c| c.cat.movies[0].id.clone());
    f.act(&format!("play:{movie}"));
    f.pass(100);
    let p = || f.app.with(|c| c.p.as_ref().map(|p| (p.ui, p.paused, p.pos, p.vol)).unwrap());
    assert!(p().0);
    // a tap hides the controls and a tap shows them; it never pauses
    f.tap(900.0, 500.0);
    f.pass(350);
    assert_eq!((p().0, p().1), (false, false));
    // hidden buttons are not pressed blindly
    let (x, y, w, h) = f.app.rect_of("player/pl:toggle").unwrap();
    f.tap(x + w / 2.0, y + h / 2.0);
    f.pass(350);
    assert_eq!((p().0, p().1), (true, false));
    // now it is
    f.tap_fid("player/pl:toggle");
    assert!(p().1, "paused by its button");
    // a double tap jumps 10 seconds: right half forward, left half back
    let at = p().2;
    f.tap(1500.0, 500.0);
    f.tap(1500.0, 500.0);
    assert_eq!(p().2, at + 10);
    f.pass(400);
    f.tap(300.0, 500.0);
    f.tap(300.0, 500.0);
    assert_eq!(p().2, at);
    f.pass(400);
    // the time bar follows the finger and seeks when it leaves, touched a little beside it
    let (x, y, w, h) = f.app.rect_of("player/pl:seekbar").unwrap();
    let len = f.app.with(|c| c.p.as_ref().unwrap().len);
    f.drag(x + w * 0.2, y + h + 6.0, w * 0.3, -40.0, 10, true);
    assert!((p().2 - len / 2).abs() <= 2, "{} of {len}", p().2);
    // the volume bar
    let (x, y, w, h) = f.app.rect_of("player/pl:volbar").unwrap();
    f.drag(x + w * 0.9, y + h / 2.0, -w * 0.6, 0.0, 10, true);
    assert!((p().3 - 30).abs() <= 1, "{}", p().3);
    // a panel scrolls or takes taps, and a tap beside it closes it
    f.tap_fid("player/pl:panel:settings");
    assert!(f.vm().get_player().panel == 1);
    f.tap(300.0, 500.0);
    assert_eq!(f.vm().get_player().panel, 0);
    f.act("back");
}

fn sign_in(f: &F) {
    f.act("go:login");
    assert_eq!(f.tap_fid("login/lg-user"), Touched::Field);
    f.stage.settle();
    let r = f.app.rect_of("login/lg-user").unwrap();
    assert!(r.1 + r.3 <= 541.0, "above the touch keyboard: {r:?}");
    f.stage.type_text("abc");
    let api = f.app.window().global::<iptviewer_ui::Api>();
    assert_eq!(api.get_login_username(), "abc");
    // holding it opens the edit menu; Paste pastes
    *f.stage.clipboard.borrow_mut() = "xyz".into();
    let (x, y) = (r.0 + 200.0, r.1 + 70.0);
    f.put(Phase::Started, x, y);
    f.pass(450);
    f.put(Phase::Ended, x, y);
    f.stage.settle();
    assert!(f.nav().get_edit_open());
    f.tap(x + 60.0, y + 8.0 + 26.0);
    f.stage.settle();
    assert_eq!(api.get_login_username(), "abcxyz");
    assert!(!f.nav().get_edit_open());
    // a tap on the empty side lets the box down again
    assert_eq!(f.tap(100.0, 900.0), Touched::Elsewhere);
    assert_eq!(f.nav().get_lift(), 0.0);
}
