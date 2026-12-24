//! Makes `src/data/old-tables.bin`: fingerprints of what changed in the game's
//! tables from version to version (see `oldtables.rs`).
//!
//! It reads the public record of the game's files that SteamDatabase keeps, in
//! which each version of the game is a commit and the tables are there as text:
//!
//! ```text
//! git clone --filter=blob:none --no-checkout --single-branch \
//!     https://github.com/SteamDatabase/GameTracking-Deadlock tracking
//! cargo run --release -p dcmm-core --example old_tables -- tracking crates/dcmm-core/src/data/old-tables.bin
//! ```
//!
//! Only numbers go into the file, no name and no value of the game.

use dcmm_core::kv3::Node;
use dcmm_core::oldtables::{Maker, OldTables, Prints, Version};
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

const FOLDER: &str = "game/citadel/pak01_dir/scripts";

type Error = Box<dyn std::error::Error>;

fn git(repo: &str, args: &[&str]) -> Result<String, Error> {
    let out = Command::new("git").arg("-C").arg(repo).args(args).stderr(Stdio::inherit()).output()?;
    if !out.status.success() {
        return Err(format!("git {} failed", args.join(" ")).into());
    }
    Ok(String::from_utf8(out.stdout)?)
}

struct Commit {
    id: String,
    version: Version,
}

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [repo, target] = args.as_slice() else { return Err("needed: the record of the game's files, and the file to write".into()) };

    // Every commit but the first is named after the game's version.
    let mut commits = Vec::new();
    for line in git(repo, &["log", "--reverse", "--format=%H %ct %s"])?.lines() {
        let mut words = line.split(' ');
        let (Some(id), Some(time), Some(build)) = (words.next(), words.next(), words.next()) else { continue };
        let Ok(build) = build.parse() else { continue };
        let day = (time.parse::<u64>()? / 86_400) as u16;
        commits.push(Commit { id: id.to_string(), version: Version { build, day } });
    }
    let newest = commits.iter().map(|c| c.version.build).max().unwrap_or(0);
    println!("{} versions of the game, the newest is {newest}", commits.len());

    // Each table's versions, as the files' own numbers.
    let mut files: BTreeMap<String, Vec<(Version, String)>> = BTreeMap::new();
    for commit in &commits {
        for line in git(repo, &["ls-tree", "-r", &commit.id, FOLDER])?.lines() {
            let Some((what, path)) = line.split_once('\t') else { continue };
            let Some(table) = path.strip_prefix("game/citadel/pak01_dir/").filter(|p| p.ends_with(".vdata")) else { continue };
            let blob = what.rsplit(' ').next().unwrap_or_default().to_string();
            let versions = files.entry(format!("{table}_c")).or_default();
            if versions.last().is_none_or(|(_, last)| *last != blob) {
                versions.push((commit.version, blob));
            }
        }
    }

    let mut cat = Command::new("git").arg("-C").arg(repo).args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut ask = cat.stdin.take().ok_or("no way to ask git")?;
    let mut answer = BufReader::new(cat.stdout.take().ok_or("no answer from git")?);
    let mut tables = BTreeMap::new();
    for (path, versions) in files {
        let mut maker = Maker::default();
        for (version, blob) in &versions {
            writeln!(ask, "{blob}")?;
            ask.flush()?;
            let mut head = String::new();
            answer.read_line(&mut head)?;
            let size: usize = head.trim().rsplit(' ').next().unwrap_or_default().parse()?;
            let mut text = vec![0; size + 1];
            answer.read_exact(&mut text)?;
            let table = Text { bytes: &text[..size], at: 0 }.value().map_err(|e| format!("{path} of version {}: {e}", version.build))?;
            maker.add(*version, &Prints::of(&table));
        }
        let table = maker.done();
        println!("{path}: {} versions, {} changes", table.versions().len(), table.len());
        tables.insert(path, table);
    }
    drop(ask);
    cat.wait()?;

    let all = OldTables::new(newest, tables);
    let bytes = all.write();
    if OldTables::read(&bytes)? != all {
        return Err("the file does not read as it was written".into());
    }
    std::fs::write(target, &bytes)?;
    println!("{target}: {} bytes", bytes.len());
    Ok(())
}

/// Reads KV3 text. What a value is meant for (`resource_name:"..."`) is left out.
struct Text<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Text<'_> {
    fn rest(&self) -> &[u8] {
        &self.bytes[self.at.min(self.bytes.len())..]
    }

    fn until(&mut self, end: &[u8]) {
        while !self.rest().is_empty() && !self.rest().starts_with(end) {
            self.at += 1;
        }
        self.at += end.len();
    }

    /// The next letter that means something.
    fn next(&mut self) -> Result<u8, String> {
        loop {
            let rest = self.rest();
            match rest.first() {
                None => return Err("the text ends too early".into()),
                Some(b' ' | b'\t' | b'\r' | b'\n' | b',') => self.at += 1,
                _ if rest.starts_with(b"//") => self.until(b"\n"),
                _ if rest.starts_with(b"/*") => self.until(b"*/"),
                _ if rest.starts_with(b"<!--") => self.until(b"-->"),
                Some(letter) => return Ok(*letter),
            }
        }
    }

    fn word(&mut self) -> String {
        let long = self.rest().iter().take_while(|b| b.is_ascii_alphanumeric() || b"_.-+|".contains(b)).count();
        let word = String::from_utf8_lossy(&self.rest()[..long]).into_owned();
        self.at += long;
        word
    }

    fn quoted(&mut self) -> String {
        const LONG: &[u8] = b"\"\"\"";
        if self.rest().starts_with(LONG) {
            self.at += LONG.len();
            let from = self.at;
            self.until(LONG);
            let text = String::from_utf8_lossy(&self.bytes[from..self.at - LONG.len()]).into_owned();
            return text.trim_start_matches(['\r', '\n']).trim_end_matches('\n').to_string();
        }
        self.at += 1;
        let mut out = Vec::new();
        while let Some(&letter) = self.rest().first() {
            self.at += 1;
            match letter {
                b'"' => break,
                b'\\' => {
                    let next = self.rest().first().copied().unwrap_or_default();
                    self.at += 1;
                    out.push(match next {
                        b'n' => b'\n',
                        b't' => b'\t',
                        other => other,
                    });
                }
                other => out.push(other),
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    fn value(&mut self) -> Result<Node, String> {
        match self.next()? {
            b'{' => {
                self.at += 1;
                let mut members = Vec::new();
                while self.next()? != b'}' {
                    let name = if self.next()? == b'"' { self.quoted() } else { self.word() };
                    if self.next()? != b'=' {
                        return Err(format!("no value for {name:?}"));
                    }
                    self.at += 1;
                    members.push((name, self.value()?));
                }
                self.at += 1;
                Ok(Node::Object(members))
            }
            b'[' => {
                self.at += 1;
                let mut items = Vec::new();
                while self.next()? != b']' {
                    items.push(self.value()?);
                }
                self.at += 1;
                Ok(Node::List(items))
            }
            b'#' => {
                self.until(b"]");
                Ok(Node::Blob(0))
            }
            b'"' => Ok(Node::Text(self.quoted())),
            _ => {
                let word = self.word();
                if self.rest().first() == Some(&b':') {
                    self.at += 1;
                    return self.value();
                }
                match word.as_str() {
                    "null" => Ok(Node::Null),
                    "true" => Ok(Node::Bool(true)),
                    "false" => Ok(Node::Bool(false)),
                    _ => word.parse().map(Node::Int).or_else(|_| word.parse().map(Node::UInt)).or_else(|_| word.parse().map(Node::Float)).map_err(|_| format!("what is {word:?}, at {}?", self.at)),
                }
            }
        }
    }
}
