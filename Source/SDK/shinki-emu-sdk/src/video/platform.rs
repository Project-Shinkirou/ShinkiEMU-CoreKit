use super::{
    AudioOutputFormat, DecodedMediaPacket, MediaPlaybackConfig, Stream, VideoColorMetadata,
    VideoFramePacket, VideoLimits, audio_stream::AudioStream, closed, source_error,
};
use crate::CoreError;
use roukaku_byte_source::OwnedByteBuffer;
use roukaku_platform::{
    DecodeKind, DecodeOutput, DecodeSessionHandle, DecodeStreamAction, PlatformDecodeRequest,
    PlatformHostClient,
};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) struct PlatformStream {
    path: PathBuf,
    codec: &'static str,
    host: Option<PlatformHostClient>,
    limits: VideoLimits,
    output_audio: Option<AudioOutputFormat>,
    video: Video,
    audio: Option<PlatformAudio>,
    next_video: Option<DecodedMediaPacket>,
    next_audio: Option<DecodedMediaPacket>,
    video_end: bool,
    generation: u64,
}

pub(super) fn try_open(
    host: Option<PlatformHostClient>,
    codec: &'static str,
    path: &Path,
    limits: VideoLimits,
    output_audio: Option<AudioOutputFormat>,
    stop: &AtomicBool,
) -> Result<Option<PlatformStream>, CoreError> {
    if host.is_none() && !cfg!(windows) {
        return Ok(None);
    }
    if stop.load(Ordering::Acquire) {
        return Err(closed());
    }
    if fs::metadata(path).map_err(source_error)?.len() > limits.max_encoded_bytes as u64 {
        return Err(failure("platform input exceeds its byte budget"));
    }
    let bytes: OwnedByteBuffer = fs::read(path).map_err(source_error)?.into();
    if bytes.len() > limits.max_encoded_bytes {
        return Err(failure("platform input exceeds its byte budget"));
    }
    let video = Video::open(host.clone(), codec, bytes.clone());
    let Some(video) = video else { return Ok(None) };
    let audio = match output_audio {
        Some(format) => {
            match PlatformAudio::open(path, codec, &bytes, format, limits.max_audio_packet_bytes) {
                Ok(audio) => audio,
                Err(error) => {
                    tracing::debug!(
                        event = "shinki.emu.video.platform_audio_unavailable",
                        code = error.code()
                    );
                    return Ok(None);
                }
            }
        }
        None => None,
    };
    let mut stream = PlatformStream {
        path: path.to_owned(),
        codec,
        host,
        limits,
        output_audio,
        video,
        audio,
        next_video: None,
        next_audio: None,
        video_end: false,
        generation: 1,
    };
    match stream.pull_video(stop) {
        Ok(Some(frame)) => {
            stream.next_video = Some(frame);
            tracing::debug!(event = "shinki.emu.video.backend", backend = "platform");
            Ok(Some(stream))
        }
        Ok(None) => Ok(None),
        Err(error) if stop.load(Ordering::Acquire) => Err(error),
        Err(error) => {
            tracing::debug!(
                event = "shinki.emu.video.platform_unavailable",
                code = error.code()
            );
            Ok(None)
        }
    }
}

impl PlatformStream {
    fn pull_video(&mut self, stop: &AtomicBool) -> Result<Option<DecodedMediaPacket>, CoreError> {
        if stop.load(Ordering::Acquire) {
            return Err(closed());
        }
        match self.video.next()? {
            DecodeOutput::VideoFrame {
                sequence,
                pts_us,
                duration_us,
                width,
                height,
                bgra8,
            } => {
                let bytes = (width as usize)
                    .checked_mul(height as usize)
                    .and_then(|pixels| pixels.checked_mul(4));
                if bytes != Some(bgra8.len()) || bgra8.len() > self.limits.max_video_frame_bytes {
                    return Err(failure("invalid platform video frame size"));
                }
                Ok(Some(DecodedMediaPacket::Video {
                    packet: VideoFramePacket {
                        generation: self.generation,
                        sequence,
                        resource_id: "movie.video".into(),
                        pts_us,
                        duration_us,
                        width,
                        height,
                        color: VideoColorMetadata::default(),
                    },
                    bgra8,
                }))
            }
            DecodeOutput::VideoStreamEnd { .. } => {
                self.video_end = true;
                Ok(None)
            }
            _ => Err(failure("unexpected platform video decoder result")),
        }
    }
}

impl Stream for PlatformStream {
    fn config(&self) -> MediaPlaybackConfig {
        MediaPlaybackConfig {
            has_audio: self.audio.is_some(),
            has_video: true,
            duration_us: self.video.duration_us().unwrap_or(i64::MAX as u64),
            ..Default::default()
        }
    }

    fn next(&mut self, stop: &AtomicBool) -> Result<Option<DecodedMediaPacket>, CoreError> {
        if self.next_video.is_none() && !self.video_end {
            self.next_video = self.pull_video(stop)?;
        }
        if self.next_audio.is_none()
            && let Some(audio) = &mut self.audio
        {
            self.next_audio = audio.next(self.generation, stop)?;
        }
        let video = match (&self.next_video, &self.next_audio) {
            (
                Some(DecodedMediaPacket::Video { packet: video, .. }),
                Some(DecodedMediaPacket::Audio { packet: audio, .. }),
            ) => video.pts_us <= audio.pts_us,
            _ => self.next_video.is_some(),
        };
        let mut packet = if video {
            self.next_video.take()
        } else {
            self.next_audio.take()
        };
        if let Some(DecodedMediaPacket::Video { packet, .. }) = &mut packet {
            packet.generation = self.generation;
        }
        Ok(packet)
    }

    fn seek(&mut self, position: u64, stop: &AtomicBool) -> Result<u64, CoreError> {
        let generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| failure("movie generation overflow"))?;
        let mut next = try_open(
            self.host.clone(),
            self.codec,
            &self.path,
            self.limits,
            self.output_audio,
            stop,
        )?
        .ok_or_else(|| failure("platform decoder could not reopen the stream"))?;
        next.generation = generation;
        if position != 0 {
            while let Some(packet) = next.next(stop)? {
                if let DecodedMediaPacket::Video { packet: frame, .. } = &packet
                    && frame.pts_us.saturating_add(frame.duration_us) > position
                {
                    next.next_video = Some(packet);
                    break;
                }
            }
        }
        *self = next;
        Ok(generation)
    }
}

enum PlatformAudio {
    Rust(AudioStream),
    #[cfg(windows)]
    Windows(WindowsAudio),
}

impl PlatformAudio {
    fn open(
        path: &Path,
        codec: &str,
        _bytes: &OwnedByteBuffer,
        format: AudioOutputFormat,
        budget: usize,
    ) -> Result<Option<Self>, CoreError> {
        if !matches!(format.channels, 1 | 2) || !(8_000..=192_000).contains(&format.sample_rate) {
            return Err(failure("invalid requested audio format"));
        }
        #[cfg(windows)]
        if let Ok(mut decoder) =
            roukaku_media::open_windows_audio_stream(_bytes.as_slice(), u64::MAX)
            && let Ok(Some(chunk)) = decoder.next_chunk()
            && chunk.sample_rate == format.sample_rate
            && chunk.channels == format.channels
            && budget >= usize::from(chunk.channels) * size_of::<i16>()
        {
            return Ok(Some(Self::Windows(WindowsAudio {
                decoder,
                chunk: Some(chunk),
                offset: 0,
                sequence: 0,
                format,
                budget,
            })));
        }

        AudioStream::open(
            Box::new(fs::File::open(path).map_err(source_error)?),
            Some(codec),
            0,
            format,
            budget,
        )
        .map(|audio| audio.map(Self::Rust))
    }

    fn next(
        &mut self,
        generation: u64,
        stop: &AtomicBool,
    ) -> Result<Option<DecodedMediaPacket>, CoreError> {
        match self {
            Self::Rust(audio) => audio.next(generation, stop),
            #[cfg(windows)]
            Self::Windows(audio) => audio.next(generation, stop),
        }
    }
}

#[cfg(windows)]
struct WindowsAudio {
    decoder: roukaku_media::WindowsAudioStreamDecoder,
    chunk: Option<roukaku_media::WindowsDecodedAudioChunk>,
    offset: usize,
    sequence: u64,
    format: AudioOutputFormat,
    budget: usize,
}

#[cfg(windows)]
impl WindowsAudio {
    fn next(
        &mut self,
        generation: u64,
        stop: &AtomicBool,
    ) -> Result<Option<DecodedMediaPacket>, CoreError> {
        let channels = usize::from(self.format.channels);
        loop {
            if stop.load(Ordering::Acquire) {
                return Err(closed());
            }
            if self.chunk.is_none() {
                self.chunk = self.decoder.next_chunk().map_err(super::decode_error)?;
                self.offset = 0;
            }
            let Some(chunk) = &self.chunk else {
                return Ok(None);
            };
            if chunk.sample_rate != self.format.sample_rate
                || chunk.channels != self.format.channels
                || chunk.samples.len() % channels != 0
            {
                return Err(failure("invalid or changed platform audio format"));
            }
            if self.offset == chunk.samples.len() {
                self.chunk = None;
                continue;
            }
            let frames = ((chunk.samples.len() - self.offset) / channels)
                .min(self.budget / (channels * size_of::<i16>()));
            let start = self.offset / channels;
            let time = |frame: usize| {
                let rate = u128::from(self.format.sample_rate);
                ((frame as u128 * 1_000_000 + rate / 2) / rate) as u64
            };
            let pts_us = chunk.pts_us.saturating_add(time(start));
            let samples = chunk.samples[self.offset..self.offset + frames * channels].to_vec();
            self.offset += samples.len();
            self.sequence += 1;
            return Ok(Some(DecodedMediaPacket::Audio {
                packet: super::AudioFramePacket {
                    generation,
                    sequence: self.sequence,
                    resource_id: "movie.audio".into(),
                    pts_us,
                    duration_us: time(start + frames) - time(start),
                    sample_rate: self.format.sample_rate,
                    channels: self.format.channels,
                    frame_count: frames as u32,
                },
                samples,
            }));
        }
    }
}

enum Video {
    Host {
        client: PlatformHostClient,
        session: DecodeSessionHandle,
        sequence: u64,
        codec: &'static str,
        duration_estimate_us: Option<u64>,
    },
    #[cfg(windows)]
    Windows(roukaku_media::WindowsVideoStreamDecoder),
}

impl Video {
    fn open(
        host: Option<PlatformHostClient>,
        codec: &'static str,
        bytes: OwnedByteBuffer,
    ) -> Option<Self> {
        if let Some(client) = host
            && let Ok(session) = pollster::block_on(client.open_decode(DecodeKind::Video))
        {
            let start = request(codec, 1, DecodeStreamAction::Start, bytes.clone());
            if let Ok(DecodeOutput::VideoStreamStart {
                duration_estimate_us,
                ..
            }) = pollster::block_on(client.decode(session, start))
            {
                return Some(Self::Host {
                    client,
                    session,
                    sequence: 2,
                    codec,
                    duration_estimate_us,
                });
            }
            let _ = pollster::block_on(client.close_decode(session));
        }
        #[cfg(windows)]
        {
            // The Windows standalone decoder applies a separate single-frame
            // bound. This path deliberately has no cumulative playback quota.
            return roukaku_media::open_windows_video_stream(bytes.as_slice(), u64::MAX, u64::MAX)
                .ok()
                .map(Self::Windows);
        }
        #[cfg(not(windows))]
        None
    }

    fn duration_us(&self) -> Option<u64> {
        let duration = match self {
            Self::Host {
                duration_estimate_us,
                ..
            } => *duration_estimate_us,
            #[cfg(windows)]
            Self::Windows(video) => Some(video.duration_us()),
        };
        duration.filter(|value| *value > 0)
    }

    fn next(&mut self) -> Result<DecodeOutput, CoreError> {
        match self {
            Self::Host {
                client,
                session,
                sequence,
                codec,
                ..
            } => {
                let input = request(
                    codec,
                    *sequence,
                    DecodeStreamAction::Next,
                    Vec::new().into(),
                );
                *sequence = sequence
                    .checked_add(1)
                    .ok_or_else(|| failure("platform decode sequence overflow"))?;
                pollster::block_on(client.decode(*session, input))
                    .map_err(|error| failure(error.to_string()))
            }
            #[cfg(windows)]
            Self::Windows(video) => Ok(match video.next_frame().map_err(super::decode_error)? {
                Some(frame) => DecodeOutput::VideoFrame {
                    sequence: frame.sequence,
                    pts_us: frame.pts_us,
                    duration_us: frame.duration_us,
                    width: frame.width,
                    height: frame.height,
                    bgra8: frame.bgra8,
                },
                None => DecodeOutput::VideoStreamEnd {
                    frame_count: 0,
                    decoded_byte_count: 0,
                },
            }),
        }
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        match self {
            Self::Host {
                client, session, ..
            } => {
                let _ = pollster::block_on(client.close_decode(*session));
            }
            #[cfg(windows)]
            Self::Windows(_) => {}
        }
    }
}

fn request(
    codec: &str,
    sequence: u64,
    stream_action: DecodeStreamAction,
    bytes: OwnedByteBuffer,
) -> PlatformDecodeRequest {
    PlatformDecodeRequest {
        sequence,
        kind: DecodeKind::Video,
        codec: codec.into(),
        description: Vec::new(),
        sample_rate: None,
        channels: None,
        coded_width: None,
        coded_height: None,
        keyframe: false,
        stream_action,
        bytes,
    }
}

fn failure(message: impl Into<String>) -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_PLATFORM", message)
}
