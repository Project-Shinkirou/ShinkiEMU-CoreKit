use crate::{Header, INVALID_ARGUMENT, OpenRequest, OpenRequestDirectoriesV1, Status};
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
        let h = unsafe { (*request).header };
        if !h.accepts::<OpenRequest>() {
            return Err(INVALID_ARGUMENT);
        }
        if !h.accepts::<OpenRequestAudioV1>() {
            return Ok(None);
        }
        let p = unsafe { (*request.cast::<OpenRequestAudioV1>()).audio_output };
        if p.is_null() {
            return Ok(None);
        }
        if !p.is_aligned() {
            return Err(INVALID_ARGUMENT);
        }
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
/// Append only for opted-in cores. A missing service retains the original backend.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OpenRequestAudioV1 {
    pub directories: OpenRequestDirectoriesV1,
    pub audio_output: *const AudioOutputV1,
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn absence_is_legacy_and_incomplete_tables_are_rejected() {
        // All fields are raw pointers, numeric values or nullable callbacks.
        let mut r: OpenRequestAudioV1 = unsafe { std::mem::zeroed() };
        r.directories.gpu.text.base.header = Header::of::<OpenRequestDirectoriesV1>();
        let ptr = std::ptr::addr_of!(r).cast();
        assert!(
            unsafe { AudioOutputV1::from_request(ptr) }
                .unwrap()
                .is_none()
        );
        r.directories.gpu.text.base.header = Header::of::<OpenRequestAudioV1>();
        assert!(
            unsafe { AudioOutputV1::from_request(ptr) }
                .unwrap()
                .is_none()
        );
        let mut table: AudioOutputV1 = unsafe { std::mem::zeroed() };
        r.audio_output = &raw const table;
        assert_eq!(
            unsafe { AudioOutputV1::from_request(ptr) }.err(),
            Some(INVALID_ARGUMENT)
        );
        table.header = AudioOutputV1::HEADER;
        table.context = std::ptr::dangling_mut();
        assert_eq!(
            unsafe { AudioOutputV1::from_request(ptr) }.err(),
            Some(INVALID_ARGUMENT)
        );
    }
}
