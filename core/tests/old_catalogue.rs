//! A catalogue stored before titles kept the provider's rating, cast and plot (and before
//! copies kept their year and the catalogue its learned habits) still opens and loads.
#![cfg(feature = "storage")]

use iptviewer_core::CatalogueStore;
use rusqlite::Connection;

#[test]
fn old_catalogue_loads() {
    let path = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("old-catalogue.db");
    let _ = std::fs::remove_file(&path);
    {
        // the batch 1 tables that changed, with a made-up title
        let c = Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE meta(key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE titles(kind TEXT NOT NULL, idx INTEGER NOT NULL, key TEXT NOT NULL, title TEXT NOT NULL, poster TEXT NOT NULL, color TEXT NOT NULL, categories TEXT NOT NULL, raws TEXT NOT NULL, PRIMARY KEY(kind, idx));
             CREATE TABLE title_copies(kind TEXT NOT NULL, title_idx INTEGER NOT NULL, pos INTEGER NOT NULL, stream_id INTEGER NOT NULL, raw TEXT NOT NULL, category TEXT NOT NULL, extension TEXT NOT NULL, quality TEXT NOT NULL, PRIMARY KEY(kind, title_idx, pos));
             INSERT INTO meta VALUES('last_synced', '1700000000');
             INSERT INTO titles VALUES('movie', 0, 'madeupfilm', 'Made Up Film', '', '#28303E', '[\"MADE UP MOVIES\"]', '[\"Made Up Film HD\"]');
             INSERT INTO title_copies VALUES('movie', 0, 0, 42, 'Made Up Film HD', 'MADE UP MOVIES', 'mkv', '[\"HD\"]');",
        )
        .unwrap();
    }
    let store = CatalogueStore::open(&path).unwrap();
    let cat = store.load().unwrap().expect("a stored catalogue");
    assert_eq!(cat.movies.len(), 1);
    let t = &cat.movies[0];
    assert_eq!((t.key.as_str(), t.title.as_str()), ("madeupfilm", "Made Up Film"));
    assert_eq!((t.rating, t.cast.as_str(), t.plot.as_str()), (None, "", ""));
    assert_eq!(t.added, 0, "no date until the next sync");
    assert_eq!(t.copies[0].stream_id, 42);
    assert_eq!(t.copies[0].year, "");
    assert!(cat.habits.codes.is_empty());
}
