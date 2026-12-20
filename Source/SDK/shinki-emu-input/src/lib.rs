//! Shared virtual controls and game contact recognition. No windowing dependencies.
pub use shinki_emu_abi::input::*;
mod game;
pub use game::*;
pub fn swipe_up(start: f32, end: f32) -> bool {
    start - end > 36.0
}
/// Fan-in for keyboard, controller and virtual inputs. A release follows the
/// binding captured on press even when the user has remapped it since then.
pub struct KeyHolds<S, K>(Vec<(S, K)>);
impl<S, K> Default for KeyHolds<S, K> {
    fn default() -> Self {
        Self(Vec::new())
    }
}
impl<S: PartialEq, K: Copy + PartialEq> KeyHolds<S, K> {
    pub fn transition(&mut self, source: S, key: K, pressed: bool) -> Option<K> {
        let index = self.0.iter().position(|(s, _)| s == &source);
        if pressed {
            if index.is_some() {
                return None;
            }
            let held = self.0.iter().any(|(_, k)| *k == key);
            self.0.push((source, key));
            (!held).then_some(key)
        } else {
            let (_, target) = self.0.swap_remove(index?);
            (!self.0.iter().any(|(_, k)| *k == target)).then_some(target)
        }
    }
    pub fn clear(&mut self) {
        self.0.clear()
    }
    pub fn targets(&self) -> Vec<K> {
        let mut out = Vec::new();
        for (_, key) in &self.0 {
            if !out.contains(key) {
                out.push(*key)
            }
        }
        out
    }
}
#[test]
fn releasing_one_source_keeps_the_other_held() {
    let mut h = KeyHolds::default();
    assert_eq!(h.transition("physical", 1, true), Some(1));
    assert_eq!(h.transition("virtual", 1, true), None);
    assert_eq!(h.transition("virtual", 2, true), None);
    assert_eq!(h.transition("physical", 1, false), None);
    assert_eq!(h.transition("virtual", 2, false), Some(1));
    assert!(h.targets().is_empty());
}

/// A contact remains bound to its starting control until release or cancellation.
#[derive(Default)]
pub struct ContactRouter {
    contacts: std::collections::HashMap<(usize, i32), (String, f32)>,
}
#[derive(Debug, PartialEq)]
pub enum TouchOutput {
    Key(String, bool),
    Stick(f32, f32),
    Menu,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Phase {
    Down,
    Move,
    Up,
    Cancel,
}

impl ContactRouter {
    pub fn reset(&mut self) -> Vec<TouchOutput> {
        let ids: Vec<_> = self.contacts.keys().copied().collect();
        ids.into_iter()
            .filter_map(|id| self.route(id, Phase::Cancel, "", 0., 0., 1.))
            .collect()
    }
    /// x/y are local logical pixels. One finger owns each analog stick.
    pub fn route(
        &mut self,
        id: (usize, i32),
        phase: Phase,
        command: &str,
        x: f32,
        y: f32,
        size: f32,
    ) -> Option<TouchOutput> {
        if phase == Phase::Down {
            if command.is_empty() || self.contacts.contains_key(&id) {
                return None;
            }
            if command == "stick.left" && self.contacts.values().any(|(c, _)| c == command) {
                return None;
            }
            self.contacts.insert(id, (command.into(), y));
        }
        let (target, start) = self.contacts.get(&id)?.clone();
        let end = matches!(phase, Phase::Up | Phase::Cancel);
        if end {
            self.contacts.remove(&id);
        }
        match target.as_str() {
            "gesture.menu" => {
                (phase == Phase::Up && swipe_up(start, y)).then_some(TouchOutput::Menu)
            }
            "stick.left" if end => Some(TouchOutput::Stick(0., 0.)),
            "stick.left" if size > 0. && x.is_finite() && y.is_finite() => {
                let (x, y) = ((x / size - 0.5) * 2.5, (y / size - 0.5) * 2.5);
                let scale = x.hypot(y).max(1.);
                Some(TouchOutput::Stick(x / scale, y / scale))
            }
            "stick.left" => None,
            _ if phase == Phase::Move => None,
            _ => Some(TouchOutput::Key(
                format!("touch.{}.{}:{}", id.0, id.1, target),
                !end,
            )),
        }
    }
}
#[test]
fn simultaneous_axis_buttons_and_cancellation() {
    use Phase::*;
    use TouchOutput::*;
    let mut c = ContactRouter::default();
    assert!(
        matches!(c.route((1,8),Down,"stick.left",70.,50.,100.),Some(Stick(x,0.)) if (x-0.5).abs()<0.0001)
    );
    assert_eq!(
        c.route((2, 3), Down, "x", 0., 0., 60.),
        Some(Key("touch.2.3:x".into(), true))
    );
    assert_eq!(
        c.route((3, 7), Down, "y", 0., 0., 60.),
        Some(Key("touch.3.7:y".into(), true))
    );
    assert_eq!(
        c.route((2, 3), Up, "gesture.menu", 0., -60., 60.),
        Some(Key("touch.2.3:x".into(), false))
    );
    assert_eq!(
        c.route((1, 8), Move, "x", 150., 50., 100.),
        Some(Stick(1., 0.))
    );
    let releases = c.reset();
    assert!(releases.contains(&Stick(0., 0.)));
    assert!(releases.contains(&Key("touch.3.7:y".into(), false)));
    assert!(c.reset().is_empty());
    c.route((0, 4), Down, "gesture.menu", 10., 50., 60.);
    assert_eq!(c.route((0, 4), Cancel, "", 10., 0., 60.), None);
    c.route((0, 4), Down, "gesture.menu", 10., 50., 60.);
    assert_eq!(c.route((0, 4), Up, "", 10., 0., 60.), Some(Menu));
}
