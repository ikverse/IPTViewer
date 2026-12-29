//! What a refresh changed: the catalogue's fingerprint, and where the open ids went. The lists
//! are the made-up recorded answers in core/tests/fixtures.

use iptviewer_core_brain::Brain;
use serde_json::{json, Value};

const NOW: i64 = 1_797_620_400_000;
const LISTS: [&str; 6] = ["get_live_categories", "get_live_streams", "get_vod_categories", "get_vod_streams", "get_series_categories", "get_series"];

fn call(b: &mut Brain, m: &str, a: Value) -> Value {
    let r: Value = serde_json::from_str(&b.call_at(m, &a.to_string(), NOW)).unwrap();
    assert!(r.get("err").is_none(), "{m}: {r}");
    r["ok"].clone()
}

fn fixture(name: &str) -> Value {
    let p = format!("{}/../core/tests/fixtures/{name}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// Reads the six lists, `edit`ed, and builds.
fn sync(b: &mut Brain, now: i64, edit: impl Fn(&str, &mut Vec<Value>)) -> Value {
    for l in LISTS {
        let mut v = fixture(l);
        edit(l, v.as_array_mut().unwrap());
        b.read_list(l, &v.to_string());
    }
    call(b, "buildCatalogue", json!([now]))
}

fn same(_: &str, _: &mut Vec<Value>) {}

/// A movie, a series and a channel nobody had, first in their lists.
fn front(list: &str, v: &mut Vec<Value>) {
    let (name, id) = match list {
        "get_live_streams" => ("BRAND NEW CHANNEL HD", "stream_id"),
        "get_vod_streams" => ("Early Bird (2026)", "stream_id"),
        "get_series" => ("Morning Tide", "series_id"),
        _ => return,
    };
    let mut x = v[0].clone();
    x["name"] = json!(name);
    x[id] = json!(990_001);
    v.insert(0, x);
}

fn titles(b: &mut Brain, list: &str) -> Vec<(String, String)> {
    let p = call(b, "titles", json!([list, {}, 0, 500]));
    p["items"].as_array().unwrap().iter().map(|t| (t["id"].as_str().unwrap().into(), t["title"].as_str().unwrap().into())).collect()
}

#[test]
fn the_same_lists_change_nothing() {
    let mut b = Brain::new();
    assert_eq!(sync(&mut b, 100, same)["changed"], json!(true), "the first catalogue is new");
    let again = sync(&mut b, 200, same);
    assert_eq!((&again["changed"], &again["lastSynced"]), (&json!(false), &json!(200)));
    assert_eq!(call(&mut b, "movedIds", json!([["m0", "st1"]])), json!(["m0", "st1"]));

    // after a restart the saved fingerprint tells
    let bytes = b.save_catalogue();
    let mut c = Brain::new();
    c.load_catalogue(bytes.clone());
    assert_eq!(sync(&mut c, 300, same)["changed"], json!(false));
    assert_eq!(sync(&mut c, 400, front)["changed"], json!(true));

    // saved by an older version: opens, and its first refresh counts as a change
    let mut old: Value = serde_json::from_slice(&bytes).unwrap();
    assert!(old.as_object_mut().unwrap().remove("print").is_some());
    let mut d = Brain::new();
    let r: Value = serde_json::from_str(&d.load_catalogue(old.to_string().into_bytes())).unwrap();
    assert_eq!(r["ok"]["lastSynced"], json!(200));
    assert_eq!(sync(&mut d, 500, same)["changed"], json!(true));
    assert_eq!(sync(&mut d, 600, same)["changed"], json!(false));
}

#[test]
fn ids_follow_their_titles() {
    let mut b = Brain::new();
    sync(&mut b, 100, same);
    for list in ["movies", "series"] {
        let before = titles(&mut b, list);
        assert_eq!(sync(&mut b, 200, front)["changed"], json!(true));
        let ids: Vec<&String> = before.iter().map(|t| &t.0).collect();
        let now = call(&mut b, "movedIds", json!([ids]));
        let after = titles(&mut b, list);
        for (i, (old, title)) in before.iter().enumerate() {
            let new = now[i].as_str().unwrap();
            assert_ne!(new, old, "{title} moved");
            assert_eq!(&after.iter().find(|t| t.0 == new).unwrap().1, title);
        }
        let first = before[0].0.clone();
        if list == "series" {
            let ep = call(&mut b, "movedIds", json!([[format!("{first}:2:5")]]));
            assert_eq!(ep[0], json!(format!("{}:2:5", now[0].as_str().unwrap())), "an episode keeps its numbers");
        }
        // the added ones go again
        let added = after.iter().find(|t| t.1.starts_with("Early Bird") || t.1 == "Morning Tide").unwrap().0.clone();
        sync(&mut b, 300, same);
        assert_eq!(call(&mut b, "movedIds", json!([[added, "x9", now[0].as_str().unwrap()]])), json!([null, null, first]));
    }
    let ch = call(&mut b, "channels", json!(["All", {}, 0, 500]));
    let (id, name) = (ch["items"][0]["id"].clone(), ch["items"][0]["name"].clone());
    sync(&mut b, 400, front);
    let to = call(&mut b, "movedIds", json!([[id]]))[0].clone();
    assert_ne!(to, id);
    assert_eq!(call(&mut b, "channel", json!([to]))["name"], name);
}
