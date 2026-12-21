//! Exact endpoint versions. Call only during discovery or opening.
use crate::{Bytes, Descriptor, INVALID_ARGUMENT, OK, Status, UNSUPPORTED};
use std::ffi::c_void;

/// This name is offered, but not at the requested version.
pub const INCOMPATIBLE: Status = 11;

pub type BehaviorQuery = unsafe extern "C" fn(Bytes, u32) -> Status;
pub type ExtensionQuery = unsafe extern "C" fn(Bytes, u32, *mut *const c_void) -> Status;

/// # Safety
/// The span must be readable and immutable for the returned lifetime.
pub unsafe fn query_name<'a>(key: Bytes, version: u32) -> Result<&'a [u8], Status> {
    let name = unsafe { key.text(128)? };
    if version == 0 || name.is_empty() || !name.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(INVALID_ARGUMENT);
    }
    Ok(name.as_bytes())
}

/// Pure declarations. Each pair is an independent exact offer.
#[macro_export]
macro_rules! behaviors {
    ($($name:expr => $version:expr),+ $(,)?) => {{
        unsafe extern "C" fn lookup(raw: $crate::Bytes, version: u32) -> $crate::Status {
            let Ok(key) = (unsafe { $crate::query_name(raw, version) }) else {
                return $crate::INVALID_ARGUMENT;
            };
            let mut status = $crate::UNSUPPORTED;
            $(if key == $name {
                if version == $version {
                    if status == $crate::OK { return $crate::INVALID_ARGUMENT; }
                    status = $crate::OK;
                } else if status == $crate::UNSUPPORTED {
                    status = $crate::INCOMPATIBLE;
                }
            })+
            status
        }
        lookup as $crate::BehaviorQuery
    }};
}

impl Descriptor {
    /// # Safety
    /// The module must be resident and the descriptor readable.
    pub unsafe fn supports(&self, name: &[u8], version: u32) -> Result<bool, Status> {
        let key = Bytes::new(name);
        unsafe { query_name(key, version)? };
        let query = self.behavior.ok_or(INVALID_ARGUMENT)?;
        match unsafe { query(key, version) } {
            OK => Ok(true),
            UNSUPPORTED => Ok(false),
            INCOMPATIBLE => Err(INCOMPATIBLE),
            _ => Err(INVALID_ARGUMENT),
        }
    }
}

/// Adapt a producer whose entire extension set is version 1. Resolve once,
/// then distinguish missing names from version mismatches without exposing a
/// pointer on failure. Producers offering multiple versions dispatch directly.
/// # Safety
/// The key must be readable, output writable and resolve must return resident tables.
pub unsafe fn extensions_v1(
    resolve: ExtensionQuery,
    key: Bytes,
    version: u32,
    output: *mut *const c_void,
) -> Status {
    if output.is_null() || !output.is_aligned() {
        return INVALID_ARGUMENT;
    }
    unsafe { output.write(std::ptr::null()) };
    if unsafe { query_name(key, version) }.is_err() {
        return INVALID_ARGUMENT;
    }
    let mut raw = std::ptr::null();
    match unsafe { resolve(key, 1, &mut raw) } {
        OK if !raw.is_null() && version == 1 => {
            unsafe { output.write(raw) };
            OK
        }
        OK if !raw.is_null() => INCOMPATIBLE,
        UNSUPPORTED if raw.is_null() => UNSUPPORTED,
        _ => INVALID_ARGUMENT,
    }
}
