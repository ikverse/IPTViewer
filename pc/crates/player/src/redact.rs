//! Keeps stream addresses out of text that leaves this crate.
//!
//! Xtream stream addresses carry the username and password in the path
//! (`http://host/live/<user>/<pass>/<id>.ts`), and FFmpeg/mpv messages often quote them.
//! Every text built from mpv output passes through [`mask_urls`] before it is sent as an
//! event or printed.

/// Replaces every address in `text` with `scheme://host[:port]/…` (user:password, path,
/// query and fragment removed), also in URL-encoded form (`http%3A%2F%2F…`), and replaces
/// each of `secrets` (non-empty, at least 3 characters) with `…`.
pub fn mask_urls(text: &str, secrets: &[String]) -> String {
    let mut out = mask_plain(text);
    out = mask_encoded(&out);
    for s in secrets.iter().filter(|s| s.chars().count() >= 3) {
        out = replace_ignore_ascii_case(&out, s, "…");
        // Secrets may also appear URL-encoded.
        let enc = percent_encode(s);
        if enc != *s {
            out = replace_ignore_ascii_case(&out, &enc, "…");
        }
    }
    out
}

/// The parts of a stream address that must never be shown: user info and every path
/// segment of 3 or more characters (for Xtream: username, password, stream file).
pub fn secrets_of(url: &str) -> Vec<String> {
    let Some(i) = url.find("://") else { return Vec::new() };
    let rest = &url[i + 3..];
    let (authority, path) = match rest.find(['/', '?', '#']) {
        Some(j) => (&rest[..j], &rest[j..]),
        None => (rest, ""),
    };
    let mut out = Vec::new();
    if let Some(at) = authority.rfind('@') {
        for part in authority[..at].split(':') {
            out.push(percent_decode(part));
        }
    }
    for raw in path.split(['/', '?', '#', '&', '=']) {
        // Both as written in the address and decoded.
        out.push(raw.to_string());
        let seg = percent_decode(raw);
        // Also the bare stream id without its extension ("12345" from "12345.ts").
        if let Some((stem, _)) = seg.rsplit_once('.') {
            out.push(stem.to_string());
        }
        out.push(seg);
    }
    // Xtream route names are not secret; masking them would only garble messages.
    out.retain(|s| s.chars().count() >= 3 && !matches!(s.to_ascii_lowercase().as_str(), "live" | "movie" | "series"));
    out.sort_by_key(|s| std::cmp::Reverse(s.len())); // longest first
    out.dedup();
    out
}

fn is_scheme_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.'
}

/// End of an address: whitespace, quotes, angle brackets, or a closing bracket.
fn is_url_end(c: char) -> bool {
    c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '`' | ')' | ']' | '}' | ',')
}

fn mask_plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find("://") {
        // Walk back over the scheme.
        let before = &rest[..i];
        let scheme_start =
            before.char_indices().rev().take_while(|(_, c)| is_scheme_char(*c)).last().map(|(k, _)| k).unwrap_or(i);
        if scheme_start == i || !before[scheme_start..].starts_with(|c: char| c.is_ascii_alphabetic()) {
            out.push_str(&rest[..i + 3]);
            rest = &rest[i + 3..];
            continue;
        }
        out.push_str(&rest[..i + 3]);
        let after = &rest[i + 3..];
        let mut end = after.find(is_url_end).unwrap_or(after.len());
        // Sentence punctuation right after an address is not part of it ("...: HTTP 403").
        end = after[..end].trim_end_matches([':', ';', '.', '!']).len();
        let addr = &after[..end];
        let authority_end = addr.find(['/', '?', '#']).unwrap_or(addr.len());
        let authority = &addr[..authority_end];
        let host = authority.rsplit_once('@').map(|(_, h)| h).unwrap_or(authority);
        out.push_str(host);
        if authority_end < addr.len() || authority.contains('@') {
            out.push_str("/…");
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

fn mask_encoded(text: &str) -> String {
    const SEP: &str = "%3a%2f%2f";
    let lower = text.to_ascii_lowercase();
    if !lower.contains(SEP) {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut pos = 0;
    while let Some(off) = lower[pos..].find(SEP) {
        let i = pos + off;
        out.push_str(&text[pos..i + SEP.len()]);
        let after = &text[i + SEP.len()..];
        let end = after.find(is_url_end).unwrap_or(after.len());
        let addr = &after[..end];
        let la = addr.to_ascii_lowercase();
        // Encoded "/" "?" "#" "@" end the host part.
        let cut = ["%2f", "%3f", "%23", "/", "?", "#"].iter().filter_map(|p| la.find(p)).min().unwrap_or(addr.len());
        let authority = &addr[..cut];
        let la_auth = &la[..cut];
        let host = match la_auth.rfind("%40").or_else(|| la_auth.rfind('@')) {
            Some(at) => {
                let skip = if la_auth[at..].starts_with("%40") { 3 } else { 1 };
                &authority[at + skip..]
            }
            None => authority,
        };
        out.push_str(host);
        if cut < addr.len() || host.len() != authority.len() {
            out.push_str("%2F…");
        }
        pos = i + SEP.len() + end;
    }
    out.push_str(&text[pos..]);
    out
}

fn replace_ignore_ascii_case(hay: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return hay.to_string();
    }
    let lh = hay.to_ascii_lowercase();
    let ln = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(hay.len());
    let mut pos = 0;
    while let Some(off) = lh[pos..].find(&ln) {
        out.push_str(&hay[pos..pos + off]);
        out.push_str(with);
        pos += off + ln.len();
    }
    out.push_str(&hay[pos..]);
    out
}

fn percent_encode(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            o.push(b as char);
        } else {
            o.push_str(&format!("%{b:02X}"));
        }
    }
    o
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                o.push(v);
                i += 3;
                continue;
            }
        }
        o.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&o).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made-up address and login; not real.
    const URL: &str = "http://example.test:8080/live/demo_user/S3cretPass/12345.ts";

    fn assert_clean(s: &str) {
        for bad in ["S3cretPass", "s3cretpass", "demo_user", "12345"] {
            assert!(!s.contains(bad), "leaked {bad:?} in {s:?}");
        }
    }

    #[test]
    fn plain_address_keeps_only_scheme_and_host() {
        let s = mask_urls(&format!("ffmpeg: {URL}: HTTP error 403 Forbidden"), &[]);
        assert_eq!(s, "ffmpeg: http://example.test:8080/…: HTTP error 403 Forbidden");
        assert_clean(&s);
        let s = mask_urls(&format!("Opening '{URL}?token=abc#x'"), &[]);
        assert_eq!(s, "Opening 'http://example.test:8080/…'");
    }

    #[test]
    fn user_info_is_removed() {
        let s = mask_urls("failed https://demo_user:S3cretPass@example.test/movie/1.m3u8 now", &[]);
        assert_eq!(s, "failed https://example.test/… now");
        assert_clean(&s);
        let s = mask_urls("at http://demo_user:S3cretPass@example.test", &[]);
        assert_eq!(s, "at http://example.test/…");
        assert_clean(&s);
    }

    #[test]
    fn url_encoded_address_is_masked() {
        let enc = "http%3A%2F%2Fexample.test%3A8080%2Flive%2Fdemo_user%2FS3cretPass%2F12345.ts";
        let s = mask_urls(&format!("bad url {enc} here"), &[]);
        assert_eq!(s, "bad url http%3A%2F%2Fexample.test%3A8080%2F… here");
        assert_clean(&s);
        let s = mask_urls(&format!("x {}", enc.to_ascii_lowercase()), &[]);
        assert_clean(&s);
    }

    #[test]
    fn schemeless_fragments_are_masked_with_secrets() {
        let secrets = secrets_of(URL);
        assert!(secrets.contains(&"S3cretPass".to_string()));
        assert!(secrets.contains(&"demo_user".to_string()));
        let s = mask_urls("hls: segment /live/demo_user/S3cretPass/12345.ts failed (id 12345)", &secrets);
        assert_clean(&s);
        assert_eq!(s, "hls: segment /live/…/…/… failed (id …)");
        // Encoded secret
        let secrets = secrets_of("http://h.test/live/u_ser/p%40ss!/1.ts");
        let s = mask_urls("error p%40ss! and p@ss!", &secrets);
        assert!(!s.contains("ss!"), "{s}");
    }

    #[test]
    fn text_without_addresses_is_unchanged() {
        let t = "The stream could not be opened (loading failed)";
        assert_eq!(mask_urls(t, &[]), t);
        assert_eq!(mask_urls("ratio 3:1 and a://", &[]), "ratio 3:1 and a://");
        assert_eq!(mask_urls("", &secrets_of(URL)), "");
    }

    #[test]
    fn secrets_of_ignores_short_parts_and_bad_input() {
        assert!(secrets_of("not a url").is_empty());
        let s = secrets_of("http://h.test/a/bc/def");
        assert_eq!(s, vec!["def".to_string()]);
    }
}
