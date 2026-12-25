//! Protocol buffers and Steam's packets, as much of both as signing in and
//! asking the game's servers takes.
//!
//! ```text
//! packet = kind (u32, highest bit set) + length of the header (u32) + header + body
//! ```
//!
//! Header and body are protocol buffers. What the game's own servers are sent
//! is such a packet inside the body of another one. Several packets can come
//! together, and compressed (`MULTI`).

use flate2::read::GzDecoder;
use std::io::Read as _;

/// Set in the kind of every packet whose header is a protocol buffer.
const PROTO: u32 = 0x8000_0000;
/// Several packets in one.
const MULTI: u32 = 1;
/// Steam sends the list of friends and settings after a login; that is far
/// less than this.
const MAX_UNPACKED: u64 = 32 * 1024 * 1024;
const MAX_NESTED: usize = 4;
/// "None" for the number of a job.
const NO_JOB: u64 = u64::MAX;

/// A message that is being written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Message(Vec<u8>);

impl Message {
    fn varint(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
    }

    fn key(&mut self, field: u32, kind: u32) {
        self.varint(u64::from(field << 3 | kind));
    }

    pub fn number(mut self, field: u32, value: u64) -> Message {
        self.key(field, 0);
        self.varint(value);
        self
    }

    /// Eight bytes, whatever the value.
    pub fn fixed(mut self, field: u32, value: u64) -> Message {
        self.key(field, 1);
        self.0.extend(value.to_le_bytes());
        self
    }

    /// Four bytes, whatever the value.
    pub fn word(mut self, field: u32, value: u32) -> Message {
        self.key(field, 5);
        self.0.extend(value.to_le_bytes());
        self
    }

    pub fn bytes(mut self, field: u32, value: &[u8]) -> Message {
        self.key(field, 2);
        self.varint(value.len() as u64);
        self.0.extend(value);
        self
    }

    pub fn text(self, field: u32, value: &str) -> Message {
        self.bytes(field, value.as_bytes())
    }

    pub fn message(self, field: u32, value: Message) -> Message {
        self.bytes(field, &value.0)
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value<'a> {
    /// Also those of a fixed length.
    Number(u64),
    Bytes(&'a [u8]),
}

/// A message that was received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fields<'a>(Vec<(u32, Value<'a>)>);

fn varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *bytes.get(*at)?;
        *at += 1;
        value |= u64::from(byte & 0x7f) << shift;
        if byte < 0x80 {
            return Some(value);
        }
    }
    None
}

impl<'a> Fields<'a> {
    /// `None` when the bytes are no message.
    pub fn read(bytes: &'a [u8]) -> Option<Fields<'a>> {
        let mut fields = Vec::new();
        let mut at = 0;
        while at < bytes.len() {
            let key = varint(bytes, &mut at)?;
            let field = u32::try_from(key >> 3).ok().filter(|f| *f > 0)?;
            let mut take = |length: usize| {
                let piece = bytes.get(at..at.checked_add(length)?)?;
                at += length;
                Some(piece)
            };
            let value = match key & 7 {
                0 => Value::Number(varint(bytes, &mut at)?),
                1 => Value::Number(u64::from_le_bytes(take(8)?.try_into().ok()?)),
                5 => Value::Number(u32::from_le_bytes(take(4)?.try_into().ok()?).into()),
                2 => {
                    let length = usize::try_from(varint(bytes, &mut at)?).ok()?;
                    let piece = bytes.get(at..at.checked_add(length)?)?;
                    at += length;
                    Value::Bytes(piece)
                }
                _ => return None,
            };
            fields.push((field, value));
        }
        Some(Fields(fields))
    }

    fn value(&self, field: u32) -> Option<Value<'a>> {
        // The last one counts.
        self.0.iter().rev().find(|(f, _)| *f == field).map(|(_, v)| *v)
    }

    pub fn number(&self, field: u32) -> Option<u64> {
        match self.value(field)? {
            Value::Number(n) => Some(n),
            Value::Bytes(_) => None,
        }
    }

    pub fn small(&self, field: u32) -> Option<u32> {
        self.number(field).and_then(|n| u32::try_from(n).ok())
    }

    pub fn flag(&self, field: u32) -> bool {
        self.number(field).is_some_and(|n| n != 0)
    }

    pub fn bytes(&self, field: u32) -> Option<&'a [u8]> {
        match self.value(field)? {
            Value::Bytes(b) => Some(b),
            Value::Number(_) => None,
        }
    }

    pub fn text(&self, field: u32) -> Option<String> {
        self.bytes(field).map(|b| String::from_utf8_lossy(b).into_owned()).filter(|t| !t.is_empty())
    }

    /// Every message of a repeated field.
    pub fn all(&self, field: u32) -> impl Iterator<Item = Fields<'a>> + '_ {
        self.0.iter().filter(move |(f, _)| *f == field).filter_map(|(_, v)| match v {
            Value::Bytes(b) => Fields::read(b),
            Value::Number(_) => None,
        })
    }
}

/// The start of a packet (`CMsgProtoBufHeader`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Header {
    pub steam_id: u64,
    pub session: u32,
    /// The game a packet is for.
    pub app: Option<u32>,
    /// An answer names the job that asked.
    pub job_from: Option<u64>,
    pub job_to: Option<u64>,
    /// The name of a function that is called.
    pub call: Option<String>,
    /// What became of it (`EResult`; 1 is good).
    pub result: Option<u32>,
    pub error: Option<String>,
}

impl Header {
    fn encode(&self) -> Vec<u8> {
        let mut out = Message::default();
        if self.steam_id != 0 {
            // A negative number is written with its sign carried on.
            out = out.fixed(1, self.steam_id).number(2, self.session as i32 as i64 as u64);
        }
        if let Some(app) = self.app {
            out = out.number(3, app.into());
        }
        if let Some(job) = self.job_from {
            out = out.fixed(10, job);
        }
        if let Some(job) = self.job_to {
            out = out.fixed(11, job);
        }
        if let Some(call) = &self.call {
            // Steam outside of China has the number 1.
            out = out.text(12, call).number(32, 1);
        }
        out.into_bytes()
    }

    fn decode(bytes: &[u8]) -> Option<Header> {
        let fields = Fields::read(bytes)?;
        let job = |field| fields.number(field).filter(|job| *job != NO_JOB);
        Some(Header {
            steam_id: fields.number(1).unwrap_or(0),
            // A negative number is ten bytes long; only its lower half counts.
            session: fields.number(2).unwrap_or(0) as u32,
            app: fields.small(3),
            job_from: job(10),
            job_to: job(11),
            call: fields.text(12),
            result: fields.small(13),
            error: fields.text(14),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Packet {
    pub kind: u32,
    pub header: Header,
    pub body: Vec<u8>,
}

impl Packet {
    pub fn new(kind: u32, body: Message) -> Packet {
        Packet { kind, header: Header::default(), body: body.into_bytes() }
    }

    pub fn encode(&self) -> Vec<u8> {
        let header = self.header.encode();
        let mut out = Vec::with_capacity(8 + header.len() + self.body.len());
        out.extend((self.kind | PROTO).to_le_bytes());
        out.extend((header.len() as u32).to_le_bytes());
        out.extend(header);
        out.extend(&self.body);
        out
    }

    /// `None` for one that is damaged or of the old kind without protocol
    /// buffers, of which nothing is needed.
    pub fn decode(bytes: &[u8]) -> Option<Packet> {
        let word = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
        let (kind, length) = (word(0)?, usize::try_from(word(4)?).ok()?);
        if kind & PROTO == 0 {
            return None;
        }
        let rest = &bytes[8..];
        let (header, body) = (rest.get(..length)?, rest.get(length..)?);
        Some(Packet { kind: kind & !PROTO, header: Header::decode(header)?, body: body.to_vec() })
    }

    pub fn fields(&self) -> Option<Fields<'_>> {
        Fields::read(&self.body)
    }

    /// The packets in what came over the line at once.
    pub fn unpack(bytes: &[u8]) -> Vec<Packet> {
        let mut out = Vec::new();
        unpack_into(bytes, 0, &mut out);
        out
    }
}

fn unpack_into(bytes: &[u8], depth: usize, out: &mut Vec<Packet>) {
    let Some(packet) = Packet::decode(bytes) else { return };
    if packet.kind != MULTI {
        out.push(packet);
        return;
    }
    let Some(fields) = packet.fields().filter(|_| depth < MAX_NESTED) else { return };
    let body = fields.bytes(2).unwrap_or_default();
    let unzipped = if fields.number(1).unwrap_or(0) > 0 {
        let mut plain = Vec::new();
        if GzDecoder::new(body).take(MAX_UNPACKED).read_to_end(&mut plain).is_err() {
            return;
        }
        plain
    } else {
        body.to_vec()
    };
    let mut rest = unzipped.as_slice();
    while let Some((length, after)) = rest.split_first_chunk::<4>() {
        let Some((one, after)) = after.split_at_checked(u32::from_le_bytes(*length) as usize) else { break };
        unpack_into(one, depth + 1, out);
        rest = after;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    #[test]
    fn a_message_is_written_and_read() {
        let inner = Message::default().text(1, "Haze").number(2, 300);
        let bytes = Message::default().number(1, 0).number(2, u64::MAX).fixed(3, 0x0110_0001_0000_0007).bytes(4, &[0, 255]).message(5, inner.clone()).message(5, inner).number(1, 150).into_bytes();
        // Known from the documentation of protocol buffers: field 1, 150.
        assert!(bytes.ends_with(&[0x08, 0x96, 0x01]));
        let fields = Fields::read(&bytes).unwrap();
        assert_eq!((fields.number(1), fields.number(2), fields.small(2), fields.number(3)), (Some(150), Some(u64::MAX), None, Some(0x0110_0001_0000_0007)));
        assert_eq!((fields.bytes(4), fields.bytes(1), fields.number(9)), (Some(&[0u8, 255][..]), None, None));
        let names: Vec<_> = fields.all(5).map(|f| (f.text(1).unwrap(), f.number(2).unwrap())).collect();
        assert_eq!(names, [("Haze".to_string(), 300), ("Haze".to_string(), 300)]);
        // Four bytes of a fixed length.
        assert_eq!(Fields::read(&[0x2d, 1, 0, 0, 0]).unwrap().number(5), Some(1));
        for damaged in [&bytes[..bytes.len() - 1], &[0x0a, 0x05, 1][..], &[0x0b][..], &[0x00, 1][..], &[0x80; 11][..], &[0x12, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 1][..]] {
            assert_eq!(Fields::read(damaged), None, "{damaged:?}");
        }
    }

    #[test]
    fn a_packet_survives_the_trip() {
        let packet = Packet {
            kind: 5452,
            header: Header { steam_id: 76_561_197_960_265_735, session: 9, app: Some(1_422_450), job_from: Some(4), call: Some("Authentication.PollAuthSessionStatus#1".into()), ..Header::default() },
            body: vec![1, 2, 3],
        };
        let bytes = packet.encode();
        assert_eq!(bytes[..4], [0x4c, 0x15, 0, 0x80]);
        assert_eq!(Packet::decode(&bytes).unwrap(), packet);
        assert_eq!(Packet::unpack(&bytes), std::slice::from_ref(&packet));
        // What Steam writes for "no job" is none.
        let answer = Message::default().fixed(10, NO_JOB).fixed(11, 4).number(13, 1).into_bytes();
        let header = Header::decode(&answer).unwrap();
        assert_eq!((header.job_from, header.job_to, header.result), (None, Some(4), Some(1)));
        for damaged in [&bytes[..7], &bytes[..12], &[0x4c, 0x15, 0, 0, 0, 0, 0, 0][..]] {
            assert_eq!(Packet::decode(damaged), None);
        }
    }

    #[test]
    fn several_packets_come_in_one() {
        let one = Packet::new(751, Message::default().number(1, 1)).encode();
        let two = Packet::new(9600, Message::default().number(2, 0)).encode();
        let mut plain = Vec::new();
        for packet in [&one, &two] {
            plain.extend((packet.len() as u32).to_le_bytes());
            plain.extend(packet);
        }
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gzip.write_all(&plain).unwrap();
        let zipped = Packet::new(MULTI, Message::default().number(1, plain.len() as u64).bytes(2, &gzip.finish().unwrap()));
        let loose = Packet::new(MULTI, Message::default().bytes(2, &plain));
        for multi in [&zipped, &loose] {
            assert_eq!(Packet::unpack(&multi.encode()).iter().map(|p| p.kind).collect::<Vec<_>>(), [751, 9600]);
        }
        // Cut short, the first is still there; one within itself comes to an end.
        let cut = Packet::new(MULTI, Message::default().bytes(2, &plain[..plain.len() - 1]));
        assert_eq!(Packet::unpack(&cut.encode()).len(), 1);
        let mut nested = loose.encode();
        for _ in 0..10 {
            let mut body = (nested.len() as u32).to_le_bytes().to_vec();
            body.extend(&nested);
            nested = Packet::new(MULTI, Message::default().bytes(2, &body)).encode();
        }
        assert!(Packet::unpack(&nested).is_empty());
        assert!(Packet::unpack(b"").is_empty());
    }
}
