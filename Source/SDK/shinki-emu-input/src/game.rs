use super::*;
use std::collections::BTreeMap;

/// A copy of the immutable profile without process-local function pointers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Profile {
    pub mode: u32,
    pub flags: u32,
    pub tap: u32,
    pub swipe_up: u32,
}
impl From<&InputV1> for Profile {
    fn from(v: &InputV1) -> Self {
        Self {
            mode: v.mode,
            flags: v.flags,
            tap: v.tap,
            swipe_up: v.swipe_up,
        }
    }
}
impl Profile {
    pub fn touch(self) -> bool {
        self.mode != INPUT_LEGACY
    }
    pub fn back(self) -> bool {
        self.flags & HANDLE_BACK != 0
    }
    pub fn prefer_touch(self) -> bool {
        self.flags & PREFER_TOUCH != 0
    }
}
struct Track {
    start: [f32; 2],
    moved: bool,
    last: RoutedInput,
    since: u64,
}
#[derive(Default)]
pub struct GameContacts(BTreeMap<u64, Track>);
impl GameContacts {
    pub fn active(&self) -> bool {
        !self.0.is_empty()
    }
    /// Logical coordinates keep gesture thresholds independent of frame scaling.
    pub fn route(
        &mut self,
        profile: Profile,
        mut e: RoutedInput,
        pos: [f32; 2],
    ) -> Option<RoutedInput> {
        if !profile.touch()
            || !pos.iter().all(|v| v.is_finite())
            || !e.x.is_finite()
            || !e.y.is_finite()
        {
            return None;
        }
        if e.code == CONTACT_DOWN {
            if self.0.contains_key(&e.id) {
                return None;
            }
            self.0.insert(
                e.id,
                Track {
                    start: pos,
                    moved: false,
                    last: e,
                    since: e.timestamp_us,
                },
            );
        }
        let t = self.0.get_mut(&e.id)?;
        t.last = e;
        t.moved |= (pos[0] - t.start[0]).hypot(pos[1] - t.start[1]) > 12.;
        let track = if matches!(e.code, CONTACT_CANCEL | CONTACT_UP) {
            self.0.remove(&e.id)
        } else {
            None
        };
        e.kind = profile.mode;
        if profile.mode == INPUT_CONTACT {
            return Some(e);
        }
        let t = track?;
        if e.code != CONTACT_UP {
            return None;
        }
        let (gesture, action) = if swipe_up(t.start[1], pos[1]) {
            (GESTURE_SWIPE_UP, profile.swipe_up)
        } else if !t.moved && e.timestamp_us.saturating_sub(t.since) <= 500_000 {
            (GESTURE_TAP, profile.tap)
        } else {
            return None;
        };
        e.code = if profile.mode == INPUT_ACTION {
            action
        } else {
            gesture
        };
        (e.code != 0).then_some(e)
    }
    pub fn cancel(&mut self, profile: Profile, now: u64) -> impl Iterator<Item = RoutedInput> {
        std::mem::take(&mut self.0)
            .into_values()
            .filter(move |_| profile.mode == INPUT_CONTACT)
            .map(move |t| RoutedInput {
                kind: INPUT_CONTACT,
                code: CONTACT_CANCEL,
                timestamp_us: now,
                ..t.last
            })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_contacts_and_one_delivery() {
        let mut r = GameContacts::default();
        let mut p = Profile {
            mode: INPUT_CONTACT,
            ..Default::default()
        };
        let e = |id, code| RoutedInput {
            id,
            code,
            ..Default::default()
        };
        for id in [1, 2] {
            assert_eq!(r.route(p, e(id, CONTACT_DOWN), [0., 60.]).unwrap().id, id)
        }
        assert_eq!(
            r.route(p, e(1, CONTACT_UP), [0., 0.]).unwrap().kind,
            INPUT_CONTACT
        );
        assert_eq!(
            r.cancel(p, 5).collect::<Vec<_>>(),
            [RoutedInput {
                kind: INPUT_CONTACT,
                timestamp_us: 5,
                ..e(2, CONTACT_CANCEL)
            }]
        );
        assert!(r.route(p, e(2, CONTACT_UP), [0., 0.]).is_none());
        p.mode = INPUT_ACTION;
        p.swipe_up = 42;
        assert!(r.route(p, e(1, CONTACT_DOWN), [0., 60.]).is_none());
        assert_eq!(r.route(p, e(1, CONTACT_UP), [0., 0.]).unwrap().code, 42);
        p.mode = INPUT_GESTURE;
        r.route(p, e(1, CONTACT_DOWN), [0., 0.]);
        assert_eq!(
            r.route(p, e(1, CONTACT_UP), [0., 0.]).unwrap().code,
            GESTURE_TAP
        );
        r.route(p, e(1, CONTACT_DOWN), [0., 60.]);
        assert!(r.route(p, e(1, CONTACT_CANCEL), [0., 0.]).is_none());
    }
}
