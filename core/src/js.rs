//! Small helpers that reproduce JavaScript string behaviour exactly, so the ported rules give
//! the same output as `mockup/src/shared.js`.

use fancy_regex::Regex;

/// The characters JavaScript's `\s` and `String.prototype.trim` treat as white space.
/// (Rust's `char::is_whitespace` differs: it includes U+0085 and leaves out U+FEFF.)
pub(crate) const WS_CLASS: &str = r"\t\n\x0B\x0C\r \x{A0}\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}";

pub(crate) fn is_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}'
        | '\u{2028}' | '\u{2029}' | '\u{202F}' | '\u{205F}' | '\u{3000}' | '\u{FEFF}')
}

/// `String.prototype.trim`.
pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches(is_ws)
}

/// `s.replace(/\s+/g, ' ')`.
pub(crate) fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_ws = false;
    for c in s.chars() {
        if is_ws(c) {
            if !in_ws {
                out.push(' ');
            }
            in_ws = true;
        } else {
            out.push(c);
            in_ws = false;
        }
    }
    out
}

/// `s.length` (UTF-16 code units).
pub(crate) fn len16(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}

/// Compiles a pattern written with two shorthands: `WS` stands for the JavaScript white-space
/// set (use it inside a class: `[WS]`), and digits are always written `[0-9]`, because Rust's
/// `\d` matches every script's digits while JavaScript's matches only ASCII.
pub(crate) fn rx(pattern: &str) -> Regex {
    Regex::new(&pattern.replace("WS", WS_CLASS)).expect("valid pattern")
}

/// A pattern that must run on the slow engine (it looks before or after its match, or uses
/// `\b`), with a stand-in: the same pattern without those looks, which runs on the fast
/// engine. The stand-in matches wherever the pattern could, so when it finds nothing the
/// pattern is skipped; the result is the same, only sooner (most names hold no match).
pub(crate) struct Gated {
    re: Regex,
    gate: Regex,
}

impl Gated {
    /// `looks`: the parts of `pattern` the stand-in leaves out (zero-width checks only, so
    /// leaving them out can only widen what it matches).
    pub(crate) fn new(pattern: &str, looks: &[&str]) -> Self {
        let mut gate = pattern.to_string();
        for l in looks {
            gate = gate.replace(l, "");
        }
        Gated { re: rx(pattern), gate: rx(&gate) }
    }
}

/// A pattern the helpers below run: a plain one, or one with a fast stand-in.
pub(crate) trait Pattern {
    fn regex(&self) -> &Regex;
    /// False only when the pattern surely finds nothing in `s`.
    fn could_match(&self, _s: &str) -> bool {
        true
    }
}

impl Pattern for Regex {
    fn regex(&self) -> &Regex {
        self
    }
}

impl Pattern for Gated {
    fn regex(&self) -> &Regex {
        &self.re
    }
    fn could_match(&self, s: &str) -> bool {
        self.gate.is_match(s).expect("regex runs")
    }
}

impl<T: Pattern> Pattern for std::sync::LazyLock<T> {
    fn regex(&self) -> &Regex {
        (**self).regex()
    }
    fn could_match(&self, s: &str) -> bool {
        (**self).could_match(s)
    }
}

/// A case-insensitive spelling of an ASCII word (`"uhd"` -> `[uU][hH][dD]`). JavaScript's `/i`
/// without the `u` flag folds only ASCII here; Rust's `(?i)` would also let `ſ` match `s`
/// and the Kelvin sign match `k`.
pub(crate) fn ci(word: &str) -> String {
    word.chars()
        .map(|c| {
            if c.is_ascii_alphabetic() {
                format!("[{}{}]", c.to_ascii_lowercase(), c.to_ascii_uppercase())
            } else if c.is_ascii_alphanumeric() {
                c.to_string()
            } else {
                format!("\\{c}")
            }
        })
        .collect()
}

/// `re.replace(s, f)` / `re.replace_all(s, f)` with a closure over the captures.
pub(crate) fn replace_with(
    re: &impl Pattern,
    s: &str,
    all: bool,
    mut f: impl FnMut(&fancy_regex::Captures<str>) -> String,
) -> String {
    if !re.could_match(s) {
        return s.to_string();
    }
    let re = re.regex();
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    for caps in re.captures_iter(s) {
        let caps = caps.expect("regex runs");
        let m = caps.get(0).unwrap();
        out.push_str(&s[last..m.start()]);
        out.push_str(&f(&caps));
        last = m.end();
        if !all {
            break;
        }
    }
    out.push_str(&s[last..]);
    out
}

pub(crate) fn replace_str(re: &impl Pattern, s: &str, all: bool, with: &str) -> String {
    replace_with(re, s, all, |_| with.to_string())
}

pub(crate) fn is_match(re: &impl Pattern, s: &str) -> bool {
    if !re.could_match(s) {
        return false;
    }
    let re = re.regex();
    re.is_match(s).expect("regex runs")
}
