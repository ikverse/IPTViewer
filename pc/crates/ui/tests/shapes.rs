//! Window shapes other than 16:9 (version 3): the stage fills the window at any shape,
//! scaled by min(height/1080, width/1440). Checked at 1720x1440 (half an ultrawide),
//! 1280x1024 (5:4), 1440x900 (16:10) and 3440x1440 (21:9): rows add or drop columns, the
//! lists use the extra height, panels and the menu stay at the right edge, centred screens
//! stay centred, the player's controls span the bottom. One headless platform per thread.

use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::{Screens, Vm};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

#[test]
fn every_window_shape() {
    for (w, h) in [(1720, 1440), (1280, 1024), (1440, 900), (3440, 1440)] {
        std::thread::spawn(move || shape(w, h)).join().unwrap_or_else(|_| panic!("at {w}x{h}"));
    }
}

fn shape(win_w: u32, win_h: u32) {
    let stage = Stage::install(win_w, win_h);
    let app = Screens::new().unwrap();
    app.window().show().unwrap();
    stage.fit();
    app.with(|c| c.focus_default());
    stage.settle();
    let press = |key: Key| stage.key(&k(key));
    let act = |a: &str| {
        app.act(a);
        stage.settle();
    };
    let vm = app.window().global::<Vm>();
    let tag = format!("{win_w}x{win_h}");

    // the stage: the window's shape, never narrower than 1440 or lower than 1080
    let s = (win_h as f32 / 1080.0).min(win_w as f32 / 1440.0);
    let (want_w, want_h) = (win_w as f32 / s, win_h as f32 / s);
    let (w, h) = (app.window().get_stage_w(), app.window().get_stage_h());
    assert!((w - want_w).abs() < 0.5 && (h - want_h).abs() < 0.5, "{tag}: stage {w}x{h}, want {want_w}x{want_h}");
    assert!(w >= 1439.5 && h >= 1079.5, "{tag}: stage {w}x{h}");
    let cols = (((w - 136.0) / 223.0 + 0.001).floor() as usize, ((w - 136.0) / 356.8 + 0.001).floor() as usize);
    assert_eq!(app.with(|c| (c.poster_cols(), c.wide_cols())), cols, "{tag}");

    // Home: every row scrolls sideways and ends at the right edge of its last whole column
    let kinds: Vec<i32> = vm.get_rows().iter().map(|r| r.kind).collect();
    for (i, kind) in kinds.iter().enumerate() {
        let z = app.zone_of(&format!("home/r{i}")).unwrap_or_else(|| panic!("{tag}: row {i}"));
        let span = if *kind == 0 { cols.0 as f32 * 223.0 - 24.0 } else { cols.1 as f32 * 356.8 - 24.0 };
        assert!((z.x + 24.0 - 80.0).abs() < 1.0 && (z.x + z.w - 24.0 - (80.0 + span)).abs() < 1.0, "{tag}: row {i} {}..{}", z.x, z.x + z.w);
    }

    // the top bar fits: the profile circle and the window's buttons inside the stage
    vm.set_frameless(true);
    act("go:home");
    let (mx, _, mw, _) = app.rect_of("top/menu").unwrap();
    assert!(mx + mw + 16.0 + 152.0 <= w - 80.0 + 1.0, "{tag}: the window buttons fit after the profile circle ({mx})");
    let (gx, _, gw, _) = app.rect_of("top/go:series").unwrap();
    assert!(gx + gw < mx, "{tag}: the nav buttons do not run into the profile circle");
    vm.set_frameless(false);

    // Movies: a full row of posters; Right walks to the last, inside the stage
    act("go:movies");
    press(Key::DownArrow);
    assert_eq!(vm.get_lib_rows().row_data(0).unwrap().items.row_count(), cols.0, "{tag}");
    for _ in 0..cols.0 - 1 {
        press(Key::RightArrow);
    }
    let last = app.focused();
    let (lx, ly, lw, _) = app.rect_of(&last).unwrap();
    assert!(lx + lw <= w - 80.0 + 1.0, "{tag}: the last poster inside the stage: {lx}+{lw}");
    press(Key::RightArrow);
    assert_eq!(app.focused(), last, "{tag}: the end of the row is the end");
    press(Key::DownArrow);
    let (x, y, _, _) = app.rect_of(&app.focused()).unwrap();
    assert!((x - lx).abs() < 1.0 && y > ly, "{tag}: Down keeps the column");
    let (_, gy, _, gh) = app.zone_rect("lib/grid").unwrap();
    assert!((gy + gh - h).abs() < 1.0, "{tag}: the grid runs to the bottom: {gy}+{gh} in {h}");

    // Live TV: the lists run to the bottom; the filter panel sits at the right
    act("go:live");
    let (_, zy, _, zh) = app.zone_rect("live/list").unwrap();
    assert!((zy + zh - h).abs() < 1.0, "{tag}: the channel list runs to the bottom");
    act("fopen:live:Country");
    let (fx, _, _, _) = app.zone_rect("fpanel/list").unwrap();
    assert!((fx - (w - 560.0 + 32.0)).abs() < 1.0, "{tag}: filter panel at the right: {fx}");
    press(Key::Escape);

    // Search uses the height too
    act("go:search");
    let (rx, zy, rw, zh) = app.zone_rect("search/results").unwrap();
    assert!((zy + zh - h).abs() < 1.0 && rx + rw <= w - 80.0 + 1.0, "{tag}: search results");

    // a series page: the episodes beside the information, both inside the stage
    let sid = app.with(|c| c.cat.series[0].id.clone());
    act(&format!("detail:{sid}"));
    let (ex, ey, ew, eh) = app.zone_rect("detail/eps").unwrap();
    assert!(ex + ew <= w - 80.0 + 12.0 + 1.0, "{tag}: episodes inside the stage");
    assert!((ey + eh - (h - 34.0)).abs() < 1.0, "{tag}: the episode list uses the height");
    let primary = app.with(|c| c.focused.clone());
    let (px, _, pw, _) = app.rect_of(&primary).unwrap();
    let list_fid = vm.get_detail().list_fid.to_string();
    let (bx, _, bw, _) = app.rect_of(&list_fid).unwrap();
    assert!(px + pw < ex + 12.0 && bx + bw < ex + 12.0, "{tag}: the buttons stay left of the episodes ({bx}+{bw} vs {ex})");

    // Settings: every category's panel sits beside the list, inside the stage
    act("go:settings");
    for c in ["account", "provider", "display", "live", "playback", "library", "shortcuts", "about"] {
        act(&format!("scat:{c}"));
        let (rx, ry, rw, rh) = app.rect_of("settings/scat:about").unwrap();
        let (sx, sy, sw, sh) = app.zone_rect("settings/list").unwrap();
        assert!(ry + rh < h && rx + rw < sx && sx + sw <= w - 80.0 + 1.0 && sy + sh < h, "{tag}: settings {c}");
    }

    // the profile menu stays on the right edge
    act("menu");
    let (mx, _, mw, _) = app.rect_of("menu/go:mylist").unwrap();
    assert!(mx + mw > w - 80.0 - 40.0 && mx > w - 80.0 - 360.0 - 1.0, "{tag}: menu at the right: {mx}");
    press(Key::Escape);

    // the player: controls along the bottom across the width, panels at the right
    let movie = app.with(|c| c.cat.movies[0].id.clone());
    act(&format!("play:{movie}"));
    let (bx, by, bw, bh) = app.rect_of("player/pl:seekbar").unwrap();
    assert!(bx < 200.0 && bx + bw > w - 300.0, "{tag}: the time bar spans the width: {bx}..{}", bx + bw);
    assert!(by + bh > h - 200.0 && by + bh < h, "{tag}: the time bar is at the bottom: {by} in {h}");
    act("pl:panel:tracks");
    let (px, py, _, ph) = app.zone_rect("ppanel/list").unwrap();
    assert!((px - (w - 560.0 + 32.0)).abs() < 1.0, "{tag}: player panel at the right: {px}");
    assert!(py + ph <= h + 1.0, "{tag}: the panel list ends on the stage");
    press(Key::Escape);
    press(Key::Escape);

    // centred screens stay centred
    act("signout");
    let (lx, _, lw, _) = app.rect_of("login/lg-name").unwrap();
    assert!(((lx + lw / 2.0) - w / 2.0).abs() < 2.0, "{tag}: Sign in is centred: {lx} + {lw} in {w}");
}
