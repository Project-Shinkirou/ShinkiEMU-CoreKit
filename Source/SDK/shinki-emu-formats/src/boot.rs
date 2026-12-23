//! Read-only access to file-backed PSP ELF32 data. No relocation or execution.
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn word(d: &[u8]) -> usize {
    u32::from_le_bytes(d[..4].try_into().unwrap()) as usize
}
/// Read a plain BOOT.BIN relative to a resolved USRDIR. Encrypted containers are unsupported.
pub fn read(usrdir: &Path, limit: usize) -> io::Result<Vec<u8>> {
    if !usrdir
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("USRDIR"))
    {
        return Err(invalid());
    }
    let file = File::open(usrdir.parent().ok_or_else(invalid)?.join("SYSDIR/BOOT.BIN"))?;
    if file.metadata()?.len() > limit as u64 {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    file.take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit || !bytes.starts_with(b"\x7fELF") {
        return Err(invalid());
    }
    Ok(bytes)
}
#[derive(Clone, Copy)]
pub struct Segment<'a> {
    pub address: usize,
    pub bytes: &'a [u8],
}
pub struct Image<'a> {
    segments: Vec<Segment<'a>>,
}
impl<'a> Image<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        let h = data.get(..52)?;
        if !h.starts_with(b"\x7fELF\x01\x01") || h[42..44] != [32, 0] {
            return None;
        }
        let table = word(&h[28..]);
        let count = u16::from_le_bytes([h[44], h[45]]) as usize;
        let mut segments = vec![];
        for row in data
            .get(table..table.checked_add(count * 32)?)?
            .as_chunks::<32>()
            .0
        {
            if word(row) != 1 {
                continue;
            }
            let at = word(&row[4..]);
            let size = word(&row[16..]);
            if size == 0 {
                continue;
            }
            let bytes = data.get(at..at.checked_add(size)?)?;
            segments.push(Segment {
                address: word(&row[8..]),
                bytes,
            });
        }
        Some(Self { segments })
    }
    pub fn segments(&self) -> &[Segment<'a>] {
        &self.segments
    }
    /// Read at most limit bytes without crossing a segment or synthesizing BSS.
    pub fn at(&self, address: usize, limit: usize) -> Option<&'a [u8]> {
        self.segments.iter().find_map(|s| {
            let delta = address.checked_sub(s.address)?;
            let rest = s.bytes.get(delta..)?;
            (!rest.is_empty()).then(|| &rest[..limit.min(rest.len())])
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounds() {
        let mut d = [0; 88];
        d[..6].copy_from_slice(b"\x7fELF\x01\x01");
        d[28] = 52;
        d[42] = 32;
        d[44] = 1;
        d[52] = 1;
        d[56] = 84;
        d[60] = 100;
        d[68] = 4;
        d[72] = 8;
        d[84..].copy_from_slice(b"abc\0");
        let m = Image::parse(&d).unwrap();
        assert_eq!(m.at(100, 2), Some(&b"ab"[..]));
        assert_eq!(m.at(102, 200), Some(&b"c\0"[..]));
        assert_eq!(m.at(104, 4), None);
        assert_eq!(m.at(99, 4), None);
        assert!(Image::parse(&d[..87]).is_none());
        d[5] = 2;
        assert!(Image::parse(&d).is_none());
    }
}
