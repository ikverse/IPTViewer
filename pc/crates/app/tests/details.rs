//! Missing years, countries, languages and genres, and IMDb's ratings on PC, from a made-up
//! title database: nothing is asked or downloaded while a video plays, only a title newer than
//! the database is asked about, the open screen gets its badges in place, and a second provider
//! or start asks nothing.

mod common;
use common::*;
use slint::Model;

fn tags(t: &T, title: &str, facet: &str) -> String {
    t.app.screens.with(|c| c.cat.movies.iter().chain(&c.cat.series).find(|m| m.title == title).expect("title").t.get(facet).join(", "))
}

fn badge(t: &T, title: &str) -> Option<(String, String)> {
    t.app.screens.with(|c| c.cat.movies.iter().chain(&c.cat.series).find(|m| m.title == title).expect("title").imdb.map(|r| (r.label(), r.votes_label())))
}

fn kept(t: &T) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(t.pp().details()).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

/// The badges on the open list's tiles.
fn drawn(t: &T) -> Vec<String> {
    let rows = t.vm().get_lib_rows();
    rows.iter().flat_map(|r| r.items.iter().collect::<Vec<_>>()).map(|p| p.imdb.to_string()).filter(|b| !b.is_empty()).collect()
}

#[test]
fn details_and_ratings_come_while_the_app_is_open() {
    let server = Server::start();
    server.set(|p| p.new_movie = true);
    let files = FakeDetails::start();
    let dir = folder("details");
    // what an earlier version downloaded goes
    std::fs::create_dir_all(dir.join("details")).unwrap();
    std::fs::write(dir.join("details").join("wikidata-00000000.gz"), "old").unwrap();
    let mut t = T::at(dir.clone(), TestSecrets::default());
    t.sign_in(&server.address(), USER, PASS);
    t.until("Home after the first sync", |t| t.app.screen() == "home");

    // nothing is asked or downloaded while a video plays
    let id = t.movie_id("Paper Lantern");
    t.act(&format!("play:{id}"));
    t.until("playing", |t| !t.video.loads().is_empty());
    files.state.lock().unwrap().hold = true;
    t.app.set_details(files.places());
    t.idle(1000);
    assert!(files.state.lock().unwrap().asked.is_empty(), "nothing is asked while a video plays");
    t.act("back");
    t.act("go:movies");
    files.state.lock().unwrap().hold = false;

    // the open list: the badges are drawn, and nothing moves or is filtered anew
    let focus = t.app.screens.with(|c| c.focused.clone());
    t.until("the badges", |t| !drawn(t).is_empty());
    assert_eq!(t.app.screen(), "movies");
    assert_eq!(t.app.screens.with(|c| c.focused.clone()), focus, "the focus stays");
    assert!(tags(&t, "Silent Dunes", "Country").is_empty(), "the rest waits until the list is left");
    t.act(&format!("mylist:{id}"));
    let listed = t.app.screens.with(|c| c.lib.my_list());
    assert_eq!(listed.len(), 1);
    // or until a filter is opened: it has the new values
    t.act("fopen:movies:Genre");
    let values: Vec<String> = t.vm().get_lib_values().iter().map(|v| v.label.to_string()).collect();
    assert!(["Drama", "Comedy"].iter().all(|g| values.iter().any(|v| v == g)), "{values:?}");
    t.act("fset:Comedy");
    assert_eq!(t.vm().get_lib_small(), "2 of 4");
    let mut d = drawn(&t);
    d.sort();
    assert_eq!(d, ["7.1", "8.2"]);
    t.act("go:home");
    let check = |t: &T| {
        assert_eq!((tags(t, "Paper Lantern", "Country"), tags(t, "Paper Lantern", "Language"), tags(t, "Paper Lantern", "Genre")), ("Japan".into(), "Japanese".into(), "Drama".into()));
        assert_eq!((tags(t, "Silent Dunes", "Country"), tags(t, "Silent Dunes", "Year")), ("France".into(), "1994".into()), "the far better known of two");
        assert_eq!((tags(t, "Quiet Harbour", "Country"), tags(t, "Quiet Harbour", "Year")), ("Spain".into(), "2019".into()));
        assert!(tags(t, "Glass Orchard", "Country").is_empty(), "not found: left as it was");
        assert_eq!((tags(t, "Brand New Day", "Country"), tags(t, "Brand New Day", "Year")), ("Egypt".into(), "2026".into()), "the new film, not the old one of its name");
        assert_eq!((badge(t, "Silent Dunes"), badge(t, "Glass Orchard")), (Some(("8.2".into(), "50K".into())), None));
    };
    check(&t);
    // Settings says so
    t.act("go:settings");
    t.act("scat:about");
    let rows: Vec<(String, String)> = t.vm().get_settings_rows().iter().map(|r| (r.title.to_string(), r.side.to_string())).collect();
    let has = |a: &str, b: &str| rows.iter().any(|r| r.0 == a && r.1 == b);
    assert!(has("Movie and series details", "4 of 5 titles") && has("IMDb ratings", "3 of 5 titles"), "{rows:?}");
    assert_clean(&visible_texts(&t));
    // one folder for the device; the provider's own keeps none of it
    assert_eq!(t.pp().details(), dir.join("details"));
    let k = kept(&t);
    assert_eq!(k, ["ratings.gz", "store.json"]);
    {
        let g = files.state.lock().unwrap();
        assert_eq!(g.asked, ["sparql", "ratings.tsv.gz"]);
        assert!(g.questions[0].contains("\"Brand New Day\"@en"));
        assert!(["Paper Lantern", "Silent Dunes", "Glass Orchard", "Quiet Harbour", USER].iter().all(|n| !g.questions[0].contains(n)), "nothing else is asked about");
    }

    let login = t.secrets.provider("p1").unwrap();
    drop(t);
    // the next start, on its own thread: one headless platform per thread
    let asked = files.state.lock().unwrap().asked.len();
    std::thread::spawn(move || {
        let secrets = TestSecrets::default();
        secrets.put("IPTViewer/provider/p1", login);
        let mut t = T::at(dir, secrets);
        t.app.set_details(files.places());
        t.act("prov:p1");
        t.until("Home", |t| t.app.screen() == "home");
        check(&t);
        assert_eq!(t.app.screens.with(|c| c.lib.my_list()), listed, "My list is kept");
        // still there after the refresh the opening starts, and nothing is downloaded again
        t.until("the refresh", |t| t.app.providers()[0].last_synced.is_some() && server.state.lock().unwrap().requests.iter().filter(|r| r.ends_with("get_series")).count() >= 2);
        t.idle(500);
        check(&t);
        assert_eq!(files.state.lock().unwrap().asked.len(), asked);
    })
    .join()
    .unwrap();
}
