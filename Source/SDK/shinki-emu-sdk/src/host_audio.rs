//! Opt-in core-side adapter. Advertise AUDIO_OUTPUT_MARKER in the extension query.
use crate::runtime::{AudioSink, PcmFormat, PcmFormatSpec, SessionError, SessionResult};
use shinki_emu_abi as abi;

pub struct HostAudioSink(abi::AudioOutputV1, std::sync::Mutex<()>);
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
        unsafe { abi::AudioOutputV1::from_request(req) }
            .map(|s| s.map(|table| Self(table, std::sync::Mutex::new(()))))
    }
    pub fn flush(&self) -> SessionResult<()> {
        let _writer = self.1.lock().unwrap_or_else(|e| e.into_inner());
        check(unsafe { self.0.flush.unwrap()(self.0.context) })
    }
    pub fn progress(&self) -> SessionResult<abi::AudioProgressV1> {
        let mut p = abi::AudioProgressV1::default();
        check(unsafe { self.0.progress.unwrap()(self.0.context, &mut p) })?;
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
        let _writer = self.1.lock().unwrap_or_else(|e| e.into_inner());
        let status =
            unsafe { self.0.write.unwrap()(self.0.context, samples.as_ptr(), samples.len() / 2) };
        if status == abi::CANCELLED {
            return Ok(None);
        }
        check(status)?;
        Ok(Some(samples))
    }
    fn cancel(&self) -> SessionResult<()> {
        unsafe { self.0.cancel.unwrap()(self.0.context) };
        Ok(())
    }
}
