//! The brain's Matches calls, as the TV and Android apps make them.

use iptviewer_core_brain::Brain;
use serde_json::{json, Value};

fn fixture(name: &str) -> String {
    std::fs::read_to_string(format!("{}/../core/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn call(b: &mut Brain, m: &str, a: Value) -> Value {
    serde_json::from_str(&b.call(m, &a.to_string())).unwrap()
}

#[test]
fn matches_calls_and_saves() {
    let mut b = Brain::new();
    let now = 1_797_620_400; // 18 December 2026, 19:00 UTC
    call(&mut b, "loadMatches", json!([null]));
    let due = call(&mut b, "matchesDue", json!([now, 3, false]));
    assert!(due["ok"]["channels"].as_str().unwrap().contains("/api/opta/tv-channel"), "{due}");
    assert!(due["ok"]["schedule"].is_null());
    assert!(!due["ok"]["userAgent"].as_str().unwrap().is_empty());
    let r = call(&mut b, "matchesFromAnswer", json!(["channels", fixture("bein_tv_channel.json"), now]));
    assert_eq!(r["ok"]["ok"], json!(true), "{r}");
    // the saved text comes back to keep
    let saved = r["saves"]["matches"].as_str().unwrap().to_string();
    assert!(saved.contains("beIN SPORTS 1"));
    // no catalogue yet: no channel to ask for, the view says it is loading
    let due = call(&mut b, "matchesDue", json!([now, 3, true]));
    assert!(due["ok"]["channels"].is_null() && due["ok"]["schedule"].is_null(), "{due}");
    let v = call(&mut b, "matchesView", json!(["All", now, 3]));
    assert_eq!(v["ok"]["state"], json!("loading"));
    // a failed download is remembered
    let r = call(&mut b, "matchesFromAnswer", json!(["schedule", null, now]));
    assert_eq!(r["ok"]["ok"], json!(false));
    assert_eq!(call(&mut b, "matchesView", json!(["All", now, 3]))["ok"]["state"], json!("failed"));
    // reading back the saved text
    let mut again = Brain::new();
    call(&mut again, "loadMatches", json!([saved]));
    assert!(call(&mut again, "matchesDue", json!([now, 3, false]))["ok"]["channels"].is_null());
    assert_eq!(call(&mut again, "matchesLive", json!([now]))["ok"], json!(0));
    // the setting is listed, On by default
    let s = call(&mut b, "settings", json!([]));
    let m = s["ok"].as_array().unwrap().iter().find(|x| x["key"] == "matches").unwrap().clone();
    assert_eq!((m["title"].as_str(), m["value"].as_str()), (Some("Matches"), Some("On")));
}
