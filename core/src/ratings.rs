//! IMDb ratings, read from IMDb's own daily file on the device that shows them.
//!
//! The file ([`RATINGS_URL`]) is one gzip of about 9 MB holding a line per title: its IMDb
//! number, its rating and how many people voted. [`RatingsReader`] takes it in pieces as they
//! arrive, unpacks them with 32 KB of memory and keeps only the titles asked for, so a TV never
//! holds the file, and other work can run between two pieces.
//!
//! IMDb allows personal, non-commercial use only and forbids passing the data on: each device
//! downloads the file itself, and ratings are never synced or shipped with the app.
//! Settings must show [`IMDB_CREDIT`].

use miniz_oxide::inflate::stream::{inflate, InflateState};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};
use serde::{Deserialize, Serialize};

use crate::Error;

/// IMDb's ratings file, renewed by IMDb every day.
pub const RATINGS_URL: &str = "https://datasets.imdbws.com/title.ratings.tsv.gz";

/// The line IMDb asks for wherever its data is used.
pub const IMDB_CREDIT: &str = "Information courtesy of IMDb (https://www.imdb.com). Used with permission.";

/// One title's rating.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rating {
    /// the rating times ten: 8.8 is 88
    pub tenths: u8,
    pub votes: u32,
}

impl Rating {
    /// "8.8"
    pub fn label(&self) -> String {
        format!("{}.{}", self.tenths / 10, self.tenths % 10)
    }

    /// The votes shortened: "950", "12K", "2.1M".
    pub fn votes_label(&self) -> String {
        match self.votes {
            v if v < 1_000 => v.to_string(),
            // 999,500 and more would round to "1000K"
            v if v < 999_500 => format!("{}K", (v + 500) / 1_000),
            v => {
                let t = (v as u64 + 50_000) / 100_000;
                if t.is_multiple_of(10) { format!("{}M", t / 10) } else { format!("{}.{}M", t / 10, t % 10) }
            }
        }
    }
}

/// "tt0068646" -> 68646.
pub fn imdb_number(id: &str) -> Option<u32> {
    let digits = id.strip_prefix("tt")?;
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// Unpacks a gzip of text lines, taken in pieces of any size, with 32 KB of memory.
pub(crate) struct Lines {
    state: Box<InflateState>,
    /// the start of the file, kept until the gzip header is complete
    head: Option<Vec<u8>>,
    /// the line being read (it can span two pieces)
    line: Vec<u8>,
    ended: bool,
}

impl Lines {
    pub(crate) fn new() -> Lines {
        Lines { state: InflateState::new_boxed(DataFormat::Raw), head: Some(vec![]), line: Vec::with_capacity(256), ended: false }
    }

    /// The next piece of the file; `each` gets every line that is complete.
    pub(crate) fn feed(&mut self, piece: &[u8], each: &mut impl FnMut(&[u8])) -> Result<(), Error> {
        if let Some(head) = &mut self.head {
            head.extend_from_slice(piece);
            let Some(n) = header_len(head)? else { return Ok(()) };
            let head = self.head.take().unwrap_or_default();
            return self.unpack(&head[n..], each);
        }
        self.unpack(piece, each)
    }

    fn unpack(&mut self, mut piece: &[u8], each: &mut impl FnMut(&[u8])) -> Result<(), Error> {
        let mut out = [0u8; 16 * 1024];
        while !self.ended {
            let r = inflate(&mut self.state, piece, &mut out, MZFlush::None);
            piece = &piece[r.bytes_consumed..];
            let mut rest = &out[..r.bytes_written];
            while let Some(i) = rest.iter().position(|b| *b == b'\n') {
                self.line.extend_from_slice(&rest[..i]);
                each(&self.line);
                self.line.clear();
                rest = &rest[i + 1..];
            }
            self.line.extend_from_slice(rest);
            match r.status {
                Ok(MZStatus::StreamEnd) => self.ended = true,
                // nothing more to do until the next piece
                Err(MZError::Buf) => break,
                Ok(_) if piece.is_empty() && r.bytes_written < out.len() => break,
                Ok(_) => {}
                Err(_) => return Err(broken()),
            }
        }
        Ok(())
    }

    /// Whether the whole file was read: false when it was cut short.
    pub(crate) fn ended(&self) -> bool {
        self.ended
    }
}

/// Reads the ratings file in pieces and keeps the wanted titles.
pub struct RatingsReader {
    lines: Lines,
    /// the wanted IMDb numbers, sorted
    wanted: Vec<u32>,
    found: Vec<(u32, Rating)>,
}

impl RatingsReader {
    pub fn new(mut wanted: Vec<u32>) -> RatingsReader {
        wanted.sort_unstable();
        wanted.dedup();
        RatingsReader { lines: Lines::new(), wanted, found: vec![] }
    }

    /// The next piece of the file, of any size.
    pub fn feed(&mut self, piece: &[u8]) -> Result<(), Error> {
        let (wanted, found) = (&self.wanted, &mut self.found);
        self.lines.feed(piece, &mut |line| found.extend(read_line(line, wanted)))
    }

    /// The ratings found, sorted by IMDb number. An error when the file was cut short: the
    /// ratings saved before are then kept.
    pub fn finish(mut self) -> Result<Vec<(u32, Rating)>, Error> {
        if !self.lines.ended() {
            return Err(broken());
        }
        self.found.sort_unstable_by_key(|f| f.0);
        Ok(self.found)
    }
}

fn broken() -> Error {
    Error::Parse("the file is damaged or incomplete".into())
}

/// "tt0068646\t9.2\t2100000", when it is one of the wanted.
fn read_line(line: &[u8], wanted: &[u32]) -> Option<(u32, Rating)> {
    let mut parts = std::str::from_utf8(line).ok()?.trim_end().split('\t');
    let n = imdb_number(parts.next()?)?;
    wanted.binary_search(&n).ok()?;
    let rating: f64 = parts.next()?.parse().ok()?;
    let votes = parts.next()?.parse().ok()?;
    (0.0..=10.0).contains(&rating).then(|| (n, Rating { tenths: (rating * 10.0).round() as u8, votes }))
}

/// Where the packed data starts in a gzip file; `None` when more of the file is needed.
fn header_len(b: &[u8]) -> Result<Option<usize>, Error> {
    if b.len() < 10 {
        return Ok(None);
    }
    if b[0] != 0x1f || b[1] != 0x8b || b[2] != 8 {
        return Err(broken());
    }
    let flags = b[3];
    let mut at = 10;
    if flags & 4 != 0 {
        let Some(n) = b.get(at..at + 2) else { return Ok(None) };
        at += 2 + u16::from_le_bytes([n[0], n[1]]) as usize;
    }
    // the file's name, then a comment: each ends with a zero
    for f in [8, 16] {
        if flags & f != 0 {
            let Some(end) = b.get(at..).and_then(|r| r.iter().position(|x| *x == 0)) else { return Ok(None) };
            at += end + 1;
        }
    }
    if flags & 2 != 0 {
        at += 2;
    }
    Ok((b.len() >= at).then_some(at))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A gzip of `text`, with a file name in its header as IMDb's may have.
    fn gzip(text: &str) -> Vec<u8> {
        let mut v = vec![0x1f, 0x8b, 8, 8, 0, 0, 0, 0, 0, 3];
        v.extend_from_slice(b"title.ratings.tsv\0");
        v.extend(miniz_oxide::deflate::compress_to_vec(text.as_bytes(), 6));
        v.extend_from_slice(&[0; 8]); // checksum and size, not read
        v
    }

    fn made_up() -> String {
        let mut t = String::from("tconst\taverageRating\tnumVotes\n");
        for i in 1..=20_000u32 {
            t.push_str(&format!("tt{i:07}\t{}.{}\t{}\n", 1 + i % 9, i % 10, i * 3));
        }
        t
    }

    #[test]
    fn keeps_only_the_wanted_whatever_the_pieces() {
        let file = gzip(&made_up());
        for size in [1, 7, 1000, 65536, file.len()] {
            let mut r = RatingsReader::new(vec![19_999, 12, 12, 9_000_000]);
            for p in file.chunks(size) {
                r.feed(p).unwrap();
            }
            let want = [(12, Rating { tenths: 42, votes: 36 }), (19_999, Rating { tenths: 29, votes: 59_997 })];
            assert_eq!(r.finish().unwrap(), want, "pieces of {size}");
        }
    }

    #[test]
    fn a_cut_or_wrong_file_is_an_error() {
        let file = gzip(&made_up());
        let mut r = RatingsReader::new(vec![12]);
        r.feed(&file[..file.len() / 2]).unwrap();
        assert!(r.finish().is_err());
        assert!(RatingsReader::new(vec![12]).feed(b"<html>not the file</html>").is_err());
    }

    #[test]
    fn labels() {
        let v = |votes| Rating { tenths: 88, votes }.votes_label();
        assert_eq!(Rating { tenths: 88, votes: 1 }.label(), "8.8");
        assert_eq!(Rating { tenths: 100, votes: 1 }.label(), "10.0");
        assert_eq!([v(950), v(1_000), v(12_400), v(999_499), v(999_500), v(2_100_000)], ["950", "1K", "12K", "999K", "1M", "2.1M"]);
        assert_eq!(imdb_number("tt0068646"), Some(68646));
        assert_eq!(imdb_number("nm0000338"), None);
    }
}
