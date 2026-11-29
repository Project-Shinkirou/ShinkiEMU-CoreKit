use crate::{Bytes, Error, Header, Status};
use std::ffi::c_void;

pub const PATCH_TRANSFORM_EXTENSION: &[u8] = b"shinki.emu.patch_transform";
pub const PATCH_TRANSFORM_VERSION: u32 = 1;
pub const MAX_PATCH_OPERATION_BYTES: usize = 64;
pub const MAX_PATCH_PARAMETERS_BYTES: usize = 1024 * 1024;

/// Append bytes to a host-owned result. Bytes are borrowed only for the callback.
/// A non-OK status must stop the transform and be returned to the host.
pub type PatchWrite = unsafe extern "C" fn(context: *mut c_void, bytes: Bytes) -> Status;

/// Optional `shinki.emu.patch_transform` table, immutable for the library lifetime.
/// Invoke synchronously on the core's owner thread, without a game session. Neither
/// side retains pointers, starts asynchronous work, or unwinds across the ABI.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PatchTransformV1 {
    pub header: Header,
    /// Transform one binary resource. The operation is a nonempty ASCII name,
    /// the parameters a UTF-8 JSON object, and `input` an arbitrary byte span.
    /// No filesystem authority or game directories are passed to the core.
    /// `write` is required and may be invoked zero or more times. On failure the
    /// host discards the entire result; unknown operations return UNSUPPORTED.
    pub transform: Option<
        unsafe extern "C" fn(
            operation: Bytes,
            input: Bytes,
            parameters: Bytes,
            context: *mut c_void,
            write: Option<PatchWrite>,
            error: *mut Error,
        ) -> Status,
    >,
}

impl PatchTransformV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: PATCH_TRANSFORM_VERSION,
    };
}
