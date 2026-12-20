//! The user's Samsung certificate: made once by Samsung for the user's TVs, kept in a folder on
//! this device (never in the project), and reused for every install and update.
//!
//! - One key pair, made here; it never leaves this device.
//! - Samsung signs an author certificate (who made the app) and a distributor certificate that
//!   lists the TV IDs it may install on. Adding a TV keeps the author certificate and asks
//!   Samsung for a new distributor certificate with the longer list: the TV only accepts an
//!   update signed by the same author as the copy it has.
//! - Samsung's CA certificates complete each chain. They come from Samsung's Certificate
//!   Extension download, the first time they are needed.

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use der::asn1::{Ia5StringRef, SetOfVec, Utf8StringRef};
use der::{Any, Decode, EncodePem};
use rsa::RsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey, LineEnding};
use sha2::Sha256;
use x509_cert::Certificate as X509;
use x509_cert::attr::AttributeTypeAndValue;
use x509_cert::builder::{Builder, RequestBuilder};
use x509_cert::ext::pkix::SubjectAltName;
use x509_cert::ext::pkix::name::GeneralName;
use x509_cert::name::{Name, RdnSequence, RelativeDistinguishedName};

use crate::http::{self, Part};
use crate::sign::Signer;
use crate::signin::SamsungAccount;
use crate::text::certificates_from;
use crate::{Error, Kind, Result};

const AUTHORS: &str = "https://svdca.samsungqbe.com/apis/v3/authors";
const DISTRIBUTORS: &str = "https://svdca.samsungqbe.com/apis/v3/distributors";
const EXTENSION_INFO: &str = "https://download.tizen.org/sdk/tizenstudio/official/extension_info.xml";
const EXTENSION_FALLBACK: &str = "https://download.tizen.org/sdk/extensions/tizen-certificate-extension_2.0.70.zip";

/// The folder the certificate lives in.
pub struct Store {
    dir: PathBuf,
}

/// A loaded certificate, ready to sign with.
pub struct Certificate {
    key: RsaPrivateKey,
    author: Vec<u8>,
    distributor: Vec<u8>,
    author_ca: Vec<u8>,
    distributor_ca: Vec<u8>,
    /// The TV IDs the distributor certificate lists.
    pub duids: Vec<String>,
    /// When the first of the two certificates stops working (seconds since 1970).
    pub expires: u64,
    /// When both have started working.
    pub valid_from: u64,
}

impl Certificate {
    pub fn covers(&self, duid: &str) -> bool {
        self.duids.iter().any(|d| d == duid)
    }

    /// (author, distributor) signers for [`crate::sign::sign_package`].
    pub fn signers(&self) -> (Signer, Signer) {
        (
            Signer { key: self.key.clone(), chain: vec![self.author.clone(), self.author_ca.clone()] },
            Signer { key: self.key.clone(), chain: vec![self.distributor.clone(), self.distributor_ca.clone()] },
        )
    }

    pub fn expired(&self) -> bool {
        now() >= self.expires
    }

    /// Signs only after both certificates have started: the TV refuses one whose start time is
    /// still ahead of its clock. Samsung's start time is the moment it was made, so a fresh
    /// certificate may need a minute when this device's clock runs behind.
    pub fn check_times(&self) -> Result<()> {
        let n = now();
        if n + 60 < self.valid_from {
            return Err(Error::new(Kind::CertificateNotYetValid, format!("the certificate starts in {} seconds", self.valid_from - n)));
        }
        if n >= self.expires {
            return Err(Error::new(Kind::CertificateRefused, "the certificate has expired; sign in to Samsung again to renew it"));
        }
        Ok(())
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn times(der: &[u8]) -> Result<(u64, u64)> {
    let c = X509::from_der(der).map_err(|e| Error::new(Kind::BadFile, format!("certificate: {e}")))?;
    let v = &c.tbs_certificate.validity;
    Ok((v.not_before.to_unix_duration().as_secs(), v.not_after.to_unix_duration().as_secs()))
}

fn bad(what: &str) -> impl Fn(std::io::Error) -> Error + '_ {
    move |e| Error::new(Kind::Other, format!("{what}: {e}"))
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// The saved certificate, or None when there is none yet.
    pub fn load(&self) -> Option<Certificate> {
        let key = RsaPrivateKey::from_pkcs8_pem(&std::fs::read_to_string(self.path("key.pem")).ok()?).ok()?;
        let author = std::fs::read(self.path("author.cer")).ok()?;
        let distributor = std::fs::read(self.path("distributor.cer")).ok()?;
        let duids = std::fs::read_to_string(self.path("tvs.txt")).ok()?.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();
        let cas = self.saved_cas();
        let author_ca = issuer_of(&author, &cas)?;
        let distributor_ca = issuer_of(&distributor, &cas)?;
        let (a_from, a_to) = times(&author).ok()?;
        let (d_from, d_to) = times(&distributor).ok()?;
        Some(Certificate { key, author, distributor, author_ca, distributor_ca, duids, expires: a_to.min(d_to), valid_from: a_from.max(d_from) })
    }

    /// True when an author certificate exists: a new distributor certificate keeps it.
    pub fn has_author(&self) -> bool {
        self.path("key.pem").exists() && self.path("author.cer").exists()
    }

    /// Asks Samsung for a certificate that covers `duids` (plus the TVs already covered), and
    /// saves it. Keeps the existing author certificate when there is one and it still works.
    pub fn issue(&self, account: &SamsungAccount, duids: &[String], mut step: impl FnMut(&str)) -> Result<Certificate> {
        std::fs::create_dir_all(&self.dir).map_err(bad("could not make the certificate folder"))?;
        let agent = http::agent(Duration::from_secs(60));

        step("Getting Samsung's certificate files");
        let cas = self.cas(&agent)?;

        let mut all: Vec<String> = self.load().map(|c| c.duids).unwrap_or_default();
        for d in duids {
            if !all.contains(d) {
                all.push(d.clone());
            }
        }

        // keep the author (and its key) while it is valid: the TV only takes an update from the
        // author of the copy it has
        let keep = self.has_author()
            && std::fs::read(self.path("author.cer")).ok().and_then(|a| times(&a).ok()).is_some_and(|(_, to)| to > now() + 86_400);
        let key = if keep {
            RsaPrivateKey::from_pkcs8_pem(&std::fs::read_to_string(self.path("key.pem")).map_err(bad("could not read the key"))?)
                .map_err(|e| Error::new(Kind::BadFile, format!("key: {e}")))?
        } else {
            step("Making a key on this device");
            RsaPrivateKey::new(&mut rand::thread_rng(), 2048).map_err(|e| Error::new(Kind::Other, format!("key: {e}")))?
        };

        let author = if keep {
            std::fs::read(self.path("author.cer")).map_err(bad("could not read the author certificate"))?
        } else {
            step("Asking Samsung for your author certificate");
            let csr = request(&key, author_name()?, &[])?;
            ask_samsung(&agent, AUTHORS, account, &[], &csr, "author.csr")?
        };

        step("Asking Samsung for your TV certificate");
        let csr = request(&key, distributor_name(&account.email)?, &all)?;
        let distributor = ask_samsung(
            &agent,
            DISTRIBUTORS,
            account,
            &[("privilege_level", "public"), ("developer_type", "Individual")],
            &csr,
            "distributor.csr",
        )?;

        let author_ca = issuer_of(&author, &cas).ok_or_else(|| Error::new(Kind::Samsung, "Samsung's author certificate is from an unknown issuer"))?;
        let distributor_ca = issuer_of(&distributor, &cas).ok_or_else(|| Error::new(Kind::Samsung, "Samsung's TV certificate is from an unknown issuer"))?;

        // save: the key only when it is new
        if !keep {
            let pem = key.to_pkcs8_pem(LineEnding::LF).map_err(|e| Error::new(Kind::Other, format!("key: {e}")))?;
            write_private(&self.path("key.pem"), pem.as_bytes())?;
            std::fs::write(self.path("author.cer"), &author).map_err(bad("could not save the author certificate"))?;
        }
        std::fs::write(self.path("distributor.cer"), &distributor).map_err(bad("could not save the TV certificate"))?;
        std::fs::write(self.path("tvs.txt"), all.join("\n")).map_err(bad("could not save the TV list"))?;

        let (a_from, a_to) = times(&author)?;
        let (d_from, d_to) = times(&distributor)?;
        Ok(Certificate { key, author, distributor, author_ca, distributor_ca, duids: all, expires: a_to.min(d_to), valid_from: a_from.max(d_from) })
    }

    fn saved_cas(&self) -> Vec<Vec<u8>> {
        let Ok(entries) = std::fs::read_dir(self.path("ca")) else { return Vec::new() };
        entries.flatten().filter_map(|e| std::fs::read(e.path()).ok()).flat_map(|b| certificates_from(&b)).collect()
    }

    /// Samsung's CA certificates, downloaded the first time.
    fn cas(&self, agent: &ureq::Agent) -> Result<Vec<Vec<u8>>> {
        let saved = self.saved_cas();
        if !saved.is_empty() {
            return Ok(saved);
        }
        let zip = download_extension(agent)?;
        let mut found = Vec::new();
        collect_certs(&zip, 0, &mut found);
        if found.is_empty() {
            return Err(Error::new(Kind::Samsung, "Samsung's Certificate Extension had no CA certificates in it"));
        }
        let dir = self.path("ca");
        std::fs::create_dir_all(&dir).map_err(bad("could not make the CA folder"))?;
        for (name, bytes) in &found {
            std::fs::write(dir.join(name), bytes).map_err(bad("could not save a CA certificate"))?;
        }
        Ok(found.iter().flat_map(|(_, b)| certificates_from(b)).collect())
    }
}

/// Saves a private file; on Windows the folder is already private to the user (AppData).
fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    std::fs::write(path, bytes).map_err(bad("could not save the key"))
}

/// The CA certificate that issued `cert` (its subject is the certificate's issuer, and it is not
/// a root).
fn issuer_of(cert: &[u8], cas: &[Vec<u8>]) -> Option<Vec<u8>> {
    let leaf = X509::from_der(cert).ok()?;
    cas.iter()
        .find(|ca| {
            X509::from_der(ca).is_ok_and(|c| c.tbs_certificate.subject == leaf.tbs_certificate.issuer && c.tbs_certificate.subject != c.tbs_certificate.issuer)
        })
        .cloned()
}

fn author_name() -> Result<Name> {
    Name::from_str("CN=IPTViewer").map_err(|e| Error::new(Kind::Other, format!("name: {e}")))
}

/// "CN=TizenSDK" plus the account's email, as Tizen Studio asks.
fn distributor_name(email: &str) -> Result<Name> {
    let oops = |e: der::Error| Error::new(Kind::Other, format!("name: {e}"));
    let cn = AttributeTypeAndValue { oid: const_oid_cn(), value: Any::encode_from(&Utf8StringRef::new("TizenSDK").map_err(oops)?).map_err(oops)? };
    let mut rdns = vec![RelativeDistinguishedName::from(SetOfVec::try_from(vec![cn]).map_err(oops)?)];
    if !email.is_empty() && email.is_ascii() {
        let em = AttributeTypeAndValue { oid: const_oid_email(), value: Any::encode_from(&Ia5StringRef::new(email).map_err(oops)?).map_err(oops)? };
        rdns.push(RelativeDistinguishedName::from(SetOfVec::try_from(vec![em]).map_err(oops)?));
    }
    Ok(RdnSequence(rdns))
}

fn const_oid_cn() -> der::oid::ObjectIdentifier {
    der::oid::ObjectIdentifier::new_unwrap("2.5.4.3")
}
fn const_oid_email() -> der::oid::ObjectIdentifier {
    der::oid::ObjectIdentifier::new_unwrap("1.2.840.113549.1.9.1")
}

/// A certificate request (PEM) for `key`, listing the TV IDs when there are any.
fn request(key: &RsaPrivateKey, subject: Name, duids: &[String]) -> Result<Vec<u8>> {
    let oops = |e: &dyn std::fmt::Display| Error::new(Kind::Other, format!("certificate request: {e}"));
    let signer = SigningKey::<Sha256>::new(key.clone());
    let mut b = RequestBuilder::new(subject, &signer).map_err(|e| oops(&e))?;
    if !duids.is_empty() {
        let mut names = vec![GeneralName::UniformResourceIdentifier(Ia5StringRef::new("URN:tizen:packageid=").map_err(|e| oops(&e))?.into())];
        for d in duids {
            let uri = format!("URN:tizen:deviceid={d}");
            names.push(GeneralName::UniformResourceIdentifier(Ia5StringRef::new(&uri).map_err(|e| oops(&e))?.into()));
        }
        b.add_extension(&SubjectAltName(names)).map_err(|e| oops(&e))?;
    }
    let req = b.build::<rsa::pkcs1v15::Signature>().map_err(|e| oops(&e))?;
    Ok(req.to_pem(der::pem::LineEnding::LF).map_err(|e| oops(&e))?.into_bytes())
}

/// Sends a request to Samsung's certificate service and returns the certificate it signs (DER).
fn ask_samsung(agent: &ureq::Agent, url: &str, account: &SamsungAccount, extra: &[(&str, &str)], csr: &[u8], file: &str) -> Result<Vec<u8>> {
    let mut parts = vec![Part::Text("access_token", &account.access_token), Part::Text("user_id", &account.user_id)];
    for (k, v) in extra {
        parts.push(Part::Text(k, v));
    }
    parts.push(Part::Text("platform", "VD"));
    parts.push(Part::File("csr", file, csr));
    let (status, body) = http::post_form(agent, url, &parts)?;
    let text = String::from_utf8_lossy(&body);
    if status != 200 {
        let short: String = text.chars().take(300).collect();
        let kind = if status == 401 || status == 403 { Kind::SignInCancelled } else { Kind::Samsung };
        return Err(Error::new(kind, format!("Samsung answered {status}: {}", short.trim())));
    }
    certificates_from(&body)
        .into_iter()
        .next()
        .ok_or_else(|| Error::new(Kind::Samsung, format!("Samsung's answer had no certificate: {}", text.chars().take(200).collect::<String>())))
}

/// Samsung's Certificate Extension (a zip in a zip with a .jar inside that holds the CAs).
fn download_extension(agent: &ureq::Agent) -> Result<Vec<u8>> {
    let mut url = EXTENSION_FALLBACK.to_string();
    if let Ok((200, info)) = http::get(agent, EXTENSION_INFO, 1 << 20) {
        let info = String::from_utf8_lossy(&info);
        if let Some(i) = info.find("Samsung Certificate Extension") {
            let rest = &info[i..];
            if let (Some(a), Some(b)) = (rest.find("<repository>"), rest.find("</repository>")) {
                if a < b {
                    url = rest[a + "<repository>".len()..b].trim().to_string();
                }
            }
        }
    }
    let (status, bytes) = http::get(agent, &url, 200 << 20)?;
    if status != 200 {
        return Err(Error::new(Kind::Network, format!("Samsung's download server answered {status} for {url}")));
    }
    Ok(bytes)
}

/// Every .cer / .crt inside a zip, looking into zips and jars inside it.
fn collect_certs(bytes: &[u8], depth: u8, out: &mut Vec<(String, Vec<u8>)>) {
    use std::io::Read;
    let Ok(mut zip) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else { return };
    for i in 0..zip.len() {
        let Ok(mut f) = zip.by_index(i) else { continue };
        let name = f.name().to_lowercase();
        let base = f.name().rsplit('/').next().unwrap_or_default().to_string();
        let mut data = Vec::new();
        if name.ends_with(".cer") || name.ends_with(".crt") {
            if f.read_to_end(&mut data).is_ok() && !out.iter().any(|(n, _)| *n == base) {
                out.push((base, data));
            }
        } else if (name.ends_with(".zip") || name.ends_with(".jar")) && depth < 3 && f.read_to_end(&mut data).is_ok() {
            collect_certs(&data, depth + 1, out);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_list_the_tvs() {
        let key = RsaPrivateKey::new(&mut rand::thread_rng(), 1024).unwrap();
        let pem = request(&key, distributor_name("a@b.c").unwrap(), &["ABC123".into(), "DEF456".into()]).unwrap();
        let pem = String::from_utf8(pem).unwrap();
        assert!(pem.starts_with("-----BEGIN CERTIFICATE REQUEST-----"));
        let der = crate::text::certificates_from(pem.as_bytes()).remove(0);
        let req = x509_cert::request::CertReq::from_der(&der).unwrap();
        let text = String::from_utf8_lossy(&der).into_owned();
        assert!(text.contains("URN:tizen:deviceid=ABC123") && text.contains("URN:tizen:deviceid=DEF456") && text.contains("URN:tizen:packageid="));
        assert!(req.info.subject.to_string().contains("TizenSDK"));
    }

    #[test]
    fn finds_the_issuer() {
        // with Tizen Studio installed, its copies of Samsung's CAs are on disk
        let dir = Path::new("C:/tizen-studio/tools/certificate-manager/configuration/org.eclipse.osgi/402/0/.cp/res/ca");
        if !dir.exists() {
            eprintln!("skipped: no local copy of Samsung's CAs");
            return;
        }
        let cas: Vec<Vec<u8>> = std::fs::read_dir(dir).unwrap().flatten().filter_map(|e| std::fs::read(e.path()).ok()).flat_map(|b| certificates_from(&b)).collect();
        assert!(cas.len() >= 2);
    }
}
