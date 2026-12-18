//! In-game text files (`resource/localization/<group>/<group>_<language>.txt`).
//!
//! Deadlock keeps its text in Valve KeyValues files of this shape:
//!
//! ```text
//! "lang"
//! {
//!     "Language"  "english"
//!     "Tokens"
//!     {
//!         "hero_vampire:n"  "Vampire"     // comments are allowed
//!     }
//! }
//! ```
//!
//! A mod that changes some text often ships a whole copy of such a file, taken
//! from the game version it was made for. In the game that copy replaces the
//! current file, so every line the game added later (a new hero's name, a new
//! item's description) goes missing. [`merge`] puts the mods' lines onto the
//! game's current file instead: the game's text, layout and comments stay,
//! values a mod sets replace the game's, and lines only a mod has are added.
//!
//! Without a record of the old game file it cannot tell a line the mod changed
//! from one it copied unchanged, so a copied line keeps the old value, exactly
//! as it does when the mod's file is used as it is; only missing lines are
//! restored.

use std::collections::HashMap;

/// One `"key" "value"` line of the Tokens block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    /// The key as written (quotes removed, escapes kept).
    pub key: String,
    /// The value exactly as written, quotes included, so it can be copied
    /// into another file without re-escaping.
    pub raw_value: String,
    /// Where the raw value is in the text (byte offsets).
    span: (usize, usize),
}

/// A parsed text file.
#[derive(Debug, Clone)]
pub struct LangFile {
    /// The text, decoded (a byte order mark is removed).
    pub text: String,
    /// Whether the file started with a UTF-8 byte order mark.
    pub bom: bool,
    /// The language named in the file, if any.
    pub language: Option<String>,
    pub tokens: Vec<Token>,
    /// Byte offset of the line holding the Tokens block's closing brace:
    /// new lines go in front of it.
    insert_at: usize,
    /// `"\r\n"` or `"\n"`, whichever the file uses.
    newline: &'static str,
}

impl LangFile {
    /// Lower-case keys (the game looks tokens up without regard to case).
    pub fn keys(&self) -> impl Iterator<Item = String> + '_ {
        self.tokens.iter().map(|t| t.key.to_lowercase())
    }
}

/// Decodes a text file: UTF-8 (with or without a byte order mark) or UTF-16
/// with a byte order mark, as older tools wrote them.
pub fn decode(bytes: &[u8]) -> Result<(String, bool), String> {
    if let Some(rest) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8(rest.to_vec()).map(|t| (t, true)).map_err(|_| "not valid UTF-8 text".into());
    }
    let utf16 = |rest: &[u8], little: bool| -> Result<String, String> {
        if !rest.len().is_multiple_of(2) {
            return Err("UTF-16 text with an odd number of bytes".into());
        }
        let (pairs, _) = rest.as_chunks::<2>();
        let units: Vec<u16> = pairs
            .iter()
            .map(|&pair| if little { u16::from_le_bytes(pair) } else { u16::from_be_bytes(pair) })
            .collect();
        String::from_utf16(&units).map_err(|_| "not valid UTF-16 text".into())
    };
    if let Some(rest) = bytes.strip_prefix(&[0xff, 0xfe]) {
        return utf16(rest, true).map(|t| (t, false));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xfe, 0xff]) {
        return utf16(rest, false).map(|t| (t, false));
    }
    String::from_utf8(bytes.to_vec()).map(|t| (t, false)).map_err(|_| "not valid UTF-8 text".into())
}

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Text,
    Open,
    Close,
}

#[derive(Debug, Clone)]
struct Lexeme {
    kind: Kind,
    /// Quotes removed for quoted text.
    text: String,
    start: usize,
    end: usize,
    /// Byte offset of the start of the line this lexeme is on.
    line_start: usize,
}

fn lex(text: &str) -> Result<Vec<Lexeme>, String> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    let mut line_start = 0;
    while i < bytes.len() {
        let b = bytes[i];
        match b {
            b'\n' => {
                i += 1;
                line_start = i;
            }
            b' ' | b'\t' | b'\r' => i += 1,
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                while i < bytes.len() && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'{' => {
                out.push(Lexeme { kind: Kind::Open, text: "{".into(), start: i, end: i + 1, line_start });
                i += 1;
            }
            b'}' => {
                out.push(Lexeme { kind: Kind::Close, text: "}".into(), start: i, end: i + 1, line_start });
                i += 1;
            }
            // A platform condition such as [$WIN32]: ignored.
            b'[' => {
                while i < bytes.len() && bytes[i] != b']' && bytes[i] != b'\n' {
                    i += 1;
                }
                i += 1;
            }
            b'"' => {
                let start = i;
                i += 1;
                let mut value = String::new();
                let mut closed = false;
                while i < bytes.len() {
                    match bytes[i] {
                        b'\\' if i + 1 < bytes.len() => {
                            value.push('\\');
                            // Escapes are kept as written; only `\"` matters for the scan.
                            let next = text[i + 1..].chars().next().unwrap_or('\\');
                            value.push(next);
                            i += 1 + next.len_utf8();
                        }
                        b'"' => {
                            closed = true;
                            i += 1;
                            break;
                        }
                        _ => {
                            let c = text[i..].chars().next().unwrap_or('\u{fffd}');
                            if c == '\n' {
                                line_start = i + 1;
                            }
                            value.push(c);
                            i += c.len_utf8();
                        }
                    }
                }
                if !closed {
                    return Err("a quoted text has no closing quote".into());
                }
                out.push(Lexeme { kind: Kind::Text, text: value, start, end: i, line_start });
            }
            _ => {
                let start = i;
                while i < bytes.len() && !matches!(bytes[i], b' ' | b'\t' | b'\r' | b'\n' | b'{' | b'}' | b'"') {
                    i += 1;
                }
                out.push(Lexeme { kind: Kind::Text, text: text[start..i].to_string(), start, end: i, line_start });
            }
        }
    }
    Ok(out)
}

/// Parses a text file's bytes.
pub fn parse(bytes: &[u8]) -> Result<LangFile, String> {
    let (text, bom) = decode(bytes)?;
    let lexemes = lex(&text)?;
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };

    // Walk the tree: a key is followed by a value or by a block.
    let mut path: Vec<String> = Vec::new();
    let mut tokens = Vec::new();
    let mut language = None;
    let mut insert_at = None;
    let mut i = 0;
    while i < lexemes.len() {
        let l = &lexemes[i];
        match l.kind {
            Kind::Close => {
                let in_tokens = path.len() == 2 && path[1].eq_ignore_ascii_case("tokens");
                if in_tokens && insert_at.is_none() {
                    insert_at = Some(l.line_start);
                }
                if path.pop().is_none() {
                    return Err("a closing brace without an opening one".into());
                }
                i += 1;
            }
            Kind::Open => return Err("a block without a name".into()),
            Kind::Text => {
                let Some(next) = lexemes.get(i + 1) else {
                    return Err(format!("\"{}\" has no value", l.text));
                };
                match next.kind {
                    Kind::Open => {
                        path.push(l.text.clone());
                        i += 2;
                    }
                    Kind::Close => return Err(format!("\"{}\" has no value", l.text)),
                    Kind::Text => {
                        let in_tokens = path.len() == 2 && path[1].eq_ignore_ascii_case("tokens");
                        if in_tokens {
                            tokens.push(Token {
                                key: l.text.clone(),
                                raw_value: text[next.start..next.end].to_string(),
                                span: (next.start, next.end),
                            });
                        } else if path.len() == 1 && l.text.eq_ignore_ascii_case("language") {
                            language = Some(next.text.clone());
                        }
                        i += 2;
                    }
                }
            }
        }
    }
    if !path.is_empty() {
        return Err("the file ends inside a block".into());
    }
    let insert_at = insert_at.ok_or("the file has no Tokens block")?;
    Ok(LangFile { text, bom, language, tokens, insert_at, newline })
}

/// The game's lines that a copy lacks (lower-case keys, in the game's order).
pub fn missing_from(game: &LangFile, copy: &LangFile) -> Vec<String> {
    let have: std::collections::HashSet<String> = copy.keys().collect();
    let mut seen = std::collections::HashSet::new();
    game.keys().filter(|k| !have.contains(k) && seen.insert(k.clone())).collect()
}

/// The result of putting mods' lines onto the game's file.
#[derive(Debug, Clone)]
pub struct Merged {
    /// The new file's bytes (UTF-8, with a byte order mark when the game's has one).
    pub bytes: Vec<u8>,
    /// Game lines none of the copies had, which the copies were hiding.
    pub restored: usize,
    /// Game lines whose value a copy replaces.
    pub replaced: usize,
    /// Lines only the copies have, added to the game's file.
    pub added: usize,
}

/// Puts the lines of `copies` onto `game`. Copies come in rising priority: a
/// later copy's value wins over an earlier one's.
pub fn merge(game: &LangFile, copies: &[&LangFile]) -> Merged {
    // key -> (key as written, raw value), the winning copy last.
    let mut wanted: HashMap<String, (String, String)> = HashMap::new();
    let mut order: Vec<String> = Vec::new();
    for copy in copies {
        for token in &copy.tokens {
            let lower = token.key.to_lowercase();
            if !wanted.contains_key(&lower) {
                order.push(lower.clone());
            }
            wanted.insert(lower, (token.key.clone(), token.raw_value.clone()));
        }
    }
    let game_keys: std::collections::HashSet<String> = game.keys().collect();

    // Replace values in place, keeping the game's layout and comments.
    let mut edits: Vec<(usize, usize, String)> = Vec::new();
    let mut replaced = 0;
    for token in &game.tokens {
        if let Some((_, raw)) = wanted.get(&token.key.to_lowercase()) {
            if *raw != token.raw_value {
                edits.push((token.span.0, token.span.1, raw.clone()));
                replaced += 1;
            }
        }
    }
    // Lines only the copies have go before the Tokens block's closing brace.
    let mut addition = String::new();
    let mut added = 0;
    for lower in &order {
        if !game_keys.contains(lower) {
            let (key, raw) = &wanted[lower];
            addition.push_str(&format!("\t\t\"{key}\"\t{raw}{}", game.newline));
            added += 1;
        }
    }
    if !addition.is_empty() {
        edits.push((game.insert_at, game.insert_at, addition));
    }
    edits.sort_by_key(|(start, _, _)| *start);

    let mut text = String::with_capacity(game.text.len() + 1024);
    let mut at = 0;
    for (start, end, replacement) in edits {
        text.push_str(&game.text[at..start]);
        text.push_str(&replacement);
        at = end;
    }
    text.push_str(&game.text[at..]);

    let restored = game.keys().filter(|k| !wanted.contains_key(k)).count();
    let mut bytes = Vec::with_capacity(text.len() + 3);
    if game.bom {
        bytes.extend_from_slice(&[0xef, 0xbb, 0xbf]);
    }
    bytes.extend_from_slice(text.as_bytes());
    Merged { bytes, restored, replaced, added }
}

/// Whether a path in a VPK is an in-game text file the game reads.
pub fn is_text_path(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.starts_with("resource/localization/") && path.ends_with(".txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = "\u{feff}\"lang\"\r\n{\r\n\t\"Language\"\t\t\"english\"\r\n\t\"Tokens\"\r\n\t{\r\n\t\t// Hero names\r\n\t\t\"hero_vampire:n\" \"Vampire\"\r\n\t\t\"hero_new:n\" \"Newcomer\"\r\n\t\t\"item_cool\" \"A \\\"cool\\\" item\"\r\n\t}\r\n}\r\n";

    fn file(text: &str) -> LangFile {
        parse(text.as_bytes()).unwrap()
    }

    #[test]
    fn a_text_file_is_read_with_its_comments_quotes_and_language() {
        let game = file(GAME);
        assert!(game.bom);
        assert_eq!(game.language.as_deref(), Some("english"));
        let keys: Vec<String> = game.keys().collect();
        assert_eq!(keys, ["hero_vampire:n", "hero_new:n", "item_cool"]);
        assert_eq!(game.tokens[2].raw_value, "\"A \\\"cool\\\" item\"");
    }

    #[test]
    fn an_old_copy_gets_the_lines_the_game_added_and_keeps_its_own() {
        let game = file(GAME);
        // Made before "hero_new" existed; renames the vampire; adds its own line.
        let old = file("\"lang\"\n{\n\"Language\" \"english\"\n\"Tokens\"\n{\n\"Hero_Vampire:n\" \"Count\"\n\"item_cool\" \"A \\\"cool\\\" item\"\n\"my_mod_line\" \"Hello\"\n}\n}\n");
        assert_eq!(missing_from(&game, &old), ["hero_new:n"]);

        let merged = merge(&game, &[&old]);
        let text = String::from_utf8(merged.bytes.clone()).unwrap();
        assert!(text.starts_with('\u{feff}'), "the game's byte order mark stays");
        let result = file(&text);
        let values: Vec<(String, String)> = result.tokens.iter().map(|t| (t.key.to_lowercase(), t.raw_value.clone())).collect();
        assert_eq!(
            values,
            [
                ("hero_vampire:n".to_string(), "\"Count\"".to_string()),
                ("hero_new:n".to_string(), "\"Newcomer\"".to_string()),
                ("item_cool".to_string(), "\"A \\\"cool\\\" item\"".to_string()),
                ("my_mod_line".to_string(), "\"Hello\"".to_string()),
            ]
        );
        assert!(text.contains("// Hero names"), "the game's comments stay");
        assert!(text.contains("\r\n\t\t\"my_mod_line\"\t\"Hello\"\r\n\t}"), "a new line uses the game's line ends: {text:?}");
        assert_eq!((merged.restored, merged.replaced, merged.added), (1, 1, 1));
    }

    #[test]
    fn a_later_copy_wins_and_a_complete_copy_restores_nothing() {
        let game = file(GAME);
        let low = file("\"lang\" { \"Tokens\" { \"hero_vampire:n\" \"Low\" \"hero_new:n\" \"Low new\" } }");
        let high = file("\"lang\" { \"Tokens\" { \"hero_vampire:n\" \"High\" } }");
        let merged = merge(&game, &[&low, &high]);
        let result = file(std::str::from_utf8(&merged.bytes).unwrap().trim_start_matches('\u{feff}'));
        assert_eq!(result.tokens[0].raw_value, "\"High\"");
        assert_eq!(result.tokens[1].raw_value, "\"Low new\"");
        assert_eq!(merged.restored, 1, "only item_cool was in neither copy");

        let same = file(GAME);
        assert!(missing_from(&game, &same).is_empty());
        let merged = merge(&game, &[&same]);
        assert_eq!(merged.bytes, GAME.as_bytes(), "an identical copy changes nothing");
    }

    #[test]
    fn utf16_files_and_broken_files() {
        let mut utf16 = vec![0xff, 0xfe];
        for unit in "\"lang\" { \"Tokens\" { \"a\" \"é\" } }".encode_utf16() {
            utf16.extend_from_slice(&unit.to_le_bytes());
        }
        let parsed = parse(&utf16).unwrap();
        assert_eq!(parsed.tokens[0].raw_value, "\"é\"");
        let mut big_endian = vec![0xfe, 0xff];
        for unit in "\"lang\" { \"Tokens\" { \"a\" \"é\" } }".encode_utf16() {
            big_endian.extend_from_slice(&unit.to_be_bytes());
        }
        assert_eq!(parse(&big_endian).unwrap().tokens[0].raw_value, "\"é\"");
        assert!(parse(&[0xff, 0xfe, 0x22]).is_err(), "an odd number of bytes is not UTF-16");

        for broken in ["\"lang\" { \"Tokens\" { \"a\" \"b\" }", "\"lang\" { \"Tokens\" { \"a\" } }", "\"lang\" { \"Language\" \"x\" }", "\"lang\" { \"Tokens\" { \"a\" \"unclosed } }"] {
            assert!(parse(broken.as_bytes()).is_err(), "{broken}");
        }
        assert!(is_text_path("resource/localization/citadel_main/citadel_main_english.txt"));
        assert!(!is_text_path("resource/localization/readme.md") && !is_text_path("scripts/heroes.vdata_c"));
    }
}
