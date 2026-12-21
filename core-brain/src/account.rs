//! The IPTViewer account on the TV and Android (docs/account-sync.md): the brain builds each
//! request and reads each answer with the core's rules (`iptviewer_core::cloud`); the
//! device only sends them (`Network.send`) and keeps the saved pass (its own secure store).
//!
//! - Sign in, create account, reset email: `accountRequest`, then `accountAnswer`.
//! - The saved account (uid, email, long-lived pass) is given back with `accountSet` at start;
//!   the short-lived pass stays in memory here.
//! - A sync: `syncStart` with the device's providers (name, address, username, and the
//!   password when the device has one, 2026-12-20) and the open provider's name; then each answer to `syncAnswer` gives the next
//!   request, until it is done. Then the merged lists and settings are in the brain (and
//!   handed back to save), and the merged providers go back to the device.
//! - `syncPending`: something to sync was changed since the last sync started.

use iptviewer_core::cloud::{self, Content, Endpoints, Fail as SyncFail, Next, Request, Session, SyncProvider, SyncRun};
use serde_json::{json, Value};

use crate::state::{Out, State};

/// The saved account: never the password.
#[derive(Clone, Debug)]
pub struct Account {
    pub uid: String,
    pub email: String,
    pub refresh: String,
}

#[derive(Default)]
pub struct Cloud {
    ep: Endpoints,
    account: Option<Account>,
    /// the short-lived pass and until when it is good (Unix milliseconds)
    session: Option<(Session, i64)>,
    run: Option<SyncRun>,
    /// something to sync changed since the last sync started
    pub dirty: bool,
}

fn s(v: &Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

/// A request as the device sends it.
fn request_json(r: &Request) -> Value {
    let mut h = serde_json::Map::new();
    if !r.body.is_empty() {
        h.insert("Content-Type".into(), json!(if r.form { "application/x-www-form-urlencoded" } else { "application/json" }));
    }
    if let Some(b) = &r.bearer {
        h.insert("Authorization".into(), json!(format!("Bearer {b}")));
    }
    json!({ "method": r.method, "url": r.url, "headers": h, "body": r.body })
}

fn account_json(a: &Account) -> Value {
    json!({ "uid": a.uid, "email": a.email, "refresh": a.refresh })
}

impl State {
    /// Tests only: a made-up account service at `base` (null: the real one).
    pub fn account_endpoints(&mut self, base: Option<&str>) -> Out {
        self.cloud.ep = base.map(Endpoints::at).unwrap_or_default();
        Ok(Value::Null)
    }

    /// Checks before sending: the message to show, or null.
    pub fn account_check(&self, email: &str, password: &str) -> Out {
        Ok(json!(cloud::check(email.trim(), password)))
    }

    /// `kind`: "signIn", "create" or "reset" (the password is not needed for a reset).
    pub fn account_request(&self, kind: &str, email: &str, password: &str) -> Out {
        let e = &self.cloud.ep;
        let email = email.trim();
        let r = match kind {
            "create" => cloud::sign_up(e, email, password),
            "reset" => cloud::reset(e, email),
            _ => cloud::sign_in(e, email, password),
        };
        Ok(request_json(&r))
    }

    /// The answer to `accountRequest`: `{ account }` to save (signed in), `{ note }` (the
    /// reset email is sent) or `{ error }` (the message to show). `status` 0: no answer.
    pub fn account_answer(&mut self, kind: &str, status: u16, body: &str) -> Out {
        if kind == "reset" {
            return Ok(match cloud::read_reset(status, body) {
                Ok(()) => json!({ "note": cloud::MSG_RESET_SENT }),
                Err(e) => json!({ "error": e.message() }),
            });
        }
        Ok(match cloud::read_session(status, body) {
            Ok(session) => {
                let a = Account { uid: session.uid.clone(), email: session.email.clone(), refresh: session.refresh_token.clone() };
                self.keep_session(session);
                self.cloud.account = Some(a.clone());
                self.cloud.run = None;
                json!({ "account": account_json(&a) })
            }
            Err(e) => json!({ "error": e.message() }),
        })
    }

    fn keep_session(&mut self, s: Session) {
        let until = self.now + (s.expires_in - 120).max(60) * 1000;
        self.cloud.session = Some((s, until));
    }

    /// The saved account at start (or null: signed out of sync).
    pub fn account_set(&mut self, a: &Value) -> Out {
        self.cloud.account = if a.is_object() && !s(a, "uid").is_empty() && !s(a, "refresh").is_empty() {
            Some(Account { uid: s(a, "uid"), email: s(a, "email"), refresh: s(a, "refresh") })
        } else {
            None
        };
        self.cloud.session = None;
        self.cloud.run = None;
        Ok(Value::Null)
    }

    pub fn sync_pending(&self) -> Out {
        Ok(json!(self.cloud.dirty))
    }

    /// Starts a sync: `providers` is the device's list (name, server, username, password, at,
    /// removed),
    /// `open` the open provider's name (or null). Answers `{ send }` or `{ done }`.
    pub fn sync_start(&mut self, providers: &Value, open: Option<&str>) -> Out {
        let Some(a) = self.cloud.account.clone() else {
            return Ok(json!({ "done": { "ok": false, "signedOut": true } }));
        };
        let list: Vec<SyncProvider> = serde_json::from_value(providers.clone()).unwrap_or_default();
        let mut docs = vec![(cloud::PROVIDERS_DOC.to_string(), Content::Providers(list))];
        docs.push((cloud::SETTINGS_DOC.to_string(), Content::Data(cloud::settings_part(&self.settings.export_sync()))));
        if let Some(name) = open.filter(|n| !n.trim().is_empty()) {
            docs.push((cloud::provider_doc(name), Content::Data(cloud::provider_part(&self.lib.export_sync()))));
        }
        let session = self.cloud.session.as_ref().filter(|(_, until)| *until > self.now).map(|(s, _)| s.clone());
        self.cloud.dirty = false;
        let (run, next) = SyncRun::start(&self.cloud.ep, &a.uid, &a.email, &a.refresh, session, docs);
        self.cloud.run = Some(run);
        self.sync_next(next, open)
    }

    /// The answer to the last sync request.
    pub fn sync_answer(&mut self, status: u16, body: &str, open: Option<&str>) -> Out {
        let Some(run) = self.cloud.run.as_mut() else {
            return Ok(json!({ "done": { "ok": false } }));
        };
        let next = run.answer(status, body);
        self.sync_next(next, open)
    }

    fn sync_next(&mut self, next: Next, open: Option<&str>) -> Out {
        let f = match next {
            Next::Send(r) => return Ok(json!({ "send": request_json(&r) })),
            Next::Done(f) => f,
        };
        self.cloud.run = None;
        let mut refresh = Value::Null;
        if let Some(s) = f.session {
            if let Some(a) = self.cloud.account.as_mut() {
                if a.refresh != s.refresh_token && !s.refresh_token.is_empty() {
                    a.refresh = s.refresh_token.clone();
                    refresh = account_json(a);
                }
            }
            self.keep_session(s);
        }
        let docs = match f.result {
            Ok(d) => d,
            Err(SyncFail::SignedOut) => {
                self.cloud.account = None;
                self.cloud.session = None;
                return Ok(json!({ "done": { "ok": false, "signedOut": true, "message": cloud::MSG_SIGNED_OUT } }));
            }
            Err(SyncFail::Failed) => {
                // tried again at the next chance
                self.cloud.dirty = true;
                return Ok(json!({ "done": { "ok": false, "account": refresh } }));
            }
        };
        let (mut providers, mut changed) = (Value::Null, false);
        let open_doc = open.filter(|n| !n.trim().is_empty()).map(cloud::provider_doc);
        for (doc, content) in docs {
            match content {
                Content::Providers(list) => providers = json!(list),
                Content::Data(d) if doc == cloud::SETTINGS_DOC => {
                    if self.settings.merge_sync(&d).local_changed {
                        self.settings_changed = true;
                        changed = true;
                    }
                }
                Content::Data(d) if Some(&doc) == open_doc.as_ref() => {
                    if self.lib.merge_sync(&d).local_changed {
                        self.lib_changed = true;
                        changed = true;
                    }
                }
                Content::Data(_) => {}
            }
        }
        Ok(json!({ "done": { "ok": true, "providers": providers, "changed": changed, "account": refresh } }))
    }
}
