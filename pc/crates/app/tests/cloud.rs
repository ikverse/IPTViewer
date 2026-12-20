//! The IPTViewer account (not in the mockup, 2026-12-19), headless, against a made-up
//! Firebase on 127.0.0.1 (never the real project): create an account, the wrong-password
//! message, two PCs syncing My list, a removal and a setting, a save that another device
//! overtook (read, merge and save again), and Sign out of sync. Every name, email and
//! password here is invented.

mod common;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

use common::*;
use iptviewer_app::secrets::ACCOUNT_ENTRY;
use iptviewer_core::cloud::{self, Endpoints};
use serde_json::{json, Value};
use slint::{ComponentHandle, Model};

const EMAIL: &str = "viewer@example.test";
const ACCOUNT_PASS: &str = "Made-Up-Sync-Pass-7731";

#[derive(Default)]
struct Fire {
    /// email → (uid, password)
    users: HashMap<String, (String, String)>,
    /// (uid, document) → (text, update time)
    docs: HashMap<(String, String), (String, String)>,
    clock: u64,
    /// answer the next save as if another device had just saved first
    overtake: bool,
    conflicts: u32,
    /// every request: (method, path, body)
    requests: Vec<(String, String, String)>,
}

struct FakeFire {
    port: u16,
    st: Arc<Mutex<Fire>>,
}

impl FakeFire {
    fn start() -> FakeFire {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let st: Arc<Mutex<Fire>> = Arc::default();
        let s2 = st.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let st = s2.clone();
                std::thread::spawn(move || serve(s, &st));
            }
        });
        FakeFire { port, st }
    }
    fn endpoints(&self) -> Endpoints {
        Endpoints::at(&format!("http://127.0.0.1:{}", self.port))
    }
    fn use_here(&self) {
        let e = self.endpoints();
        CLOUD_AT.with(|c| *c.borrow_mut() = Some(e));
    }
    fn doc(&self, name: &str) -> Option<iptviewer_core::sync::SyncData> {
        let g = self.st.lock().unwrap();
        let uid = g.users.get(EMAIL)?.0.clone();
        g.docs.get(&(uid, name.to_string())).map(|d| cloud::doc_data(&d.0))
    }
}

fn answer(s: &mut TcpStream, status: &str, body: Value) {
    let b = body.to_string();
    let _ = write!(s, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{b}", b.len());
}

fn error(s: &mut TcpStream, status: &str, message: &str, kind: &str) {
    answer(s, status, json!({ "error": { "code": status[..3].parse::<u16>().unwrap(), "message": message, "status": kind } }));
}

fn serve(s: TcpStream, st: &Mutex<Fire>) {
    let mut r = BufReader::new(s.try_clone().unwrap());
    let mut first = String::new();
    if r.read_line(&mut first).is_err() {
        return;
    }
    let (mut len, mut auth) = (0usize, String::new());
    loop {
        let mut h = String::new();
        if r.read_line(&mut h).is_err() || h.trim().is_empty() {
            break;
        }
        if let Some((k, v)) = h.split_once(':') {
            if k.eq_ignore_ascii_case("content-length") {
                len = v.trim().parse().unwrap_or(0);
            } else if k.eq_ignore_ascii_case("authorization") {
                auth = v.trim().to_string();
            }
        }
    }
    let mut body = vec![0u8; len];
    let _ = r.read_exact(&mut body);
    let body = String::from_utf8_lossy(&body).into_owned();
    let mut p = first.split_whitespace();
    let (method, path) = (p.next().unwrap_or("").to_string(), p.next().unwrap_or("/").to_string());
    let mut s = s;
    let mut g = st.lock().unwrap();
    g.requests.push((method.clone(), path.clone(), body.clone()));
    let route = path.split('?').next().unwrap_or("").to_string();
    if route.ends_with("/accounts:signUp") || route.ends_with("/accounts:signInWithPassword") {
        let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        let (email, pass) = (v["email"].as_str().unwrap_or("").to_string(), v["password"].as_str().unwrap_or("").to_string());
        let uid = if route.ends_with("signUp") {
            if g.users.contains_key(&email) {
                return error(&mut s, "400 Bad Request", "EMAIL_EXISTS", "INVALID_ARGUMENT");
            }
            let uid = format!("uid{}", g.users.len() + 1);
            g.users.insert(email.clone(), (uid.clone(), pass));
            uid
        } else {
            match g.users.get(&email) {
                Some((uid, pw)) if *pw == pass => uid.clone(),
                _ => return error(&mut s, "400 Bad Request", "INVALID_LOGIN_CREDENTIALS", "INVALID_ARGUMENT"),
            }
        };
        answer(&mut s, "200 OK", json!({ "localId": uid, "email": email, "idToken": format!("idt-{uid}"), "refreshToken": format!("rt-{uid}-long"), "expiresIn": "3600" }));
    } else if route.ends_with("/accounts:sendOobCode") {
        answer(&mut s, "200 OK", json!({}));
    } else if route.ends_with("/v1/token") {
        let uid = body.split("refresh_token=").nth(1).and_then(|t| t.strip_prefix("rt-")).and_then(|t| t.strip_suffix("-long")).unwrap_or("").to_string();
        if uid.is_empty() {
            return error(&mut s, "400 Bad Request", "INVALID_REFRESH_TOKEN", "INVALID_ARGUMENT");
        }
        answer(&mut s, "200 OK", json!({ "user_id": uid, "id_token": format!("idt-{uid}"), "refresh_token": format!("rt-{uid}-long"), "expires_in": "3600" }));
    } else if let Some(rest) = route.split("/documents/users/").nth(1) {
        let (uid, doc) = rest.split_once("/sync/").map(|(u, d)| (u.to_string(), d.to_string())).unwrap_or_default();
        // only the account's own documents, with its own pass
        if auth != format!("Bearer idt-{uid}") {
            return error(&mut s, "403 Forbidden", "Missing or insufficient permissions.", "PERMISSION_DENIED");
        }
        let key = (uid, doc);
        if method == "GET" {
            match g.docs.get(&key) {
                Some((text, at)) => answer(&mut s, "200 OK", json!({ "fields": { "data": { "stringValue": text } }, "updateTime": at })),
                None => error(&mut s, "404 Not Found", "not found", "NOT_FOUND"),
            }
        } else {
            let now_at = g.docs.get(&key).map(|d| d.1.clone());
            let want = query_value(&path, "currentDocument.updateTime");
            let must_be_new = query_value(&path, "currentDocument.exists").as_deref() == Some("false");
            if g.overtake {
                // another device saved just now: what was read is out of date
                g.overtake = false;
                g.conflicts += 1;
                g.clock += 1;
                let at = format!("2026-12-19T10:00:{:02}Z", g.clock);
                let text = g.docs.get(&key).map(|d| d.0.clone()).unwrap_or_default();
                g.docs.insert(key, (text, at));
                return error(&mut s, "400 Bad Request", "FAILED_PRECONDITION", "FAILED_PRECONDITION");
            }
            let ok = if must_be_new { now_at.is_none() } else { want.is_some() && want == now_at };
            if !ok {
                g.conflicts += 1;
                return error(&mut s, "400 Bad Request", "FAILED_PRECONDITION", "FAILED_PRECONDITION");
            }
            let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
            let text = v["fields"]["data"]["stringValue"].as_str().unwrap_or("").to_string();
            g.clock += 1;
            let at = format!("2026-12-19T10:00:{:02}Z", g.clock);
            g.docs.insert(key, (text, at.clone()));
            answer(&mut s, "200 OK", json!({ "updateTime": at }));
        }
    } else {
        error(&mut s, "404 Not Found", "no", "NOT_FOUND");
    }
}

fn rows(t: &T) -> Vec<(String, String)> {
    t.vm().get_settings_rows().iter().map(|r| (r.title.to_string(), r.side.to_string())).collect()
}

fn api(t: &T) -> iptviewer_ui::Api<'_> {
    t.app.screens.window().global::<iptviewer_ui::Api>()
}

fn type_account(t: &mut T, email: &str, pass: &str, button: &str) {
    api(t).set_account_email(email.into());
    api(t).set_account_password(pass.into());
    t.act(button);
}

fn synced(t: &T) -> bool {
    // the account's line, under "Signed in as" (the Provider group has a Last synced row too)
    let r = rows(t);
    r.iter().position(|x| x.0 == "Signed in as").and_then(|i| r.get(i + 1)).is_some_and(|x| x.0.starts_with("Last synced"))
}

/// No account password and no sync pass in anything shown or logged.
fn assert_no_account_secrets(t: &T) {
    for text in visible_texts(t) {
        for bad in [ACCOUNT_PASS, "rt-uid", "idt-uid", EMAIL] {
            assert!(!text.contains(bad), "{bad:?} appears in: {text}");
        }
    }
    assert_clean(&visible_texts(t));
}

#[test]
fn two_pcs_sync_through_the_account() {
    let fire = FakeFire::start();
    let provider = Server::start();
    let address = provider.address();

    // ---------------------------------------------------------- the first PC
    fire.use_here();
    let secrets = TestSecrets::default();
    let mut t = T::new("cloud-a", secrets.clone());
    t.sign_in_as("Home", &address, USER, PASS);
    t.until("Home", |t| t.app.screen() == "home" && !t.app.busy());
    t.act("go:settings");
    assert!(rows(&t).contains(&("Sync across devices".to_string(), "Off".to_string())));
    t.act("go:account");
    assert_eq!(t.app.screen(), "account");

    // an account that does not exist
    type_account(&mut t, EMAIL, ACCOUNT_PASS, "acsignin");
    t.until("the refusal", |t| t.vm().get_account_message() == cloud::MSG_WRONG);
    assert_eq!(api(&t).get_account_password(), "", "the password is not kept on the screen");
    // too short: refused before anything is sent
    let asked = fire.st.lock().unwrap().requests.len();
    type_account(&mut t, EMAIL, "short", "accreate");
    assert_eq!(t.vm().get_account_message(), cloud::MSG_WEAK);
    assert_eq!(fire.st.lock().unwrap().requests.len(), asked);
    // create it: back on Settings, signed in, and the first sync runs
    type_account(&mut t, EMAIL, ACCOUNT_PASS, "accreate");
    t.until("signed in and synced", |t| t.app.screen() == "settings" && synced(t));
    assert!(rows(&t).contains(&("Signed in as".to_string(), EMAIL.to_string())), "{:?}", rows(&t));
    // the credential store keeps the sync pass, never the password
    let saved = secrets.get(ACCOUNT_ENTRY).expect("the account is saved");
    assert_eq!((saved.username.as_str(), saved.password.as_str()), (EMAIL, "rt-uid1-long"));
    assert!(!format!("{:?}", secrets.entries()).contains(ACCOUNT_PASS));
    fire.st.lock().unwrap().requests.clear();

    // My list and a setting, synced within the next tick
    let m = t.movie_id("Glass Orchard");
    t.act(&format!("mylist:{m}"));
    t.act("go:settings");
    t.act("set:audio");
    let audio = t.app.screens.with(|c| c.lib.setting("audio"));
    t.app.tick();
    let home_doc = cloud::provider_doc("Home");
    t.until("My list saved", |_| fire.doc(&home_doc).is_some_and(|d| d.favourites.len() == 1));
    t.until("the setting saved", |_| fire.doc(cloud::SETTINGS_DOC).is_some_and(|d| d.settings.iter().any(|s| s.key == "audio" && s.value == audio)));
    assert!(fire.doc(&home_doc).unwrap().settings.is_empty(), "settings live in their own document");
    // never the IPTV password; the username and address only in the providers document
    for (_, path, body) in &fire.st.lock().unwrap().requests {
        assert!(!body.contains(PASS) && !path.contains(PASS), "the IPTV password was sent to the account service");
        if !path.contains("/sync/providers") {
            for bad in [USER, "127.0.0.1:"] {
                assert!(!body.contains(bad) && !path.contains(bad), "{bad} sent outside the providers document");
            }
        }
    }
    let provs = fire.st.lock().unwrap().docs.iter().find(|(k, _)| k.1 == cloud::PROVIDERS_DOC).map(|(_, d)| cloud::providers_read(&d.0)).expect("the providers document");
    assert_eq!(provs.iter().map(|p| (p.name.as_str(), p.server.as_str(), p.username.as_str())).collect::<Vec<_>>(), [("Home", address.as_str(), USER)]);

    // ---------------------------------------------------------- a new PC, first start
    // Sign in offers the account; its providers come with it, and only the password is typed
    let (a3, ep3, m3) = (address.clone(), fire.endpoints(), m.clone());
    std::thread::spawn(move || {
        CLOUD_AT.with(|c| *c.borrow_mut() = Some(ep3));
        let secrets = TestSecrets::default();
        let mut t = T::new("cloud-c", secrets.clone());
        assert_eq!(t.app.screen(), "login");
        assert!(t.vm().get_login_account(), "the first start offers the IPTViewer account");
        t.act("go:account");
        assert_eq!(t.app.screen(), "account");
        type_account(&mut t, EMAIL, ACCOUNT_PASS, "acsignin");
        t.until("the account's providers", |t| t.app.screen() == "providers" && t.vm().get_provider_rows().row_count() == 1);
        let row = t.vm().get_provider_rows().row_data(0).unwrap();
        assert_eq!((row.name.as_str(), row.status.as_str()), ("Home", "Enter password"));
        assert!(secrets.entries().iter().all(|k| !k.starts_with("IPTViewer/provider")), "no provider login saved yet");
        let act = row.fid.split_once('/').map(|x| x.1.to_string()).unwrap_or_default();
        t.act(&act);
        assert_eq!(t.app.screen(), "login");
        let api = api(&t);
        assert_eq!((api.get_login_name().as_str(), api.get_login_address().as_str(), api.get_login_username().as_str(), api.get_login_password().as_str()), ("Home", a3.as_str(), USER, ""));
        assert_eq!(t.app.screens.with(|c| c.focused.clone()), "login/lg-pass", "the cursor waits on the password");
        api.set_login_password(PASS.into());
        t.act("signin");
        t.until("Home", |t| t.app.screen() == "home" && !t.app.busy());
        t.until("My list from the account", |t| t.app.screens.with(|c| c.lib.my_list()) == vec![m3.clone()]);
        assert_no_account_secrets(&t);
    })
    .join()
    .unwrap();

    // ---------------------------------------------------------- another PC (its own thread)
    let (a2, ep, m2, audio2) = (address.clone(), fire.endpoints(), m.clone(), audio.clone());
    std::thread::spawn(move || {
        CLOUD_AT.with(|c| *c.borrow_mut() = Some(ep));
        let mut t = T::new("cloud-b", TestSecrets::default());
        t.sign_in_as("Home", &a2, USER, PASS);
        t.until("Home", |t| t.app.screen() == "home" && !t.app.busy());
        assert!(t.app.screens.with(|c| c.lib.my_list()).is_empty());
        t.act("go:settings");
        t.act("go:account");
        type_account(&mut t, EMAIL, "wrong-password-1", "acsignin");
        t.until("wrong password", |t| t.vm().get_account_message() == cloud::MSG_WRONG);
        type_account(&mut t, EMAIL, ACCOUNT_PASS, "accreate");
        t.until("the email is used", |t| t.vm().get_account_message() == cloud::MSG_EMAIL_USED);
        type_account(&mut t, EMAIL, ACCOUNT_PASS, "acsignin");
        t.until("synced", |t| t.app.screen() == "settings" && synced(t));
        assert_eq!(t.app.screens.with(|c| c.lib.my_list()), vec![m2.clone()], "My list came from the first PC");
        assert_eq!(t.app.screens.with(|c| c.lib.setting("audio")), audio2, "and the setting");
        // removed here: the removal travels too
        t.act(&format!("mylist:{m2}"));
        t.app.tick();
        t.until("the removal saved", |t| synced(t));
        assert_no_account_secrets(&t);
    })
    .join()
    .unwrap();
    t.until("the removal is in the document", |_| fire.doc(&home_doc).is_some_and(|d| d.favourites.is_empty() && !d.removed.is_empty()));

    // ---------------------------------------------------------- back on the first PC
    // Sync now, while another device saves first: read, merged and saved again
    // (a setting changed here, so there is something to save)
    t.act("set:subs");
    fire.st.lock().unwrap().overtake = true;
    t.act("acsync");
    t.until("the removal arrived", |t| t.app.screens.with(|c| c.lib.my_list()).is_empty() && synced(t));
    assert_eq!(fire.st.lock().unwrap().conflicts, 1);
    assert!(!rows(&t).iter().any(|r| r.0 == "Couldn't sync"));

    // Sign out of sync: asked twice; the saved pass goes, the lists stay
    t.act("acout");
    assert!(secrets.get(ACCOUNT_ENTRY).is_some());
    t.act("acout");
    assert!(secrets.get(ACCOUNT_ENTRY).is_none());
    assert!(rows(&t).contains(&("Sync across devices".to_string(), "Off".to_string())));
    assert_no_account_secrets(&t);
}

