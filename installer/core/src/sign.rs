//! Signs an app file (.wgt) the way Tizen Studio does: an author signature over every file, then
//! a distributor signature over every file and the author signature (W3C widget signatures:
//! SHA-512 digests, RSA-SHA512, exclusive canonical form).
//!
//! The XML is written in canonical form already, so what is signed is exactly the bytes in the
//! file (with the namespace the canonical form adds). `tests` checks this against a package
//! signed by Tizen Studio.

use std::io::{Cursor, Read, Write};

use rsa::RsaPrivateKey;
use rsa::pkcs1v15::SigningKey;
use rsa::signature::{SignatureEncoding, Signer as _};
use sha2::{Digest, Sha512};

use crate::text::{b64_lines, uri_encode};
use crate::{Error, Kind, Result};

const NS: &str = "http://www.w3.org/2000/09/xmldsig#";

/// A key and its certificate chain (the certificate first, then the CA that issued it), DER.
pub struct Signer {
    pub key: RsaPrivateKey,
    pub chain: Vec<Vec<u8>>,
}

#[derive(Clone, Copy)]
pub enum Role {
    Author,
    Distributor,
}

impl Role {
    fn id(self) -> &'static str {
        match self {
            Role::Author => "AuthorSignature",
            Role::Distributor => "DistributorSignature",
        }
    }
    fn uri(self) -> &'static str {
        match self {
            Role::Author => "role-author",
            Role::Distributor => "role-distributor",
        }
    }
}

fn is_signature_file(name: &str) -> bool {
    name == "author-signature.xml" || (name.starts_with("signature") && name.ends_with(".xml") && !name.contains('/'))
}

/// The files of a .wgt (or zip), without any old signatures, sorted by name.
pub fn read_package(wgt: &[u8]) -> Result<Vec<(String, Vec<u8>)>> {
    let mut zip = zip::ZipArchive::new(Cursor::new(wgt))?;
    let mut files = Vec::new();
    for i in 0..zip.len() {
        let mut f = zip.by_index(i)?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().replace('\\', "/");
        if is_signature_file(&name) {
            continue;
        }
        let mut data = Vec::with_capacity(f.size() as usize);
        f.read_to_end(&mut data).map_err(|e| Error::new(Kind::BadFile, e.to_string()))?;
        files.push((name, data));
    }
    if !files.iter().any(|(n, _)| n == "config.xml") {
        return Err(Error::new(Kind::BadFile, "the app file has no config.xml"));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(files)
}

/// Signs the app: returns the new .wgt with author-signature.xml and signature1.xml.
pub fn sign_package(wgt: &[u8], author: &Signer, distributor: &Signer) -> Result<Vec<u8>> {
    let mut files = read_package(wgt)?;
    let author_xml = signature_xml(Role::Author, &files, author)?;
    files.push(("author-signature.xml".into(), author_xml.into_bytes()));
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let dist_xml = signature_xml(Role::Distributor, &files, distributor)?;
    files.push(("signature1.xml".into(), dist_xml.into_bytes()));

    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in &files {
        out.start_file(name.as_str(), opts)?;
        out.write_all(data).map_err(|e| Error::new(Kind::Other, e.to_string()))?;
    }
    Ok(out.finish()?.into_inner())
}

/// The signature's properties block, as it stands in the file.
fn prop_object(role: Role) -> String {
    let id = role.id();
    format!(
        "<Object Id=\"prop\"><SignatureProperties xmlns:dsp=\"http://www.w3.org/2009/xmldsig-properties\">\
<SignatureProperty Id=\"profile\" Target=\"#{id}\"><dsp:Profile URI=\"http://www.w3.org/ns/widgets-digsig#profile\"></dsp:Profile></SignatureProperty>\
<SignatureProperty Id=\"role\" Target=\"#{id}\"><dsp:Role URI=\"http://www.w3.org/ns/widgets-digsig#{}\"></dsp:Role></SignatureProperty>\
<SignatureProperty Id=\"identifier\" Target=\"#{id}\"><dsp:Identifier></dsp:Identifier></SignatureProperty>\
</SignatureProperties></Object>",
        role.uri()
    )
}

/// The properties block in canonical form (C14N 1.1): it inherits the signature's namespace.
fn prop_canonical(role: Role) -> String {
    prop_object(role).replacen("<Object Id=\"prop\">", &format!("<Object xmlns=\"{NS}\" Id=\"prop\">"), 1)
}

fn digest_b64(data: &[u8]) -> String {
    b64_lines(&Sha512::digest(data))
}

/// The inside of SignedInfo, as it stands in the file.
fn signed_info_inner(role: Role, files: &[(String, Vec<u8>)]) -> String {
    let mut s = String::from(
        "\n<CanonicalizationMethod Algorithm=\"http://www.w3.org/2001/10/xml-exc-c14n#\"></CanonicalizationMethod>\n\
<SignatureMethod Algorithm=\"http://www.w3.org/2001/04/xmldsig-more#rsa-sha512\"></SignatureMethod>\n",
    );
    for (name, data) in files {
        s.push_str(&format!(
            "<Reference URI=\"{}\">\n<DigestMethod Algorithm=\"http://www.w3.org/2001/04/xmlenc#sha512\"></DigestMethod>\n<DigestValue>{}</DigestValue>\n</Reference>\n",
            uri_encode(name),
            digest_b64(data)
        ));
    }
    s.push_str(&format!(
        "<Reference URI=\"#prop\">\n<Transforms>\n<Transform Algorithm=\"http://www.w3.org/2006/12/xml-c14n11\"></Transform>\n</Transforms>\n\
<DigestMethod Algorithm=\"http://www.w3.org/2001/04/xmlenc#sha512\"></DigestMethod>\n<DigestValue>{}</DigestValue>\n</Reference>\n",
        digest_b64(prop_canonical(role).as_bytes())
    ));
    s
}

/// SignedInfo in exclusive canonical form: what the RSA signature covers.
fn signed_info_canonical(inner: &str) -> String {
    format!("<SignedInfo xmlns=\"{NS}\">{inner}</SignedInfo>")
}

fn document(role: Role, inner: &str, signature: &[u8], chain: &[Vec<u8>]) -> String {
    let mut s = format!("<Signature xmlns=\"{NS}\" Id=\"{}\">\n<SignedInfo>{inner}</SignedInfo>\n", role.id());
    s.push_str(&format!("<SignatureValue>\n{}\n</SignatureValue>\n<KeyInfo>\n<X509Data>\n", b64_lines(signature)));
    for cert in chain {
        s.push_str(&format!("<X509Certificate>\n{}\n</X509Certificate>\n", b64_lines(cert)));
    }
    s.push_str("</X509Data>\n</KeyInfo>\n");
    s.push_str(&prop_object(role));
    s.push_str("\n</Signature>");
    s
}

fn signature_xml(role: Role, files: &[(String, Vec<u8>)], signer: &Signer) -> Result<String> {
    let inner = signed_info_inner(role, files);
    let key = SigningKey::<Sha512>::new(signer.key.clone());
    let sig = key
        .try_sign(signed_info_canonical(&inner).as_bytes())
        .map_err(|e| Error::new(Kind::Other, format!("signing failed: {e}")))?;
    Ok(document(role, &inner, &sig.to_bytes(), &signer.chain))
}

#[cfg(test)]
mod tests {
    //! Checks the signature format against a package signed by Tizen Studio. The package is not
    //! in the project (its certificate names the user): set IPTVIEWER_REFERENCE_WGT to its path
    //! to run the comparison; without it these checks are skipped.

    use super::*;
    use rsa::pkcs1v15::VerifyingKey;
    use rsa::pkcs8::DecodePublicKey;
    use rsa::signature::Verifier;
    use x509_cert::der::{Decode, Encode};

    fn reference() -> Option<Vec<(String, Vec<u8>)>> {
        let path = std::env::var("IPTVIEWER_REFERENCE_WGT").ok()?;
        let bytes = std::fs::read(path).ok()?;
        let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
        let mut out = Vec::new();
        for i in 0..zip.len() {
            let mut f = zip.by_index(i).ok()?;
            let mut d = Vec::new();
            f.read_to_end(&mut d).ok()?;
            out.push((f.name().to_string(), d));
        }
        Some(out)
    }

    fn between<'a>(s: &'a str, a: &str, b: &str) -> &'a str {
        let i = s.find(a).unwrap() + a.len();
        let j = s[i..].find(b).unwrap() + i;
        &s[i..j]
    }

    fn check_role(all: &[(String, Vec<u8>)], role: Role, file: &str) {
        let xml = String::from_utf8(all.iter().find(|(n, _)| n == file).unwrap().1.clone()).unwrap();
        let mut files: Vec<(String, Vec<u8>)> = all
            .iter()
            .filter(|(n, _)| match role {
                Role::Author => !is_signature_file(n),
                Role::Distributor => !is_signature_file(n) || n == "author-signature.xml",
            })
            .cloned()
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));

        // 1. our SignedInfo is byte for byte Tizen Studio's
        let inner = signed_info_inner(role, &files);
        assert_eq!(inner, between(&xml, "<SignedInfo>", "</SignedInfo>"), "{file}: SignedInfo differs");

        // 2. Tizen Studio's signature verifies over our canonical form
        let sig = crate::text::b64_decode(between(&xml, "<SignatureValue>", "</SignatureValue>")).unwrap();
        let cert_der = crate::text::b64_decode(between(&xml, "<X509Certificate>", "</X509Certificate>")).unwrap();
        let cert = x509_cert::Certificate::from_der(&cert_der).unwrap();
        let spki = cert.tbs_certificate.subject_public_key_info.to_der().unwrap();
        let public = rsa::RsaPublicKey::from_public_key_der(&spki).unwrap();
        let vk = VerifyingKey::<Sha512>::new(public);
        let sig = rsa::pkcs1v15::Signature::try_from(sig.as_slice()).unwrap();
        vk.verify(signed_info_canonical(&inner).as_bytes(), &sig).expect("signature does not verify over our canonical SignedInfo");

        // 3. the whole document is laid out the same way
        let chain: Vec<Vec<u8>> = xml
            .split("<X509Certificate>")
            .skip(1)
            .map(|p| crate::text::b64_decode(&p[..p.find("</X509Certificate>").unwrap()]).unwrap())
            .collect();
        let rebuilt = document(role, &inner, &crate::text::b64_decode(between(&xml, "<SignatureValue>", "</SignatureValue>")).unwrap(), &chain);
        assert_eq!(rebuilt, xml, "{file}: layout differs");
    }

    #[test]
    fn matches_tizen_studio() {
        let Some(all) = reference() else {
            eprintln!("skipped: IPTVIEWER_REFERENCE_WGT not set");
            return;
        };
        check_role(&all, Role::Author, "author-signature.xml");
        check_role(&all, Role::Distributor, "signature1.xml");
    }

    #[test]
    fn signs_and_verifies() {
        // a throwaway key: the output must verify with it and keep every file
        let mut rng = rand::thread_rng();
        let key = RsaPrivateKey::new(&mut rng, 1024).unwrap();
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let o = zip::write::SimpleFileOptions::default();
        for (n, d) in [("config.xml", &b"<widget/>"[..]), ("fonts/A[b].ttf", b"x"), ("signature1.xml", b"old")] {
            z.start_file(n, o).unwrap();
            z.write_all(d).unwrap();
        }
        let wgt = z.finish().unwrap().into_inner();
        let s = Signer { key: key.clone(), chain: vec![vec![0x30, 0]] };
        let s2 = Signer { key: key.clone(), chain: vec![vec![0x30, 0]] };
        let signed = sign_package(&wgt, &s, &s2).unwrap();
        let mut zip = zip::ZipArchive::new(Cursor::new(signed)).unwrap();
        let names: Vec<String> = (0..zip.len()).map(|i| zip.by_index(i).unwrap().name().to_string()).collect();
        assert_eq!(names, ["author-signature.xml", "config.xml", "fonts/A[b].ttf", "signature1.xml"]);
        let mut xml = String::new();
        zip.by_name("signature1.xml").unwrap().read_to_string(&mut xml).unwrap();
        assert!(xml.contains("URI=\"author-signature.xml\""));
        assert!(xml.contains("URI=\"fonts%2FA%5Bb%5D.ttf\""));
        let inner = between(&xml, "<SignedInfo>", "</SignedInfo>");
        let sig = crate::text::b64_decode(between(&xml, "<SignatureValue>", "</SignatureValue>")).unwrap();
        let vk = VerifyingKey::<Sha512>::new(key.to_public_key());
        vk.verify(signed_info_canonical(inner).as_bytes(), &rsa::pkcs1v15::Signature::try_from(sig.as_slice()).unwrap()).unwrap();
    }
}
