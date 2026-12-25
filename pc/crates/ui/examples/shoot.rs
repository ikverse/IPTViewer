//! Draws every screen and state into PNG files with no window on screen, under the same
//! names as the mockup pictures (tools/mockup-shots.js), and puts each next to its mockup
//! picture when there is one.
//!
//!     cargo run --example shoot                 -> compare/app/*.png, compare/side/*.png
//!     cargo run --example shoot -- 03-live      -> only the pictures whose names contain it
//!     cargo run --example shoot -- --shapes     -> compare/shapes/<size>-*.png at 1720x1440 (half an
//!                                                  ultrawide), 1280x1024, 1440x900 and 3440x1440
//!     cargo run --example shoot -- --textsize   -> compare/textsize/<Small|Large>-*.png: the main
//!                                                  screens at the Small and Large text sizes
//!     cargo run --example shoot -- --rows       -> compare/rows/<size>-*.png: the sideways rows at
//!                                                  their start, middle and end, 1920x1080 and 3440x1440

use iptviewer_ui::headless::{k, Stage};
use iptviewer_ui::Screens;
use slint::platform::Key;
use slint::{ComponentHandle, Model};
use std::path::{Path, PathBuf};

struct Run<'a> {
    stage: &'a Stage,
    app: &'a Screens,
    out: PathBuf,
    only: Option<String>,
    made: Vec<String>,
}

impl Run<'_> {
    fn shot(&mut self, name: &str) {
        if self.only.as_deref().is_some_and(|o| !name.contains(o)) {
            return;
        }
        // let a passing message (1.8 s) and the fades finish
        self.stage.wait(2000);
        let p = self.out.join("app").join(format!("{name}.png"));
        self.stage.save(&p).expect("could not write the picture");
        println!("{name:<28} focus {}", self.app.focused());
        self.made.push(name.to_string());
    }
    fn key(&self, key: Key, n: usize) {
        for _ in 0..n {
            self.stage.key(&k(key));
        }
    }
    fn act(&self, a: &str) {
        self.app.act(a);
        self.stage.settle();
    }
}

fn main() {
    let only = std::env::args().nth(1);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("compare");
    if only.as_deref() == Some("--shapes") {
        let out = root.join("shapes");
        std::fs::create_dir_all(&out).unwrap();
        shapes(&out);
        return;
    }
    if only.as_deref() == Some("--textsize") {
        let out = root.join("textsize");
        std::fs::create_dir_all(&out).unwrap();
        // Enter on Text size goes Medium, Large, Small: one press for Large, two for Small
        for (name, presses) in [("Large", 1), ("Small", 2)] {
            let out = out.clone();
            std::thread::spawn(move || textsize(&out, name, presses)).join().unwrap();
        }
        return;
    }
    if only.as_deref() == Some("--rows") {
        let out = root.join("rows");
        std::fs::create_dir_all(&out).unwrap();
        for (w, h) in [(1920, 1080), (3440, 1440)] {
            let out = out.clone();
            std::thread::spawn(move || rows(&out, w, h)).join().unwrap();
        }
        return;
    }
    let stage = Stage::install(1920, 1080);
    let app = Screens::new().expect("could not build the screens");
    app.window().show().expect("could not show the window");
    stage.fit();
    app.with(|c| c.focus_default());
    stage.settle();
    let mut r = Run { stage: &stage, app: &app, out: root.clone(), only, made: vec![] };

    r.shot("01-home");
    r.key(Key::DownArrow, 3);
    r.shot("02-home-scrolled");
    r.act("go:live");
    r.key(Key::DownArrow, 2);
    r.shot("03-live");
    r.key(Key::RightArrow, 1);
    r.shot("04-live-star");
    r.act("fopen:live:Country");
    r.shot("05-live-filter-panel");
    r.key(Key::Escape, 1);
    r.act("go:movies");
    r.shot("08-movies");
    r.key(Key::DownArrow, 1);
    r.key(Key::UpArrow, 1);
    r.act("fopen:movies:Language");
    stage.wait(400);
    r.shot("09-movies-filter-open");
    r.key(Key::RightArrow, 2);
    r.key(Key::Return, 1);
    r.shot("10-movies-filtered");
    r.act("fclear:movies");
    r.act("go:series");
    r.key(Key::DownArrow, 2);
    r.shot("11-series");
    let mid = app.with(|c| c.cat.movies[0].id.clone());
    r.act("go:movies");
    r.act(&format!("detail:{mid}"));
    r.shot("12-movie-detail");
    r.act("go:home");
    let sid = app.with(|c| c.cat.series.iter().find(|s| s.t.has("Collection", "Ramadan 2026")).unwrap().id.clone());
    r.act(&format!("detail:{sid}"));
    r.shot("13-series-detail");
    r.key(Key::RightArrow, 2);
    r.key(Key::DownArrow, 2);
    r.shot("14-series-detail-episodes");
    r.act("go:search");
    r.shot("15-search-empty");
    stage.type_text("arena 1");
    r.shot("16-search-results");
    r.act("key:clear");
    r.act("kb:ar");
    r.shot("17-search-arabic-keys");
    stage.type_text("مسلسلات");
    r.shot("17b-search-arabic-typed");
    r.act("key:clear");
    r.act("kb:en");
    r.act("go:home");
    let resume = app.with(|c| c.cat.movies[11].id.clone());
    r.act(&format!("play:{resume}"));
    stage.wait(600);
    r.shot("18-player-movie");
    r.act("pl:panel:tracks");
    r.shot("19-player-tracks");
    r.key(Key::Escape, 2);
    let st = app.with(|c| c.cat.stations[0].id.clone());
    // the Quality panel (the shortcut list left the player: it is in Settings)
    r.act(&format!("play:{st}"));
    stage.wait(400);
    r.act("pl:panel:quality");
    r.shot("20-player-quality");
    r.key(Key::Escape, 2);
    r.act(&format!("play:{st}"));
    stage.wait(400);
    r.shot("21-player-live");
    r.act("pl:panel:channels");
    r.shot("22-player-channels");
    r.key(Key::Escape, 2);
    r.act(&format!("play:{st}"));
    app.with(|c| c.stream_error_because("The stream could not be opened. (HTTP error 403)"));
    r.shot("23-player-error");
    r.key(Key::Escape, 1);
    r.act("go:home");
    r.act("menu");
    r.shot("24-profile-menu");
    r.key(Key::Escape, 1);
    r.act("go:mylist");
    r.shot("25-my-list");
    r.act("go:settings");
    r.shot("26-settings");
    app.with(|c| c.set_offline(true));
    r.act("go:movies");
    r.shot("27-offline");
    app.with(|c| c.set_offline(false));
    r.act("signout");
    r.shot("28-sign-in");
    stage.type_text("http://my.tv:8080");
    r.key(Key::Return, 1);
    stage.type_text("demo");
    r.key(Key::Return, 1);
    stage.type_text("made-up");
    r.shot("29-sign-in-typed");
    r.act("go:sync");
    app.with(|c| c.sync_steps(3));
    r.shot("30-sync");
    r.act("go:expired");
    r.shot("31-expired");

    // PC additions, not in the mockup
    app.with(|c| {
        use iptviewer_ui::controller::ProviderRow;
        c.set_providers(vec![
            ProviderRow { id: "p1".into(), name: "Home".into(), status: "Active until 14 June 2027".into(), tone: 1, synced: "Last synced today at 20:58".into() },
            ProviderRow { id: "p2".into(), name: "Holiday flat".into(), status: "Can't be reached".into(), tone: 2, synced: "Last synced 3 days ago".into() },
            ProviderRow { id: "p3".into(), name: "Spare".into(), status: "Checking…".into(), tone: 0, synced: String::new() },
        ])
    });
    r.act("go:providers");
    r.shot("32-providers");
    r.act("go:home");
    r.act("go:settings");
    app.window().global::<iptviewer_ui::Vm>().set_frameless(true);
    r.act("go:home");
    r.shot("34-window-buttons");
    let resume = app.with(|c| c.cat.movies[11].id.clone());
    r.act(&format!("play:{resume}"));
    stage.wait(600);
    r.key(Key::UpArrow, 1);
    r.shot("35-player-time-bar");
    app.window().global::<iptviewer_ui::Vm>().set_frameless(false);
    r.key(Key::Escape, 1);

    // version 3: empty lists and long names (made-up names)
    app.with(|c| {
        for s in c.cat.stations.iter_mut() {
            s.fav = false;
        }
        c.cat.categories.insert(2, "Arena Sports Xtra-afc Weekend Specials".into());
    });
    r.act("go:live");
    r.act("lcat:Favourites");
    r.shot("36-live-no-favourites");
    r.act("go:home");
    r.shot("37-home-no-favourites");
    app.with(|c| {
        for id in c.lib.my_list() {
            c.lib.toggle_list(&id);
        }
    });
    r.act("go:mylist");
    r.shot("38-my-list-empty");
    r.act("go:search");
    r.act("q:zzqx");
    r.shot("39-search-no-results");
    // batch 4: an import waiting for its second press, "Other" in a filter, the grid's end
    r.act("go:settings");
    app.with(|c| c.import_ready("Home: 12 in My list, 2 favourite channels, 40 watch positions · Holiday flat: no provider with this name here · 1 setting changed"));
    r.stage.settle();
    r.key(Key::DownArrow, 30);
    r.shot("41-settings-import-offer");
    app.with(|c| {
        use iptviewer_ui::sample::FACETS;
        let (yi, li) = (FACETS.iter().position(|f| *f == "Year").unwrap(), FACETS.iter().position(|f| *f == "Language").unwrap());
        let base = c.cat.movies[0].clone();
        for n in 0..6 {
            let mut m = base.clone();
            m.id = format!("ny{n}");
            m.title = format!("فيلم مختلق {}", n + 1);
            m.poster = None;
            m.color = [0x2F5D3A, 0x6F2B3A, 0x2B4A6F][n % 3];
            m.t.0[yi] = vec![];
            m.t.0[li] = vec!["Arabic".into()];
            c.cat.movies.push(m);
        }
    });
    r.act("go:movies");
    r.act("fopen:movies:Language");
    r.act("fset:Arabic");
    r.act("fopen:movies:Year");
    r.stage.wait(400);
    r.shot("42-movies-arabic-year-open");
    r.act(&format!("fset:{}", iptviewer_ui::sample::OTHER));
    r.shot("43-movies-arabic-year-other");
    r.act("fclear:movies");
    more_titles(&app);
    r.act("go:home");
    r.act("go:movies");
    r.key(Key::DownArrow, 40);
    r.shot("44-movies-grid-end");
    // Live TV › Matches and its Settings switch (PC addition, 2026-12-18)
    r.act("go:live");
    r.act("lcat:Matches");
    r.shot("45-live-matches");
    r.act("go:settings");
    r.act("set:matches");
    r.shot("46-settings-matches");
    r.act("set:matches");
    app.with(|c| c.login_failed("Could not reach the provider. Check the address and your internet connection."));
    r.stage.settle();
    r.shot("40-sign-in-long-error");

    // side by side: mockup left, app right, each at half size
    for name in &r.made {
        let m = root.join("mockup").join(format!("{name}.png"));
        let a = root.join("app").join(format!("{name}.png"));
        if m.exists() {
            side_by_side(&m, &a, &root.join("side").join(format!("{name}.png")));
        }
    }
}

/// An ultrawide window: the stage is 1080 high and as wide as the window's shape.
/// The window shapes other than 16:9 (version 3): every main screen at each size.
const SHAPES: [(u32, u32); 4] = [(1720, 1440), (1280, 1024), (1440, 900), (3440, 1440)];

fn shapes(out: &Path) {
    for (w, h) in SHAPES {
        let out = out.to_path_buf();
        // one headless platform per thread
        std::thread::spawn(move || shape(&out, w, h)).join().unwrap();
    }
}

fn shape(out: &Path, w: u32, h: u32) {
    let stage = Stage::install(w, h);
    let app = Screens::new().expect("could not build the screens");
    app.window().show().expect("could not show the window");
    stage.fit();
    app.with(|c| c.focus_default());
    stage.settle();
    let tag = format!("{w}x{h}");
    let shot = |name: &str| {
        stage.wait(2000);
        stage.save(&out.join(format!("{tag}-{name}.png"))).expect("could not write the picture");
        println!("{tag}-{name:<22} focus {}", app.focused());
    };
    let act = |a: &str| {
        app.act(a);
        stage.settle();
    };
    app.window().global::<iptviewer_ui::Vm>().set_frameless(true);
    act("go:home");
    shot("1-home");
    act("go:live");
    stage.key(&k(Key::DownArrow));
    shot("2-live");
    act("go:movies");
    shot("3-movies");
    let mid = app.with(|c| c.cat.movies[0].id.clone());
    act(&format!("detail:{mid}"));
    shot("4-detail");
    let sid = app.with(|c| c.cat.series[0].id.clone());
    act(&format!("detail:{sid}"));
    shot("5-detail-series");
    act("go:settings");
    shot("6-settings");
    app.with(|c| {
        use iptviewer_ui::controller::ProviderRow;
        c.set_providers(vec![
            ProviderRow { id: "p1".into(), name: "Home".into(), status: "Active until 14 June 2027".into(), tone: 1, synced: "Last synced today at 20:58".into() },
            ProviderRow { id: "p2".into(), name: "Holiday flat".into(), status: "Can't be reached".into(), tone: 2, synced: "Last synced 3 days ago".into() },
        ])
    });
    act("go:search");
    shot("6c-search");
    act("go:providers");
    shot("7-providers");
    act("go:home");
    let resume = app.with(|c| c.cat.movies[11].id.clone());
    act(&format!("play:{resume}"));
    stage.wait(600);
    shot("8-player");
    act("pl:panel:tracks");
    shot("9-player-panel");
}

/// The sideways rows (version 3, item 6): Movies with Year open and a Home row, scrolled by
/// the wheel as the mouse would.
/// The main screens at one text size (Settings › Display › Text size pressed `presses` times).
fn textsize(out: &Path, name: &str, presses: usize) {
    let stage = Stage::install(1920, 1080);
    let app = Screens::new().expect("could not build the screens");
    app.window().show().expect("could not show the window");
    stage.fit();
    app.with(|c| c.focus_default());
    stage.settle();
    let act = |a: &str| {
        app.act(a);
        stage.settle();
    };
    let shot = |s: &str| {
        stage.wait(2000);
        stage.save(&out.join(format!("{name}-{s}.png"))).expect("could not write the picture");
        println!("{name}-{s:<20} focus {}", app.focused());
    };
    act("go:settings");
    for _ in 0..presses {
        act("set:textsize");
    }
    shot("1-settings");
    act("go:home");
    shot("2-home");
    act("go:movies");
    shot("3-movies");
    let mid = app.with(|c| c.cat.movies[0].id.clone());
    act(&format!("detail:{mid}"));
    shot("4-movie-detail");
    let sid = app.with(|c| c.cat.series.iter().find(|s| s.t.has("Collection", "Ramadan 2026")).unwrap().id.clone());
    act(&format!("detail:{sid}"));
    shot("5-series-detail");
    act("go:live");
    shot("6-live");
    act("go:search");
    stage.type_text("arena 1");
    shot("7-search-results");
    act("key:clear");
    stage.type_text("مسلسلات");
    shot("8-search-arabic");
    act("go:home");
    let resume = app.with(|c| c.cat.movies[11].id.clone());
    act(&format!("play:{resume}"));
    stage.wait(600);
    shot("9-player");
    act("pl:panel:tracks");
    shot("10-player-tracks");
}

fn rows(out: &Path, w: u32, h: u32) {
    let stage = Stage::install(w, h);
    let app = Screens::new().expect("could not build the screens");
    app.window().show().expect("could not show the window");
    stage.fit();
    app.with(|c| c.focus_default());
    stage.settle();
    // the hidden window scales by its scale factor: its mouse positions are stage pixels
    let kk = 1.0;
    let tag = format!("{w}x{h}");
    let shot = |name: &str| {
        stage.wait(2000);
        stage.save(&out.join(format!("{tag}-{name}.png"))).expect("could not write the picture");
        println!("{tag}-{name:<22} focus {}", app.focused());
    };
    // scroll a row to `to` (stage px) with a sideways wheel over its middle, mouse kept there
    let scroll_to = |zid: &str, to: f32| {
        let z = app.zone_of(zid).expect("row on screen");
        let d = to - app.offset_of(zid);
        stage.wheel_x((z.x + z.w / 2.0) * kk, (z.y + z.h / 2.0) * kk, -d * kk);
    };
    more_titles(&app);
    app.act("go:movies");
    stage.settle();
    app.act("fopen:movies:Year");
    // the value row slides in (0.22 s)
    stage.wait(400);
    let z = app.zone_of("lib/values").unwrap();
    let end = z.content_w - z.w;
    println!("{tag}: Year row {} wide, {} of content", z.w, z.content_w);
    shot("1-movies-year-start");
    scroll_to("lib/values", end / 2.0);
    shot("2-movies-year-middle");
    scroll_to("lib/values", end);
    shot("3-movies-year-end");
    // Home: the first poster row longer than the stage, brought into view by the keys
    app.act("go:home");
    stage.settle();
    let n = app.window().global::<iptviewer_ui::Vm>().get_rows().iter().count();
    let rows_vm = app.window().global::<iptviewer_ui::Vm>().get_rows();
    let zid = (0..n).filter(|i| rows_vm.row_data(*i).unwrap().kind == 0).map(|i| format!("home/r{i}")).find(|r| app.zone_of(r).is_some_and(|z| z.content_w > z.w + 1.0)).expect("a long row");
    for _ in 0..12 {
        let z = app.zone_of(&zid).unwrap();
        let (_, fy, _, _) = app.rect_of(&app.focused()).unwrap();
        if fy > z.y && fy < z.y + z.h {
            break;
        }
        stage.key(&k(Key::DownArrow));
    }
    let z = app.zone_of(&zid).unwrap();
    println!("{tag}: {zid} {} wide, {} of content", z.w, z.content_w);
    shot("4-home-row-start");
    scroll_to(&zid, (z.content_w - z.w) / 2.0);
    shot("5-home-row-middle");
}

/// Forty more made-up movies, one per year from 1980, all "Recently added": the Year row and
/// Home's first row then run well past the stage.
fn more_titles(app: &Screens) {
    use iptviewer_ui::sample::FACETS;
    let yi = FACETS.iter().position(|f| *f == "Year").unwrap();
    let ci = FACETS.iter().position(|f| *f == "Collection").unwrap();
    app.with(|c| {
        let base = c.cat.movies[0].clone();
        for n in 0..40 {
            let mut m = base.clone();
            m.id = format!("mx{n}");
            m.title = format!("Made Up Film {n}");
            m.poster = None;
            m.color = [0x2B4A6F, 0x6F2B3A, 0x2F5D3A, 0x5D4A2F][n % 4];
            m.t.0[yi] = vec![(1980 + n).to_string()];
            m.t.0[ci] = vec!["Recently added".into()];
            c.cat.movies.push(m);
        }
    });
}

fn load(p: &Path) -> (u32, u32, Vec<u8>) {
    let d = png::Decoder::new(std::io::BufReader::new(std::fs::File::open(p).unwrap()));
    let mut rd = d.read_info().unwrap();
    let mut buf = vec![0; rd.output_buffer_size()];
    let info = rd.next_frame(&mut buf).unwrap();
    let ch = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        _ => panic!("unexpected picture format in {}", p.display()),
    };
    let mut rgb = Vec::with_capacity((info.width * info.height * 3) as usize);
    for px in buf[..info.buffer_size()].chunks(ch) {
        rgb.extend_from_slice(&px[..3]);
    }
    (info.width, info.height, rgb)
}

fn side_by_side(m: &Path, a: &Path, out: &Path) {
    let (mw, mh, mb) = load(m);
    let (aw, ah, ab) = load(a);
    let (w, h) = (960u32, 540u32);
    let gap = 8;
    let mut img = vec![255u8; ((w * 2 + gap) * h * 3) as usize];
    for (ox, (sw, sh, sb)) in [(0, (mw, mh, &mb)), (w + gap, (aw, ah, &ab))] {
        for y in 0..h {
            for x in 0..w {
                // average the 2x2 block (box filter)
                let mut acc = [0u32; 3];
                for dy in 0..2 {
                    for dx in 0..2 {
                        let sx = ((x * 2 + dx) * sw / (w * 2)).min(sw - 1);
                        let sy = ((y * 2 + dy) * sh / (h * 2)).min(sh - 1);
                        let i = ((sy * sw + sx) * 3) as usize;
                        for c in 0..3 {
                            acc[c] += sb[i + c] as u32;
                        }
                    }
                }
                let o = ((y * (w * 2 + gap) + ox + x) * 3) as usize;
                for c in 0..3 {
                    img[o + c] = (acc[c] / 4) as u8;
                }
            }
        }
    }
    std::fs::create_dir_all(out.parent().unwrap()).unwrap();
    let f = std::fs::File::create(out).unwrap();
    let mut e = png::Encoder::new(std::io::BufWriter::new(f), w * 2 + gap, h);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.write_header().unwrap().write_image_data(&img).unwrap();
}
