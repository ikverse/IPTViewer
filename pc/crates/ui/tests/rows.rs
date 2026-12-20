//! Sideways rows (version 3, item 6): the Movies/Series filter rows and Home's rows. Keys keep
//! the focus in view; a sideways wheel and Shift+wheel scroll a row (a plain wheel too on the
//! filter rows, while on Home it still scrolls the page); a drag scrolls without opening a
//! tile; the chevron buttons page; rows end at the grid's right edge; the grid sits 40px under
//! an open value row; Home asks for posters only as tiles come into view.
//! Made-up titles only. Slint keeps one platform per thread: one test.

use std::cell::RefCell;
use std::rc::Rc;

use iptviewer_ui::controller::Hook;
use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::sample::FACETS;
use iptviewer_ui::{Screens, Vm};
use slint::platform::Key;
use slint::{ComponentHandle, Image, Model};

#[test]
fn sideways_rows() {
    let stage = Stage::install(1920, 1080);
    let app = Screens::new().unwrap();
    app.window().show().unwrap();
    stage.fit();
    app.with(|c| c.focus_default());
    stage.settle();
    let vm = app.window().global::<Vm>();
    let press = |key: Key| stage.key(&k(key));
    let act = |a: &str| {
        app.act(a);
        stage.settle();
    };
    let screen = || app.with(|c| c.screen.clone());

    // forty more made-up movies, one a year from 1980, all "Recently added", with posters
    // that are not loaded yet: the hook records which ones the screens ask for
    let asked: Rc<RefCell<Vec<usize>>> = Rc::default();
    let first_new = app.with(|c| {
        let a2 = asked.clone();
        c.hook = Some(Rc::new(move |h| {
            if let Hook::Poster(i) = h {
                a2.borrow_mut().push(i);
            }
        }));
        let yi = FACETS.iter().position(|f| *f == "Year").unwrap();
        let ci = FACETS.iter().position(|f| *f == "Collection").unwrap();
        let gi = FACETS.iter().position(|f| *f == "Genre").unwrap();
        let base = c.cat.movies[0].clone();
        let first = c.cat.posters.len();
        for n in 0..40 {
            let mut m = base.clone();
            m.id = format!("mx{n}");
            m.title = format!("Made Up Film {n}");
            m.poster = Some(c.cat.posters.len());
            c.cat.posters.push(Image::default());
            m.t.0[yi] = vec![(1980 + n).to_string()];
            m.t.0[ci] = vec!["Recently added".into()];
            // a genre of their own, so Home's suggestions leave them out: one row holds them
            m.t.0[gi] = vec!["Made Up".into()];
            c.cat.movies.push(m);
        }
        first
    });

    // ---------------------------------------------------------------- Movies, Year open
    act("go:movies");
    act("fopen:movies:Year");
    stage.wait(400);
    let z = app.zone_of("lib/values").expect("the value row");
    assert!(z.content_w > z.w + 1000.0, "the Year row is longer than the stage");
    // it ends where the grid's last column ends (the row has 6px of room on each side)
    let cols = app.with(|c| c.poster_cols());
    let row0 = vm.get_lib_rows().row_data(0).unwrap().items;
    let last = row0.row_data(cols - 1).unwrap().fid.to_string();
    let first = row0.row_data(0).unwrap().fid.to_string();
    let (lx, _, lw, _) = app.rect_of(&last).unwrap();
    let (fx, fy, _, _) = app.rect_of(&first).unwrap();
    assert!((z.x + z.w - 6.0 - (lx + lw)).abs() < 1.0, "value row ends at the grid's edge: {} vs {}", z.x + z.w - 6.0, lx + lw);
    assert!((z.x + 6.0 - fx).abs() < 1.0, "and starts at its left edge");
    let names = app.zone_of("lib/filters").unwrap();
    assert!((names.x + names.w - z.x - z.w).abs() < 1.0, "the filter names end there too");
    // 12px from the value row's bottom to the posters (2026-12-15; was 40)
    assert!((fy - (z.y + 56.0) - 12.0).abs() < 1.0, "gap under the value row: {}", fy - (z.y + 56.0));

    let (cx, cy) = (z.x + z.w / 2.0, z.y + 28.0);
    // a plain wheel over a filter row scrolls it sideways (and not the grid)
    stage.wheel(cx, cy, -120.0);
    assert_eq!(app.offset_of("lib/values"), 120.0);
    assert_eq!(app.offset_of("lib/grid"), 0.0);
    // Shift+wheel and a sideways wheel too
    stage.shift_wheel(cx, cy, -100.0);
    assert_eq!(app.offset_of("lib/values"), 220.0);
    stage.wheel_x(cx, cy, 70.0);
    assert_eq!(app.offset_of("lib/values"), 150.0);
    // the chevrons page by the row's width less its two fades, with an ease
    stage.hover(cx, cy);
    stage.click(z.x + z.w - 40.0, z.y + 28.0);
    stage.wait(400);
    let page = z.w - 160.0;
    assert!((app.offset_of("lib/values") - (150.0 + page)).abs() < 0.5, "right chevron: {}", app.offset_of("lib/values"));
    stage.click(z.x + 40.0, z.y + 28.0);
    stage.wait(400);
    assert!((app.offset_of("lib/values") - 150.0).abs() < 0.5, "left chevron");
    assert_eq!(screen(), "movies", "the chevrons open nothing");
    let vals_open = vm.get_lib_values_show();
    assert!(vals_open, "the value row stays open");
    // a drag on a value scrolls the row and picks nothing
    let picked = vm.get_lib_title().to_string();
    stage.press(cx, cy);
    for i in 1..=6 {
        stage.drag_to(cx - 50.0 * i as f32, cy);
    }
    stage.release(cx - 300.0, cy);
    assert!((app.offset_of("lib/values") - 450.0).abs() < 1.0, "dragged 300px: {}", app.offset_of("lib/values"));
    assert_eq!(vm.get_lib_title().to_string(), picked);
    assert!(vm.get_lib_filters().iter().all(|t| !t.on), "the drag chose no year");
    // keys: the focused value is kept 60px inside the row
    press(Key::Escape);
    act("fopen:movies:Year");
    stage.wait(400);
    for _ in 0..20 {
        press(Key::RightArrow);
    }
    let (vx, _, vw, _) = app.rect_of(&app.focused()).unwrap();
    let z = app.zone_of("lib/values").unwrap();
    assert!(app.offset_of("lib/values") > 0.0 && vx + vw <= z.x + z.w - 60.0 + 0.5, "focus kept in view: {vx}+{vw}");

    // ---------------------------------------------------------------- Home
    // (the Movies grid above asked for every poster it holds, as before: start counting here)
    asked.borrow_mut().clear();
    act("go:home");
    let rows = vm.get_rows();
    let n = rows.row_count();
    let i = (0..n).find(|i| rows.row_data(*i).unwrap().posters.row_count() > 40).expect("the long row");
    let zid = format!("home/r{i}");
    assert_eq!(rows.row_data(i).unwrap().title, "Recently added English movies");
    assert_eq!(rows.row_data(i).unwrap().posters.row_count(), 58, "all its titles (18 + 40, less the banner's), under the 60 a row holds");
    // only the tiles in view (and one more) asked for their posters
    let new_asked = |a: &RefCell<Vec<usize>>| a.borrow().iter().filter(|x| **x >= first_new).copied().collect::<std::collections::HashSet<usize>>().len();
    let before = new_asked(&asked);
    // (the row starts with them: the 8 whole columns, the edge of a 9th, and one more)
    assert!(before > 0 && before <= cols + 2 && before < 40, "posters asked before scrolling: {before}");
    // bring the row into view with the keys
    for _ in 0..12 {
        let z = app.zone_of(&zid).unwrap();
        let (_, y, _, _) = app.rect_of(&app.focused()).unwrap();
        if y > z.y && y < z.y + z.h {
            break;
        }
        press(Key::DownArrow);
    }
    let z = app.zone_of(&zid).unwrap();
    // it ends at the right edge of the last whole column (8 at 1920), 24px of room outside
    assert!((z.x + 24.0 - 80.0).abs() < 1.0 && (z.x + z.w - 24.0 - (80.0 + 8.0 * 223.0 - 24.0)).abs() < 1.0, "row {} .. {}", z.x, z.x + z.w);
    // keys: Right past the last whole column scrolls; the focus stays 60px inside
    for _ in 0..10 {
        press(Key::RightArrow);
    }
    let (x, _, w, _) = app.rect_of(&app.focused()).unwrap();
    assert!(app.offset_of(&zid) > 0.0 && x + w <= z.x + z.w - 60.0 + 0.5, "focus in view: {x}+{w}");
    assert!(new_asked(&asked) > before, "posters asked as tiles come into view");
    for _ in 0..10 {
        press(Key::LeftArrow);
    }
    assert_eq!(app.offset_of(&zid), 0.0);
    let z = app.zone_of(&zid).unwrap();
    let (cx, cy) = (z.x + 600.0, z.y + 150.0);
    // a plain wheel scrolls the page, not the row
    let page_off = app.offset_of("home/main");
    stage.wheel(cx, cy, -60.0);
    assert_eq!(app.offset_of(&zid), 0.0, "the row stays");
    assert!(app.offset_of("home/main") > page_off, "the page scrolls");
    stage.wheel(cx, cy, 60.0);
    let z = app.zone_of(&zid).unwrap();
    let (cx, cy) = (z.x + 600.0, z.y + 150.0);
    // Shift+wheel and the sideways wheel scroll the row
    stage.shift_wheel(cx, cy, -120.0);
    assert_eq!(app.offset_of(&zid), 120.0);
    stage.wheel_x(cx, cy, 120.0);
    assert_eq!(app.offset_of(&zid), 0.0);
    // the chevrons (at the start only the right one shows: see the pictures)
    let chev_y = z.y + 24.0 + 199.0 * 1.5 / 2.0;
    stage.hover(z.x + 600.0, z.y + 150.0);
    stage.click(z.x + z.w - 40.0, chev_y);
    stage.wait(400);
    assert!((app.offset_of(&zid) - (z.w - 160.0)).abs() < 0.5, "right chevron pages: {}", app.offset_of(&zid));
    assert_eq!(screen(), "home");
    stage.click(z.x + 40.0, chev_y);
    stage.wait(400);
    assert_eq!(app.offset_of(&zid), 0.0, "left chevron back");
    // a drag across tiles scrolls and opens nothing
    let (cx, cy) = (z.x + 700.0, z.y + 150.0);
    stage.press(cx, cy);
    for s in 1..=6 {
        stage.drag_to(cx - 50.0 * s as f32, cy);
    }
    stage.release(cx - 300.0, cy);
    assert!((app.offset_of(&zid) - 300.0).abs() < 1.0, "dragged 300px: {}", app.offset_of(&zid));
    assert_eq!(screen(), "home", "the drag opened nothing");
    // a plain click still opens the tile
    stage.click(cx, cy);
    assert_eq!(screen(), "detail");
}
