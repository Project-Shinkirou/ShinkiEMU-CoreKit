//! Optional module-lifetime input profile. Never changes the stride of InputEvent.
use crate::{Error, FrameIdentity, Header, Session, Status};
pub const INPUT_EXTENSION: &[u8] = b"shinki.emu.input";
pub const INPUT_VERSION: u32 = 1;
pub const INPUT_LEGACY: u32 = 0;
pub const INPUT_CONTACT: u32 = 1;
pub const INPUT_GESTURE: u32 = 2;
pub const INPUT_ACTION: u32 = 3;
pub const INPUT_BACK: u32 = 4;
pub const CONTACT_DOWN: u32 = 1;
pub const CONTACT_MOVE: u32 = 2;
pub const CONTACT_UP: u32 = 3;
pub const CONTACT_CANCEL: u32 = 4;
pub const SOURCE_UNKNOWN: u32 = 0;
pub const SOURCE_TOUCH: u32 = 1;
pub const SOURCE_PEN: u32 = 2;
pub const SOURCE_MOUSE: u32 = 3;
pub const GESTURE_TAP: u32 = 1;
pub const GESTURE_SWIPE_UP: u32 = 2;
pub const PREFER_TOUCH: u32 = 1;
pub const HANDLE_BACK: u32 = 2;

/// For CONTACT, code is the phase. For GESTURE it is a GESTURE_* value.
/// For ACTION it is the core-defined binding. BACK uses zero.
/// Coordinates use displayed frame pixels. Time is monotonic host microseconds.
#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct RoutedInput {
    pub kind: u32,
    pub code: u32,
    pub source: u32,
    pub reserved: u32,
    pub id: u64,
    pub timestamp_us: u64,
    pub x: f64,
    pub y: f64,
    pub displayed: FrameIdentity,
}
/// Only BACK uses handled (0 = host fallback, 1 = consumed). Like CoreApi.input,
/// dispatch runs on the owner thread, queues work and never advances the VM.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct InputV1 {
    pub header: Header,
    pub mode: u32,
    pub flags: u32,
    pub tap: u32,
    pub swipe_up: u32,
    pub dispatch:
        Option<unsafe extern "C" fn(Session, *const RoutedInput, *mut u32, *mut Error) -> Status>,
}
impl InputV1 {
    pub fn valid(&self) -> bool {
        self.header.accepts::<Self>()
            && self.dispatch.is_some()
            && self.mode <= INPUT_ACTION
            && (self.mode != INPUT_LEGACY || self.flags & PREFER_TOUCH == 0)
            && (self.mode != INPUT_ACTION || self.tap != 0 || self.swipe_up != 0)
    }
}
