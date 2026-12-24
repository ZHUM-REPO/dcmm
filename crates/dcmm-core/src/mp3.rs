//! MP3 (MPEG audio, layer III) as far as DCMM needs it: what a file says
//! about itself, its frames without the tags around them, and silence.

const RATES: [u32; 3] = [44100, 48000, 32000];
/// Thousand bits a second, MPEG-1 and the later, smaller ones.
const BITS: [[u32; 15]; 2] = [
    [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320],
    [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160],
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Frame {
    rate: u32,
    channels: u16,
    /// Samples it holds for each channel.
    samples: u32,
    length: usize,
    /// Where its main part begins, behind the header and the side information.
    main: usize,
}

fn frame(at: &[u8]) -> Option<Frame> {
    let h = at.get(..4)?;
    if h[0] != 0xFF || h[1] & 0xE0 != 0xE0 || h[1] & 0x06 != 0x02 {
        return None;
    }
    // 3: MPEG-1, 2: MPEG-2 with half the rates, 0: "2.5" with a quarter.
    let version = h[1] >> 3 & 3;
    let part = match version {
        3 => 1,
        2 => 2,
        0 => 4,
        _ => return None,
    };
    let rate = RATES.get(usize::from(h[2] >> 2 & 3))? / part;
    let first = version == 3;
    let bits = *BITS[usize::from(!first)].get(usize::from(h[2] >> 4))? * 1000;
    if bits == 0 {
        return None;
    }
    let padding = u32::from(h[2] >> 1 & 1);
    let channels = if h[3] >> 6 == 3 { 1 } else { 2 };
    let samples = if first { 1152 } else { 576 };
    let side = match (first, channels) {
        (true, 2) => 32,
        (true, _) | (false, 2) => 17,
        _ => 9,
    };
    let checked = usize::from(h[1] & 1 == 0) * 2;
    Some(Frame { rate, channels, samples, length: (samples / 8 * bits / rate + padding) as usize, main: 4 + checked + side })
}

/// The bytes of an ID3 tag in front, 0 if there is none.
fn tag_length(b: &[u8]) -> usize {
    match b.get(..10) {
        Some(h) if &h[..3] == b"ID3" && h[6..].iter().all(|v| v & 0x80 == 0) => {
            let size = h[6..].iter().fold(0, |size, v| size << 7 | usize::from(*v));
            10 + size + if h[5] & 0x10 != 0 { 10 } else { 0 }
        }
        _ => 0,
    }
}

/// An MP3 as it goes into a game file: only its frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stream<'a> {
    pub rate: u32,
    pub channels: u16,
    /// Samples of each channel, without those the encoder put around them.
    pub samples: u32,
    pub frames: &'a [u8],
}

/// Reads an MP3. One that is damaged, or changes its rate or its number of
/// channels on the way, is refused.
pub fn read(bytes: &[u8]) -> Result<Stream<'_>, String> {
    let mut start = 0;
    while let skip @ 1.. = tag_length(bytes.get(start..).unwrap_or_default()) {
        start += skip;
    }
    // Some files have a little rubbish or silence before the first frame.
    let follows = |at: usize| {
        let f = frame(bytes.get(at..)?)?;
        let next = at + f.length;
        (next == bytes.len() || frame(bytes.get(next..)?).is_some_and(|n| (n.rate, n.channels) == (f.rate, f.channels))).then_some(f)
    };
    let (start, first) = (start..bytes.len().min(start + 65536)).find_map(|at| Some((at, follows(at)?))).ok_or("this is no MP3")?;

    let (mut at, mut count) = (start, 0u32);
    while let Some(f) = bytes.get(at..).and_then(frame) {
        if (f.rate, f.channels) != (first.rate, first.channels) || at + f.length > bytes.len() {
            break;
        }
        at += f.length;
        count += 1;
    }
    let left = &bytes[at..];
    let tag = [&b"TAG"[..], b"APETAGEX", b"LYRICSBEGIN", b"ID3"].iter().any(|t| left.starts_with(t));
    // A last frame that is cut off is left out, and so is what is not sound.
    let cut = left.len() < 4 || frame(left).is_some_and(|f| f.length > left.len());
    if !tag && !cut && left.iter().any(|b| *b != 0) {
        return Err("the MP3 is damaged, or changes on the way".into());
    }

    // The first frame can hold notes about the file instead of sound.
    let notes = &bytes[start..start + first.length].get(first.main..).unwrap_or_default();
    let mut samples = count * first.samples;
    if notes.starts_with(b"Xing") || notes.starts_with(b"Info") {
        samples -= first.samples;
        let has = notes.get(4..8).map_or(0, |f| f[3]);
        let mut to = 8 + usize::from(has & 1) * 4 + usize::from(has >> 1 & 1) * 4 + usize::from(has >> 2 & 1) * 100 + usize::from(has >> 3 & 1) * 4;
        // The encoder's name, and in its 22nd byte the samples it added.
        if let Some(added) = notes.get(to..to + 24).filter(|n| n[..4].iter().all(u8::is_ascii_alphanumeric)) {
            to = 21;
            let before = u32::from(added[to]) << 4 | u32::from(added[to + 1] >> 4);
            let after = u32::from(added[to + 1] & 15) << 8 | u32::from(added[to + 2]);
            samples = samples.saturating_sub(before + after);
        }
    }
    if samples == 0 {
        return Err("the MP3 holds no sound".into());
    }
    Ok(Stream { rate: first.rate, channels: first.channels, samples, frames: &bytes[start..at] })
}

/// At least `samples` samples of silence at 44100 Hz.
pub fn silence(channels: u16, samples: u32) -> Vec<u8> {
    // 32,000 bits a second; nothing but zeros behind the header is silence.
    let head = [0xFF, 0xFB, 0x10, if channels == 1 { 0xC4 } else { 0x04 }];
    let length = frame(&head).map_or(104, |f| f.length);
    let mut one = vec![0; length];
    one[..4].copy_from_slice(&head);
    one.repeat(samples.div_ceil(1152) as usize + 1)
}

/// Whether these frames are what [`silence`] makes.
pub fn is_silence(frames: &[u8]) -> bool {
    let one = silence(if frames.get(3) == Some(&0xC4) { 1 } else { 2 }, 0);
    !frames.is_empty() && frames.len().is_multiple_of(one.len()) && frames.chunks(one.len()).all(|f| f == one)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames of 128,000 bits a second in stereo, not filled with sound.
    fn frames(n: usize) -> Vec<u8> {
        let mut one = vec![0x11; 417];
        one[..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x64]);
        one.repeat(n)
    }

    #[test]
    fn frames_are_counted_and_tags_left_out() {
        let plain = frames(10);
        let s = read(&plain).unwrap();
        assert_eq!((s.rate, s.channels, s.samples, s.frames.len()), (44100, 2, 11520, 4170));

        // A tag in front with 300 bytes, one behind, and a frame that is cut off.
        let mut tagged = b"ID3\x04\0\0\0\0\x02\x2c".to_vec();
        tagged.extend_from_slice(&[7; 300]);
        tagged.extend_from_slice(&plain);
        tagged.extend_from_slice(b"TAG");
        tagged.extend_from_slice(&[b' '; 125]);
        assert_eq!(read(&tagged).unwrap(), s);
        let cut = [&plain[..], &plain[..200]].concat();
        assert_eq!(read(&cut).unwrap(), s);

        // Notes of the encoder: 100 samples added in front, 200 behind.
        let mut noted = frames(11);
        noted[36..48].copy_from_slice(b"Info\0\0\0\x03\0\0\0\x0a");
        noted[52..61].copy_from_slice(b"LAME3.100");
        noted[73..76].copy_from_slice(&[0x06, 0x40, 0xC8]);
        let s = read(&noted).unwrap();
        assert_eq!((s.samples, s.frames.len()), (11520 - 300, 4587));
    }

    #[test]
    fn what_is_no_plain_mp3_is_refused() {
        assert!(read(b"RIFF\0\0\0\0WAVE").is_err() && read(&[]).is_err() && read(&[0xFF; 5000]).is_err());
        let mut broken = frames(10);
        broken[4 * 417..6 * 417].fill(3);
        assert!(read(&broken).unwrap_err().contains("damaged"));
        // From stereo to mono on the way.
        let mut changes = frames(4);
        changes[2 * 417 + 3] = 0xC4;
        changes[3 * 417 + 3] = 0xC4;
        assert!(read(&changes).is_err());
        // Cut anywhere, it is read or refused, never more.
        let whole = frames(3);
        for end in 0..whole.len() {
            let _ = read(&whole[..end]);
        }
    }

    #[test]
    fn silence_is_an_mp3() {
        for channels in [1, 2] {
            let bytes = silence(channels, 50_000);
            let s = read(&bytes).unwrap();
            assert_eq!((s.rate, s.channels, s.frames.len()), (44100, channels, bytes.len()));
            assert!(s.samples >= 50_000 && s.samples < 53_000, "{}", s.samples);
            assert!(is_silence(&bytes) && !is_silence(&frames(3)) && !is_silence(&[]));
        }
    }
}
