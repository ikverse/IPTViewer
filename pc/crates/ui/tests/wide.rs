//! An ultrawide window (3440x1440, 21:9): the stage stays 1080 high and grows to 2580 wide.
//! More tiles per row, the focus engine across the whole width, panels on the right edge,
//! centred screens in the middle. Slint keeps one platform per thread: one test.

use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::{Screens, Vm};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

#[test]
fn ultrawide() {
    let stage = Stage::install(3440, 1440);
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
    let w = app.window().get_stage_w();
    assert!((w - 2580.0).abs() < 0.5, "stage width {w}");
    assert_eq!(app.with(|c| (c.poster_cols(), c.wide_cols())), (10, 6));

    // Home: poster rows show ten at once (no longer eight), wide rows six; each row ends at
    // the right edge of its tenth (or sixth) column and scrolls sideways to the rest
    let rows = vm.get_rows();
    for (i, r) in rows.iter().enumerate() {
        let z = app.zone_of(&format!("home/r{i}")).unwrap();
        let span = if r.kind == 0 { 10.0 * 223.0 - 24.0 } else { 6.0 * 356.8 - 24.0 };
        assert!((z.x + z.w - 24.0 - (80.0 + span)).abs() < 1.0, "row {i} ends at {}", z.x + z.w - 24.0);
    }

    // Movies: ten across; Right walks the whole row, Down keeps the column
    act("go:movies");
    press(Key::DownArrow);
    let first = app.focused();
    assert!(first.starts_with("lib/detail:"), "{first}");
    assert_eq!(vm.get_lib_rows().row_data(0).unwrap().items.row_count(), 10);
    for _ in 0..9 {
        press(Key::RightArrow);
    }
    let tenth = app.focused();
    let (x10, y10, w10, _) = app.rect_of(&tenth).unwrap();
    assert!(x10 + w10 <= w - 80.0 + 1.0 && x10 > 2000.0, "the tenth poster is at the right: {x10}");
    press(Key::RightArrow);
    assert_eq!(app.focused(), tenth, "the end of the row is the end");
    press(Key::DownArrow);
    let (x, y, _, _) = app.rect_of(&app.focused()).unwrap();
    assert!((x - x10).abs() < 1.0 && y > y10, "Down keeps the column");

    // the profile menu stays on the right edge
    act("menu");
    let (mx, _, mw, _) = app.rect_of("menu/go:mylist").unwrap();
    assert!(mx + mw > w - 80.0 - 40.0 && mx > w - 80.0 - 360.0 - 1.0, "menu at the right: {mx}");
    press(Key::Escape);

    // the Live TV filter panel too
    act("go:live");
    act("fopen:live:Country");
    let (fx, _, _, _) = app.zone_rect("fpanel/list").unwrap();
    assert!((fx - (w - 560.0 + 32.0)).abs() < 1.0, "filter panel at the right: {fx}");
    press(Key::Escape);

    // the player's controls span the width; its panels sit at the right
    let st = app.with(|c| c.cat.stations[0].id.clone());
    act(&format!("play:{st}"));
    act("pl:panel:channels");
    let (px, _, _, _) = app.zone_rect("ppanel/list").unwrap();
    assert!((px - (w - 560.0 + 32.0)).abs() < 1.0, "player panel at the right: {px}");
    press(Key::Escape);
    press(Key::Escape);
    let movie = app.with(|c| c.cat.movies[0].id.clone());
    act(&format!("play:{movie}"));
    let (bx, _, bw, _) = app.rect_of("player/pl:seekbar").unwrap();
    assert!(bx < 200.0 && bx + bw > w - 300.0, "the time bar spans the width: {bx}..{}", bx + bw);
    press(Key::Escape);

    // centred screens stay centred
    act("signout");
    let (lx, _, lw, _) = app.rect_of("login/lg-name").unwrap();
    assert!(((lx + lw / 2.0) - w / 2.0).abs() < 2.0, "Sign in is centred: {lx} + {lw} in {w}");
}
