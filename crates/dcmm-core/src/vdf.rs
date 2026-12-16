//! Minimal parser for Valve's text KeyValues format (`.vdf`, `.acf`).
//!
//! Only what DCMM needs: nested objects, quoted and bare tokens, `//` comments
//! and `[$CONDITIONAL]` tags (ignored). Keys keep their order and duplicates.

use crate::error::{Error, Result};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Str(String),
    Obj(Vec<(String, Value)>),
}

impl Value {
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::Str(s) => Some(s),
            Value::Obj(_) => None,
        }
    }

    pub fn as_obj(&self) -> Option<&[(String, Value)]> {
        match self {
            Value::Obj(o) => Some(o),
            Value::Str(_) => None,
        }
    }

    /// Case-insensitive child lookup (KeyValues keys are case-insensitive).
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.as_obj()?
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(key))
            .map(|(_, v)| v)
    }

    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key)?.as_str()
    }
}

#[derive(Debug, PartialEq)]
enum Token {
    Str(String),
    Open,
    Close,
}

struct Lexer<'a> {
    chars: std::iter::Peekable<std::str::Chars<'a>>,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        Lexer {
            chars: text.chars().peekable(),
        }
    }

    fn next_token(&mut self) -> Option<Token> {
        loop {
            let c = *self.chars.peek()?;
            if c.is_whitespace() || c == '\u{feff}' {
                self.chars.next();
            } else if c == '/' {
                // `//` comment: skip to end of line. A lone `/` starts a bare token.
                let mut ahead = self.chars.clone();
                ahead.next();
                if ahead.peek() == Some(&'/') {
                    for c in self.chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                } else {
                    return Some(self.bare());
                }
            } else if c == '[' {
                // Conditional such as [$WIN32]: skip it.
                for c in self.chars.by_ref() {
                    if c == ']' {
                        break;
                    }
                }
            } else {
                break;
            }
        }
        match *self.chars.peek()? {
            '{' => {
                self.chars.next();
                Some(Token::Open)
            }
            '}' => {
                self.chars.next();
                Some(Token::Close)
            }
            '"' => {
                self.chars.next();
                Some(self.quoted())
            }
            _ => Some(self.bare()),
        }
    }

    fn quoted(&mut self) -> Token {
        let mut out = String::new();
        while let Some(c) = self.chars.next() {
            match c {
                '"' => break,
                '\\' => match self.chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other), // \\ and \"
                    None => break,
                },
                c => out.push(c),
            }
        }
        Token::Str(out)
    }

    fn bare(&mut self) -> Token {
        let mut out = String::new();
        while let Some(&c) = self.chars.peek() {
            if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                break;
            }
            out.push(c);
            self.chars.next();
        }
        Token::Str(out)
    }
}

/// Parses a KeyValues document into its top-level key/value pairs.
pub fn parse(text: &str) -> Result<Vec<(String, Value)>> {
    let mut lexer = Lexer::new(text);
    let items = parse_items(&mut lexer, 0)?;
    Ok(items)
}

/// Parses a document and returns it wrapped as a single object value.
pub fn parse_root(text: &str) -> Result<Value> {
    Ok(Value::Obj(parse(text)?))
}

fn parse_items(lexer: &mut Lexer<'_>, depth: usize) -> Result<Vec<(String, Value)>> {
    if depth > 64 {
        return Err(Error::invalid("KeyValues data is nested too deeply"));
    }
    let mut items = Vec::new();
    loop {
        let key = match lexer.next_token() {
            None => {
                if depth == 0 {
                    return Ok(items);
                }
                return Err(Error::invalid("KeyValues data ended inside a { block"));
            }
            Some(Token::Close) => {
                if depth == 0 {
                    return Err(Error::invalid("KeyValues data has an unmatched }"));
                }
                return Ok(items);
            }
            Some(Token::Open) => return Err(Error::invalid("KeyValues block without a key")),
            Some(Token::Str(k)) => k,
        };
        match lexer.next_token() {
            Some(Token::Str(v)) => items.push((key, Value::Str(v))),
            Some(Token::Open) => {
                let children = parse_items(lexer, depth + 1)?;
                items.push((key, Value::Obj(children)));
            }
            Some(Token::Close) | None => {
                return Err(Error::invalid(format!(
                    "KeyValues key \"{key}\" has no value"
                )))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIBRARY_FOLDERS: &str = r#"
"libraryfolders"
{
	"0"
	{
		"path"		"C:\\Program Files (x86)\\Steam"
		"label"		""
		"apps"
		{
			"228980"		"408232713"
		}
	}
	"1"
	{
		"path"		"D:\\SteamLibrary"
		"apps"
		{
			"1422450"		"30123456789"   // Deadlock
		}
	}
}
"#;

    #[test]
    fn parses_library_folders() {
        let root = parse_root(LIBRARY_FOLDERS).unwrap();
        let folders = root.get("LibraryFolders").unwrap();
        assert_eq!(
            folders.get("0").unwrap().get_str("path"),
            Some("C:\\Program Files (x86)\\Steam")
        );
        let second = folders.get("1").unwrap();
        assert_eq!(second.get_str("path"), Some("D:\\SteamLibrary"));
        assert!(second.get("apps").unwrap().get("1422450").is_some());
    }

    #[test]
    fn parses_bare_tokens_comments_and_conditionals() {
        let text = "Root\n{\n  // comment\n  Game citadel/addons\n  Key \"v\" [$WIN32]\n  Sub { a b }\n}\n";
        let root = parse_root(text).unwrap();
        let r = root.get("root").unwrap();
        assert_eq!(r.get_str("game"), Some("citadel/addons"));
        assert_eq!(r.get_str("key"), Some("v"));
        assert_eq!(r.get("sub").unwrap().get_str("a"), Some("b"));
    }

    #[test]
    fn rejects_unbalanced_documents() {
        assert!(parse("a { b c").is_err());
        assert!(parse("a b }").is_err());
        assert!(parse("a").is_err());
    }

    #[test]
    fn keeps_duplicate_keys_in_order() {
        let items = parse("Game a\nGame b\n").unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].1.as_str(), Some("b"));
    }
}
