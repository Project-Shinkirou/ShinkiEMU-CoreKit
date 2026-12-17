//! Immutable module catalog. Logical implementations share the resident library.
use crate::{Bytes, CoreApi, Error, Header, INVALID_ARGUMENT, NO_MATCH, Status};

pub const MULTI_CORE_EXTENSION: &[u8] = b"shinki.emu.multi_core";

#[derive(Clone, Copy)]
#[repr(C)]
pub struct ImplementationV1 {
    pub plugin_id: Bytes,
    pub family_id: Bytes,
    pub api: *const CoreApi,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct MultiCoreV1 {
    pub header: Header,
    pub package_id: Bytes,
    pub entries: *const ImplementationV1,
    pub count: usize,
    /// Only used when the caller has a game path but no selected implementation.
    pub select_game: Option<unsafe extern "C" fn(Bytes, *mut *const CoreApi, *mut Error) -> Status>,
}

impl MultiCoreV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };

    /// # Safety
    /// All entries, strings and tables must be immutable and resident for this borrow.
    pub unsafe fn implementations(&self) -> Result<&[ImplementationV1], Status> {
        if self.header.version != 1 || self.header.size < Self::HEADER.size || self.count == 0 {
            return Err(INVALID_ARGUMENT);
        }
        let alias = unsafe { self.package_id.text(128) }?;
        let entries = unsafe { crate::borrowed_array(self.entries, self.count, 1024) }?;
        let mut ids = std::collections::BTreeSet::new();
        for entry in entries {
            let id = unsafe { entry.plugin_id.text(128) }?;
            let family = unsafe { entry.family_id.text(128) }?;
            if id.is_empty()
                || family.is_empty()
                || id == alias
                || !ids.insert(id)
                || entry.api.is_null()
                || !entry.api.is_aligned()
                || !unsafe { (*entry.api).header }.accepts::<CoreApi>()
            {
                return Err(INVALID_ARGUMENT);
            }
            unsafe { (*entry.api).validate() }?;
        }
        Ok(entries)
    }

    /// # Safety
    /// The same lifetime requirements as implementations apply.
    pub unsafe fn find(&self, id: &str) -> Result<*const CoreApi, Status> {
        for entry in unsafe { self.implementations() }? {
            if unsafe { entry.plugin_id.text(128) }? == id {
                return Ok(entry.api);
            }
        }
        Err(NO_MATCH)
    }
}
