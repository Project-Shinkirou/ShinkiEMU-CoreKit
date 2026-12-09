use std::{
    fs::File,
    io::{self, BufReader, Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Clone, Copy)]
pub(super) enum Track {
    Video,
    Audio,
}

pub(super) struct Packet {
    pub(super) pts_us: Option<u64>,
    pub(super) payload: Vec<u8>,
}

/// Bounded pull reader for MPEG-1 Systems and MPEG-2 program-stream packs.
pub(super) struct ProgramStream {
    input: BufReader<File>,
}

impl ProgramStream {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        Ok(Self {
            input: BufReader::new(File::open(path)?),
        })
    }

    pub(super) fn next(&mut self, track: Track) -> io::Result<Option<Packet>> {
        while let Some(code) = self.start_code()? {
            if code == 0xb9 {
                return Ok(None);
            }
            if code == 0xba {
                let tag = self.byte()?;
                if tag & 0xf0 == 0x20 {
                    self.skip(7)?;
                } else if tag & 0xc0 == 0x40 {
                    let mut header = [0; 9];
                    self.input.read_exact(&mut header)?;
                    self.skip(u64::from(header[8] & 7))?;
                } else {
                    return Err(invalid("invalid MPEG program pack header"));
                }
                continue;
            }
            if code < 0xbb {
                return Err(invalid("invalid MPEG program packet boundary"));
            }
            let mut length = [0; 2];
            self.input.read_exact(&mut length)?;
            let length = u16::from_be_bytes(length);
            let selected = match track {
                Track::Video => code == 0xe0,
                Track::Audio => code == 0xc0,
            };
            if length == 0 {
                return Err(invalid("unbounded PES is unsupported in a program stream"));
            }
            if !selected {
                self.skip(u64::from(length))?;
                continue;
            }
            let mut payload = vec![0; usize::from(length)];
            self.input.read_exact(&mut payload)?;
            let (header, pts_us) = pes_header(&payload)?;
            payload.drain(..header);
            if !payload.is_empty() {
                return Ok(Some(Packet { pts_us, payload }));
            }
        }
        Ok(None)
    }

    fn byte(&mut self) -> io::Result<u8> {
        let mut byte = [0];
        self.input.read_exact(&mut byte)?;
        Ok(byte[0])
    }

    fn skip(&mut self, bytes: u64) -> io::Result<()> {
        self.input.seek_relative(bytes as i64)
    }

    fn start_code(&mut self) -> io::Result<Option<u8>> {
        let mut window = u32::MAX;
        loop {
            let mut byte = [0];
            if self.input.read(&mut byte)? == 0 {
                return Ok(None);
            }
            window = (window << 8) | u32::from(byte[0]);
            if window & 0x00ff_ffff == 1 {
                return self.byte().map(Some);
            }
        }
    }
}

fn pes_header(data: &[u8]) -> io::Result<(usize, Option<u64>)> {
    let invalid = || invalid("invalid MPEG PES header");
    if data.first().is_some_and(|tag| tag & 0xc0 == 0x80) {
        let flags = *data.get(1).ok_or_else(invalid)?;
        let header_len = usize::from(*data.get(2).ok_or_else(invalid)?);
        let header = data.get(3..3 + header_len).ok_or_else(invalid)?;
        let pts = (flags & 0x80 != 0).then(|| pts_us(header)).transpose()?;
        return Ok((3 + header_len, pts));
    }
    let mut cursor = data.iter().take_while(|&&value| value == 0xff).count();
    if data.get(cursor).is_some_and(|tag| tag & 0xc0 == 0x40) {
        cursor += 2;
    }
    let rest = data.get(cursor..).ok_or_else(invalid)?;
    let tag = *rest.first().ok_or_else(invalid)?;
    match tag >> 4 {
        2 if rest.len() >= 5 => Ok((cursor + 5, Some(pts_us(rest)?))),
        3 if rest.len() >= 10 => Ok((cursor + 10, Some(pts_us(rest)?))),
        0 if tag == 0x0f => Ok((cursor + 1, None)),
        _ => Err(invalid()),
    }
}

fn pts_us(data: &[u8]) -> io::Result<u64> {
    let &[a, b, c, d, e] = data
        .first_chunk()
        .ok_or_else(|| invalid("truncated MPEG PTS"))?;
    if a & c & e & 1 == 0 {
        return Err(invalid("invalid MPEG PTS marker"));
    }
    let ticks = (u64::from(a & 14) << 29)
        | (u64::from(b) << 22)
        | (u64::from(c & 254) << 14)
        | (u64::from(d) << 7)
        | u64::from(e >> 1);
    Ok((ticks * 100 + 4) / 9)
}

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

pub(super) struct AudioSource {
    reader: ProgramStream,
    payload: io::Cursor<Vec<u8>>,
}

impl AudioSource {
    pub(super) fn new(reader: ProgramStream, first: Packet) -> Self {
        Self {
            reader,
            payload: io::Cursor::new(first.payload),
        }
    }
}

impl Read for AudioSource {
    fn read(&mut self, target: &mut [u8]) -> io::Result<usize> {
        if target.is_empty() {
            return Ok(0);
        }
        let length = self.payload.read(target)?;
        if length != 0 {
            return Ok(length);
        }
        let Some(packet) = self.reader.next(Track::Audio)? else {
            return Ok(0);
        };
        self.payload = io::Cursor::new(packet.payload);
        self.payload.read(target)
    }
}
impl Seek for AudioSource {
    fn seek(&mut self, _: SeekFrom) -> io::Result<u64> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
}
impl symphonia::core::io::MediaSource for AudioSource {
    fn is_seekable(&self) -> bool {
        false
    }
    fn byte_len(&self) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn reads_mpeg1_and_mpeg2_pes_headers() {
        let at_second = [0x21, 0, 5, 0xbf, 0x21];
        assert_eq!(pes_header(&at_second).unwrap(), (5, Some(1_000_000)));
        let mut header = vec![0x80, 0x80, 5];
        header.extend(at_second);
        assert_eq!(pes_header(&header).unwrap(), (8, Some(1_000_000)));
        assert!(pes_header(&[0x21, 0]).is_err());
    }

    #[test]
    fn skips_unselected_pes_and_returns_the_original_payload() {
        let mut input = tempfile::NamedTempFile::new().unwrap();
        input
            .write_all(&[
                0, 0, 1, 0xba, 0x21, 0, 0, 0, 0, 0, 0, 0, // MPEG-1 pack header
                0, 0, 1, 0xc0, 0, 3, 0x0f, 8, 9, // audio
                0, 0, 1, 0xe0, 0, 4, 0x0f, 1, 2, 3, // video
                0, 0, 1, 0xb9, // program end
            ])
            .unwrap();
        let mut source = ProgramStream::open(input.path()).unwrap();
        assert_eq!(
            source.next(Track::Video).unwrap().unwrap().payload,
            [1, 2, 3]
        );
        assert!(source.next(Track::Video).unwrap().is_none());
    }
}
