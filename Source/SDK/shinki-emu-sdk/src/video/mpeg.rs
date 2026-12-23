use super::{
    AudioOutputFormat, DecodeCompletion, DecodedMediaPacket, Stream, VideoLimits, closed, native,
    read_batch, source_error, validate_batch,
};
use crate::CoreError;
use std::{path::Path, sync::atomic::AtomicBool};

/// Single-owner, synchronous MPEG-PS reader for MPEG-1 video and optional MP2.
/// Uses the same Rust decoder and bounded batch reader as VideoDecoderWorker.
/// No thread, callbacks, wall clock or WebCodecs. Call on a worker, since opening
/// and pulling may block on I/O. Keep the input immutable until close or drop.
///
/// Packet PTS are microseconds relative to the earliest initial track timestamp.
/// The caller clocks presentation, normally from played PCM. Pause by freezing
/// that clock and suspending pulls and output. On skip, drop this reader and
/// discard any queued output in the caller before returning to the script.
pub struct MpegProgramStreamDecoder {
    stream: Option<native::NativeStream>,
    carried: Option<DecodedMediaPacket>,
    stop: AtomicBool,
    pending: Option<DecodeCompletion>,
}

impl MpegProgramStreamDecoder {
    /// Check the pack header and encoded size, then prime the first frame.
    /// VideoLimits bounds input, decoded frame and audio packet sizes.
    /// Poll Opened once. Duration zero means unknown, use packet ends and EOF.
    pub fn open(
        path: &Path,
        limits: VideoLimits,
        audio: AudioOutputFormat,
    ) -> Result<Self, CoreError> {
        use std::io::Read;
        let mut file = std::fs::File::open(path).map_err(source_error)?;
        let size = file.metadata().map_err(source_error)?.len();
        let mut prefix = [0; 4];
        if size < 4 || size > limits.max_encoded_bytes as u64 {
            return Err(CoreError::invalid(
                "SHINKI_EMU_VIDEO_LIMIT",
                "invalid program stream size",
            ));
        }
        file.read_exact(&mut prefix).map_err(source_error)?;
        if prefix != [0, 0, 1, 0xba] {
            return Err(CoreError::invalid(
                "SHINKI_EMU_VIDEO_UNSUPPORTED",
                "expected MPEG program stream",
            ));
        }
        let stop = AtomicBool::new(false);
        let stream = native::NativeStream::open(path, limits, Some(audio), &stop)?;
        let mut info = stream.config();
        // The native MPEG stream has no declared end. Track the last packet end.
        info.duration_us = 0;
        Ok(Self {
            stream: Some(stream),
            carried: None,
            stop,
            pending: Some(DecodeCompletion::Opened(info)),
        })
    }
    /// Take the one pending completion. An empty slot returns Ok(None).
    pub fn poll(&mut self) -> Result<Option<DecodeCompletion>, CoreError> {
        Ok(self.pending.take())
    }

    /// Pull 1..=16 packets with a payload budget of 1 byte to 256 MiB.
    /// One additional packet may be carried across batches. Invalid budgets
    /// or an unpolled completion reject the request without advancing. A decode
    /// error (including a single packet over budget) or EOF ends the stream.
    pub fn request_next(&mut self, packets: usize, bytes: usize) -> Result<(), CoreError> {
        validate_batch(packets, bytes)?;
        if self.pending.is_some() {
            return Err(CoreError::invalid(
                "SHINKI_EMU_VIDEO_BATCH",
                "poll the previous completion first",
            ));
        }
        let mut stream = self.stream.take().ok_or_else(closed)?;
        let batch = read_batch(&mut stream, &mut self.carried, packets, bytes, &self.stop)?;
        if !matches!(batch, DecodeCompletion::Packets { eof: true, .. }) {
            self.stream = Some(stream);
        }
        self.pending = Some(batch);
        Ok(())
    }

    /// Consume the reader and discard all outstanding packets, even before poll.
    pub fn close(self) -> Result<(), CoreError> {
        Ok(())
    }
}
