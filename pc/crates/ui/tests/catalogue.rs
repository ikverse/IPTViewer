//! The whole catalogue can be reached (version 3, batch 4):
//! - every filter ends with "Other" for the titles with no value for it, and it combines with
//!   the other filters (Language Arabic + Year Other);
//! - Movies shows every title of the filtered list, building only the grid rows near the view:
//!   17,116 made-up movies, reached to the last one by keys and by the wheel (times printed).
//!   Runs only in release builds (`cargo test --release`): a debug build takes ~13 minutes.
//! Made-up titles only. Slint keeps one platform per thread: one test.

use std::time::Instant;

use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::sample::{FACETS, OTHER};
use iptviewer_ui::{Screens, Vm};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

fn built_ids(vm: &Vm) -> Vec<String> {
    vm.get_lib_rows().iter().flat_map(|r| r.items.iter().map(|p| p.fid.to_string()).collect::<Vec<_>>()).collect()
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug builds (~13 min): run with cargo test --release")]
fn whole_catalogue() {
    let stage = Stage::install(1920, 1080);
    let app = Screens::new().unwrap();
    app.window().show().unwrap();
    stage.fit();
    app.with(|c| c.focus_default());
    stage.settle();
    let vm = app.window().global::<Vm>();
    let act = |a: &str| {
        app.act(a);
        stage.settle();
    };
    let fi = |f: &str| FACETS.iter().position(|x| *x == f).unwrap();

    // ------------------------------------------------ "Other": 12 made-up Arabic movies with no year
    app.with(|c| {
        let base = c.cat.movies[0].clone();
        for n in 0..12 {
            let mut m = base.clone();
            m.id = format!("ny{n}");
            m.title = format!("Made Up No Year {n}");
            m.t.0[fi("Year")] = vec![];
            m.t.0[fi("Language")] = vec!["Arabic".into()];
            m.t.0[fi("Collection")] = vec![];
            c.cat.movies.push(m);
        }
    });
    act("go:movies");
    act("fopen:movies:Language");
    act("fset:Arabic");
    act("fopen:movies:Year");
    stage.wait(400);
    let vals: Vec<(String, String)> = vm.get_lib_values().iter().map(|t| (t.label.to_string(), t.small.to_string())).collect();
    let (last_label, last_count) = vals.last().cloned().unwrap();
    assert_eq!(last_label, "Other", "{vals:?}");
    let want = app.with(|c| c.cat.movies.iter().filter(|m| m.t.has("Language", "Arabic") && m.t.get("Year").is_empty()).count());
    assert!(want >= 12);
    assert_eq!(last_count, want.to_string(), "Other counts the Arabic titles with no year");
    act(&format!("fset:{OTHER}"));
    let names: Vec<String> = vm.get_lib_filters().iter().map(|t| t.label.to_string()).collect();
    assert!(names.contains(&"Year: Other".to_string()) && names.contains(&"Language: Arabic".to_string()), "{names:?}");
    let shown = built_ids(&vm);
    assert_eq!(shown.len(), want, "exactly those titles");
    assert!((0..12).all(|n| shown.contains(&format!("lib/detail:ny{n}"))));
    let small = vm.get_lib_small().to_string();
    assert!(small.starts_with(&format!("{want} of ")) && !small.contains("showing"), "{small}");
    // a facet whose titles all have a value offers no "Other"
    act("fclear:movies");
    act("fopen:movies:Language");
    stage.wait(400);
    let langs: Vec<String> = vm.get_lib_values().iter().map(|t| t.label.to_string()).collect();
    let none_lang = app.with(|c| c.cat.movies.iter().any(|m| m.t.get("Language").is_empty()));
    assert_eq!(langs.contains(&"Other".to_string()), none_lang, "{langs:?}");
    act("fopen:movies:Language");

    // ------------------------------------------------ Live TV's filter panel has it too
    app.with(|c| {
        let mut st = c.cat.stations[0].clone();
        st.id = "stx".into();
        st.name = "MADE UP NO COUNTRY".into();
        st.t.0[fi("Country")] = vec![];
        c.cat.stations.push(st);
    });
    act("go:live");
    act("lcat:All");
    act("fopen:live:Country");
    let items: Vec<(String, String)> = vm.get_fpanel_items().iter().map(|r| (r.title.to_string(), r.side.to_string())).collect();
    assert_eq!(items.last().map(|x| x.0.as_str()), Some("Other"), "{items:?}");
    act(&format!("fset:{OTHER}"));
    let chans: Vec<String> = vm.get_live_rows().iter().map(|r| r.name.to_string()).collect();
    assert!(chans.contains(&"MADE UP NO COUNTRY".to_string()), "{chans:?}");
    act("go:home");

    // baseline: keys and wheel on the small sample grid (no rows to build), so the hidden
    // window's own drawing (six software frames after each event) can be told apart
    act("go:movies");
    stage.key(&k(Key::DownArrow));
    let tb = Instant::now();
    for i in 0..200 {
        stage.key(&k(if (i / 3) % 2 == 0 { Key::DownArrow } else { Key::UpArrow }));
    }
    let base_key = tb.elapsed().as_secs_f64() * 1000.0 / 200.0;
    let z = app.zone_of("lib/grid").unwrap();
    let tb = Instant::now();
    for i in 0..200 {
        stage.wheel(z.x + z.w / 2.0, z.y + z.h / 2.0, if i % 2 == 0 { -300.0 } else { 300.0 });
    }
    let base_wheel = tb.elapsed().as_secs_f64() * 1000.0 / 200.0;
    act("go:home");

    // ------------------------------------------------ 17,116 movies, every one reachable
    let total = 17_116;
    app.with(|c| {
        let base = c.cat.movies[0].clone();
        let have = c.cat.movies.len();
        for n in have..total {
            let mut m = base.clone();
            m.id = format!("big{n}");
            m.title = format!("Made Up Film {n}");
            m.poster = None;
            m.t.0[fi("Year")] = vec![(1950 + n % 77).to_string()];
            c.cat.movies.push(m);
        }
    });
    let last_id = app.with(|c| c.cat.movies.last().unwrap().id.clone());
    let t0 = Instant::now();
    act("go:movies");
    let open_ms = t0.elapsed().as_millis();
    assert_eq!(vm.get_lib_small().to_string(), format!("{total} of {total}"));
    let built = built_ids(&vm).len();
    assert!(built < 200, "only rows near the view are built: {built}");

    // keys: Down from the first row to the last
    stage.key(&k(Key::DownArrow));
    assert!(app.focused().starts_with("lib/detail:"));
    let rows = total.div_ceil(app.with(|c| c.poster_cols()));
    let t1 = Instant::now();
    for _ in 0..rows + 2 {
        stage.key(&k(Key::DownArrow));
    }
    let keys_ms = t1.elapsed().as_millis();
    let ids = built_ids(&vm);
    assert!(ids.contains(&format!("lib/detail:{last_id}")), "the last title is built");
    let (_, fy, _, _) = app.rect_of(&app.focused()).unwrap();
    let (_, ly, _, _) = app.rect_of(&format!("lib/detail:{last_id}")).unwrap();
    assert!((fy - ly).abs() < 1.0, "the focus is on the last row");
    assert!(ids.len() < 200, "still only rows near the view: {}", ids.len());
    for _ in 0..30 {
        stage.key(&k(Key::RightArrow));
    }
    assert_eq!(app.focused(), format!("lib/detail:{last_id}"), "the very last title is reached by keys");

    // the wheel: back to the top, then down to the end
    act("fclear:movies");
    act("go:home");
    act("go:movies");
    let z = app.zone_of("lib/grid").unwrap();
    let (cx, cy) = (z.x + z.w / 2.0, z.y + z.h / 2.0);
    let t2 = Instant::now();
    let mut ticks = 0;
    loop {
        let before = app.offset_of("lib/grid");
        stage.wheel(cx, cy, -1000.0);
        ticks += 1;
        if app.offset_of("lib/grid") == before {
            break;
        }
    }
    let wheel_ms = t2.elapsed().as_millis();
    assert!(built_ids(&vm).contains(&format!("lib/detail:{last_id}")), "the wheel reaches the last row");
    println!("MEASURED: open Movies ({total} titles) {open_ms} ms; Down to the last of {rows} rows {keys_ms} ms ({:.2} ms a key); wheel to the end {wheel_ms} ms ({ticks} turns of 1000 px, {:.2} ms a turn)", keys_ms as f64 / (rows + 2) as f64, wheel_ms as f64 / ticks as f64);
    println!("BASELINE (small sample grid, hidden window drawing six frames per event): {base_key:.2} ms a key, {base_wheel:.2} ms a wheel turn");
}
