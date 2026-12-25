//! Codes to give something to somebody else without a server: a word that
//! says what it is, and the packed JSON behind it, in characters that survive
//! a chat.
//!
//! ```text
//! code = prefix + base64url( deflate( JSON ) )
//! ```

use crate::error::{Error, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::Serialize;
use std::io::{Read, Write};

/// `what` it is called in messages: "profile".
pub fn pack(prefix: &str, what: &str, value: &impl Serialize) -> Result<String> {
    let json = serde_json::to_vec(value).map_err(|e| Error::invalid(format!("the {what} could not be written: {e}")))?;
    let mut deflate = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    let packed = deflate.write_all(&json).and_then(|()| deflate.finish()).map_err(|e| Error::invalid(format!("the {what} could not be packed: {e}")))?;
    Ok(format!("{prefix}{}", URL_SAFE_NO_PAD.encode(packed)))
}

/// The JSON of a code, or of a text that is the JSON itself; at most `most`
/// bytes of it.
pub fn unpack(prefix: &str, what: &str, text: &str, most: u64) -> Result<Vec<u8>> {
    let text = text.trim().trim_matches('`').trim();
    let json = if let Some(code) = text.strip_prefix(prefix) {
        let code: String = code.chars().filter(|c| !c.is_whitespace()).collect();
        let packed = URL_SAFE_NO_PAD.decode(code.trim_end_matches('=')).map_err(|_| Error::invalid(format!("this {what} code is not complete: copy all of it")))?;
        let mut json = Vec::new();
        flate2::read::DeflateDecoder::new(packed.as_slice()).take(most + 1).read_to_end(&mut json).map_err(|_| Error::invalid(format!("this {what} code is damaged")))?;
        json
    } else if text.starts_with('{') {
        text.as_bytes().to_vec()
    } else {
        return Err(Error::invalid(format!("this is not a {what} code: one starts with {prefix}")));
    };
    if json.len() as u64 > most {
        return Err(Error::invalid(format!("this {what} is too large")));
    }
    Ok(json)
}
