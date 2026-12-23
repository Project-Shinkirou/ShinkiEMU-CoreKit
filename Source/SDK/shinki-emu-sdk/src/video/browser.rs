//! Opt-in helpers linked into the same Emscripten module as movie.cpp.
use super::{
    AudioFramePacket, DecodeCompletion, DecodedMediaPacket, VideoColorMetadata, VideoFramePacket,
    VideoLimits,
};
use crate::CoreError;
use shinki_emu_abi::{CAPACITY, OK, PENDING};
use std::marker::PhantomData;
use std::rc::Rc;

#[repr(C)]
#[derive(Default, PartialEq)]
struct Packet {
    kind: u32,
    bytes: usize,
    width: u32,
    height: u32,
    pts_us: u64,
    duration_us: u64,
}
const _: () = assert!(size_of::<Packet>() == 32);

unsafe extern "C" {
    fn shinki_movie_open(
        path: *const u8,
        len: usize,
        encoded: usize,
        video: usize,
        audio: usize,
    ) -> u32;
    fn shinki_movie_poll(id: u32, meta: *mut Packet, dst: *mut u8, capacity: usize) -> i32;
    fn shinki_movie_close(id: u32);
}

fn failure() -> CoreError {
    CoreError::invalid("SHINKI_EMU_BROWSER_MOVIE", "movie unavailable or invalid")
}

/// One cooperative, Worker-local MP4 decoder. Drop to cancel, including during open.
pub struct BrowserMovieDecoder {
    id: u32,
    limits: VideoLimits,
    generation: u64,
    sequence: u64,
    _worker: PhantomData<Rc<()>>,
}

impl BrowserMovieDecoder {
    /// Start an asynchronous open on an exact relative Manager file name.
    /// Use the same nonzero generation as the receiving PCM queue.
    pub fn open(path: &str, limits: VideoLimits, generation: u64) -> Result<Self, CoreError> {
        if generation == 0 {
            return Err(failure());
        }
        // The helper synchronously decodes the borrowed name before scheduling work.
        let id = unsafe {
            shinki_movie_open(
                path.as_ptr(),
                path.len(),
                limits.max_encoded_bytes,
                limits.max_video_frame_bytes,
                limits.max_audio_packet_bytes,
            )
        };
        if id == 0 {
            return Err(failure());
        }
        Ok(Self {
            id,
            limits,
            generation,
            sequence: 0,
            _worker: PhantomData,
        })
    }

    /// None means yield. Each ready completion carries one packet or drained EOF.
    /// Poll a bounded number of times per tick while the destination has capacity.
    pub fn poll(&mut self) -> Result<Option<DecodeCompletion>, CoreError> {
        let mut p = Packet::default();
        // Null destination probes the next packet without consuming it.
        let status = unsafe { shinki_movie_poll(self.id, &mut p, std::ptr::null_mut(), 0) };
        match status {
            PENDING => return Ok(None),
            OK if p.kind == 0 => {
                return Ok(Some(DecodeCompletion::Packets {
                    packets: vec![],
                    eof: true,
                }));
            }
            CAPACITY if p.bytes > 0 && p.duration_us > 0 => {}
            _ => return Err(failure()),
        }
        self.sequence += 1;
        let generation = self.generation;
        let sequence = self.sequence;
        let copy = |dst| {
            let mut meta = Packet::default();
            // The caller supplies exactly p.bytes, valid until the synchronous copy returns.
            if unsafe { shinki_movie_poll(self.id, &mut meta, dst, p.bytes) } != OK || meta != p {
                return Err(failure());
            }
            Ok(())
        };
        let packet = match p.kind {
            1 if p.bytes <= self.limits.max_video_frame_bytes
                && (p.width as usize)
                    .checked_mul(p.height as usize)
                    .and_then(|n| n.checked_mul(4))
                    == Some(p.bytes) =>
            {
                let mut pixels = vec![0u8; p.bytes];
                copy(pixels.as_mut_ptr())?;
                DecodedMediaPacket::Video {
                    packet: VideoFramePacket {
                        generation,
                        sequence,
                        resource_id: "movie.video".into(),
                        pts_us: p.pts_us,
                        duration_us: p.duration_us,
                        width: p.width,
                        height: p.height,
                        color: VideoColorMetadata::default(),
                    },
                    bgra8: pixels.into(),
                }
            }
            2 if p.bytes <= self.limits.max_audio_packet_bytes && p.bytes.is_multiple_of(4) => {
                let mut samples = vec![0i16; p.bytes / 2];
                copy(samples.as_mut_ptr().cast())?;
                DecodedMediaPacket::Audio {
                    packet: AudioFramePacket {
                        generation,
                        sequence,
                        resource_id: "movie.audio".into(),
                        pts_us: p.pts_us,
                        duration_us: p.duration_us,
                        sample_rate: 48000,
                        channels: 2,
                        frame_count: (p.bytes / 4) as u32,
                    },
                    samples,
                }
            }
            _ => return Err(failure()),
        };
        Ok(Some(DecodeCompletion::Packets {
            packets: vec![packet],
            eof: false,
        }))
    }
}

impl Drop for BrowserMovieDecoder {
    fn drop(&mut self) {
        unsafe { shinki_movie_close(self.id) }
    }
}
