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
pub fn parse_content_range(value: &str) -> Option<ContentRange> {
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
    }
}
