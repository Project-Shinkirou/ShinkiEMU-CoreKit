//! Thread-owned incremental media decode, independent of Engine/VN sessions.
//! One outstanding operation and a bounded packet batch prevent decoded payload accumulation.
use crate::CoreError;
#[cfg(feature = "video-ffmpeg")]
use roukaku_media::FfmpegPlaybackDecoder;
#[cfg(feature = "video-ffmpeg")]
mod ffmpeg;
#[cfg(feature = "video-ffmpeg")]
use ffmpeg::FfmpegDecoder;
pub use roukaku_media::{
    AudioFramePacket, DecodedMediaPacket, MediaPlaybackConfig, VideoColorMatrix,
    VideoColorMetadata, VideoColorRange, VideoColorTransfer, VideoFramePacket,
};
#[cfg(feature = "video-ffmpeg")]
pub use roukaku_media::{FfmpegAudioOutputFormat, FfmpegStreamLimits};
mod audio_stream;
mod native;
mod pcm;
mod platform;
mod program_stream;
mod theora;
pub use pcm::{PcmMixResult, PcmQueue};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread::JoinHandle;

#[derive(Clone, Copy, Debug)]
pub struct AudioOutputFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

#[derive(Clone, Copy, Debug)]
pub struct VideoLimits {
    pub max_encoded_bytes: usize,
    pub max_audio_packet_bytes: usize,
    pub max_video_frame_bytes: usize,
}

impl Default for VideoLimits {
    fn default() -> Self {
        Self {
            max_encoded_bytes: 256 * 1024 * 1024,
            max_audio_packet_bytes: 32 * 1024,
            max_video_frame_bytes: 64 * 1024 * 1024,
        }
    }
}

trait Stream {
    fn config(&self) -> MediaPlaybackConfig;
    fn next(&mut self, stop: &AtomicBool) -> Result<Option<DecodedMediaPacket>, CoreError>;
    fn seek(&mut self, position: u64, stop: &AtomicBool) -> Result<u64, CoreError>;
    fn close(&mut self) -> Result<(), CoreError> {
        Ok(())
    }
}

struct FileStream {
    decoder: Box<dyn Stream>,
    _input: Option<tempfile::NamedTempFile>,
}

impl FileStream {
    fn preferred(
        file: tempfile::NamedTempFile,
        host: Option<roukaku_platform::PlatformHostClient>,
        limits: VideoLimits,
        audio: Option<AudioOutputFormat>,
        stop: &AtomicBool,
    ) -> Result<Self, CoreError> {
        use std::io::Read;
        let mut prefix = [0; 16];
        let mut input = file.reopen().map_err(source_error)?;
        let size = input.metadata().map_err(source_error)?.len();
        if size == 0 || size > limits.max_encoded_bytes as u64 {
            return Err(CoreError::invalid(
                "SHINKI_EMU_VIDEO_SOURCE",
                "invalid encoded input size",
            ));
        }
        let header_len = size.min(prefix.len() as u64) as usize;
        input
            .read_exact(&mut prefix[..header_len])
            .map_err(source_error)?;
        let is_ps = prefix.starts_with(&[0, 0, 1, 0xba]);
        let is_ogg = prefix.starts_with(b"OggS");
        // MPEG-1 Program Stream support varies by platform. Use the
        // portable demuxer and decoder for this legacy container.
        let codec = if is_ps {
            None
        } else if &prefix[4..8] == b"ftyp" {
            Some("mp4")
        } else if prefix.starts_with(b"RIFF") && &prefix[8..12] == b"AVI " {
            Some("avi")
        } else if prefix.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]) {
            Some("webm")
        } else if prefix.starts_with(&[0x30, 0x26, 0xb2, 0x75]) {
            Some("wmv")
        } else {
            None
        };
        if let Some(codec) = codec
            && let Some(decoder) =
                platform::try_open(host, codec, file.path(), limits, audio, stop)?
        {
            return Ok(Self {
                decoder: Box::new(decoder),
                _input: Some(file),
            });
        }
        if is_ps {
            match native::NativeStream::open(file.path(), limits, audio, stop) {
                Ok(decoder) => {
                    return Ok(Self {
                        decoder: Box::new(decoder),
                        _input: Some(file),
                    });
                }
                #[cfg(feature = "video-ffmpeg")]
                Err(error) if error.code() == "SHINKI_EMU_VIDEO_UNSUPPORTED" => {}
                Err(error) => return Err(error),
            }
        }
        if is_ogg {
            match theora::TheoraStream::open(file.path(), limits, audio, stop) {
                Ok(decoder) => {
                    return Ok(Self {
                        decoder: Box::new(decoder),
                        _input: Some(file),
                    });
                }
                #[cfg(feature = "video-ffmpeg")]
                Err(error) if error.code() == "SHINKI_EMU_VIDEO_UNSUPPORTED" => {}
                Err(error) => return Err(error),
            }
        }
        #[cfg(feature = "video-ffmpeg")]
        {
            let ffmpeg_limits = FfmpegStreamLimits {
                max_encoded_bytes: limits.max_encoded_bytes,
                max_audio_packet_bytes: limits.max_audio_packet_bytes,
                max_video_frame_bytes: limits.max_video_frame_bytes,
                ..FfmpegStreamLimits::default()
            };
            return FfmpegDecoder::open_video(file, ffmpeg_limits, audio, limits, stop);
        }
        #[cfg(not(feature = "video-ffmpeg"))]
        Err(CoreError::invalid(
            "SHINKI_EMU_VIDEO_UNSUPPORTED",
            "no platform or Rust decoder for this input",
        ))
    }
}

fn source_error(error: std::io::Error) -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_SOURCE", error.to_string())
}

/// Create a private, seekable staging file whose owner removes it on drop.
/// OHOS has no usable default temporary directory outside the Ability sandbox.
pub fn stage_movie_file(
    cache: Option<&std::path::Path>,
    prefix: &str,
) -> std::io::Result<tempfile::NamedTempFile> {
    let mut builder = tempfile::Builder::new();
    builder.prefix(prefix);
    if let Some(cache) = cache {
        return builder.tempfile_in(cache);
    }
    #[cfg(not(target_env = "ohos"))]
    return builder.tempfile();
    #[cfg(target_env = "ohos")]
    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        "OHOS movie staging requires the host cache directory",
    ))
}

enum Command {
    Next { packets: usize, bytes: usize },
    Seek(u64),
}
#[derive(Debug)]
pub enum DecodeCompletion {
    Opened(MediaPlaybackConfig),
    Packets {
        packets: Vec<DecodedMediaPacket>,
        eof: bool,
    },
    Seeked {
        generation: u64,
    },
}

pub struct VideoDecoderWorker {
    commands: Option<mpsc::SyncSender<Command>>,
    results: Option<mpsc::Receiver<Result<DecodeCompletion, CoreError>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<(), CoreError>>>,
    pending: bool,
}
impl VideoDecoderWorker {
    /// Open an encoded resource embedded in a game archive.
    pub fn open_preferred_bytes(
        bytes: &[u8],
        platform: Option<roukaku_platform::PlatformHostClient>,
        limits: VideoLimits,
        audio: Option<AudioOutputFormat>,
    ) -> Result<Self, CoreError> {
        if bytes.is_empty() || bytes.len() > limits.max_encoded_bytes {
            return Err(CoreError::invalid(
                "SHINKI_EMU_VIDEO_SOURCE",
                "invalid encoded input size",
            ));
        }
        let bytes: Box<[u8]> = bytes.into();
        Self::open_preferred_file(
            move |stop| {
                use std::io::Write;
                let mut file = stage_movie_file(None, "shinki-video-").map_err(source_error)?;
                for chunk in bytes.chunks(1024 * 1024) {
                    if stop.load(Ordering::Acquire) {
                        return Err(closed());
                    }
                    file.write_all(chunk).map_err(source_error)?;
                }
                Ok(file)
            },
            platform,
            limits,
            audio,
        )
    }

    /// Prefer the platform service, then the built-in Rust decoder.
    /// FFmpeg is considered only when built with \`video-ffmpeg\`.
    pub fn open_preferred_file(
        source: impl FnOnce(&AtomicBool) -> Result<tempfile::NamedTempFile, CoreError> + Send + 'static,
        platform: Option<roukaku_platform::PlatformHostClient>,
        limits: VideoLimits,
        audio: Option<AudioOutputFormat>,
    ) -> Result<Self, CoreError> {
        Self::start(move |stop| {
            let file = source(stop)?;
            if stop.load(Ordering::Acquire) {
                return Err(closed());
            }
            FileStream::preferred(file, platform, limits, audio, stop)
        })
    }

    /// Opening is asynchronous. Poll Opened before requesting a packet or seek.
    #[cfg(feature = "video-ffmpeg")]
    pub fn open(
        codec: String,
        bytes: Arc<[u8]>,
        limits: FfmpegStreamLimits,
        audio: Option<FfmpegAudioOutputFormat>,
    ) -> Result<Self, CoreError> {
        Self::start(move |_| {
            FfmpegPlaybackDecoder::open_with_audio_output(&codec, &bytes, limits, audio)
                .map(|decoder| FileStream {
                    decoder: Box::new(decoder),
                    _input: None,
                })
                .map_err(decode_error)
        })
    }

    /// Prepare an owned encoded file on the decoder thread. The source must
    /// observe cancellation during long reads; no native decoder crosses threads.
    #[cfg(feature = "video-ffmpeg")]
    pub fn open_file(
        source: impl FnOnce(&AtomicBool) -> Result<tempfile::NamedTempFile, CoreError> + Send + 'static,
        limits: FfmpegStreamLimits,
        audio: Option<FfmpegAudioOutputFormat>,
    ) -> Result<Self, CoreError> {
        Self::start(move |stop| {
            let file = source(stop)?;
            if stop.load(Ordering::Acquire) {
                return Err(closed());
            }
            FfmpegPlaybackDecoder::open_owned_file(file, limits, audio)
                .map(|decoder| FileStream {
                    decoder: Box::new(decoder),
                    _input: None,
                })
                .map_err(decode_error)
        })
    }

    fn start(
        create: impl FnOnce(&AtomicBool) -> Result<FileStream, CoreError> + Send + 'static,
    ) -> Result<Self, CoreError> {
        let (commands, requests) = mpsc::sync_channel(1);
        let (replies, results) = mpsc::sync_channel(1);
        let stop = Arc::new(AtomicBool::new(false));
        let cancelled = stop.clone();
        let worker = std::thread::Builder::new()
            .name("shinki-emu-video".into())
            .spawn(move || run(create, requests, replies, cancelled))
            .map_err(|cause| CoreError::invalid("SHINKI_EMU_VIDEO_THREAD", cause.to_string()))?;
        Ok(Self {
            commands: Some(commands),
            results: Some(results),
            stop,
            worker: Some(worker),
            pending: true,
        })
    }
    /// Decode a bounded batch so packet throughput is independent of host frame rate.
    /// A packet larger than the byte budget fails rather than exceeding the budget.
    pub fn request_next(&mut self, packets: usize, bytes: usize) -> Result<(), CoreError> {
        if !(1..=16).contains(&packets) || bytes == 0 || bytes > 256 * 1024 * 1024 {
            return Err(CoreError::invalid(
                "SHINKI_EMU_VIDEO_BATCH",
                "invalid decode batch budget",
            ));
        }
        self.submit(Command::Next { packets, bytes })
    }
    /// Seek is serialized with decode; its generation is carried by subsequent packets.
    pub fn request_seek(&mut self, position_us: u64) -> Result<(), CoreError> {
        self.submit(Command::Seek(position_us))
    }
    fn submit(&mut self, request: Command) -> Result<(), CoreError> {
        if self.pending || self.stop.load(Ordering::Acquire) {
            return Err(CoreError::invalid(
                "SHINKI_EMU_VIDEO_STATE",
                "decoder is busy or closed",
            ));
        }
        self.commands
            .as_ref()
            .ok_or_else(closed)?
            .try_send(request)
            .map_err(|_| closed())?;
        self.pending = true;
        Ok(())
    }
    pub fn poll(&mut self) -> Result<Option<DecodeCompletion>, CoreError> {
        if !self.pending {
            return Ok(None);
        }
        match self.results.as_ref().ok_or_else(closed)?.try_recv() {
            Ok(result) => {
                self.pending = false;
                if result.is_err() {
                    self.stop.store(true, Ordering::Release);
                }
                result.map(Some)
            }
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(closed()),
        }
    }
    /// Cancel outstanding work, discard queued/late results, and wait for native release.
    pub fn close(mut self) -> Result<(), CoreError> {
        self.shutdown()
    }
    fn shutdown(&mut self) -> Result<(), CoreError> {
        self.stop.store(true, Ordering::Release);
        self.commands.take();
        self.results.take();
        if let Some(worker) = self.worker.take() {
            worker.join().map_err(|_| {
                CoreError::invalid("SHINKI_EMU_VIDEO_PANIC", "decoder worker panicked")
            })??;
        }
        Ok(())
    }
}
impl Drop for VideoDecoderWorker {
    fn drop(&mut self) {
        if let Err(cause) = self.shutdown() {
            tracing::error!(
                event = "shinki.emu.video.shutdown_failed",
                code = cause.code()
            );
        }
    }
}
fn closed() -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_CLOSED", "decoder channel is closed")
}
#[cfg(any(windows, feature = "video-ffmpeg"))]
fn decode_error(cause: roukaku_media::MediaError) -> CoreError {
    match cause {
        roukaku_media::MediaError::Diagnostics(diagnostics) => diagnostics
            .into_iter()
            .next()
            .map(|diagnostic| {
                CoreError::invalid(
                    "SHINKI_EMU_VIDEO_DECODE",
                    format!("{}: {}", diagnostic.code, diagnostic.message),
                )
            })
            .unwrap_or_else(|| {
                CoreError::invalid(
                    "SHINKI_EMU_VIDEO_DECODE",
                    "decoder returned an empty diagnostic set",
                )
            }),
        roukaku_media::MediaError::Message(message) => {
            CoreError::invalid("SHINKI_EMU_VIDEO_DECODE", message)
        }
    }
}
fn run(
    create: impl FnOnce(&AtomicBool) -> Result<FileStream, CoreError>,
    requests: mpsc::Receiver<Command>,
    replies: mpsc::SyncSender<Result<DecodeCompletion, CoreError>>,
    stop: Arc<AtomicBool>,
) -> Result<(), CoreError> {
    if stop.load(Ordering::Acquire) {
        return Ok(());
    }
    let mut decoder = match create(&stop) {
        Ok(decoder) => decoder,
        Err(cause) => {
            let _ = replies.send(Err(cause));
            return Ok(());
        }
    };
    let mut carried = None;
    if !stop.load(Ordering::Acquire)
        && replies
            .send(Ok(DecodeCompletion::Opened(decoder.decoder.config())))
            .is_ok()
    {
        while let Ok(request) = requests.recv() {
            if stop.load(Ordering::Acquire) {
                break;
            }
            let result = match request {
                Command::Next { packets, bytes } => read_batch(
                    decoder.decoder.as_mut(),
                    &mut carried,
                    packets,
                    bytes,
                    &stop,
                ),
                Command::Seek(position) => {
                    carried = None;
                    decoder
                        .decoder
                        .seek(position, &stop)
                        .map(|generation| DecodeCompletion::Seeked { generation })
                }
            };
            let failed = result.is_err();
            if stop.load(Ordering::Acquire) || replies.send(result).is_err() || failed {
                break;
            }
        }
    }
    decoder.decoder.close()
}

fn read_batch(
    decoder: &mut dyn Stream,
    carried: &mut Option<DecodedMediaPacket>,
    max_packets: usize,
    max_bytes: usize,
    stop: &AtomicBool,
) -> Result<DecodeCompletion, CoreError> {
    let mut packets = Vec::with_capacity(max_packets);
    let mut bytes = 0;
    let mut eof = false;
    while packets.len() < max_packets && !stop.load(Ordering::Acquire) {
        let next = match carried.take() {
            Some(packet) => Some(packet),
            None => decoder.next(stop)?,
        };
        let Some(packet) = next else {
            eof = true;
            break;
        };
        let size = match &packet {
            DecodedMediaPacket::Video { bgra8, .. } => bgra8.len(),
            DecodedMediaPacket::Audio { samples, .. } => std::mem::size_of_val(samples.as_slice()),
        };
        if size > max_bytes {
            return Err(CoreError::invalid(
                "SHINKI_EMU_VIDEO_BATCH",
                "decoded packet exceeds batch byte budget",
            ));
        }
        if size > max_bytes - bytes {
            *carried = Some(packet);
            break;
        }
        bytes += size;
        packets.push(packet);
    }
    Ok(DecodeCompletion::Packets { packets, eof })
}
