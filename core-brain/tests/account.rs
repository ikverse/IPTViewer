//! The brain's IPTViewer account calls, as the TV and Android apps make them: requests are
//! only built and answers only read here (made-up answers, never the real service).

use iptviewer_core::cloud;
use iptviewer_core_brain::Brain;
use serde_json::{json, Value};

const NOW: i64 = 1_797_620_400_000;

fn call(b: &mut Brain, m: &str, a: Value) -> Value {
    serde_json::from_str(&b.call_at(m, &a.to_string(), NOW)).unwrap()
}

fn doc(text: &str, at: &str) -> String {
    json!({ "fields": { "data": { "stringValue": text } }, "updateTime": at }).to_string()
}

#[test]
fn sign_in_and_sync() {
    let mut b = Brain::new();
    call(&mut b, "accountEndpoints", json!(["http://127.0.0.1:9"]));
    assert_eq!(call(&mut b, "accountCheck", json!(["a@b.co", "short"]))["ok"], json!(cloud::MSG_WEAK));
    assert!(call(&mut b, "accountCheck", json!(["a@b.co", "long-enough-1"]))["ok"].is_null());

    let r = call(&mut b, "accountRequest", json!(["signIn", " a@b.co ", "long-enough-1"]))["ok"].clone();
    assert_eq!(r["method"], json!("POST"));
    assert!(r["url"].as_str().unwrap().contains("accounts:signInWithPassword"));
    assert_eq!(r["headers"]["Content-Type"], json!("application/json"));
    let wrong = call(&mut b, "accountAnswer", json!(["signIn", 400, r#"{"error":{"message":"INVALID_LOGIN_CREDENTIALS"}}"#]));
    assert_eq!(wrong["ok"]["error"], json!(cloud::MSG_WRONG));
    let ok = call(&mut b, "accountAnswer", json!(["signIn", 200, r#"{"localId":"u1","email":"a@b.co","idToken":"idt","refreshToken":"rt-1","expiresIn":"3600"}"#]));
    assert_eq!(ok["ok"]["account"], json!({ "uid": "u1", "email": "a@b.co", "refresh": "rt-1" }));
    assert!(!ok.to_string().contains("idt"), "the short-lived pass stays in the brain");
    let reset = call(&mut b, "accountAnswer", json!(["reset", 200, "{}"]));
    assert_eq!(reset["ok"]["note"], json!(cloud::MSG_RESET_SENT));

    // a setting changed: something to sync
    assert_eq!(call(&mut b, "syncPending", json!([]))["ok"], json!(false));
    call(&mut b, "cycleSetting", json!(["audio"]));
    assert_eq!(call(&mut b, "syncPending", json!([]))["ok"], json!(true));

    // the providers (with their passwords, 2026-12-20), then the settings; nothing saved yet
    let mine = json!([{ "name": "Home", "server": "http://home.example", "username": "viewer", "password": "s3cret", "at": 5 }]);
    let s = call(&mut b, "syncStart", json!([mine, null]))["ok"].clone();
    assert_eq!(call(&mut b, "syncPending", json!([]))["ok"], json!(false));
    assert!(s["send"]["url"].as_str().unwrap().ends_with("/sync/providers"), "{s}");
    assert_eq!(s["send"]["headers"]["Authorization"], json!("Bearer idt"));
    let w = call(&mut b, "syncAnswer", json!([404, "{}", null]))["ok"].clone();
    assert_eq!(w["send"]["method"], json!("PATCH"));
    let body = w["send"]["body"].as_str().unwrap();
    assert!(body.contains("viewer") && body.contains("home.example") && body.contains("s3cret"));
    let g = call(&mut b, "syncAnswer", json!([200, r#"{"updateTime":"T1"}"#, null]))["ok"].clone();
    assert!(g["send"]["url"].as_str().unwrap().ends_with("/sync/settings"));
    let w = call(&mut b, "syncAnswer", json!([404, "{}", null]))["ok"].clone();
    assert!(w["send"]["body"].as_str().unwrap().contains("audio"));
    let d = call(&mut b, "syncAnswer", json!([200, r#"{"updateTime":"T2"}"#, null]));
    assert_eq!(d["ok"]["done"]["ok"], json!(true), "{d}");
    assert_eq!(d["ok"]["done"]["providers"][0]["name"], json!("Home"));
    assert_eq!(d["ok"]["done"]["providers"][0]["password"], json!("s3cret"), "the password comes back to the device");

    // another device added a provider and changed a setting: both arrive (the settings to save)
    let theirs = cloud::providers_write(&[cloud::SyncProvider { name: "Cabin".into(), server: "http://cabin.example".into(), username: "v2".into(), at: 9, removed: false, ..Default::default() }]);
    call(&mut b, "syncStart", json!([mine, null]));
    let w = call(&mut b, "syncAnswer", json!([200, doc(&theirs, "T3"), null]))["ok"].clone();
    assert_eq!(w["send"]["method"], json!("PATCH"), "Home is new to the service: saved");
    call(&mut b, "syncAnswer", json!([200, r#"{"updateTime":"T4"}"#, null]));
    let subs = cloud::doc_data(&json!({ "format": "IPTViewer sync", "version": 1, "settings": [{ "key": "subs", "value": "Off", "at": NOW + 1 }] }).to_string());
    let subs_text = iptviewer_core::sync::write(&subs).unwrap();
    let w = call(&mut b, "syncAnswer", json!([200, doc(&subs_text, "T5"), null]))["ok"].clone();
    let d = if w.get("send").is_some() { call(&mut b, "syncAnswer", json!([200, r#"{"updateTime":"T6"}"#, null])) } else { json!({ "ok": w }) };
    let names: Vec<&str> = d["ok"]["done"]["providers"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Cabin", "Home"]);
    assert_eq!(d["ok"]["done"]["changed"], json!(true));
    assert!(d["saves"]["settings"].is_string(), "the merged settings come back to save: {d}");

    // a pass the service no longer takes: signed out of sync
    call(&mut b, "accountSet", json!([{ "uid": "u1", "email": "a@b.co", "refresh": "rt-old" }]));
    let r = call(&mut b, "syncStart", json!([mine, null]))["ok"].clone();
    assert!(r["send"]["url"].as_str().unwrap().contains("/v1/token"), "renewed first");
    let d = call(&mut b, "syncAnswer", json!([400, r#"{"error":{"message":"TOKEN_EXPIRED"}}"#, null]));
    assert_eq!(d["ok"]["done"]["signedOut"], json!(true));
    assert_eq!(call(&mut b, "syncStart", json!([mine, null]))["ok"]["done"]["signedOut"], json!(true));
}
