//! Unpacks the vertex and index buffers in the game's models. They are
//! compressed with meshoptimizer (<https://github.com/zeux/meshoptimizer>,
//! by Arseny Kapoulkine, MIT licence), whose format this follows, versions 0
//! and 1 of both codecs. Only reading is needed here. Everything is bounds
//! checked: a damaged file gives an error, not a crash.

const GROUP: usize = 16;
/// Vertices in a block at most, and the bytes a block may take.
const BLOCK_VERTICES: usize = 256;
const BLOCK_BYTES: usize = 8192;

fn take<'a>(data: &mut &'a [u8], count: usize) -> Result<&'a [u8], String> {
    if data.len() < count {
        return Err("the vertex data ends too early".into());
    }
    let (head, rest) = data.split_at(count);
    *data = rest;
    Ok(head)
}

/// Sixteen bytes that were stored with `bits` bits each; one that did not
/// fit is all ones there and follows as a whole byte.
fn read_group(data: &mut &[u8], bits: usize, out: &mut [u8]) -> Result<(), String> {
    match bits {
        0 => out.fill(0),
        8 => out.copy_from_slice(take(data, GROUP)?),
        _ => {
            let packed = take(data, GROUP * bits / 8)?;
            let mask = (1u8 << bits) - 1;
            for (i, slot) in out.iter_mut().enumerate() {
                let byte = packed[i * bits / 8];
                let place = (i * bits) % 8;
                // Single bits are counted from the low end, the others from the high one.
                let value = if bits == 1 { byte >> place } else { byte >> (8 - bits - place) } & mask;
                *slot = if value == mask { take(data, 1)?[0] } else { value };
            }
        }
    }
    Ok(())
}

/// One byte of every vertex of a block, before the differences are added up.
fn read_plane(data: &mut &[u8], widths: &[usize; 4], out: &mut [u8]) -> Result<(), String> {
    let groups = out.len() / GROUP;
    let header = take(data, groups.div_ceil(4))?;
    for (i, group) in out.as_chunks_mut::<GROUP>().0.iter_mut().enumerate() {
        read_group(data, widths[usize::from(header[i / 4] >> (i % 4 * 2) & 3)], group)?;
    }
    Ok(())
}

/// Unpacks `count` vertices of `size` bytes each.
pub fn vertices(count: usize, size: usize, packed: &[u8]) -> Result<Vec<u8>, String> {
    if size == 0 || size > 256 || !size.is_multiple_of(4) {
        return Err(format!("{size} bytes is no size for a vertex"));
    }
    let (&header, mut data) = packed.split_first().ok_or("the vertex data is empty")?;
    let version = header & 0x0f;
    if header & 0xf0 != 0xa0 || version > 1 {
        return Err(format!("vertex data of an unknown kind ({header:#04x})"));
    }
    // The first vertex stands at the end, in version 1 with a byte for each
    // four that says how they were packed.
    let controls = if version == 0 { 0 } else { size / 4 };
    let tail = size + controls;
    let padded = tail.max(if version == 0 { 32 } else { 24 });
    if data.len() < padded {
        return Err("the vertex data ends too early".into());
    }
    let mut last = data[data.len() - tail..data.len() - controls].to_vec();
    let channels = &data[data.len() - controls..];
    data = &data[..data.len() - padded];

    let total = count.checked_mul(size).filter(|t| *t <= 512 * 1024 * 1024).ok_or("too many vertices")?;
    let mut out = vec![0u8; total];
    let per_block = ((BLOCK_BYTES / size) & !(GROUP - 1)).min(BLOCK_VERTICES);
    let mut planes = [0u8; BLOCK_VERTICES * 4];
    for block in out.chunks_mut(per_block * size) {
        let n = block.len() / size;
        let aligned = n.div_ceil(GROUP) * GROUP;
        let control = take(&mut data, controls)?;
        for word in 0..size / 4 {
            for byte in 0..4 {
                let plane = &mut planes[byte * BLOCK_VERTICES..][..aligned];
                match control.get(word).map_or(0, |c| c >> (byte * 2) & 3) {
                    3 => plane[..n].copy_from_slice(take(&mut data, n)?),
                    2 => plane.fill(0),
                    1 => read_plane(&mut data, &[1, 2, 4, 8], plane)?,
                    _ => read_plane(&mut data, if version == 0 { &[0, 2, 4, 8] } else { &[0, 1, 2, 4] }, plane)?,
                }
            }
            let at = word * 4;
            let channel = channels.get(word).copied().unwrap_or(0);
            let mut before = [last[at], last[at + 1], last[at + 2], last[at + 3]];
            for i in 0..n {
                let d = [planes[i], planes[BLOCK_VERTICES + i], planes[2 * BLOCK_VERTICES + i], planes[3 * BLOCK_VERTICES + i]];
                before = match channel & 3 {
                    // Bytes, then pairs of bytes, as differences with the sign in the lowest bit.
                    0 => std::array::from_fn(|k| before[k].wrapping_add((d[k] >> 1) ^ (d[k] & 1).wrapping_neg())),
                    1 => {
                        let half = |k: usize| {
                            let v = u16::from_le_bytes([d[k], d[k + 1]]);
                            u16::from_le_bytes([before[k], before[k + 1]]).wrapping_add((v >> 1) ^ (v & 1).wrapping_neg()).to_le_bytes()
                        };
                        let (a, b) = (half(0), half(2));
                        [a[0], a[1], b[0], b[1]]
                    }
                    // Whole words, turned and combined with the one before.
                    2 => (u32::from_le_bytes(d).rotate_right(u32::from(channel >> 4)) ^ u32::from_le_bytes(before)).to_le_bytes(),
                    _ => return Err("vertex data of an unknown kind".into()),
                };
                block[i * size + at..][..4].copy_from_slice(&before);
            }
        }
        last.copy_from_slice(&block[(n - 1) * size..]);
    }
    if !data.is_empty() {
        return Err("the vertex data does not end where it should".into());
    }
    Ok(out)
}

/// Unpacks the corners of `count / 3` triangles.
pub fn indices(count: usize, packed: &[u8]) -> Result<Vec<u32>, String> {
    let short = || "the index data ends too early".to_string();
    if !count.is_multiple_of(3) || count > 64 * 1024 * 1024 {
        return Err(format!("{count} is no number of corners for triangles"));
    }
    let triangles = count / 3;
    let header = *packed.first().ok_or_else(short)?;
    let version = header & 0x0f;
    if header & 0xf0 != 0xe0 || version > 1 {
        return Err(format!("index data of an unknown kind ({header:#04x})"));
    }
    let codes = packed.get(1..1 + triangles).ok_or_else(short)?;
    let rest = &packed[1 + triangles..];
    let split = rest.len().checked_sub(16).ok_or_else(short)?;
    let (data, table) = rest.split_at(split);

    let mut at = 0usize;
    // A number of up to 32 bits, seven at a time.
    let number = |at: &mut usize| -> Result<u32, String> {
        let mut value = 0u32;
        for i in 0..5 {
            let byte = *data.get(*at).ok_or_else(short)?;
            *at += 1;
            value |= u32::from(byte & 127).checked_shl(7 * i).unwrap_or(0);
            if byte < 128 {
                break;
            }
        }
        Ok(value)
    };

    // The sixteen edges and corners used last, as rings.
    let (mut edges, mut edge) = ([(0u32, 0u32); 16], 0usize);
    let (mut corners, mut corner) = ([0u32; 16], 0usize);
    let (mut next, mut last) = (0u32, 0u32);
    let mut out = Vec::with_capacity(count);
    let recent = |corners: &[u32; 16], corner: usize, back: usize| corners[corner.wrapping_sub(back) & 15];
    let near = if version == 0 { 15 } else { 13 };

    for &code in codes {
        let (low, high) = (usize::from(code & 15), usize::from(code >> 4));
        let (a, b, c);
        if high < 15 {
            // Shares an edge with a triangle a moment ago.
            (a, b) = edges[edge.wrapping_sub(1 + high) & 15];
            let fresh;
            if low == 0 {
                c = next;
                next = next.wrapping_add(1);
                fresh = true;
            } else if low < near {
                c = recent(&corners, corner, 1 + low);
                fresh = false;
            } else {
                last = match low {
                    13 => last.wrapping_sub(1),
                    14 => last.wrapping_add(1),
                    _ => {
                        let v = number(&mut at)?;
                        last.wrapping_add((v >> 1) ^ (v & 1).wrapping_neg())
                    }
                };
                c = last;
                fresh = true;
            }
            if fresh {
                corners[corner & 15] = c;
                corner = corner.wrapping_add(1);
            }
            edges[edge & 15] = (c, b);
            edges[(edge + 1) & 15] = (a, c);
            edge = (edge + 2) & 15;
        } else {
            let listed = low < 14;
            let (first, two) = if listed {
                (0, table[low])
            } else {
                let two = *data.get(at).ok_or_else(short)?;
                at += 1;
                if two == 0 {
                    next = 0;
                }
                (if low == 14 { 0 } else { 15 }, two)
            };
            let (second, third) = (usize::from(two >> 4), usize::from(two & 15));
            // New corners get their numbers first, in this order.
            let mut new = |kind: usize| {
                (kind == 0).then(|| {
                    let n = next;
                    next = next.wrapping_add(1);
                    n
                })
            };
            let (na, nb, nc) = (new(first), new(second), new(third));
            let free = |kind: usize| kind == 15 && !listed;
            let mut pick = |given: Option<u32>, kind: usize| -> Result<u32, String> {
                if let Some(n) = given {
                    return Ok(n);
                }
                if free(kind) {
                    let v = number(&mut at)?;
                    last = last.wrapping_add((v >> 1) ^ (v & 1).wrapping_neg());
                    return Ok(last);
                }
                Ok(recent(&corners, corner, kind))
            };
            a = pick(na, first)?;
            b = pick(nb, second)?;
            c = pick(nc, third)?;
            for (value, kind) in [(a, 0), (b, second), (c, third)] {
                if kind == 0 || free(kind) {
                    corners[corner & 15] = value;
                    corner = corner.wrapping_add(1);
                }
            }
            for pair in [(b, a), (c, b), (a, c)] {
                edges[edge & 15] = pair;
                edge = (edge + 1) & 15;
            }
        }
        out.extend([a, b, c]);
    }
    if at != data.len() {
        return Err("the index data does not end where it should".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The first five samples are those of meshoptimizer's own tests
    // (demo/tests.cpp, MIT licence).

    const INDICES_V0: [u8; 27] = [0xe0, 0xf0, 0x10, 0xfe, 0xff, 0xf0, 0x0c, 0xff, 0x02, 0x02, 0x02, 0x00, 0x76, 0x87, 0x56, 0x67, 0x78, 0xa9, 0x86, 0x65, 0x89, 0x68, 0x98, 0x01, 0x69, 0x00, 0x00];
    const INDICES_V1: [u8; 24] = [0xe1, 0xf0, 0x10, 0xfe, 0x1f, 0x3d, 0x00, 0x0a, 0x00, 0x76, 0x87, 0x56, 0x67, 0x78, 0xa9, 0x86, 0x65, 0x89, 0x68, 0x98, 0x01, 0x69, 0x00, 0x00];
    const THREE_EDGES: [u8; 21] = [0xe1, 0xf0, 0x20, 0x30, 0x40, 0x00, 0x76, 0x87, 0x56, 0x67, 0x78, 0xa9, 0x86, 0x65, 0x89, 0x68, 0x98, 0x01, 0x69, 0x00, 0x00];
    const VERTICES_V0: [u8; 85] = [
        0xa0, 0x01, 0x3f, 0x00, 0x00, 0x00, 0x58, 0x57, 0x58, 0x01, 0x26, 0x00, 0x00, 0x00, 0x01, 0x0c, 0x00, 0x00, 0x00, 0x58, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x3f, 0x00, 0x00, 0x00, 0x17, 0x18, 0x17, 0x01,
        0x26, 0x00, 0x00, 0x00, 0x01, 0x0c, 0x00, 0x00, 0x00, 0x17, 0x01, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
    ];
    const DELTAS_V1: [u8; 59] = [
        0xa1, 0x99, 0x99, 0x01, 0x2a, 0xaa, 0xaa, 0xaa, 0x02, 0x04, 0x44, 0x44, 0x44, 0x43, 0x33, 0x33, 0x33, 0x02, 0x06, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x66, 0x02, 0x08, 0x88, 0x88, 0x88, 0x87, 0x77, 0x77, 0x77, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xf8, 0x00, 0xf8, 0x00, 0xf0, 0x00, 0xf0, 0x00, 0x01, 0x01,
    ];

    fn shorts(bytes: &[u8]) -> Vec<u16> {
        bytes.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect()
    }

    #[test]
    fn triangles_of_both_versions() {
        assert_eq!(indices(12, &INDICES_V0).unwrap(), [0, 1, 2, 2, 1, 3, 4, 6, 5, 7, 8, 9]);
        assert_eq!(indices(15, &INDICES_V1).unwrap(), [0, 1, 2, 2, 1, 3, 0, 1, 2, 2, 1, 5, 2, 1, 4]);
        assert_eq!(indices(12, &THREE_EDGES).unwrap(), [0, 1, 2, 1, 0, 3, 2, 1, 4, 0, 2, 5]);
        assert!(indices(0, &[0xe1; 17]).unwrap().is_empty());
    }

    #[test]
    fn vertices_of_both_versions() {
        // x, y, z, two bytes of a normal, u, v
        let out = vertices(4, 12, &VERTICES_V0).unwrap();
        let expected: Vec<[u16; 6]> = vec![[0, 0, 0, 0, 0, 0], [300, 0, 0, 0, 500, 0], [0, 300, 0, 0, 0, 500], [300, 300, 0, 0, 500, 500]];
        assert_eq!(out.as_chunks::<12>().0.iter().map(|v| shorts(v)).collect::<Vec<_>>(), expected);
        let out = vertices(16, 8, &DELTAS_V1).unwrap();
        assert_eq!(
            shorts(&out),
            [
                248, 248, 240, 240, 249, 250, 243, 244, 250, 252, 246, 248, 251, 254, 249, 252, 252, 256, 252, 256, 253, 258, 255, 260, 254, 260, 258, 264, 255, 262, 261, 268, 256, 264, 264, 272, 257, 262, 267, 268, 258, 260, 270, 264, 259, 258,
                273, 260, 260, 256, 276, 256, 261, 254, 279, 252, 262, 252, 282, 248, 263, 250, 285, 244,
            ]
        );
    }

    #[test]
    fn damaged_data_is_refused() {
        for cut in 0..INDICES_V1.len() {
            assert!(indices(15, &INDICES_V1[..cut]).is_err(), "cut to {cut}");
        }
        for cut in 0..DELTAS_V1.len() {
            assert!(vertices(16, 8, &DELTAS_V1[..cut]).is_err(), "cut to {cut}");
        }
        assert!(indices(12, &INDICES_V1).is_err() && indices(14, &INDICES_V1).is_err());
        assert!(vertices(300, 8, &DELTAS_V1).is_err() && vertices(16, 6, &DELTAS_V1).is_err() && vertices(usize::MAX, 8, &DELTAS_V1).is_err());
        assert!(vertices(1, 4, &[0xb0; 64]).is_err() && indices(3, &[0xf0; 64]).is_err());
        // Whatever a byte is changed to: an answer or an error, never a crash.
        for at in 0..DELTAS_V1.len() {
            for value in [0u8, 0x7f, 0xff] {
                let mut bytes = DELTAS_V1;
                bytes[at] = value;
                let _ = vertices(16, 8, &bytes);
            }
        }
        for at in 0..INDICES_V0.len() {
            for value in [0u8, 0x7f, 0xf3, 0xff] {
                let mut bytes = INDICES_V0;
                bytes[at] = value;
                let _ = indices(12, &bytes);
            }
        }
    }
}
