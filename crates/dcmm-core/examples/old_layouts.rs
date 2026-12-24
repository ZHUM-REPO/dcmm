//! Makes `src/data/old-layouts.bin`: when each part of the game's layouts came
//! to them (see `layouts.rs`).
//!
//! It reads the public record of the game's files that SteamDatabase keeps, in
//! which each version of the game is a commit and the layouts are there as text:
//!
//! ```text
//! git clone --filter=blob:none --no-checkout --single-branch \
//!     https://github.com/SteamDatabase/GameTracking-Deadlock tracking
//! cargo run --release -p dcmm-core --example old_layouts -- tracking crates/dcmm-core/src/data/old-layouts.bin
//! ```
//!
//! Only numbers go into the file, no name of the game.

use dcmm_core::layouts::History;
use std::collections::{BTreeSet, HashMap};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Command, Stdio};

/// The game's own layouts, and those of the engine.
const FOLDERS: [&str; 2] = ["game/citadel/pak01_dir/", "game/core/pak01_dir/"];

type Error = Box<dyn std::error::Error>;

fn main() -> Result<(), Error> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [repo, target] = args.as_slice() else { return Err("needed: the record of the game's files, and the file to write".into()) };

    let mut log = Command::new("git");
    log.arg("-C").arg(repo).args(["log", "--reverse", "--raw", "--no-abbrev", "--no-renames", "--format=C %ct", "--"]).args(FOLDERS.map(|f| format!("{f}panorama/layout")));
    let log = log.stderr(Stdio::inherit()).output()?;
    if !log.status.success() {
        return Err("git log failed".into());
    }
    let mut cat = Command::new("git").arg("-C").arg(repo).args(["cat-file", "--batch"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut ask = cat.stdin.take().ok_or("no way to ask git")?;
    let mut answer = BufReader::new(cat.stdout.take().ok_or("no answer from git")?);

    let mut history = History::default();
    let mut now: HashMap<String, BTreeSet<String>> = HashMap::new();
    let (mut day, mut versions) = (0u16, 0);
    for line in String::from_utf8(log.stdout)?.lines() {
        if let Some(time) = line.strip_prefix("C ") {
            day = (time.parse::<u64>()? / 86_400) as u16;
            versions += 1;
            continue;
        }
        let Some((what, path)) = line.split_once('\t') else { continue };
        let Some(name) = FOLDERS.iter().find_map(|f| path.strip_prefix(f)).and_then(|p| p.strip_suffix(".xml")) else { continue };
        let blob = what.split(' ').nth(3).unwrap_or_default();
        let parts = if blob.bytes().all(|b| b == b'0') {
            BTreeSet::new()
        } else {
            writeln!(ask, "{blob}")?;
            ask.flush()?;
            let mut head = String::new();
            answer.read_line(&mut head)?;
            let size: usize = head.trim().rsplit(' ').next().unwrap_or_default().parse()?;
            let mut text = vec![0; size + 1];
            answer.read_exact(&mut text)?;
            parts(&String::from_utf8_lossy(&text[..size]))
        };
        let path = format!("{name}.vxml_c");
        history.add(day, &path, now.get(&path).unwrap_or(&BTreeSet::new()), &parts);
        now.insert(path, parts);
    }
    drop(ask);
    cat.wait()?;

    let bytes = history.write();
    if History::read(&bytes)? != history {
        return Err("the file does not read as it was written".into());
    }
    std::fs::write(target, &bytes)?;
    let (layouts, parts) = history.len();
    println!("{versions} versions, {layouts} layouts, {parts} parts; {target}: {} bytes", bytes.len());
    Ok(())
}

/// The parts of a layout in its text form, named like those of a compiled one.
fn parts(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut within = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('<') {
        rest = &rest[start..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |i| &rest[i + 3..]);
            continue;
        }
        // The end of the tag, past what stands in quotes.
        let mut quoted = false;
        let end = rest.char_indices().find(|(_, c)| {
            quoted ^= *c == '"';
            *c == '>' && !quoted
        });
        let Some((end, _)) = end else { break };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let kind = tag.split([' ', '\t', '\r', '\n', '/']).next().unwrap_or_default();
        if tag.starts_with("/snippet") && !tag.starts_with("/snippets") {
            within.clear();
        } else if kind == "snippet" {
            let name = value(tag, "name").unwrap_or_default();
            out.insert(format!("~{name}"));
            if !tag.ends_with('/') {
                within = format!("~{name}#");
            }
        } else if let Some(id) = value(tag, "id").filter(|id| !id.is_empty()) {
            out.insert(format!("{within}{id}"));
        }
    }
    out
}

/// The value of an attribute in a tag.
fn value(tag: &str, name: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(at) = rest.find('=') {
        let key = rest[..at].trim().rsplit([' ', '\t', '\r', '\n']).next().unwrap_or_default();
        let text = rest[at + 1..].trim_start().strip_prefix('"')?;
        let end = text.find('"')?;
        if key == name {
            return Some(text[..end].replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&"));
        }
        rest = &text[end + 1..];
    }
    None
}
