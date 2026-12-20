//! The IPTViewer account on the PC (docs/account-sync.md): signing in, creating an account,
//! the password-reset email, and the sync round trip, each on a background thread. What is
//! sent and how answers read is the core's (`iptviewer_core::cloud`); this part only sends.
//!
//! A sync takes each document's local data, reads the saved document, merges the two (newest
//! change wins, see `iptviewer_core::sync`), and saves the result only if nobody saved the
//! document since it was read; when someone did, it reads and merges once more. The merged
//! data comes back to the UI thread, which adds it to the libraries.

use std::sync::Arc;
use std::time::Duration;

use iptviewer_core::cloud::{self, AuthError, Content, Endpoints, Finish, Next, Request, Session, SyncRun};

use crate::log;

/// What a background call brought back.
pub enum Answer {
    /// signing in or creating an account (the attempt's number)
    Signed(u64, Result<Session, AuthError>),
    /// the password-reset email
    Reset(Result<(), AuthError>),
    /// a sync (its number): the merged documents, or why it failed
    Synced(u64, Finish),
}
/// Sends the requests; `done` is called on the background thread with each answer.
#[derive(Clone)]
pub struct Cloud {
    pub ep: Endpoints,
    agent: ureq::Agent,
    done: Arc<dyn Fn(Answer) + Send + Sync>,
}

impl Cloud {
    pub fn new(ep: Endpoints, done: Arc<dyn Fn(Answer) + Send + Sync>) -> Cloud {
        Cloud { ep, agent: agent(), done }
    }

    /// Sign in (`create`: make the account first). The password is dropped once sent.
    pub fn sign_in(&self, no: u64, email: String, password: String, create: bool) {
        let me = self.clone();
        spawn("account-sign-in", move || {
            let req = if create { cloud::sign_up(&me.ep, &email, &password) } else { cloud::sign_in(&me.ep, &email, &password) };
            drop(password);
            let (status, body) = send(&me.agent, &req);
            drop(req);
            let r = cloud::read_session(status, &body);
            if let Err(e) = &r {
                log::line(&format!("account: sign-in refused ({e:?}, HTTP {status})"));
            }
            (me.done)(Answer::Signed(no, r));
        });
    }

    /// Email a link to reset the password.
    pub fn reset(&self, email: String) {
        let me = self.clone();
        spawn("account-reset", move || {
            let (status, body) = send(&me.agent, &cloud::reset(&me.ep, &email));
            (me.done)(Answer::Reset(cloud::read_reset(status, &body)));
        });
    }

    /// Sync these documents (name, local content). `session`: the short-lived pass if it
    /// is still good, else it is renewed from `refresh_token` first.
    pub fn sync(&self, no: u64, session: Option<Session>, email: String, uid: String, refresh_token: String, docs: Vec<(String, Content)>) {
        let me = self.clone();
        spawn("account-sync", move || {
            let (mut run, mut next) = SyncRun::start(&me.ep, &uid, &email, &refresh_token, session, docs);
            let finish = loop {
                match next {
                    Next::Send(req) => {
                        let (status, body) = send(&me.agent, &req);
                        next = run.answer(status, &body);
                    }
                    Next::Done(f) => break f,
                }
            };
            if let Some(s) = &finish.session {
                log::add_secret(&s.id_token);
                log::add_secret(&s.refresh_token);
            }
            if let Err(f) = &finish.result {
                log::line(&format!("account: sync failed ({f:?})"));
            }
            (me.done)(Answer::Synced(no, finish));
        });
    }
}
fn spawn(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).spawn(f);
}

fn agent() -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder().provider(ureq::tls::TlsProvider::NativeTls).root_certs(ureq::tls::RootCerts::PlatformVerifier).build();
    // Firebase explains a refusal in the answer's body: read it rather than fail
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).tls_config(tls).http_status_as_error(false).build().into()
}

/// Sends a request: the HTTP status and the answer (status 0: no answer at all).
fn send(agent: &ureq::Agent, r: &Request) -> (u16, String) {
    let ctype = if r.form { "application/x-www-form-urlencoded" } else { "application/json" };
    let auth = r.bearer.as_ref().map(|t| format!("Bearer {t}"));
    let res = match r.method {
        "GET" => {
            let mut q = agent.get(&r.url);
            if let Some(a) = &auth {
                q = q.header("Authorization", a);
            }
            q.call()
        }
        m => {
            let mut q = if m == "PATCH" { agent.patch(&r.url) } else { agent.post(&r.url) };
            q = q.header("Content-Type", ctype);
            if let Some(a) = &auth {
                q = q.header("Authorization", a);
            }
            q.send(r.body.as_str())
        }
    };
    match res {
        Ok(mut a) => {
            let status = a.status().as_u16();
            let body = a.body_mut().with_config().limit(4 * 1024 * 1024).read_to_string().unwrap_or_default();
            (status, body)
        }
        Err(e) => {
            log::line(&format!("account: no answer ({})", log::mask(&e.to_string())));
            (0, String::new())
        }
    }
}
