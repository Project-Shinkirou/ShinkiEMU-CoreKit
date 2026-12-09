use super::{AudioFramePacket, AudioOutputFormat, DecodedMediaPacket, closed};
use crate::CoreError;
use std::sync::atomic::{AtomicBool, Ordering};
use symphonia::core::{
    audio::{
        Audio, AudioBuffer, GenericAudioBufferRef,
        conv::{FromSample, IntoSample},
        sample::Sample,
    },
    codecs::{CodecParameters, audio::AudioDecoder},
    formats::{FormatReader, TrackType, probe::Hint},
    io::{MediaSource, MediaSourceStream},
};

pub(super) struct AudioStream {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track: u32,
    origin: u64,
    output: AudioOutputFormat,
    source_rate: u32,
    max_packet_bytes: usize,
    sequence: u64,
    // Integer clocks keep rounding across packet boundaries out of the PCM queue.
    position: u64,
    emitted: u64,
    previous: Option<[f32; 2]>,
}

impl AudioStream {
    pub(super) fn open(
        source: Box<dyn MediaSource>,
        extension: Option<&str>,
        origin: u64,
        output: AudioOutputFormat,
        max_packet_bytes: usize,
    ) -> Result<Option<Self>, CoreError> {
        if !(8000..=192000).contains(&output.sample_rate)
            || !matches!(output.channels, 1 | 2)
            || max_packet_bytes == 0
        {
            return Err(invalid("invalid output audio format"));
        }
        let mut hint = Hint::new();
        if let Some(extension) = extension {
            hint.with_extension(extension);
        }
        let reader = symphonia::default::get_probe()
            .probe(
                &hint,
                MediaSourceStream::new(source, Default::default()),
                Default::default(),
                Default::default(),
            )
            .map_err(error)?;
        let Some(track) = reader.default_track(TrackType::Audio) else {
            return Ok(None);
        };
        let Some(CodecParameters::Audio(parameters)) = track.codec_params.as_ref() else {
            return Err(invalid("missing audio codec parameters"));
        };
        let source_rate = parameters
            .sample_rate
            .filter(|rate| (8000..=192000).contains(rate))
            .ok_or_else(|| invalid("invalid audio sample rate"))?;
        let decoder = symphonia::default::get_codecs()
            .make_audio_decoder(parameters, &Default::default())
            .map_err(error)?;
        Ok(Some(Self {
            track: track.id,
            reader,
            decoder,
            origin,
            output,
            source_rate,
            max_packet_bytes,
            sequence: 0,
            position: 0,
            emitted: 0,
            previous: None,
        }))
    }

    pub(super) fn next(
        &mut self,
        generation: u64,
        stop: &AtomicBool,
    ) -> Result<Option<DecodedMediaPacket>, CoreError> {
        loop {
            if stop.load(Ordering::Acquire) {
                return Err(closed());
            }
            let Some(packet) = self.reader.next_packet().map_err(error)? else {
                return Ok(None);
            };
            if packet.track_id != self.track {
                continue;
            }
            let decoded = self.decoder.decode(&packet).map_err(error)?;
            if decoded.spec().rate() != self.source_rate {
                return Err(invalid("audio sample rate changed during playback"));
            }
            let mut frames = Vec::new();
            macro_rules! copy {
                ($buffer:expr) => {
                    copy_planes($buffer, &mut frames, self.max_packet_bytes)?
                };
            }
            match decoded {
                GenericAudioBufferRef::U8(b) => copy!(b),
                GenericAudioBufferRef::U16(b) => copy!(b),
                GenericAudioBufferRef::U24(b) => copy!(b),
                GenericAudioBufferRef::U32(b) => copy!(b),
                GenericAudioBufferRef::S8(b) => copy!(b),
                GenericAudioBufferRef::S16(b) => copy!(b),
                GenericAudioBufferRef::S24(b) => copy!(b),
                GenericAudioBufferRef::S32(b) => copy!(b),
                GenericAudioBufferRef::F32(b) => copy!(b),
                GenericAudioBufferRef::F64(b) => copy!(b),
            }
            let start = self.emitted;
            let mut samples = Vec::new();
            for frame in frames {
                self.resample(frame, &mut samples)?;
            }
            if samples.is_empty() {
                continue;
            }
            let start_us = self.time_us(start);
            self.sequence += 1;
            return Ok(Some(DecodedMediaPacket::Audio {
                packet: AudioFramePacket {
                    generation,
                    sequence: self.sequence,
                    resource_id: "movie.audio".into(),
                    pts_us: start_us,
                    duration_us: self.time_us(self.emitted) - start_us,
                    sample_rate: self.output.sample_rate,
                    channels: self.output.channels,
                    frame_count: (samples.len() / usize::from(self.output.channels)) as u32,
                },
                samples,
            }));
        }
    }

    fn time_us(&self, frames: u64) -> u64 {
        let rate = u128::from(self.output.sample_rate);
        self.origin + ((u128::from(frames) * 1_000_000 + rate / 2) / rate) as u64
    }

    fn resample(&mut self, frame: [f32; 2], samples: &mut Vec<i16>) -> Result<(), CoreError> {
        if !frame.iter().all(|sample| sample.is_finite()) {
            return Err(invalid("non-finite decoded sample"));
        }
        let output_rate = u128::from(self.output.sample_rate);
        let source_rate = u128::from(self.source_rate);
        let end = u128::from(self.position) * output_rate;
        let start = end.saturating_sub(output_rate);
        let previous = self.previous.replace(frame).unwrap_or(frame);
        while u128::from(self.emitted) * source_rate <= end {
            if (samples.len() + usize::from(self.output.channels)) * 2 > self.max_packet_bytes {
                return Err(invalid("resampled audio packet exceeds its byte budget"));
            }
            let time = u128::from(self.emitted) * source_rate;
            let fraction = (time.saturating_sub(start)) as f32 / self.output.sample_rate as f32;
            let [l, r] = [0, 1].map(|i| previous[i] + (frame[i] - previous[i]) * fraction);
            if self.output.channels == 1 {
                samples.push(((l + r) * 0.5).into_sample());
            } else {
                samples.push(l.into_sample());
                samples.push(r.into_sample());
            }
            self.emitted += 1;
        }
        self.position += 1;
        Ok(())
    }
}

fn copy_planes<S: Sample>(
    buffer: &AudioBuffer<S>,
    frames: &mut Vec<[f32; 2]>,
    budget: usize,
) -> Result<(), CoreError>
where
    f32: FromSample<S>,
{
    if !(1..=2).contains(&buffer.num_planes()) {
        return Err(invalid("unsupported audio channel layout"));
    }
    let left = buffer
        .plane(0)
        .ok_or_else(|| invalid("missing audio plane"))?;
    let right = if buffer.num_planes() == 2 {
        buffer
            .plane(1)
            .ok_or_else(|| invalid("missing audio plane"))?
    } else {
        left
    };
    if left.len() > budget / 2 {
        return Err(invalid("audio packet exceeds its byte budget"));
    }
    frames.extend(
        left.iter()
            .zip(right)
            .map(|(&l, &r)| [l.into_sample(), r.into_sample()]),
    );
    Ok(())
}

fn invalid(message: &'static str) -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_AUDIO", message)
}

fn error(error: symphonia::core::errors::Error) -> CoreError {
    CoreError::invalid("SHINKI_EMU_VIDEO_AUDIO", error.to_string())
}
