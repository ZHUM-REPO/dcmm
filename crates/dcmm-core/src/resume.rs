//! Continuing a download where it stopped.
//!
//! A paused or interrupted download leaves its bytes in a part file, with a
//! small record of what the server said about the file. To continue, DCMM asks
//! for the rest with an HTTP `Range` request (and `If-Range`, so a file that
//! changed meanwhile is sent whole instead of being spliced onto the old
//! bytes). Nothing the server sends is added to the part before [`judge`]
//! has checked that it is exactly the missing rest of the same file.
//!
//! No network access here: the shell sends the requests.

use crate::error::{IoContext, Result};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

/// What is kept next to a part file so a later request can ask for exactly
/// the rest of the same file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PartRecord {
    /// GameBanana's id of the file; a part is only continued for that file.
    pub file_id: u64,
    /// The whole file's size as the server gave it (0: not known).
    #[serde(default)]
    pub total: u64,
    /// The server's validators for the file, sent back as `If-Range`.
    #[serde(default)]
    pub etag: Option<String>,
    #[serde(default)]
    pub last_modified: Option<String>,
    /// Set while the file is fetched in pieces ("faster downloads"): each
    /// piece has a file of its own ([`piece_path`]) until they are joined.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pieces: Vec<Piece>,
    /// The address the pieces came from, asked first when they continue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// The most pieces one file is fetched in at once.
pub const MAX_PIECES: usize = 4;

/// One piece of a file, fetched over a connection of its own: the bytes from
/// `start` to `end`, both included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Piece {
    pub start: u64,
    pub end: u64,
}

impl Piece {
    pub fn size(&self) -> u64 {
        self.end - self.start + 1
    }

    /// The `Range` header asking for the piece from `have` bytes into it.
    pub fn range_header(&self, have: u64) -> String {
        format!("bytes={}-{}", self.start + have, self.end)
    }
}

/// Splits a file of `total` bytes into at most `count` pieces of nearly the
/// same size, none smaller than `min` bytes: a smaller file gets fewer pieces.
pub fn split(total: u64, count: usize, min: u64) -> Vec<Piece> {
    if total == 0 {
        return Vec::new();
    }
    let count = (count.max(1) as u64).min((total / min.max(1)).max(1));
    let (base, extra) = (total / count, total % count);
    let mut pieces = Vec::with_capacity(count as usize);
    let mut start = 0;
    for i in 0..count {
        let size = base + u64::from(i < extra);
        pieces.push(Piece { start, end: start + size - 1 });
        start += size;
    }
    pieces
}

/// The pieces of a file of `total` bytes when the first piece is already
/// asked for: `first` stays as it is and the rest is split behind it.
pub fn split_after(first: Piece, total: u64, count: usize, min: u64) -> Vec<Piece> {
    let mut pieces = vec![first];
    let next = first.end + 1;
    if next < total {
        pieces.extend(
            split(total - next, count.saturating_sub(1).max(1), min)
                .into_iter()
                .map(|p| Piece { start: p.start + next, end: p.end + next }),
        );
    }
    pieces
}

/// The answer to the first request of a download in pieces,
/// `Range: bytes=0-<end>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirstAnswer {
    /// The server sends pieces: the file has `total` bytes and the answer
    /// holds bytes 0 to `end`.
    Pieces { total: u64, end: u64 },
    /// The server sends the whole file (it ignores ranges).
    Whole,
}

/// Judges the answer (HTTP 200 or 206) to the first request of a download in
/// pieces. An error means the answer is odd: the file is then fetched in one
/// piece, the ordinary way.
pub fn judge_first(
    want_end: u64,
    status: u16,
    content_range: Option<&str>,
    content_length: Option<u64>,
    multipart: bool,
) -> std::result::Result<FirstAnswer, String> {
    if status == 200 {
        return Ok(FirstAnswer::Whole);
    }
    if status != 206 {
        return Err(format!("the server answered with HTTP {status}"));
    }
    if multipart {
        return Err("the server sent several ranges at once".into());
    }
    let value = content_range.ok_or("the server sent part of the file without saying which part")?;
    let range = parse_content_range(value).ok_or_else(|| format!("the server's Content-Range {value:?} cannot be read"))?;
    // A file shorter than the piece asked for ends early; that is all.
    let expected_end = want_end.min(range.total - 1);
    if range.start != 0 || range.end != expected_end {
        return Err(format!("the server sent bytes {}-{} instead of 0-{expected_end}", range.start, range.end));
    }
    if content_length.is_some_and(|length| length != range.end + 1) {
        return Err("the answer's length does not match its range".into());
    }
    Ok(FirstAnswer::Pieces { total: range.total, end: range.end })
}

/// The answer to a request for (the rest of) a piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PieceAnswer {
    /// Exactly the bytes asked for.
    Bytes,
    /// The whole file: the server ignores ranges, or the file changed
    /// (`If-Range` no longer matches). The pieces cannot be used.
    Whole,
    /// Something else; the reason is for the log.
    Odd(String),
}

/// Judges the answer (HTTP 200 or 206) to `Range: bytes=<from>-<end>` for a
/// piece of a file of `total` bytes.
pub fn judge_piece(
    from: u64,
    end: u64,
    total: u64,
    status: u16,
    content_range: Option<&str>,
    content_length: Option<u64>,
    multipart: bool,
) -> PieceAnswer {
    match status {
        200 => PieceAnswer::Whole,
        206 => {
            if multipart {
                return PieceAnswer::Odd("the server sent several ranges at once".into());
            }
            let Some(range) = content_range.and_then(parse_content_range) else {
                return PieceAnswer::Odd(format!("unreadable Content-Range {content_range:?}"));
            };
            if (range.start, range.end, range.total) != (from, end, total) {
                return PieceAnswer::Odd(format!(
                    "the server sent bytes {}-{}/{} instead of {from}-{end}/{total}",
                    range.start, range.end, range.total
                ));
            }
            if content_length.is_some_and(|length| length != end - from + 1) {
                return PieceAnswer::Odd("the answer's length does not match its range".into());
            }
            PieceAnswer::Bytes
        }
        other => PieceAnswer::Odd(format!("the server answered with HTTP {other}")),
    }
}

impl PartRecord {
    /// The value for `If-Range`: a strong ETag, otherwise Last-Modified. A
    /// weak ETag (`W/"..."`) is not allowed in `If-Range` (RFC 9110, 13.1.5).
    pub fn if_range(&self) -> Option<&str> {
        let strong = self
            .etag
            .as_deref()
            .map(str::trim)
            .filter(|e| e.starts_with('"') && e.len() >= 2);
        strong.or_else(|| self.last_modified.as_deref().map(str::trim).filter(|v| !v.is_empty()))
    }
}

/// Where the bytes and the record of a file's part are kept.
pub fn part_paths(dir: &Path, file_id: u64) -> (PathBuf, PathBuf) {
    (dir.join(format!("{file_id}.part")), dir.join(format!("{file_id}.part.json")))
}

/// Where piece `index` of a file fetched in pieces is kept until the pieces
/// are joined into the file's part.
pub fn piece_path(dir: &Path, file_id: u64, index: usize) -> PathBuf {
    dir.join(format!("{file_id}.part.{index}"))
}

/// The file id of a name in the parts folder (`42.part`, `42.part.json`,
/// `42.part.3`), for cleaning up.
pub fn part_file_id(name: &str) -> Option<u64> {
    let (stem, rest) = name.split_once(".part")?;
    let known = rest.is_empty()
        || rest == ".json"
        || rest
            .strip_prefix('.')
            .and_then(|n| n.parse::<usize>().ok())
            .is_some_and(|n| n < MAX_PIECES);
    if !known || stem.is_empty() || !stem.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    stem.parse().ok()
}

/// The `Range` header asking for everything from `offset` on.
pub fn range_header(offset: u64) -> String {
    format!("bytes={offset}-")
}

/// A `Content-Range` header: `bytes <start>-<end>/<total>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentRange {
    pub start: u64,
    pub end: u64,
    pub total: u64,
}

/// Reads `bytes 100-199/200`. An unknown total (`*`), a reversed or
/// out-of-file range and anything else is refused.
pub(crate) fn parse_content_range(value: &str) -> Option<ContentRange> {
    let rest = value.trim().strip_prefix("bytes")?;
    // A separator is required: "bytes100-199/200" is not a range.
    if !rest.starts_with([' ', '\t']) {
        return None;
    }
    let (span, total) = rest.trim_start().split_once('/')?;
    let (start, end) = span.trim().split_once('-')?;
    let number = |s: &str| -> Option<u64> {
        let s = s.trim();
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())?
    };
    let range = ContentRange {
        start: number(start)?,
        end: number(end)?,
        total: number(total)?,
    };
    (range.start <= range.end && range.end < range.total).then_some(range)
}

/// What to do with the server's answer to a request for the rest of a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// The answer holds exactly the missing bytes: add them to the part.
    Append { total: u64 },
    /// The answer holds the whole file (the server ignores ranges, or the file
    /// changed since the part was saved): drop the part, write this answer.
    Whole,
    /// The part already holds the whole file.
    Complete,
    /// The answer cannot continue the part; drop it and ask for the whole file.
    Restart(String),
}

/// Judges the answer to `Range: bytes=<offset>-` (with `offset` > 0).
/// `known_total` is the size in the part's record (0: not known);
/// `multipart` is set when the answer is `multipart/byteranges`. An error is an
/// HTTP status that says nothing about ranges (404, 500, ...).
pub fn judge(
    offset: u64,
    known_total: u64,
    status: u16,
    content_range: Option<&str>,
    content_length: Option<u64>,
    multipart: bool,
) -> std::result::Result<Answer, String> {
    match status {
        206 => {
            if multipart {
                return Ok(Answer::Restart("the server sent several ranges at once".into()));
            }
            let Some(value) = content_range else {
                return Ok(Answer::Restart("the server sent part of the file without saying which part".into()));
            };
            let Some(range) = parse_content_range(value) else {
                return Ok(Answer::Restart(format!("the server's Content-Range {value:?} cannot be read")));
            };
            if range.start != offset {
                return Ok(Answer::Restart(format!(
                    "the server sent bytes from {} instead of {offset}",
                    range.start
                )));
            }
            if range.end + 1 != range.total {
                return Ok(Answer::Restart("the server did not send the rest of the file".into()));
            }
            if known_total > 0 && range.total != known_total {
                return Ok(Answer::Restart(format!(
                    "the file's size changed from {known_total} to {} bytes",
                    range.total
                )));
            }
            if let Some(length) = content_length {
                if length != range.end - range.start + 1 {
                    return Ok(Answer::Restart("the answer's length does not match its range".into()));
                }
            }
            Ok(Answer::Append { total: range.total })
        }
        200 => Ok(Answer::Whole),
        416 => {
            if known_total > 0 && offset == known_total {
                Ok(Answer::Complete)
            } else {
                Ok(Answer::Restart(format!("the server has no bytes after {offset}")))
            }
        }
        other => Err(format!("GameBanana answered with HTTP {other} for this file")),
    }
}

/// Whether a part is worth keeping after an HTTP error: only when the error
/// says "try again later" (timeouts, too many requests, server trouble).
pub fn keep_part_after(status: u16) -> bool {
    status == 408 || status == 429 || (500..=599).contains(&status)
}

/// An MD5 checksum as GameBanana writes it: 32 hexadecimal digits.
pub fn is_md5(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The MD5 checksum of a file, in lower-case hexadecimal.
pub fn md5_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).ctx("open", path)?;
    let mut hasher = Md5::new();
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        let n = file.read(&mut buffer).ctx("read", path)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_ranges_are_read_strictly() {
        assert_eq!(
            parse_content_range("bytes 100-199/200"),
            Some(ContentRange { start: 100, end: 199, total: 200 })
        );
        assert_eq!(
            parse_content_range("  bytes 0-0/1 "),
            Some(ContentRange { start: 0, end: 0, total: 1 })
        );
        for bad in [
            "bytes 100-199/*",
            "bytes */200",
            "bytes 200-100/300",
            "bytes 100-200/200",
            "bytes100-199/200",
            "items 0-1/2",
            "bytes -5-10/20",
            "bytes 1-2",
            "",
        ] {
            assert_eq!(parse_content_range(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn only_exactly_the_missing_rest_is_appended() {
        let rest = Some("bytes 400-999/1000");
        assert_eq!(judge(400, 1000, 206, rest, Some(600), false), Ok(Answer::Append { total: 1000 }));
        // The size was not known before: the answer's total counts.
        assert_eq!(judge(400, 0, 206, rest, None, false), Ok(Answer::Append { total: 1000 }));

        let restarts = |answer: std::result::Result<Answer, String>| matches!(answer, Ok(Answer::Restart(_)));
        assert!(restarts(judge(400, 1000, 206, Some("bytes 0-999/1000"), None, false)), "wrong start");
        assert!(restarts(judge(400, 1000, 206, Some("bytes 400-499/1000"), None, false)), "not the rest");
        assert!(restarts(judge(400, 1000, 206, Some("bytes 400-1199/1200"), None, false)), "size changed");
        assert!(restarts(judge(400, 1000, 206, rest, Some(599), false)), "length does not match");
        assert!(restarts(judge(400, 1000, 206, None, None, false)), "no Content-Range");
        assert!(restarts(judge(400, 1000, 206, Some("bytes 400-999/*"), None, false)), "unknown total");
        assert!(restarts(judge(400, 1000, 206, rest, None, true)), "multipart");
    }

    #[test]
    fn a_whole_file_an_empty_rest_and_errors_are_told_apart() {
        // The server ignored the range, or If-Range said the file changed.
        assert_eq!(judge(400, 1000, 200, None, Some(1000), false), Ok(Answer::Whole));
        // Nothing after the last byte: the part is complete...
        assert_eq!(judge(1000, 1000, 416, None, None, false), Ok(Answer::Complete));
        // ...unless the part is not the size the record says.
        assert!(matches!(judge(1200, 1000, 416, None, None, false), Ok(Answer::Restart(_))));
        assert!(matches!(judge(400, 0, 416, None, None, false), Ok(Answer::Restart(_))));
        assert!(judge(400, 1000, 404, None, None, false).is_err());
        assert!(judge(400, 1000, 503, None, None, false).is_err());

        assert!(keep_part_after(503) && keep_part_after(429) && keep_part_after(408));
        assert!(!keep_part_after(404) && !keep_part_after(403) && !keep_part_after(410));
    }

    #[test]
    fn if_range_uses_a_strong_etag_or_the_date() {
        let mut record = PartRecord {
            file_id: 7,
            total: 10,
            etag: Some("\"abc\"".into()),
            last_modified: Some("Wed, 16 Dec 2026 10:00:00 GMT".into()),
            ..Default::default()
        };
        assert_eq!(record.if_range(), Some("\"abc\""));
        record.etag = Some("W/\"abc\"".into());
        assert_eq!(record.if_range(), Some("Wed, 16 Dec 2026 10:00:00 GMT"));
        record.last_modified = None;
        assert_eq!(record.if_range(), None);
    }

    #[test]
    fn checksums_and_part_names() {
        let dir = tempfile::tempdir().unwrap();
        let empty = dir.path().join("empty");
        std::fs::write(&empty, b"").unwrap();
        assert_eq!(md5_file(&empty).unwrap(), "d41d8cd98f00b204e9800998ecf8427e");
        let abc = dir.path().join("abc");
        std::fs::write(&abc, b"abc").unwrap();
        assert_eq!(md5_file(&abc).unwrap(), "900150983cd24fb0d6963f7d28e17f72");
        // Larger than the read buffer.
        let big = dir.path().join("big");
        std::fs::write(&big, vec![b'a'; 1_000_000]).unwrap();
        assert_eq!(md5_file(&big).unwrap(), "7707d6ae4e027c70eea2a935c2296f21");

        assert!(is_md5("900150983CD24FB0D6963F7D28E17F72"));
        assert!(!is_md5("abc") && !is_md5("900150983cd24fb0d6963f7d28e17f7g"));

        let (part, record) = part_paths(dir.path(), 42);
        assert_eq!(part.file_name().unwrap(), "42.part");
        assert_eq!(record.file_name().unwrap(), "42.part.json");
        assert_eq!(piece_path(dir.path(), 42, 3).file_name().unwrap(), "42.part.3");
        for (name, id) in [("42.part", Some(42)), ("42.part.json", Some(42)), ("42.part.0", Some(42)), ("42.part.3", Some(42))] {
            assert_eq!(part_file_id(name), id, "{name}");
        }
        for name in ["42.part.4", "42.part.x", "x.part", ".part", "42.partial", "42", "4 2.part"] {
            assert_eq!(part_file_id(name), None, "{name}");
        }
    }

    #[test]
    fn a_file_is_split_into_nearly_equal_pieces() {
        let pieces = split(10, 4, 1);
        let sizes: Vec<u64> = pieces.iter().map(Piece::size).collect();
        assert_eq!(sizes, [3, 3, 2, 2]);
        assert_eq!(pieces[0], Piece { start: 0, end: 2 });
        assert_eq!(pieces[3], Piece { start: 8, end: 9 });
        // Pieces follow each other without a gap.
        for w in pieces.windows(2) {
            assert_eq!(w[0].end + 1, w[1].start);
        }
        // A small file gets fewer pieces; none is below the minimum.
        assert_eq!(split(5, 4, 2).len(), 2);
        assert_eq!(split(1, 4, 100), [Piece { start: 0, end: 0 }]);
        assert!(split(0, 4, 1).is_empty());
        assert_eq!(Piece { start: 100, end: 199 }.range_header(40), "bytes=140-199");
    }

    #[test]
    fn the_rest_is_split_behind_a_first_piece_already_asked_for() {
        let first = Piece { start: 0, end: 24 };
        let pieces = split_after(first, 100, 4, 1);
        assert_eq!(pieces[0], first);
        assert_eq!(pieces.len(), 4);
        assert_eq!(pieces[1].start, 25);
        assert_eq!(pieces.last().unwrap().end, 99);
        let total: u64 = pieces.iter().map(Piece::size).sum();
        assert_eq!(total, 100);
        // The first piece already holds the whole file.
        assert_eq!(split_after(Piece { start: 0, end: 9 }, 10, 4, 1), [Piece { start: 0, end: 9 }]);
    }

    #[test]
    fn the_first_answer_says_whether_pieces_work() {
        assert_eq!(
            judge_first(249, 206, Some("bytes 0-249/1000"), Some(250), false),
            Ok(FirstAnswer::Pieces { total: 1000, end: 249 })
        );
        // The file is shorter than the piece asked for.
        assert_eq!(
            judge_first(249, 206, Some("bytes 0-99/100"), Some(100), false),
            Ok(FirstAnswer::Pieces { total: 100, end: 99 })
        );
        assert_eq!(judge_first(249, 200, None, Some(1000), false), Ok(FirstAnswer::Whole));
        assert!(judge_first(249, 206, Some("bytes 10-249/1000"), None, false).is_err());
        assert!(judge_first(249, 206, Some("bytes 0-199/1000"), None, false).is_err());
        assert!(judge_first(249, 206, None, None, false).is_err());
        assert!(judge_first(249, 206, Some("bytes 0-249/1000"), Some(10), false).is_err());
        assert!(judge_first(249, 206, Some("bytes 0-249/1000"), None, true).is_err());
        assert!(judge_first(249, 416, None, None, false).is_err());
    }

    #[test]
    fn a_piece_takes_exactly_the_bytes_asked_for() {
        assert_eq!(judge_piece(400, 499, 1000, 206, Some("bytes 400-499/1000"), Some(100), false), PieceAnswer::Bytes);
        assert_eq!(judge_piece(400, 499, 1000, 200, None, Some(1000), false), PieceAnswer::Whole);
        let odd = |a: PieceAnswer| matches!(a, PieceAnswer::Odd(_));
        assert!(odd(judge_piece(400, 499, 1000, 206, Some("bytes 400-599/1000"), None, false)));
        assert!(odd(judge_piece(400, 499, 1000, 206, Some("bytes 400-499/1200"), None, false)));
        assert!(odd(judge_piece(400, 499, 1000, 206, Some("bytes 400-499/1000"), Some(99), false)));
        assert!(odd(judge_piece(400, 499, 1000, 206, None, None, false)));
        assert!(odd(judge_piece(400, 499, 1000, 206, Some("bytes 400-499/1000"), None, true)));
        assert!(odd(judge_piece(400, 499, 1000, 503, None, None, false)));
    }

    #[test]
    fn records_without_pieces_read_and_write_as_before() {
        let old = r#"{"fileId":5,"total":900,"etag":"\"e\"","lastModified":null}"#;
        let record: PartRecord = serde_json::from_str(old).unwrap();
        assert!(record.pieces.is_empty() && record.source.is_none());
        let written = serde_json::to_string(&record).unwrap();
        assert!(!written.contains("pieces") && !written.contains("source"), "{written}");
        let with = PartRecord { pieces: split(100, 2, 1), source: Some("https://x".into()), ..record };
        let again: PartRecord = serde_json::from_str(&serde_json::to_string(&with).unwrap()).unwrap();
        assert_eq!(again, with);
    }
}
