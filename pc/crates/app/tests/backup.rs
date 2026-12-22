//! Settings › Export settings and Import settings (version 3), headless on made-up providers:
//! export writes one file (chosen in the save dialog, answered here by the test) with the
//! shared settings and each provider's lists by name, and nothing secret; import shows what a
//! file would add, adds it on the second press, and drops it on anything else.

mod common;

use common::*;
use iptviewer_core::{FavouriteKind, Library, WatchItem};
use slint::Model;

fn settings_rows(t: &T) -> Vec<(String, String)> {
    t.vm().get_settings_rows().iter().map(|r| (r.title.to_string(), r.side.to_string())).collect()
}

fn toast(t: &T) -> String {
    t.vm().get_toast().to_string()
}

#[test]
fn export_then_import() {
    let (s1, s2) = (Server::start(), Server::start());
    let file = folder("backup-file").join("my settings.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();

    // ---------------------------------------------------------- the first computer
    let mut t = T::new("backup-a", TestSecrets::default());
    t.sign_in_as("Home", &s1.address(), USER, PASS);
    t.until("Home of Home", |t| t.app.screen() == "home" && !t.app.busy());
    t.act("go:providers");
    t.act("provadd");
    t.sign_in_as("Holiday flat", &s2.address(), USER, PASS);
    t.until("Home of Holiday flat", |t| t.app.screen() == "home" && !t.app.busy());
    // on Holiday flat: a title in My list
    let m2 = t.movie_id("Silent Dunes");
    t.act(&format!("mylist:{m2}"));
    // back on Home: My list, a favourite channel, a setting
    t.act("go:providers");
    t.act("prov:p1");
    let m = t.movie_id("Glass Orchard");
    t.act(&format!("mylist:{m}"));
    let st = t.app.screens.with(|c| c.cat.stations[0].id.clone());
    t.act(&format!("fav:{st}"));
    t.act("go:settings");
    t.act("set:audio");
    let audio = t.app.screens.with(|c| c.lib.setting("audio"));
    // and a watch position on Holiday flat's library, written while it is not the open one
    {
        let lib = Library::open(&t.paths.provider_dir("p2").join("library.db")).unwrap();
        lib.save_position(&WatchItem::movie("made-up-key-7"), 300.0, 5400.0, 1_000, None).unwrap();
    }

    // cancelling the save dialog writes nothing
    t.act("export");
    t.idle(100);
    assert!(!file.exists());
    *t.files.save_to.borrow_mut() = Some(file.clone());
    t.act("export");
    t.until("the file", |t| toast(t).starts_with("Settings saved"));
    assert_eq!(toast(&t), "Settings saved to my settings.json");
    assert_eq!(t.files.suggested.borrow().last().map(String::as_str), Some("IPTViewer-settings.json"));
    let text = std::fs::read_to_string(&file).unwrap();
    for bad in [PASS, USER, "127.0.0.1", "http", "/live/", "/movie/", "/series/", "server", "password", "username"] {
        assert!(!text.contains(bad), "the file holds no login, address or stream link: {bad}");
    }
    let v: serde_json::Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["format"], "IPTViewer settings");
    assert_eq!(v["settings"]["audio"], audio.as_str());
    let names: Vec<&str> = v["providers"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, vec!["Home", "Holiday flat"]);
    let home = &v["providers"][0]["library"];
    assert_eq!(home["favourites"].as_array().unwrap().len(), 2, "My list and the channel");
    assert_eq!(v["providers"][1]["library"]["positions"].as_array().unwrap().len(), 1);
    assert_clean(&visible_texts(&t));
    drop(t);

    // ---------------------------------------------------------- another computer
    // (a new thread: the screens' headless platform is one per thread)
    let (a1, file2) = (s1.address(), file.clone());
    let (m_, st_, audio_) = (m.clone(), st.clone(), audio.clone());
    std::thread::spawn(move || {
        let mut t = T::new("backup-b", TestSecrets::default());
        t.sign_in_as("Home", &a1, USER, PASS);
        t.until("Home", |t| t.app.screen() == "home" && !t.app.busy());
        assert!(t.app.screens.with(|c| c.lib.my_list()).is_empty());
        t.act("go:settings");
        // Library, then into its panel, as OK on it does
        t.act("scat:library");
        t.act("scat:library");
        // not a settings file
        let junk = file2.with_file_name("junk.json");
        std::fs::write(&junk, "{\"hello\": 1}").unwrap();
        *t.files.open_from.borrow_mut() = Some(junk);
        t.act("import");
        t.until("the refusal", |t| toast(t) == "This is not an IPTViewer settings file.");
        // the real file: first press shows what it adds
        *t.files.open_from.borrow_mut() = Some(file2.clone());
        t.act("import");
        t.until("the summary", |t| settings_rows(t).iter().any(|r| r.1 == "Press again to import"));
        let rows = settings_rows(&t);
        // one line per provider, then the settings
        let at = rows.iter().position(|r| r.1 == "Press again to import").unwrap();
        let what: Vec<String> = rows[at + 1..].iter().take(3).map(|r| r.0.clone()).collect();
        assert_eq!(what, vec!["Home: 1 in My list, 1 favourite channel", "Holiday flat: no provider with this name here", "1 setting changed"]);
        let what = what.join(" · ");
        assert!(what.contains("Home: 1 in My list, 1 favourite channel"), "{what}");
        assert!(what.contains("Holiday flat: no provider with this name here"), "{what}");
        assert!(what.contains("1 setting changed"), "{what}");
        assert!(t.app.screens.with(|c| c.lib.my_list()).is_empty(), "nothing added yet");
        // anything else drops it
        t.act("go:home");
        t.act("go:settings");
        t.act("scat:library");
        t.act("scat:library");
        assert!(settings_rows(&t).iter().any(|r| r.0 == "Import settings" && r.1 == "From a file"));
        // the second press adds it
        t.act("import");
        t.until("the summary again", |t| settings_rows(t).iter().any(|r| r.1 == "Press again to import"));
        t.act("import");
        t.until("imported", |t| toast(t) == "Settings imported");
        assert_eq!(t.app.screens.with(|c| c.lib.my_list()), vec![m_.clone()]);
        assert_eq!(t.app.screens.with(|c| c.lib.setting("audio")), audio_);
        let key = t.app.screens.with(|c| c.cat.stations.iter().find(|s| s.id == st_).map(|s| s.name.clone()));
        assert!(key.is_some());
        let favs = Library::open(&t.paths.provider_dir("p1").join("library.db")).unwrap().favourites(FavouriteKind::Channel).unwrap();
        assert_eq!(favs.len(), 1, "the favourite channel");
        // the same file again adds nothing
        t.act("import");
        t.until("nothing new", |t| toast(t) == "Nothing new in this settings file.");
        assert_clean(&visible_texts(&t));
    })
    .join()
    .unwrap();
}
