//! Finding Samsung TVs on the home network, and installing, opening and removing the app.

use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::sdb::{Sdb, TV_TEMP_DIR};
use crate::{Error, Kind, Result, http};

/// What a Samsung TV says about itself on its information page (port 8001), which answers even
/// with developer mode off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TvInfo {
    pub ip: String,
    /// The name shown in the TV's settings, e.g. "Samsung AU8000 60".
    pub name: String,
    /// e.g. "UA60AU8000UXEG".
    pub model: String,
    pub developer_mode: bool,
    /// The address typed into the Developer mode window ("" when none).
    pub developer_ip: String,
}

impl TvInfo {
    /// True when the TV will take a connection from `my_ip`.
    pub fn ready_for(&self, my_ip: &str) -> bool {
        self.developer_mode && self.developer_ip == my_ip
    }
}

/// Reads a TV's information page; None when nothing like a Samsung TV answers.
pub fn info(ip: &str) -> Option<TvInfo> {
    let agent = http::agent(Duration::from_secs(3));
    let (status, body) = http::get(&agent, &format!("http://{ip}:8001/api/v2/"), 1 << 20).ok()?;
    if status != 200 {
        return None;
    }
    let v: serde_json::Value = serde_json::from_slice(&body).ok()?;
    let d = v.get("device")?;
    let s = |k: &str| d.get(k).and_then(|x| x.as_str()).unwrap_or_default().trim().to_string();
    let name = if !s("name").is_empty() { s("name") } else { v.get("name").and_then(|x| x.as_str()).unwrap_or("Samsung TV").to_string() };
    Some(TvInfo {
        ip: ip.to_string(),
        name: crate::tv::clean_name(&name),
        model: s("modelName"),
        developer_mode: s("developerMode") == "1",
        developer_ip: s("developerIP"),
    })
}

/// TV names come HTML-escaped on some sets ("[TV] Samsung &amp; co").
fn clean_name(name: &str) -> String {
    name.replace("&amp;", "&").replace("&quot;", "\"").replace("&#39;", "'").trim().to_string()
}

/// This device's address on the home network: the one to type into the TV's Developer mode
/// window. (Opening a UDP socket toward an outside address sends nothing; it only picks the
/// network the device would use.)
pub fn local_ip() -> Option<Ipv4Addr> {
    let sock = UdpSocket::bind("0.0.0.0:0").ok()?;
    sock.connect("8.8.8.8:53").ok()?;
    match sock.local_addr().ok()?.ip() {
        IpAddr::V4(ip) if !ip.is_loopback() && !ip.is_unspecified() => Some(ip),
        _ => None,
    }
}

/// Looks for Samsung TVs on this device's part of the network (the 254 neighbouring addresses).
/// `progress` gets (addresses checked, 254). Takes a few seconds.
pub fn discover(mut progress: impl FnMut(usize, usize) + Send) -> Vec<TvInfo> {
    let Some(me) = local_ip() else { return Vec::new() };
    let [a, b, c, _] = me.octets();
    let candidates: Vec<Ipv4Addr> = (1..=254u8).map(|d| Ipv4Addr::new(a, b, c, d)).filter(|ip| *ip != me).collect();
    let total = candidates.len();
    let queue = Arc::new(Mutex::new(candidates));
    let open = Arc::new(Mutex::new(Vec::new()));
    let checked = Arc::new(Mutex::new(0usize));
    let (tx, rx) = std::sync::mpsc::channel::<usize>();
    let workers: Vec<_> = (0..48)
        .map(|_| {
            let (queue, open, checked, tx) = (queue.clone(), open.clone(), checked.clone(), tx.clone());
            std::thread::spawn(move || {
                loop {
                    let Some(ip) = queue.lock().unwrap_or_else(|e| e.into_inner()).pop() else { break };
                    let addr = SocketAddr::new(IpAddr::V4(ip), 8001);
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
    let mut ips = open.lock().unwrap_or_else(|e| e.into_inner()).clone();
    ips.sort();
    let mut found: Vec<TvInfo> = ips.iter().filter_map(|ip| info(&ip.to_string())).collect();
    found.sort_by(|x, y| x.name.cmp(&y.name));
    found
}

/// The TV's ID (DUID), which Samsung's certificate must list.
pub fn duid(sdb: &mut Sdb) -> Result<String> {
    let out = sdb.run("0 getduid")?;
    let id = out.trim().to_string();
    if id.is_empty() || id.contains(' ') || id.len() > 64 {
        return Err(Error::new(Kind::TvRefused, format!("the TV did not give its ID (it said \"{}\")", out.trim())));
    }
    Ok(id)
}

/// Where an install is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    /// Sending the file: 0.0 to 1.0.
    Sending(f32),
    /// The TV is installing: 0 to 100.
    Installing(u8),
}

/// Sends the signed app to the TV and installs it.
pub fn install(sdb: &mut Sdb, package_id: &str, signed_wgt: &[u8], mut step: impl FnMut(Step)) -> Result<()> {
    let remote = format!("{TV_TEMP_DIR}/{package_id}.wgt");
    sdb.push(&remote, signed_wgt, |sent, total| step(Step::Sending(if total == 0 { 1.0 } else { sent as f32 / total as f32 })))?;
    let out = sdb.shell(
        &format!("0 vd_appinstall {package_id} {remote}"),
        Duration::from_secs(180),
        |line| {
            if let Some(p) = percent(line) {
                step(Step::Installing(p));
            }
        },
        |all| all.contains("spend time"),
    )?;
    check_install_output(&out)
}

/// Opens the app on the TV.
pub fn launch(sdb: &mut Sdb, app_id: &str) -> Result<()> {
    let out = sdb.run(&format!("0 was_execute {app_id}"))?;
    let low = out.to_lowercase();
    if low.contains("fail") || low.contains("error") {
        return Err(Error::new(Kind::Other, format!("the TV did not open the app: {}", out.trim())));
    }
    Ok(())
}

/// Removes the app from the TV (its saved data goes with it).
pub fn uninstall(sdb: &mut Sdb, package_id: &str) -> Result<()> {
    let out = sdb.shell(&format!("0 vd_appuninstall {package_id}"), Duration::from_secs(60), |_| {}, |all| all.contains("spend time"))?;
    let low = out.to_lowercase();
    if low.contains("failed") && !low.contains("not installed") && !low.contains("not exist") {
        return Err(Error::new(Kind::InstallRefused, format!("the TV did not remove the app: {}", last_lines(&out))));
    }
    Ok(())
}

/// "installing[42]" -> 42.
fn percent(line: &str) -> Option<u8> {
    let low = line.to_lowercase();
    let start = low.find("installing[")? + "installing[".len();
    let end = low[start..].find(']')? + start;
    low[start..end].trim().parse::<u32>().ok().map(|p| p.min(100) as u8)
}

fn last_lines(out: &str) -> String {
    let lines: Vec<&str> = out.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(3)..].join(" / ")
}

/// Reads vd_appinstall's output. The TV reports a refusal in the text, not in an exit status:
/// "app_id[...] install failed[118, -12], reason: Check certificate error ...".
pub fn check_install_output(out: &str) -> Result<()> {
    let low = out.to_lowercase();
    let failed = low.contains("install failed") || low.contains("val[fail]") || (low.contains("failed") && !low.contains("installing[100]"));
    if !failed {
        if low.contains("installing[100]") || low.contains("install completed") || low.contains("val[ok]") || low.contains("spend time") {
            return Ok(());
        }
        return Err(Error::new(Kind::InstallRefused, format!("the TV did not confirm the install: {}", last_lines(out))));
    }
    let reason = out
        .lines()
        .map(str::trim)
        .find(|l| l.to_lowercase().contains("reason") || l.to_lowercase().contains("install failed"))
        .unwrap_or_else(|| out.trim())
        .to_string();
    let r = reason.to_lowercase();
    let kind = if (r.contains("author") || r.contains("signature")) && (r.contains("match") || r.contains("differ") || r.contains("same")) {
        Kind::OtherCopyInstalled
    } else if r.contains("not yet valid") {
        Kind::CertificateNotYetValid
    } else if r.contains("certificate") || r.contains("signature") || r.contains("-12]") {
        Kind::CertificateRefused
    } else {
        Kind::InstallRefused
    };
    Err(Error::new(kind, reason))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_progress() {
        assert_eq!(percent("app_id[IPTViewer1.IPTViewer] installing[42]"), Some(42));
        assert_eq!(percent("nothing"), None);
    }

    #[test]
    fn reads_results() {
        let ok = "app_id[IPTViewer1.IPTViewer] installing[100]\napp_id[IPTViewer1.IPTViewer] install completed\nspend time for wascmd is [1904]ms\n";
        assert!(check_install_output(ok).is_ok());
        let cert = "app_id[IPTViewer1.IPTViewer] install failed[118, -12], reason: Check certificate error : :Invalid certificate chain\nspend time for wascmd is [500]ms";
        assert_eq!(check_install_output(cert).unwrap_err().kind, Kind::CertificateRefused);
        let other = "app_id[x] install failed[118, -4], reason: operation not allowed\nspend time";
        assert_eq!(check_install_output(other).unwrap_err().kind, Kind::InstallRefused);
        let author = "install failed[118, -12], reason: author signature is not matched with the installed package";
        assert_eq!(check_install_output(author).unwrap_err().kind, Kind::OtherCopyInstalled);
    }
}
