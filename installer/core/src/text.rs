//! Small text helpers: base64 as Tizen Studio writes it, file names in signature files, form
//! bodies and PEM files.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

/// Base64 in lines of 76 characters joined by "\n", as in Tizen Studio's signature files.
pub fn b64_lines(bytes: &[u8]) -> String {
    let flat = STANDARD.encode(bytes);
    let mut out = String::with_capacity(flat.len() + flat.len() / 76);
    for (i, chunk) in flat.as_bytes().chunks(76).enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(std::str::from_utf8(chunk).unwrap_or_default());
    }
    out
}

pub fn b64_decode(text: &str) -> Option<Vec<u8>> {
    let clean: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    STANDARD.decode(clean).ok()
}

/// A file's path as a signature's Reference URI: "/" and other reserved characters percent
/// encoded ("fonts/Manrope[wght].ttf" -> "fonts%2FManrope%5Bwght%5D.ttf"), as Tizen Studio does.
pub fn uri_encode(path: &str) -> String {
    const KEEP: &[u8] = b"-_.~!$'()*+,;=:@";
    let mut out = String::with_capacity(path.len());
    for &b in path.as_bytes() {
        if b.is_ascii_alphanumeric() || KEEP.contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Decodes one application/x-www-form-urlencoded value ("+" is a space).
pub fn form_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < bytes.len() => {
                match u8::from_str_radix(std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        out.push(v);
                        i += 2;
                    }
                    Err(_) => out.push(b'%'),
                }
            }
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The fields of a form body, decoded.
pub fn form_fields(body: &str) -> Vec<(String, String)> {
    body.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (form_decode(k), form_decode(v)),
            None => (form_decode(p), String::new()),
        })
        .collect()
}

/// The DER bytes of every "-----BEGIN CERTIFICATE-----" block in a text, or the bytes themselves
/// when they are already DER.
pub fn certificates_from(bytes: &[u8]) -> Vec<Vec<u8>> {
    let text = String::from_utf8_lossy(bytes);
    if !text.contains("-----BEGIN") {
        // DER starts with a SEQUENCE; otherwise it may be bare base64
        if bytes.first() == Some(&0x30) {
            return vec![bytes.to_vec()];
        }
        return b64_decode(&text).filter(|d| d.first() == Some(&0x30)).into_iter().collect();
    }
    let mut out = Vec::new();
    let mut rest = text.as_ref();
    while let Some(start) = rest.find("-----BEGIN") {
        let after = &rest[start..];
        let Some(body_start) = after.find('\n') else { break };
        let Some(end) = after.find("-----END") else { break };
        if end > body_start {
            if let Some(der) = b64_decode(&after[body_start..end]) {
                out.push(der);
            }
        }
        rest = &after[end + 8..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_like_tizen_studio() {
        assert_eq!(uri_encode("fonts/Manrope[wght].ttf"), "fonts%2FManrope%5Bwght%5D.ttf");
        assert_eq!(uri_encode("fonts/NotoSansArabic[wdth,wght].ttf"), "fonts%2FNotoSansArabic%5Bwdth,wght%5D.ttf");
        assert_eq!(uri_encode("styles/app.css"), "styles%2Fapp.css");
        assert_eq!(uri_encode("a b&c"), "a%20b%26c");
    }

    #[test]
    fn form() {
        assert_eq!(form_decode("a%7B%22x%22%3A1%7D+b"), "a{\"x\":1} b");
        assert_eq!(form_decode("100%"), "100%");
        let f = form_fields("code=%7B%7D&state=ab");
        assert_eq!(f, vec![("code".into(), "{}".into()), ("state".into(), "ab".into())]);
    }

    #[test]
    fn lines_of_76() {
        let s = b64_lines(&[7u8; 120]);
        let lines: Vec<&str> = s.split('\n').collect();
        assert_eq!(lines[0].len(), 76);
        assert_eq!(lines.len(), 3);
    }
}
