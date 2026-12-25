//! Missing years, countries, languages and genres on PC, looked up on made-up servers: they
//! are saved as they arrive, nothing is asked while a video plays, and the titles have them
//! the next time the app opens, with the watch state kept.

mod common;
use common::*;

fn tags(t: &T, title: &str, facet: &str) -> Vec<String> {
    t.app.screens.with(|c| c.cat.movies.iter().chain(&c.cat.series).find(|m| m.title == title).expect("title").t.get(facet).to_vec())
}

fn saved(t: &T) -> String {
    std::fs::read_to_string(t.pp().details()).unwrap_or_default()
}

#[test]
fn details_fill_in_at_the_next_start() {
    let server = Server::start();
    let wiki = FakeDetails::start();
    wiki.state.lock().unwrap().busy = 1;
    let dir = folder("details");
    let mut t = T::at(dir.clone(), TestSecrets::default());
    t.app.set_details(wiki.details());
    t.sign_in(&server.address(), USER, PASS);
    t.until("Home after the first sync", |t| t.app.screen() == "home");
    t.until("the first question", |_| wiki.asked() == 1);

    // refused: asked again a while later, but not while a video plays
    let id = t.movie_id("Paper Lantern");
    t.act(&format!("play:{id}"));
    t.until("playing", |t| !t.video.loads().is_empty());
    t.idle(900);
    assert_eq!((wiki.asked(), wiki.ratings()), (1, 0), "nothing is asked while a video plays");
    t.act("back");
    t.until("the ratings after it", |t| wiki.ratings() == 1 && saved(t).contains("\"r\":"));
    assert_eq!(wiki.asked(), 2, "one question for all the titles");
    let q = wiki.state.lock().unwrap().asked[1].clone();
    assert!(q.contains("Paper Lantern") && q.contains("Quiet Harbour"), "{q}");
    assert!(!q.contains(USER) && !q.contains(PASS) && !q.contains("127.0.0.1"), "only names are sent");
    // the open screens did not change
    assert!(tags(&t, "Paper Lantern", "Country").is_empty());
    t.act(&format!("mylist:{id}"));
    let listed = t.app.screens.with(|c| c.lib.my_list());
    assert_eq!(listed.len(), 1);
    assert_clean(&visible_texts(&t));

    let login = t.secrets.provider("p1").unwrap();
    drop(t);
    // the next start, on its own thread: one headless platform per thread
    let state = wiki.state.clone();
    std::thread::spawn(move || {
        let secrets = TestSecrets::default();
        secrets.put("IPTViewer/provider/p1", login);
        let mut t = T::at(dir, secrets);
        t.app.set_details(wiki.details());
        t.act("prov:p1");
        t.until("Home", |t| t.app.screen() == "home");
        let one = |title: &str, facet: &str| tags(&t, title, facet).join(", ");
        assert_eq!((one("Paper Lantern", "Country"), one("Paper Lantern", "Language"), one("Paper Lantern", "Genre")), ("Japan".into(), "Japanese".into(), "Drama".into()));
        assert_eq!((one("Silent Dunes", "Country"), one("Silent Dunes", "Year")), ("France".into(), "1994".into()), "the far better known of two");
        assert_eq!((one("Quiet Harbour", "Country"), one("Quiet Harbour", "Year")), ("Spain".into(), "2019".into()));
        assert!(tags(&t, "Glass Orchard", "Country").is_empty(), "not found: left as it was");
        let badge = |title: &str| t.app.screens.with(|c| c.cat.movies.iter().chain(&c.cat.series).find(|m| m.title == title).expect("title").imdb.map(|r| (r.label(), r.votes_label())));
        assert_eq!((badge("Silent Dunes"), badge("Glass Orchard")), (Some(("8.2".into(), "50K".into())), None), "the tiles' IMDb badge");
        assert_eq!(t.app.screens.with(|c| c.lib.my_list()), listed, "My list is kept");
        // still there after the refresh the opening starts, and nothing is asked twice
        t.until("the refresh", |t| t.app.providers()[0].last_synced.is_some() && server.state.lock().unwrap().requests.iter().filter(|r| r.ends_with("get_series")).count() >= 2);
        t.idle(500);
        assert_eq!(tags(&t, "Paper Lantern", "Country"), ["Japan"]);
        let g = state.lock().unwrap();
        assert_eq!((g.asked.len(), g.ratings), (2, 1), "nothing is asked twice");
    })
    .join()
    .unwrap();
}
