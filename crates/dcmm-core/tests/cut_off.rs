//! DCMM can end at any moment: it crashes, somebody ends it, the PC goes off.
//! Here a program that changes things at random is ended after up to a quarter
//! of a second, and what it leaves is looked through: nothing may be lost, and
//! nothing half done may stay.
//!
//! ```bash
//! cargo test -p dcmm-core --test cut_off -- --ignored --nocapture
//! ```
//!
//! `DCMM_ENDINGS` says how often (200), `DCMM_SEED` gives other things in
//! another order, and `DCMM_OTHER_DRIVE` is a folder on another drive, where
//! the mods are moved to now and then.

use dcmm_core::manager::Manager;
use dcmm_core::model::{ModMeta, ModSource, Settings};
use dcmm_core::{deploy, vpk};
use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

const FOLDER: &str = "DCMM_CUT_OFF";
const SEED: &str = "DCMM_SEED";
/// The name of the file that somebody puts into the game's folder.
const BY_HAND: &str = "pak40_dir.vpk";
const TAKE_OVER: &str = "take over";
const GAMEINFO: &str = "\"GameInfo\"\n{\n\tgame \t\t\"citadel\"\n\n\tFileSystem\n\t{\n\t\tSearchPaths\n\t\t{\n\t\t\tGame\t\t\t\tcitadel\n\t\t\tGame\t\t\t\tcore\n\t\t}\n\t}\n}\n";

/// Numbers that look random, the same ones for the same seed.
struct Dice(u64);

impl Dice {
    fn throw(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: usize) -> usize {
        (self.throw() % n.max(1) as u64) as usize
    }

    fn one_in(&mut self, n: usize) -> bool {
        self.below(n) == 0
    }

    fn pick<T: Clone>(&mut self, all: &[T]) -> Option<T> {
        let n = self.below(all.len());
        all.get(n).cloned()
    }
}

/// The folders it all happens in.
struct World(PathBuf);

impl World {
    fn data(&self) -> PathBuf {
        self.0.join("data")
    }

    fn game(&self) -> PathBuf {
        self.0.join("Deadlock")
    }

    fn addons(&self) -> PathBuf {
        self.game().join("game/citadel/addons")
    }

    fn downloads(&self) -> PathBuf {
        self.0.join("downloads")
    }

    /// What the program says it is about to do and has done, line by line.
    fn ledger(&self) -> PathBuf {
        self.0.join("ledger")
    }

    /// Where the mods can be moved to.
    fn elsewhere(&self) -> [PathBuf; 2] {
        let far = std::env::var_os("DCMM_OTHER_DRIVE").map_or_else(|| self.0.join("far"), |d| PathBuf::from(d).join("dcmm-cut-off"));
        [self.0.join("near"), far]
    }
}

/// A VPK that says which mod and which version it is.
fn pack(file: &Path, who: &str, dice: &mut Dice) {
    let most = if dice.one_in(5) { 6_000_000 } else { 400_000 };
    let mut data = vec![0; 20_000 + dice.below(most)];
    for part in data.chunks_mut(8) {
        part.copy_from_slice(&dice.throw().to_le_bytes()[..part.len()]);
    }
    vpk::write_vpk(file, &[("who.txt".into(), who.into()), ("models/x.vmdl_c".into(), data)]).unwrap();
}

/// Reads all of a VPK: one that was cut off is an error.
fn who(file: &Path) -> Result<String, String> {
    let files = vpk::read_files(file, &[], |_| true, u64::MAX).map_err(|e| e.to_string())?;
    match files.iter().find(|f| f.0 == "who.txt") {
        Some((_, text)) if files.len() == 2 => Ok(String::from_utf8_lossy(text).into_owned()),
        _ => Err(format!("{} holds {} file(s)", file.display(), files.len())),
    }
}

fn below(folder: &Path) -> Vec<PathBuf> {
    let Ok(read) = fs::read_dir(folder) else { return Vec::new() };
    read.flatten().map(|e| e.path()).flat_map(|p| if p.is_dir() { below(&p) } else { vec![p] }).collect()
}

/// What the library says there is: each VPK, with its mod's version.
type Holds = BTreeMap<String, String>;

fn holds(m: &Manager) -> Holds {
    let of = |x: &dcmm_core::model::InstalledMod| -> Vec<_> { x.units.iter().map(|u| (format!("{}/{}", x.id, u.label), format!("{:?} {:?}", x.version, u.part))).collect() };
    m.mods().iter().flat_map(of).collect()
}

/// Which mods an action may change.
enum Touches {
    Nothing,
    New,
    /// The ones whose id begins like this.
    One(String),
    All,
}

impl Touches {
    fn text(&self) -> String {
        match self {
            Touches::Nothing => "=".into(),
            Touches::New => "+".into(),
            Touches::One(id) => id.clone(),
            Touches::All => "*".into(),
        }
    }

    fn may_change(text: &str, unit: &str) -> bool {
        match text {
            "=" => false,
            "+" => unit.starts_with("local-"),
            "*" => true,
            id => unit.starts_with(id),
        }
    }
}

/// Does one thing at random. `say` is told before anything is touched. `None`:
/// there was nothing to do it with.
fn act(m: &mut Manager, w: &World, dice: &mut Dice, say: &mut dyn FnMut(&str, &Touches)) -> Option<dcmm_core::Result<()>> {
    let version = (dice.throw() % 1_000_000).to_string();
    let file = w.downloads().join(format!("new{}_dir.vpk", dice.below(3)));
    let mods: Vec<(String, String, bool)> = m.mods().iter().map(|x| (x.id.clone(), x.name.clone(), x.source.page().is_some())).collect();
    let meta = |name: &str, source: Option<ModSource>| ModMeta { name: name.into(), version: Some(version.clone()), source, ..ModMeta::default() };
    let done = match dice.below(25) {
        0 | 1 if mods.len() < 9 => {
            let name = format!("m{}", dice.below(1000));
            pack(&file, &format!("{name}|{version}"), dice);
            say("install", &Touches::New);
            m.install(&file, meta(&name, None), None).map(drop)
        }
        2..=5 => {
            let (id, name, _) = dice.pick(&mods).filter(|x| !x.2)?;
            pack(&file, &format!("{name}|{version}"), dice);
            say("update", &Touches::One(id.clone()));
            m.install(&file, meta(&name, None), Some(&id)).map(drop)
        }
        6..=8 => {
            // One of the files of a page: a new entry, another file for it, or an update.
            let page = 100 + dice.below(3) as u64;
            let file_id = page * 10 + dice.below(3) as u64;
            let name = format!("p{page}");
            pack(&file, &format!("{name}|{version}"), dice);
            say("page", &Touches::One(format!("gb-{page}-")));
            let there = m.mods().iter().find_map(|x| x.files.iter().find(|f| f.file_id == file_id).map(|f| (x.id.clone(), f.key.clone())));
            let source = ModSource::GameBanana {
                model: "Mod".into(),
                item_id: page,
                file_id,
                file_name: format!("{file_id}.vpk"),
                file_added: dice.below(1_000_000) as i64 + 1,
                profile_url: format!("https://gamebanana.com/mods/{page}"),
            };
            let (id, key) = there.unzip();
            m.install_download(&file, meta(&name, Some(source)), id.as_deref(), key.as_deref(), dice.one_in(2)).map(drop)
        }
        9 => {
            let (id, ..) = dice.pick(&mods)?;
            say("remove", &Touches::One(id.clone()));
            m.remove_mod(&id)
        }
        10 => {
            let (id, ..) = dice.pick(&mods)?;
            say("switch", &Touches::Nothing);
            m.set_enabled(&id, dice.one_in(2))
        }
        11..=13 => {
            say("apply", &Touches::Nothing);
            m.deploy().map(drop)
        }
        14 => {
            say("place again", &Touches::Nothing);
            m.redeploy().map(drop)
        }
        15 => {
            say("snapshot", &Touches::Nothing);
            m.create_snapshot("mine").map(drop)
        }
        16 => {
            let snapshot = dice.pick(&m.list_snapshots())?;
            say("restore a snapshot", &Touches::Nothing);
            m.restore_snapshot(&snapshot.id).map(drop)
        }
        17 | 18 => {
            let kept = dice.pick(&m.list_mod_backups())?;
            say("restore a version", &Touches::All);
            m.restore_mod_backup(&kept.id).map(drop)
        }
        19 => {
            let to = if m.files_place().standard { dice.pick(&w.elsewhere()) } else { None };
            say("move the mods", &Touches::Nothing);
            m.move_files(to.as_deref(), &mut |_| true).map(drop)
        }
        20 if dice.one_in(3) => {
            say("delete kept versions", &Touches::Nothing);
            m.delete_backups(false).map(drop)
        }
        21 => {
            say("profiles", &Touches::Nothing);
            let ids: Vec<String> = m.profiles().profiles.iter().map(|p| p.id.clone()).collect();
            if ids.len() < 3 { m.create_profile("another", None).and_then(|id| m.set_active_profile(&id)) } else { m.delete_profile(&dice.pick(&ids)?) }
        }
        22 => {
            say("gameinfo", &Touches::Nothing);
            if dice.one_in(2) { m.enable_mods() } else { m.disable_mods() }.map(drop)
        }
        23 if m.deploy_status().is_some_and(|d| d.unmanaged.iter().any(|f| f == BY_HAND)) => {
            say(TAKE_OVER, &Touches::New);
            m.taking(&[BY_HAND.into()]).and_then(|mut all| {
                let one = all.remove(0);
                one.bring(&mut |_| ())?;
                m.take_over(&one)?;
                one.done();
                Ok(())
            })
        }
        _ => return None,
    };
    Some(done)
}

/// The program that is ended from outside. As a test of its own it does nothing.
#[test]
fn the_program_that_is_ended() {
    let Some(folder) = std::env::var_os(FOLDER) else { return };
    let w = World(folder.into());
    let mut dice = Dice(std::env::var(SEED).unwrap().parse().unwrap());
    let ledger = fs::OpenOptions::new().append(true).open(w.ledger()).unwrap();
    let say = |line: String| (&ledger).write_all((line + "\n").as_bytes()).unwrap();
    let mut m = Manager::open(w.data()).unwrap();
    say(format!("has {}", serde_json::to_string(&holds(&m)).unwrap()));
    loop {
        if let Some(done) = act(&mut m, &w, &mut dice, &mut |what, touches| say(format!("does {}|{what}", touches.text()))) {
            done.unwrap_or_else(|e| panic!("refused: {e}"));
            assert!(m.missing_files().is_empty(), "files are missing without any ending");
            say(format!("has {}", serde_json::to_string(&holds(&m)).unwrap()));
        }
    }
}

/// Looks through what is there. `before` is what the library had, `touched`
/// says what the program was changing, and `by_hand` is a file somebody put
/// into the game's folder.
fn look(w: &World, before: &Holds, touched: &str, by_hand: Option<&str>) -> Result<Holds, String> {
    let mut m = Manager::open(w.data()).map_err(|e| format!("it does not open: {e}"))?;
    if !m.damaged().is_empty() || !m.missing_files().is_empty() {
        return Err(format!("damaged: {:?}, without files: {:?}", m.damaged(), m.missing_files()));
    }
    let stored = |m: &Manager, x: &dcmm_core::model::InstalledMod, u: &dcmm_core::model::VpkUnit| who(&m.paths().mod_dir(&x.id).join(&u.file));
    for x in m.mods() {
        for u in &x.units {
            let is = stored(&m, x, u)?;
            if is.starts_with("by hand|") && x.name == "Imported pak40" {
                continue;
            }
            let version = is.split_once('|').filter(|(name, _)| *name == x.name).map(|(_, version)| version);
            if version.is_none() || (x.units.len() == 1 && version != x.version.as_deref()) {
                return Err(format!("the library says {} {:?}, its file is of {is}", x.name, x.version));
            }
        }
    }
    // What was done before stays done.
    let now = holds(&m);
    let changed = before.keys().chain(now.keys()).find(|k| before.get(*k) != now.get(*k) && !(Touches::may_change(touched, k) && (touched != "+" || !before.contains_key(*k))));
    if let Some(unit) = changed {
        return Err(format!("{unit} was {:?} and is {:?}", before.get(unit), now.get(unit)));
    }
    // Nothing half done is left.
    let hidden = fs::read_dir(m.paths().mods_dir()).unwrap().flatten().map(|e| e.file_name()).find(|n| n.to_string_lossy().starts_with('.'));
    let left_mark = w.elsewhere().map(|f| f.join(dcmm_core::storage::FOLDER)).into_iter().find(|f| f.exists() && *f != m.paths().files());
    let half = below(&m.paths().backups_dir().join("snapshots")).into_iter().chain(below(&w.data())).find(|f| f.extension() == Some(OsStr::new("tmp")) && !f.to_string_lossy().contains(".index.json."));
    if hidden.is_some() || left_mark.is_some() || half.is_some() || m.paths().moving_file().exists() {
        let inside = left_mark.iter().flat_map(|f| fs::read_dir(f).unwrap().flatten().map(|e| e.path())).collect::<Vec<_>>();
        return Err(format!("left behind: {hidden:?} {left_mark:?} with {inside:?}, {half:?}; the mods are in {}", m.paths().files().display()));
    }
    // A file that is not DCMM's is where it was, or in a snapshot, or a mod.
    let mut places = below(&w.addons());
    places.extend(below(&m.paths().backups_dir().join("snapshots")));
    places.extend(below(&m.paths().mods_dir()));
    let is_it = |f: &PathBuf| f.to_string_lossy().ends_with(BY_HAND);
    if by_hand.is_some_and(|mine| !places.iter().any(|f| is_it(f) && who(f).is_ok_and(|w| w == mine))) {
        let snapshots: Vec<_> = m.list_snapshots().into_iter().map(|s| (s.id, s.files.len())).collect();
        return Err(format!("{by_hand:?} is nowhere; the snapshots are {snapshots:?}"));
    }
    // And the game gets what it should have.
    m.deploy().map_err(|e| format!("the mods cannot be applied: {e}"))?;
    let status = m.deploy_status().unwrap();
    if !status.in_sync {
        return Err(format!("applied, and still {status:?}"));
    }
    let has: Vec<String> = deploy::load_manifest(&w.addons()).units.iter().map(|u| who(&w.addons().join(&u.files[0]))).collect::<Result<_, _>>()?;
    let on = m.profiles().active().entries.iter().filter(|e| e.enabled).filter_map(|e| m.mods().iter().find(|x| x.id == e.mod_id));
    let wants: Vec<String> = on.flat_map(|x| x.units.iter().filter(|u| u.enabled).map(|u| stored(&m, x, u)).collect::<Vec<_>>()).collect::<Result<_, _>>()?;
    let odd = below(&w.addons()).into_iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).find(|n| n != deploy::MANIFEST_NAME && deploy::slot_of(n).is_none());
    if has != wants || odd.is_some() {
        return Err(format!("the game has {has:?} and should have {wants:?}; also there: {odd:?}"));
    }
    Ok(holds(&m))
}

#[test]
#[ignore = "ends DCMM's core some hundred times, which takes a minute"]
fn whenever_dcmm_ends_nothing_is_lost() {
    let number = |name: &str, usual: u64| std::env::var(name).map_or(usual, |n| n.parse().unwrap());
    let (endings, seed) = (number("DCMM_ENDINGS", 200), number(SEED, 1));
    let folder = tempfile::tempdir().unwrap();
    let w = World(folder.path().canonicalize().unwrap());
    for dir in [w.data(), w.downloads(), w.game().join("game/citadel/cfg"), w.addons()].iter().chain(&w.elsewhere()) {
        fs::create_dir_all(dir).unwrap();
    }
    fs::write(w.game().join("game/citadel/gameinfo.gi"), GAMEINFO).unwrap();
    Manager::open(w.data()).unwrap().update_settings(Settings { game_path: Some(w.game().display().to_string()), ..Settings::default() }).unwrap();

    let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1);
    let mut has = Holds::new();
    let mut ended_while = BTreeMap::<String, usize>::new();
    for ending in 1..=endings {
        let own = w.addons().join(BY_HAND);
        if dice.one_in(4) && !own.exists() {
            fs::create_dir_all(w.addons()).unwrap();
            pack(&own, &format!("by hand|{ending}"), &mut dice);
        }
        // Once taken over it is DCMM's, wherever it lies.
        let is_by_hand = deploy::unmanaged_files(&w.addons(), &deploy::load_manifest(&w.addons())).iter().any(|name| name == BY_HAND);
        let mut by_hand = is_by_hand.then(|| who(&own).unwrap());
        fs::write(w.ledger(), "").unwrap();
        let mut program = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "the_program_that_is_ended", "--nocapture"])
            .env(FOLDER, &w.0)
            .env(SEED, (dice.throw() | 1).to_string())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let ledger = || fs::read_to_string(w.ledger()).unwrap();
        while !ledger().contains('\n') {
            assert!(program.try_wait().unwrap().is_none(), "ending {ending}: the program did not open the library");
            std::thread::sleep(Duration::from_millis(1));
        }
        std::thread::sleep(Duration::from_micros(dice.throw() % 250_000));
        let by_itself = program.try_wait().unwrap();
        program.kill().unwrap();
        program.wait().unwrap();

        let ledger = ledger();
        let (mut touched, mut doing) = ("=".to_string(), "");
        for line in ledger.lines() {
            if let Some(Ok(all)) = line.strip_prefix("has ").map(serde_json::from_str) {
                (has, touched) = (all, "=".into());
                // From then on it is a mod like any other, which can be removed.
                by_hand = by_hand.filter(|_| doing != TAKE_OVER);
            } else if let Some((touches, what)) = line.strip_prefix("does ").and_then(|l| l.split_once('|')) {
                (touched, doing) = (touches.into(), what);
            }
        }
        if let Some((_, what)) = ledger.lines().last().filter(|l| l.starts_with("does ")).and_then(|l| l.split_once('|')) {
            *ended_while.entry(what.into()).or_default() += 1;
        }
        let mut did: Vec<&str> = ledger.lines().filter(|l| l.starts_with("does ")).collect();
        did.drain(..did.len().saturating_sub(40));
        assert!(by_itself.is_none(), "seed {seed}, ending {ending}: the program gave up by itself after {did:?}");
        has = look(&w, &has, &touched, by_hand.as_deref()).unwrap_or_else(|e| panic!("seed {seed}, ending {ending}: {e}\nThe last it did: {did:?}"));
    }
    if let Some(drive) = std::env::var_os("DCMM_OTHER_DRIVE") {
        fs::remove_dir_all(Path::new(&drive).join("dcmm-cut-off")).unwrap();
    }
    println!("{endings} endings, and nothing was lost. They came during: {ended_while:?}");
}
