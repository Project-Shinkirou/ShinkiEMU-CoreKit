//! Optional bidirectional, session-scoped callbacks. The transport only borrows
//! payloads for the duration of a call. Deliveries are serialized on the owner
//! thread. Receivers must enqueue replies, never recurse into a waiting caller.
use crate::{Bytes, Header, INVALID_ARGUMENT, STALE_CONTEXT, Status, UNSUPPORTED};
use std::ffi::c_void;

pub const CALLBACK_EXTENSION: &[u8] = b"shinki.emu.callback";
pub const CALLBACK_CALL: u32 = 1;
pub const CALLBACK_RETURN: u32 = 2;
pub const CALLBACK_CANCEL: u32 = 3;
pub const CALLBACK_PURE: u32 = 1;
pub const CALLBACK_MAX_BYTES: usize = 64 * 1024;
pub const CALLBACK_MAX_METHODS: usize = 128;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CallbackMethodV1 {
    pub name: Bytes,
    pub version: u32,
    /// Unknown flags grant no additional privileges.
    pub flags: u32,
}
impl CallbackMethodV1 {
    pub const fn new(name: &'static [u8], version: u32, flags: u32) -> Self {
        Self {
            name: Bytes::from_static(name),
            version,
            flags,
        }
    }
}

/// Requests use the index in the receiver's immutable declaration array.
/// Responses echo the original identifiers. Zero parent denotes a root call.
/// Status returned by the function indicates delivery, not business success.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CallbackMessageV1 {
    pub session_epoch: u64,
    pub context_epoch: u64,
    pub id: u64,
    pub parent: u64,
    pub kind: u32,
    pub method: u32,
    pub status: Status,
    pub reserved: u32,
    /// Bounded UTF-8 JSON. No payload on cancellation.
    pub payload: Bytes,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CallbackV1 {
    pub header: Header,
    /// Core templates set this to null. Bind a copy to the open session.
    pub context: *mut c_void,
    pub methods: *const CallbackMethodV1,
    pub count: usize,
    pub callback: Option<unsafe extern "C" fn(*mut c_void, *const CallbackMessageV1) -> Status>,
}

impl CallbackV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };

    /// # Safety
    /// Method storage and referenced names must be readable through validation.
    pub unsafe fn validate(&self) -> Result<(), Status> {
        if self.header.version != 1
            || self.header.size < Self::HEADER.size
            || self.callback.is_none()
        {
            return Err(INVALID_ARGUMENT);
        }
        let methods =
            unsafe { crate::borrowed_array(self.methods, self.count, CALLBACK_MAX_METHODS) }?;
        let mut keys = std::collections::BTreeSet::new();
        for method in methods {
            let key = unsafe { method.name.text(128) }?;
            if key.is_empty() || method.version == 0 || !keys.insert((key, method.version)) {
                return Err(INVALID_ARGUMENT);
            }
        }
        Ok(())
    }
}

impl CallbackMessageV1 {
    /// # Safety
    /// Payload must be readable for its declared length during this call.
    pub unsafe fn check(
        &self,
        session: u64,
        epoch: u64,
        methods: &[CallbackMethodV1],
    ) -> Result<(), Status> {
        if self.session_epoch != session || self.context_epoch != epoch {
            return Err(STALE_CONTEXT);
        }
        if session == 0
            || epoch == 0
            || self.id == 0
            || self.parent == self.id
            || self.reserved != 0
        {
            return Err(INVALID_ARGUMENT);
        }
        match self.kind {
            CALLBACK_CALL if self.status == crate::OK => {
                let m = methods.get(self.method as usize).ok_or(UNSUPPORTED)?;
                if self.parent != 0 && m.flags & CALLBACK_PURE == 0 {
                    return Err(crate::INVALID_STATE);
                }
            }
            CALLBACK_RETURN => {}
            CALLBACK_CANCEL if self.payload.len == 0 => return Ok(()),
            _ => return Err(INVALID_ARGUMENT),
        }
        unsafe { self.payload.text(CALLBACK_MAX_BYTES) }?;
        Ok(())
    }
}

impl CallbackV1 {
    /// # Safety
    /// The host must keep the endpoint and method names live until close.
    pub unsafe fn from_request(request: &crate::OpenRequest) -> Result<Option<Self>, Status> {
        let Some(ptr) = (unsafe { request.service::<Self>(CALLBACK_EXTENSION, 1) })? else {
            return Ok(None);
        };
        let table = unsafe { *ptr };
        unsafe { table.validate()? };
        Ok(Some(table))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    unsafe extern "C" fn receive(_: *mut c_void, _: *const CallbackMessageV1) -> Status {
        crate::OK
    }
    #[test]
    fn reject_nested_actions_and_obsolete_replies() {
        let methods = [
            CallbackMethodV1::new(b"can_save", 1, CALLBACK_PURE),
            CallbackMethodV1::new(b"open_save_menu", 1, 0),
        ];
        let mut msg = CallbackMessageV1 {
            session_epoch: 42,
            context_epoch: 1,
            id: 2,
            parent: 1,
            kind: CALLBACK_CALL,
            method: 0,
            status: 0,
            reserved: 0,
            payload: Bytes::from_static(b"{}"),
        };
        let check = |m: &CallbackMessageV1| unsafe { m.check(42, 1, &methods) };
        assert_eq!(check(&msg), Ok(()));
        msg.method = 1;
        assert_eq!(check(&msg), Err(crate::INVALID_STATE));
        msg.parent = 0;
        assert_eq!(check(&msg), Ok(()));
        msg.kind = CALLBACK_RETURN;
        msg.context_epoch = 2;
        assert_eq!(check(&msg), Err(STALE_CONTEXT));
        msg.context_epoch = 1;
        msg.payload.len = CALLBACK_MAX_BYTES + 1;
        assert_eq!(check(&msg), Err(INVALID_ARGUMENT));
    }

    #[test]
    fn reject_duplicate_method_versions() {
        let methods = [CallbackMethodV1::new(b"method", 1, 0); 2];
        let mut t = CallbackV1 {
            header: CallbackV1::HEADER,
            context: std::ptr::null_mut(),
            methods: methods.as_ptr(),
            count: 2,
            callback: Some(receive),
        };
        assert_eq!(unsafe { t.validate() }, Err(INVALID_ARGUMENT));
        t.count = 1;
        assert_eq!(unsafe { t.validate() }, Ok(()));
    }
}
