//! The joined app on a made-up provider, headless: sign in, sync, failures, restart,
//! search, posters, playing, saved positions, episodes, and that no password or stream
//! address ever reaches the log or the screen.

mod common;

use common::*;
use iptviewer_app::app::{Msg, MSG_REFRESHED, MSG_REFRESH_FAILED, MSG_UNREACHABLE};
use iptviewer_core::{CatalogueStore, WatchItem};
use iptviewer_player::{EndReason, PlayerEvent, Track, TrackKind};
use slint::Model;

/// Signs in on a fresh app and waits for Home.
fn signed_in(name: &str) -> (Server, T) {
    let server = Server::start();
    let mut t = T::new(name, TestSecrets::default());
    assert_eq!(t.app.screen(), "login");
    t.sign_in(&server.address(), USER, PASS);
    t.until("Home after the first sync", |t| t.app.screen() == "home");
    (server, t)
}

#[test]
fn sign_in_sync_and_home() {
    let (server, mut t) = signed_in("sign-in");
    // the login is in the credential store, the password nowhere on screen
    // a new provider "p1", named as typed; its login under its own entry
    assert_eq!(t.app.current().as_deref(), Some("p1"));
    let ps = t.app.providers();
    assert_eq!((ps.len(), ps[0].name.as_str(), ps[0].server.as_str()), (1, "Home", server.address().as_str()));
    assert!(ps[0].last_synced.is_some());
    assert_eq!(t.secrets.entries(), vec!["IPTViewer/provider/p1".to_string()]);
    let saved = t.secrets.provider("p1").expect("login saved");
    assert_eq!((saved.server.as_str(), saved.username.as_str(), saved.password.as_str()), (server.address().as_str(), USER, PASS));
    {
        use slint::ComponentHandle;
        assert_eq!(t.app.screens.window().global::<iptviewer_ui::Api>().get_login_password(), "");
    }
    // the sync screen ended with the real counts: 3 channel rows, 3 movies, 1 series
    let rows: Vec<(String, String, bool)> = t.vm().get_sync_rows().iter().map(|r| (r.label.to_string(), r.count.to_string(), r.done)).collect();
    assert_eq!(rows[0].1, "3", "{rows:?}");
    assert_eq!(rows[1].1, "3", "{rows:?}");
    assert_eq!(rows[2].1, "1", "{rows:?}");
    // the catalogue is stored and loaded: 2 channels (DEMO ONE HD + SD are one, with two versions)
    let cat = t.app.catalog().unwrap();
    assert_eq!((cat.channels.len(), cat.movies.len(), cat.series.len()), (2, 3, 1));
    let stored = CatalogueStore::open(&t.pp().catalogue()).unwrap().load().unwrap().unwrap();
    assert_eq!(stored.movies.len(), 3);
    assert!(t.pp().root.ends_with("providers/p1") || t.pp().root.ends_with("providers\\p1"));
    // the saved list holds no login
    let list = std::fs::read_to_string(t.paths.providers_list()).unwrap();
    assert!(list.contains("\"Home\"") && !list.contains(USER) && !list.contains(PASS), "{list}");
    // the six lists were all asked for after the account check (at the same time)
    let reqs = server.state.lock().unwrap().requests.clone();
    for a in ["get_live_categories", "get_live_streams", "get_vod_categories", "get_vod_streams", "get_series_categories", "get_series"] {
        assert!(reqs.iter().any(|r| r.contains(&format!("action={a}"))), "{a} not requested");
    }
    // the Home banner's poster comes from the provider, on a background thread
    t.until("the banner poster", |t| t.vm().get_hero().has_poster);
    assert!(std::fs::read_dir(t.pp().posters()).unwrap().count() >= 1, "poster cached on disk");
    // Settings › Provider shows the account's end date, the library's size and when it was synced
    t.act("go:settings");
    t.act("scat:provider");
    let rows: Vec<String> = t.vm().get_settings_rows().iter().map(|r| format!("{} | {}", r.title, r.side)).collect();
    assert!(rows.iter().any(|r| r.starts_with("Active until 1 January 2030")), "{rows:?}");
    assert!(rows.iter().any(|r| r.starts_with("Refresh catalogue now | Last synced today at ")), "{rows:?}");
    let tiles: Vec<String> = t.vm().get_settings_tiles().iter().map(|x| format!("{} {}", x.value, x.label)).collect();
    assert_eq!(tiles, vec!["2 Channels", "3 Movies", "1 Series"]);
    assert_clean(&visible_texts(&t));
}

#[test]
fn wrong_password() {
    let server = Server::start();
    let mut t = T::new("wrong-password", TestSecrets::default());
    t.sign_in(&server.address(), USER, "not-the-right-one");
    t.until("back on Sign in", |t| t.app.screen() == "login" && !t.app.busy());
    assert_eq!(t.vm().get_login_error(), "The provider did not accept this username and password.");
    assert!(t.secrets.entries().is_empty(), "nothing saved");
    assert!(!t.app.signed_in());
    assert!(t.app.providers().is_empty(), "no provider added");
    assert!(!t.paths.provider_dir("p1").exists(), "its folder is gone again");
    assert_clean(&visible_texts(&t));
}

#[test]
fn expired_account() {
    let server = Server::start();
    server.set(|p| {
        p.status = "Expired".into();
        p.exp = 1_764_547_200; // 1 December 2025, 00:00 UTC
    });
    let mut t = T::new("expired", TestSecrets::default());
    t.sign_in(&server.address(), USER, PASS);
    t.until("the expired screen", |t| t.app.screen() == "expired");
    let s = t.vm().get_expired_meta().to_string();
    assert!(s.starts_with("The provider says this account ended on ") && s.contains("2025"), "{s}");
    assert!(t.secrets.entries().is_empty());
    assert!(t.app.providers().is_empty());
    assert_clean(&visible_texts(&t));
}

#[test]
fn provider_not_reachable() {
    // a port nobody listens on
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let mut t = T::new("unreachable", TestSecrets::default());
    t.sign_in(&format!("http://127.0.0.1:{port}"), USER, PASS);
    t.until("back on Sign in", |t| t.app.screen() == "login" && !t.app.busy());
    assert_eq!(t.vm().get_login_error(), MSG_UNREACHABLE);
    assert_clean(&visible_texts(&t));
}

#[test]
fn failed_refresh_keeps_the_catalogue() {
    let (server, mut t) = signed_in("refresh-fails");
    let before = t.app.catalog().unwrap();
    server.set(|p| p.fail_vod = true);
    t.act("refresh"); // the top bar's refresh button
    t.until("the refresh to end", |t| !t.app.busy() && t.app.screens.with(|c| c.refresh) == 3);
    assert_eq!(t.app.screen(), "home", "it runs in the background: no sync screen");
    assert_eq!(t.app.screens.with(|c| c.toast.clone()), MSG_REFRESH_FAILED);
    let after = t.app.catalog().unwrap();
    assert_eq!(after.movies.len(), before.movies.len());
    assert_eq!(after.last_synced, before.last_synced);
    let stored = CatalogueStore::open(&t.pp().catalogue()).unwrap().load().unwrap().unwrap();
    assert_eq!((stored.channels.len(), stored.movies.len()), (2, 3), "stored catalogue untouched");
    // and a refresh that works replaces it
    server.set(|p| p.fail_vod = false);
    t.act("refresh");
    t.until("the second refresh", |t| !t.app.busy() && t.app.screens.with(|c| c.refresh) == 2);
    assert_eq!(t.app.screen(), "home");
    assert_eq!(t.app.screens.with(|c| c.toast.clone()), MSG_REFRESHED);
    assert!(t.app.catalog().unwrap().last_synced >= before.last_synced);
    assert_clean(&visible_texts(&t));
}

#[test]
fn first_version_data_moves_to_provider_one() {
    let server = Server::start();
    let dir = folder("restart");
    // the first version's data: catalogue and library straight in the data folder, the login
    // under the single old entry, a setting and a My list entry in the old library
    {
        let paths = iptviewer_app::paths::Paths::at(dir.clone()).unwrap();
        let client = iptviewer_core::Client::new(iptviewer_core::Credentials::new(&server.address(), USER, PASS));
        let mut store = CatalogueStore::open(&paths.catalogue()).unwrap();
        let cat = iptviewer_core::sync(&client, &mut store, iptviewer_app::account::now_secs()).unwrap();
        let lib = iptviewer_core::Library::open(&paths.library()).unwrap();
        lib.set_setting("audio", "English").unwrap();
        lib.set_favourite(iptviewer_core::FavouriteKind::Movie, &cat.movies[1].key, true, 1).unwrap();
        std::fs::create_dir_all(paths.posters()).unwrap();
        std::fs::write(paths.posters().join("0000000000000001.img"), b"x").unwrap();
    }
    let secrets = TestSecrets::default();
    secrets.put(iptviewer_app::secrets::OLD_ENTRY, iptviewer_app::secrets::Login { server: server.address(), username: USER.into(), password: PASS.into() });
    let mut t = T::at(dir.clone(), secrets);
    // the list opens, with the first provider named after its host
    assert_eq!(t.app.screen(), "providers");
    let ps = t.app.providers();
    assert_eq!((ps.len(), ps[0].id.as_str(), ps[0].name.as_str()), (1, "p1", "127.0.0.1"));
    assert!(ps[0].last_synced.is_some(), "the old sync time is kept");
    assert_eq!(t.secrets.entries(), vec!["IPTViewer/provider/p1".to_string()], "the login moved to its own entry");
    for f in ["catalogue.db", "library.db", "posters"] {
        assert!(!dir.join(f).exists(), "{f} moved");
        assert!(dir.join("providers").join("p1").join(f).exists(), "{f} in p1");
    }
    assert!(dir.join("settings.db").is_file(), "settings shared from now on");
    t.until("the account check", |t| t.vm().get_provider_rows().iter().any(|r| r.status.starts_with("Active until")));
    // choosing it opens Home on the old catalogue, with the old settings and My list
    let asked = |s: &Server| s.state.lock().unwrap().requests.iter().filter(|r| r.contains("action=get_live_streams")).count();
    let lists_before = asked(&server);
    t.act("prov:p1");
    assert_eq!(t.app.screen(), "home");
    // opened for the first time since the start: refreshed in the background, on Home
    t.until("the refresh on opening", |t| !t.app.busy() && asked(&server) > lists_before);
    assert_eq!(t.app.screen(), "home");
    assert_eq!(t.app.screens.with(|c| c.lib.setting("audio")), "English");
    t.act("go:mylist");
    assert_eq!(t.vm().get_lib_rows().iter().map(|r| r.items.row_count()).sum::<usize>(), 1);

    drop(t);
    // a second start (on its own thread: one headless platform per thread)
    let address = server.address();
    std::thread::spawn(move || second_start(dir, address)).join().unwrap();
}

fn second_start(dir: std::path::PathBuf, address: String) {
    // no moving again, the same single provider
    let secrets = TestSecrets::default();
    secrets.put("IPTViewer/provider/p1", iptviewer_app::secrets::Login { server: address.clone(), username: USER.into(), password: PASS.into() });
    let mut t = T::at(dir, secrets);
    assert_eq!(t.app.screen(), "providers");
    assert_eq!(t.app.providers().len(), 1);

    // signing out of it: back to the list, its login gone, its lists kept
    t.act("prov:p1");
    t.act("signout");
    t.idle(50);
    assert_eq!(t.app.screen(), "providers");
    assert!(t.secrets.entries().is_empty(), "login removed");
    assert!(!t.app.signed_in());
    assert!(t.paths.provider_dir("p1").join("catalogue.db").is_file(), "lists kept");
    let rows = t.vm().get_provider_rows();
    assert_eq!(rows.row_data(0).unwrap().status, "Signed out");
    // choosing it again asks for the login, with its name and address filled in
    t.act("prov:p1");
    assert_eq!(t.app.screen(), "login");
    {
        use slint::ComponentHandle;
        let api = t.app.screens.window().global::<iptviewer_ui::Api>();
        assert_eq!((api.get_login_name().as_str(), api.get_login_address().as_str(), api.get_login_username().as_str()), ("127.0.0.1", address.as_str(), ""));
    }
    t.sign_in_as("Home", &address, USER, PASS);
    t.until("Home again", |t| t.app.screen() == "home" && !t.app.busy());
    assert_eq!(t.app.providers().len(), 1, "the same provider, not a new one");
    assert_eq!(t.app.providers()[0].name, "Home", "renamed as typed");
    assert!(t.secrets.provider("p1").is_some());
    assert_clean(&visible_texts(&t));
}

#[test]
fn search_uses_the_core_index() {
    let (_server, mut t) = signed_in("search");
    t.act("go:search");
    t.act("q:harbour");
    t.until("search results", |t| t.vm().get_results().iter().any(|r| r.title == "Quiet Harbour"));
    // an English typo still finds the movie (the core's typo tolerance)
    t.act("q:paper lanturn");
    t.until("typo results", |t| t.vm().get_results().iter().any(|r| r.title == "Paper Lantern"));
    let titles: Vec<String> = t.vm().get_results().iter().map(|r| r.title.to_string()).collect();
    assert!(!titles.iter().any(|x| x == "Quiet Harbour"), "old answer replaced: {titles:?}");
}

#[test]
fn positions_are_saved_and_resumed() {
    let (_server, mut t) = signed_in("positions");
    let m = t.movie_id("Paper Lantern");
    t.act(&format!("play:{m}"));
    let loads = t.video.loads();
    let (url, start) = loads.last().cloned().expect("load");
    assert!(url.contains("/movie/") && url.contains(PASS), "the player gets the real address");
    assert_eq!(start, 0.0);
    let ib = t.app.inbox();
    ib.send(Msg::Player(PlayerEvent::Loaded));
    ib.send(Msg::Player(PlayerEvent::Duration(600.0)));
    for s in [1.0, 3.0, 6.0, 9.0] {
        ib.send(Msg::Player(PlayerEvent::Position(s)));
    }
    t.idle(30);
    let key = t.app.catalog().unwrap().movies.iter().find(|x| x.title == "Paper Lantern").unwrap().key.clone();
    let lib = t.app.library();
    let p = lib.position(&WatchItem::movie(&key)).unwrap().expect("saved while playing");
    assert_eq!((p.pos, p.len), (6.0, 600.0), "saved every 5 seconds of playing");
    ib.send(Msg::Player(PlayerEvent::Position(130.0)));
    t.idle(30);
    // pause saves
    t.act("pl:toggle");
    assert!(t.video.calls().contains(&"pause".to_string()));
    assert_eq!(lib.position(&WatchItem::movie(&key)).unwrap().unwrap().pos, 130.0);
    ib.send(Msg::Player(PlayerEvent::Paused(true)));
    ib.send(Msg::Player(PlayerEvent::Position(131.0)));
    t.idle(30);
    // leaving saves the left-off picture first, then stops
    t.act("back");
    let calls = t.video.calls();
    let frame = calls.iter().find(|c| c.starts_with("frame ")).cloned().expect("frame asked for");
    assert!(!calls.ends_with(&["stop".to_string()]), "not stopped before the picture is saved");
    let path = std::path::PathBuf::from(frame.trim_start_matches("frame "));
    std::fs::write(&path, png_bytes()).unwrap();
    ib.send(Msg::Player(PlayerEvent::FrameSaved(Ok(path))));
    t.idle(30);
    assert_eq!(t.video.calls().last().map(String::as_str), Some("stop"));
    assert_eq!(lib.position(&WatchItem::movie(&key)).unwrap().unwrap().pos, 131.0, "saved on leaving");
    // Continue watching on Home, with the left-off picture
    t.act("go:home");
    t.until("continue watching with its picture", |t| {
        let rows = t.vm().get_rows();
        let first = rows.row_data(0).unwrap();
        first.title == "Continue watching" && first.wides.iter().any(|w| w.title == "Paper Lantern" && w.has_still)
    });
    // coming back starts 5 seconds earlier
    t.act(&format!("play:{m}"));
    assert_eq!(t.video.loads().last().unwrap().1, 126.0);
    assert_eq!(t.app.screens.with(|c| c.toast.clone()), "Resuming from 2:06");
    // played to the end: finished, leaves Continue watching
    ib.send(Msg::Player(PlayerEvent::Position(599.0)));
    ib.send(Msg::Player(PlayerEvent::Ended(EndReason::Finished)));
    t.idle(30);
    assert!(lib.position(&WatchItem::movie(&key)).unwrap().unwrap().finished());
    assert_clean(&visible_texts(&t));
}

#[test]
fn episodes_come_from_the_provider() {
    let (server, mut t) = signed_in("episodes");
    let s = t.series_id("Quiet Harbour");
    t.act(&format!("detail:{s}"));
    t.until("the episode list", |t| t.vm().get_detail_episodes().row_count() == 2);
    let eps: Vec<(String, String)> = t.vm().get_detail_episodes().iter().map(|e| (e.title.to_string(), e.state.to_string())).collect();
    assert_eq!(eps, vec![("Episode 1".to_string(), "25:00".to_string()), ("The Pier".to_string(), "26:00".to_string())]);
    assert_eq!(t.vm().get_detail_seasons().row_count(), 2);
    assert!(server.state.lock().unwrap().requests.iter().any(|r| r.contains("action=get_series_info") && r.contains("series_id=501")));
    // season 2, episode 1 plays episode 9201
    t.act(&format!("play:{s}:2:1"));
    let (url, _) = t.video.loads().last().cloned().unwrap();
    assert!(url.contains("/series/") && url.ends_with("/9201.mkv"), "episode address");
    // next episode from the last one: there is none
    t.act("pl:nextep");
    assert_eq!(t.app.screens.with(|c| c.toast.clone()), "This is the last episode");
    assert_clean(&visible_texts(&t));
}

#[test]
fn channels_versions_tracks_and_errors() {
    let (_server, mut t) = signed_in("channels");
    let st = t.app.screens.with(|c| c.cat.stations.iter().find(|s| s.name.contains("DEMO ONE")).map(|s| (s.id.clone(), s.variants.clone())).unwrap());
    assert_eq!(st.1.len(), 2, "two versions: {:?}", st.1);
    t.act(&format!("play:{}", st.0));
    let first = t.video.loads().last().cloned().unwrap().0;
    assert!(first.contains("/live/") && first.ends_with("/11.ts"), "best version first");
    // tracks: Arabic preferred by default; the panel lists the real ones
    let ib = t.app.inbox();
    let tr = |id, kind, lang: &str, sel| Track { id, kind, title: None, lang: Some(lang.into()), codec: None, selected: sel, default: false, external: false };
    ib.send(Msg::Player(PlayerEvent::Loaded));
    ib.send(Msg::Player(PlayerEvent::TracksChanged(vec![tr(1, TrackKind::Audio, "eng", true), tr(2, TrackKind::Audio, "ara", false), tr(3, TrackKind::Subtitle, "eng", false)])));
    t.idle(30);
    assert!(t.video.calls().contains(&"audio Some(2)".to_string()), "{:?}", t.video.calls());
    let opts = t.app.screens.with(|c| c.p.as_ref().map(|p| (p.audio_opts.clone(), p.subs_opts.clone())).unwrap());
    assert_eq!(opts, (vec!["English".to_string(), "Arabic".to_string()], vec!["Off".to_string(), "English".to_string()]));
    t.act("pl:subs:English");
    assert!(t.video.calls().contains(&"subs Some(3)".to_string()));
    // the stream fails with an mpv message holding the address: the error state shows,
    // and the log keeps only the host
    ib.send(Msg::Player(PlayerEvent::Ended(EndReason::Error(format!("The stream could not be opened ({first})")))));
    t.idle(30);
    assert!(t.vm().get_player().error);
    let shown = t.vm().get_player();
    assert_eq!(shown.error_why, "The stream could not be opened.");
    assert!(!shown.error_meta.contains("did not answer"), "{}", shown.error_meta);
    assert_clean(&visible_texts(&t));
    assert_eq!(iptviewer_app::playback::reason("The stream could not be opened (http://h/live/u/p/1.ts: HTTP error 403 Forbidden)"), "The stream could not be opened. (HTTP error 403)");
    // Try another version: the SD copy
    t.act("pl:otherversion");
    assert!(t.video.loads().last().unwrap().0.ends_with("/12.ts"));
    // a load that fails at once
    *t.video.fail_load.lock().unwrap() = Some("could not open {url}".into());
    t.act("pl:retry");
    t.idle(30);
    assert!(t.vm().get_player().error);
    assert_clean(&visible_texts(&t));
    let log = iptviewer_app::log::captured();
    assert!(log.iter().any(|l| l.contains("stream error: The stream could not be opened (http://127.0.0.1:")), "masked line kept: {log:?}");
}

#[test]
fn favourites_and_my_list_are_kept() {
    let (_server, mut t) = signed_in("library");
    let st = t.app.screens.with(|c| c.cat.stations[0].id.clone());
    t.act(&format!("fav:{st}"));
    t.idle(30);
    let lib = t.app.library();
    let fav = lib.favourites(iptviewer_core::FavouriteKind::Channel).unwrap();
    assert_eq!(fav.len(), 1);
    let m = t.movie_id("Glass Orchard");
    let s = t.series_id("Quiet Harbour");
    t.act(&format!("mylist:{m}"));
    std::thread::sleep(std::time::Duration::from_millis(5));
    t.act(&format!("mylist:{s}"));
    let list = t.app.screens.with(|c| c.lib.my_list());
    assert_eq!(list, vec![s.clone(), m.clone()], "newest first, movies and series together");
    t.act("go:settings");
    t.act("set:audio");
    // settings are shared by every provider: in settings.db, not the provider's library
    let shared = iptviewer_core::Library::open(&t.paths.settings()).unwrap();
    assert_eq!(shared.setting("audio").unwrap().as_deref(), Some("English"));
    assert_eq!(lib.setting("audio").unwrap(), None);
}

fn png_bytes() -> Vec<u8> {
    let img = image::RgbaImage::from_pixel(16, 9, image::Rgba([10, 120, 200, 255]));
    let mut out = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(img).write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}
