//! Refreshing the catalogue (2026-12-29): what plays, what is on screen and its pictures stay
//! with their titles when the provider's lists move, and a refresh that finds nothing new
//! leaves the screens alone.

mod common;

use std::sync::Arc;

use common::*;
use iptviewer_app::account;
use iptviewer_app::app::Msg;
use iptviewer_app::posters::{decode, Done};
use iptviewer_core::{CatalogueStore, WatchItem};
use iptviewer_player::PlayerEvent;
use slint::Model;

fn signed_in(name: &str) -> (Server, T) {
    let server = Server::start();
    let mut t = T::new(name, TestSecrets::default());
    t.sign_in(&server.address(), USER, PASS);
    t.until("Home after the first sync", |t| t.app.screen() == "home");
    (server, t)
}

fn refresh(t: &mut T) {
    t.act("refresh");
    t.until("the refresh to end", |t| !t.app.busy() && t.app.screens.with(|c| c.refresh) == 2);
}

fn lists(server: &Server) -> usize {
    server.state.lock().unwrap().requests.iter().filter(|r| r.ends_with("action=get_vod_streams")).count()
}

#[test]
fn a_refresh_while_playing_keeps_the_title() {
    let (server, mut t) = signed_in("refresh-playing");
    let m = t.movie_id("Paper Lantern");
    let key = t.app.catalog().unwrap().movies.iter().find(|x| x.title == "Paper Lantern").unwrap().key.clone();
    t.act(&format!("detail:{m}"));
    t.until("its poster", |t| t.vm().get_detail().has_poster);
    t.act(&format!("play:{m}"));
    let ib = t.app.inbox();
    ib.send(Msg::Player(PlayerEvent::Loaded));
    ib.send(Msg::Player(PlayerEvent::Duration(600.0)));
    ib.send(Msg::Player(PlayerEvent::Position(100.0)));
    t.idle(30);
    let before = t.app.catalog().unwrap();
    server.set(|p| p.front = true);
    refresh(&mut t);
    assert!(Arc::ptr_eq(&before, &t.app.catalog().unwrap()), "the new lists wait for the player to close");
    ib.send(Msg::Player(PlayerEvent::Position(130.0)));
    t.idle(30);
    t.act("back");
    t.until("the new catalogue", |t| t.app.catalog().unwrap().movies.len() == 4);
    // the position is under the title that played, and only there
    let lib = t.app.library();
    assert_eq!(lib.position(&WatchItem::movie(&key)).unwrap().unwrap().pos, 130.0);
    for other in t.app.catalog().unwrap().movies.iter().filter(|x| x.key != key) {
        assert!(lib.position(&WatchItem::movie(&other.key)).unwrap().is_none(), "{} got a position", other.title);
    }
    // its page is still open, now under its new place, with the picture it had
    let now = t.movie_id("Paper Lantern");
    assert_ne!(now, m, "the new movie came first");
    let d = t.vm().get_detail();
    assert_eq!((d.title.as_str(), d.has_poster), ("Paper Lantern", true));
    assert!(t.app.screens.focused().contains(&format!(":{now}")), "the focus is on it: {}", t.app.screens.focused());
}

#[test]
fn a_series_page_and_a_channel_stay_open() {
    let (server, mut t) = signed_in("refresh-pages");
    let s = t.series_id("Quiet Harbour");
    t.act(&format!("detail:{s}"));
    t.until("its episodes", |t| t.app.screens.with(|c| c.find(&s).unwrap().seasons.len()) == 2);
    server.set(|p| p.front = true);
    refresh(&mut t);
    let now = t.series_id("Quiet Harbour");
    assert_ne!(now, s);
    assert_eq!(t.vm().get_detail().title, "Quiet Harbour");
    assert_eq!(t.app.screens.with(|c| c.find(&now).unwrap().seasons.len()), 2, "its episodes stay listed");
    // an episode plays from the right series
    t.act(&format!("play:{now}:2:1"));
    t.until("the episode", |t| t.video.loads().last().is_some_and(|l| l.0.contains("9201")));
    t.act("back");
    t.idle(1200);
    // Live TV: the highlighted channel stays the same one when lists move back
    t.act("go:live");
    t.act("lcat:All");
    let id = t.app.screens.with(|c| c.cat.stations.iter().find(|s| s.name.contains("NEWS")).unwrap().id.clone());
    t.app.screens.with(|c| c.focus_on(&format!("play:{id}")));
    let name = t.vm().get_preview().name.to_string();
    server.set(|p| p.front = false);
    refresh(&mut t);
    let after = t.app.screens.with(|c| c.cat.stations.iter().find(|s| s.name.contains("NEWS")).unwrap().id.clone());
    assert_ne!(id, after);
    assert_eq!(t.app.screens.focused(), format!("live/play:{after}"));
    assert_eq!(t.vm().get_preview().name.as_str(), name);
    // a title that is gone: its page goes back to the list
    server.set(|p| p.front = true);
    refresh(&mut t);
    let gone = t.movie_id("Early Bird");
    t.act(&format!("detail:{gone}"));
    server.set(|p| p.front = false);
    refresh(&mut t);
    assert_eq!(t.app.screen(), "movies");
}

#[test]
fn the_same_lists_leave_everything_alone() {
    let (server, mut t) = signed_in("refresh-same");
    let before = t.app.catalog().unwrap();
    refresh(&mut t);
    assert!(Arc::ptr_eq(&before, &t.app.catalog().unwrap()), "nothing changed: the catalogue stays");
    // opened with lists two days old: refreshed once, not again at every tick
    let (dir, secrets) = (t.paths.root.clone(), t.secrets.clone());
    let file = t.pp().catalogue();
    drop(t);
    {
        let mut db = CatalogueStore::open(&file).unwrap();
        let l = db.load_lists().unwrap();
        db.replace_all(&l, account::now_secs() - 2 * 86_400).unwrap();
    }
    let n = lists(&server);
    // (another thread: Slint keeps one platform per thread)
    let logins = secrets.0.borrow().clone();
    std::thread::spawn(move || second_start(dir, logins, server, n)).join().unwrap();
}

fn second_start(dir: std::path::PathBuf, logins: std::collections::HashMap<String, iptviewer_app::secrets::Login>, server: Server, n: usize) {
    let secrets = TestSecrets(std::rc::Rc::new(std::cell::RefCell::new(logins)));
    let mut t = T::at(dir, secrets);
    t.act("prov:p1");
    t.until("its refresh", |t| t.app.screen() == "home" && !t.app.busy() && lists(&server) == n + 1);
    for _ in 0..3 {
        t.app.tick();
        t.idle(60);
    }
    assert_eq!(lists(&server), n + 1, "no refresh after refresh");
    t.act("go:settings");
    t.act("scat:provider");
    let rows: Vec<String> = t.vm().get_settings_rows().iter().map(|r| format!("{} | {}", r.title, r.side)).collect();
    assert!(rows.iter().any(|r| r.starts_with("Refresh catalogue now | Last synced today at ")), "{rows:?}");
}

#[test]
fn late_posters_are_dropped() {
    let (_server, mut t) = signed_in("late-posters");
    let id = t.movie_id("Glass Orchard"); // the provider sends no poster for it
    let slot = t.app.screens.with(|c| c.find(&id).unwrap().poster.unwrap());
    let pic = || Some(decode(&png_bytes(), (480, 720)).unwrap().with_tile());
    t.act(&format!("detail:{id}"));
    let (ib, no) = (t.app.inbox(), t.app.catalogue_no());
    ib.send(Msg::Pictures(Done::Poster(no - 1, slot, pic())));
    t.idle(60);
    assert!(!t.vm().get_detail().has_poster, "a picture asked for before the lists changed");
    ib.send(Msg::Pictures(Done::Poster(no, slot, pic())));
    t.idle(60);
    assert!(t.vm().get_detail().has_poster);
}

#[test]
fn freed_left_off_pictures_come_back() {
    let (_server, mut t) = signed_in("stills");
    let m = t.movie_id("Paper Lantern");
    t.act(&format!("play:{m}"));
    let ib = t.app.inbox();
    ib.send(Msg::Player(PlayerEvent::Duration(600.0)));
    ib.send(Msg::Player(PlayerEvent::Position(130.0)));
    t.idle(30);
    t.act("back");
    let frame = t.video.calls().iter().find_map(|c| c.strip_prefix("frame ").map(std::path::PathBuf::from)).unwrap();
    std::fs::write(&frame, png_bytes()).unwrap();
    ib.send(Msg::Player(PlayerEvent::FrameSaved(Ok(frame))));
    let shows = |t: &mut T| t.vm().get_rows().iter().any(|r| r.wides.iter().any(|w| w.title == "Paper Lantern" && w.has_still));
    t.act("go:home");
    t.until("its picture", shows);
    // many newer ones: its picture is freed when the screen changes
    let img = decode(&png_bytes(), (64, 64)).unwrap().to_image();
    t.act("go:settings");
    t.app.screens.with(|c| c.set_stills((0..150).map(|n| (format!("m{}", 900 + n), img.clone())).collect()));
    assert!(t.app.screens.with(|c| c.has_still(&m)));
    t.act("go:search");
    assert!(!t.app.screens.with(|c| c.has_still(&m)));
    t.act("go:home");
    t.until("its picture again", shows);
}

fn png_bytes() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(64, 96, image::Rgba([10, 120, 200, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}
