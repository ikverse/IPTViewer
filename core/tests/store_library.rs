//! The SQLite catalogue (full replace, last_synced, load) and the library rules (positions,
//! continue watching, skip marks, favourites).

use std::path::Path;
use std::time::Instant;

use iptviewer_core::library::{skip_offer, FavouriteKind as K, Marks, NextEpisode, SkipOffer, WatchItem};
use iptviewer_core::{Catalog, CatalogueStore, Library, ProviderLists, SearchIndex};

fn fixtures() -> ProviderLists {
    ProviderLists::from_dir(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")).unwrap()
}

#[test]
fn catalogue_round_trip_and_full_replace() {
    let mut store = CatalogueStore::open_in_memory().unwrap();
    assert_eq!(store.last_synced().unwrap(), None);
    assert!(store.load().unwrap().is_none());
    let lists = fixtures();
    let built = store.replace_all(&lists, 1000).unwrap();
    assert_eq!(store.last_synced().unwrap(), Some(1000));
    let loaded = store.load().unwrap().unwrap();
    assert_eq!(loaded, built);
    assert_eq!(store.load_lists().unwrap(), lists);
    // a second sync replaces everything
    let mut smaller = lists.clone();
    smaller.vod_streams.truncate(1);
    store.replace_all(&smaller, 2000).unwrap();
    let again = store.load().unwrap().unwrap();
    assert_eq!(again.movies.len(), 1);
    assert_eq!(again.last_synced, Some(2000));
    assert_eq!(again, Catalog { last_synced: Some(2000), ..Catalog::build(&smaller) });
}

#[test]
fn catalogue_on_sample_lists() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample");
    if !sample.join("get_vod_streams.json").exists() {
        println!("SKIPPED: sample/ not present");
        return;
    }
    let lists = ProviderLists::from_dir(&sample).unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let db = dir.join("catalogue-test.db");
    for ext in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{ext}", db.display()));
    }
    let mut store = CatalogueStore::open(&db).unwrap();
    let t = Instant::now();
    let built = store.replace_all(&lists, 1).unwrap();
    let sync_ms = t.elapsed().as_millis();
    drop(store);
    let store = CatalogueStore::open(&db).unwrap();
    let t = Instant::now();
    let loaded = store.load().unwrap().unwrap();
    let load_ms = t.elapsed().as_millis();
    let t = Instant::now();
    let _index = SearchIndex::new(&loaded);
    let index_ms = t.elapsed().as_millis();
    assert_eq!(loaded, built);
    let size = std::fs::metadata(&db).unwrap().len();
    println!(
        "sample catalogue: channels {} movies {} series {} | replace_all {sync_ms} ms, load {load_ms} ms, search index {index_ms} ms, file {} KB",
        loaded.channels.len(), loaded.movies.len(), loaded.series.len(), size / 1024
    );
}

#[test]
fn positions_and_resume() {
    let lib = Library::open_in_memory().unwrap();
    let m = WatchItem::movie("madeupfilm");
    assert_eq!(lib.start_position(&m).unwrap(), 0.0);
    lib.save_position(&m, 600.7, 6000.0, 10, None).unwrap();
    assert_eq!(lib.position(&m).unwrap().unwrap().pos, 600.0, "saved in whole seconds");
    assert_eq!(lib.start_position(&m).unwrap(), 595.0, "resume 5 s earlier");
    assert_eq!(lib.percent(&m).unwrap(), 10);
    lib.save_position(&m, 3.0, 6000.0, 11, None).unwrap();
    assert_eq!(lib.start_position(&m).unwrap(), 0.0, "never before the start");
    lib.save_position(&m, 5700.0, 6000.0, 12, None).unwrap();
    assert_eq!(lib.start_position(&m).unwrap(), 0.0, "finished at 95%: starts again");
    lib.save_position(&m, 5699.0, 6000.0, 13, None).unwrap();
    assert_eq!(lib.start_position(&m).unwrap(), 5694.0);
}

#[test]
fn continue_watching_order_and_next_episode() {
    let lib = Library::open_in_memory().unwrap();
    lib.save_position(&WatchItem::movie("a"), 100.0, 1000.0, 1, None).unwrap();
    lib.save_position(&WatchItem::movie("b"), 990.0, 1000.0, 5, None).unwrap(); // finished
    lib.save_position(&WatchItem::episode("s1", 1, 1), 2500.0, 2500.0, 2, None).unwrap();
    lib.save_position(&WatchItem::episode("s1", 1, 2), 300.0, 2500.0, 3, Some(NextEpisode { season: 1, episode: 3 })).unwrap();
    // s2: last episode finished, next known
    lib.save_position(&WatchItem::episode("s2", 1, 4), 2450.0, 2500.0, 4, Some(NextEpisode { season: 2, episode: 1 })).unwrap();
    // s3: finished with no next episode: drops out
    lib.save_position(&WatchItem::episode("s3", 1, 9), 2500.0, 2500.0, 6, None).unwrap();
    let list = lib.continue_watching().unwrap();
    let got: Vec<(WatchItem, bool)> = list.iter().map(|e| (e.item.clone(), e.up_next)).collect();
    assert_eq!(
        got,
        [
            (WatchItem::episode("s2", 2, 1), true),
            (WatchItem::episode("s1", 1, 2), false),
            (WatchItem::movie("a"), false),
        ]
    );
    assert_eq!(list[1].percent, 12);
    assert_eq!(list[1].start, 295.0);
    assert_eq!(list[1].left, 2200.0);
    assert_eq!(lib.last_episode("s1").unwrap(), Some((1, 2)));
    let ctx = lib.search_context().unwrap();
    assert!(ctx.started_movies.contains("a") && ctx.started_series.contains("s2"));
    // the whole history, most recent first, finished ones included
    let h: Vec<(WatchItem, bool)> = lib.history().unwrap().into_iter().map(|(i, p)| (i, p.finished())).collect();
    assert_eq!(h[0], (WatchItem::episode("s3", 1, 9), true));
    assert_eq!(h[1], (WatchItem::movie("b"), true));
    assert_eq!(h.len(), 6);
    // a series key holding ':' reads back whole
    lib.save_position(&WatchItem::episode("a:b", 2, 3), 1.0, 10.0, 9, None).unwrap();
    assert_eq!(lib.history().unwrap()[0].0, WatchItem::episode("a:b", 2, 3));
}

#[test]
fn skip_marks() {
    let lib = Library::open_in_memory().unwrap();
    assert_eq!(lib.marks(K::Series, "s1").unwrap(), Marks::default());
    assert!(lib.set_intro(K::Series, "s1", 90.0, 60.0).is_err(), "the end must be after the start");
    lib.set_intro(K::Series, "s1", 60.0, 90.0).unwrap();
    lib.set_outro(K::Series, "s1", 2400.0, 2520.0).unwrap();
    let m = lib.marks(K::Series, "s1").unwrap();
    assert_eq!(m, Marks { intro: Some((60.0, 90.0)), outro: Some(120.0) });
    // the outro is measured back from the end, so it fits episodes of other lengths
    assert_eq!(skip_offer(&m, 59.0, 2600.0, false), None);
    assert_eq!(skip_offer(&m, 60.0, 2600.0, false), Some(SkipOffer::Intro { to: 90.0 }));
    assert_eq!(skip_offer(&m, 2480.0, 2600.0, false), Some(SkipOffer::Outro { last: false }));
    assert_eq!(skip_offer(&m, 2480.0, 2600.0, false).unwrap().label(), "Next episode");
    assert_eq!(skip_offer(&m, 2480.0, 2600.0, true).unwrap().label(), "Skip credits");
    assert_eq!(skip_offer(&m, 2479.0, 2600.0, false), None);
    // marking the intro again keeps the outro
    lib.set_intro(K::Series, "s1", 10.0, 40.0).unwrap();
    assert_eq!(lib.marks(K::Series, "s1").unwrap().outro, Some(120.0));
    lib.clear_marks(K::Series, "s1").unwrap();
    assert_eq!(lib.marks(K::Series, "s1").unwrap(), Marks::default());
}

#[test]
fn favourites() {
    let lib = Library::open_in_memory().unwrap();
    lib.set_favourite(K::Channel, "demosport1", true, 2).unwrap();
    lib.set_favourite(K::Channel, "niledemo", true, 1).unwrap();
    lib.set_favourite(K::Channel, "niledemo", true, 9).unwrap();
    lib.set_favourite(K::Movie, "madeupfilm", true, 3).unwrap();
    assert_eq!(lib.favourites(K::Channel).unwrap(), ["niledemo", "demosport1"]);
    assert!(lib.is_favourite(K::Movie, "madeupfilm").unwrap());
    lib.set_favourite(K::Movie, "madeupfilm", false, 4).unwrap();
    assert!(!lib.is_favourite(K::Movie, "madeupfilm").unwrap());
    assert!(lib.search_context().unwrap().favourite_channels.contains("niledemo"));
}

/// Settings › Export and Import (version 3): everything about the viewer goes out and comes
/// back; a merge adds favourites, keeps the newer position, and gives marks only to titles
/// that have none; the preview changes nothing.
#[test]
fn export_and_merge() {
    let a = Library::open_in_memory().unwrap();
    let m1 = WatchItem::movie("m1");
    let e = WatchItem::episode("s1", 1, 2);
    a.save_position(&m1, 600.0, 5400.0, 2000, None).unwrap();
    a.save_position(&e, 100.0, 2400.0, 2000, Some(NextEpisode { season: 1, episode: 3 })).unwrap();
    a.set_favourite(K::Movie, "m1", true, 10).unwrap();
    a.set_favourite(K::Series, "s1", true, 11).unwrap();
    a.set_favourite(K::Channel, "c7", true, 12).unwrap();
    a.set_intro(K::Series, "s1", 5.0, 65.0).unwrap();
    a.set_setting("autoplay", "Off").unwrap();
    let data = a.export_data().unwrap();
    assert_eq!((data.positions.len(), data.last_episodes.len(), data.marks.len(), data.favourites.len()), (2, 1, 1, 3));
    assert_eq!(a.settings_all().unwrap(), vec![("autoplay".to_string(), "Off".to_string())]);
    // it survives JSON
    let back: iptviewer_core::LibraryData = serde_json::from_str(&serde_json::to_string(&data).unwrap()).unwrap();
    assert_eq!(back, data);

    // another library: an older position for m1, a newer one for the episode, its own marks
    let b = Library::open_in_memory().unwrap();
    b.save_position(&m1, 30.0, 5400.0, 1000, None).unwrap();
    b.save_position(&e, 900.0, 2400.0, 3000, None).unwrap();
    b.set_intro(K::Series, "s1", 1.0, 2.0).unwrap();
    b.set_favourite(K::Movie, "m1", true, 5).unwrap();
    let want = iptviewer_core::MergeCount { my_list: 1, channels: 1, positions: 1, marks: 0 };
    assert_eq!(b.merge_preview(&back).unwrap(), want);
    assert_eq!(b.position(&m1).unwrap().unwrap().pos, 30.0, "the preview changed nothing");
    assert_eq!(b.merge_data(&back).unwrap(), want);
    assert_eq!(b.position(&m1).unwrap().unwrap().pos, 600.0, "the newer position wins");
    assert_eq!(b.position(&e).unwrap().unwrap().pos, 900.0, "an older one does not replace a newer");
    assert_eq!(b.marks(K::Series, "s1").unwrap(), Marks { intro: Some((1.0, 2.0)), outro: None }, "own marks kept");
    assert!(b.is_favourite(K::Series, "s1").unwrap() && b.is_favourite(K::Channel, "c7").unwrap());
    // merging again adds nothing
    assert!(b.merge_data(&back).unwrap().is_empty());
}
