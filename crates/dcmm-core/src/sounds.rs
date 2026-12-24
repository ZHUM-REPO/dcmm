//! Compiled sounds (`.vsnd_c`). What a sound is stands in the `CTRL` block:
//! its rate, channels and length, where it loops, and how loud it is over
//! time. The sound itself follows the file's blocks, in the game's own files
//! always as MP3; the engine also takes plain numbers of 16 bits.

use crate::kv3doc::{Doc, New};
use crate::resource::Resource;
use crate::{kv3, mp3};

/// The rate every sound of the game has, and the ones made here get.
pub(crate) const RATE: u32 = 44100;
const MP3: &str = "MP3";
const PCM: &str = "PCM16";

/// A sound out of a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub channels: u16,
    pub seconds: f64,
    pub looped: bool,
    /// It was made silent here.
    pub muted: bool,
    /// A file every player takes: an MP3, or a WAV.
    pub playable: Vec<u8>,
}

/// What goes in the place of a sound.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Put<'a> {
    Silence,
    Own(&'a Own),
}

/// A sound of the player's own, at [`RATE`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Own {
    /// 1 or 2.
    pub channels: u16,
    /// 16 bits for each sample, the channels in turn.
    pub samples: Vec<i16>,
    /// The file it came from, if that is an MP3 nothing was changed in.
    pub mp3: Option<Vec<u8>>,
}

impl Own {
    /// The samples for so many channels.
    fn as_channels(&self, channels: u16) -> Vec<i16> {
        match (self.channels, channels) {
            (2, 1) => self.samples.as_chunks::<2>().0.iter().map(|[l, r]| ((i32::from(*l) + i32::from(*r)) / 2) as i16).collect(),
            (1, 2) => self.samples.iter().flat_map(|s| [*s, *s]).collect(),
            _ => self.samples.clone(),
        }
    }
}

struct Parts<'a> {
    resource: Resource,
    /// Which of its blocks says what the sound is.
    about: usize,
    values: kv3::Node,
    audio: &'a [u8],
}

fn parts(file: &[u8]) -> Result<Parts<'_>, String> {
    let resource = Resource::parse(file)?;
    let about = resource.blocks.iter().position(|b| b.is("CTRL")).ok_or("the sound does not say what it is")?;
    let values = kv3::read(&resource.blocks[about].data)?;
    let start = file.get(..4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let length = values.at("m_vSound").at("m_nStreamingSize").whole().ok_or("the sound does not say how long it is")? as usize;
    let audio = file.get(start..).and_then(|rest| rest.get(..length)).ok_or("the sound is cut off")?;
    Ok(Parts { resource, about, values, audio })
}

fn wav(samples: &[u8], channels: u16, rate: u32, bits: u16) -> Vec<u8> {
    let each = channels * bits / 8;
    let mut out = Vec::with_capacity(44 + samples.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + samples.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt \x10\0\0\0\x01\0");
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * u32::from(each)).to_le_bytes());
    out.extend_from_slice(&each.to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    out.extend_from_slice(samples);
    out
}

pub fn read(file: &[u8]) -> Result<Sound, String> {
    let Parts { values, audio, .. } = parts(file)?;
    let about = values.at("m_vSound");
    let number = |name: &str| about.at(name).number().unwrap_or(0.0);
    let channels = number("m_nChannels").clamp(1.0, 8.0) as u16;
    let rate = number("m_nRate") as u32;
    let playable = match about.at("m_nFormat").text() {
        MP3 => audio.to_vec(),
        PCM => wav(audio, channels, rate, 16),
        // A WAV counts 8 bits from 0, the game from -128.
        "PCM8" => wav(&audio.iter().map(|b| b ^ 0x80).collect::<Vec<_>>(), channels, rate, 8),
        other => return Err(format!("sounds stored as {other} cannot be played here")),
    };
    Ok(Sound {
        channels,
        seconds: number("m_flDuration"),
        looped: number("m_nLoopStart") >= 0.0,
        muted: about.at("m_nFormat").text() == MP3 && mp3::is_silence(audio),
        playable,
    })
}

/// How loud a sound is in each window of time: the mean of its louder
/// channel, as the game's compiler measures it.
fn loudness(samples: &[i16], channels: u16, window: usize) -> Vec<f32> {
    let each = usize::from(channels.max(1));
    samples
        .chunks_exact(window.max(1) * each)
        .map(|part| {
            let sum: f64 = part.chunks_exact(each).map(|now| now.iter().map(|s| (f64::from(*s) / 32768.0).powi(2)).fold(0.0, f64::max)).sum();
            (sum / window.max(1) as f64).sqrt() as f32
        })
        .collect()
}

/// The game's file with another sound in it. It keeps the number of
/// channels, and whether it loops: that belongs to where it is heard.
pub fn replace(stock: &[u8], put: Put<'_>) -> Result<Vec<u8>, String> {
    let Parts { mut resource, about, values, .. } = parts(stock)?;
    let old = values.at("m_vSound");
    let whole = |name: &str| old.at(name).number().unwrap_or(0.0);
    let channels = whole("m_nChannels").clamp(1.0, 2.0) as u16;

    let own = match put {
        Put::Silence => Vec::new(),
        Put::Own(own) => own.as_channels(channels),
    };
    let (format, samples, audio) = match put {
        Put::Silence => {
            let samples = (whole("m_flDuration").clamp(0.02, 3600.0) * f64::from(RATE)).round() as u32;
            (MP3, samples, mp3::silence(channels, samples))
        }
        Put::Own(o) => match o.mp3.as_deref().map(mp3::read) {
            Some(Ok(m)) if (m.rate, m.channels) == (RATE, channels) => (MP3, m.samples, m.frames.to_vec()),
            _ => (PCM, (own.len() / usize::from(channels)) as u32, own.iter().flat_map(|s| s.to_le_bytes()).collect()),
        },
    };
    if samples == 0 {
        return Err("there is nothing to hear in this sound".into());
    }
    let int = |v: usize| i32::try_from(v).map_err(|_| "the sound is too long".to_string());
    let seconds = samples as f32 / RATE as f32;

    let mut doc = Doc::read(&resource.blocks[about].data)?;
    let mut set = |name: &str, new: New<'_>| doc.set(&["m_vSound", name], new);
    set("m_nRate", New::Int(RATE as i32))?;
    set("m_nFormat", New::Text(format))?;
    set("m_nChannels", New::Int(i32::from(channels)))?;
    set("m_nSampleCount", New::Int(int(samples as usize)?))?;
    set("m_flDuration", New::Float(seconds))?;
    set("m_nStreamingSize", New::Int(int(audio.len())?))?;
    if whole("m_nLoopStart") >= 0.0 && whole("m_nLoopEnd") > 0.0 {
        set("m_nLoopStart", New::Int(0))?;
        set("m_nLoopEnd", New::Int(int(samples as usize - 1)?))?;
    }

    // How loud it is over time, which the game moves other things by.
    let analyzer = values.at("m_pEnvelopeAnalyzer");
    let window = (analyzer.at("m_fAnalysisWindowMs").number().unwrap_or(0.0) / 1000.0) as f32;
    if window > 0.0 && analyzer.at("m_curve").has("m_spline") {
        let per = (window * RATE as f32).round() as usize;
        let mut curve = loudness(&own, channels, per);
        curve.resize(samples as usize / per, 0.0);
        let slope = |i: usize| match (curve.get(i), curve.get(i + 1)) {
            (Some(now), Some(next)) => (next - now) / window,
            _ => 0.0,
        };
        let curve_at = |name| ["m_pEnvelopeAnalyzer", "m_curve", name];
        doc.fill(&curve_at("m_spline"), curve.len(), |i| {
            vec![
                ("x", New::Float(i as f32 * window)),
                ("y", New::Float(curve[i])),
                ("m_flSlopeIncoming", New::Float(if i > 0 { slope(i - 1) } else { 0.0 })),
                ("m_flSlopeOutgoing", New::Float(slope(i))),
            ]
        })?;
        doc.fill(&curve_at("m_tangents"), curve.len(), |_| Vec::new())?;
        if !analyzer.at("m_curve").at("m_vDomainMaxs").list().is_empty() {
            doc.set(&["m_pEnvelopeAnalyzer", "m_curve", "m_vDomainMaxs", "0"], New::Float(seconds))?;
        }
    }
    resource.blocks[about].data = doc.to_bytes();
    let mut out = resource.to_bytes();
    out.extend_from_slice(&audio);
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::kv3::testing::{encode, T};
    use crate::resource::ResourceBlock;

    /// A sound as the game stores one, half a second of silence.
    pub fn stock(channels: u16, looped: bool) -> Vec<u8> {
        let samples = RATE as i32 / 2;
        let audio = mp3::silence(channels, samples as u32);
        let point = |x: f32| T::Obj(vec![("m_flSlopeIncoming", T::F(9.0)), ("m_flSlopeOutgoing", T::F(9.0)), ("x", T::F(x)), ("y", T::F(9.0))]);
        let tangent = || T::Obj(vec![("m_nIncomingTangent", T::S("CURVE_TANGENT_LINEAR"))]);
        let curve = T::Obj(vec![
            ("m_spline", T::List(vec![point(0.0), point(0.02)])),
            ("m_tangents", T::List(vec![tangent(), tangent()])),
            ("m_vDomainMaxs", T::List(vec![T::F(0.5), T::F(1.0)])),
        ]);
        let about = T::Obj(vec![
            ("m_nRate", T::I(RATE as i32)),
            ("m_nFormat", T::S("MP3")),
            ("m_nChannels", T::I(i32::from(channels))),
            ("m_nLoopStart", T::I(if looped { 0 } else { -1 })),
            ("m_nLoopEnd", T::I(if looped { samples - 1 } else { 0 })),
            ("m_nSampleCount", T::I(samples)),
            ("m_flDuration", T::F(0.5)),
            ("m_nStreamingSize", T::I(audio.len() as i32)),
        ]);
        let ctrl = T::Obj(vec![("m_vSound", about), ("m_pEnvelopeAnalyzer", T::Obj(vec![("m_curve", curve), ("m_fAnalysisWindowMs", T::F(20.0))]))]);
        let blocks = vec![ResourceBlock { kind: *b"RED2", data: vec![1, 2, 3] }, ResourceBlock { kind: *b"DATA", data: Vec::new() }, ResourceBlock { kind: *b"CTRL", data: encode(&ctrl) }];
        let mut out = Resource { header_version: 12, type_version: 5, blocks }.to_bytes();
        out.extend_from_slice(&audio);
        out
    }

    fn about(file: &[u8]) -> kv3::Node {
        kv3::read(&Resource::parse(file).unwrap().block("CTRL").unwrap().data).unwrap()
    }

    #[test]
    fn a_sound_of_the_players_own_goes_in() {
        let stock = stock(1, false);
        // A quarter second, loud on the left only, then quiet.
        let quarter = RATE as usize / 4;
        let samples: Vec<i16> = (0..quarter).flat_map(|i| if i < quarter / 2 { [16384, 0] } else { [0, 0] }).collect();
        let own = Own { channels: 2, samples, mp3: None };
        let file = replace(&stock, Put::Own(&own)).unwrap();
        let sound = read(&file).unwrap();
        assert_eq!((sound.channels, sound.looped, sound.muted, sound.seconds), (1, false, false, 0.25), "one channel, as before");
        assert_eq!((&sound.playable[..4], sound.playable.len()), (&b"RIFF"[..], 44 + quarter * 2));
        assert_eq!(i16::from_le_bytes([sound.playable[44], sound.playable[45]]), 8192, "both channels together");

        let values = about(&file);
        let v = values.at("m_vSound");
        assert_eq!((v.at("m_nFormat").text(), v.at("m_nSampleCount").number(), v.at("m_nStreamingSize").number()), ("PCM16", Some(quarter as f64), Some(quarter as f64 * 2.0)));
        let curve = values.at("m_pEnvelopeAnalyzer").at("m_curve");
        let points: Vec<[f64; 4]> = curve.at("m_spline").list().iter().map(|p| ["x", "y", "m_flSlopeIncoming", "m_flSlopeOutgoing"].map(|k| (p.at(k).number().unwrap() * 1e3).round() / 1e3)).collect();
        assert_eq!((points.len(), curve.at("m_tangents").list().len()), (12, 12));
        assert_eq!((points[0], points[1], points[11]), ([0.0, 0.25, 0.0, 0.0], [0.02, 0.25, 0.0, 0.0], [0.22, 0.0, 0.0, 0.0]));
        assert!(points[6][1] > 0.05 && points[6][1] < 0.25 && points[6][2] < 0.0 && points[6][2] == points[5][3], "{:?}", points[6]);
        assert_eq!(curve.at("m_vDomainMaxs").list()[0].number(), Some(0.25));
        // The other blocks stay, and nothing stands behind the sound.
        let resource = Resource::parse(&file).unwrap();
        assert_eq!((resource.type_version, &resource.block("RED2").unwrap().data[..], file.len()), (5, &[1, 2, 3][..], resource.to_bytes().len() + quarter * 2));
    }

    #[test]
    fn an_mp3_goes_in_as_it_is_if_it_fits() {
        let mp3 = [&b"ID3\x04\0\0\0\0\0\x01x"[..], &mp3::silence(2, 1152)].concat();
        let own = Own { channels: 2, samples: vec![0; 2304 * 2], mp3: Some(mp3) };
        let file = replace(&stock(2, true), Put::Own(&own)).unwrap();
        let v = about(&file);
        let v = v.at("m_vSound");
        assert_eq!((v.at("m_nFormat").text(), v.at("m_nSampleCount").number(), v.at("m_nLoopStart").number(), v.at("m_nLoopEnd").number()), ("MP3", Some(2304.0), Some(0.0), Some(2303.0)), "it still loops");
        assert_eq!(file[file.len() - 208..file.len() - 204], [0xFF, 0xFB, 0x10, 0x04]);
        // For a place with one channel it is stored as plain numbers.
        let v = about(&replace(&stock(1, false), Put::Own(&own)).unwrap());
        assert_eq!((v.at("m_vSound").at("m_nFormat").text(), v.at("m_vSound").at("m_nLoopStart").number()), ("PCM16", Some(-1.0)));
    }

    #[test]
    fn silence_is_as_long_as_the_sound_was() {
        let file = replace(&replace(&stock(2, false), Put::Own(&Own { channels: 1, samples: vec![500; 44100], mp3: None })).unwrap(), Put::Silence).unwrap();
        let sound = read(&file).unwrap();
        assert_eq!((sound.muted, sound.seconds, sound.channels), (true, 1.0, 2));
        let curve = about(&file);
        assert!(curve.at("m_pEnvelopeAnalyzer").at("m_curve").at("m_spline").list().iter().all(|p| p.at("y").number() == Some(0.0)));
    }

    #[test]
    fn what_is_no_sound_is_refused() {
        let stock = stock(1, false);
        let empty = Own { channels: 1, samples: Vec::new(), mp3: None };
        assert!(replace(&stock, Put::Own(&empty)).unwrap_err().contains("nothing to hear"));
        assert!(read(b"no").is_err() && read(&stock[..stock.len() - 1]).unwrap_err().contains("cut off"));
        let other = Resource { header_version: 12, type_version: 1, blocks: Vec::new() }.to_bytes();
        assert!(replace(&other, Put::Silence).is_err());
    }
}
