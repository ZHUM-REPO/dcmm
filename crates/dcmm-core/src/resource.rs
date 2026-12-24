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

/// The other files a resource needs (its `RERL` block): for each the number
/// the game knows it by, and its name. In the order of the names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Links(pub Vec<(u64, String)>);

impl Links {
    pub fn read(block: &[u8]) -> Result<Links, String> {
        if block.is_empty() {
            return Ok(Links::default());
        }
        let word = |at: usize| u32_at(block, at).map(|v| v as usize).ok_or("the list of other files is cut off");
        let (start, count) = (word(0)?, word(4)?);
        let mut out = Vec::new();
        for i in 0..count {
            // An id of eight bytes, then how far on the name is.
            let at = start + i * 16;
            let id = block.get(at..at + 8).and_then(|b| b.try_into().ok()).map(u64::from_le_bytes).ok_or("the list of other files is cut off")?;
            let from = at + 8 + word(at + 8)?;
            let text = block.get(from..).ok_or("a name lies outside the list of other files")?;
            let end = text.iter().position(|c| *c == 0).ok_or("a name has no end")?;
            out.push((id, String::from_utf8_lossy(&text[..end]).into_owned()));
        }
        Ok(Links(out))
    }

    pub fn write(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&8u32.to_le_bytes());
        out.extend_from_slice(&(self.0.len() as u32).to_le_bytes());
        let mut name_at = 8 + self.0.len() * 16;
        for (i, (id, name)) in self.0.iter().enumerate() {
            out.extend_from_slice(&id.to_le_bytes());
            out.extend_from_slice(&((name_at - (8 + i * 16 + 8)) as u64).to_le_bytes());
            name_at += name.len() + 1;
        }
        for (_, name) in &self.0 {
            out.extend_from_slice(name.as_bytes());
            out.push(0);
        }
        out
    }

    /// Adds a file that `other` lists and this does not.
    pub fn add_from(&mut self, other: &Links, name: &str) {
        let is = |have: &str| have.eq_ignore_ascii_case(name);
        if self.0.iter().any(|(_, n)| is(n)) {
            return;
        }
        if let Some(link) = other.0.iter().find(|(_, n)| is(n)) {
            let at = self.0.partition_point(|(_, n)| *n < link.1);
            self.0.insert(at, link.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_other_files_is_read_and_written() {
        let links = Links(vec![(7, "a.vtex".into()), (u64::MAX, "materials/b.vmat".into())]);
        let block = links.write();
        // Where the entries start, how many there are, and the first name
        // behind them.
        assert_eq!((&block[..8], &block[16..24], block.len()), (&[8, 0, 0, 0, 2, 0, 0, 0][..], &[24, 0, 0, 0, 0, 0, 0, 0][..], 8 + 32 + 7 + 17));
        assert_eq!(Links::read(&block).unwrap(), links);
        let mut more = links.clone();
        let other = Links(vec![(9, "Animals/c.vmat".into()), (1, "materials/a.vmat".into())]);
        more.add_from(&other, "materials/A.vmat");
        more.add_from(&other, "materials/a.vmat");
        more.add_from(&other, "materials/none.vmat");
        assert_eq!(more.0.iter().map(|l| l.1.as_str()).collect::<Vec<_>>(), ["a.vtex", "materials/a.vmat", "materials/b.vmat"]);
        assert_eq!(Links::read(&[]).unwrap(), Links::default());
        assert!(Links::read(&block[..30]).is_err() && Links::read(&block[..block.len() - 1]).is_err());
    }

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
