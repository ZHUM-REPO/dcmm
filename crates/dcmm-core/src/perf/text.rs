//! The text of a config: blocks with names, as `gameinfo.gi` has them.

use super::*;

// ---------------------------------------------------------------------------
// Reading the format
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Node {
    pub(super) key: String,
    /// From the first byte of the key to the last one of the value.
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) value: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Value {
    Text(String),
    /// `close` is where the block's `}` stands.
    Block { nodes: Vec<Node>, close: usize },
}

enum Token {
    Word { text: String, start: usize, end: usize },
    Open,
    Close(usize),
}

struct Tokens<'a> {
    text: &'a str,
    pos: usize,
}

impl Tokens<'_> {
    pub(super) fn next(&mut self) -> Result<Option<Token>> {
        let bytes = self.text.as_bytes();
        loop {
            let Some(&c) = bytes.get(self.pos) else { return Ok(None) };
            let start = self.pos;
            match c {
                c if c.is_ascii_whitespace() => self.pos += 1,
                b'/' if bytes.get(start + 1) == Some(&b'/') => {
                    self.pos = self.text[start..].find('\n').map_or(bytes.len(), |n| start + n);
                }
                b'{' => {
                    self.pos += 1;
                    return Ok(Some(Token::Open));
                }
                b'}' => {
                    self.pos += 1;
                    return Ok(Some(Token::Close(start)));
                }
                b'"' => {
                    let mut end = start + 1;
                    while let Some(&b) = bytes.get(end) {
                        match b {
                            b'"' => break,
                            b'\\' if matches!(bytes.get(end + 1), Some(b'"' | b'\\')) => end += 2,
                            b'\n' => return Err(self.broken(start, "a quote is not closed on its line")),
                            _ => end += 1,
                        }
                    }
                    if end >= bytes.len() {
                        return Err(self.broken(start, "a quote is never closed"));
                    }
                    self.pos = end + 1;
                    return Ok(Some(Token::Word { text: self.text[start + 1..end].to_string(), start, end: end + 1 }));
                }
                _ => {
                    let mut end = start;
                    while let Some(&b) = bytes.get(end) {
                        if b.is_ascii_whitespace() || matches!(b, b'{' | b'}' | b'"') || (b == b'/' && bytes.get(end + 1) == Some(&b'/')) {
                            break;
                        }
                        end += 1;
                    }
                    // `[$WIN32]` or `[ $LINUX || $OSX ]` after a value: for
                    // which systems it counts.
                    if let Some(condition) = self.condition(start) {
                        self.pos = condition;
                        continue;
                    }
                    self.pos = end;
                    return Ok(Some(Token::Word { text: self.text[start..end].to_string(), start, end }));
                }
            }
        }
    }

    /// Where a condition that starts at `at` ends.
    fn condition(&self, at: usize) -> Option<usize> {
        let line = self.text[at..].lines().next()?;
        let close = line.strip_prefix('[')?.find(']')? + 1;
        line[..close].contains('$').then_some(at + close + 1)
    }

    fn broken(&self, at: usize, what: &str) -> Error {
        Error::GameInfo(format!("line {}: {what}", self.text[..at.min(self.text.len())].matches('\n').count() + 1))
    }
}

/// Reads a whole text: its keys with their values and blocks.
pub(super) fn parse(text: &str) -> Result<Vec<Node>> {
    let mut tokens = Tokens { text, pos: 0 };
    let (nodes, close) = parse_block(&mut tokens, 0)?;
    match close {
        Some(at) => Err(tokens.broken(at, "a } too many")),
        None => Ok(nodes),
    }
}

/// The nodes up to the block's `}` (and where that is), or to the end.
fn parse_block(tokens: &mut Tokens, depth: usize) -> Result<(Vec<Node>, Option<usize>)> {
    if depth > 32 {
        return Err(tokens.broken(tokens.pos, "blocks inside blocks without end"));
    }
    let mut nodes = Vec::new();
    loop {
        let (key, start, key_end) = match tokens.next()? {
            None => return Ok((nodes, None)),
            Some(Token::Close(at)) => return Ok((nodes, Some(at))),
            Some(Token::Open) => return Err(tokens.broken(tokens.pos - 1, "a { without a name in front")),
            Some(Token::Word { text, start, end }) => (text, start, end),
        };
        match tokens.next()? {
            Some(Token::Word { text, end, .. }) => nodes.push(Node { key, start, end, value: Value::Text(text) }),
            Some(Token::Open) => {
                let (inner, close) = parse_block(tokens, depth + 1)?;
                let Some(close) = close else { return Err(tokens.broken(start, &format!("the block {key} is never closed"))) };
                nodes.push(Node { key, start, end: close + 1, value: Value::Block { nodes: inner, close } });
            }
            Some(Token::Close(_)) | None => return Err(tokens.broken(key_end, &format!("{key} has no value"))),
        }
    }
}

impl Node {
    pub(super) fn block(&self) -> Option<(&[Node], usize)> {
        match &self.value {
            Value::Block { nodes, close } => Some((nodes, *close)),
            Value::Text(_) => None,
        }
    }

    /// The value a console variable has with this entry: its text, or the
    /// `default` of its block.
    pub(super) fn setting(&self) -> Option<&str> {
        match &self.value {
            Value::Text(text) => Some(text),
            Value::Block { nodes, .. } => nodes.iter().rev().find(|n| n.key.eq_ignore_ascii_case("default")).and_then(|n| match &n.value {
                Value::Text(text) => Some(text.as_str()),
                Value::Block { .. } => None,
            }),
        }
    }
}

pub(super) fn find<'a>(nodes: &'a [Node], key: &str) -> Option<&'a Node> {
    nodes.iter().rev().find(|n| n.key.eq_ignore_ascii_case(key))
}

/// The contents of the `GameInfo` block, or the nodes themselves when a text
/// starts further inside.
pub(super) fn inside(nodes: &[Node]) -> &[Node] {
    match nodes {
        [only] if only.key.eq_ignore_ascii_case("GameInfo") => only.block().map_or(nodes, |(inner, _)| inner),
        _ => nodes,
    }
}
