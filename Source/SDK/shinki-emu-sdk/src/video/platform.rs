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
    audio: Option<AudioStream>,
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
    let video = Video::open(host.clone(), codec, bytes);
    let Some(video) = video else { return Ok(None) };
    let audio = match output_audio {
        Some(format) => match AudioStream::open(
            Box::new(fs::File::open(path).map_err(source_error)?),
            Some(codec),
            0,
            format,
            limits.max_audio_packet_bytes,
        ) {
            Ok(audio) => audio,
            Err(error) => {
                drop(video);
                tracing::debug!(
                    event = "shinki.emu.video.platform_audio_unavailable",
                    code = error.code()
                );
                return Ok(None);
            }
        },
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
            duration_us: i64::MAX as u64,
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

enum Video {
    Host {
        client: PlatformHostClient,
        session: DecodeSessionHandle,
        sequence: u64,
        codec: &'static str,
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
            if matches!(
                pollster::block_on(client.decode(session, start)),
                Ok(DecodeOutput::VideoStreamStart { .. })
            ) {
                return Some(Self::Host {
                    client,
                    session,
                    sequence: 2,
                    codec,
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

    fn next(&mut self) -> Result<DecodeOutput, CoreError> {
        match self {
            Self::Host {
                client,
                session,
                sequence,
                codec,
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
