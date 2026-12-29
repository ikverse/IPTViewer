//! Live TV with 1,300 made-up channels (2026-12-29): only the rows near the view are built, and
//! every channel is still reached by the keys, the wheel, Back and the preview; a refresh that
//! adds channels above keeps the highlighted one where it was.

use iptviewer_ui::controller::Moved;
use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::{Screens, Vm};
use slint::platform::Key;
use slint::{ComponentHandle, Model};

const N: usize = 1300;

#[test]
fn long_channel_list() {
    let stage = Stage::install(1920, 1080);
    let app = Screens::new().unwrap();
    app.window().show().unwrap();
    stage.fit();
    app.with(|c| {
        let base = c.cat.stations[0].clone();
        c.cat.stations = (0..N)
            .map(|n| {
                let mut s = base.clone();
                (s.id, s.name, s.num, s.fav) = (format!("st{n}"), format!("Made Up {n}"), n as u32 + 1, false);
                s
            })
            .collect();
    });
    let vm = app.window().global::<Vm>();
    let act = |a: &str| {
        app.act(a);
        stage.settle();
    };
    let key = |x: Key| stage.key(&k(x));
    let built = || vm.get_live_rows().row_count();
    let place = |id: &str| app.rect_of(&format!("live/play:{id}")).map(|r| r.1);
    let in_view = |id: &str| place(id).is_some_and(|y| (120.0..1080.0 - 88.0).contains(&y));
    act("go:live");
    act("lcat:All");
    assert!(built() < 60, "only rows near the view: {}", built());
    let height = app.zone_of("live/list").unwrap().content_h;
    assert!((height - (N as f32 * 88.0 + 60.0)).abs() < 1.0, "the list is as long as before: {height}");

    // the keys, one row at a time
    app.with(|c| c.focus_on("play:st0"));
    stage.settle();
    for n in 1..=60 {
        key(Key::DownArrow);
        assert_eq!(app.focused(), format!("live/play:st{n}"));
    }
    assert!(in_view("st60") && built() < 60);
    assert_eq!(vm.get_preview().name, "Made Up 60");

    // the wheel leaves it far behind: the next key goes on from it
    let z = app.zone_of("live/list").unwrap();
    for _ in 0..30 {
        stage.wheel(z.x + z.w - 4.0, z.y + 4.0, -900.0);
    }
    assert_eq!(app.focused(), "live/play:st60");
    assert!(!vm.get_live_rows().iter().any(|r| r.fid == "live/play:st60"), "its row is not built");
    key(Key::DownArrow);
    assert_eq!(app.focused(), "live/play:st61");
    assert!(in_view("st61"));

    // a channel far away, by its name's row: Back from the player, and from the preview
    app.with(|c| c.focus_on("play:st1000"));
    stage.settle();
    assert_eq!(app.focused(), "live/play:st1000");
    assert!(in_view("st1000"));
    let y = place("st1000").unwrap();
    act("play:st1000");
    key(Key::Escape);
    stage.settle();
    assert_eq!((app.focused().as_str(), place("st1000").unwrap()), ("live/play:st1000", y), "Back from the player");
    key(Key::RightArrow);
    key(Key::RightArrow);
    assert_eq!(app.focused(), "live/pv:st1000");
    for _ in 0..30 {
        stage.wheel(z.x + z.w - 4.0, z.y + 4.0, 900.0);
    }
    key(Key::LeftArrow);
    assert_eq!(app.focused(), "live/play:st1000");
    assert!(in_view("st1000"));

    // another screen and Back: the same place
    let y = place("st1000").unwrap();
    act("go:settings");
    act("back");
    assert_eq!((app.focused().as_str(), place("st1000").unwrap()), ("live/play:st1000", y));

    // the last one
    app.with(|c| c.focus_on(&format!("play:st{}", N - 1)));
    stage.settle();
    assert!(in_view(&format!("st{}", N - 1)));
    key(Key::DownArrow);
    assert_eq!(app.focused(), format!("live/play:st{}", N - 1));

    // a star: the row stays
    app.with(|c| c.focus_on("play:st700"));
    stage.settle();
    let y = place("st700").unwrap();
    act("fav:st700");
    assert_eq!((app.focused().as_str(), place("st700").unwrap()), ("live/play:st700", y));

    // a refresh with 40 new channels above
    app.with(|c| {
        let mut cat = c.cat.clone();
        let base = cat.stations[0].clone();
        for n in 0..40 {
            let mut s = base.clone();
            s.name = format!("New {n}");
            cat.stations.insert(0, s);
        }
        for (n, s) in cat.stations.iter_mut().enumerate() {
            s.id = format!("st{n}");
        }
        let id = |id: &str| id.strip_prefix("st").and_then(|n| n.parse::<usize>().ok()).map(|n| format!("st{}", n + 40)).or(Some(id.to_string()));
        c.set_catalogue(cat, Some(Moved { id: Box::new(id), slots: vec![] }));
    });
    stage.settle();
    assert_eq!(app.focused(), "live/play:st740");
    assert_eq!((vm.get_preview().name.as_str(), place("st740").unwrap()), ("Made Up 700", y), "it did not move");
    // a short list after a long one is not scrolled past its end
    act("lcat:Favourites");
    assert_eq!(built(), 1);
    assert!(app.offset_of("live/list") < 0.1);
}
