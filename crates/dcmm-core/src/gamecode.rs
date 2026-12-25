//! The codes with which Deadlock's settings menu passes on reticles and key
//! bindings: `DL.` and, in a base64 of its own, two bytes for the kind, the
//! CRC-32 of the content, and the content packed with zstd.
//!
//! The content is a row of records, each a number for what it is, its length
//! and its bytes (numbers seven bits to a byte, the lowest first): 1 the
//! game's version, 2 the settings for all heroes, 3 those of one hero.
//! Settings are records too: 1 the hero's name, 2 a setting, which holds
//! 1 the number that stands for its name and 2 its value as text.

use crate::error::{Error, Result};
use base64::engine::general_purpose::GeneralPurposeConfig;
use base64::engine::{DecodePaddingMode, GeneralPurpose};
use base64::{alphabet::Alphabet, Engine};
use std::collections::BTreeMap;
use std::io::Read;

const BEGIN: &str = "DL.";
/// The first bytes of every code the game makes today.
const KIND: [u8; 2] = [1, 1];
/// The version of the game these settings are known from.
const VERSION: u64 = 6961;
/// Far more than all settings of all heroes take.
const LONGEST: usize = 1 << 20;

const LETTERS: Alphabet = match Alphabet::new("ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789._") {
    Ok(letters) => letters,
    Err(_) => panic!("64 different letters"),
};
const BASE64: GeneralPurpose = GeneralPurpose::new(&LETTERS, GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent));

/// Settings by the number that stands for their name.
pub type Settings = BTreeMap<u32, String>;

/// What a code holds.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shared {
    /// For all heroes.
    pub all: Settings,
    /// For single ones, by name (`hero_haze`).
    pub heroes: Vec<(String, Settings)>,
}

fn number(out: &mut Vec<u8>, mut n: u64) {
    while n > 127 {
        out.push(n as u8 | 128);
        n >>= 7;
    }
    out.push(n as u8);
}

fn record(out: &mut Vec<u8>, what: u64, content: &[u8]) {
    number(out, what);
    number(out, content.len() as u64);
    out.extend_from_slice(content);
}

fn take_number(bytes: &mut &[u8]) -> Option<u64> {
    let mut n = 0u64;
    for i in 0..10 {
        let (first, rest) = bytes.split_first()?;
        *bytes = rest;
        n |= u64::from(first & 127) << (7 * i);
        if first & 128 == 0 {
            return Some(n);
        }
    }
    None
}

/// The records in some bytes; `None` when they are not made of such.
fn records(mut bytes: &[u8]) -> Option<Vec<(u64, &[u8])>> {
    let mut out = Vec::new();
    while !bytes.is_empty() {
        let what = take_number(&mut bytes)?;
        let length = usize::try_from(take_number(&mut bytes)?).ok()?;
        let content = bytes.get(..length)?;
        bytes = &bytes[length..];
        out.push((what, content));
    }
    Some(out)
}

fn settings(bytes: &[u8]) -> Option<(Option<String>, Settings)> {
    let mut hero = None;
    let mut out = Settings::new();
    for (what, content) in records(bytes)? {
        match what {
            1 => hero = Some(String::from_utf8_lossy(content).into_owned()),
            2 => {
                let parts = records(content)?;
                let part = |n: u64| parts.iter().find(|(what, _)| *what == n).map(|(_, bytes)| *bytes);
                if let (Some(mut id), Some(value)) = (part(1), part(2)) {
                    out.insert(u32::try_from(take_number(&mut id)?).ok()?, String::from_utf8_lossy(value).into_owned());
                }
            }
            _ => {}
        }
    }
    Some((hero, out))
}

/// Reads the first code of the game in a text; `None` when there is none.
pub fn read(text: &str) -> Result<Option<Shared>> {
    let starts = |at: &usize| !text[..*at].ends_with(|c: char| c.is_ascii_alphanumeric());
    let Some(at) = text.match_indices(BEGIN).map(|(at, _)| at).find(starts) else { return Ok(None) };
    let letters = &text[at + BEGIN.len()..];
    let end = letters.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '='))).unwrap_or(letters.len());
    let not_whole = || Error::invalid("That code of the game is not whole. Copy it again, from DL. to its end.");
    // What is left over behind the last whole byte belongs to a cut code.
    let bytes = BASE64.decode(&letters[..end]).map_err(|_| not_whole())?;
    if bytes.len() < 6 || bytes[..2] != KIND {
        return Err(if bytes.len() < 6 { not_whole() } else { Error::invalid("DCMM does not know this kind of code yet: a newer version of the game made it.") });
    }
    let mut content = Vec::new();
    let mut packed = &bytes[6..];
    let unpacked = ruzstd::decoding::StreamingDecoder::new(&mut packed).ok().and_then(|d| d.take(LONGEST as u64 + 1).read_to_end(&mut content).ok());
    if unpacked.is_none() || content.len() > LONGEST || crc32fast::hash(&content).to_le_bytes() != bytes[2..6] {
        return Err(not_whole());
    }
    let read = || {
        let mut shared = Shared::default();
        for (what, content) in records(&content)? {
            match what {
                2 => shared.all.extend(settings(content)?.1),
                3 => {
                    let (hero, settings) = settings(content)?;
                    shared.heroes.push((hero.unwrap_or_default(), settings));
                }
                _ => {}
            }
        }
        Some(shared)
    };
    read().map(Some).ok_or_else(|| Error::invalid("DCMM cannot read this code of the game."))
}

/// A code with settings for all heroes, as the game's own.
pub fn write(all: &Settings) -> String {
    let mut inner = Vec::new();
    for (id, value) in all {
        let mut setting = Vec::new();
        let mut name = Vec::new();
        number(&mut name, u64::from(*id));
        record(&mut setting, 1, &name);
        record(&mut setting, 2, value.as_bytes());
        record(&mut inner, 2, &setting);
    }
    let mut content = Vec::new();
    let mut version = Vec::new();
    number(&mut version, VERSION);
    record(&mut content, 1, &version);
    record(&mut content, 2, &inner);
    let mut bytes = KIND.to_vec();
    bytes.extend(crc32fast::hash(&content).to_le_bytes());
    bytes.extend(unpacked_zstd(&content));
    format!("{BEGIN}{}", BASE64.encode(bytes))
}

/// The bytes as a zstd frame that does not make them any shorter.
fn unpacked_zstd(content: &[u8]) -> Vec<u8> {
    debug_assert!(content.len() < 65_792);
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd];
    match content.len() {
        n @ 0..=255 => out.extend([0x20, n as u8]),
        n => {
            out.push(0x60);
            out.extend(((n - 256) as u16).to_le_bytes());
        }
    }
    // The last block, as it is.
    out.extend(&((content.len() as u32) << 3 | 1).to_le_bytes()[..3]);
    out.extend_from_slice(content);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From the game's window for sharing settings: the reticles of all
    /// heroes, of which Haze has one of her own.
    const TWO: &str = "DL.AQHIwjBmKLUv_WBAAXUKADIPOy0gWwfAZAx3rkMzp8RSUgWpRz2MK50JSrlScAAwADBFHM_uCwgIseZayd67LAHdfvp74.nvkae_392OC9_rpx_CUPzNuB.Jr21H5F50guLtRqSuGZzMRjY8xTOxSDAZimXA3xbPVZMRG8ekx2fAq7yp5Cl3tQuoPiXQfdvx81EY2BLgRDon4liTQm3.CC_Y5.qQqEyZD75R_w.0xCDqsejxF35RYHPmhe_8Z9hy6417NlK35i8nVVFqg3_AiqQVO.O_0G0KeTOn38EfULu.sjMnEELSGQ0A9n6HFM1lUpn_h6yUbOaH_9M7cs8DM6gBLWHKTBWUY3nwRIRIelCUCFbyLICV4ip0H4VO9E2uOPGVoHWbA7JtJIn4F21HM7EGojFLuOMBxqPtcCQPAcUCIGQ.Wd4rN7M28cEviEzNV9Zw_rLTh3v4G94f5dU=";

    #[test]
    fn a_code_with_a_heros_own_settings_is_read() {
        let shared = read(TWO).unwrap().unwrap();
        assert_eq!((shared.all.len(), shared.heroes.len()), (21, 1));
        let (hero, settings) = &shared.heroes[0];
        assert_eq!((hero.as_str(), settings.len(), settings[&0x64da_8fed].as_str()), ("hero_haze", 20, "3"));
        assert_eq!(shared.all[&0x64da_8fed], "6");
    }

    #[test]
    fn what_is_written_reads_back() {
        for n in [0u32, 1, 9, 40, 2000] {
            let all: Settings = (0..n).map(|i| (i.wrapping_mul(0x9E37_79B9), format!("value {i}"))).collect();
            let code = write(&all);
            assert_eq!(read(&code).unwrap().unwrap(), Shared { all, heroes: Vec::new() });
        }
    }

    #[test]
    fn broken_codes_are_refused_and_other_text_is_none() {
        assert_eq!(read("citadel_crosshair_pip_gap 2").unwrap(), None);
        let code = write(&[(7, "seven".to_string())].into());
        for bad in ["DL.", "DL.AQ", &code[..code.len() - 9], &code.replacen("AQ", "Ag", 1), &format!("DL.{}", "A".repeat(4000))] {
            assert!(read(bad).is_err(), "{bad}");
        }
        // Any letter changed: the sum no longer fits, or it is no code at all.
        for at in 3..code.trim_end_matches('=').len() {
            let mut other = code.clone().into_bytes();
            other[at] = if other[at] == b'B' { b'C' } else { b'B' };
            let _ = read(&String::from_utf8(other).unwrap());
        }
    }
}
