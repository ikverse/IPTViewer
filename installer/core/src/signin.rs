//! Signing in to the user's own Samsung account, for the certificate.
//!
//! The installer opens Samsung's sign-in page in the browser (the same page and client Tizen
//! Studio uses). The user types their Samsung password there, on Samsung's site; this code never
//! sees it. When they are done, Samsung's page sends a short-lived permission (a token) to a
//! small listener on this device at http://localhost:4794, which only this device can reach.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::text::{form_decode, form_fields};
use crate::{Error, Kind, Result};

const SIGN_IN_GATE: &str = "https://account.samsung.com/accounts/be1dce529476c1a6d407c4c7578c31bd/signInGate";
/// Tizen Studio's client ID: Samsung's certificate service accepts its tokens.
const CLIENT_ID: &str = "v285zxnl3h";
const PORT: u16 = 4794;
const CALLBACK: &str = "/signin/callback";

/// What Samsung's sign-in hands back.
#[derive(Clone)]
pub struct SamsungAccount {
    pub access_token: String,
    pub user_id: String,
    /// The account's email, which Samsung's distributor certificate carries.
    pub email: String,
}

impl std::fmt::Debug for SamsungAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SamsungAccount { .. }") // never print the token
    }
}

pub struct SignIn {
    v4: TcpListener,
    v6: Option<TcpListener>,
    state: String,
}

impl SignIn {
    /// Starts the listener. Fails when another program (another installer) holds the port.
    pub fn start() -> Result<SignIn> {
        let v4 = TcpListener::bind(("127.0.0.1", PORT))
            .map_err(|e| Error::new(Kind::Other, format!("port {PORT} is in use by another program (is another installer open?): {e}")))?;
        v4.set_nonblocking(true)?;
        // a browser may turn "localhost" into ::1
        let v6 = TcpListener::bind(("::1", PORT)).ok();
        if let Some(l) = &v6 {
            l.set_nonblocking(true)?;
        }
        let state = format!("{:032x}", rand::random::<u128>());
        Ok(SignIn { v4, v6, state })
    }

    /// The page to open in the browser.
    pub fn url(&self) -> String {
        let redirect = format!("http://localhost:{PORT}{CALLBACK}");
        format!(
            "{SIGN_IN_GATE}?locale=&clientId={CLIENT_ID}&redirect_uri={}&state={}&tokenType=TOKEN",
            component(&redirect),
            self.state
        )
    }

    /// Waits for Samsung's page to hand over the token. Stops when `cancel` is set or after
    /// `timeout`.
    pub fn wait(self, cancel: &AtomicBool, timeout: Duration) -> Result<SamsungAccount> {
        let started = Instant::now();
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(Error::new(Kind::SignInCancelled, "sign-in stopped"));
            }
            if started.elapsed() > timeout {
                return Err(Error::new(Kind::SignInCancelled, "sign-in took too long"));
            }
            for l in std::iter::once(&self.v4).chain(self.v6.iter()) {
                if let Ok((stream, _)) = l.accept() {
                    if let Some(account) = self.handle(stream) {
                        return Ok(account);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }

    /// One browser request. Returns the account when it carries the token.
    fn handle(&self, mut stream: TcpStream) -> Option<SamsungAccount> {
        stream.set_nonblocking(false).ok()?;
        stream.set_read_timeout(Some(Duration::from_secs(10))).ok()?;
        let (head, body) = read_request(&mut stream)?;
        let first = head.lines().next().unwrap_or_default().to_string();
        let mut parts = first.split_whitespace();
        let method = parts.next().unwrap_or_default();
        let target = parts.next().unwrap_or_default();

        let mut fields = form_fields(&body);
        if let Some((_, q)) = target.split_once('?') {
            fields.extend(form_fields(q));
        }
        let get = |k: &str| fields.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());

        if let Some(state) = get("state") {
            if state != self.state {
                respond(&mut stream, 400, "This sign-in is from an older attempt. Go back to IPTViewer Installer and sign in again.");
                return None;
            }
        }
        let Some(code) = get("code") else {
            if method == "GET" {
                respond(&mut stream, 200, "Waiting for Samsung's sign-in…");
            } else {
                respond(&mut stream, 400, "Samsung's answer was not understood.");
            }
            return None;
        };
        let account = parse_code(&code);
        match &account {
            Some(_) => respond(&mut stream, 200, "Signed in. You can close this tab and go back to IPTViewer Installer."),
            None => respond(&mut stream, 400, "Samsung's answer had no sign-in in it. Go back to IPTViewer Installer and try again."),
        }
        account
    }
}

/// A query value: everything but letters, digits and -_.~ percent-encoded.
fn component(s: &str) -> String {
    s.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// The "code" Samsung sends is JSON (sometimes still URL-encoded) with the token and user ID.
fn parse_code(code: &str) -> Option<SamsungAccount> {
    let text = if code.trim_start().starts_with('{') { code.to_string() } else { form_decode(code) };
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    let s = |keys: &[&str]| keys.iter().find_map(|k| v.get(*k).and_then(|x| x.as_str()).map(str::to_string)).unwrap_or_default();
    let access_token = s(&["access_token", "accessToken"]);
    let user_id = s(&["userId", "user_id"]);
    if access_token.is_empty() || user_id.is_empty() {
        return None;
    }
    Some(SamsungAccount { access_token, user_id, email: s(&["inputEmailID", "email"]) })
}

fn read_request(stream: &mut TcpStream) -> Option<(String, String)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    let head_end = loop {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        if buf.len() > 64 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let len = head
        .lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")).map(|(_, v)| v.trim().parse::<usize>().unwrap_or(0)))
        .unwrap_or(0)
        .min(1 << 20);
    while buf.len() < head_end + len {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let body = String::from_utf8_lossy(&buf[head_end..buf.len().min(head_end + len)]).into_owned();
    Some((head, body))
}

fn respond(stream: &mut TcpStream, status: u16, message: &str) {
    let html = format!(
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><title>IPTViewer Installer</title></head>\
<body style=\"background:#0B0B0F;color:#F4F2EE;font:600 22px system-ui,sans-serif;display:flex;align-items:center;justify-content:center;height:90vh;margin:0\">\
<p style=\"max-width:640px;text-align:center\">{message}</p></body></html>"
    );
    let reason = if status == 200 { "OK" } else { "Bad Request" };
    let resp = format!("HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}", html.len());
    stream.write_all(resp.as_bytes()).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_code() {
        let a = parse_code("%7B%22access_token%22%3A%22t%22%2C%22userId%22%3A%22u%22%2C%22inputEmailID%22%3A%22e%40x%22%7D").unwrap();
        assert_eq!((a.access_token.as_str(), a.user_id.as_str(), a.email.as_str()), ("t", "u", "e@x"));
        assert!(parse_code("{\"userId\":\"u\"}").is_none());
    }

    #[test]
    fn link_has_the_callback() {
        let s = SignIn { v4: TcpListener::bind("127.0.0.1:0").unwrap(), v6: None, state: "abc".into() };
        let url = s.url();
        assert!(url.contains("clientId=v285zxnl3h"));
        assert!(url.contains("redirect_uri=http%3A%2F%2Flocalhost%3A4794%2Fsignin%2Fcallback"));
        assert!(url.ends_with("&state=abc&tokenType=TOKEN"));
    }
}
