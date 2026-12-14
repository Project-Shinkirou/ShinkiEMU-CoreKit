use crate::{Error, Header, Session, Status};

pub const SESSION_PAUSE_EXTENSION: &[u8] = b"shinki.emu.session_pause";
pub const SESSION_PAUSE_VERSION: u32 = 1;

/// Optional owner-thread request for an explicit session pause. The table lives
/// for the module lifetime. A successful request may be queued. Observe the
/// session state for completion. Window lifecycle notifications are independent.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct SessionPauseV1 {
    pub header: Header,
    /// 1 requests pause, 0 requests resume. Reject all other values.
    pub set_paused: Option<unsafe extern "C" fn(Session, u32, *mut Error) -> Status>,
}

impl SessionPauseV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: SESSION_PAUSE_VERSION,
    };
}
