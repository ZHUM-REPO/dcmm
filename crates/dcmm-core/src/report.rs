//! A report of a problem: what the person wrote, the error as it was shown and
//! the last steps before it, in words anybody can read. It is the first file
//! in the bundle ([`crate::support`]), and a short form of it goes on the page
//! where such reports are collected.
//!
//! That page can be read by everybody. So what says who somebody is gets
//! replaced in everything that goes into a report ([`Private`]).

use crate::util;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Where reports are collected.
pub const REPOSITORY: &str = "https://github.com/ZHUM-REPO/dcmm";
/// Windows gives up on links that are much longer.
const LONGEST_LINK: usize = 1900;
/// How long before an error its story begins, and how long after it ends.
const BEFORE: i64 = 60;
const AFTER: i64 = 5;
const MOST_LINES: usize = 80;
/// How many of the last warnings and errors are named.
const LAST_FAULTS: usize = 30;

/// What went wrong, as the window knows it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Problem {
    /// What the person did and what happened, in their words.
    pub wrote: String,
    /// The error it is about, if it is about one.
    pub error: Option<Fault>,
    /// What the window is like: its size, the theme, the graphics.
    pub window: Vec<String>,
    /// What happened in the window lately, the newest last. The log has it
    /// too, unless it is set to write errors only.
    pub steps: Vec<String>,
}

/// An error as it was shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Fault {
    pub message: String,
    /// `io`, `internal`, ...
    pub code: String,
    /// Seconds since 1970.
    pub at: i64,
    /// The page that was open.
    pub page: String,
    /// More that only a developer reads, such as where in the program it was.
    pub detail: String,
}

/// The report in short, for the page it goes to or for a chat.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Short {
    pub text: String,
    /// The page for a new report, filled in.
    pub link: String,
}

// -- what says who somebody is -------------------------------------------------

/// What must not stand in a report, and what stands there instead.
#[derive(Debug, Clone, Default)]
pub struct Private {
    home: Option<PathBuf>,
    words: Vec<(String, &'static str)>,
}

impl Private {
    pub fn new(home: Option<&Path>) -> Private {
        Private { home: home.map(Path::to_path_buf), words: Vec::new() }
    }

    /// Hides a name wherever it stands as a word of its own. One of less than
    /// three letters would be found everywhere, so it stays.
    #[must_use]
    pub fn hide(mut self, word: &str, instead: &'static str) -> Private {
        let word = word.trim();
        if word.chars().count() >= 3 {
            self.words.push((word.to_string(), instead));
        }
        self
    }

    pub fn clean(&self, text: &str) -> String {
        let mut out = without_home(text, self.home.as_deref());
        for (word, instead) in &self.words {
            out = without_word(&out, word, instead);
        }
        without_accounts(&out)
    }
}

/// Replaces the home folder in a text by `~`, however it is written there:
/// as it is, with forward slashes, or escaped as in JSON, in any case.
fn without_home(text: &str, home: Option<&Path>) -> String {
    let Some(home) = home.map(|h| h.display().to_string()).filter(|h| h.trim_matches(['/', '\\']).len() > 2) else {
        return text.to_string();
    };
    let mut out = text.to_string();
    for form in [home.replace('\\', "\\\\"), home.replace('\\', "/"), home] {
        out = replaced(&out, &form, "~", |_, _| true);
    }
    out
}

fn without_word(text: &str, word: &str, instead: &str) -> String {
    let apart = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric());
    replaced(text, word, instead, |before, after| apart(before) && apart(after))
}

/// Replaces `what`, in upper or lower case, where the letters around it fit.
fn replaced(text: &str, what: &str, instead: &str, fits: impl Fn(Option<char>, Option<char>) -> bool) -> String {
    // These keep the length, so places in one are places in the other.
    let (lower, needle) = (text.to_ascii_lowercase(), what.to_ascii_lowercase());
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some(found) = lower[at..].find(&needle) {
        let (start, end) = (at + found, at + found + needle.len());
        out.push_str(&text[at..start]);
        let here = fits(text[..start].chars().next_back(), text[end..].chars().next());
        out.push_str(if here { instead } else { &text[start..end] });
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// Replaces the numbers of Steam accounts: in the names of Steam's folders,
/// and in both ways they are written.
fn without_accounts(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find(|c: char| c.is_ascii_digit()) {
        let (before, digits) = rest.split_at(start);
        let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
        let (number, after) = digits.split_at(end);
        out.push_str(before);
        let folder = before.trim_end_matches(['/', '\\']);
        let of_folder = folder.len() < before.len() && folder.len() >= 8 && folder.is_char_boundary(folder.len() - 8) && folder[folder.len() - 8..].eq_ignore_ascii_case("userdata");
        let is_account = of_folder || out.ends_with("[U:1:") || (number.len() == 17 && number.starts_with("7656119"));
        out.push_str(if is_account { "(account)" } else { number });
        rest = after;
    }
    out.push_str(rest);
    out
}

// -- the texts -------------------------------------------------------------------

/// The time a line of the log was written, as it stands there:
/// `[2026-12-27][14:50:12]`.
fn stamp_of(line: &str) -> Option<&str> {
    let stamp = line.get(..22)?;
    (stamp.starts_with('[') && stamp.ends_with(']') && stamp.get(11..13) == Some("][")).then_some(stamp)
}

fn stamp_at(unix: i64) -> String {
    let stamp = util::local_stamp(unix);
    format!("[{}]", stamp.replacen(' ', "][", 1))
}

/// The log's lines from one moment to another, without those of the window. A
/// line without a time of its own belongs to the one above it.
fn between(log: &str, from: i64, to: i64) -> Vec<&str> {
    let (from, to) = (stamp_at(from), stamp_at(to));
    let mut inside = false;
    let mut found: Vec<&str> = Vec::new();
    for line in log.lines() {
        if let Some(stamp) = stamp_of(line) {
            inside = stamp >= from.as_str() && stamp <= to.as_str() && !line.contains("][ui] ");
        }
        if inside {
            found.push(line);
        }
    }
    let start = found.len().saturating_sub(MOST_LINES);
    found.split_off(start)
}

/// The last lines in which something was wrong.
fn last_faults(log: &str) -> Vec<&str> {
    let mut found: Vec<&str> = log.lines().filter(|l| stamp_of(l).is_some() && ["[ERROR]", "[WARN]"].iter().any(|kind| l[22..].starts_with(kind))).collect();
    let start = found.len().saturating_sub(LAST_FAULTS);
    found.split_off(start)
}

/// The first file of a report. `about`: DCMM's version and the computer, a
/// line each. `log`: the end of the log.
pub fn text(problem: &Problem, about: &[String], log: &str, now: i64) -> String {
    let mut out = format!("REPORT OF A PROBLEM WITH DCMM\nWritten {} (local time)\n", util::local_stamp(now));
    for line in about.iter().chain(&problem.window) {
        out.push_str(line);
        out.push('\n');
    }
    let mut part = |title: &str, lines: &[&str], none: &str| {
        out.push_str(&format!("\n---- {title} ----\n"));
        out.push_str(&if lines.is_empty() { none.to_string() } else { lines.join("\n") });
        out.push('\n');
    };
    let wrote = problem.wrote.trim();
    part("What the person wrote", if wrote.is_empty() { &[] } else { std::slice::from_ref(&wrote) }, "(nothing)");
    if let Some(fault) = &problem.error {
        let when = format!("kind: {}   at: {}   page: {}", or(&fault.code, "unknown"), util::local_stamp(fault.at), or(&fault.page, "none"));
        let mut lines = vec![fault.message.trim(), when.as_str()];
        if !fault.detail.trim().is_empty() {
            lines.push(fault.detail.trim());
        }
        part("The error", &lines, "");
    }
    let steps: Vec<&str> = problem.steps.iter().map(String::as_str).collect();
    part("The last steps in the window, the newest last", &steps, "(not known)");
    if let Some(fault) = &problem.error {
        part("What the rest of DCMM wrote then (logs/dcmm.log has all of it)", &between(log, fault.at - BEFORE, fault.at + AFTER), "(nothing)");
    }
    part("The last warnings and errors in the log", &last_faults(log), "(none)");
    out
}

fn or<'a>(text: &'a str, other: &'a str) -> &'a str {
    if text.trim().is_empty() { other } else { text }
}

/// The first `most` letters of a text, with a sign that there was more.
fn begun(text: &str, most: usize) -> String {
    let text = text.trim();
    match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text.to_string(),
    }
}

/// The report in short: for the page it goes to, and to be copied into a chat.
/// `file` is the name of the bundle, if there is one; `about` one line on DCMM
/// and the PC.
pub fn short(problem: &Problem, about: &str, file: Option<&str>) -> Short {
    let wrote = problem.wrote.trim();
    // Between these marks a name with an "@" calls nobody.
    let error = problem.error.as_ref().map(|f| {
        let on = if f.page.is_empty() { String::new() } else { format!(", on the page \"{}\"", f.page) };
        (f.message.trim().replace("```", "'''"), format!("`{}`{on}, {}", or(&f.code, "unknown"), util::local_stamp(f.at)))
    });
    let body = |wrote: &str, said: &str, last: &str| {
        let mut out = format!("**What I was doing**\n{}\n", or(wrote, "(nothing written)"));
        if let Some((_, when)) = &error {
            out.push_str(&format!("\n**What went wrong**\n```\n{said}\n```\n{when}\n"));
        }
        format!("{out}\n**DCMM**\n{about}\n\n**The file**\n{last}\n")
    };
    let message = error.as_ref().map(|(message, _)| message.as_str()).unwrap_or_default();
    let title = match message.lines().chain(wrote.lines()).next() {
        Some(line) => begun(line, 60),
        None => "A problem with DCMM".to_string(),
    };
    let none = || "There is none: DCMM could not open.".to_string();
    let last = file.map_or_else(none, |file| format!("Please drag `{file}` into this box: it says why. DCMM just showed you where it is."));
    // As much of the words and of the message as a link has room for.
    let begins = format!("{REPOSITORY}/issues/new?title={}&body=", util::percent_encode(&title, ""));
    let (mut words, mut said) = (wrote.to_string(), begun(message, 400));
    let link = loop {
        let shown = if words.len() == wrote.len() { words.clone() } else { format!("{words} (all of it is in the file)") };
        let link = format!("{begins}{}", util::percent_encode(&body(&shown, &said, &last), ""));
        if link.len() <= LONGEST_LINK || (words.is_empty() && said.is_empty()) {
            break link;
        }
        let longer = if words.len() >= said.len() { &mut words } else { &mut said };
        let letters = longer.chars().count();
        *longer = begun(longer.trim_end_matches('…'), letters - letters.div_ceil(8));
        if longer.as_str() == "…" {
            longer.clear();
        }
    };
    Short { text: body(wrote, &begun(message, 1000), &file.map_or_else(none, |file| format!("`{file}` goes with this."))), link }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_home_folder_is_replaced_however_it_is_written() {
        let home = Path::new("C:\\Users\\Zed");
        let text = r#"C:\Users\Zed\AppData c:/users/zed/x "C:\\Users\\Zed\\mods" D:\Users\Zedekiah"#;
        assert_eq!(without_home(text, Some(home)), r#"~\AppData ~/x "~\\mods" D:\Users\Zedekiah"#);
        assert_eq!(without_home("/home/zed/a /home/zed", Some(Path::new("/home/zed"))), "~/a ~");
        assert_eq!(without_home("C:\\x", Some(Path::new("C:\\"))), "C:\\x", "a drive is not a home folder");
        assert_eq!(without_home("abc", None), "abc");
    }

    #[test]
    fn names_and_accounts_are_replaced_and_nothing_else() {
        let private = Private::new(None).hide("Zed", "(player)").hide("ännE", "(player)").hide("me", "(short)").hide("ZEDS-PC", "(this PC)");
        assert_eq!(
            private.clean(r#"Signed in as "ZED" on zeds-pc; Zedekiah, unzed and me stay. ännE and ÄNNE."#),
            r#"Signed in as "(player)" on (this PC); Zedekiah, unzed and me stay. (player) and ÄNNE."#
        );
        let steam = r#"C:\Steam\userdata\736054056\1422450\cfg C:/Steam/UserData/12/x "C:\\Steam\\userdata\\736054056\\a" 76561198000000001 [U:1:39734273] [A:1:12:3] 76561 mydata\55 81374442"#;
        assert_eq!(
            private.clean(steam),
            r#"C:\Steam\userdata\(account)\1422450\cfg C:/Steam/UserData/(account)/x "C:\\Steam\\userdata\\(account)\\a" (account) [U:1:(account)] [A:1:12:3] 76561 mydata\55 81374442"#
        );
        for odd in ["", "7", "userdata", "userdata/", "ü7", "7ü", "[U:1:"] {
            assert_eq!(private.clean(odd), odd);
        }
    }

    fn log_at(at: i64) -> String {
        [
            format!("{}[INFO][dcmm] long before", stamp_at(at - 400)),
            format!("{}[WARN][dcmm::x] an old warning", stamp_at(at - 300)),
            format!("{}[INFO][dcmm] a moment before", stamp_at(at - 20)),
            format!("{}[INFO][ui] page: library", stamp_at(at - 2)),
            format!("{}[ERROR][dcmm] PANIC: something\n   0: here\n   1: there", stamp_at(at)),
            format!("{}[INFO][dcmm] long after", stamp_at(at + 90)),
        ]
        .join("\n")
    }

    #[test]
    fn the_text_has_the_words_the_error_and_what_was_written_then() {
        let at = 1_798_375_812;
        let problem = Problem {
            wrote: "  I clicked Update all.\nTwo failed. ".into(),
            error: Some(Fault { message: "The disk is full.".into(), code: "io".into(), at, page: "Mods Library".into(), detail: String::new() }),
            window: vec!["Window: 1280x760".into()],
            steps: vec!["14:50:10 page: library".into(), "14:50:12 command update_mods failed: io".into()],
        };
        let said = text(&problem, &["DCMM 9.9.9 on a test".into()], &log_at(at), at + 60);
        for wanted in [
            "DCMM 9.9.9 on a test\nWindow: 1280x760\n",
            "---- What the person wrote ----\nI clicked Update all.\nTwo failed.\n",
            "---- The error ----\nThe disk is full.\nkind: io   at: ",
            "page: Mods Library\n",
            "command update_mods failed: io\n",
            "a moment before\n",
            "PANIC: something\n   0: here\n   1: there\n",
            "an old warning\n",
        ] {
            assert!(said.contains(wanted), "{wanted:?} is missing in\n{said}");
        }
        assert!(!said.contains("long before") && !said.contains("long after") && !said.contains("[ui]"), "{said}");
        // Without an error and without words it still has the last faults.
        let said = text(&Problem::default(), &[], &log_at(at), at);
        assert!(said.contains("(nothing)") && said.contains("(not known)") && said.contains("an old warning") && !said.contains("---- The error"), "{said}");
        // Texts that are no log at all.
        for log in ["", "\n\n", "[2026", "ü".repeat(30).as_str(), "[2026-12-27][14:50:1ü"] {
            assert!(text(&problem, &[], log, at).contains("(none)"));
        }
    }

    #[test]
    fn the_link_stays_short_whatever_is_written() {
        let fault = Fault { message: "\"Haze in blue\" failed: the disk is full.\nAnd more.".into(), code: "io".into(), at: 0, page: "Downloads".into(), detail: String::new() };
        let of = |wrote: &str, error: Option<Fault>| short(&Problem { wrote: wrote.into(), error, ..Problem::default() }, "DCMM 1.27.0, windows x86_64", Some("dcmm-report-x.zip"));
        let plain = of("I clicked & waited.", Some(fault.clone()));
        assert!(plain.link.starts_with("https://github.com/ZHUM-REPO/dcmm/issues/new?title=%22Haze%20in%20blue%22%20failed%3A%20the%20disk%20is%20full.&body=%2A%2AWhat%20I%20was%20doing%2A%2A%0AI%20clicked%20%26%20waited."), "{}", plain.link);
        assert!(plain.link.contains("dcmm-report-x.zip") && !plain.link.contains(['\n', '"', ' ']));
        assert!(plain.text.contains("I clicked & waited.\n") && plain.text.contains("```\n\"Haze in blue\" failed: the disk is full.\nAnd more.\n```\n`io`, on the page \"Downloads\", ") && plain.text.contains("`dcmm-report-x.zip` goes with this."));
        // DCMM could not open, so there is no file to ask for.
        let bare = short(&Problem { error: Some(fault.clone()), ..Problem::default() }, "DCMM 1.28.0", None);
        assert!(!bare.link.contains("Please%20drag") && bare.text.contains("There is none: DCMM could not open."), "{}", bare.text);
        let crabs = Fault { message: "🦀".repeat(4000), page: "Launch options".into(), ..fault.clone() };
        for (wrote, error) in [("x".repeat(9000), None), ("كان يعمل ثم توقف ".repeat(300), Some(fault)), ("🦀".repeat(3000), Some(crabs.clone())), (String::new(), Some(crabs))] {
            let made = of(&wrote, error);
            assert!(made.link.len() <= LONGEST_LINK, "{}", made.link.len());
            assert_eq!(made.link.contains("all%20of%20it%20is%20in%20the%20file"), !wrote.is_empty());
            assert!(made.text.contains(wrote.trim()), "a chat gets all of it");
        }
        // Nobody is called by a name in a message.
        let named = Fault { message: "\"@somebody\" ``` failed".into(), ..Fault::default() };
        assert!(of("", Some(named)).text.contains("```\n\"@somebody\" ''' failed\n```\n`unknown`, 1970"));
        assert!(of("", None).link.contains("title=A%20problem%20with%20DCMM&"));
        assert!(of("First line\nsecond", None).link.contains("title=First%20line&"));
    }
}
