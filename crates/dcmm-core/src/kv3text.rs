//! KeyValues3 in its text form, as models keep their settings: where each
//! member of an object stands in the text, so that one can be renamed, taken
//! out or added and all the rest stays letter for letter.

use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub enum Tok<'a> {
    Ident(&'a str),
    Str(&'a str),
    Punct(char),
}

/// A token and where it stands.
pub type Placed<'a> = (Tok<'a>, usize, usize);

/// A member of an object.
#[derive(Debug, Clone)]
pub struct Member<'a> {
    pub name: &'a str,
    /// Where its name stands, and where its value does.
    pub key: Range<usize>,
    pub value: Range<usize>,
    pub tokens: Vec<Placed<'a>>,
}

impl Member<'_> {
    /// Where it stands with its name and value.
    pub fn whole(&self) -> Range<usize> {
        self.key.start..self.value.end
    }

    /// The text of its value, if that is one, or the path of a file.
    pub fn text(&self) -> Option<&str> {
        match self.tokens.last() {
            Some((Tok::Str(text), ..)) if self.tokens.len() <= 3 => Some(text),
            _ => None,
        }
    }
}

/// Tokens with where they stand; `None` for text that is not understood
/// (strings over several lines, strings and comments without an end).
fn tokens(text: &str) -> Option<Vec<Placed<'_>>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // A KV3 header is only recognised at the very start.
    if text.starts_with("<!--") {
        i = text.find("-->")? + 3;
    }
    while i < bytes.len() {
        let c = bytes[i];
        match c {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'/' if bytes.get(i + 1) == Some(&b'/') => {
                i = text[i..].find('\n').map_or(bytes.len(), |n| i + n);
            }
            b'/' if bytes.get(i + 1) == Some(&b'*') => {
                i += 2 + text[i + 2..].find("*/")? + 2;
            }
            b'"' => {
                if text[i..].starts_with("\"\"\"") {
                    return None;
                }
                let mut j = i + 1;
                loop {
                    match bytes.get(j)? {
                        b'\\' => j += 2,
                        b'"' => break,
                        b'\n' => return None,
                        _ => j += 1,
                    }
                }
                out.push((Tok::Str(&text[i + 1..j]), i, j + 1));
                i = j + 1;
            }
            b'{' | b'}' | b'[' | b']' | b'=' | b',' | b':' => {
                out.push((Tok::Punct(c as char), i, i + 1));
                i += 1;
            }
            _ => {
                let start = i;
                while i < bytes.len() && !b" \t\r\n{}[]=,:\"".contains(&bytes[i]) {
                    i += 1;
                }
                out.push((Tok::Ident(&text[start..i]), start, i));
            }
        }
    }
    Some(out)
}

/// An object: its members, and where its last bracket stands.
#[derive(Debug, Clone)]
pub struct Object<'a> {
    pub members: Vec<Member<'a>>,
    pub end: usize,
}

impl<'a> Object<'a> {
    /// The member with this name, in whatever case it is written.
    pub fn get(&self, name: &str) -> Option<&Member<'a>> {
        self.members.iter().find(|m| m.name.eq_ignore_ascii_case(name))
    }
}

/// The object that `text` is; `None` when it is not a single `{ ... }`.
pub fn object(text: &str) -> Option<Object<'_>> {
    let toks = tokens(text)?;
    if toks.first()?.0 != Tok::Punct('{') || toks.last()?.0 != Tok::Punct('}') {
        return None;
    }
    let mut members = Vec::new();
    let mut i = 1;
    let last = toks.len() - 1;
    while i < last {
        let (Tok::Ident(name), start, end) = toks[i] else { return None };
        if toks.get(i + 1)?.0 != Tok::Punct('=') {
            return None;
        }
        let from = i + 2;
        let to = skip_value(&toks, from)?;
        if to > last {
            return None;
        }
        let value = toks[from..to].to_vec();
        members.push(Member { name, key: start..end, value: value.first()?.1..value.last()?.2, tokens: value });
        i = to;
    }
    Some(Object { members, end: toks[last].1 })
}

/// Index just past the value that starts at `i`.
fn skip_value(toks: &[Placed<'_>], i: usize) -> Option<usize> {
    match toks.get(i)?.0 {
        Tok::Punct('{') | Tok::Punct('[') => {
            let mut depth = 0i32;
            for (j, (tok, _, _)) in toks.iter().enumerate().skip(i) {
                match tok {
                    Tok::Punct('{') | Tok::Punct('[') => depth += 1,
                    Tok::Punct('}') | Tok::Punct(']') => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        // `resource:"path"` and the like: a flag, a colon and a string.
        Tok::Ident(_) if toks.get(i + 1).map(|t| &t.0) == Some(&Tok::Punct(':')) => Some(i + 3),
        Tok::Ident(_) | Tok::Str(_) => Some(i + 1),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn members_are_found_where_they_stand() {
        let text = "<!-- kv3 {x} -->\n{\n\ta = 1.5 // one\n\tb = { c = [ 1, 2 ] d = resource:\"x}.vmdl\" }\n\te = resource:\"y.vpcf\"\n\tf = \"g\"\n} // }\n";
        let whole = object(text).unwrap();
        let found = &whole.members;
        assert_eq!(found.iter().map(|m| (m.name, &text[m.value.clone()])).collect::<Vec<_>>(), [("a", "1.5"), ("b", "{ c = [ 1, 2 ] d = resource:\"x}.vmdl\" }"), ("e", "resource:\"y.vpcf\""), ("f", "\"g\"")]);
        assert_eq!(&text[found[2].whole()], "e = resource:\"y.vpcf\"");
        assert_eq!(found.iter().map(Member::text).collect::<Vec<_>>(), [None, None, Some("y.vpcf"), Some("g")]);
        // The value of a member is an object of its own.
        let inner = &text[found[1].value.clone()];
        assert_eq!(object(inner).unwrap().members.iter().map(|m| m.name).collect::<Vec<_>>(), ["c", "d"]);
        assert_eq!((whole.end, object(inner).unwrap().end), (text.len() - 7, inner.len() - 1));
        assert_eq!((whole.get("B").map(|m| m.name), whole.get("c").map(|m| m.name)), (Some("b"), None));
    }

    #[test]
    fn what_is_not_understood_is_declined() {
        for text in ["", "a = 1", "{ a 1 }", "{ a = }", "{ a = { b = 1 }", "{ a = \"\"\"b\"\"\" }", "{ a = \"b\n\" }", "{ \"a\" = 1 }", "{ a = 1 } b", "{ /* a = 1 }"] {
            assert!(object(text).is_none(), "{text}");
        }
        assert_eq!(object("{}").map(|o| (o.members.len(), o.end)), Some((0, 1)));
    }
}
