use super::{
    AudioOutputFormat, DecodedMediaPacket, FfmpegPlaybackDecoder, FfmpegStreamLimits, FileStream,
    MediaPlaybackConfig, Stream, VideoLimits, audio_stream::AudioStream, closed, decode_error,
    source_error,
};
use crate::CoreError;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

impl Stream for FfmpegPlaybackDecoder {
    fn config(&self) -> MediaPlaybackConfig {
        self.playback_config()
    }
    fn next(&mut self, _: &AtomicBool) -> Result<Option<DecodedMediaPacket>, CoreError> {
        self.read_next().map_err(decode_error)
    }
    fn seek(&mut self, position: u64, _: &AtomicBool) -> Result<u64, CoreError> {
        self.seek(position).map_err(decode_error)
    }
    fn close(&mut self) -> Result<(), CoreError> {
        self.cancel().map_err(decode_error)
    }
}

pub(super) struct FfmpegDecoder {
    path: PathBuf,
    video: FfmpegPlaybackDecoder,
    audio: Option<AudioStream>,
    output_audio: Option<AudioOutputFormat>,
    limits: VideoLimits,
    pending_video: Option<DecodedMediaPacket>,
    pending_audio: Option<DecodedMediaPacket>,
    generation: u64,
}

impl FfmpegDecoder {
    pub(super) fn open_video(
        file: tempfile::NamedTempFile,
        ffmpeg_limits: FfmpegStreamLimits,
        output_audio: Option<AudioOutputFormat>,
        limits: VideoLimits,
        stop: &AtomicBool,
    ) -> Result<FileStream, CoreError> {
        let path = file.path().to_owned();
        let audio = Self::open_audio(&path, output_audio, limits)?;
        if stop.load(Ordering::Acquire) {
            return Err(closed());
        }
        let video = FfmpegPlaybackDecoder::open_owned_file(file, ffmpeg_limits, None)
            .map_err(decode_error)?;
        Ok(FileStream {
            decoder: Box::new(Self {
                path,
                video,
                audio,
                output_audio,
                limits,
                pending_video: None,
                pending_audio: None,
                generation: 1,
            }),
            _input: None,
        })
    }

    fn open_audio(
        path: &std::path::Path,
        format: Option<AudioOutputFormat>,
        limits: VideoLimits,
    ) -> Result<Option<AudioStream>, CoreError> {
        format.map_or(Ok(None), |format| {
            AudioStream::open(
                Box::new(std::fs::File::open(path).map_err(source_error)?),
                None,
                0,
                format,
                limits.max_audio_packet_bytes,
            )
        })
    }
}

impl Stream for FfmpegDecoder {
    fn config(&self) -> MediaPlaybackConfig {
        let mut config = self.video.playback_config();
        config.has_audio = self.audio.is_some();
        config
    }

    fn next(&mut self, stop: &AtomicBool) -> Result<Option<DecodedMediaPacket>, CoreError> {
        while self.pending_video.is_none() {
            if stop.load(Ordering::Acquire) {
                return Err(closed());
            }
            match self.video.read_next().map_err(decode_error)? {
                Some(frame @ DecodedMediaPacket::Video { .. }) => self.pending_video = Some(frame),
                Some(DecodedMediaPacket::Audio { .. }) => {}
                None => break,
            }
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
        Ok(if video {
            self.pending_video.take()
        } else {
            self.pending_audio.take()
        })
    }

    fn seek(&mut self, position: u64, stop: &AtomicBool) -> Result<u64, CoreError> {
        let generation = self.video.seek(position).map_err(decode_error)?;
        self.audio = Self::open_audio(&self.path, self.output_audio, self.limits)?;
        self.pending_audio = None;
        self.pending_video = None;
        self.generation = generation;
        if let Some(audio) = &mut self.audio {
            while !stop.load(Ordering::Acquire) {
                let Some(packet) = audio.next(generation, stop)? else {
                    break;
                };
                if let DecodedMediaPacket::Audio { packet: frame, .. } = &packet
                    && frame.pts_us.saturating_add(frame.duration_us) > position
                {
                    self.pending_audio = Some(packet);
                    break;
                }
            }
        }
        Ok(generation)
    }
    fn close(&mut self) -> Result<(), CoreError> {
        self.video.cancel().map_err(decode_error)
    }
}
