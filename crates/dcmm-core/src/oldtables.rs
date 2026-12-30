//! What the game's tables held in earlier versions of the game.
//!
//! A mod that changes a hero or an ability ships the whole table
//! (`scripts/heroes.vdata_c`, `scripts/abilities.vdata_c`), copied from the
//! game version it was made for. Where such a copy differs from the game's
//! current table, either the mod changed something or the copy is only old.
//! To tell the two apart, DCMM keeps a list of what changed in each version
//! of the game: which value stood where until which day, what came and what
//! went. It holds no names and no values, only their fingerprints, so it stays
//! small and there is nothing of the game in it.
//!
//! The list that comes with DCMM (`data/old-tables.bin`) is made by
//! `examples/old_tables.rs` from the public record of the game's files that
//! SteamDatabase keeps. Later versions are added on the user's computer, as
//! DCMM sees them ([`Seen`]).

use crate::kv3::Node;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Parts of the tables that the game's makers write anew with every version.
/// No mod is about them; they always come from the game.
pub const GENERATED: [&str; 4] = ["m_mapItemDraftBucketing", "m_mapItemDraftWeights", "m_PopularItems", "_editor"];

const MAGIC: &[u8; 8] = b"DCMMOT01";

/// What was seen on this computer, beside the tables themselves.
const SEEN_FILE: &str = "seen.bin";

/// How many bits the fingerprint of a place has. The largest table has
/// 200,000 places; with these bits hardly ever two of them are alike.
const PLACE_BITS: u32 = 40;

/// How many bits the fingerprint of a value has.
const VALUE_BITS: u32 = 20;
const OBJECT: u32 = (1 << VALUE_BITS) - 1;

/// A copy fits a version when this share of what tells versions apart does.
/// Of a copy nothing was changed in, all does.
const GOOD_FIT: f64 = 0.6;

/// The place of something in a table, as the names that lead to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Way(u64);

impl Way {
    pub const TOP: Way = Way(0xcbf2_9ce4_8422_2325);

    pub fn to(self, name: &str) -> Way {
        Way(hash(hash(self.0, b"/"), name.as_bytes()))
    }

    fn print(self) -> u64 {
        (self.0 >> 24 ^ self.0) & ((1 << PLACE_BITS) - 1)
    }
}

/// FNV-1a.
fn hash(start: u64, bytes: &[u8]) -> u64 {
    bytes.iter().fold(start, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// Writes a value so that the same value always reads the same, whether it
/// comes from a compiled table or from its text form (which has six digits
/// after the point).
fn write(value: &Node, out: &mut String) {
    use std::fmt::Write;
    match value {
        Node::Null => out.push('n'),
        Node::Blob(_) => out.push('#'),
        Node::Bool(b) => out.push(if *b { 't' } else { 'f' }),
        Node::Text(text) => {
            out.push('"');
            out.push_str(text);
            out.push('"');
        }
        Node::List(items) => {
            out.push('[');
            for item in items {
                write(item, out);
                out.push(',');
            }
            out.push(']');
        }
        Node::Object(members) => {
            out.push('{');
            for (name, value) in members {
                out.push_str(name);
                out.push('=');
                write(value, out);
                out.push(';');
            }
            out.push('}');
        }
        Node::Int(_) | Node::UInt(_) | Node::Float(_) => {
            let _ = write!(out, "{:.6}", value.number().unwrap_or_default()); // quiet: a text always takes more
        }
    }
}

/// The fingerprint of a value. All objects have the same one: their members
/// are looked at one by one.
pub fn value_print(value: &Node) -> u32 {
    if matches!(value, Node::Object(_)) {
        return OBJECT;
    }
    let mut text = String::new();
    write(value, &mut text);
    let h = hash(Way::TOP.0, text.as_bytes());
    (((h >> 32) as u32 ^ h as u32) & OBJECT).min(OBJECT - 1)
}

pub fn same(a: &Node, b: &Node) -> bool {
    let text = |v: &Node| {
        let mut out = String::new();
        write(v, &mut out);
        out
    };
    a == b || text(a) == text(b)
}

/// The fingerprints of everything in a table: for each place, the one it is
/// in, and its value.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Prints(HashMap<u64, (u64, u32)>);

impl Prints {
    pub fn of(table: &Node) -> Prints {
        fn walk(value: &Node, way: Way, within: u64, out: &mut HashMap<u64, (u64, u32)>) {
            let me = way.print();
            out.insert(me, (within, value_print(value)));
            if let Node::Object(members) = value {
                for (name, value) in members.iter().filter(|(name, _)| !GENERATED.contains(&name.as_str())) {
                    walk(value, way.to(name), me, out);
                }
            }
        }
        let mut out = HashMap::new();
        walk(table, Way::TOP, 0, &mut out);
        Prints(out)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum What {
    /// It came with this version.
    New,
    /// It went with this version.
    Gone,
    /// Until this version it had this value.
    Was(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Change {
    node: u64,
    /// Which of the table's versions.
    at: u16,
    what: What,
}

/// A version of the game.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Version {
    /// `ClientVersion` in the game's `steam.inf`.
    pub build: u32,
    /// The day it came out, in days since 1970.
    pub day: u16,
}

/// One table through the versions of the game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Table {
    /// The versions in which the table was another one than before. The
    /// first is the oldest known.
    versions: Vec<Version>,
    /// Versions before which something may have changed without DCMM seeing it.
    unseen: Vec<u16>,
    /// In the order of the places, then of the versions.
    changes: Vec<Change>,
}

/// Puts a table's versions together, the oldest first.
#[derive(Default)]
pub struct Maker {
    table: Table,
    /// Every place there ever was, as it was last: the one it is in, its
    /// value, and whether it went. What was in a place that went stays here
    /// as it was, to compare with should the place come back.
    places: HashMap<u64, (u64, u32, bool)>,
}

impl Maker {
    /// Goes on from a table as it was last.
    fn from(table: Table, last: &Prints) -> Maker {
        Maker { table, places: last.0.iter().map(|(node, (within, value))| (*node, (*within, *value, false))).collect() }
    }

    pub fn add(&mut self, version: Version, now: &Prints) {
        let at = self.table.versions.len() as u16;
        let before = self.table.changes.len();
        for (node, (within, value, gone)) in &mut self.places {
            let what = match now.0.get(node) {
                Some((_, new)) => {
                    let was = std::mem::replace(value, *new);
                    match std::mem::replace(gone, false) {
                        true => What::New,
                        false if was == *new => continue,
                        false => What::Was(was),
                    }
                }
                // Of a whole branch only the place it hung on is noted.
                None if !*gone && now.0.contains_key(within) => {
                    *gone = true;
                    What::Gone
                }
                None => continue,
            };
            self.table.changes.push(Change { node: *node, at, what });
        }
        let first = self.places.is_empty();
        for (node, (within, _)) in &now.0 {
            if !self.places.contains_key(node) && self.places.contains_key(within) {
                self.table.changes.push(Change { node: *node, at, what: What::New });
            }
        }
        for (node, (within, value)) in &now.0 {
            self.places.entry(*node).or_insert((*within, *value, false));
        }
        if first || self.table.changes.len() > before {
            self.table.versions.push(version);
        }
    }

    pub fn done(mut self) -> Table {
        self.table.changes.sort_unstable();
        self.table
    }
}

/// What was in a place for some versions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Nothing,
    /// Something of which the value was not noted.
    Something,
    Value(u32),
    /// What the game has there now.
    Now,
}

/// The states of a place, each with the versions it lasted from and until,
/// `end` being how many versions there are.
fn states(changes: &[Change], end: usize) -> impl Iterator<Item = (usize, usize, State)> + '_ {
    let mut there = changes.first().is_none_or(|c| c.what != What::New);
    let mut from = 0;
    let past = changes.iter().map(move |c| {
        let state = match c.what {
            What::Was(value) => State::Value(value),
            _ if !there => State::Nothing,
            _ => State::Something,
        };
        there = c.what != What::Gone;
        let since = std::mem::replace(&mut from, usize::from(c.at));
        (since, usize::from(c.at), state)
    });
    let last = changes.last().map_or((0, true), |c| (usize::from(c.at), c.what != What::Gone));
    past.chain([(last.0, end, if last.1 { State::Now } else { State::Nothing })])
}

/// Which version of the game a copy of a table was made from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Origin {
    /// Which of the table's versions.
    at: u16,
    pub version: Version,
    /// Nothing was missed since: what the copy lacks and the game had at the
    /// time was taken out by the mod's author.
    pub sure: bool,
}

impl Table {
    pub fn versions(&self) -> &[Version] {
        &self.versions
    }

    pub fn len(&self) -> usize {
        self.changes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.changes.is_empty()
    }

    /// What is known of one place.
    fn of(&self, node: u64) -> &[Change] {
        let from = self.changes.partition_point(|c| c.node < node);
        let to = from + self.changes[from..].partition_point(|c| c.node == node);
        &self.changes[from..to]
    }

    /// Finds the version a copy was made from: the one most of what differs
    /// between the versions fits to. `None` when none fits well.
    pub fn origin(&self, copy: &Prints, game: &Prints) -> Option<Origin> {
        let end = self.versions.len();
        if end == 0 {
            return None;
        }
        // How many places fit a version better than the one before it.
        let mut steps = vec![0i64; end + 1];
        let mut fits = |from: usize, to: usize| {
            steps[from.min(end)] += 1;
            steps[to.min(end)] -= 1;
        };
        let mut asked = 0u32;
        let mut rest = &self.changes[..];
        while let Some(first) = rest.first() {
            let (these, others) = rest.split_at(rest.partition_point(|c| c.node == first.node));
            rest = others;
            let here = copy.0.get(&first.node).map(|(_, value)| *value);
            let now = game.0.get(&first.node);
            // What is missing tells nothing when all around it is missing.
            if here.is_none() && !now.is_some_and(|(within, _)| copy.0.contains_key(within)) {
                continue;
            }
            let now = now.map(|(_, value)| *value);
            for (from, to, state) in states(these, end) {
                let fit = match state {
                    // What is there now came back at a time nobody noted.
                    State::Nothing => here.is_none() || to == end && now.is_some(),
                    State::Something => here.is_some(),
                    State::Value(value) => here == Some(value),
                    // Without anything there now, it went with a branch.
                    State::Now => now.is_none() || here == now,
                };
                if fit {
                    fits(from, to);
                }
            }
            asked += 1;
        }
        let mut best = (0i64, 0usize);
        let mut first = 0;
        let mut fit = 0;
        for (version, step) in steps[..end].iter().enumerate() {
            fit += step;
            if fit > best.0 {
                first = version;
            }
            // The newest of those that fit equally well.
            if fit >= best.0 {
                best = (fit, version);
            }
        }
        let version = self.versions[best.1];
        log::debug!("tables: a copy fits version {} best ({} of {asked})", version.build, best.0);
        if asked == 0 || (best.0 as f64) < f64::from(asked) * GOOD_FIT {
            return None;
        }
        let at = best.1 as u16;
        Some(Origin { at, version, sure: !self.unseen.iter().any(|gap| usize::from(*gap) > first) })
    }

    /// What was in a place in the version a copy was made from.
    fn then(&self, origin: Origin, way: Way) -> State {
        let at = usize::from(origin.at);
        states(self.of(way.print()), self.versions.len()).find(|(from, to, _)| (*from..*to).contains(&at)).map_or(State::Now, |s| s.2)
    }

    /// Whether the game had this value here when the copy was made, and has
    /// changed it since. Without an origin, whether it ever had it.
    pub fn was(&self, origin: Option<Origin>, way: Way, value: u32) -> bool {
        match origin {
            // What went and came back was not noted with its value.
            Some(o) => matches!(self.then(o, way), State::Something) || self.then(o, way) == State::Value(value),
            None => self.of(way.print()).iter().any(|c| c.what == What::Was(value)),
        }
    }

    /// Whether the game got this only after the copy was made; `None` when
    /// nobody can tell.
    pub fn came_later(&self, origin: Option<Origin>, way: Way) -> Option<bool> {
        let o = origin?;
        let later = self.then(o, way) == State::Nothing;
        (later || o.sure).then_some(later)
    }

    /// Whether the game had this when the copy was made, and took it out
    /// since (it may be back). Without an origin, whether it ever did.
    pub fn went(&self, origin: Option<Origin>, way: Way) -> bool {
        let gone = |c: &&Change| c.what == What::Gone && origin.is_none_or(|o| c.at > o.at);
        self.of(way.print()).iter().any(|c| gone(&c)) && origin.is_none_or(|o| self.then(o, way) != State::Nothing)
    }

    /// Puts what was seen on this computer behind what DCMM came with.
    fn and(&self, later: &Table) -> Table {
        let known = self.versions.last().map_or(0, |v| v.build);
        let skip = later.versions.iter().take_while(|v| v.build <= known).count();
        let mut out = self.clone();
        let base = out.versions.len();
        // A version of `later` in this table's numbers.
        let moved = |at: u16| (usize::from(at) >= skip).then(|| (usize::from(at) - skip + base) as u16);
        out.versions.extend(&later.versions[skip..]);
        out.unseen.extend(later.unseen.iter().filter_map(|at| moved(*at)));
        out.changes.extend(later.changes.iter().filter_map(|c| Some(Change { at: moved(c.at)?, ..*c })));
        out.changes.sort_unstable();
        out
    }
}

/// What DCMM saw on this computer, to go on where the list it comes with ends.
#[derive(Debug, Clone, Default)]
pub struct Seen {
    folder: PathBuf,
    /// The game's version when it was last looked at.
    build: u32,
    tables: BTreeMap<String, Table>,
}

impl Seen {
    /// The version of the game that was last looked at.
    pub fn build(&self) -> u32 {
        self.build
    }

    /// `folder`: where this is kept, with the tables as they were last seen.
    pub fn open(folder: &Path) -> Seen {
        let file = folder.join(SEEN_FILE);
        let known = match std::fs::read(&file) {
            Ok(bytes) => OldTables::read(&bytes).unwrap_or_else(|e| {
                log::warn!("tables: {} could not be read ({e}); starting anew", file.display());
                OldTables::default()
            }),
            Err(_) => OldTables::default(),
        };
        Seen { folder: folder.to_path_buf(), build: known.build, tables: known.tables }
    }

    fn copy_of(&self, path: &str) -> PathBuf {
        self.folder.join(path.replace('/', "+"))
    }

    /// Notes what the game's tables are in this version of the game. Returns
    /// how many of them changed since the last time.
    pub fn look(&mut self, shipped: &OldTables, version: Version, now: &[(String, Vec<u8>)]) -> crate::error::Result<usize> {
        let mut changed = 0;
        for (path, bytes) in now {
            let file = self.copy_of(path);
            let last = self.tables.contains_key(path).then(|| crate::util::bytes_of(&file)).flatten();
            if last.as_ref() == Some(bytes) {
                continue;
            }
            let Ok(new) = crate::tables::values(bytes) else {
                log::warn!("tables: the game's {path} could not be read; it is not noted");
                continue;
            };
            let mut table = self.tables.remove(path).unwrap_or_default();
            let last = last.and_then(|last| crate::tables::values(&last).ok()).map(|last| Prints::of(&last));
            if last.is_none() && (version.build > shipped.build || !table.versions.is_empty()) {
                // Something may have happened between the end of the list
                // DCMM came with, or what was seen before, and now.
                table.unseen.push(table.versions.len() as u16);
            }
            let mut maker = Maker::from(table, &last.unwrap_or_default());
            maker.add(version, &Prints::of(&new));
            self.tables.insert(path.clone(), maker.done());
            crate::util::atomic_write(&file, bytes)?;
            changed += 1;
        }
        if changed > 0 || version.build != self.build {
            self.build = version.build;
            let all = OldTables { build: self.build, tables: self.tables.clone() };
            crate::util::atomic_write(&self.folder.join(SEEN_FILE), &all.write())?;
        }
        Ok(changed)
    }

    /// The versions of a table: those DCMM came with, and those seen since.
    pub fn table(&self, shipped: &OldTables, path: &str) -> Option<Table> {
        match (shipped.tables.get(path), self.tables.get(path)) {
            (Some(first), Some(later)) => Some(first.and(later)),
            (one, other) => one.or(other).cloned(),
        }
    }
}

/// The versions of all tables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OldTables {
    /// The newest version of the game (`ClientVersion`) this knows of.
    pub build: u32,
    tables: BTreeMap<String, Table>,
}

impl OldTables {
    pub fn new(build: u32, tables: BTreeMap<String, Table>) -> OldTables {
        OldTables { build, tables }
    }

    /// The list DCMM comes with.
    pub fn shipped() -> OldTables {
        match OldTables::read(include_bytes!("data/old-tables.bin")) {
            Ok(tables) => tables,
            Err(e) => {
                log::error!("tables: the list of old versions DCMM comes with could not be read: {e}");
                OldTables::default()
            }
        }
    }

    pub fn table(&self, path: &str) -> Option<&Table> {
        self.tables.get(path)
    }

    pub fn paths(&self) -> impl Iterator<Item = &str> {
        self.tables.keys().map(String::as_str)
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        out.extend_from_slice(&self.build.to_le_bytes());
        out.extend_from_slice(&(self.tables.len() as u32).to_le_bytes());
        for (path, table) in &self.tables {
            put_text(&mut out, path);
            table.write(&mut out);
        }
        out
    }

    pub fn read(bytes: &[u8]) -> Result<OldTables, String> {
        let mut from = From { bytes, at: 0 };
        if from.take(MAGIC.len())? != MAGIC {
            return Err("not a list of old tables".into());
        }
        let build = from.word()?;
        let count = from.word()?;
        let mut tables = BTreeMap::new();
        for _ in 0..count {
            tables.insert(from.text()?, Table::read(&mut from)?);
        }
        Ok(OldTables { build, tables })
    }
}

/// How many bits a number up to `most` needs.
fn bits_for(most: u64) -> u32 {
    u64::BITS - most.leading_zeros()
}

impl Table {
    /// The changes are written bit by bit: how far on the next place is, in
    /// two parts, what happened, in which version, and the value.
    fn write(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(&(self.versions.len() as u32).to_le_bytes());
        for v in &self.versions {
            out.extend_from_slice(&v.build.to_le_bytes());
            out.extend_from_slice(&v.day.to_le_bytes());
        }
        out.extend_from_slice(&(self.unseen.len() as u32).to_le_bytes());
        self.unseen.iter().for_each(|at| out.extend_from_slice(&at.to_le_bytes()));
        out.extend_from_slice(&(self.changes.len() as u32).to_le_bytes());
        let step = bits_for((1 << PLACE_BITS) / (self.changes.len() as u64).max(1)).saturating_sub(1);
        out.push(step as u8);
        let version = bits_for(self.versions.len() as u64);
        let mut bits = BitsOut::default();
        let mut last = 0;
        for c in &self.changes {
            let far = c.node - last;
            last = c.node;
            for _ in 0..far >> step {
                bits.put(1, 1);
            }
            bits.put(0, 1);
            bits.put(far & ((1 << step) - 1), step);
            bits.put(u64::from(c.at), version);
            match c.what {
                What::Was(value) => {
                    bits.put(0, 1);
                    bits.put(u64::from(value), VALUE_BITS);
                }
                What::New => bits.put(1, 2),
                What::Gone => bits.put(3, 2),
            }
        }
        let bytes = bits.done();
        out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        out.extend_from_slice(&bytes);
    }

    fn read(from: &mut From<'_>) -> Result<Table, String> {
        let many = |from: &mut From<'_>, each: usize| (from.word()? as usize).checked_mul(each).ok_or_else(|| "too many versions".to_string());
        let size = many(from, 6)?;
        let versions: Vec<Version> = from.take(size)?.as_chunks::<6>().0.iter().map(|b| Version { build: u32::from_le_bytes([b[0], b[1], b[2], b[3]]), day: u16::from_le_bytes([b[4], b[5]]) }).collect();
        let size = many(from, 2)?;
        let unseen = from.take(size)?.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect();
        let count = from.word()? as usize;
        let step = u32::from(from.take(1)?[0]);
        if step > PLACE_BITS {
            return Err("wrong size of steps".into());
        }
        let version = bits_for(versions.len() as u64);
        let size = from.word()? as usize;
        let mut bits = BitsIn { bytes: from.take(size)?, at: 0 };
        // Each change takes two bits at least.
        if count > size * 4 {
            return Err("more changes than there is room for".into());
        }
        let mut changes = Vec::with_capacity(count);
        let mut last = 0u64;
        for _ in 0..count {
            let mut far = 0u64;
            while bits.get(1)? == 1 {
                far += 1;
            }
            far = far.checked_shl(step).unwrap_or(0) | bits.get(step)?;
            last = last.wrapping_add(far);
            let at = bits.get(version)? as u16;
            if usize::from(at) >= versions.len() {
                return Err("a change in no version".into());
            }
            let what = match bits.get(1)? {
                0 => What::Was(bits.get(VALUE_BITS)? as u32),
                _ if bits.get(1)? == 0 => What::New,
                _ => What::Gone,
            };
            changes.push(Change { node: last, at, what });
        }
        Ok(Table { versions, unseen, changes })
    }
}

#[derive(Default)]
struct BitsOut {
    bytes: Vec<u8>,
    word: u64,
    long: u32,
}

impl BitsOut {
    /// At most 56 bits at once.
    fn put(&mut self, value: u64, count: u32) {
        self.word |= value << self.long;
        self.long += count;
        while self.long >= 8 {
            self.bytes.push(self.word as u8);
            self.word >>= 8;
            self.long -= 8;
        }
    }

    fn done(mut self) -> Vec<u8> {
        if self.long > 0 {
            self.bytes.push(self.word as u8);
        }
        self.bytes
    }
}

struct BitsIn<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl BitsIn<'_> {
    fn get(&mut self, count: u32) -> Result<u64, String> {
        let mut out = 0;
        for i in 0..count {
            let byte = self.bytes.get(self.at / 8).ok_or("the list of changes ends too early")?;
            out |= u64::from(byte >> (self.at % 8) & 1) << i;
            self.at += 1;
        }
        Ok(out)
    }
}

struct From<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> From<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let piece = self.at.checked_add(count).and_then(|end| self.bytes.get(self.at..end)).ok_or("the file ends too early")?;
        self.at += count;
        Ok(piece)
    }

    fn word(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn text(&mut self) -> Result<String, String> {
        let long = self.word()? as usize;
        String::from_utf8(self.take(long)?.to_vec()).map_err(|_| "a name is no text".into())
    }
}

fn put_text(out: &mut Vec<u8>, text: &str) {
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn obj(members: Vec<(&str, Node)>) -> Node {
        Node::Object(members.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    fn text(t: &str) -> Node {
        Node::Text(t.into())
    }

    fn way(names: &[&str]) -> Way {
        names.iter().fold(Way::TOP, |w, n| w.to(n))
    }

    fn version(build: u32) -> Version {
        Version { build, day: build as u16 }
    }

    /// Haze gets faster twice, Lash comes, a field goes and comes back.
    fn versions() -> Vec<Node> {
        let haze = |speed: f64, extra: Option<&str>| {
            let mut m = vec![("speed", Node::Float(speed)), ("model", text("haze.vmdl"))];
            m.extend(extra.map(|e| ("extra", text(e))));
            obj(m)
        };
        vec![
            obj(vec![("haze", haze(6.5, Some("a")))]),
            obj(vec![("haze", haze(7.0, None))]),
            obj(vec![("haze", haze(7.0, Some("b"))), ("lash", obj(vec![("speed", Node::Int(6))]))]),
            obj(vec![("haze", haze(7.5, Some("b"))), ("lash", obj(vec![("speed", Node::Int(6)), ("new", Node::Bool(true))]))]),
        ]
    }

    fn made(versions: &[Node]) -> Table {
        let mut maker = Maker::default();
        for (i, v) in versions.iter().enumerate() {
            maker.add(version(100 + i as u32), &Prints::of(v));
        }
        maker.done()
    }

    #[test]
    fn the_version_of_a_copy_is_found_and_what_was_there() {
        let all = versions();
        let table = made(&all);
        assert_eq!((table.versions().len(), table.len()), (4, 6));
        let game = Prints::of(&all[3]);
        for (i, v) in all.iter().enumerate() {
            let origin = table.origin(&Prints::of(v), &game).unwrap();
            assert_eq!((origin.version.build, origin.sure), (100 + i as u32, true));
        }
        let from = |i: usize| table.origin(&Prints::of(&all[i]), &game);
        let speed = way(&["haze", "speed"]);
        assert!(table.was(from(0), speed, value_print(&Node::Float(6.5))) && !table.was(from(0), speed, value_print(&Node::Float(7.0))));
        assert!(table.was(from(1), speed, value_print(&Node::Int(7))), "7 and 7.0 are the same");
        assert!(!table.was(from(3), speed, value_print(&Node::Float(7.5))), "it still is");
        assert_eq!((table.came_later(from(1), way(&["lash"])), table.came_later(from(2), way(&["lash"])), table.came_later(from(2), way(&["lash", "new"]))), (Some(true), Some(false), Some(true)));
        // It went and came back as another one.
        let extra = way(&["haze", "extra"]);
        assert!(table.went(from(0), extra) && !table.went(from(1), extra) && table.was(from(0), extra, value_print(&text("a"))));
        // A mod's changes do not keep it from being found, much else does.
        let mut mine = all[1].clone();
        let Node::Object(rows) = &mut mine else { panic!() };
        rows.push(("mine".into(), text("x")));
        assert_eq!(table.origin(&Prints::of(&mine), &game).unwrap().version.build, 101);
        let other = obj(vec![("haze", obj(vec![("speed", Node::Int(1)), ("extra", text("z"))])), ("lash", obj(vec![("new", Node::Int(5))]))]);
        assert_eq!(table.origin(&Prints::of(&other), &game), None);
        // Without a version every old value counts, and nobody knows what came when.
        assert!(table.was(None, speed, value_print(&Node::Float(7.0))) && table.went(None, extra) && table.came_later(None, way(&["lash"])).is_none());
        assert_eq!(Table::default().origin(&game, &game), None);
    }

    #[test]
    fn a_branch_that_comes_back_is_compared_with_what_it_was() {
        let row = |speed: i64| obj(vec![("w", obj(vec![("speed", Node::Int(speed)), ("name", text("n"))]))]);
        let empty = obj(vec![]);
        let all = [obj(vec![("a", row(1))]), obj(vec![("a", empty.clone())]), obj(vec![("a", row(2))])];
        let table = made(&all);
        let origin = table.origin(&Prints::of(&all[0]), &Prints::of(&all[2]));
        assert_eq!(origin.unwrap().version.build, 100);
        assert!(table.was(origin, way(&["a", "w", "speed"]), value_print(&Node::Int(1))));
        // The name inside never changed: nothing is noted of it.
        assert_eq!(table.of(way(&["a", "w", "name"]).print()), []);
        assert_eq!(table.of(way(&["a", "w"]).print()).len(), 2);
    }

    #[test]
    fn a_list_is_written_and_read() {
        let table = made(&versions());
        let mut other = Table { unseen: vec![0], ..table.clone() };
        other.versions[3].build = 70_000;
        let all = OldTables::new(6954, BTreeMap::from([("scripts/heroes.vdata_c".to_string(), table), ("b".to_string(), other), ("c".to_string(), Table::default())]));
        let bytes = all.write();
        assert_eq!(OldTables::read(&bytes).unwrap(), all);
        assert!(OldTables::read(b"something else").is_err());
        for at in 0..bytes.len() {
            assert!(OldTables::read(&bytes[..at]).is_err());
            for value in [0, 0x7f, 0xff] {
                let mut bad = bytes.clone();
                bad[at] = value;
                let _ = OldTables::read(&bad);
            }
        }
    }

    #[test]
    fn the_list_dcmm_comes_with_can_be_read() {
        let old = OldTables::shipped();
        assert!(old.build >= 6954);
        let heroes = old.table("scripts/heroes.vdata_c").unwrap();
        assert!(heroes.versions().len() >= 130 && heroes.len() > 20_000);
        assert!(old.table("scripts/abilities.vdata_c").unwrap().versions().len() >= 375);
        assert!(old.paths().all(crate::tables::is_table));
        // Its first version is that of August 2024.
        assert_eq!(crate::gametables::day_text(heroes.versions()[0].day), "2024-08-10");
        // The list as it is written again is the file.
        assert_eq!(old.write(), include_bytes!("data/old-tables.bin"));
    }

    #[test]
    fn what_is_seen_here_goes_on_where_the_list_ends() {
        use crate::tables::tests::compiled;
        let dir = tempfile::tempdir().unwrap();
        let all = versions();
        let path = "scripts/heroes.vdata_c".to_string();
        let shipped = OldTables::new(101, BTreeMap::from([(path.clone(), made(&all[..2]))]));
        let now = |i: usize| vec![(path.clone(), compiled(&all[i]))];
        let game = Prints::of(&all[3]);

        // DCMM was there from the version the list ends with.
        let mut seen = Seen::open(dir.path());
        assert_eq!(seen.look(&shipped, version(101), &now(1)).unwrap(), 1);
        assert_eq!(seen.look(&shipped, version(102), &now(2)).unwrap(), 1);
        assert_eq!(seen.look(&shipped, version(103), &now(2)).unwrap(), 0, "another version, the same table");
        let mut seen = Seen::open(dir.path());
        assert_eq!(seen.build(), 103);
        assert_eq!(seen.look(&shipped, version(104), &now(3)).unwrap(), 1);
        let table = seen.table(&shipped, &path).unwrap();
        assert_eq!(table.versions().iter().map(|v| v.build).collect::<Vec<_>>(), [100, 101, 102, 104]);
        let found = |table: &Table, i: usize| table.origin(&Prints::of(&all[i]), &game).map(|o| (o.version.build, o.sure));
        assert_eq!([0, 1, 2, 3].map(|i| found(&table, i)), [Some((100, true)), Some((101, true)), Some((102, true)), Some((104, true))]);
        // A newer list has some of it already; only what comes later is added.
        let newer = OldTables::new(102, BTreeMap::from([(path.clone(), made(&all[..3]))]));
        assert_eq!(seen.table(&newer, &path).unwrap(), made_as(&all, &[100, 101, 102, 104]));

        // It came later: something may have happened in between.
        let other = tempfile::tempdir().unwrap();
        let mut late = Seen::open(other.path());
        late.look(&shipped, version(110), &now(2)).unwrap();
        let table = late.table(&shipped, &path).unwrap();
        let game = Prints::of(&all[2]);
        let origin = table.origin(&Prints::of(&all[1]), &game);
        assert_eq!(origin.map(|o| (o.version.build, o.sure)), Some((110, false)), "nothing tells the two apart");
        assert_eq!(table.came_later(origin, way(&["lash"])), None);
        late.look(&shipped, version(111), &now(3)).unwrap();
        let table = late.table(&shipped, &path).unwrap();
        assert_eq!(table.origin(&Prints::of(&all[3]), &Prints::of(&all[3])).map(|o| (o.version.build, o.sure)), Some((111, true)));
        assert_eq!(late.table(&shipped, "scripts/other.vdata_c"), None);
        // A damaged file is as good as none.
        std::fs::write(other.path().join(SEEN_FILE), b"damaged").unwrap();
        assert_eq!(Seen::open(other.path()).build(), 0);
    }

    fn made_as(versions: &[Node], builds: &[u32]) -> Table {
        let mut maker = Maker::default();
        for (v, build) in versions.iter().zip(builds) {
            maker.add(version(*build), &Prints::of(v));
        }
        maker.done()
    }
}
