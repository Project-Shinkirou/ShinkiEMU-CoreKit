use crate::{Header, INVALID_ARGUMENT, OpenRequest, Status};
use std::ffi::c_void;
/// Opt in via CoreApi.extension: return a static Header (size of Header, version 1).
pub const AUDIO_OUTPUT_EXTENSION: &[u8] = b"shinki.emu.audio_output";
pub const AUDIO_OUTPUT_VERSION: u32 = 1;
pub static AUDIO_OUTPUT_MARKER: Header = Header {
    size: std::mem::size_of::<Header>() as u32,
    version: AUDIO_OUTPUT_VERSION,
};

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct AudioProgressV1 {
    pub accepted_frames: u64,
    pub played_frames: u64,
}
/// Session-scoped, single mixed output. Copy this table during open.
/// Host owns context until close returns (or open fails). Join all callers first.
/// Write/flush on one producer thread. Progress and cancel may run concurrently.
/// Cancel is terminal and must interrupt backpressure. Flush before going idle.
/// No native device may be opened by the core while using this service.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioOutputV1 {
    pub header: Header,
    pub context: *mut c_void,
    /// Interleaved stereo f32, 48 kHz. Borrow 2 * frames samples only for this call.
    pub write: Option<unsafe extern "C" fn(*mut c_void, *const f32, usize) -> Status>,
    pub flush: Option<unsafe extern "C" fn(*mut c_void) -> Status>,
    pub progress: Option<unsafe extern "C" fn(*mut c_void, *mut AudioProgressV1) -> Status>,
    pub cancel: Option<unsafe extern "C" fn(*mut c_void)>,
}
impl AudioOutputV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: AUDIO_OUTPUT_VERSION,
    };
    /// # Safety
    /// Request and optional service must be readable through their declared header sizes.
    pub unsafe fn from_request(request: *const OpenRequest) -> Result<Option<Self>, Status> {
        if request.is_null() || !request.is_aligned() {
            return Err(INVALID_ARGUMENT);
        }
        let Some(p) =
            (unsafe { (*request).service::<Self>(AUDIO_OUTPUT_EXTENSION, AUDIO_OUTPUT_VERSION) })?
        else {
            return Ok(None);
        };
        let h = unsafe { (*p).header };
        if h.version != Self::HEADER.version || h.size < Self::HEADER.size {
            return Err(INVALID_ARGUMENT);
        }
        let table = unsafe { *p };
        if table.context.is_null()
            || table.write.is_none()
            || table.flush.is_none()
            || table.progress.is_none()
            || table.cancel.is_none()
        {
            return Err(INVALID_ARGUMENT);
        }
        Ok(Some(table))
    }
}
/// A distinct key keeps legacy cores that match by name alone on V1.
pub const AUDIO_OUTPUT_CONTROL_SERVICE: &[u8] = b"shinki.emu.audio_output.control";
pub const AUDIO_OUTPUT_CONTROL_VERSION: u32 = 2;

/// Cumulative, coherent session counters in 48 kHz source frames.
/// Pending = accepted - played - discarded. A discard retires all frames
/// not reported played, including any unavoidable device latency.
#[repr(C)]
#[derive(Default, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AudioProgressV2 {
    pub accepted_frames: u64,
    pub played_frames: u64,
    pub discarded_frames: u64,
    pub generation: u64,
}

/// Additional controls for AudioOutputV1. Same lifetime, separate control key.
/// May interrupt write/flush from another thread (CANCELLED for that call).
/// Stop scheduling old PCM before discard and resume only after OK.
/// Terminal V1 cancel cannot be reversed. Device buffers may have a short tail.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AudioOutputV2 {
    pub header: Header,
    pub context: *mut c_void,
    pub discard_pending: Option<unsafe extern "C" fn(*mut c_void) -> Status>,
    pub progress: Option<unsafe extern "C" fn(*mut c_void, *mut AudioProgressV2) -> Status>,
}

impl AudioOutputV2 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: AUDIO_OUTPUT_CONTROL_VERSION,
    };
    /// # Safety
    /// The request and service entries must be valid for the duration of open.
    pub unsafe fn from_request(request: *const OpenRequest) -> Result<Option<Self>, Status> {
        if request.is_null() || !request.is_aligned() {
            return Err(INVALID_ARGUMENT);
        }
        let p = match unsafe {
            (*request).service::<Self>(AUDIO_OUTPUT_CONTROL_SERVICE, AUDIO_OUTPUT_CONTROL_VERSION)
        } {
            Ok(Some(p)) => p,
            Ok(None) | Err(crate::INCOMPATIBLE) => return Ok(None),
            Err(status) => return Err(status),
        };
        let h = unsafe { (*p).header };
        if h.version != Self::HEADER.version || h.size < Self::HEADER.size {
            return Err(INVALID_ARGUMENT);
        }
        let table = unsafe { *p };
        if table.context.is_null() || table.discard_pending.is_none() || table.progress.is_none() {
            return Err(INVALID_ARGUMENT);
        }
        Ok(Some(table))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn optional_audio_rejects_incomplete_tables() {
        let mut request: OpenRequest = unsafe { std::mem::zeroed() };
        request.header = Header::of::<OpenRequest>();
        assert!(
            unsafe { AudioOutputV1::from_request(&request) }
                .unwrap()
                .is_none()
        );
        let mut table: AudioOutputV1 = unsafe { std::mem::zeroed() };
        table.header = AudioOutputV1::HEADER;
        table.context = std::ptr::dangling_mut();
        let entry = crate::ServiceEntry::new(AUDIO_OUTPUT_EXTENSION, AUDIO_OUTPUT_VERSION, &table);
        request.services = &entry;
        request.service_count = 1;
        assert!(
            unsafe { AudioOutputV2::from_request(&request) }
                .unwrap()
                .is_none()
        );
        let control = AudioOutputV2 {
            header: AudioOutputV2::HEADER,
            context: table.context,
            discard_pending: None,
            progress: None,
        };
        let invalid = crate::ServiceEntry::new(AUDIO_OUTPUT_CONTROL_SERVICE, 2, &control);
        request.services = &invalid;
        assert_eq!(
            unsafe { AudioOutputV2::from_request(&request) }.err(),
            Some(INVALID_ARGUMENT)
        );
        request.services = &entry;
        assert_eq!(
            unsafe { AudioOutputV1::from_request(&request) }.err(),
            Some(INVALID_ARGUMENT)
        );
    }
}
