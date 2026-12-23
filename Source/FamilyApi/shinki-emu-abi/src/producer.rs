//! Rust producer helpers only. No additional C symbols or layout changes.
use crate::{Bytes, CpuLease};
use std::ffi::c_void;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

unsafe extern "C" fn release_arc<T>(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: one reference was transferred by share; the consumer returns it once.
        unsafe { drop(Arc::from_raw(ptr.cast::<T>())) }
    }
}
impl CpuLease {
    /// Keep a published snapshot alive. The producer controls the number of
    /// backing slots; borrowing the same snapshot twice need not reserve two slots.
    pub fn share<T: Send + Sync + 'static>(owner: &Arc<T>, bytes: fn(&T) -> &[u8]) -> Self {
        Self {
            pixels: Bytes::new(bytes(owner)),
            owner: Arc::into_raw(owner.clone()).cast_mut().cast(),
            release: Some(release_arc::<T>),
        }
    }
    pub const fn empty() -> Self {
        Self {
            pixels: Bytes::EMPTY,
            owner: std::ptr::null_mut(),
            release: None,
        }
    }
}

struct Counted<T> {
    value: T,
    active: Arc<AtomicUsize>,
}
impl<T> Drop for Counted<T> {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
    }
}
/// Reserve one of three outstanding loans. A loan outlives the session,
/// and its release only drops immutable storage and updates the shared count.
pub fn lease_cpu<T: Clone + Send + Sync + 'static>(
    pixels: &T,
    count: &Arc<AtomicUsize>,
    bytes: fn(&T) -> &[u8],
) -> Option<CpuLease> {
    let value = pixels.clone();
    count
        .try_update(Ordering::AcqRel, Ordering::Acquire, |n| {
            if n < 3 { Some(n + 1) } else { None }
        })
        .ok()?;
    let slot = Arc::new(Counted {
        value,
        active: count.clone(),
    });
    let pixels = Bytes::new(bytes(&slot.value));
    Some(CpuLease {
        pixels,
        owner: Arc::into_raw(slot).cast_mut().cast(),
        release: Some(release_arc::<Counted<T>>),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn give_back(l: CpuLease) {
        // SAFETY: each test transfers a distinct outstanding loan exactly once.
        unsafe { (l.release.unwrap())(l.owner) };
    }
    #[test]
    fn slots_and_loans_are_different() {
        let mut frame = Arc::new(vec![12u8; 4]);
        let loans: Vec<_> = (0..5)
            .map(|_| CpuLease::share(&frame, Vec::as_slice))
            .collect();
        assert!(Arc::get_mut(&mut frame).is_none());
        let next = Arc::new(vec![34u8; 4]);
        drop(frame);
        for l in loans {
            // SAFETY: the lease retains the original four-byte frame.
            assert_eq!(unsafe { l.pixels.as_slice(4) }.unwrap(), [12; 4]);
            give_back(l);
        }
        assert_eq!(Arc::strong_count(&next), 1);
    }
    #[test]
    fn counted_limit_recovery_and_close() {
        let frame = Arc::new(vec![7u8; 4]);
        let count = Arc::new(AtomicUsize::new(0));
        let borrow = || lease_cpu(&frame, &count, |p| p.as_slice());
        let mut active: Vec<_> = (0..3).map(|_| borrow().unwrap()).collect();
        assert!(borrow().is_none());
        give_back(active.pop().unwrap());
        active.push(borrow().unwrap());
        drop(frame);
        for l in active {
            give_back(l)
        }
        assert_eq!(count.load(Ordering::Acquire), 0);
        assert!(CpuLease::empty().release.is_none());
    }
}

impl crate::WindowState {
    /// For cores that ignore the host scale and use their native raster.
    pub fn flags_valid(&self) -> bool {
        self.focused <= 1 && self.suspended <= 1
    }
    pub fn scaled_window_valid(&self) -> bool {
        self.flags_valid() && self.scale_factor.is_finite() && self.scale_factor > 0.0
    }
}
impl crate::InputEvent {
    pub fn key_flags_valid(&self) -> bool {
        self.pressed <= 1 && self.repeat <= 1
    }
}
#[test]
fn scale_is_a_separate_requirement() {
    let mut w = crate::WindowState {
        drawable_width: 0,
        drawable_height: 0,
        scale_factor: 1.0,
        focused: 1,
        suspended: 0,
    };
    assert!(w.scaled_window_valid());
    for s in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        w.scale_factor = s;
        assert!(w.flags_valid());
        assert!(!w.scaled_window_valid());
    }
    w.scale_factor = 1.;
    w.focused = 2;
    assert!(!w.flags_valid());
    assert!(!w.scaled_window_valid());
}

impl crate::FrameSurface {
    /// Assemble one snapshot without touching the VM. Generation zero denotes
    /// no output. A busy pool returns None and is retried on the next poll.
    pub fn snapshot(
        after: crate::FrameIdentity,
        identity: crate::FrameIdentity,
        info: crate::SurfaceInfo,
        timestamp_ns: u64,
        acquire: impl FnOnce() -> Option<CpuLease>,
    ) -> Self {
        let mut out = Self {
            state: crate::FRAME_PENDING,
            reserved: 0,
            identity,
            timestamp_ns,
            info,
            cpu: CpuLease::empty(),
        };
        if identity.generation != 0 {
            if after == identity {
                out.state = crate::FRAME_UNCHANGED;
            } else if let Some(cpu) = acquire() {
                out.cpu = cpu;
                out.state = crate::FRAME_READY;
            }
        }
        out
    }
}
#[test]
fn snapshot_acquires_only_new_frames() {
    use crate::*;
    let extent = Extent {
        width: 1,
        height: 1,
    };
    let info = SurfaceInfo {
        kind: SURFACE_CPU,
        pixel_format: PIXEL_RGBA8,
        color: COLOR_SRGB,
        alpha: ALPHA_OPAQUE,
        rows: ROWS_TOP_DOWN,
        logical: extent,
        raster: extent,
        stride: 4,
    };
    let mut id = FrameIdentity {
        session_epoch: 1,
        output_epoch: 1,
        generation: 0,
    };
    assert_eq!(
        FrameSurface::snapshot(id, id, info, 0, || panic!()).state,
        FRAME_PENDING
    );
    id.generation = 1;
    assert_eq!(
        FrameSurface::snapshot(id, id, info, 0, || panic!()).state,
        FRAME_UNCHANGED
    );
    let previous = FrameIdentity {
        output_epoch: 2,
        ..id
    };
    assert_eq!(
        FrameSurface::snapshot(previous, id, info, 0, || None).state,
        FRAME_PENDING
    );
    let pixels = Arc::new(vec![0u8; 4]);
    let ready = FrameSurface::snapshot(previous, id, info, 42, || {
        Some(CpuLease::share(&pixels, Vec::as_slice))
    });
    assert_eq!(ready.state, FRAME_READY);
    assert_eq!(ready.timestamp_ns, 42);
    ready.validate_cpu(1).unwrap();
    // SAFETY: the unique lease was just produced by CpuLease::share.
    drop(unsafe { CpuFrame::adopt(ready, 1) }.unwrap());
    assert_eq!(Arc::strong_count(&pixels), 1);
}
