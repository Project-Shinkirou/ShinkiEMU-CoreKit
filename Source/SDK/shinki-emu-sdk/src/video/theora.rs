use super::{
    AudioOutputFormat, DecodedMediaPacket, MediaPlaybackConfig, Stream, VideoColorMatrix,
    VideoColorMetadata, VideoColorRange, VideoColorTransfer, VideoFramePacket, VideoLimits,
    audio_stream::AudioStream, closed, source_error,
};
use crate::CoreError;
use ogg::{Packet, reading::PacketReader};
use oxideav_theora::{
    FrameDecoder, PixelFormat, decode_identification_header, decode_setup_header,
};
use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
};

pub(super) struct TheoraStream {
    source: PathBuf,
    packets: PacketReader<BufReader<File>>,
    serial: u32,
    decoder: FrameDecoder,
    output_audio: Option<AudioOutputFormat>,
    audio: Option<AudioStream>,
    limits: VideoLimits,
    generation: u64,
    sequence: u64,
    next_video: Option<DecodedMediaPacket>,
    next_audio: Option<DecodedMediaPacket>,
    video_end: bool,
}

impl TheoraStream {
    pub(super) fn open(
        path: &Path,
        limits: VideoLimits,
        output_audio: Option<AudioOutputFormat>,
        stop: &AtomicBool,
    ) -> Result<Self, CoreError> {
        let mut packets =
            PacketReader::new(BufReader::new(File::open(path).map_err(source_error)?));
        let mut has_audio = false;
        let identification = loop {
            let packet = read(&mut packets, limits, stop)?
                .ok_or_else(|| unsupported("Ogg contains no Theora stream"))?;
            if packet.data.starts_with(b"\x80theora") {
                break packet;
            }
            has_audio |= is_audio_header(&packet.data);
        };
        let serial = identification.stream_serial();
        let ident = decode_identification_header(&identification.data).map_err(decode_error)?;
        let coded_bytes = u64::from(ident.coded_width()) * u64::from(ident.coded_height()) * 4;
        if coded_bytes > limits.max_video_frame_bytes as u64 {
            return Err(unsupported("Theora frame exceeds its byte budget"));
        }
        let setup = loop {
            let packet = read(&mut packets, limits, stop)?
                .ok_or_else(|| unsupported("Theora setup header is missing"))?;
            if packet.stream_serial() == serial && packet.data.starts_with(b"\x82theora") {
                break decode_setup_header(&packet.data).map_err(decode_error)?;
            }
            has_audio |= is_audio_header(&packet.data);
        };
        let mut decoder = FrameDecoder::new(ident, setup).map_err(decode_error)?;
        decoder.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get().min(4)));
        let audio = match output_audio.filter(|_| has_audio) {
            Some(format) => AudioStream::open(
                Box::new(File::open(path).map_err(source_error)?),
                Some("ogg"),
                0,
                format,
                limits.max_audio_packet_bytes,
            )?,
            None => None,
        };
        let mut stream = Self {
            source: path.to_owned(),
            packets,
            serial,
            decoder,
            output_audio,
            audio,
            limits,
            generation: 1,
            sequence: 0,
            next_video: None,
            next_audio: None,
            video_end: false,
        };
        stream.next_video = stream.pull_video(stop)?;
        if stream.next_video.is_none() {
            return Err(unsupported("Theora stream contains no pictures"));
        }
        tracing::debug!(event = "shinki.emu.video.backend", backend = "theora-rust");
        Ok(stream)
    }

    fn pull_video(&mut self, stop: &AtomicBool) -> Result<Option<DecodedMediaPacket>, CoreError> {
        let data = loop {
            let Some(packet) = read(&mut self.packets, self.limits, stop)? else {
                self.video_end = true;
                return Ok(None);
            };
            if packet.stream_serial() == self.serial
                && packet.data.first().is_none_or(|byte| byte & 0x80 == 0)
            {
                break packet.data;
            }
        };
        self.decoder
            .decode_frame_in_place(&data)
            .map_err(decode_error)?;
        let frame = self.decoder.reference_store();
        let ident = self.decoder.ident();
        let (sub_x, sub_y) = match ident.pf {
            PixelFormat::Yuv420 => (2, 2),
            PixelFormat::Yuv422 => (2, 1),
            PixelFormat::Yuv444 => (1, 1),
        };
        let width = ident.picw as usize;
        let height = ident.pich as usize;
        let mut bgra = vec![255; width * height * 4];
        let luma_stride = frame.dims_y.width as usize;
        let chroma_stride = frame.dims_c.width as usize;
        for (row, pixels) in bgra.chunks_exact_mut(width * 4).enumerate() {
            let y = height - 1 - row + usize::from(ident.picy);
            for (col, pixel) in pixels.chunks_exact_mut(4).enumerate() {
                let x = col + usize::from(ident.picx);
                let luma = 298 * (i32::from(frame.previous_y[y * luma_stride + x]) - 16);
                let chroma = (y / sub_y) * chroma_stride + x / sub_x;
                let cb = i32::from(frame.previous_cb[chroma]) - 128;
                let cr = i32::from(frame.previous_cr[chroma]) - 128;
                let bgr = [luma + 516 * cb, luma - 100 * cb - 208 * cr, luma + 409 * cr];
                pixel[..3]
                    .copy_from_slice(&bgr.map(|value| ((value + 128) >> 8).clamp(0, 255) as u8));
            }
        }
        let pts = |sequence| {
            (u128::from(sequence) * u128::from(ident.frd) * 1_000_000 / u128::from(ident.frn))
                .min(u128::from(u64::MAX)) as u64
        };
        let pts_us = pts(self.sequence);
        self.sequence += 1;
        Ok(Some(DecodedMediaPacket::Video {
            packet: VideoFramePacket {
                generation: self.generation,
                sequence: self.sequence,
                resource_id: "movie.video".into(),
                pts_us,
                duration_us: pts(self.sequence) - pts_us,
                width: ident.picw,
                height: ident.pich,
                color: VideoColorMetadata {
                    matrix: VideoColorMatrix::Bt601,
                    range: VideoColorRange::Limited,
                    transfer: VideoColorTransfer::Sdr,
                },
            },
            bgra8: bgra.into(),
        }))
    }
}

impl Stream for TheoraStream {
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
        let video_first = match (&self.next_video, &self.next_audio) {
            (
                Some(DecodedMediaPacket::Video { packet: video, .. }),
                Some(DecodedMediaPacket::Audio { packet: audio, .. }),
            ) => video.pts_us <= audio.pts_us,
            _ => self.next_video.is_some(),
        };
        let mut packet = if video_first {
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
        let mut decoder = Self::open(&self.source, self.limits, self.output_audio, stop)?;
        decoder.generation = self
            .generation
            .checked_add(1)
            .ok_or_else(|| unsupported("movie generation overflow"))?;
        if position != 0 {
            while let Some(packet) = decoder.next(stop)? {
                if let DecodedMediaPacket::Video { packet: frame, .. } = &packet
                    && frame.pts_us.saturating_add(frame.duration_us) > position
                {
                    decoder.next_video = Some(packet);
                    break;
                }
            }
        }
        *self = decoder;
        Ok(self.generation)
    }
}

fn is_audio_header(packet: &[u8]) -> bool {
    [
        b"\x01vorbis".as_slice(),
        b"OpusHead",
        b"\x7fFLAC",
        b"Speex   ",
    ]
    .iter()
    .any(|magic| packet.starts_with(magic))
}

fn read(
    packets: &mut PacketReader<BufReader<File>>,
    limits: VideoLimits,
    stop: &AtomicBool,
) -> Result<Option<Packet>, CoreError> {
    if stop.load(Ordering::Acquire) {
        return Err(closed());
    }
    let packet = packets
        .read_packet()
        .map_err(|cause| CoreError::invalid("SHINKI_EMU_VIDEO_UNSUPPORTED", cause.to_string()))?;
    if packet
        .as_ref()
        .is_some_and(|p| p.data.len() > limits.max_video_frame_bytes)
    {
        return Err(unsupported("Ogg packet exceeds its byte budget"));
    }
    Ok(packet)
}

fn unsupported(message: &'static str) -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_UNSUPPORTED", message)
}

fn decode_error(cause: oxideav_theora::Error) -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_UNSUPPORTED", cause.to_string())
}
