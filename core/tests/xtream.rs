//! The Xtream client's parsing and addresses, on hand-written responses with made-up titles
//! (tests/fixtures) and, when present, on the saved lists in sample/. Never touches a server.

use std::path::{Path, PathBuf};

use iptviewer_core::xtream::*;
use iptviewer_core::{Catalog, Credentials};

fn fx(name: &str) -> String {
    std::fs::read_to_string(fixtures().join(name)).unwrap()
}
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

#[test]
fn account_check() {
    let a = parse_account(&fx("account.json")).unwrap();
    assert!(a.auth);
    assert_eq!(a.status, "Active");
    assert_eq!(a.expires, Some(1893456000));
    assert_eq!(a.max_connections, 2);
    assert_eq!(a.allowed_formats, ["m3u8", "ts"]);
    assert_eq!(a.server_time, Some(1765000000));
    // the echoed password is not kept anywhere in the result
    assert!(!format!("{a:?}").contains("not-a-real-password"));
    let r = parse_account(&fx("account_refused.json")).unwrap();
    assert!(!r.auth);
    assert!(!parse_account("[]").unwrap().auth);
    assert!(parse_account("<html>").is_err());
}

#[test]
fn lenient_lists() {
    let lists = ProviderLists::from_dir(&fixtures()).unwrap();
    // a category without an id is dropped; numeric ids become text
    assert_eq!(lists.live_categories.len(), 3);
    assert_eq!(lists.live_categories[1].id, "11");
    // stream ids as strings, floats; a stream without an id is dropped
    let ids: Vec<i64> = lists.live_streams.iter().map(|s| s.stream_id).collect();
    assert_eq!(ids, [101, 102, 103, 104]);
    assert_eq!(lists.live_streams[0].epg_channel_id, "");
    assert!(lists.live_streams[0].tv_archive);
    assert_eq!(lists.live_streams[1].num, 2);
    assert_eq!(lists.live_streams[1].category_id, "11", "falls back to category_ids");
    let v = &lists.vod_streams;
    assert_eq!(v[0].rating, 7.5);
    assert_eq!(v[0].extension, "mkv");
    assert_eq!(v[1].extension, "mp4", "null extension defaults to mp4");
    assert_eq!(v[1].added, 0);
    assert_eq!(lists.series[0].series_id, 301);
    assert_eq!(lists.series[0].plot, "");
    assert_eq!(lists.series[0].release_date, "2026-02-01");

    // the rules on the made-up lists
    let cat = Catalog::build(&lists);
    assert_eq!(cat.channels.len(), 2, "two versions of DEMO SPORT 1 merge; the empty name is skipped");
    let sport = &cat.channels[0];
    assert_eq!(sport.name, "DEMO SPORT 1");
    assert_eq!(sport.variants(), ["H265 FHD 4M", "MINI 512K"]);
    assert_eq!(sport.versions[1].stream_id, 102);
    assert_eq!(cat.channels[1].tags.country, ["Egypt"]);
    assert_eq!(cat.movies.len(), 3, "the two copies of The Made Up Film merge");
    let film = &cat.movies[0];
    assert_eq!(film.title, "The Made Up Film");
    assert_eq!(film.copies.len(), 2);
    assert_eq!(film.tags.year, ["2026"]);
    assert_eq!(film.tags.quality, ["HD", "SD"]);
    assert_eq!(film.tags.actor, ["Jane Doe"]);
    assert_eq!(cat.movies[1].title, "فيلم تجريبي");
    assert_eq!(cat.movies[2].title, "Another Pretend Movie");
    assert!(cat.movies[2].categories.is_empty(), "an unknown category reads as no category");
    assert_eq!(cat.series[0].title, "مسلسل تجريبي");
    assert_eq!(cat.series[0].tags.collection, ["Ramadan 2026"]);
    assert_eq!(cat.series[1].tags.audio, ["Dubbed"]);
    // the provider's dates: `added` for movies, `last_modified` for series (0 when missing)
    assert!(cat.movies.iter().any(|m| m.added == 1765000000), "a movie keeps its added date");
    assert!(cat.series.iter().any(|s| s.added == 1765000000), "a series keeps its last_modified date");
}

#[test]
fn series_info_both_shapes() {
    let s = parse_series_info(&fx("series_info.json")).unwrap();
    assert_eq!(s.name, "Pretend Saga");
    assert_eq!(s.seasons.iter().map(|x| x.season_number).collect::<Vec<_>>(), [1, 2]);
    let eps: Vec<(i64, i64, &str)> = s.episodes.iter().map(|e| (e.season, e.episode_num, e.id.as_str())).collect();
    assert_eq!(eps, [(1, 1, "9001"), (1, 2, "9002"), (2, 1, "9003")]);
    assert_eq!(s.episodes[1].duration_secs, Some(2650));
    assert_eq!(s.episodes[2].duration_secs, Some(2700));
    assert_eq!(s.episodes[0].extension, "mp4");
    assert_eq!(s.next_episode(1, 2).map(|e| e.id.as_str()), Some("9003"));
    assert_eq!(s.next_episode(2, 1), None);
    let a = parse_series_info(&fx("series_info_array.json")).unwrap();
    assert_eq!(a.episodes.iter().map(|e| (e.season, e.id.as_str())).collect::<Vec<_>>(), [(1, "9101"), (2, "9102")]);
}

#[test]
fn addresses_and_password_privacy() {
    let c = Credentials::new("demo.example.test:8080/", "demo user", "p@ss/word");
    assert_eq!(c.server(), "http://demo.example.test:8080");
    assert!(!format!("{c:?}").contains("p@ss"));
    let client = Client::new(c.clone());
    assert!(!format!("{client:?}").contains("p@ss"));
    assert_eq!(client.api_url(Some("get_series_info"), &[("series_id", "302")]), "http://demo.example.test:8080/player_api.php?username=demo%20user&password=p%40ss%2Fword&action=get_series_info&series_id=302");
    assert_eq!(client.live_url(101, "ts"), "http://demo.example.test:8080/live/demo%20user/p%40ss%2Fword/101.ts");
    assert_eq!(client.movie_url(201, ".mkv"), "http://demo.example.test:8080/movie/demo%20user/p%40ss%2Fword/201.mkv");
    assert_eq!(client.episode_url("9001", ""), "http://demo.example.test:8080/series/demo%20user/p%40ss%2Fword/9001.mp4");
    assert_eq!(c.mask("GET .../p%40ss%2Fword/1.ts failed for p@ss/word"), "GET .../***/1.ts failed for ***");
    let https = Credentials::new("https://demo.example.test", "u", "p");
    assert_eq!(https.server(), "https://demo.example.test");
}

#[test]
fn network_error_hides_password() {
    // a closed local port: fails at once, no server involved
    let client = Client::new(Credentials::new("http://127.0.0.1:9", "demo", "secret-word"));
    let err = client.account().unwrap_err().to_string();
    assert!(!err.contains("secret-word"), "{err}");
}

#[test]
fn sample_lists_parse() {
    let sample = Path::new(env!("CARGO_MANIFEST_DIR")).join("../sample");
    if !sample.join("get_vod_streams.json").exists() {
        println!("SKIPPED: sample/ not present");
        return;
    }
    let l = ProviderLists::from_dir(&sample).unwrap();
    println!(
        "sample: live categories {} live {} | movie categories {} movies {} | series categories {} series {}",
        l.live_categories.len(), l.live_streams.len(), l.vod_categories.len(), l.vod_streams.len(), l.series_categories.len(), l.series.len()
    );
    assert_eq!((l.live_streams.len(), l.vod_streams.len(), l.series.len()), (1642, 20448, 8237));
}
