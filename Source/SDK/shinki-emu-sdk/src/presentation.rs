//! Latest-value handoff from a native session extension to the core renderer.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use shinki_emu_abi::{Extent, FramePacingHint, INVALID_ARGUMENT, INVALID_STATE, OK, Status};

/// A display estimate stamped when the core receives it, so worker latency
/// does not shift the estimate forward.
#[derive(Clone, Copy, Debug)]
pub struct FramePacingUpdate {
    pub next_refresh: Option<Instant>,
    pub refresh_period: Duration,
    pub minimum_interval: Duration,
}

impl FramePacingUpdate {
    pub fn apply(self, pacer: &mut roukaku_media_core::FramePacer) {
        pacer.update(self.next_refresh, self.refresh_period, self.minimum_interval);
    }
}

/// The session keeps one mailbox and lets the render owner drain it without
/// holding the lock over rendering, allocation, or session calls.
#[derive(Default)]
pub struct PresentationRequests {
    pacing: Mutex<Option<FramePacingUpdate>>,
    extent: Mutex<Option<Extent>>,
}

impl PresentationRequests {
    pub fn update_pacing(&self, hint: FramePacingHint) -> Status {
        let refresh_period = Duration::from_nanos(hint.refresh_period_ns);
        let next_refresh = if refresh_period.is_zero() {
            None
        } else {
            Instant::now().checked_add(Duration::from_nanos(hint.next_refresh_in_ns))
        };
        let Ok(mut pending) = self.pacing.lock() else {
            return INVALID_STATE;
        };
        *pending = Some(FramePacingUpdate {
            next_refresh,
            refresh_period,
            minimum_interval: Duration::from_nanos(hint.minimum_interval_ns),
        });
        OK
    }

    pub fn request_extent(&self, extent: Extent) -> Status {
        if extent.width == 0 || extent.height == 0 {
            return INVALID_ARGUMENT;
        }
        let Ok(mut pending) = self.extent.lock() else {
            return INVALID_STATE;
        };
        *pending = Some(extent);
        OK
    }

    pub fn take_pacing(&self) -> Option<FramePacingUpdate> {
        self.pacing.lock().ok()?.take()
    }

    pub fn take_extent(&self) -> Option<Extent> {
        self.extent.lock().ok()?.take()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_requests_replace_old_values() {
        let requests = PresentationRequests::default();
        assert_eq!(
            requests.request_extent(Extent {
                width: 0,
                height: 720
            }),
            INVALID_ARGUMENT
        );
        assert_eq!(
            requests.request_extent(Extent {
                width: 1280,
                height: 720
            }),
            OK
        );
        assert_eq!(
            requests.request_extent(Extent {
                width: 1920,
                height: 1080
            }),
            OK
        );
        let extent = requests.take_extent().unwrap();
        assert_eq!((extent.width, extent.height), (1920, 1080));
        assert!(requests.take_extent().is_none());

        assert_eq!(
            requests.update_pacing(FramePacingHint {
                next_refresh_in_ns: 8_000_000,
                refresh_period_ns: 8_000_000,
                minimum_interval_ns: 16_666_667,
            }),
            OK
        );
        assert_eq!(requests.update_pacing(FramePacingHint::default()), OK);
        let hint = requests.take_pacing().unwrap();
        assert_eq!(hint.next_refresh, None);
        assert_eq!(hint.minimum_interval, Duration::ZERO);
        assert!(requests.take_pacing().is_none());
    }
}
