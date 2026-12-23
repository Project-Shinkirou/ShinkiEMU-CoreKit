//! Indexed AFS archives. Names are optional, untrusted bytes, never paths.
use std::io::{self, Read, Result, Seek, SeekFrom};
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn word(d: &[u8]) -> usize {
    u32::from_le_bytes(d[..4].try_into().unwrap()) as usize
}
#[derive(Debug)]
pub struct Entry {
    pub name: Vec<u8>,
    pub offset: u64,
    pub size: usize,
}
impl Entry {
    pub fn read(&self, reader: &mut (impl Read + Seek), limit: usize) -> Result<Vec<u8>> {
        if self.size > limit {
            return Err(invalid());
        }
        reader.seek(SeekFrom::Start(self.offset))?;
        let mut bytes = vec![0; self.size];
        reader.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}
pub fn index(reader: &mut (impl Read + Seek)) -> Result<Vec<Entry>> {
    let len = reader.seek(SeekFrom::End(0))?;
    reader.rewind()?;
    let mut h = [0; 8];
    reader.read_exact(&mut h)?;
    if &h[..4] != b"AFS\0" {
        return Err(invalid());
    }
    let n = word(&h[4..]);
    if n > 262144 {
        return Err(invalid());
    }
    let end = (8 + n * 8) as u64;
    if end > len {
        return Err(invalid());
    }

    let mut entries = Vec::with_capacity(n);
    let name = |a: &[u8]| a.split(|&x| x == 0).next().unwrap_or_default().to_vec();
    for _ in 0..n {
        let mut row = [0; 8];
        reader.read_exact(&mut row)?;
        let offset = word(&row) as u64;
        let size = word(&row[4..]);
        if offset + size as u64 > len || (size > 0 && offset < end) {
            return Err(invalid());
        }
        entries.push(Entry {
            name: Vec::new(),
            offset,
            size,
        });
    }
    if n > 0 {
        let first = entries
            .iter()
            .filter(|e| e.size > 0)
            .map(|e| e.offset)
            .min()
            .unwrap_or(len);
        if first >= end + 8 {
            for pos in [end, first - 8] {
                reader.seek(SeekFrom::Start(pos))?;
                reader.read_exact(&mut h)?;
                let table = word(&h) as u64;
                if table == 0 {
                    continue;
                }
                if table < end || table + 48 * n as u64 > len {
                    return Err(invalid());
                }
                reader.seek(SeekFrom::Start(table))?;
                for e in &mut entries {
                    let mut record = [0; 48];
                    reader.read_exact(&mut record)?;
                    e.name = name(&record[..32]);
                }
                break;
            }
        }
    }
    Ok(entries)
}
