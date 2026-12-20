//! Checks the Rust search against `shared/search-cases.json` on the lists in `sample/`.
//! Skipped (passes with a note) when `sample/` is absent.

use std::path::Path;

use iptviewer_core::{Catalog, ProviderLists, SearchContext, SearchIndex};
use serde_json::Value;

#[test]
fn shared_search_cases() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let cases: Value = serde_json::from_str(&std::fs::read_to_string(root.join("shared/search-cases.json")).unwrap()).unwrap();
    let sample = root.join("sample");
    if !sample.join("get_vod_streams.json").exists() {
        println!("SKIPPED: sample/ not present ({} cases not run)", cases["cases"].as_array().unwrap().len());
        return;
    }
    let cat = Catalog::build(&ProviderLists::from_dir(&sample).unwrap());
    let index = SearchIndex::new(&cat);
    let ctx = SearchContext {
        favourite_channels: cases["favouriteChannelKeys"].as_array().unwrap().iter().map(|v| v.as_str().unwrap().to_string()).collect(),
        ..Default::default()
    };
    let mut failed = Vec::new();
    for c in cases["cases"].as_array().unwrap() {
        let q = c["query"].as_str().unwrap();
        let r = index.search(&cat, q, &ctx);
        let groups = [("channels", r.channels.len()), ("movies", r.movies.len()), ("series", r.series.len())];
        let top = groups.iter().find(|g| g.1 > 0).map(|g| g.0);
        let non_empty: Vec<&str> = groups.iter().filter(|g| g.1 > 0).map(|g| g.0).collect();
        let top_name = match top {
            Some("channels") => Some(cat.channels[r.channels[0]].name.clone()),
            Some("movies") => Some(cat.movies[r.movies[0]].title.clone()),
            Some("series") => Some(cat.series[r.series[0]].title.clone()),
            _ => None,
        };
        let mut ok = serde_json::to_value(&r.tags).unwrap() == c["tags"]
            && c["kind"].as_str() == r.kind.as_deref()
            && c["topGroup"].as_str() == top
            && serde_json::to_value(&non_empty).unwrap() == c["nonEmpty"];
        if let Some(n) = c.get("topName").and_then(Value::as_str) {
            ok &= top_name.as_deref() == Some(n);
        }
        println!("{} {q:?}: tags {:?} kind {:?} top {:?} groups {:?}", if ok { "ok  " } else { "FAIL" }, r.tags, r.kind, top, non_empty);
        if !ok {
            failed.push(q.to_string());
        }
    }
    assert!(failed.is_empty(), "failed cases: {failed:?}");
}
