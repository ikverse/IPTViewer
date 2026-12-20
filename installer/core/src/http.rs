//! Web requests: Samsung's certificate service, Samsung's download server and the TV's own
//! information page. Answers with an error status are returned, not thrown, so the caller can
//! show Samsung's message.

use std::time::Duration;

use crate::{Error, Kind, Result};

pub fn agent(timeout: Duration) -> ureq::Agent {
    let tls = ureq::tls::TlsConfig::builder()
        .provider(ureq::tls::TlsProvider::NativeTls)
        .root_certs(ureq::tls::RootCerts::PlatformVerifier)
        .build();
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .tls_config(tls)
        .user_agent("IPTViewer Installer")
        .build()
        .into()
}

fn net_err(what: &str, e: ureq::Error) -> Error {
    Error::new(Kind::Network, format!("{what}: {e}"))
}

/// GET; returns (status, body). `limit` caps the body size.
pub fn get(agent: &ureq::Agent, url: &str, limit: u64) -> Result<(u16, Vec<u8>)> {
    let mut resp = agent.get(url).call().map_err(|e| net_err(url, e))?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().with_config().limit(limit).read_to_vec().map_err(|e| net_err(url, e))?;
    Ok((status, body))
}

/// One part of a multipart form.
pub enum Part<'a> {
    Text(&'a str, &'a str),
    /// (field name, file name, bytes)
    File(&'a str, &'a str, &'a [u8]),
}

/// POST multipart/form-data; returns (status, body).
pub fn post_form(agent: &ureq::Agent, url: &str, parts: &[Part]) -> Result<(u16, Vec<u8>)> {
    let boundary = format!("----IPTViewerInstaller{:016x}", rand::random::<u64>());
    let mut body = Vec::new();
    for part in parts {
        body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        match part {
            Part::Text(name, value) => {
                body.extend_from_slice(format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes());
                body.extend_from_slice(value.as_bytes());
            }
            Part::File(name, file, bytes) => {
                body.extend_from_slice(
                    format!("Content-Disposition: form-data; name=\"{name}\"; filename=\"{file}\"\r\nContent-Type: application/octet-stream\r\n\r\n").as_bytes(),
                );
                body.extend_from_slice(bytes);
            }
        }
        body.extend_from_slice(b"\r\n");
    }
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    let mut resp = agent
        .post(url)
        .header("Content-Type", &format!("multipart/form-data; boundary={boundary}"))
        .send(&body[..])
        .map_err(|e| net_err(url, e))?;
    let status = resp.status().as_u16();
    let body = resp.body_mut().with_config().limit(10 << 20).read_to_vec().map_err(|e| net_err(url, e))?;
    Ok((status, body))
}
