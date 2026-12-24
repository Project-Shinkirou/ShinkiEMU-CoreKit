//! Opt-in core-side adapter. Advertise AUDIO_OUTPUT_MARKER in the extension query.
use crate::runtime::{AudioSink, PcmFormat, PcmFormatSpec, SessionError, SessionResult};
use shinki_emu_abi as abi;

pub struct HostAudioSink {
    output: abi::AudioOutputV1,
    control: Option<abi::AudioOutputV2>,
    writer: std::sync::Mutex<()>,
    generation: std::sync::atomic::AtomicU64,
}
// The service contract allows independent cancellation and progress reads.
// Serialize producer calls even when shared by multiple Rust callers.
unsafe impl Send for HostAudioSink {}
unsafe impl Sync for HostAudioSink {}
fn check(status: abi::Status) -> SessionResult<()> {
    if status == abi::OK {
        Ok(())
    } else {
        Err(SessionError::new(
            "SHINKI_EMU_HOST_AUDIO",
            format!("audio output status {status}"),
        ))
    }
}
impl HostAudioSink {
    /// # Safety
    /// Accept only a valid native open request. Drop all sinks and join their workers
    /// before returning from close, or before returning an open failure.
    pub unsafe fn from_request(req: *const abi::OpenRequest) -> Result<Option<Self>, abi::Status> {
        let Some(output) = (unsafe { abi::AudioOutputV1::from_request(req) })? else {
            return Ok(None);
        };
        Ok(Some(Self {
            output,
            control: unsafe { abi::AudioOutputV2::from_request(req) }?,
            writer: Default::default(),
            generation: Default::default(),
        }))
    }
    pub fn supports_discard_pending(&self) -> bool {
        self.control.is_some()
    }
    /// Returns false on V1-only hosts without flushing or cancelling.
    /// Quiesce producers before calling. Never retry interrupted old samples.
    pub fn discard_pending(&self) -> SessionResult<bool> {
        let Some(c) = self.control else {
            return Ok(false);
        };
        self.generation
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
        check(unsafe { c.discard_pending.unwrap()(c.context) })?;
        Ok(true)
    }
    pub fn progress_v2(&self) -> SessionResult<Option<abi::AudioProgressV2>> {
        let Some(c) = self.control else {
            return Ok(None);
        };
        let mut p = abi::AudioProgressV2::default();
        check(unsafe { c.progress.unwrap()(c.context, &mut p) })?;
        Ok(Some(p))
    }
    pub fn flush(&self) -> SessionResult<()> {
        let generation = self.generation.load(std::sync::atomic::Ordering::Acquire);
        let _writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.load(std::sync::atomic::Ordering::Acquire) != generation {
            return check(abi::CANCELLED);
        }
        check(unsafe { self.output.flush.unwrap()(self.output.context) })
    }
    pub fn progress(&self) -> SessionResult<abi::AudioProgressV1> {
        let mut p = abi::AudioProgressV1::default();
        check(unsafe { self.output.progress.unwrap()(self.output.context, &mut p) })?;
        Ok(p)
    }
}
impl AudioSink for HostAudioSink {
    fn configure(&self, f: PcmFormatSpec) -> SessionResult<()> {
        if f.sample_rate != 48000 || f.channels != 2 || f.format != PcmFormat::F32 {
            return Err(SessionError::invalid(
                "SHINKI_EMU_HOST_AUDIO_FORMAT",
                "expected 48 kHz stereo f32",
            ));
        }
        Ok(())
    }
    fn write(&self, samples: Vec<f32>) -> SessionResult<Option<Vec<f32>>> {
        if !samples.len().is_multiple_of(2) {
            return Err(SessionError::invalid(
                "SHINKI_EMU_HOST_AUDIO_FORMAT",
                "incomplete stereo frame",
            ));
        }
        let generation = self.generation.load(std::sync::atomic::Ordering::Acquire);
        let _writer = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        if self.generation.load(std::sync::atomic::Ordering::Acquire) != generation {
            return Ok(None);
        }
        let status = unsafe {
            self.output.write.unwrap()(self.output.context, samples.as_ptr(), samples.len() / 2)
        };
        if status == abi::CANCELLED {
            return Ok(None);
        }
        check(status)?;
        Ok(Some(samples))
    }
    fn cancel(&self) -> SessionResult<()> {
        unsafe { self.output.cancel.unwrap()(self.output.context) };
        Ok(())
    }
}
