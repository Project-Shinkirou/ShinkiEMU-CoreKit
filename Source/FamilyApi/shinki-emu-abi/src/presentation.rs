use crate::{Extent, Header, Session, Status};

pub const FRAME_PACING_EXTENSION: &[u8] = b"shinki.emu.frame_pacing";
pub const DYNAMIC_RENDER_EXTENT_EXTENSION: &[u8] = b"shinki.emu.dynamic_render_extent";

/// Timing relative to the call, in nanoseconds. A zero refresh period means
/// no display estimate. A zero minimum interval means no explicit limit.
/// A default hint clears host pacing. Hints apply only to game rendering.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FramePacingHint {
    pub next_refresh_in_ns: u64,
    pub refresh_period_ns: u64,
    pub minimum_interval_ns: u64,
}

/// The host calls on its serialized session owner. The core copies the hint
/// and returns without waiting for its render thread or a refresh. Each hint
/// replaces the prior one for that session.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FramePacingV1 {
    pub header: Header,
    pub update: Option<unsafe extern "C" fn(session: Session, hint: FramePacingHint) -> Status>,
}

impl FramePacingV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };
}

/// The host submits nonzero extents within the core's declared render range.
/// The call runs on the serialized session owner and queues the latest
/// request without waiting for allocation or rendering. OK accepts the
/// request. The resulting frame reports its actual extent through the
/// existing frame surface fields.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct DynamicRenderExtentV1 {
    pub header: Header,
    pub request: Option<unsafe extern "C" fn(session: Session, extent: Extent) -> Status>,
}

impl DynamicRenderExtentV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };
}
