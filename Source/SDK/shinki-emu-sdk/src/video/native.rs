use super::{
    AudioOutputFormat, DecodedMediaPacket, MediaPlaybackConfig, Stream, VideoColorMatrix,
    VideoColorMetadata, VideoColorRange, VideoColorTransfer, VideoFramePacket, VideoLimits,
    audio_stream::AudioStream,
    closed,
    program_stream::{AudioSource, ProgramStream, Track},
    source_error,
};
use crate::CoreError;
use plmpeg::{DecodeStatus, Decoder};
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) struct NativeStream {
    path: PathBuf,
    limits: VideoLimits,
    output_audio: Option<AudioOutputFormat>,
    video: Video,
    audio: Option<AudioStream>,
    pending_video: Option<DecodedMediaPacket>,
    pending_audio: Option<DecodedMediaPacket>,
    generation: u64,
}

impl NativeStream {
    pub(super) fn open(
        path: &Path,
        limits: VideoLimits,
        output_audio: Option<AudioOutputFormat>,
        stop: &AtomicBool,
    ) -> Result<Self, CoreError> {
        let mut source = ProgramStream::open(path).map_err(source_error)?;
        let first = source
            .next(Track::Video)
            .map_err(source_error)?
            .ok_or_else(|| unsupported("program stream has no MPEG-1 video track"))?;
        let start_video = first.pts_us.unwrap_or(0);
        let mut decoder = Decoder::new();
        decoder.push(&first.payload).map_err(decode_error)?;
        let audio_source = if output_audio.is_some() {
            let mut source = ProgramStream::open(path).map_err(source_error)?;
            source
                .next(Track::Audio)
                .map_err(source_error)?
                .map(|first| (source, first))
        } else {
            None
        };
        let start_audio = audio_source.as_ref().and_then(|(_, packet)| packet.pts_us);
        let origin = start_audio.map_or(start_video, |audio| start_video.min(audio));
        let audio = match (audio_source, output_audio) {
            (Some((source, first)), Some(format)) => {
                let offset = first.pts_us.unwrap_or(origin).saturating_sub(origin);
                AudioStream::open(
                    Box::new(AudioSource::new(source, first)),
                    Some("mp2"),
                    offset,
                    format,
                    limits.max_audio_packet_bytes,
                )?
            }
            _ => None,
        };
        let mut video = Video {
            source,
            decoder,
            sequence: 0,
            start: start_video.saturating_sub(origin),
            max_frame_bytes: limits.max_video_frame_bytes,
            source_end: false,
            ended: false,
        };
        let pending_video = video
            .next(1, stop)?
            .ok_or_else(|| unsupported("program stream has no decodable MPEG-1 frame"))?;
        tracing::debug!(event = "shinki.emu.video.backend", backend = "mpeg1-rust");
        Ok(Self {
            path: path.to_owned(),
            limits,
            output_audio,
            video,
            audio,
            pending_video: Some(pending_video),
            pending_audio: None,
            generation: 1,
        })
    }
}

impl Stream for NativeStream {
    fn config(&self) -> MediaPlaybackConfig {
        MediaPlaybackConfig {
            has_audio: self.audio.is_some(),
            has_video: true,
            duration_us: i64::MAX as u64,
            ..Default::default()
        }
    }

    fn next(&mut self, stop: &AtomicBool) -> Result<Option<DecodedMediaPacket>, CoreError> {
        if self.pending_video.is_none() {
            self.pending_video = self.video.next(self.generation, stop)?;
        }
        if self.pending_audio.is_none()
            && let Some(audio) = &mut self.audio
        {
            self.pending_audio = audio.next(self.generation, stop)?;
        }
        let video = match (&self.pending_video, &self.pending_audio) {
            (
                Some(DecodedMediaPacket::Video { packet: v, .. }),
                Some(DecodedMediaPacket::Audio { packet: a, .. }),
            ) => v.pts_us <= a.pts_us,
            _ => self.pending_video.is_some(),
        };
        let mut result = if video {
            self.pending_video.take()
        } else {
            self.pending_audio.take()
        };
        if let Some(DecodedMediaPacket::Video { packet, .. }) = &mut result {
            packet.generation = self.generation;
        }
        Ok(result)
    }

    fn seek(&mut self, position: u64, stop: &AtomicBool) -> Result<u64, CoreError> {
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| unsupported("movie generation overflow"))?;
        let mut decoder = Self::open(&self.path, self.limits, self.output_audio, stop)?;
        decoder.generation = generation;
        if position != 0 {
            while let Some(packet) = decoder.next(stop)? {
                match &packet {
                    DecodedMediaPacket::Video { packet: frame, .. }
                        if frame.pts_us.saturating_add(frame.duration_us) > position =>
                    {
                        decoder.pending_video = Some(packet);
                        break;
                    }
                    _ => {}
                }
            }
        }
        *self = decoder;
        Ok(generation)
    }
}

struct Video {
    source: ProgramStream,
    decoder: Decoder,
    sequence: u64,
    start: u64,
    max_frame_bytes: usize,
    source_end: bool,
    ended: bool,
}

impl Video {
    fn next(
        &mut self,
        generation: u64,
        stop: &AtomicBool,
    ) -> Result<Option<DecodedMediaPacket>, CoreError> {
        if self.ended {
            return Ok(None);
        }
        loop {
            if stop.load(Ordering::Acquire) {
                return Err(closed());
            }
            match self.decoder.decode().map_err(decode_error)? {
                DecodeStatus::FrameReady => {
                    let frame = self
                        .decoder
                        .frame()
                        .ok_or_else(|| unsupported("missing decoded MPEG-1 frame"))?;
                    let size = frame
                        .width
                        .checked_mul(frame.height)
                        .and_then(|n| n.checked_mul(4))
                        .filter(|&n| n > 0 && n <= self.max_frame_bytes)
                        .ok_or_else(|| unsupported("MPEG-1 frame exceeds its byte budget"))?;
                    let sequence = self
                        .decoder
                        .sequence()
                        .ok_or_else(|| unsupported("missing MPEG-1 sequence"))?;
                    let time = |frame: u64| {
                        let rate = sequence.frame_rate;
                        let num = u128::from(rate.numerator);
                        ((u128::from(frame) * u128::from(rate.denominator) * 1_000_000 + num / 2)
                            / num) as u64
                    };
                    let pts = time(self.sequence);
                    self.sequence += 1;
                    let mut pixels = Vec::with_capacity(size);
                    for y in 0..frame.height {
                        let luma = y * frame.y.width;
                        let cr = (y / 2) * frame.cr.width;
                        let cb = (y / 2) * frame.cb.width;
                        for x in 0..frame.width {
                            let y = 298 * (i32::from(frame.y.data[luma + x]) - 16);
                            let cr = i32::from(frame.cr.data[cr + x / 2]) - 128;
                            let cb = i32::from(frame.cb.data[cb + x / 2]) - 128;
                            let rgb = [y + 516 * cb, y - 100 * cb - 208 * cr, y + 409 * cr];
                            pixels
                                .extend(rgb.map(|value| ((value + 128) >> 8).clamp(0, 255) as u8));
                            pixels.push(255);
                        }
                    }
                    return Ok(Some(DecodedMediaPacket::Video {
                        packet: VideoFramePacket {
                            generation,
                            sequence: self.sequence,
                            resource_id: "movie.video".into(),
                            pts_us: self.start + pts,
                            duration_us: time(self.sequence) - pts,
                            width: frame.width as u32,
                            height: frame.height as u32,
                            color: VideoColorMetadata {
                                matrix: VideoColorMatrix::Bt601,
                                range: VideoColorRange::Limited,
                                transfer: VideoColorTransfer::Sdr,
                            },
                        },
                        bgra8: pixels.into(),
                    }));
                }
                DecodeStatus::NeedMoreData => {
                    if self.source_end {
                        return Err(unsupported("truncated MPEG-1 picture"));
                    }
                    if let Some(packet) = self.source.next(Track::Video).map_err(source_error)? {
                        if self.decoder.buffered_bytes() + packet.payload.len()
                            > self.max_frame_bytes
                        {
                            return Err(unsupported(
                                "MPEG-1 picture exceeds its compressed buffer budget",
                            ));
                        }
                        self.decoder.push(&packet.payload).map_err(decode_error)?;
                    } else {
                        self.source_end = true;
                        self.decoder.finish();
                    }
                }
                DecodeStatus::EndOfStream => {
                    self.ended = true;
                    return Ok(None);
                }
            }
        }
    }
}

fn unsupported(message: &'static str) -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_UNSUPPORTED", message)
}

fn decode_error(cause: plmpeg::DecodeError) -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_MPEG1", format!("{cause:?}"))
}
