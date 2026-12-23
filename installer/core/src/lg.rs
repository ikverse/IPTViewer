//! LG TVs (webOS) in Developer Mode: finding them, getting the TV's key, and installing, opening
//! and removing the app, and keeping the developer-mode session alive.
//!
//! How LG's developer mode works (the same steps LG's own tool, `@webos-tools/cli`, takes):
//! - The Developer Mode app on the TV opens an SSH port (9922, user `prisoner`). With its
//!   "Key Server" switch on it also hands out the SSH key at `http://<tv>:9991/webos_rsa`. That
//!   key is locked with the 6-character passphrase the app shows on the TV.
//! - Everything else is a command over SSH. The TV's developer shell has no file transfer of its
//!   own, so the app file is sent into `cat > file`, and the TV's install service is asked to
//!   install it (`luna-send-pub ... luna://com.webos.appInstallService/dev/install`).
//! - The developer-mode session runs out. LG's site extends it when asked with the session token
//!   that the TV keeps in `/var/luna/preferences/devmode_enabled`.
//!
//! SSH is done by Windows' own OpenSSH programs (`ssh.exe`, `ssh-keygen.exe`, part of Windows 10
//! and 11), run hidden. Nothing is downloaded.
//!
//! Untested on a TV so far: every command below was taken from the source of LG's tool
//! (webos-tools/cli: lib/install.js, lib/launch.js, lib/base/novacom.js, lib/base/luna.js,
//! files/conf/command-service.json, files/conf/config.json) and from webosbrew's
//! dev-manager-desktop (the session token and LG's session addresses), but none has run against
//! a real TV from this code yet. The places that most need a real TV are marked "Unproven".

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::http;

/// The app this installer puts on the TV (lg/appinfo.json).
pub const APP_ID: &str = "com.iptviewer.tv";

/// The TV's developer SSH port and the user it accepts (files/conf/config.json in LG's tool).
pub const SSH_PORT: u16 = 9922;
pub const SSH_USER: &str = "prisoner";
/// The Developer Mode app's Key Server.
pub const KEY_PORT: u16 = 9991;

/// Where LG's tool puts the app file on the TV before installing it.
const TV_TEMP_DIR: &str = "/media/developer/temp";
/// The TV's command for calling its services, as the developer user.
const LUNA_SEND: &str = "/usr/bin/luna-send-pub";
/// The file on the TV that holds the developer-mode session token.
const TOKEN_FILE: &str = "/var/luna/preferences/devmode_enabled";
const LG_CHECK_SESSION: &str = "https://developer.lge.com/secure/CheckDevModeSession.dev";
const LG_RESET_SESSION: &str = "https://developer.lge.com/secure/ResetDevModeSession.dev";

/// What went wrong, in a form the installer screens can turn into plain words and a next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Nothing answers at the TV's address, or the connection dropped.
    TvNotReachable,
    /// The TV is there but its developer port is closed: Developer Mode is off, or its session
    /// ran out.
    DevModeOff,
    /// The Developer Mode app's Key Server switch is off, so the TV does not hand out its key.
    KeyServerOff,
    /// The passphrase did not unlock the TV's key.
    WrongPassphrase,
    /// The TV no longer accepts the saved key (Developer Mode was turned off and on again, which
    /// makes a new key).
    KeyRefused,
    /// Windows' ssh will not use the saved key file because other users of this PC can read it.
    KeyFileUnsafe,
    /// Windows' OpenSSH Client (ssh.exe, ssh-keygen.exe) is not on this PC.
    NoSsh,
    /// The TV has no room for the app.
    NoSpace,
    /// The TV refused the install or the removal for another reason (its message is in the detail).
    InstallRefused,
    /// The TV did not open the app.
    LaunchRefused,
    /// The TV gave no session token, or LG's site did not accept it.
    SessionRefused,
    /// No internet connection, or LG's site did not answer.
    Network,
    /// The key or another saved file is damaged.
    BadFile,
    /// Anything else.
    Other,
}

#[derive(Debug, Clone)]
pub struct Error {
    pub kind: Kind,
    /// Technical detail, for the "Details" line. Never holds the passphrase.
    pub detail: String,
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn new(kind: Kind, detail: impl Into<String>) -> Error {
        Error { kind, detail: detail.into() }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.kind, self.detail)
    }
}

impl std::error::Error for Error {}

// ---------------------------------------------------------------------------------------------
// Finding TVs
// ---------------------------------------------------------------------------------------------

/// An LG TV on the home network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TvInfo {
    pub ip: String,
    /// The name set on the TV, e.g. "[LG] webOS TV OLED55C1"; "LG TV" when it gave none.
    pub name: String,
    /// e.g. "OLED55C14LB" ("" when unknown).
    pub model: String,
    /// The developer SSH port (9922) answers: Developer Mode is on.
    pub developer_mode: bool,
    /// The Key Server (9991) answers: the TV hands out its key.
    pub key_server: bool,
}

fn port_open(ip: &str, port: u16, wait: Duration) -> bool {
    let Ok(mut addrs) = (ip, port).to_socket_addrs() else { return false };
    addrs.next().is_some_and(|a| TcpStream::connect_timeout(&a, wait).is_ok())
}

/// Checks one address (a typed one, or one from the list again): is Developer Mode on, is the
/// Key Server on. Always answers; a TV that is off simply shows both as false.
pub fn probe(ip: &str) -> TvInfo {
    let ip = ip.trim();
    let wait = Duration::from_millis(1500);
    TvInfo {
        ip: ip.to_string(),
        name: "LG TV".into(),
        model: String::new(),
        developer_mode: port_open(ip, SSH_PORT, wait),
        key_server: port_open(ip, KEY_PORT, wait),
    }
}

/// The search question sent to the whole home network (SSDP). LG TVs answer the first one; the
/// others catch TVs that only answer the general questions, and are filtered by [`is_lg_answer`].
const SSDP_TARGETS: &[&str] = &["urn:lge-com:service:webos-second-screen:1", "urn:dial-multiscreen-org:service:dial:1", "upnp:rootdevice"];

fn ssdp_question(target: &str) -> String {
    format!("M-SEARCH * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nMAN: \"ssdp:discover\"\r\nMX: 2\r\nST: {target}\r\n\r\n")
}

/// What one SSDP answer says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct SsdpAnswer {
    /// The address of the TV's description page ("" when none).
    location: String,
    /// The name some LG TVs put straight into the answer ("" when none).
    name: String,
}

/// True when an SSDP answer comes from an LG webOS TV.
fn is_lg_answer(text: &str) -> bool {
    let low = text.to_lowercase();
    low.contains("urn:lge-com:") || low.contains("webos") || low.contains("lge.com") || low.lines().any(|l| l.starts_with("server:") && l.contains("lg"))
}

/// Reads the header lines of an SSDP answer; None when it is not from an LG TV.
fn parse_ssdp(text: &str) -> Option<SsdpAnswer> {
    if !is_lg_answer(text) {
        return None;
    }
    let mut a = SsdpAnswer::default();
    for line in text.lines() {
        let Some((key, value)) = line.split_once(':') else { continue };
        let value = value.trim();
        match key.trim().to_lowercase().as_str() {
            "location" => a.location = value.to_string(),
            // "DLNADeviceName.lge.com: %5bLG%5d%20webOS%20TV%20OLED55C1"
            "dlnadevicename.lge.com" => a.name = crate::text::form_decode(&value.replace('+', "%2B")).trim().to_string(),
            _ => {}
        }
    }
    Some(a)
}

/// The text between `<tag>` and `</tag>` in a TV's description page.
fn xml_value(xml: &str, tag: &str) -> Option<String> {
    let open = format!("<{tag}>");
    let start = xml.find(&open)? + open.len();
    let end = xml[start..].find(&format!("</{tag}>"))? + start;
    let v = xml[start..end].replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'");
    let v = v.trim();
    if v.is_empty() { None } else { Some(v.to_string()) }
}

/// (name, model) from a TV's description page.
fn parse_description(xml: &str) -> (Option<String>, Option<String>) {
    (xml_value(xml, "friendlyName"), xml_value(xml, "modelNumber").or_else(|| xml_value(xml, "modelName")))
}

/// The host part of "http://192.168.1.50:1754/path".
fn host_of(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("http://")?;
    let host = rest.split(['/', '?']).next()?;
    Some(host.rsplit_once(':').map_or(host, |(h, _)| h))
}

/// Asks the home network for LG TVs and collects the answers for about three seconds.
fn ssdp_search(me: Ipv4Addr) -> Vec<(Ipv4Addr, SsdpAnswer)> {
    let mut found: Vec<(Ipv4Addr, SsdpAnswer)> = Vec::new();
    // bound to this PC's home-network address so the question leaves on the right network
    let Ok(sock) = UdpSocket::bind(SocketAddr::new(IpAddr::V4(me), 0)) else { return found };
    sock.set_read_timeout(Some(Duration::from_millis(250))).ok();
    let everyone = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(239, 255, 255, 250)), 1900);
    let started = Instant::now();
    let mut asked = 0;
    let mut buf = [0u8; 4096];
    while started.elapsed() < Duration::from_millis(3200) {
        // ask twice, a second apart: a single UDP question is easily lost on Wi-Fi
        if asked < 2 && started.elapsed() >= Duration::from_millis(1000 * asked as u64) {
            for target in SSDP_TARGETS {
                sock.send_to(ssdp_question(target).as_bytes(), everyone).ok();
            }
            asked += 1;
        }
        let Ok((n, from)) = sock.recv_from(&mut buf) else { continue };
        let IpAddr::V4(ip) = from.ip() else { continue };
        let Some(answer) = parse_ssdp(&String::from_utf8_lossy(&buf[..n])) else { continue };
        match found.iter_mut().find(|(i, _)| *i == ip) {
            Some((_, old)) => {
                if old.location.is_empty() {
                    old.location = answer.location;
                }
                if old.name.is_empty() {
                    old.name = answer.name;
                }
            }
            None => found.push((ip, answer)),
        }
    }
    found
}

/// Looks for LG TVs on this device's part of the network: asks for them by name (SSDP, which
/// also finds TVs with Developer Mode off) and checks the 254 neighbouring addresses for the
/// developer port (which finds a TV in Developer Mode even when it does not answer SSDP).
/// `progress` gets (addresses checked, 254). Takes a few seconds.
///
/// Unproven: which SSDP questions a given LG model answers, and what its description page holds.
pub fn discover(mut progress: impl FnMut(usize, usize) + Send) -> Vec<TvInfo> {
    let Some(me) = crate::tv::local_ip() else { return Vec::new() };
    let ssdp = std::thread::spawn(move || ssdp_search(me));

    let [a, b, c, _] = me.octets();
    let candidates: Vec<Ipv4Addr> = (1..=254u8).map(|d| Ipv4Addr::new(a, b, c, d)).filter(|ip| *ip != me).collect();
    let total = candidates.len();
    let queue = Arc::new(Mutex::new(candidates));
    let open = Arc::new(Mutex::new(Vec::new()));
    let checked = Arc::new(Mutex::new(0usize));
    let (tx, rx) = mpsc::channel::<usize>();
    let workers: Vec<_> = (0..48)
        .map(|_| {
            let (queue, open, checked, tx) = (queue.clone(), open.clone(), checked.clone(), tx.clone());
            std::thread::spawn(move || {
                loop {
                    let Some(ip) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop() else { break };
                    let addr = SocketAddr::new(IpAddr::V4(ip), SSH_PORT);
                    if TcpStream::connect_timeout(&addr, Duration::from_millis(600)).is_ok() {
                        open.lock().unwrap_or_else(|e| e.into_inner()).push(ip);
                    }
                    let mut n = checked.lock().unwrap_or_else(|e| e.into_inner());
                    *n += 1;
                    tx.send(*n).ok();
                }
            })
        })
        .collect();
    drop(tx);
    for n in rx {
        progress(n, total);
    }
    for w in workers {
        w.join().ok();
    }

    let answers = ssdp.join().unwrap_or_default();
    let mut ips: Vec<Ipv4Addr> = open.lock().unwrap_or_else(|e| e.into_inner()).clone();
    ips.extend(answers.iter().map(|(ip, _)| *ip));
    ips.sort();
    ips.dedup();

    let agent = http::agent(Duration::from_secs(2));
    let mut found: Vec<TvInfo> = ips
        .iter()
        .map(|ip| {
            let mut tv = probe(&ip.to_string());
            if let Some((_, answer)) = answers.iter().find(|(i, _)| i == ip) {
                if !answer.name.is_empty() {
                    tv.name = answer.name.clone();
                }
                // only the TV's own page is read, never an address elsewhere that an answer names
                if host_of(&answer.location) == Some(tv.ip.as_str()) {
                    if let Ok((200, body)) = http::get(&agent, &answer.location, 1 << 20) {
                        let (name, model) = parse_description(&String::from_utf8_lossy(&body));
                        if let Some(name) = name {
                            tv.name = name;
                        }
                        tv.model = model.unwrap_or_default();
                    }
                }
            }
            tv
        })
        .collect();
    found.sort_by(|x, y| x.name.cmp(&y.name).then(x.ip.cmp(&y.ip)));
    found
}

// ---------------------------------------------------------------------------------------------
// Windows' OpenSSH programs, run hidden
// ---------------------------------------------------------------------------------------------

/// Where an OpenSSH program is: Windows' own copy first, then anywhere on the PATH.
fn openssh(name: &str) -> Result<PathBuf> {
    let exe = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        // Sysnative is how a 32-bit program reaches the real System32
        for folder in ["System32", "Sysnative"] {
            let p = root.join(folder).join("OpenSSH").join(&exe);
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            let p = dir.join(&exe);
            if p.is_file() {
                return Ok(p);
            }
        }
    }
    Err(Error::new(Kind::NoSsh, format!("{exe} was not found in Windows' OpenSSH folder or on the PATH")))
}

/// No console window flashes up when the program starts.
fn hidden(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// What a started program is given to read.
enum Feed<'a> {
    /// Nothing: its input is closed at once.
    Nothing,
    /// Its input stays open until we stop it (the TV's `luna-send-pub -i` ends when it closes).
    Open,
    /// These bytes, then its input is closed.
    Bytes(&'a [u8]),
}

struct Finished {
    /// The program's exit code (None when it was stopped).
    code: Option<i32>,
    out: String,
    err: String,
    timed_out: bool,
    /// `on_line` asked to stop before the program ended by itself.
    stopped: bool,
}

enum Msg {
    Out(Vec<u8>),
    OutEnd,
    Sent(usize),
}

fn wait_until(child: &mut Child, deadline: Instant) -> Option<i32> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code(),
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(40)),
            _ => {
                child.kill().ok();
                child.wait().ok();
                return None;
            }
        }
    }
}

/// Runs a program hidden and waits for it, at most `timeout`. `progress` gets (bytes fed, total);
/// `on_line` sees each line it prints and returns true to stop it early.
fn exec(
    mut cmd: Command,
    feed: Feed,
    timeout: Duration,
    progress: &mut dyn FnMut(usize, usize),
    on_line: &mut dyn FnMut(&str) -> bool,
) -> std::io::Result<Finished> {
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    hidden(&mut cmd);
    let mut child = cmd.spawn()?;
    let mut stdin = child.stdin.take();
    let mut stdout = child.stdout.take().expect("stdout is piped");
    let mut stderr = child.stderr.take().expect("stderr is piped");
    let deadline = Instant::now() + timeout;
    let (tx, rx) = mpsc::channel::<Msg>();

    std::thread::scope(|s| {
        let err_reader = s.spawn(move || {
            let mut all = Vec::new();
            stderr.read_to_end(&mut all).ok();
            String::from_utf8_lossy(&all).into_owned()
        });
        let tx_out = tx.clone();
        s.spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match stdout.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if tx_out.send(Msg::Out(buf[..n].to_vec())).is_err() {
                            break;
                        }
                    }
                }
            }
            tx_out.send(Msg::OutEnd).ok();
        });
        let mut held = None;
        let mut total = 0;
        match feed {
            Feed::Nothing => drop(stdin.take()),
            Feed::Open => held = stdin.take(),
            Feed::Bytes(data) => {
                total = data.len();
                let pipe = stdin.take();
                let tx_in = tx.clone();
                s.spawn(move || {
                    let Some(mut pipe) = pipe else { return };
                    let mut sent = 0;
                    for piece in data.chunks(32 * 1024) {
                        if pipe.write_all(piece).is_err() {
                            return;
                        }
                        sent += piece.len();
                        tx_in.send(Msg::Sent(sent)).ok();
                    }
                    pipe.flush().ok();
                    // dropping the pipe here is the end of the file for the program
                });
            }
        }
        drop(tx);

        let mut out = String::new();
        let mut pending: Vec<u8> = Vec::new();
        let (mut timed_out, mut stopped) = (false, false);
        'reading: loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(Msg::Out(bytes)) => {
                    for b in bytes {
                        if b == b'\n' {
                            let line = String::from_utf8_lossy(&pending).into_owned();
                            pending.clear();
                            out.push_str(&line);
                            out.push('\n');
                            if !line.trim().is_empty() && on_line(line.trim()) {
                                stopped = true;
                                break 'reading;
                            }
                        } else {
                            pending.push(b);
                        }
                    }
                }
                Ok(Msg::Sent(n)) => progress(n, total),
                Ok(Msg::OutEnd) | Err(RecvTimeoutError::Disconnected) => break,
                Err(RecvTimeoutError::Timeout) => {
                    timed_out = true;
                    break;
                }
            }
        }
        if !pending.is_empty() && !stopped {
            let line = String::from_utf8_lossy(&pending).into_owned();
            out.push_str(&line);
            if !line.trim().is_empty() {
                on_line(line.trim());
            }
        }
        let code = if timed_out {
            child.kill().ok();
            child.wait().ok();
            None
        } else if stopped {
            // closing its input lets it end by itself; give it a moment, then stop it
            drop(held.take());
            wait_until(&mut child, Instant::now() + Duration::from_secs(2));
            None
        } else {
            wait_until(&mut child, deadline.max(Instant::now() + Duration::from_secs(5)))
        };
        drop(held);
        let err = err_reader.join().unwrap_or_default();
        Ok(Finished { code, out, err, timed_out, stopped })
    })
}

// ---------------------------------------------------------------------------------------------
// The TV's key
// ---------------------------------------------------------------------------------------------

/// The saved keys, one per TV, unlocked: `%APPDATA%\IPTViewer Installer\lg\<address>.key`.
pub struct Keys {
    dir: PathBuf,
}

impl Keys {
    pub fn new(dir: impl Into<PathBuf>) -> Keys {
        Keys { dir: dir.into() }
    }

    /// The key file for the TV at `ip`.
    pub fn path(&self, ip: &str) -> PathBuf {
        let safe: String = ip.trim().chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
        self.dir.join(format!("{safe}.key"))
    }

    pub fn has(&self, ip: &str) -> bool {
        self.path(ip).is_file()
    }

    /// Forgets a key the TV no longer accepts.
    pub fn forget(&self, ip: &str) {
        std::fs::remove_file(self.path(ip)).ok();
    }

    /// Fetches the TV's key from its Key Server, unlocks it with the passphrase shown on the TV
    /// and saves it. The passphrase is used for that only: it is not kept, saved or logged.
    pub fn fetch(&self, ip: &str, passphrase: &str) -> Result<PathBuf> {
        let passphrase = passphrase.trim();
        if passphrase.is_empty() || !passphrase.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::new(Kind::WrongPassphrase, "the passphrase is 6 letters and digits"));
        }
        let locked = download_key(ip)?;
        std::fs::create_dir_all(&self.dir).map_err(|e| Error::new(Kind::BadFile, format!("could not make {}: {e}", self.dir.display())))?;
        let path = self.path(ip);
        let fresh = path.with_extension("key.new");
        std::fs::write(&fresh, &locked).map_err(|e| Error::new(Kind::BadFile, format!("could not write {}: {e}", fresh.display())))?;
        let unlocked = unlock_key(&fresh, passphrase).and_then(|()| {
            std::fs::remove_file(&path).ok();
            std::fs::rename(&fresh, &path).map_err(|e| Error::new(Kind::BadFile, format!("could not save {}: {e}", path.display())))
        });
        if unlocked.is_err() {
            std::fs::remove_file(&fresh).ok();
        }
        unlocked.map(|()| path)
    }
}

/// The TV's key, still locked, from `http://<tv>:9991/webos_rsa` (lib/base/novacom.js in LG's tool).
fn download_key(ip: &str) -> Result<Vec<u8>> {
    let url = format!("http://{ip}:{KEY_PORT}/webos_rsa");
    let agent = http::agent(Duration::from_secs(8));
    let (status, body) = http::get(&agent, &url, 64 * 1024).map_err(|e| Error::new(Kind::KeyServerOff, format!("the TV's Key Server did not answer: {}", e.detail)))?;
    if status != 200 {
        return Err(Error::new(Kind::KeyServerOff, format!("the TV's Key Server answered {status}")));
    }
    if !String::from_utf8_lossy(&body).contains("PRIVATE KEY") {
        return Err(Error::new(Kind::BadFile, "what the TV's Key Server sent is not a key"));
    }
    Ok(body)
}

/// Takes the passphrase off a key file, in place: `ssh-keygen -p -P <passphrase> -N "" -f <file>`.
/// The TV's key is an old-style locked RSA key; ssh-keygen rewrites it unlocked.
pub fn unlock_key(file: &Path, passphrase: &str) -> Result<()> {
    let mut cmd = Command::new(openssh("ssh-keygen")?);
    cmd.arg("-p").arg("-P").arg(passphrase).arg("-N").arg("").arg("-f").arg(file);
    let done = exec(cmd, Feed::Nothing, Duration::from_secs(30), &mut |_, _| {}, &mut |_| false)
        .map_err(|e| Error::new(Kind::NoSsh, format!("could not start ssh-keygen: {e}")))?;
    if done.code == Some(0) {
        return Ok(());
    }
    // ssh-keygen does not repeat the passphrase, but nothing that could hold it leaves here
    let said = format!("{} {}", done.err.trim(), done.out.trim()).replace(passphrase, "******");
    Err(keygen_error(&said, done.timed_out))
}

/// Plain kinds for what ssh-keygen says when it cannot unlock a key.
fn keygen_error(said: &str, timed_out: bool) -> Error {
    let low = said.to_lowercase();
    let kind = if timed_out {
        Kind::Other
    } else if low.contains("incorrect passphrase") || low.contains("bad passphrase") {
        Kind::WrongPassphrase
    } else if low.contains("bad permissions") || low.contains("unprotected private key") || low.contains("permission denied") {
        Kind::KeyFileUnsafe
    } else {
        Kind::BadFile
    };
    Error::new(kind, if timed_out { "ssh-keygen did not finish".to_string() } else { format!("ssh-keygen: {}", one_line(said)) })
}

fn one_line(text: &str) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(3)..].join(" / ")
}

// ---------------------------------------------------------------------------------------------
// Commands on the TV
// ---------------------------------------------------------------------------------------------

/// Where an install is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Sending the file: 0.0 to 1.0.
    Sending(f32),
    /// The TV is installing it (LG's install service gives no percentage).
    Installing,
}

/// One TV and the key it accepts.
#[derive(Debug, Clone)]
pub struct Tv {
    pub ip: String,
    key: PathBuf,
}

/// The ssh options for a TV: no questions asked on screen, the saved key only, and the old
/// `ssh-rsa` signatures and key exchanges that webOS's SSH server still uses. The TV's own
/// identity is not remembered (it changes whenever Developer Mode is set up again).
fn ssh_args(ip: &str, key: &Path, remote: &str) -> Vec<String> {
    let nowhere = if cfg!(windows) { "NUL" } else { "/dev/null" };
    let mut args: Vec<String> = vec!["-F".into(), "none".into(), "-T".into(), "-p".into(), SSH_PORT.to_string(), "-i".into(), key.display().to_string()];
    for option in [
        "BatchMode=yes".to_string(),
        "IdentitiesOnly=yes".to_string(),
        "StrictHostKeyChecking=no".to_string(),
        format!("UserKnownHostsFile={nowhere}"),
        format!("GlobalKnownHostsFile={nowhere}"),
        // INFO, not ERROR: Windows' ssh reports a closed port ("Connection refused") only at INFO
        "LogLevel=INFO".to_string(),
        "ConnectTimeout=8".to_string(),
        "ServerAliveInterval=5".to_string(),
        "ServerAliveCountMax=4".to_string(),
        "HostKeyAlgorithms=+ssh-rsa".to_string(),
        "PubkeyAcceptedAlgorithms=+ssh-rsa".to_string(),
        "KexAlgorithms=+diffie-hellman-group14-sha1,diffie-hellman-group1-sha1".to_string(),
    ] {
        args.push("-o".into());
        args.push(option);
    }
    args.push(format!("{SSH_USER}@{ip}"));
    args.push(remote.to_string());
    args
}

/// Plain kinds for what ssh says when it cannot connect (it exits with 255 then).
fn ssh_error(said: &str, ip: &str) -> Error {
    let low = said.to_lowercase();
    let kind = if low.contains("unprotected private key") || low.contains("bad permissions") {
        Kind::KeyFileUnsafe
    } else if low.contains("permission denied") || low.contains("too many authentication failures") {
        Kind::KeyRefused
    } else if low.contains("invalid format") || low.contains("error in libcrypto") || low.contains("no such file") || low.contains("not accessible") {
        Kind::BadFile
    } else if low.contains("connection refused") {
        Kind::DevModeOff
    } else if low.contains("timed out")
        || low.contains("no route to host")
        || low.contains("unreachable")
        || low.contains("could not resolve")
        || low.contains("connection reset")
        || low.contains("connection closed")
        || low.contains("broken pipe")
    {
        Kind::TvNotReachable
    } else {
        Kind::Other
    };
    let said = one_line(said);
    Error::new(kind, if said.is_empty() { format!("ssh could not connect to {ip}") } else { format!("ssh to {ip}: {said}") })
}

/// Only letters, digits, dots, dashes and underscores go into a command line on the TV.
fn safe_word(word: &str) -> Result<&str> {
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_')) {
        Ok(word)
    } else {
        Err(Error::new(Kind::Other, format!("\"{word}\" cannot be used in a command on the TV")))
    }
}

/// A call to one of the TV's services, as LG's tool writes it (lib/base/luna.js):
/// `/usr/bin/luna-send-pub -i luna://service/method '{json}'`. `-i` keeps listening for more
/// answers until its input closes; `-n 1` takes one answer.
fn luna_command(listen: bool, address: &str, params: &serde_json::Value) -> String {
    let mode = if listen { "-i" } else { "-n 1" };
    format!("{LUNA_SEND} {mode} luna://{address} '{params}'")
}

/// Puts the TV's printed lines back together into whole JSON answers (an answer can arrive
/// split over lines).
#[derive(Default)]
struct Answers {
    partial: String,
}

impl Answers {
    fn push(&mut self, line: &str) -> Option<serde_json::Value> {
        if self.partial.is_empty() && !line.trim_start().starts_with('{') {
            return None; // not the start of an answer
        }
        self.partial.push_str(line);
        match serde_json::from_str::<serde_json::Value>(&self.partial) {
            Ok(v) => {
                self.partial.clear();
                Some(v)
            }
            Err(_) if self.partial.len() > 1 << 20 => {
                self.partial.clear();
                None
            }
            Err(_) => None,
        }
    }
}

/// What one answer of the install service means.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reply {
    /// Still working (its state word, when it gave one).
    Waiting(Option<String>),
    Done,
    /// It failed; the TV's reason.
    Failed(String),
}

/// Reads one answer of `appInstallService/dev/install` or `/dev/remove`, the way LG's tool does
/// (lib/install.js): the word in `details.state` says where it is. Anything with "FAILED" is a
/// failure (the reason is in `details.reason`); `done_word` ("installed" / "removed") or a
/// leading "SUCCESS" is the end; everything else means keep waiting.
fn read_reply(answer: &serde_json::Value, done_word: &str) -> Reply {
    let text = |v: Option<&serde_json::Value>| v.and_then(|x| x.as_str()).unwrap_or_default().to_string();
    if answer.get("returnValue").and_then(|v| v.as_bool()) == Some(false) {
        let mut why = text(answer.get("errorText"));
        if why.is_empty() {
            why = text(answer.get("errorMessage"));
        }
        if why.is_empty() {
            why = answer.to_string();
        }
        return Reply::Failed(why);
    }
    let details = answer.get("details");
    let state = text(details.and_then(|d| d.get("state")));
    if state.is_empty() {
        return Reply::Waiting(None);
    }
    let low = state.to_lowercase();
    if low.contains("failed") {
        let mut why = text(details.and_then(|d| d.get("reason")));
        if why.is_empty() {
            why = state.clone();
        }
        if let Some(code) = details.and_then(|d| d.get("errorCode")) {
            why = format!("{why} (error {code})");
        }
        return Reply::Failed(why);
    }
    if low.contains(done_word) || low.starts_with("success") {
        return Reply::Done;
    }
    Reply::Waiting(Some(state))
}

/// The kind of an install failure, from the TV's reason.
fn install_error(reason: &str) -> Error {
    let low = reason.to_lowercase();
    let kind = if low.contains("storage") || low.contains("space") || low.contains("disk full") { Kind::NoSpace } else { Kind::InstallRefused };
    Error::new(kind, format!("the TV's install service said: {reason}"))
}

/// The file size in a line of `ls -l` ("-rw-r--r--    1 prisoner prisoner   1234567 Dec 23 10:00 /path").
fn ls_size(line: &str) -> Option<u64> {
    let line = line.lines().find(|l| l.trim_start().starts_with('-'))?;
    line.split_whitespace().nth(4)?.parse().ok()
}

impl Tv {
    pub fn new(ip: &str, key: impl Into<PathBuf>) -> Tv {
        Tv { ip: ip.trim().to_string(), key: key.into() }
    }

    /// Runs one command on the TV over SSH.
    fn call(&self, remote: &str, feed: Feed, timeout: Duration, progress: &mut dyn FnMut(usize, usize), on_line: &mut dyn FnMut(&str) -> bool) -> Result<Finished> {
        let mut cmd = Command::new(openssh("ssh")?);
        cmd.args(ssh_args(&self.ip, &self.key, remote));
        let done = exec(cmd, feed, timeout, progress, on_line).map_err(|e| Error::new(Kind::NoSsh, format!("could not start ssh: {e}")))?;
        if done.stopped {
            return Ok(done);
        }
        if done.timed_out {
            return Err(Error::new(Kind::TvNotReachable, format!("the TV did not finish \"{}\" in time; it said: {}", short(remote), one_line(&done.out))));
        }
        // 255 is ssh's own "could not connect"; any other code is the command's on the TV
        if done.code == Some(255) || done.code.is_none() {
            let mut err = ssh_error(&done.err, &self.ip);
            // ssh did not say why: a closed developer port is the usual reason
            if err.kind == Kind::Other && !port_open(&self.ip, SSH_PORT, Duration::from_millis(1500)) {
                err.kind = Kind::DevModeOff;
            }
            return Err(err);
        }
        Ok(done)
    }

    /// A short command whose whole answer is wanted. A command that fails on the TV is an error.
    pub fn run(&self, remote: &str) -> Result<String> {
        let done = self.call(remote, Feed::Nothing, Duration::from_secs(30), &mut |_, _| {}, &mut |_| false)?;
        if done.code != Some(0) {
            return Err(Error::new(Kind::Other, format!("\"{}\" failed on the TV: {}", short(remote), one_line(&format!("{}\n{}", done.out, done.err)))));
        }
        Ok(done.out)
    }

    /// Checks that the TV lets this PC in with the saved key.
    pub fn check(&self) -> Result<()> {
        // any answer from the TV will do: only ssh's own failure matters here
        self.call("/usr/bin/test -d /media/developer", Feed::Nothing, Duration::from_secs(20), &mut |_, _| {}, &mut |_| false).map(|_| ())
    }

    /// Calls a service that answers several times and waits for its last word.
    fn listen(&self, address: &str, params: &serde_json::Value, done_word: &str, timeout: Duration, mut waiting: impl FnMut()) -> Result<Reply> {
        let mut answers = Answers::default();
        let mut last = Reply::Waiting(None);
        let mut on_line = |line: &str| {
            let Some(answer) = answers.push(line) else { return false };
            match read_reply(&answer, done_word) {
                Reply::Waiting(state) => {
                    waiting();
                    last = Reply::Waiting(state);
                    false
                }
                end => {
                    last = end;
                    true
                }
            }
        };
        let done = self.call(&luna_command(true, address, params), Feed::Open, timeout, &mut |_, _| {}, &mut on_line)?;
        if let Reply::Waiting(state) = &last {
            // luna-send ended without a result
            let said = one_line(&format!("{}\n{}", done.out, done.err));
            return Err(Error::new(
                Kind::InstallRefused,
                format!("the TV's install service gave no result (last state: {}); it said: {said}", state.as_deref().unwrap_or("none")),
            ));
        }
        Ok(last)
    }

    /// Sends the app file to the TV and installs it, the way LG's tool does (lib/install.js):
    /// make the temp folder, send the file into `cat`, ask the install service, wait for
    /// "installed", delete the sent file.
    ///
    /// Unproven: the whole exchange with a real TV, and the exact words of a refusal.
    pub fn install(&self, app_id: &str, ipk: &[u8], mut step: impl FnMut(Step)) -> Result<()> {
        let remote = format!("{TV_TEMP_DIR}/{}.ipk", safe_word(app_id)?);
        self.run(&format!("/usr/bin/test -d {TV_TEMP_DIR} || /bin/mkdir -p {TV_TEMP_DIR}"))?;

        step(Step::Sending(0.0));
        // about 100 KB a second at the very least, and never under two minutes
        let patience = Duration::from_secs(120 + ipk.len() as u64 / 100_000);
        let sent = self.call(
            &format!("/bin/cat > \"{remote}\""),
            Feed::Bytes(ipk),
            patience,
            &mut |sent, total| step(Step::Sending(if total == 0 { 1.0 } else { sent as f32 / total as f32 })),
            &mut |_| false,
        )?;
        if sent.code != Some(0) {
            let said = one_line(&format!("{}\n{}", sent.out, sent.err));
            let kind = if said.to_lowercase().contains("no space") { Kind::NoSpace } else { Kind::InstallRefused };
            return Err(Error::new(kind, format!("the TV would not take the file: {said}")));
        }
        // the whole file must have arrived
        if let Some(size) = self.run(&format!("/bin/ls -l \"{remote}\"")).ok().and_then(|out| ls_size(&out)) {
            if size != ipk.len() as u64 {
                self.run(&format!("/bin/rm -f \"{remote}\"")).ok();
                return Err(Error::new(Kind::TvNotReachable, format!("only {size} of {} bytes reached the TV", ipk.len())));
            }
        }

        step(Step::Installing);
        // LG's tool sends this placeholder id; the TV reads the real one from the file
        let params = serde_json::json!({ "id": "com.ares.defaultName", "ipkUrl": remote, "subscribe": true });
        let result = self.listen("com.webos.appInstallService/dev/install", &params, "installed", Duration::from_secs(300), || {});
        self.run(&format!("/bin/rm -f \"{remote}\"")).ok();
        match result? {
            Reply::Failed(reason) => Err(install_error(&reason)),
            _ => Ok(()),
        }
    }

    /// Removes the app from the TV (its saved data goes with it). An app that is not there is
    /// not an error.
    ///
    /// Unproven: what the TV answers when the app is not installed.
    pub fn remove(&self, app_id: &str) -> Result<()> {
        let params = serde_json::json!({ "id": safe_word(app_id)?, "subscribe": true });
        match self.listen("com.webos.appInstallService/dev/remove", &params, "removed", Duration::from_secs(90), || {})? {
            Reply::Failed(reason) => {
                let low = reason.to_lowercase();
                if low.contains("not installed") || low.contains("not exist") || low.contains("not found") || low.contains("no such") {
                    Ok(())
                } else {
                    Err(Error::new(Kind::InstallRefused, format!("the TV did not remove the app: {reason}")))
                }
            }
            _ => Ok(()),
        }
    }

    /// Opens the app on the TV (lib/launch.js in LG's tool: one answer, `returnValue` true).
    pub fn launch(&self, app_id: &str) -> Result<()> {
        let params = serde_json::json!({ "id": safe_word(app_id)?, "subscribe": false, "params": {} });
        let done = self.call(&luna_command(false, "com.webos.applicationManager/launch", &params), Feed::Nothing, Duration::from_secs(30), &mut |_, _| {}, &mut |_| false)?;
        let mut answers = Answers::default();
        let answer = done.out.lines().find_map(|l| answers.push(l));
        match answer {
            Some(a) if a.get("returnValue").and_then(|v| v.as_bool()) == Some(true) => Ok(()),
            Some(a) => {
                let why = a.get("errorText").and_then(|v| v.as_str()).map(str::to_string).unwrap_or_else(|| a.to_string());
                Err(Error::new(Kind::LaunchRefused, format!("the TV did not open the app: {why}")))
            }
            None => Err(Error::new(Kind::LaunchRefused, format!("the TV did not open the app: {}", one_line(&format!("{}\n{}", done.out, done.err))))),
        }
    }

    /// The TV's developer-mode session token, which LG's site needs to tell the time left and to
    /// extend the session. It is letters and digits only.
    pub fn session_token(&self) -> Result<String> {
        let out = self.run(&format!("/bin/cat {TOKEN_FILE}")).map_err(|mut e| {
            if e.kind == Kind::Other {
                e.kind = Kind::SessionRefused;
            }
            e
        })?;
        let token = out.trim();
        if token.is_empty() || !token.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::new(Kind::SessionRefused, "the TV did not give a developer-mode session token"));
        }
        Ok(token.to_string())
    }
}

/// A command shortened for an error's detail (the app file's JSON and paths are not interesting).
fn short(remote: &str) -> String {
    let first: String = remote.chars().take(60).collect();
    if first.len() < remote.len() { format!("{first}…") } else { first }
}

// ---------------------------------------------------------------------------------------------
// The developer-mode session (LG's site)
// ---------------------------------------------------------------------------------------------

/// "49:59:12" (hours:minutes:seconds) in seconds.
fn parse_time_left(text: &str) -> Option<u64> {
    let mut parts = text.trim().split(':');
    let (h, m, s) = (parts.next()?.parse::<u64>().ok()?, parts.next()?.parse::<u64>().ok()?, parts.next()?.parse::<u64>().ok()?);
    if parts.next().is_some() || m > 59 || s > 59 {
        return None;
    }
    Some(h * 3600 + m * 60 + s)
}

/// Reads LG's answer: `{"result":"success","errorCode":"200","errorMsg":"49:59:12"}`.
/// Ok(time left in seconds, when it gave one) or what LG said instead.
fn read_session_answer(body: &[u8]) -> Result<Option<u64>> {
    let v: serde_json::Value =
        serde_json::from_slice(body).map_err(|_| Error::new(Kind::SessionRefused, "LG's site did not answer the way it used to"))?;
    let text = |k: &str| v.get(k).map(|x| x.as_str().map(str::to_string).unwrap_or_else(|| x.to_string())).unwrap_or_default();
    if text("result") != "success" {
        return Err(Error::new(Kind::SessionRefused, format!("LG's site said: {} {}", text("errorCode"), text("errorMsg")).trim().to_string()));
    }
    Ok(parse_time_left(&text("errorMsg")))
}

fn ask_lg(address: &str, token: &str) -> Result<Option<u64>> {
    if token.is_empty() || !token.chars().all(|c| c.is_ascii_alphanumeric()) {
        return Err(Error::new(Kind::SessionRefused, "the session token is not letters and digits"));
    }
    let agent = http::agent(Duration::from_secs(15));
    // the error text leaves the address out: it holds the token
    let (status, body) =
        http::get(&agent, &format!("{address}?sessionToken={token}"), 64 * 1024).map_err(|_| Error::new(Kind::Network, "developer.lge.com did not answer"))?;
    if status != 200 {
        return Err(Error::new(Kind::SessionRefused, format!("developer.lge.com answered {status}")));
    }
    read_session_answer(&body)
}

/// How long the TV's developer-mode session still runs, in seconds (None when LG's site does
/// not say). Needs the internet.
///
/// Unproven: LG does not document this address; it is the one the Developer Mode app and
/// webosbrew's tools use.
pub fn session_left(token: &str) -> Result<Option<u64>> {
    ask_lg(LG_CHECK_SESSION, token)
}

/// Extends the TV's developer-mode session to its full length, then returns the time now left
/// in seconds (None when LG's site does not say). Needs the internet.
///
/// Unproven, as [`session_left`].
pub fn extend_session(token: &str) -> Result<Option<u64>> {
    let after_reset = ask_lg(LG_RESET_SESSION, token)?;
    Ok(session_left(token).ok().flatten().or(after_reset))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ssdp_answers() {
        let lg = "HTTP/1.1 200 OK\r\nCACHE-CONTROL: max-age=1800\r\nLOCATION: http://192.168.1.50:1754/\r\nSERVER: WebOS/4.1.0 UPnP/1.0\r\n\
                  ST: urn:lge-com:service:webos-second-screen:1\r\nUSN: uuid:1234::urn:lge-com:service:webos-second-screen:1\r\n\
                  DLNADeviceName.lge.com: %5bLG%5d%20webOS%20TV%20OLED55C1\r\n\r\n";
        let a = parse_ssdp(lg).unwrap();
        assert_eq!(a.location, "http://192.168.1.50:1754/");
        assert_eq!(a.name, "[LG] webOS TV OLED55C1");

        let dial = "HTTP/1.1 200 OK\r\nLocation: http://192.168.1.51:1900/dd.xml\r\nServer: Linux/i686 UPnP/1,0 DLNADOC/1.50 LGE WebOS TV/Version 0.9\r\nST: upnp:rootdevice\r\n\r\n";
        assert_eq!(parse_ssdp(dial).unwrap().location, "http://192.168.1.51:1900/dd.xml");

        let samsung = "HTTP/1.1 200 OK\r\nLOCATION: http://192.168.1.60:9197/dmr\r\nSERVER: SHP, UPnP/1.0, Samsung UPnP SDK/1.0\r\nST: upnp:rootdevice\r\n\r\n";
        assert!(parse_ssdp(samsung).is_none());
        let router = "HTTP/1.1 200 OK\r\nLOCATION: http://192.168.1.1:5000/rootDesc.xml\r\nSERVER: Linux UPnP/1.1 MiniUPnPd/2.1\r\n\r\n";
        assert!(parse_ssdp(router).is_none());
    }

    #[test]
    fn reads_the_description_page() {
        let xml = "<root><device><friendlyName>Living room &amp; den</friendlyName><manufacturer>LG Electronics</manufacturer>\
                   <modelName>LG Smart TV</modelName><modelNumber>OLED55C14LB</modelNumber></device></root>";
        assert_eq!(parse_description(xml), (Some("Living room & den".into()), Some("OLED55C14LB".into())));
        assert_eq!(parse_description("<modelName>LG TV</modelName>"), (None, Some("LG TV".into())));
        assert_eq!(host_of("http://192.168.1.50:1754/"), Some("192.168.1.50"));
        assert_eq!(host_of("http://192.168.1.50/x?y"), Some("192.168.1.50"));
        assert_eq!(host_of("https://elsewhere.example/"), None);
    }

    #[test]
    fn ssdp_question_is_well_formed() {
        let q = ssdp_question(SSDP_TARGETS[0]);
        assert!(q.starts_with("M-SEARCH * HTTP/1.1\r\n"));
        assert!(q.contains("ST: urn:lge-com:service:webos-second-screen:1\r\n"));
        assert!(q.ends_with("\r\n\r\n"));
    }

    #[test]
    fn builds_the_ssh_command_line() {
        let args = ssh_args("192.168.1.50", Path::new("C:\\keys\\192.168.1.50.key"), "/bin/ls -l \"/media/developer/temp/a.ipk\"");
        let line = args.join(" ");
        assert!(line.starts_with("-F none -T -p 9922 -i C:\\keys\\192.168.1.50.key "));
        for option in ["BatchMode=yes", "StrictHostKeyChecking=no", "HostKeyAlgorithms=+ssh-rsa", "PubkeyAcceptedAlgorithms=+ssh-rsa", "ConnectTimeout=8"] {
            assert!(args.windows(2).any(|w| w[0] == "-o" && w[1] == option), "{option}");
        }
        let nowhere = if cfg!(windows) { "UserKnownHostsFile=NUL" } else { "UserKnownHostsFile=/dev/null" };
        assert!(args.contains(&nowhere.to_string()));
        // the user and address come right before the command, which is one argument
        assert_eq!(args[args.len() - 2], "prisoner@192.168.1.50");
        assert_eq!(args[args.len() - 1], "/bin/ls -l \"/media/developer/temp/a.ipk\"");
    }

    #[test]
    fn builds_the_service_calls() {
        let install = serde_json::json!({ "id": "com.ares.defaultName", "ipkUrl": "/media/developer/temp/com.iptviewer.tv.ipk", "subscribe": true });
        assert_eq!(
            luna_command(true, "com.webos.appInstallService/dev/install", &install),
            "/usr/bin/luna-send-pub -i luna://com.webos.appInstallService/dev/install \
             '{\"id\":\"com.ares.defaultName\",\"ipkUrl\":\"/media/developer/temp/com.iptviewer.tv.ipk\",\"subscribe\":true}'"
        );
        let launch = serde_json::json!({ "id": APP_ID, "subscribe": false, "params": {} });
        assert_eq!(
            luna_command(false, "com.webos.applicationManager/launch", &launch),
            "/usr/bin/luna-send-pub -n 1 luna://com.webos.applicationManager/launch '{\"id\":\"com.iptviewer.tv\",\"params\":{},\"subscribe\":false}'"
        );
        assert!(safe_word(APP_ID).is_ok());
        assert!(safe_word("a'; rm -rf /").is_err());
        assert!(safe_word("").is_err());
    }

    #[test]
    fn reads_install_answers() {
        let v = |s: &str| serde_json::from_str::<serde_json::Value>(s).unwrap();
        assert_eq!(read_reply(&v(r#"{"returnValue":true,"subscribed":true}"#), "installed"), Reply::Waiting(None));
        assert_eq!(
            read_reply(&v(r#"{"id":"com.iptviewer.tv","statusValue":22,"details":{"state":"installing","progress":40},"returnValue":true}"#), "installed"),
            Reply::Waiting(Some("installing".into()))
        );
        assert_eq!(read_reply(&v(r#"{"details":{"state":"installed","packageId":"com.iptviewer.tv"},"returnValue":true}"#), "installed"), Reply::Done);
        assert_eq!(read_reply(&v(r#"{"details":{"state":"SUCCESS"}}"#), "installed"), Reply::Done);
        assert_eq!(read_reply(&v(r#"{"details":{"state":"removed"}}"#), "removed"), Reply::Done);
        assert_eq!(
            read_reply(&v(r#"{"details":{"state":"install failed","errorCode":-5,"reason":"FAILED_IPKG_INSTALL"},"returnValue":true}"#), "installed"),
            Reply::Failed("FAILED_IPKG_INSTALL (error -5)".into())
        );
        assert_eq!(read_reply(&v(r#"{"details":{"state":"FAILED"}}"#), "installed"), Reply::Failed("FAILED".into()));
        assert_eq!(read_reply(&v(r#"{"returnValue":false,"errorCode":-1,"errorText":"Service does not exist"}"#), "installed"), Reply::Failed("Service does not exist".into()));

        assert_eq!(install_error("Not enough storage space").kind, Kind::NoSpace);
        assert_eq!(install_error("FAILED_IPKG_INSTALL (error -5)").kind, Kind::InstallRefused);
    }

    #[test]
    fn joins_split_answers() {
        let mut a = Answers::default();
        assert!(a.push("** Message: something the TV prints first").is_none());
        assert!(a.push("{").is_none());
        assert!(a.push("    \"returnValue\": true,").is_none());
        let v = a.push("    \"details\": {\"state\": \"installed\"} }").unwrap();
        assert_eq!(read_reply(&v, "installed"), Reply::Done);
        // and the next one starts clean
        assert!(a.push(r#"{"returnValue":true}"#).is_some());
    }

    #[test]
    fn reads_ls_sizes() {
        assert_eq!(ls_size("-rw-r--r--    1 prisoner prisoner   8123456 Dec 23 10:00 /media/developer/temp/com.iptviewer.tv.ipk\n"), Some(8_123_456));
        assert_eq!(ls_size("ls: /media/developer/temp/x.ipk: No such file or directory"), None);
    }

    #[test]
    fn names_ssh_problems() {
        let k = |s: &str| ssh_error(s, "192.168.1.50").kind;
        assert_eq!(k("ssh: connect to host 192.168.1.50 port 9922: Connection refused"), Kind::DevModeOff);
        // what Windows' ssh really prints for a closed port
        assert_eq!(k("banner exchange: Connection to UNKNOWN port -1: Connection refused"), Kind::DevModeOff);
        // the note ssh prints about the TV's identity is not a problem by itself
        assert_eq!(k("Warning: Permanently added '[192.168.1.50]:9922' (RSA) to the list of known hosts."), Kind::Other);
        assert_eq!(k("ssh: connect to host 192.168.1.50 port 9922: Connection timed out"), Kind::TvNotReachable);
        assert_eq!(k("prisoner@192.168.1.50: Permission denied (publickey)."), Kind::KeyRefused);
        assert_eq!(
            k("@@@@@@@@@\n@         WARNING: UNPROTECTED PRIVATE KEY FILE!          @\nPermissions for 'C:\\\\k.key' are too open.\nLoad key \"k.key\": bad permissions\nprisoner@192.168.1.50: Permission denied (publickey)."),
            Kind::KeyFileUnsafe
        );
        assert_eq!(k("Load key \"C:\\\\k.key\": invalid format"), Kind::BadFile);
        assert_eq!(k("Unable to negotiate with 192.168.1.50 port 9922: no matching host key type found."), Kind::Other);
        assert!(ssh_error("", "192.168.1.50").detail.contains("192.168.1.50"));

        assert_eq!(keygen_error("Failed to load key k: incorrect passphrase supplied to decrypt private key", false).kind, Kind::WrongPassphrase);
        assert_eq!(keygen_error("Failed to load key k: bad permissions", false).kind, Kind::KeyFileUnsafe);
        assert_eq!(keygen_error("Failed to load key k: invalid format", false).kind, Kind::BadFile);
    }

    #[test]
    fn key_files_are_named_by_address() {
        let keys = Keys::new("C:\\x");
        assert_eq!(keys.path(" 192.168.1.50 "), PathBuf::from("C:\\x").join("192.168.1.50.key"));
        assert_eq!(keys.path("tv/../../evil"), PathBuf::from("C:\\x").join("tv_.._.._evil.key"));
        // a passphrase that cannot be right never reaches the TV or ssh-keygen
        assert_eq!(keys.fetch("192.0.2.1", "").unwrap_err().kind, Kind::WrongPassphrase);
        assert_eq!(keys.fetch("192.0.2.1", "AB 12\"").unwrap_err().kind, Kind::WrongPassphrase);
    }

    #[test]
    fn reads_lg_session_answers() {
        assert_eq!(parse_time_left("49:59:12"), Some(49 * 3600 + 59 * 60 + 12));
        assert_eq!(parse_time_left("999:00:00"), Some(999 * 3600));
        assert_eq!(parse_time_left("soon"), None);
        assert_eq!(read_session_answer(br#"{"result":"success","errorCode":"200","errorMsg":"49:59:12"}"#).unwrap(), Some(179_952));
        assert_eq!(read_session_answer(br#"{"result":"success"}"#).unwrap(), None);
        let no = read_session_answer(br#"{"result":"fail","errorCode":"400","errorMsg":"Invalid session token"}"#).unwrap_err();
        assert_eq!(no.kind, Kind::SessionRefused);
        assert!(no.detail.contains("Invalid session token"));
        assert_eq!(read_session_answer(b"<html>").unwrap_err().kind, Kind::SessionRefused);
        // a token that is not letters and digits never leaves this PC
        assert_eq!(session_left("abc&x=1").unwrap_err().kind, Kind::SessionRefused);
    }

    /// Runs Windows' real ssh-keygen (hidden) on a throwaway key made here, locked the way the
    /// TV's key is: an old-style RSA file with a passphrase. Skipped where OpenSSH is missing.
    #[test]
    fn unlocks_a_locked_key_with_windows_ssh_keygen() {
        let Ok(keygen) = openssh("ssh-keygen") else { return };
        let dir = std::env::temp_dir().join(format!("iptviewer-lg-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let make = |name: &str| {
            let file = dir.join(name);
            std::fs::remove_file(&file).ok();
            let mut cmd = Command::new(&keygen);
            cmd.args(["-q", "-t", "rsa", "-b", "2048", "-m", "PEM", "-N", "A1B2C3", "-C", "test", "-f"]).arg(&file);
            let made = exec(cmd, Feed::Nothing, Duration::from_secs(60), &mut |_, _| {}, &mut |_| false).unwrap();
            assert_eq!(made.code, Some(0), "{}", made.err);
            assert!(std::fs::read_to_string(&file).unwrap().contains("ENCRYPTED"));
            file
        };

        let wrong = make("wrong.key");
        let err = unlock_key(&wrong, "ZZZZZZ").unwrap_err();
        assert_eq!(err.kind, Kind::WrongPassphrase, "{}", err.detail);
        assert!(!err.detail.contains("ZZZZZZ"));

        let right = make("right.key");
        unlock_key(&right, "A1B2C3").unwrap();
        assert!(!std::fs::read_to_string(&right).unwrap().contains("ENCRYPTED"));
        // unlocked: an empty passphrase now opens it
        unlock_key(&right, "").unwrap();

        std::fs::remove_dir_all(&dir).ok();
    }

    /// The hidden-program runner: feeding bytes, reading lines, stopping early, timing out.
    #[cfg(windows)]
    #[test]
    fn runs_programs_hidden() {
        let root = std::env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        // findstr copies the lines it is fed
        let mut cmd = Command::new(root.join("System32").join("findstr.exe"));
        cmd.arg("x");
        let data = b"x one\r\nx two\r\nother\r\n".to_vec();
        let mut lines = Vec::new();
        let mut fed = 0;
        let done = exec(cmd, Feed::Bytes(&data), Duration::from_secs(20), &mut |n, _| fed = n, &mut |l| {
            lines.push(l.to_string());
            false
        })
        .unwrap();
        assert_eq!(done.code, Some(0));
        assert_eq!(lines, vec!["x one", "x two"]);
        assert_eq!(fed, data.len());

        // a program that waits on its input ends when we stop listening
        let mut cmd = Command::new(root.join("System32").join("findstr.exe"));
        cmd.arg("x");
        let started = Instant::now();
        let done = exec(cmd, Feed::Open, Duration::from_millis(600), &mut |_, _| {}, &mut |_| false).unwrap();
        assert!(done.timed_out);
        assert!(started.elapsed() < Duration::from_secs(10));
    }
}
