//! Several providers, posters for titles the provider sends none for (TVmaze, Wikipedia, a
//! frame of the stream), and a movie's Quality, headless on made-up providers and made-up
//! poster services on 127.0.0.1.

mod common;

use common::*;
use iptviewer_app::app::MSG_NO_LISTS;
use iptviewer_app::secrets::{Login, OLD_TMDB_ENTRY};
use slint::Model;

fn rows(t: &T) -> Vec<(String, String, String)> {
    t.vm().get_provider_rows().iter().map(|r| (r.name.to_string(), r.status.to_string(), r.synced.to_string())).collect()
}

/// The sync screen's rows: (label, count text, done).
fn sync_rows(t: &T) -> Vec<(String, String, bool)> {
    t.vm().get_sync_rows().iter().map(|r| (r.label.to_string(), r.count.to_string(), r.done)).collect()
}

fn row(label: &str, count: &str, done: bool) -> (String, String, bool) {
    (label.into(), count.into(), done)
}

/// The six lists are asked for at the same time: while the provider holds back the series
/// lists, the channel and movie lists come in, and each row shows its own state.
#[test]
fn catalogue_lists_download_at_the_same_time() {
    let server = Server::start();
    server.set(|p| p.series_gate = 1);
    let mut t = T::new("lists-together", TestSecrets::default());
    t.sign_in(&server.address(), USER, PASS);
    // the series lists not answering: Channels and Movies finish anyway
    t.until("channels and movies while series waits", |t| {
        let r = sync_rows(t);
        r.len() == 4 && r[0].1 == "3" && r[1].1 == "3"
    });
    assert_eq!(t.app.screen(), "sync");
    assert_eq!(
        sync_rows(&t),
        vec![row("Channels", "3", true), row("Movies", "3", true), row("Series", "Waiting", false), row("Reading names and tags", "Waiting", false)]
    );
    // both series lists were asked for while the others were answered
    let reqs = server.state.lock().unwrap().requests.clone();
    for a in ["get_series_categories", "get_series"] {
        assert!(reqs.iter().any(|r| r.ends_with(&format!("action={a}"))), "{a} not asked for yet");
    }
    // the series list starts arriving: its row counts the bytes
    server.set(|p| p.series_gate = 2);
    t.until("series downloading", |t| sync_rows(t)[2].1 == "Downloading · 0.3 MB");
    assert_eq!(sync_rows(&t)[3], row("Reading names and tags", "Waiting", false));
    assert_eq!(t.app.screen(), "sync");
    // the rest arrives: its count, then Home
    server.set(|p| p.series_gate = 0);
    t.until("Home after the sync", |t| t.app.screen() == "home" && !t.app.busy());
    assert_eq!(sync_rows(&t)[..3], [row("Channels", "3", true), row("Movies", "3", true), row("Series", "1", true)]);
    assert_eq!(t.app.catalog().unwrap().series.len(), 1);
    assert_clean(&visible_texts(&t));
}

/// One list failing ends the sync with the failure, without waiting for the lists still
/// being held back.
#[test]
fn one_failed_list_ends_the_sync() {
    let server = Server::start();
    server.set(|p| {
        p.series_gate = 1;
        p.fail_vod = true;
    });
    let mut t = T::new("one-list-fails", TestSecrets::default());
    t.sign_in(&server.address(), USER, PASS);
    t.until("back on Sign in", |t| t.app.screen() == "login" && !t.app.busy());
    assert_eq!(t.vm().get_login_error(), MSG_NO_LISTS);
    assert!(t.app.catalog().is_none_or(|c| c.movies.is_empty()), "no catalogue from a failed sync");
    server.set(|p| p.series_gate = 0);
    assert_clean(&visible_texts(&t));
}

#[test]
fn several_providers_each_with_their_own_lists() {
    let (s1, s2) = (Server::start(), Server::start());
    let mut t = T::new("several", TestSecrets::default());
    t.sign_in_as("Home", &s1.address(), USER, PASS);
    t.until("Home of the first", |t| t.app.screen() == "home" && !t.app.busy());
    assert_eq!(t.app.current().as_deref(), Some("p1"));

    // Switch provider: the list, with its account status and last sync
    t.act("go:providers");
    assert_eq!(t.app.screen(), "providers");
    t.until("the account check", |t| rows(t).first().is_some_and(|r| r.1.starts_with("Active until")));
    let r = rows(&t);
    assert_eq!(r[0].0, "Home");
    assert!(r[0].2.starts_with("Last synced today at "), "{r:?}");

    // Add provider: Sign in, with Back to the list
    t.act("provadd");
    assert_eq!(t.app.screen(), "login");
    assert!(t.vm().get_login_can_back());
    t.act("go:providers");
    assert_eq!(t.app.screen(), "providers");
    t.act("provadd");
    // the name is needed
    t.sign_in_as("", &s2.address(), USER, PASS);
    assert_eq!(t.app.screen(), "login");
    assert_eq!(t.vm().get_login_error(), "Give this provider a name, for example Home.");
    t.sign_in_as("Holiday flat", &s2.address(), USER, PASS);
    t.until("Home of the second", |t| t.app.screen() == "home" && !t.app.busy());
    assert_eq!(t.app.current().as_deref(), Some("p2"));
    assert_eq!(t.secrets.entries(), vec!["IPTViewer/provider/p1".to_string(), "IPTViewer/provider/p2".to_string()]);
    assert!(t.paths.provider_dir("p2").join("catalogue.db").is_file());

    // My list belongs to the provider it was made on
    let m = t.movie_id("Glass Orchard");
    t.act(&format!("mylist:{m}"));
    assert_eq!(t.app.screens.with(|c| c.lib.my_list()), vec![m.clone()]);
    t.act("go:providers");
    t.act("prov:p1");
    assert_eq!((t.app.screen().as_str(), t.app.current().as_deref()), ("home", Some("p1")));
    assert!(t.app.screens.with(|c| c.lib.my_list()).is_empty(), "the first provider's own list");
    t.act("back");
    assert_eq!(t.app.screen(), "home", "the other provider's screens are not in Back");
    t.act("go:providers");
    t.act("prov:p2");
    assert_eq!(t.app.screens.with(|c| c.lib.my_list()), vec![m]);

    // statuses are checked again each time the list opens
    s2.set(|p| p.password = "changed-by-the-provider".into());
    t.act("go:providers");
    t.until("the new status", |t| rows(t).iter().any(|r| r.0 == "Holiday flat" && r.1 == "Login not accepted"));
    assert!(rows(&t).iter().any(|r| r.0 == "Home" && r.1.starts_with("Active until")));

    // Remove: the first press asks, the second removes the login, lists and pictures
    t.act("provdel:p2");
    assert_eq!(t.app.providers().len(), 2);
    assert!(t.vm().get_provider_rows().iter().any(|r| r.confirm));
    t.act("provdel:p2");
    t.idle(30);
    assert_eq!(t.app.providers().len(), 1);
    assert!(!t.paths.provider_dir("p2").exists(), "its folder is gone");
    assert_eq!(t.secrets.entries(), vec!["IPTViewer/provider/p1".to_string()]);
    assert_eq!(rows(&t).len(), 1);
    let list = std::fs::read_to_string(t.paths.providers_list()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&list).unwrap();
    let names: Vec<&str> = v["providers"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["Home"]);
    // only a note of the removal stays, for the account's other devices: no address or login
    let notes = v["removed"].as_array().unwrap();
    assert_eq!(notes.len(), 1, "{list}");
    assert_eq!((notes[0]["name"].as_str(), notes[0]["removed"].as_bool()), (Some("Holiday flat"), Some(true)));
    for k in ["server", "username", "password"] {
        assert!(notes[0][k].as_str().unwrap_or("").is_empty(), "the note holds a {k}");
    }
    assert!(!list.contains(&s2.address()) && !list.contains(PASS));

    // removing the last one: Sign in, with nothing to go back to
    t.act("provdel:p1");
    t.act("provdel:p1");
    t.idle(30);
    assert_eq!(t.app.screen(), "login");
    assert!(!t.vm().get_login_can_back());
    assert!(t.app.providers().is_empty() && t.secrets.entries().is_empty() && t.app.current().is_none());
    assert!(!t.paths.provider_dir("p1").exists());
    assert_clean(&visible_texts(&t));
}

/// Providers › Edit: the form shows the saved name, address and username but never the
/// password; a new name alone is saved without asking the provider; a changed login is saved
/// only once the provider accepts it; the lists and history stay.
#[test]
fn edit_a_provider() {
    use slint::ComponentHandle;
    let s = Server::start();
    let mut t = T::new("edit", TestSecrets::default());
    t.sign_in_as("Home", &s.address(), USER, PASS);
    t.until("Home", |t| t.app.screen() == "home" && !t.app.busy());
    let m = t.movie_id("Glass Orchard");
    t.act(&format!("mylist:{m}"));
    t.act("go:providers");
    assert!(t.vm().get_provider_rows().iter().any(|r| r.edit_fid.ends_with("provedit:p1")));

    let api = |t: &T| {
        let a = t.app.screens.window().global::<iptviewer_ui::Api>();
        (a.get_login_name().to_string(), a.get_login_address().to_string(), a.get_login_username().to_string(), a.get_login_password().to_string())
    };
    t.act("provedit:p1");
    assert_eq!(t.app.screen(), "login");
    assert!(t.vm().get_login_edit());
    assert_eq!(api(&t), ("Home".to_string(), s.address(), USER.to_string(), String::new()), "never the password");

    // a new name alone: saved at once (no wait for the provider)
    t.sign_in_as("Living room", &s.address(), USER, "");
    assert_eq!(t.app.screen(), "providers", "saved without waiting for an answer");
    assert_eq!(t.vm().get_toast(), "Provider saved");
    assert_eq!(t.app.providers()[0].name, "Living room");
    assert_eq!(t.secrets.provider("p1").unwrap().password, PASS);

    // a wrong password: the usual error, nothing changes
    t.act("provedit:p1");
    t.sign_in_as("Living room", &s.address(), USER, "not-the-password");
    t.until("the refusal", |t| !t.vm().get_login_error().is_empty());
    assert_eq!(t.app.screen(), "login");
    assert_eq!(t.vm().get_login_error(), "The provider did not accept this username and password.");
    assert_eq!(t.secrets.provider("p1").unwrap().password, PASS);

    // the provider changed the password: the new one is checked, then kept
    s.set(|p| p.password = "New-Made-Up-9".into());
    t.sign_in_as("Living room", &s.address(), USER, "New-Made-Up-9");
    t.until("saved", |t| t.app.screen() == "providers");
    assert_eq!(t.secrets.provider("p1").unwrap().password, "New-Made-Up-9");
    assert_eq!(t.app.providers().len(), 1);
    assert!(t.paths.provider_dir("p1").join("catalogue.db").is_file(), "its lists stay");
    t.act("prov:p1");
    assert_eq!(t.app.screen(), "home");
    assert_eq!(t.app.screens.with(|c| c.lib.my_list()), vec![m], "its My list stays");
    assert_clean(&visible_texts(&t));
    assert!(!visible_texts(&t).iter().any(|x| x.contains("New-Made-Up-9")), "the new password is never shown or logged");
}

#[test]
fn movie_quality_plays_that_copy() {
    let server = Server::start();
    server.set(|p| p.two_copies = true);
    let mut t = T::new("quality", TestSecrets::default());
    t.sign_in(&server.address(), USER, PASS);
    t.until("Home", |t| t.app.screen() == "home" && !t.app.busy());
    let m = t.movie_id("Paper Lantern");
    t.act(&format!("play:{m}"));
    let first = t.video.loads().last().unwrap().0.clone();
    assert!(first.contains("/201."), "the best copy first");
    let buttons: Vec<String> = t.vm().get_player_buttons().iter().map(|b| b.label.to_string()).collect();
    assert!(buttons.iter().any(|b| b == "Quality"), "{buttons:?}");
    t.act("pl:panel:quality");
    t.act("pl:quality:SD");
    let now = t.video.loads().last().unwrap().0.clone();
    assert!(now.contains("/204."), "the SD copy");
    assert_clean(&visible_texts(&t));
}

/// Opens a movie's page and says whether its poster shows (after waiting for it).
fn poster_shows(t: &mut T, title: &str) -> bool {
    let id = t.movie_id(title);
    t.act(&format!("detail:{id}"));
    let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while std::time::Instant::now() < end {
        t.idle(20);
        if t.vm().get_detail().has_poster {
            t.act("back");
            return true;
        }
    }
    t.act("back");
    false
}

/// Runs art jobs on the art thread alone and waits for each answer: slot -> found a picture.
fn run_art(sources: iptviewer_app::art::Sources, grabber: &FakeGrabber, name: &str, jobs: Vec<iptviewer_app::art::ArtJob>) -> std::collections::HashMap<usize, bool> {
    use iptviewer_app::art::{Art, Found};
    use std::sync::{Arc, Mutex};
    let root = iptviewer_app::paths::Paths::at(folder(name)).unwrap();
    let paths = root.provider("p1").unwrap();
    let got: Arc<Mutex<std::collections::HashMap<usize, bool>>> = Arc::default();
    let g2 = got.clone();
    let art = Art::new(sources, Some(Arc::new(grabber.clone())), Arc::new(move |_, slot, f| {
        g2.lock().unwrap().insert(slot, matches!(f, Found::Pic(_)));
    }));
    art.reset(Some(paths));
    let n = jobs.len();
    // asked oldest first: the newest is done first, so ask in reverse to keep this order
    for j in jobs.into_iter().rev() {
        art.ask(j);
    }
    let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
    while got.lock().unwrap().len() < n && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let r = got.lock().unwrap().clone();
    assert_eq!(r.len(), n, "every job answered");
    r
}

fn job(slot: usize, series: bool, title: &str, year: Option<i32>, frame: bool) -> iptviewer_app::art::ArtJob {
    let stream: Option<iptviewer_app::art::StreamOf> = if frame { Some(Box::new(|| Some("http://127.0.0.1:9/movie/x/y/1.mp4".into()))) } else { None };
    iptviewer_app::art::ArtJob { slot, key: format!("{}:{}", if series { "series" } else { "movie" }, title), series, title: title.into(), year, stream }
}

/// TVmaze for series, then Arabic or English Wikipedia, then a frame; only the title is
/// sent, with the program's User-Agent; a wrong show or article is not used.
#[test]
fn keyless_posters_in_order() {
    let web = FakePosters::start();
    web.show("Made Up Show", "2025-03-01");
    web.show("Other Made Up Show", "2010-01-10"); // the wrong years for the title below
    web.page("en", "Other Made Up Show (TV series)", "2020 television series");
    web.page("ar", "بيت الريح المصنوع (فيلم)", "فيلم 2026");
    web.page("en", "Plain Made Up Film", "2024 film");
    web.page("en", "Wrong Kind", "village in an invented county");
    web.state.lock().unwrap().busy = 1; // the very first answer is "too many requests"
    let grabber = FakeGrabber::default();
    let got = run_art(
        web.sources(),
        &grabber,
        "keyless",
        vec![
            job(0, true, "Made Up Show", Some(2025), false),
            job(1, true, "Other Made Up Show", Some(2020), false),
            job(2, false, "بيت الريح المصنوع", Some(2026), false),
            job(3, false, "Plain Made Up Film", Some(2024), false),
            job(4, false, "Wrong Kind", None, false),
            job(5, false, "Nowhere Made Up", None, true),
        ],
    );
    assert_eq!(got[&0], true, "TVmaze has the series");
    assert_eq!(got[&1], true, "the TVmaze show of another year is skipped; English Wikipedia has it");
    assert_eq!(got[&2], true, "Arabic Wikipedia has the Arabic title");
    assert_eq!(got[&3], true, "English Wikipedia has the movie");
    assert_eq!(got[&4], false, "an article that is not a film is not used");
    assert_eq!(got[&5], true, "a frame of the stream when no service has it");
    let reqs = web.requests();
    let tv: Vec<&String> = reqs.iter().map(|(p, _)| p).filter(|p| p.starts_with("/tvmaze/")).collect();
    assert!(tv.iter().all(|p| query_value(p, "q").is_some_and(|q| q == "Made Up Show" || q == "Other Made Up Show")), "TVmaze: series only, the title only: {tv:?}");
    // The first request is answered "too many requests". Which service gets it depends on
    // when the art thread wakes (newest job first), so check the retry, not the service.
    assert!(reqs.len() >= 2 && reqs[0].0 == reqs[1].0, "asked again after the busy answer: {:?}", reqs.iter().take(2).map(|(p, _)| p).collect::<Vec<_>>());
    assert!(tv.len() >= 2, "both series asked TVmaze: {tv:?}");
    let ar: Vec<&String> = reqs.iter().map(|(p, _)| p).filter(|p| p.starts_with("/ar/")).collect();
    assert_eq!(ar.len(), 1, "Arabic Wikipedia only for the Arabic title: {ar:?}");
    assert_eq!(query_value(ar[0], "gsrsearch").as_deref(), Some("بيت الريح المصنوع"));
    for (p, _) in reqs.iter().filter(|(p, _)| p.contains("/w/api.php")) {
        let q = query_value(p, "gsrsearch").unwrap();
        assert!(["Other Made Up Show", "بيت الريح المصنوع", "Plain Made Up Film", "Wrong Kind", "Nowhere Made Up"].contains(&q.as_str()), "only the title is searched: {q}");
    }
    assert!(reqs.iter().all(|(_, a)| a == iptviewer_app::art::USER_AGENT), "every call says what the program is");
    assert_eq!(grabber.asked.lock().unwrap().len(), 1, "a frame only for the title no service had (the only one given a stream)");
}

/// The app: a movie with no poster gets Wikipedia's; another, a frame; version 2's TMDB key is
/// deleted at start; Settings has no TMDB row.
#[test]
fn missing_posters_through_the_app() {
    let server = Server::start();
    let web = FakePosters::start();
    web.page("en", "Glass Orchard (2026 film)", "2026 film");
    let grabber = FakeGrabber::default();
    let secrets = TestSecrets::default();
    secrets.put(OLD_TMDB_ENTRY, Login { server: String::new(), username: "tmdb".into(), password: TMDB_KEY.into() });
    let mut t = T::with(folder("keyless-app"), secrets, web.sources(), grabber.clone());
    assert!(t.secrets.get(OLD_TMDB_ENTRY).is_none(), "the TMDB key is deleted at start");
    t.sign_in(&server.address(), USER, PASS);
    t.until("Home", |t| t.app.screen() == "home" && !t.app.busy());
    assert!(poster_shows(&mut t, "Glass Orchard"), "Wikipedia's poster shows");
    assert!(std::fs::read_dir(t.pp().art()).unwrap().flatten().any(|e| e.path().extension().is_some_and(|x| x == "img")), "kept on disk");
    assert!(poster_shows(&mut t, "Silent Dunes"), "the frame shows");
    // Home asks for both posters at once and the newest goes first, so the frame may have
    // been taken before either detail page opened: check which streams were asked, not when.
    // (The addresses hold the password: never printed.)
    let asked = grabber.asked.lock().unwrap().clone();
    assert!(asked.iter().any(|u| u.contains("/movie/") && u.ends_with("/203.mp4")), "a frame of its own movie stream");
    assert!(!asked.iter().any(|u| u.contains("/202.")), "no frame for the title Wikipedia had");
    assert!(!web.requests().iter().any(|(p, _)| p.contains("S3cret") || p.contains(USER)), "the login never goes to the poster services");
    t.act("go:settings");
    let set: Vec<String> = t.vm().get_settings_rows().iter().map(|r| r.title.to_string()).collect();
    assert!(!set.iter().any(|r| r.contains("TMDB")), "{set:?}");
    assert_clean(&visible_texts(&t));
}

#[test]
fn nothing_found_is_not_looked_up_again() {
    let server = Server::start();
    let dir = folder("misses");
    let grabber = FakeGrabber::default();
    *grabber.fail.lock().unwrap() = true;
    let secrets = TestSecrets::default();
    let mut t = T::with(dir.clone(), secrets.clone(), T::no_sources(), grabber.clone());
    t.sign_in(&server.address(), USER, PASS);
    t.until("Home", |t| t.app.screen() == "home" && !t.app.busy());
    assert!(!poster_shows(&mut t, "Glass Orchard"));
    t.until("the miss is written", |t| std::fs::read_to_string(t.pp().art_misses()).is_ok_and(|m| m.lines().any(|l| l.starts_with("movie:"))));
    let login = secrets.provider("p1").unwrap();
    drop(t);
    // a second start, on its own thread (one headless platform per thread)
    std::thread::spawn(move || {
        let secrets = TestSecrets::default();
        secrets.put("IPTViewer/provider/p1", login);
        let grabber = FakeGrabber::default();
        let mut t = T::with(dir, secrets, T::no_sources(), grabber.clone());
        t.act("prov:p1");
        assert_eq!(t.app.screen(), "home");
        assert!(!poster_shows(&mut t, "Glass Orchard"));
        assert!(grabber.asked.lock().unwrap().iter().all(|u| !u.contains("/202.")), "Glass Orchard is not tried again");
    })
    .join()
    .unwrap();
}

#[test]
fn lookups_wait_while_something_plays() {
    use iptviewer_app::art::{Art, ArtJob, Found};
    use std::sync::{Arc, Mutex};
    let dir = folder("art-wait");
    let root = iptviewer_app::paths::Paths::at(dir).unwrap();
    let paths = root.provider("p1").unwrap();
    let grabber = FakeGrabber::default();
    let got: Arc<Mutex<Vec<bool>>> = Arc::default();
    let g2 = got.clone();
    let art = Art::new(T::no_sources(), Some(Arc::new(grabber.clone())), Arc::new(move |_, _, f| g2.lock().unwrap().push(matches!(f, Found::Pic(_)))));
    art.reset(Some(paths));
    art.set_playing(true);
    art.ask(ArtJob { slot: 0, key: "movie:made-up".into(), series: false, title: "Made Up".into(), year: Some(2026), stream: Some(Box::new(|| Some("http://127.0.0.1:9/movie/x/y/1.mp4".into()))) });
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(got.lock().unwrap().is_empty() && grabber.asked.lock().unwrap().is_empty(), "nothing while playing");
    art.set_playing(false);
    let end = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while got.lock().unwrap().is_empty() && std::time::Instant::now() < end {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(*got.lock().unwrap(), vec![true], "done once playing stops");
}

/// The real frame taker (a second libmpv, no window, no sound) on a test picture mpv makes
/// itself, so no stream or provider is involved.
#[test]
fn the_hidden_player_takes_a_frame() {
    use iptviewer_app::art::{Grabber, MpvGrabber};
    use std::sync::atomic::AtomicBool;
    let dir = folder("grab");
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("frame.jpg");
    let src = "av://lavfi:testsrc=duration=30:size=320x240:rate=25";
    MpvGrabber.grab(src, &out, &AtomicBool::new(false)).expect("a frame");
    let pic = image::open(&out).expect("a picture");
    assert_eq!((pic.width(), pic.height()), (320, 240));
    // told to stop (playback started): gives up at once
    let t0 = std::time::Instant::now();
    assert!(MpvGrabber.grab(src, &dir.join("no.jpg"), &AtomicBool::new(true)).is_err());
    assert!(t0.elapsed() < std::time::Duration::from_secs(3));
}
