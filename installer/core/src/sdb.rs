//! The TV's developer connection ("sdb", port 26101). It is the same message format as
//! Android's adb: 24-byte headers, numbered streams, a "shell:" service that runs one command and
//! a "sync:" service that receives files.
//!
//! The TV only accepts it from the address typed into its Developer mode window, and only after
//! the TV was restarted.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use crate::{Error, Kind, Result};

pub const PORT: u16 = 26101;

const fn cmd(s: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*s)
}
const CNXN: u32 = cmd(b"CNXN");
const AUTH: u32 = cmd(b"AUTH");
const OPEN: u32 = cmd(b"OPEN");
const OKAY: u32 = cmd(b"OKAY");
const CLSE: u32 = cmd(b"CLSE");
const WRTE: u32 = cmd(b"WRTE");

/// What we offer: adb's first protocol version and 4 KB messages, as the community installers do.
const VERSION: u32 = 0x0100_0000;
const OUR_MAX_DATA: u32 = 4096;

struct Packet {
    command: u32,
    arg0: u32,
    arg1: u32,
    data: Vec<u8>,
}

pub struct Sdb {
    stream: TcpStream,
    max_data: usize,
    next_id: u32,
}

/// Where a pushed app file goes on the TV (Tizen Studio uses the same folder).
pub const TV_TEMP_DIR: &str = "/home/owner/share/tmp/sdk_tools";

impl Sdb {
    /// Connects and does the handshake. Fails fast when nothing answers.
    pub fn connect(ip: &str) -> Result<Sdb> {
        let addr: SocketAddr = (ip, PORT)
            .to_socket_addrs()
            .map_err(|e| Error::new(Kind::TvNotReachable, format!("bad address {ip}: {e}")))?
            .next()
            .ok_or_else(|| Error::new(Kind::TvNotReachable, format!("bad address {ip}")))?;
        let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5)).map_err(|e| {
            let mut err = Error::from(e);
            if err.kind == Kind::Other || err.kind == Kind::TvNotReachable {
                // a TV that is on but has developer mode off simply does not answer on this port
                err.kind = Kind::TvRefused;
            }
            err.detail = format!("could not open the developer connection to {ip}: {}", err.detail);
            err
        })?;
        stream.set_nodelay(true).ok();
        stream.set_read_timeout(Some(Duration::from_secs(15)))?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))?;
        let mut sdb = Sdb { stream, max_data: OUR_MAX_DATA as usize, next_id: 1 };
        sdb.write_packet(CNXN, VERSION, OUR_MAX_DATA, b"host::\0")?;
        loop {
            let p = sdb.read_packet().map_err(|mut e| {
                // the TV closes a connection from an address it was not told about
                if matches!(e.kind, Kind::TvNotReachable) {
                    e.kind = Kind::TvRefused;
                }
                e.detail = format!("the TV did not accept the developer connection: {}", e.detail);
                e
            })?;
            match p.command {
                CNXN => {
                    if p.arg1 > 64 {
                        sdb.max_data = (p.arg1 as usize).min(OUR_MAX_DATA as usize);
                    }
                    return Ok(sdb);
                }
                AUTH => return Err(Error::new(Kind::TvRefused, "the TV asked for a key; developer mode may not be on")),
                _ => continue,
            }
        }
    }

    fn write_packet(&mut self, command: u32, arg0: u32, arg1: u32, data: &[u8]) -> Result<()> {
        let sum: u32 = data.iter().fold(0u32, |s, &b| s.wrapping_add(b as u32));
        let mut buf = Vec::with_capacity(24 + data.len());
        for v in [command, arg0, arg1, data.len() as u32, sum, command ^ 0xFFFF_FFFF] {
            buf.extend_from_slice(&v.to_le_bytes());
        }
        buf.extend_from_slice(data);
        self.stream.write_all(&buf)?;
        Ok(())
    }

    fn read_packet(&mut self) -> Result<Packet> {
        let mut h = [0u8; 24];
        self.stream.read_exact(&mut h)?;
        let word = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
        let (command, arg0, arg1, len) = (word(0), word(4), word(8), word(12) as usize);
        if len > 1 << 20 {
            return Err(Error::new(Kind::TvNotReachable, format!("unexpected message from the TV ({len} bytes)")));
        }
        let mut data = vec![0u8; len];
        self.stream.read_exact(&mut data)?;
        Ok(Packet { command, arg0, arg1, data })
    }

    /// Opens a service ("shell:...", "sync:") and returns (our id, the TV's id).
    fn open(&mut self, service: &str) -> Result<(u32, u32)> {
        let local = self.next_id;
        self.next_id += 1;
        let mut name = service.as_bytes().to_vec();
        name.push(0);
        self.write_packet(OPEN, local, 0, &name)?;
        loop {
            let p = self.read_packet()?;
            if p.arg1 != local {
                continue;
            }
            match p.command {
                OKAY => return Ok((local, p.arg0)),
                CLSE => return Err(Error::new(Kind::TvRefused, format!("the TV refused \"{service}\""))),
                _ => continue,
            }
        }
    }

    /// Runs one command on the TV and returns what it printed. `on_line` sees each line as it
    /// arrives; when `done` says the output is complete the stream is closed without waiting for
    /// the TV (some TVs leave it open).
    pub fn shell(&mut self, command: &str, timeout: Duration, mut on_line: impl FnMut(&str), done: impl Fn(&str) -> bool) -> Result<String> {
        let (local, remote) = self.open(&format!("shell:{command}"))?;
        // a long command (an install) may be quiet for a while: wait up to `timeout` for each part
        self.stream.set_read_timeout(Some(timeout))?;
        let result = self.shell_loop(command, local, remote, &mut on_line, &done);
        self.stream.set_read_timeout(Some(Duration::from_secs(15))).ok();
        result
    }

    fn shell_loop(&mut self, command: &str, local: u32, remote: u32, on_line: &mut impl FnMut(&str), done: &impl Fn(&str) -> bool) -> Result<String> {
        let mut out = String::new();
        let mut line = String::new();
        loop {
            let p = self.read_packet().map_err(|mut e| {
                e.detail = format!("no answer to \"{command}\" ({}); the TV said: {}", e.detail, out.trim());
                e
            })?;
            if p.arg1 != local {
                continue;
            }
            match p.command {
                WRTE => {
                    self.write_packet(OKAY, local, remote, &[])?;
                    let text = String::from_utf8_lossy(&p.data);
                    out.push_str(&text);
                    for ch in text.chars() {
                        if ch == '\n' || ch == '\r' {
                            if !line.trim().is_empty() {
                                on_line(line.trim());
                            }
                            line.clear();
                        } else {
                            line.push(ch);
                        }
                    }
                    if done(&out) {
                        if !line.trim().is_empty() {
                            on_line(line.trim());
                        }
                        self.write_packet(CLSE, local, remote, &[]).ok();
                        return Ok(out);
                    }
                }
                CLSE => {
                    if !line.trim().is_empty() {
                        on_line(line.trim());
                    }
                    self.write_packet(CLSE, local, remote, &[]).ok();
                    return Ok(out);
                }
                _ => {}
            }
        }
    }

    /// A short command whose whole answer is wanted.
    pub fn run(&mut self, command: &str) -> Result<String> {
        self.shell(command, Duration::from_secs(30), |_| {}, |_| false)
    }

    /// Sends a file to the TV. `progress` gets (bytes sent, total).
    pub fn push(&mut self, remote_path: &str, data: &[u8], mut progress: impl FnMut(usize, usize)) -> Result<()> {
        let (local, remote) = self.open("sync:")?;
        let mut replies = Vec::new();

        let target = format!("{remote_path},33261"); // a plain file, mode 0755
        let mut send = b"SEND".to_vec();
        send.extend_from_slice(&(target.len() as u32).to_le_bytes());
        send.extend_from_slice(target.as_bytes());
        self.write_and_wait(local, remote, &send, &mut replies)?;

        let chunk = self.max_data - 8;
        let mut sent = 0;
        progress(0, data.len());
        for piece in data.chunks(chunk) {
            let mut msg = Vec::with_capacity(8 + piece.len());
            msg.extend_from_slice(b"DATA");
            msg.extend_from_slice(&(piece.len() as u32).to_le_bytes());
            msg.extend_from_slice(piece);
            self.write_and_wait(local, remote, &msg, &mut replies)?;
            if replies.starts_with(b"FAIL") {
                break;
            }
            sent += piece.len();
            progress(sent, data.len());
        }

        let mtime = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0);
        let mut doneb = b"DONE".to_vec();
        doneb.extend_from_slice(&mtime.to_le_bytes());
        if !replies.starts_with(b"FAIL") {
            self.write_and_wait(local, remote, &doneb, &mut replies)?;
        }
        // the TV answers DONE with "OKAY" or "FAIL" + message
        let started = Instant::now();
        while replies.len() < 8 && started.elapsed() < Duration::from_secs(60) {
            let p = self.read_packet()?;
            if p.arg1 != local {
                continue;
            }
            match p.command {
                WRTE => {
                    self.write_packet(OKAY, local, remote, &[])?;
                    replies.extend_from_slice(&p.data);
                }
                CLSE => break,
                _ => {}
            }
        }
        let mut quit = b"QUIT".to_vec();
        quit.extend_from_slice(&0u32.to_le_bytes());
        self.write_packet(WRTE, local, remote, &quit).ok();
        self.write_packet(CLSE, local, remote, &[]).ok();

        if replies.starts_with(b"OKAY") {
            Ok(())
        } else if replies.starts_with(b"FAIL") {
            let msg = String::from_utf8_lossy(replies.get(8..).unwrap_or_default()).into_owned();
            Err(Error::new(Kind::InstallRefused, format!("the TV would not take the file: {msg}")))
        } else {
            Err(Error::new(Kind::TvNotReachable, "the TV did not confirm the file"))
        }
    }

    /// Sends one message on a stream and waits for the TV's OKAY. Data the TV sends meanwhile
    /// (a sync reply) is kept in `replies`.
    fn write_and_wait(&mut self, local: u32, remote: u32, data: &[u8], replies: &mut Vec<u8>) -> Result<()> {
        self.write_packet(WRTE, local, remote, data)?;
        loop {
            let p = self.read_packet()?;
            if p.arg1 != local {
                continue;
            }
            match p.command {
                OKAY => return Ok(()),
                WRTE => {
                    self.write_packet(OKAY, local, remote, &[])?;
                    replies.extend_from_slice(&p.data);
                }
                CLSE => return Err(Error::new(Kind::TvNotReachable, "the TV closed the file transfer")),
                _ => {}
            }
        }
    }
}
