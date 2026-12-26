use crate::{
    Bytes, ConfigEntry, ConfigField, Diagnostics, Error, Extent, FrameIdentity, FrameSurface,
    Header, HostServices, INVALID_ARGUMENT, Session, Status, SurfaceInfo, UNSUPPORTED,
};
use std::ffi::c_void;

pub const CAP_CPU_SURFACE: &[u8] = b"shinki.emu.cpu_surface";
/// Behavior v1: the core can publish external captions. This is distinct from
/// negotiating the host caption service or requesting in-game text replacement.
pub const CAP_CAPTION_OUTPUT: &[u8] = b"shinki.emu.caption_output";
pub const CAP_TEXT_HOOK: &[u8] = b"shinki.emu.text_hook";
pub const CAP_LIVE_CONFIGURATION: &[u8] = b"shinki.emu.live_configuration";
pub const CAP_RENDER_EXTENT: &[u8] = b"shinki.emu.render_extent";
pub const CAP_ASYNC_TEXT: &[u8] = b"shinki.emu.async_text";
pub const CAP_DIRECT_SURFACE: &[u8] = b"shinki.emu.direct_surface";
pub const CAP_NATIVE_SCRIPT_IDENTITY: &[u8] = b"shinki.emu.native_script_identity";
pub const CAP_CONFIGURED_FONT_PRIORITY: &[u8] = b"shinki.emu.configured_font_priority";
pub const CAP_NATIVE_EMBEDDED_TEXT: &[u8] = b"shinki.emu.native_embedded_text";
pub const CAP_NATIVE_NAME_RESOURCES: &[u8] = b"shinki.emu.native_name_resources";
pub const CAP_AUTHORED_GALLERY_CLIP: &[u8] = b"shinki.emu.authored_gallery_clip";
pub const MAX_DISPLAY_NAME_BYTES: usize = 64;
pub const MAX_RENDER_EXTENT: u32 = 16384;
pub const RENDER_PRESERVE_ASPECT: u32 = 1;

/// Render extents a core accepts in `OpenRequest.render_extent`. All members
/// are zero unless the descriptor declares `CAP_RENDER_EXTENT`. A zero
/// `default` means the core's native raster size.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RenderExtentSupport {
    pub min: Extent,
    pub max: Extent,
    pub default: Extent,
    pub flags: u32,
    pub reserved: u32,
}
impl RenderExtentSupport {
    pub fn validate(&self, supports_render: bool) -> Result<(), Status> {
        if !supports_render {
            return if *self == Self::default() {
                Ok(())
            } else {
                Err(UNSUPPORTED)
            };
        }
        let axes = [
            (self.min.width, self.max.width, self.default.width),
            (self.min.height, self.max.height, self.default.height),
        ];
        let native_default = self.default == Extent::default();
        if self.flags & !RENDER_PRESERVE_ASPECT != 0
            || self.reserved != 0
            || axes.iter().any(|&(min, max, default)| {
                min == 0
                    || min > max
                    || max > MAX_RENDER_EXTENT
                    || (!native_default && !(min..=max).contains(&default))
            })
        {
            return Err(UNSUPPORTED);
        }
        Ok(())
    }
    /// Checks an `OpenRequest.render_extent` against a validated declaration.
    /// 0x0 always selects the core default.
    pub fn validate_request(&self, supports_render: bool, requested: Extent) -> Result<(), Status> {
        if requested == Extent::default() {
            return Ok(());
        }
        if !supports_render
            || !(self.min.width..=self.max.width).contains(&requested.width)
            || !(self.min.height..=self.max.height).contains(&requested.height)
        {
            return Err(INVALID_ARGUMENT);
        }
        Ok(())
    }
}

/// `display_name` is the emulator name and `family_name` the engine name shown
/// to users; both are 1..=64 UTF-8 bytes without control characters.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct Descriptor {
    pub header: Header,
    pub family_id: Bytes,
    pub plugin_id: Bytes,
    pub version: Bytes,
    pub behavior: Option<unsafe extern "C" fn(Bytes, u32) -> Status>,
    pub formats: *const Bytes,
    pub format_count: usize,
    pub configuration: *const ConfigField,
    pub configuration_count: usize,
    pub display_name: Bytes,
    pub family_name: Bytes,
    pub render: RenderExtentSupport,
}
impl Descriptor {
    /// Validates header, capabilities, display names and render declaration.
    /// Configuration is validated separately by `validate_config`.
    /// # Safety
    /// Name spans must be readable and immutable during the call.
    pub unsafe fn validate(&self) -> Result<(), Status> {
        if !self.header.accepts::<Self>() || self.behavior.is_none() {
            return Err(INVALID_ARGUMENT);
        }
        let has = |name| unsafe { self.supports(name, 1) };
        if !(has(CAP_CPU_SURFACE)? || has(CAP_DIRECT_SURFACE)?)
            || (has(CAP_ASYNC_TEXT)? && !has(CAP_TEXT_HOOK)?)
        {
            return Err(UNSUPPORTED);
        }
        for name in [self.display_name, self.family_name] {
            let text = unsafe { name.text(MAX_DISPLAY_NAME_BYTES)? };
            if text.is_empty() || text.chars().any(char::is_control) {
                return Err(INVALID_ARGUMENT);
            }
        }
        self.render.validate(has(CAP_RENDER_EXTENT)?)
    }
}
/// Probe strings borrow module storage until the next ordinary module call.
/// Manager copies bounded metadata before making that call. NO_MATCH is normal.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct ProbeResult {
    pub game_id: Bytes,
    pub format: Bytes,
    pub confidence_permyriad: u32,
    pub reserved: u32,
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct WindowState {
    pub drawable_width: u32,
    pub drawable_height: u32,
    pub scale_factor: f64,
    pub focused: u32,
    pub suspended: u32,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct OpenRequest {
    pub header: Header,
    pub game_path: Bytes,
    pub session_epoch: u64,
    pub configuration: *const ConfigEntry,
    pub configuration_count: usize,
    pub window: WindowState,
    pub host: HostServices,
    /// Opaque owner from the negotiated module-owner extension, or null when
    /// the core has no cross-session owner extension.
    pub module_owner: crate::ModuleOwner,
    /// 0x0 selects the core default. Nonzero values require
    /// `CAP_RENDER_EXTENT` and must lie within the declared min/max; otherwise
    /// open fails with INVALID_ARGUMENT.
    pub render_extent: Extent,
    /// Borrowed for open only. Copy retained service tables before returning.
    pub services: *const ServiceEntry,
    pub service_count: usize,
}

pub const MAX_HOST_DIRECTORY_BYTES: usize = 32768;
pub const TEXT_ASYNC_SERVICE: &[u8] = b"shinki.emu.async_text";
pub const GPU_SCENE_SERVICE: &[u8] = b"shinki.emu.gpu_scene";
pub const DIRECTORIES_SERVICE: &[u8] = b"shinki.emu.directories";
#[repr(C)]
#[derive(Clone, Copy)]
pub struct HostDirectoriesV1 {
    pub cache_directory: Bytes,
    pub data_directory: Bytes,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ServiceEntry {
    pub name: Bytes,
    pub version: u32,
    pub size: u32,
    pub table: *const c_void,
}
impl ServiceEntry {
    pub fn new<T>(name: &'static [u8], version: u32, table: &T) -> Self {
        Self {
            name: Bytes::new(name),
            version,
            size: size_of::<T>() as u32,
            table: std::ptr::from_ref(table).cast(),
        }
    }
}
impl OpenRequest {
    /// # Safety
    /// Entry names and service tables must be readable and match their named C contracts.
    pub unsafe fn service<T>(&self, name: &[u8], version: u32) -> Result<Option<*const T>, Status> {
        if !self.header.accepts::<Self>() {
            return Err(INVALID_ARGUMENT);
        }
        let entries =
            unsafe { crate::borrowed_array(self.services, self.service_count, usize::MAX) }?;
        unsafe { crate::query_name(Bytes::new(name), version)? };
        let mut found = None;
        let mut known = false;
        for e in entries {
            if unsafe { crate::query_name(e.name, e.version)? } != name {
                continue;
            }
            known = true;
            if e.version == version {
                let ptr = e.table.cast::<T>();
                if found.is_some()
                    || ptr.is_null()
                    || !ptr.is_aligned()
                    || (e.size as usize) < size_of::<T>()
                {
                    return Err(INVALID_ARGUMENT);
                }
                found = Some(ptr);
            }
        }
        if known && found.is_none() {
            return Err(crate::INCOMPATIBLE);
        }
        Ok(found)
    }
    /// # Safety
    /// The service list must obey the open contract.
    pub unsafe fn async_text(&self) -> Result<Option<crate::AsyncTextServiceV1>, Status> {
        let Some(ptr) =
            (unsafe { self.service::<crate::AsyncTextServiceV1>(TEXT_ASYNC_SERVICE, 1) })?
        else {
            return Ok(None);
        };
        let svc = unsafe { *ptr };
        if !svc.validate() {
            return Err(INVALID_ARGUMENT);
        }
        Ok(Some(svc))
    }
}
/// Optional cooperative scheduler. Time is monotonic in nanoseconds. Only
/// this call advances a cooperative VM. Autonomous cores omit the extension.
pub const COOPERATIVE_PUMP_EXTENSION: &[u8] = b"shinki.emu.cooperative_pump";
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CooperativePumpV1 {
    pub header: Header,
    pub advance:
        Option<unsafe extern "C" fn(Session, u64, *mut FrameIdentity, *mut Error) -> Status>,
}
impl CooperativePumpV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };
    pub fn validate(&self) -> Result<(), Status> {
        if self.header.version != 1
            || self.header.size < Self::HEADER.size
            || self.advance.is_none()
        {
            Err(UNSUPPORTED)
        } else {
            Ok(())
        }
    }
}
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct OpenResult {
    pub session: Session,
    pub context_epoch: u64,
    pub output_epoch: u64,
    pub surface: SurfaceInfo,
}
pub const INPUT_KEY: u32 = 1;
pub const INPUT_POINTER_MOVE: u32 = 2;
pub const INPUT_POINTER_BUTTON: u32 = 3;
pub const INPUT_WHEEL: u32 = 4;
pub const INPUT_WINDOW: u32 = 5;
pub const INPUT_POINTER_CANCEL: u32 = 6;
pub const INPUT_POINTER_CANCEL_EXTENSION: &[u8] = b"shinki.emu.input_pointer_cancel";
pub const INPUT_POINTER_CANCEL_VERSION: u32 = 1;
/// Pointer coordinates are pixels in `displayed` frame, not window or logical
/// stage coordinates. Core applies its own frame-to-game/UI mapping once.
/// Physical keys use winit code names (KeyA, Digit1, Equal, Backquote, Enter).
/// Logical keys contain actual UTF-8 characters or named keys (Enter, Escape),
/// never Debug wrappers/control characters. A committed text insertion uses
/// INPUT_KEY with an empty physical key and UTF-8 logical text (up to 32 KiB),
/// pressed=1 and repeat=0. Wheel x/y are fractional line detents, not pixels.
/// pressed/repeat and window booleans are exactly 0 or 1.
/// A core exposing `shinki.emu.input_pointer_cancel` version 1 returns a
/// `Header` using ABI v4. `INPUT_POINTER_CANCEL` clears the held `button`
/// without completing a click. If the frame is unavailable, use the last
/// accepted point. The host sends it only after negotiation; pressed and
/// repeat are zero.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct InputEvent {
    pub kind: u32,
    pub pressed: u32,
    pub repeat: u32,
    pub button: u32,
    pub physical_key: Bytes,
    pub logical_key: Bytes,
    pub x: f64,
    pub y: f64,
    pub displayed: FrameIdentity,
    pub window: WindowState,
}
pub const BUTTON_PRIMARY: u32 = 1;
pub const BUTTON_SECONDARY: u32 = 2;
pub const BUTTON_MIDDLE: u32 = 3;
pub const CONTROL_PAUSE: u32 = 1;
pub const CONTROL_RESUME: u32 = 2;
pub const CONTROL_RETRY: u32 = 3;
pub const SESSION_RUNNING: u32 = 1;
pub const SESSION_PAUSED: u32 = 2;
pub const SESSION_WAITING: u32 = 3;
pub const SESSION_FAILED: u32 = 4;
pub const SESSION_FINISHED: u32 = 5;
/// Only a retained, retry-safe operation may set this flag in SESSION_FAILED.
/// Panic and fatal native failures leave it clear; Host offers End only.
pub const SESSION_CAN_RETRY: u32 = 1;
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct SessionState {
    pub state: u32,
    pub flags: u32,
    pub context_epoch: u64,
    pub output_epoch: u64,
    pub error: Error,
}
impl SessionState {
    pub fn validate(&self) -> Result<(), Status> {
        if !matches!(
            self.state,
            SESSION_RUNNING | SESSION_PAUSED | SESSION_WAITING | SESSION_FAILED | SESSION_FINISHED
        ) || self.flags & !SESSION_CAN_RETRY != 0
            || (self.flags != 0 && self.state != SESSION_FAILED)
            || self.context_epoch == 0
            || self.output_epoch == 0
            || self.error.code_len as usize > self.error.code.len()
            || self.error.message_len as usize > self.error.message.len()
            || (self.state == SESSION_FAILED && self.error.code_len == 0)
        {
            return Err(crate::INVALID_ARGUMENT);
        }
        std::str::from_utf8(&self.error.code[..self.error.code_len as usize])
            .map_err(|_| crate::INVALID_ARGUMENT)?;
        std::str::from_utf8(&self.error.message[..self.error.message_len as usize])
            .map_err(|_| crate::INVALID_ARGUMENT)?;
        Ok(())
    }
}

/// Distinguishes this contract from earlier experimental tables using version 4.
pub const CORE_LAYOUT: u64 = 0x53484b4900040002;

pub const DIAGNOSTICS_EXTENSION: &[u8] = b"shinki.emu.diagnostics";

#[repr(C)]
#[derive(Clone, Copy)]
pub struct DiagnosticsSinkV1 {
    pub header: Header,
    pub initialize: Option<unsafe extern "C" fn(*const Diagnostics, *mut Error) -> Status>,
}
impl DiagnosticsSinkV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };
}

pub const PROBE_EXTENSION: &[u8] = b"shinki.emu.probe";

#[repr(C)]
#[derive(Clone, Copy)]
pub struct ProbeV1 {
    pub header: Header,
    pub probe: Option<unsafe extern "C" fn(Bytes, *mut ProbeResult, *mut Error) -> Status>,
}
impl ProbeV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };
}

pub const SESSION_CONTROL_EXTENSION: &[u8] = b"shinki.emu.session_control";

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SessionControlV1 {
    pub header: Header,
    pub control: Option<unsafe extern "C" fn(Session, u32, *mut Error) -> Status>,
}
impl SessionControlV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };
}

pub const CPU_FRAME_EXTENSION: &[u8] = b"shinki.emu.cpu_frame";

#[repr(C)]
#[derive(Clone, Copy)]
pub struct CpuFrameV1 {
    pub header: Header,
    pub frame: Option<
        unsafe extern "C" fn(Session, FrameIdentity, *mut FrameSurface, *mut Error) -> Status,
    >,
}
impl CpuFrameV1 {
    pub const HEADER: Header = Header {
        size: std::mem::size_of::<Self>() as u32,
        version: 1,
    };
}

/// Producer convenience for the standard, independently negotiated tables.
/// Fields without a handler are not advertised. Only a pointer to the selected
/// C table crosses the boundary; the aggregate is private to the producer.
pub struct StandardExtensions {
    pub diagnostics: DiagnosticsSinkV1,
    pub probe: ProbeV1,
    pub control: SessionControlV1,
    pub frame: CpuFrameV1,
}
impl StandardExtensions {
    pub fn resolve(&'static self, name: &[u8], version: u32) -> Option<*const c_void> {
        if version != 1 {
            return None;
        }
        match name {
            DIAGNOSTICS_EXTENSION if self.diagnostics.initialize.is_some() => {
                Some(std::ptr::from_ref(&self.diagnostics).cast())
            }
            PROBE_EXTENSION if self.probe.probe.is_some() => {
                Some(std::ptr::from_ref(&self.probe).cast())
            }
            SESSION_CONTROL_EXTENSION if self.control.control.is_some() => {
                Some(std::ptr::from_ref(&self.control).cast())
            }
            CPU_FRAME_EXTENSION if self.frame.frame.is_some() => {
                Some(std::ptr::from_ref(&self.frame).cast())
            }
            _ => None,
        }
    }
}

/// Build a static set of common services without per-core dispatch code.
#[macro_export]
macro_rules! standard_extensions {
    ($init:expr, $probe:expr, $control:expr, $frame:expr $(,)?) => {
        $crate::StandardExtensions {
            diagnostics: $crate::DiagnosticsSinkV1 {
                header: $crate::DiagnosticsSinkV1::HEADER,
                initialize: $init,
            },
            probe: $crate::ProbeV1 {
                header: $crate::ProbeV1::HEADER,
                probe: $probe,
            },
            control: $crate::SessionControlV1 {
                header: $crate::SessionControlV1::HEADER,
                control: $control,
            },
            frame: $crate::CpuFrameV1 {
                header: $crate::CpuFrameV1::HEADER,
                frame: $frame,
            },
        }
    };
}

/// Ordinary calls are serialized by the Host. The core schedules itself; no
/// elapsed time or advance callback exists. Session panic poisons gameplay but
/// cancel/close must still perform all reachable cleanup. `close` consumes the
/// handle on every outcome and returns only after all workers and callbacks end.
/// A failed `open` leaves a null session and performs the same cleanup itself.
/// Before close, Host prevents new cancel calls and waits for in-flight cancel
/// calls to return. No call may use the consumed handle during or after close.
/// Host publishes a successful open handle under the same synchronization as
/// cancellation; if cancellation won, it cancels/closes instead of publishing.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct CoreApi {
    pub header: Header,
    pub layout: u64,
    pub describe: Option<unsafe extern "C" fn(*mut Descriptor, *mut Error) -> Status>,
    pub open:
        Option<unsafe extern "C" fn(*const OpenRequest, *mut OpenResult, *mut Error) -> Status>,
    pub input:
        Option<unsafe extern "C" fn(Session, *const InputEvent, usize, *mut Error) -> Status>,
    pub state: Option<unsafe extern "C" fn(Session, *mut SessionState, *mut Error) -> Status>,
    pub cancel: Option<unsafe extern "C" fn(Session)>,
    pub close: Option<unsafe extern "C" fn(Session, *mut Error) -> Status>,
    /// Returns a library-lifetime versioned C table, or UNSUPPORTED with null
    /// output. Backend protocols are defined only with a real implementation.
    pub extension: Option<unsafe extern "C" fn(Bytes, u32, *mut *const c_void) -> Status>,
}
impl CoreApi {
    pub fn validate(&self) -> Result<(), Status> {
        if !self.header.accepts::<Self>()
            || self.layout != CORE_LAYOUT
            || self.describe.is_none()
            || self.open.is_none()
            || self.input.is_none()
            || self.state.is_none()
            || self.cancel.is_none()
            || self.close.is_none()
            || self.extension.is_none()
        {
            return Err(crate::UNSUPPORTED);
        }
        Ok(())
    }
}
/// Query writes null on unsupported version, otherwise returns one immutable
/// module table. It performs no IO, starts no workers and installs no logger.
pub type Query = unsafe extern "C" fn(u32, *mut *const CoreApi) -> Status;

/// Host-owned file trees. Paths are relative UTF-8 within a granted root.
/// Enumeration returns one child at a time. CAPACITY reports the required length.
/// A successful write means accepted. Hosts must flush pending writes before close.
pub const FILE_TREE_SERVICE: &[u8] = b"shinki.emu.file_tree";
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FileTreeV1 {
    pub header: Header,
    pub context: *mut c_void,
    pub entry: Option<
        unsafe extern "C" fn(
            *mut c_void,
            Bytes,
            u32,
            *mut u8,
            usize,
            *mut usize,
            *mut u64,
            *mut u32,
        ) -> Status,
    >,
    pub read_at:
        Option<unsafe extern "C" fn(*mut c_void, Bytes, u64, *mut u8, usize, *mut usize) -> Status>,
    pub write: Option<unsafe extern "C" fn(*mut c_void, Bytes, Bytes) -> Status>,
    pub remove: Option<unsafe extern "C" fn(*mut c_void, Bytes) -> Status>,
    pub rename: Option<unsafe extern "C" fn(*mut c_void, Bytes, Bytes) -> Status>,
    pub mkdir: Option<unsafe extern "C" fn(*mut c_void, Bytes) -> Status>,
    pub flush: Option<unsafe extern "C" fn(*mut c_void) -> Status>,
}
pub const FILE_COMMIT_SERVICE: &[u8] = b"shinki.emu.file_commit";

/// Optional session-scoped single-file replacement. Copy during open. Call on the
/// session thread only. Submit copies path and payload before returning OK.
/// Use increasing nonzero IDs, one outstanding request. Poll until not PENDING;
/// a terminal poll consumes the result. OK confirms the host transaction for
/// one complete file. No fsync, multi-file transaction or rollback on error.
/// Cancel returns OK only if dispatch was prevented (poll yields CANCELLED).
/// Otherwise keep polling. Closing abandons observation of dispatched work.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FileCommitV1 {
    pub header: Header,
    pub context: *mut c_void,
    pub submit: Option<unsafe extern "C" fn(*mut c_void, u32, Bytes, Bytes) -> Status>,
    pub poll: Option<unsafe extern "C" fn(*mut c_void, u32) -> Status>,
    pub cancel: Option<unsafe extern "C" fn(*mut c_void, u32) -> Status>,
}

impl FileCommitV1 {
    /// # Safety
    /// The request and declared service entries must be readable during open.
    pub unsafe fn from_request(request: *const OpenRequest) -> Result<Option<Self>, Status> {
        if request.is_null() || !request.is_aligned() {
            return Err(INVALID_ARGUMENT);
        }
        let Some(p) = (unsafe { (*request).service::<Self>(FILE_COMMIT_SERVICE, 1) })? else {
            return Ok(None);
        };
        let h = unsafe { (*p).header };
        if h.version != 1 || (h.size as usize) < size_of::<Self>() {
            return Err(INVALID_ARGUMENT);
        }
        let table = unsafe { *p };
        if table.submit.is_none() || table.poll.is_none() || table.cancel.is_none() {
            return Err(INVALID_ARGUMENT);
        }
        Ok(Some(table))
    }
}

#[test]
fn file_commit_is_optional_and_rejects_incomplete_tables() {
    let mut req: OpenRequest = unsafe { std::mem::zeroed() };
    req.header = Header::of::<OpenRequest>();
    assert!(unsafe { FileCommitV1::from_request(&req) }.unwrap().is_none());
    let mut table: FileCommitV1 = unsafe { std::mem::zeroed() };
    table.header = Header {
        size: size_of::<FileCommitV1>() as u32,
        version: 1,
    };
    let entry = crate::ServiceEntry::new(FILE_COMMIT_SERVICE, 1, &table);
    req.services = &entry;
    req.service_count = 1;
    assert_eq!(
        unsafe { FileCommitV1::from_request(&req) }.err(),
        Some(INVALID_ARGUMENT)
    );
}

impl FileTreeV1 {
    /// Copy the optional session tree. Individual mutations may return UNSUPPORTED.
    /// The context expires when close returns or open fails.
    /// # Safety
    /// The request and all declared service entries must be readable during open.
    pub unsafe fn from_request(request: *const OpenRequest) -> Result<Option<Self>, Status> {
        if request.is_null() || !request.is_aligned() {
            return Err(INVALID_ARGUMENT);
        }
        let Some(p) = (unsafe { (*request).service::<Self>(FILE_TREE_SERVICE, 1) })? else {
            return Ok(None);
        };
        let h = unsafe { (*p).header };
        if h.version != 1 || (h.size as usize) < size_of::<Self>() {
            return Err(INVALID_ARGUMENT);
        }
        let table = unsafe { *p };
        if table.entry.is_none() || table.read_at.is_none() {
            return Err(INVALID_ARGUMENT);
        }
        Ok(Some(table))
    }
}

#[test]
fn file_tree_rejects_incomplete_tables() {
    let mut req: OpenRequest = unsafe { std::mem::zeroed() };
    req.header = Header::of::<OpenRequest>();
    assert!(unsafe { FileTreeV1::from_request(&req) }.unwrap().is_none());
    let mut table: FileTreeV1 = unsafe { std::mem::zeroed() };
    table.header = Header {
        size: size_of::<FileTreeV1>() as u32,
        version: 1,
    };
    let entry = crate::ServiceEntry::new(FILE_TREE_SERVICE, 1, &table);
    req.services = &entry;
    req.service_count = 1;
    assert_eq!(
        unsafe { FileTreeV1::from_request(&req) }.err(),
        Some(INVALID_ARGUMENT)
    );
}

/// Read the immutable, module-owned dispatch table. No virtual machine runs here.
/// # Safety
/// The query and returned table must remain valid until the module is unloaded.
pub unsafe fn query_core(query: Query) -> Result<CoreApi, Status> {
    let mut table = std::ptr::null();
    let status = unsafe { query(crate::ABI_VERSION, &mut table) };
    if status != crate::OK {
        return Err(status);
    }
    if table.is_null() || !table.is_aligned() || !unsafe { (*table).header.accepts::<CoreApi>() } {
        return Err(UNSUPPORTED);
    }
    let api = unsafe { *table };
    api.validate()?;
    Ok(api)
}
impl CoreApi {
    /// Read an optional, module-lifetime extension with a Header prefix.
    /// # Safety
    /// The name must identify a C table of type T, with readable immutable storage.
    pub unsafe fn table<T: Copy>(
        &self,
        name: &[u8],
        expected: Header,
    ) -> Result<Option<T>, Status> {
        unsafe { crate::query_name(Bytes::new(name), expected.version)? };
        if (expected.size as usize) < size_of::<T>() {
            return Err(INVALID_ARGUMENT);
        }
        let lookup = self.extension.ok_or(INVALID_ARGUMENT)?;
        let mut raw = std::ptr::null();
        let status = unsafe { lookup(Bytes::new(name), expected.version, &mut raw) };
        if status == crate::INCOMPATIBLE && raw.is_null() {
            return Err(crate::INCOMPATIBLE);
        }
        if status == UNSUPPORTED && raw.is_null() {
            return Ok(None);
        }
        if status != crate::OK
            || raw.is_null()
            || !raw.cast::<Header>().is_aligned()
            || !raw.cast::<T>().is_aligned()
            || size_of::<T>() < size_of::<Header>()
        {
            return Err(INVALID_ARGUMENT);
        }
        let header = unsafe { *raw.cast::<Header>() };
        if header.version != expected.version
            || header.size < expected.size
            || (header.size as usize) < size_of::<T>()
        {
            return Err(INVALID_ARGUMENT);
        }
        Ok(Some(unsafe { *raw.cast::<T>() }))
    }

    /// # Safety
    /// The extension provider must return a module-lifetime table of the requested type.
    pub unsafe fn cooperative_pump(&self) -> Result<Option<CooperativePumpV1>, Status> {
        let Some(pump) = (unsafe {
            self.table::<CooperativePumpV1>(COOPERATIVE_PUMP_EXTENSION, CooperativePumpV1::HEADER)
        })?
        else {
            return Ok(None);
        };
        pump.validate()?;
        Ok(Some(pump))
    }
}
