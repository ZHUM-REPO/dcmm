//! Compiled Source 2 resource files (`*.vmdl_c` and the like): a small
//! header, a table of blocks (`DATA`, `MDAT`, `RERL`, ...) and the blocks'
//! bytes. DCMM changes one block of a model and writes the file again with
//! every other block copied byte for byte.

/// Blocks start at a multiple of this, as the game's compiler places them.
const BLOCK_ALIGN: usize = 16;
const HEADER_LEN: usize = 16;
const ENTRY_LEN: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resource {
    pub header_version: u16,
    pub type_version: u16,
    pub blocks: Vec<ResourceBlock>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceBlock {
    pub kind: [u8; 4],
    pub data: Vec<u8>,
}

impl ResourceBlock {
    pub fn is(&self, kind: &str) -> bool {
        self.kind == kind.as_bytes()[..4]
    }
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

impl Resource {
    pub fn parse(bytes: &[u8]) -> Result<Resource, String> {
        let header = bytes.get(..HEADER_LEN).ok_or("too short for a resource")?;
        let header_version = u16::from_le_bytes([header[4], header[5]]);
        if header_version != 12 {
            return Err(format!("resource header version {header_version} is not supported"));
        }
        let type_version = u16::from_le_bytes([header[6], header[7]]);
        let table = 8 + u32_at(bytes, 8).ok_or("no block table")? as usize;
        let count = u32_at(bytes, 12).ok_or("no block count")? as usize;
        if count > 4096 {
            return Err(format!("{count} blocks is not a believable number"));
        }
        let mut blocks = Vec::with_capacity(count);
        for i in 0..count {
            let entry = table + i * ENTRY_LEN;
            let kind: [u8; 4] = bytes
                .get(entry..entry + 4)
                .ok_or("the block table runs past the end")?
                .try_into()
                .map_err(|_| "bad block name")?;
            let offset = u32_at(bytes, entry + 4).ok_or("the block table runs past the end")? as usize;
            let size = u32_at(bytes, entry + 8).ok_or("the block table runs past the end")? as usize;
            let start = entry + 4 + offset;
            let data = bytes
                .get(start..start + size)
                .ok_or_else(|| format!("block {} runs past the end of the file", String::from_utf8_lossy(&kind)))?;
            blocks.push(ResourceBlock { kind, data: data.to_vec() });
        }
        Ok(Resource { header_version, type_version, blocks })
    }

    /// The first block of a kind.
    pub fn block(&self, kind: &str) -> Option<&ResourceBlock> {
        self.blocks.iter().find(|b| b.is(kind))
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let table_end = HEADER_LEN + self.blocks.len() * ENTRY_LEN;
        let mut starts = Vec::with_capacity(self.blocks.len());
        let mut at = table_end;
        for block in &self.blocks {
            // The compiler puts the list of other files closer than the rest.
            let align = if block.is("RERL") { 4 } else { BLOCK_ALIGN };
            at = at.div_ceil(align) * align;
            starts.push(at);
            at += block.data.len();
        }
        let mut out = vec![0u8; at];
        out[0..4].copy_from_slice(&(at as u32).to_le_bytes());
        out[4..6].copy_from_slice(&self.header_version.to_le_bytes());
        out[6..8].copy_from_slice(&self.type_version.to_le_bytes());
        // The table follows the header; its offset counts from this field.
        out[8..12].copy_from_slice(&8u32.to_le_bytes());
        out[12..16].copy_from_slice(&(self.blocks.len() as u32).to_le_bytes());
        for (i, (block, start)) in self.blocks.iter().zip(&starts).enumerate() {
            let entry = HEADER_LEN + i * ENTRY_LEN;
            out[entry..entry + 4].copy_from_slice(&block.kind);
            out[entry + 4..entry + 8].copy_from_slice(&((start - (entry + 4)) as u32).to_le_bytes());
            out[entry + 8..entry + 12].copy_from_slice(&(block.data.len() as u32).to_le_bytes());
            out[*start..start + block.data.len()].copy_from_slice(&block.data);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_written_resource_reads_back_with_the_same_blocks() {
        let resource = Resource {
            header_version: 12,
            type_version: 1,
            blocks: vec![
                ResourceBlock { kind: *b"RERL", data: vec![1, 2, 3] },
                ResourceBlock { kind: *b"DATA", data: (0..100u8).collect() },
                ResourceBlock { kind: *b"MDAT", data: Vec::new() },
            ],
        };
        let bytes = resource.to_bytes();
        assert_eq!(Resource::parse(&bytes).unwrap(), resource);
        // Every block starts on a 16-byte boundary, as the compiler places
        // them, but for the list of other files right behind the table.
        let start = |i: usize| 16 + i * 12 + 4 + u32::from_le_bytes(bytes[16 + i * 12 + 4..16 + i * 12 + 8].try_into().unwrap()) as usize;
        assert_eq!((start(0), start(1)), (52, 64));
        assert_eq!(bytes.len() as u32, u32::from_le_bytes(bytes[0..4].try_into().unwrap()));
        assert!(Resource::parse(&bytes[..20]).is_err());
        assert!(Resource::parse(b"short").is_err());
    }
}
