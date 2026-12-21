//! The IPTViewer account (docs/account-sync.md): Firebase's email-and-password accounts and
//! one Firestore document per provider plus one for the shared settings, readable only by
//! their owner. This part only builds the requests and reads the answers, so the PC, the TV
//! and Android send the same things and show the same words; each app does the sending.
//!
//! Nothing here is secret: the project and its web key say which project the app talks to,
//! and every Firebase app ships them. The account password is only ever in a sign-in or
//! create request; the app keeps the long-lived "refresh" pass Firebase gives back, and the
//! short-lived pass ("ID token") in memory.

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::sync::{self, SyncData};

pub const PROJECT_ID: &str = "iptviewer-45da4";
pub const API_KEY: &str = "AIzaSyCjoTiRmXsfeBdb-MTuNXfPz8hDsQjRnb8";

/// The shortest password the app accepts (Firebase's own minimum is 6).
pub const MIN_PASSWORD: usize = 8;
/// The largest sync text sent: Firestore keeps at most 1 MiB in a document.
pub const MAX_TEXT: usize = 900_000;
/// The settings document; each provider has its own (see [`provider_doc`]).
pub const SETTINGS_DOC: &str = "settings";

pub const MSG_WRONG: &str = "Wrong email or password.";
pub const MSG_EMAIL_USED: &str = "An account with this email already exists. Sign in instead.";
pub const MSG_WEAK: &str = "Use a password of at least 8 characters.";
pub const MSG_BAD_EMAIL: &str = "Enter a valid email address.";
pub const MSG_TOO_MANY: &str = "Too many tries. Wait a few minutes, then try again.";
pub const MSG_CLOSED: &str = "New accounts are turned off for IPTViewer.";
pub const MSG_DISABLED: &str = "This account has been turned off.";
pub const MSG_SIGNED_OUT: &str = "You were signed out of sync. Sign in again.";
pub const MSG_NETWORK: &str = "Couldn't reach the account service. Check your internet connection.";
pub const MSG_OTHER: &str = "Something went wrong. Try again.";
pub const MSG_RESET_SENT: &str = "If an account uses this email, a link to reset its password is on its way.";
pub const MSG_NEED_EMAIL: &str = "Enter your email address.";

/// Where the services are (tests use a made-up server for all three).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    /// sign in, create, password reset
    pub auth: String,
    /// renewing the short-lived pass
    pub token: String,
    /// the documents
    pub store: String,
    pub project: String,
    pub key: String,
}

impl Default for Endpoints {
    fn default() -> Self {
        Endpoints {
            auth: "https://identitytoolkit.googleapis.com".into(),
            token: "https://securetoken.googleapis.com".into(),
            store: "https://firestore.googleapis.com".into(),
            project: PROJECT_ID.into(),
            key: API_KEY.into(),
        }
    }
}

impl Endpoints {
    /// All three services at one address (tests).
    pub fn at(base: &str) -> Endpoints {
        Endpoints { auth: base.into(), token: base.into(), store: base.into(), project: "test-project".into(), key: "test-key".into() }
    }
}

/// One request to send. The body is JSON unless `form` is set.
#[derive(Clone, PartialEq, Eq)]
pub struct Request {
    /// "GET", "POST" or "PATCH"
    pub method: &'static str,
    pub url: String,
    pub body: String,
    /// the body is `application/x-www-form-urlencoded`
    pub form: bool,
    /// the short-lived pass, sent as `Authorization: Bearer`
    pub bearer: Option<String>,
}

// Never printed whole: the body may hold a password and the pass is a credential.
impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Request").field("method", &self.method).field("url", &"***").finish()
    }
}

/// A signed-in account.
#[derive(Clone, PartialEq, Eq)]
pub struct Session {
    /// Firebase's account id (the documents live under it)
    pub uid: String,
    pub email: String,
    /// short-lived (about an hour); kept in memory only
    pub id_token: String,
    /// long-lived; kept in the device's credential store
    pub refresh_token: String,
    /// seconds the short-lived pass lasts
    pub expires_in: i64,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").field("uid", &"***").field("email", &"***").finish()
    }
}

/// Why signing in or renewing failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthError {
    Wrong,
    EmailUsed,
    Weak,
    BadEmail,
    TooMany,
    /// new accounts are turned off in the console
    Closed,
    Disabled,
    /// the saved pass no longer works: sign in again
    SignedOut,
    Network,
    Other,
}

impl AuthError {
    pub fn message(self) -> &'static str {
        match self {
            AuthError::Wrong => MSG_WRONG,
            AuthError::EmailUsed => MSG_EMAIL_USED,
            AuthError::Weak => MSG_WEAK,
            AuthError::BadEmail => MSG_BAD_EMAIL,
            AuthError::TooMany => MSG_TOO_MANY,
            AuthError::Closed => MSG_CLOSED,
            AuthError::Disabled => MSG_DISABLED,
            AuthError::SignedOut => MSG_SIGNED_OUT,
            AuthError::Network => MSG_NETWORK,
            AuthError::Other => MSG_OTHER,
        }
    }
}

/// Why reading or saving a document failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreError {
    /// another device saved first: read again, merge, save again
    Conflict,
    /// the pass was refused (renew it, or sign in again)
    Refused,
    Network,
    Other,
}

/// A document as read: its sync text and the time it was last saved, or not there yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Doc {
    Found { text: String, update_time: String },
    Missing,
}

// ------------------------------------------------------------------ checks before sending

/// What is wrong with an email and password before anything is sent, if anything.
pub fn check(email: &str, password: &str) -> Option<&'static str> {
    if email.trim().is_empty() {
        return Some(MSG_NEED_EMAIL);
    }
    if !email_ok(email) {
        return Some(MSG_BAD_EMAIL);
    }
    if password.chars().count() < MIN_PASSWORD {
        return Some(MSG_WEAK);
    }
    None
}

/// Roughly an email address: something@something.something, no spaces.
pub fn email_ok(email: &str) -> bool {
    let e = email.trim();
    match e.split_once('@') {
        Some((a, b)) => !a.is_empty() && !b.contains('@') && b.contains('.') && !b.starts_with('.') && !b.ends_with('.') && !e.contains(char::is_whitespace),
        None => false,
    }
}

// ------------------------------------------------------------------ requests

fn auth_url(e: &Endpoints, call: &str) -> String {
    format!("{}/v1/accounts:{call}?key={}", e.auth, encode(&e.key))
}

fn doc_url(e: &Endpoints, uid: &str, doc: &str) -> String {
    format!("{}/v1/projects/{}/databases/(default)/documents/users/{}/sync/{}", e.store, encode(&e.project), encode(uid), encode(doc))
}

fn post_json(url: String, body: Value) -> Request {
    Request { method: "POST", url, body: body.to_string(), form: false, bearer: None }
}

/// Create an account.
pub fn sign_up(e: &Endpoints, email: &str, password: &str) -> Request {
    post_json(auth_url(e, "signUp"), json!({ "email": email.trim(), "password": password, "returnSecureToken": true }))
}

/// Sign in.
pub fn sign_in(e: &Endpoints, email: &str, password: &str) -> Request {
    post_json(auth_url(e, "signInWithPassword"), json!({ "email": email.trim(), "password": password, "returnSecureToken": true }))
}

/// Email a link to reset the password.
pub fn reset(e: &Endpoints, email: &str) -> Request {
    post_json(auth_url(e, "sendOobCode"), json!({ "requestType": "PASSWORD_RESET", "email": email.trim() }))
}

/// A new short-lived pass from the long-lived one.
pub fn renew(e: &Endpoints, refresh_token: &str) -> Request {
    Request {
        method: "POST",
        url: format!("{}/v1/token?key={}", e.token, encode(&e.key)),
        body: format!("grant_type=refresh_token&refresh_token={}", encode(refresh_token)),
        form: true,
        bearer: None,
    }
}

/// Read one of the account's documents.
pub fn read_doc(e: &Endpoints, s: &Session, doc: &str) -> Request {
    Request { method: "GET", url: doc_url(e, &s.uid, doc), body: String::new(), form: false, bearer: Some(s.id_token.clone()) }
}

/// Save a document's sync text. `update_time`: the time it had when read (it is saved only
/// if nobody saved it since); `None`: it was not there (it is saved only if it still is not).
pub fn write_doc(e: &Endpoints, s: &Session, doc: &str, text: &str, update_time: Option<&str>) -> Request {
    let pre = match update_time {
        Some(t) => format!("currentDocument.updateTime={}", encode(t)),
        None => "currentDocument.exists=false".into(),
    };
    Request {
        method: "PATCH",
        url: format!("{}?{pre}", doc_url(e, &s.uid, doc)),
        body: json!({ "fields": { "data": { "stringValue": text } } }).to_string(),
        form: false,
        bearer: Some(s.id_token.clone()),
    }
}

// ------------------------------------------------------------------ answers

/// Firebase's error code, e.g. "EMAIL_EXISTS" (anything after " : " dropped).
fn error_code(body: &str) -> String {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let m = v["error"]["message"].as_str().or_else(|| v["error"].as_str()).unwrap_or("");
    m.split(" : ").next().unwrap_or("").trim().to_string()
}

fn auth_error(status: u16, body: &str) -> AuthError {
    if status == 0 {
        return AuthError::Network;
    }
    match error_code(body).as_str() {
        "EMAIL_EXISTS" => AuthError::EmailUsed,
        "EMAIL_NOT_FOUND" | "INVALID_PASSWORD" | "INVALID_LOGIN_CREDENTIALS" | "MISSING_PASSWORD" => AuthError::Wrong,
        "WEAK_PASSWORD" => AuthError::Weak,
        "INVALID_EMAIL" | "MISSING_EMAIL" => AuthError::BadEmail,
        "TOO_MANY_ATTEMPTS_TRY_LATER" => AuthError::TooMany,
        "OPERATION_NOT_ALLOWED" | "ADMIN_ONLY_OPERATION" => AuthError::Closed,
        "USER_DISABLED" => AuthError::Disabled,
        "TOKEN_EXPIRED" | "INVALID_REFRESH_TOKEN" | "USER_NOT_FOUND" | "INVALID_ID_TOKEN" | "INVALID_GRANT_TYPE" | "MISSING_REFRESH_TOKEN" => AuthError::SignedOut,
        _ => AuthError::Other,
    }
}

fn seconds(v: &Value) -> i64 {
    v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(3600)
}

/// The answer to [`sign_up`] or [`sign_in`]. `status` 0: no answer at all.
pub fn read_session(status: u16, body: &str) -> Result<Session, AuthError> {
    if status != 200 {
        return Err(auth_error(status, body));
    }
    let v: Value = serde_json::from_str(body).map_err(|_| AuthError::Other)?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let out = Session { uid: s("localId"), email: s("email"), id_token: s("idToken"), refresh_token: s("refreshToken"), expires_in: seconds(&v["expiresIn"]) };
    if out.uid.is_empty() || out.id_token.is_empty() || out.refresh_token.is_empty() {
        return Err(AuthError::Other);
    }
    Ok(out)
}

/// The answer to [`renew`]; `email` is the account's (the answer does not say it).
pub fn read_renewal(status: u16, body: &str, email: &str) -> Result<Session, AuthError> {
    if status != 200 {
        return Err(auth_error(status, body));
    }
    let v: Value = serde_json::from_str(body).map_err(|_| AuthError::Other)?;
    let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let out = Session { uid: s("user_id"), email: email.to_string(), id_token: s("id_token"), refresh_token: s("refresh_token"), expires_in: seconds(&v["expires_in"]) };
    if out.uid.is_empty() || out.id_token.is_empty() || out.refresh_token.is_empty() {
        return Err(AuthError::Other);
    }
    Ok(out)
}

/// The answer to [`reset`]. An unknown email counts as sent: the app does not tell which
/// emails have accounts.
pub fn read_reset(status: u16, body: &str) -> Result<(), AuthError> {
    if status == 200 {
        return Ok(());
    }
    match auth_error(status, body) {
        AuthError::Wrong => Ok(()),
        e => Err(e),
    }
}

fn store_error(status: u16, body: &str) -> StoreError {
    let v: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let st = v["error"]["status"].as_str().unwrap_or("");
    match status {
        0 => StoreError::Network,
        401 | 403 => StoreError::Refused,
        409 => StoreError::Conflict,
        _ if st == "FAILED_PRECONDITION" || st == "ALREADY_EXISTS" || st == "ABORTED" => StoreError::Conflict,
        _ => StoreError::Other,
    }
}

/// The answer to [`read_doc`].
pub fn read_doc_answer(status: u16, body: &str) -> Result<Doc, StoreError> {
    match status {
        200 => {
            let v: Value = serde_json::from_str(body).map_err(|_| StoreError::Other)?;
            let text = v["fields"]["data"]["stringValue"].as_str().unwrap_or("").to_string();
            let update_time = v["updateTime"].as_str().ok_or(StoreError::Other)?.to_string();
            Ok(Doc::Found { text, update_time })
        }
        404 => Ok(Doc::Missing),
        _ => Err(store_error(status, body)),
    }
}

/// The answer to [`write_doc`]. A document gone since it was read (404) is a conflict too.
pub fn read_write_answer(status: u16, body: &str) -> Result<(), StoreError> {
    match status {
        200 => Ok(()),
        404 => Err(StoreError::Conflict),
        _ => Err(store_error(status, body)),
    }
}

// ------------------------------------------------------------------ documents

/// The document of a provider, by its name (as Settings › Import matches providers).
pub fn provider_doc(name: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in name.trim().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("p-{h:016x}")
}

/// What a provider's document holds: everything but the settings.
pub fn provider_part(d: &SyncData) -> SyncData {
    let mut d = SyncData { settings: vec![], ..d.clone() };
    sync::normalize(&mut d);
    d
}

/// What the settings document holds: the settings alone.
pub fn settings_part(d: &SyncData) -> SyncData {
    SyncData { settings: d.settings.clone(), ..Default::default() }
}

/// A document's text as data; an empty or unreadable one counts as empty (it is then
/// written again whole).
pub fn doc_data(text: &str) -> SyncData {
    if text.trim().is_empty() {
        return SyncData::default();
    }
    sync::read(text).unwrap_or_default()
}

// ------------------------------------------------------------------ the providers document

/// The document listing the providers: name, address and username (2026-12-19), and the
/// password (2026-12-20, at the user's request), so a new device signs in to each provider
/// with nothing to type.
pub const PROVIDERS_DOC: &str = "providers";
pub const PROVIDERS_FORMAT: &str = "IPTViewer providers";

/// One provider as the account keeps it; `removed`: it was removed at `at`.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncProvider {
    pub name: String,
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub username: String,
    /// The provider's password; empty when this device has none (or the entry came from an
    /// app from before passwords synced). A changed password moves `at`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    /// Unix milliseconds of the last change (added, edited, password changed, or removed)
    #[serde(default)]
    pub at: i64,
    #[serde(default)]
    pub removed: bool,
}

// Never printed with its password.
impl std::fmt::Debug for SyncProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SyncProvider")
            .field("name", &self.name)
            .field("server", &self.server)
            .field("username", &self.username)
            .field("password", &if self.password.is_empty() { "" } else { "***" })
            .field("at", &self.at)
            .field("removed", &self.removed)
            .finish()
    }
}

/// The providers' text.
pub fn providers_write(list: &[SyncProvider]) -> String {
    json!({ "format": PROVIDERS_FORMAT, "version": 1, "providers": providers_normal(list.to_vec()) }).to_string()
}

/// Reads [`providers_write`]'s text; anything else counts as empty.
pub fn providers_read(text: &str) -> Vec<SyncProvider> {
    let v: Value = serde_json::from_str(text).unwrap_or(Value::Null);
    if v["format"].as_str() != Some(PROVIDERS_FORMAT) {
        return vec![];
    }
    providers_normal(serde_json::from_value(v["providers"].clone()).unwrap_or_default())
}

/// One entry per name (trimmed, not empty), in name order.
fn providers_normal(list: Vec<SyncProvider>) -> Vec<SyncProvider> {
    let mut out: Vec<SyncProvider> = vec![];
    for mut p in list {
        p.name = p.name.trim().to_string();
        if p.name.is_empty() {
            continue;
        }
        if p.removed {
            p.server.clear();
            p.username.clear();
            p.password.clear();
        }
        match out.iter_mut().find(|q| q.name == p.name) {
            Some(q) => {
                if newer_provider(&p, q) {
                    *q = p;
                }
            }
            None => out.push(p),
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// `a` wins over `b`: later, or (same time) the one with a password, so an app from before
/// passwords synced cannot wipe one; then by a fixed rule, so both sides agree.
fn newer_provider(a: &SyncProvider, b: &SyncProvider) -> bool {
    if a.at != b.at {
        return a.at > b.at;
    }
    if a.password.is_empty() != b.password.is_empty() {
        return !a.password.is_empty();
    }
    (format!("{a:?}"), &a.password) > (format!("{b:?}"), &b.password)
}

/// Joins two providers lists: per name, the newest change wins (a removal too).
pub fn providers_merge(a: &[SyncProvider], b: &[SyncProvider]) -> Vec<SyncProvider> {
    providers_normal(a.iter().chain(b.iter()).cloned().collect())
}

// ------------------------------------------------------------------ the sync, step by step

/// A document's content: lists and settings, or the providers.
#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Data(SyncData),
    Providers(Vec<SyncProvider>),
}

impl Content {
    fn from_text(&self, text: &str) -> Content {
        match self {
            Content::Data(_) => Content::Data(doc_data(text)),
            Content::Providers(_) => Content::Providers(providers_read(text)),
        }
    }
    fn merge(&self, other: &Content) -> Content {
        match (self, other) {
            (Content::Data(a), Content::Data(b)) => Content::Data(sync::merge(a, b)),
            (Content::Providers(a), Content::Providers(b)) => Content::Providers(providers_merge(a, b)),
            _ => self.clone(),
        }
    }
    fn is_empty(&self) -> bool {
        match self {
            Content::Data(d) => *d == SyncData::default(),
            Content::Providers(p) => p.is_empty(),
        }
    }
    fn text(&self) -> Result<String, String> {
        match self {
            Content::Data(d) => sync::write(d),
            Content::Providers(p) => Ok(providers_write(p)),
        }
    }
}

/// Why a sync ended badly.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fail {
    /// the saved pass no longer works: sign in again
    SignedOut,
    /// anything else (no internet, a refused save): tried again later
    Failed,
}

/// How a sync ended.
#[derive(Clone, Debug, PartialEq)]
pub struct Finish {
    /// a new short-lived pass, when it had to be renewed
    pub session: Option<Session>,
    /// each document's merged content, in the order given
    pub result: Result<Vec<(String, Content)>, Fail>,
}

/// What to do next.
#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    Send(Request),
    Done(Finish),
}

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Renew,
    Read,
    Write(Content),
}

/// One sync of several documents, driven by whoever sends the requests: [`SyncRun::start`]
/// gives the first request, and each answer given to [`SyncRun::answer`] gives the next,
/// until it is done. Each document is read, merged with this device's content and saved
/// only if nobody saved it since it was read; when someone did, it is read and merged once
/// more. A refused pass is renewed once.
#[derive(Clone, Debug)]
pub struct SyncRun {
    ep: Endpoints,
    uid: String,
    email: String,
    refresh: String,
    session: Option<Session>,
    renewed: Option<Session>,
    refused: bool,
    docs: Vec<(String, Content)>,
    out: Vec<(String, Content)>,
    conflicts: u32,
    /// the document read: its update time (None: not there)
    at: Option<String>,
    stage: Stage,
}

impl SyncRun {
    /// `session`: the short-lived pass if it is still good (else it is renewed first).
    pub fn start(ep: &Endpoints, uid: &str, email: &str, refresh_token: &str, session: Option<Session>, docs: Vec<(String, Content)>) -> (SyncRun, Next) {
        let mut r = SyncRun {
            ep: ep.clone(),
            uid: uid.into(),
            email: email.into(),
            refresh: refresh_token.into(),
            session,
            renewed: None,
            refused: false,
            docs,
            out: vec![],
            conflicts: 0,
            at: None,
            stage: Stage::Read,
        };
        let next = if r.session.is_none() { r.renew() } else { r.read() };
        (r, next)
    }

    fn renew(&mut self) -> Next {
        self.stage = Stage::Renew;
        Next::Send(renew(&self.ep, &self.refresh))
    }

    fn read(&mut self) -> Next {
        let Some((doc, _)) = self.docs.get(self.out.len()) else {
            return Next::Done(Finish { session: self.renewed.take(), result: Ok(std::mem::take(&mut self.out)) });
        };
        let s = self.session.as_ref().expect("a pass");
        self.stage = Stage::Read;
        Next::Send(read_doc(&self.ep, s, doc))
    }

    fn fail(&mut self, f: Fail) -> Next {
        let session = if f == Fail::SignedOut { None } else { self.renewed.take() };
        Next::Done(Finish { session, result: Err(f) })
    }

    /// The answer to the last request (`status` 0: no answer at all).
    pub fn answer(&mut self, status: u16, body: &str) -> Next {
        match self.stage.clone() {
            Stage::Renew => match read_renewal(status, body, &self.email) {
                Ok(s) if s.uid == self.uid => {
                    self.session = Some(s.clone());
                    self.renewed = Some(s);
                    self.read()
                }
                Ok(_) => self.fail(Fail::SignedOut),
                Err(AuthError::SignedOut | AuthError::Disabled) => self.fail(Fail::SignedOut),
                Err(_) => self.fail(Fail::Failed),
            },
            Stage::Read => match read_doc_answer(status, body) {
                Ok(doc) => {
                    let (name, local) = self.docs[self.out.len()].clone();
                    let (remote, at) = match doc {
                        Doc::Found { text, update_time } => (Some(local.from_text(&text)), Some(update_time)),
                        Doc::Missing => (None, None),
                    };
                    let merged = match &remote {
                        Some(r) => local.merge(r),
                        None => local.merge(&local),
                    };
                    let same = match &remote {
                        Some(r) => *r == merged,
                        None => merged.is_empty(),
                    };
                    if same {
                        self.out.push((name, merged));
                        self.conflicts = 0;
                        return self.read();
                    }
                    let text = match merged.text() {
                        Ok(t) if t.len() <= MAX_TEXT => t,
                        _ => return self.fail(Fail::Failed),
                    };
                    self.at = at;
                    let s = self.session.as_ref().expect("a pass");
                    let req = write_doc(&self.ep, s, &name, &text, self.at.as_deref());
                    self.stage = Stage::Write(merged);
                    Next::Send(req)
                }
                Err(e) => self.store_failed(e),
            },
            Stage::Write(merged) => match read_write_answer(status, body) {
                Ok(()) => {
                    let name = self.docs[self.out.len()].0.clone();
                    self.out.push((name, merged));
                    self.conflicts = 0;
                    self.read()
                }
                Err(e) => self.store_failed(e),
            },
        }
    }

    fn store_failed(&mut self, e: StoreError) -> Next {
        match e {
            StoreError::Conflict if self.conflicts < 1 => {
                self.conflicts += 1;
                self.read()
            }
            StoreError::Refused if !self.refused => {
                self.refused = true;
                self.renew()
            }
            StoreError::Refused => self.fail(Fail::SignedOut),
            _ => self.fail(Fail::Failed),
        }
    }
}

/// Percent-encodes everything but letters, digits and `-._~`.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session { uid: "u1".into(), email: "a@b.co".into(), id_token: "tok".into(), refresh_token: "ref".into(), expires_in: 3600 }
    }

    #[test]
    fn checks_before_sending() {
        assert_eq!(check("", "longenough"), Some(MSG_NEED_EMAIL));
        assert_eq!(check("not-an-email", "longenough"), Some(MSG_BAD_EMAIL));
        assert_eq!(check("a b@c.de", "longenough"), Some(MSG_BAD_EMAIL));
        assert_eq!(check("a@c.de", "short"), Some(MSG_WEAK));
        assert_eq!(check(" a@c.de ", "longenough"), None);
    }

    #[test]
    fn requests() {
        let e = Endpoints::at("http://127.0.0.1:1");
        let r = sign_in(&e, " a@b.co ", "p&ss word");
        assert_eq!(r.url, "http://127.0.0.1:1/v1/accounts:signInWithPassword?key=test-key");
        let b: Value = serde_json::from_str(&r.body).unwrap();
        assert_eq!(b["email"], "a@b.co");
        assert_eq!(b["password"], "p&ss word");
        assert!(!format!("{r:?}").contains("p&ss"), "never printed");
        let r = renew(&e, "a/b+c");
        assert!(r.form && r.body.ends_with("refresh_token=a%2Fb%2Bc"));
        let s = session();
        let r = read_doc(&e, &s, "settings");
        assert_eq!(r.url, "http://127.0.0.1:1/v1/projects/test-project/databases/(default)/documents/users/u1/sync/settings");
        assert_eq!(r.bearer.as_deref(), Some("tok"));
        let r = write_doc(&e, &s, "settings", "{}", Some("2026-12-19T10:00:00.123Z"));
        assert!(r.url.ends_with("?currentDocument.updateTime=2026-12-19T10%3A00%3A00.123Z"));
        assert!(write_doc(&e, &s, "settings", "{}", None).url.ends_with("?currentDocument.exists=false"));
    }

    #[test]
    fn answers() {
        let ok = r#"{"localId":"u1","email":"a@b.co","idToken":"t","refreshToken":"r","expiresIn":"3600"}"#;
        let s = read_session(200, ok).unwrap();
        assert_eq!((s.uid.as_str(), s.expires_in), ("u1", 3600));
        let err = |m: &str| format!(r#"{{"error":{{"code":400,"message":"{m}"}}}}"#);
        assert_eq!(read_session(400, &err("INVALID_LOGIN_CREDENTIALS")), Err(AuthError::Wrong));
        assert_eq!(read_session(400, &err("EMAIL_EXISTS")), Err(AuthError::EmailUsed));
        assert_eq!(read_session(400, &err("WEAK_PASSWORD : Password should be at least 6 characters")), Err(AuthError::Weak));
        assert_eq!(read_session(400, &err("TOO_MANY_ATTEMPTS_TRY_LATER : later")), Err(AuthError::TooMany));
        assert_eq!(read_session(400, &err("ADMIN_ONLY_OPERATION")), Err(AuthError::Closed));
        assert_eq!(read_session(0, ""), Err(AuthError::Network));
        assert_eq!(read_renewal(400, &err("TOKEN_EXPIRED"), "a@b.co"), Err(AuthError::SignedOut));
        let r = read_renewal(200, r#"{"user_id":"u1","id_token":"t2","refresh_token":"r2","expires_in":"3600"}"#, "a@b.co").unwrap();
        assert_eq!((r.id_token.as_str(), r.email.as_str()), ("t2", "a@b.co"));
        assert_eq!(read_reset(400, &err("EMAIL_NOT_FOUND")), Ok(()));

        let doc = r#"{"name":"x","fields":{"data":{"stringValue":"hello"}},"updateTime":"2026-12-19T10:00:00Z"}"#;
        assert_eq!(read_doc_answer(200, doc), Ok(Doc::Found { text: "hello".into(), update_time: "2026-12-19T10:00:00Z".into() }));
        assert_eq!(read_doc_answer(404, "{}"), Ok(Doc::Missing));
        assert_eq!(read_doc_answer(403, "{}"), Err(StoreError::Refused));
        assert_eq!(read_write_answer(400, r#"{"error":{"status":"FAILED_PRECONDITION"}}"#), Err(StoreError::Conflict));
        assert_eq!(read_write_answer(409, "{}"), Err(StoreError::Conflict));
        assert_eq!(read_write_answer(200, "{}"), Ok(()));
    }

    fn prov(name: &str, server: &str, at: i64, removed: bool) -> SyncProvider {
        SyncProvider { name: name.into(), server: server.into(), username: "viewer".into(), at, removed, ..Default::default() }
    }

    fn with_pw(mut p: SyncProvider, pw: &str) -> SyncProvider {
        p.password = pw.into();
        p
    }

    #[test]
    fn providers_merge_newest_wins() {
        let a = vec![prov("Home", "http://a.example", 10, false), prov("Flat", "http://f.example", 5, false)];
        let b = vec![prov("Home", "http://b.example", 20, false), prov("Flat", "", 9, true), prov(" Cabin ", "http://c.example", 1, false)];
        let m = providers_merge(&a, &b);
        assert_eq!(m, providers_merge(&b, &a), "the same both ways");
        assert_eq!(m.iter().map(|p| (p.name.as_str(), p.server.as_str(), p.removed)).collect::<Vec<_>>(), [("Cabin", "http://c.example", false), ("Flat", "", true), ("Home", "http://b.example", false)]);
        let text = providers_write(&m);
        assert!(!text.contains("password"), "no password field when none is known");
        assert_eq!(providers_read(&text), m);
        assert!(providers_read("{}").is_empty());
    }

    /// Passwords sync with the providers (2026-12-20).
    #[test]
    fn providers_carry_their_passwords() {
        // the newest change wins, its password with it
        let a = vec![with_pw(prov("Home", "http://a.example", 10, false), "old")];
        let b = vec![with_pw(prov("Home", "http://a.example", 20, false), "new")];
        let m = providers_merge(&a, &b);
        assert_eq!(m, providers_merge(&b, &a));
        assert_eq!(m[0].password, "new");
        // the password goes into the text and comes back
        let text = providers_write(&m);
        assert!(text.contains("\"password\":\"new\""));
        assert_eq!(providers_read(&text), m);
        // at the same time, the copy with a password wins (an app from before passwords synced)
        let bare = vec![prov("Home", "http://a.example", 20, false)];
        assert_eq!(providers_merge(&bare, &b)[0].password, "new");
        assert_eq!(providers_merge(&b, &bare)[0].password, "new");
        // two passwords at the same time: both sides agree
        let c = vec![with_pw(prov("Home", "http://a.example", 20, false), "other")];
        assert_eq!(providers_merge(&b, &c), providers_merge(&c, &b));
        // a removal clears it
        let gone = vec![prov("Home", "", 30, true)];
        let m = providers_merge(&b, &gone);
        assert!(m[0].removed && m[0].password.is_empty());
        assert!(!providers_write(&m).contains("new"));
        // never printed
        assert!(!format!("{:?}", b[0]).contains("new"));
    }

    fn doc_answer(text: &str, at: &str) -> String {
        json!({ "fields": { "data": { "stringValue": text } }, "updateTime": at }).to_string()
    }

    #[test]
    fn a_sync_step_by_step() {
        let e = Endpoints::at("http://127.0.0.1:1");
        let local = vec![prov("Home", "http://a.example", 10, false)];
        // no pass yet: renewed first
        let (mut run, next) = SyncRun::start(&e, "u1", "a@b.co", "ref", None, vec![(PROVIDERS_DOC.into(), Content::Providers(local.clone()))]);
        assert!(matches!(&next, Next::Send(r) if r.url.contains("/v1/token")));
        let next = run.answer(200, r#"{"user_id":"u1","id_token":"t","refresh_token":"ref","expires_in":"3600"}"#);
        assert!(matches!(&next, Next::Send(r) if r.method == "GET"));
        // the document has another provider: merged, then saved on its update time
        let remote = vec![prov("Flat", "http://f.example", 3, false)];
        let next = run.answer(200, &doc_answer(&providers_write(&remote), "T1"));
        let Next::Send(w) = next else { panic!() };
        assert!(w.method == "PATCH" && w.url.ends_with("updateTime=T1"));
        // another device saved first: read and merged again
        let next = run.answer(400, r#"{"error":{"status":"FAILED_PRECONDITION"}}"#);
        assert!(matches!(&next, Next::Send(r) if r.method == "GET"));
        let next = run.answer(200, &doc_answer(&providers_write(&remote), "T2"));
        let Next::Send(w) = next else { panic!() };
        assert!(w.url.ends_with("updateTime=T2"));
        let Next::Done(f) = run.answer(200, "{}") else { panic!() };
        assert!(f.session.is_some(), "the renewed pass comes back");
        let Ok(docs) = f.result else { panic!() };
        assert_eq!(docs[0].1, Content::Providers(providers_merge(&local, &remote)));

        // nothing new: no save; a refused pass is renewed once, then it is signed out
        let s = Session { uid: "u1".into(), email: "a@b.co".into(), id_token: "t".into(), refresh_token: "ref".into(), expires_in: 3600 };
        let (mut run, _) = SyncRun::start(&e, "u1", "a@b.co", "ref", Some(s.clone()), vec![(PROVIDERS_DOC.into(), Content::Providers(local.clone()))]);
        let Next::Done(f) = run.answer(200, &doc_answer(&providers_write(&local), "T1")) else { panic!("no save needed") };
        assert!(f.result.is_ok() && f.session.is_none());
        let (mut run, _) = SyncRun::start(&e, "u1", "a@b.co", "ref", Some(s), vec![(SETTINGS_DOC.into(), Content::Data(SyncData::default()))]);
        assert!(matches!(run.answer(403, "{}"), Next::Send(r) if r.url.contains("/v1/token")));
        assert!(matches!(run.answer(400, r#"{"error":{"message":"TOKEN_EXPIRED"}}"#), Next::Done(Finish { result: Err(Fail::SignedOut), .. })));
    }

    #[test]
    fn documents() {
        assert_eq!(provider_doc(" Home "), provider_doc("Home"));
        assert_ne!(provider_doc("Home"), provider_doc("home"));
        assert!(provider_doc("Home").starts_with("p-") && provider_doc("Home").len() == 18);
        let d = SyncData { settings: vec![crate::sync::SyncSetting { key: "audio".into(), value: "English".into(), at: 1 }], removed: vec![crate::sync::Removed { kind: "movie".into(), key: "x".into(), at: 2 }], ..Default::default() };
        assert!(provider_part(&d).settings.is_empty() && provider_part(&d).removed.len() == 1);
        assert!(settings_part(&d).removed.is_empty() && settings_part(&d).settings.len() == 1);
        assert_eq!(doc_data(""), SyncData::default());
        assert_eq!(doc_data(&crate::sync::write(&d).unwrap()), d);
    }
}
