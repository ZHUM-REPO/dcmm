//! Reads on in the log that the running game writes (`console.log`).

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;

/// A log grows to some megabytes in an evening; it is read in pieces.
const CHUNK: u64 = 1 << 20;
/// More than this is no line of a log.
const LONGEST: usize = 1 << 16;

/// What there is to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step<'a> {
    /// The game has begun its log anew: what was read before is over.
    Anew,
    Line(&'a str),
}

#[derive(Debug, Clone)]
pub struct Tail {
    path: PathBuf,
    from: u64,
    /// How the file began: the game empties it with every start.
    head: Vec<u8>,
    /// The end of the last piece, when its line was not finished.
    rest: Vec<u8>,
}

impl Tail {
    /// The log is read from its beginning.
    pub fn new(path: PathBuf) -> Tail {
        Tail { path, from: 0, head: Vec::new(), rest: Vec::new() }
    }

    /// Hands over every whole line since the last time. `None`: there is no
    /// log, or it is older than `started` (seconds since 1970) and belongs to
    /// an earlier session.
    pub fn read(&mut self, started: i64, mut each: impl FnMut(Step<'_>)) -> Option<()> {
        let mut file = File::open(&self.path).ok()?;
        let about = file.metadata().ok()?;
        if crate::util::mtime_millis(&about) / 1000 < started {
            return None;
        }
        let length = about.len();
        let mut head = vec![0; 64.min(length as usize)];
        file.read_exact(&mut head).ok()?;
        if length < self.from || !head.starts_with(&self.head) {
            (self.from, self.rest) = (0, Vec::new());
            each(Step::Anew);
        }
        self.head = head;
        file.seek(SeekFrom::Start(self.from)).ok()?;
        while self.from < length {
            let mut text = std::mem::take(&mut self.rest);
            let read = (&mut file).take(CHUNK.min(length - self.from)).read_to_end(&mut text).ok()?;
            if read == 0 {
                self.rest = text;
                break;
            }
            self.from += read as u64;
            let whole = text.iter().rposition(|b| *b == b'\n').map_or(0, |at| at + 1);
            for line in String::from_utf8_lossy(&text[..whole]).lines() {
                each(Step::Line(line));
            }
            self.rest = if text.len() - whole > LONGEST { Vec::new() } else { text.split_off(whole) };
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn whole_lines_come_once_and_a_new_log_is_noticed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("console.log");
        let mut tail = Tail::new(path.clone());
        let mut read = |started: i64| {
            let mut out = Vec::new();
            tail.read(started, |step| out.push(match step { Step::Anew => "(anew)".to_string(), Step::Line(line) => line.to_string() })).map(|()| out.join("|"))
        };
        assert_eq!(read(0), None);
        fs::write(&path, "one\ntwo\nthr").unwrap();
        assert_eq!(read(0).unwrap(), "one|two");
        assert_eq!(read(0).unwrap(), "");
        // A letter of two bytes, written in halves.
        fs::write(&path, b"one\ntwo\nthree \xc3").unwrap();
        assert_eq!(read(0).unwrap(), "");
        fs::write(&path, b"one\ntwo\nthree \xc3\xa4\n").unwrap();
        assert_eq!(read(0).unwrap(), "three \u{e4}");
        fs::write(&path, "1\n").unwrap();
        assert_eq!(read(0).unwrap(), "(anew)|1");
        assert_eq!(read(i64::MAX / 2), None, "from before the game was started");
    }
}
