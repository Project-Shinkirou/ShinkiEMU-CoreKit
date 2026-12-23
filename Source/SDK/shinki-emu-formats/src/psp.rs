//! PSP conventions shared by native cores. Engines own title detection and action mapping.
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
pub const SCREEN_SIZE: (usize, usize) = (480, 272);
pub fn usrdir(root: &Path, mut matches: impl FnMut(&Path) -> bool) -> Option<PathBuf> {
    [
        root.to_owned(),
        root.join("USRDIR"),
        root.join("PSP_GAME/USRDIR"),
    ]
    .into_iter()
    .find(|p| matches(p))
}
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Select = 1,
    Start = 8,
    Up = 16,
    Right = 32,
    Down = 64,
    Left = 128,
    L = 256,
    R = 512,
    Triangle = 4096,
    Circle = 8192,
    Cross = 16384,
    Square = 32768,
}
/// Optional desktop bindings. Games can supply their own mapping.
pub fn keyboard(key: &str) -> Option<Button> {
    use Button::*;
    Some(match key {
        "Enter" | "NumpadEnter" => Circle,
        "Escape" => Cross,
        "ArrowLeft" => Left,
        "ArrowRight" => Right,
        "ArrowUp" => Up,
        "ArrowDown" => Down,
        "PageUp" => L,
        "PageDown" => R,
        "F4" => Start,
        _ => return None,
    })
}
#[derive(Default, Debug, Clone, Copy)]
pub struct Pad {
    pub held: u32,
    pub pressed: u32,
    pub released: u32,
    pub analog: [i8; 2],
}
impl Pad {
    pub fn update(&mut self, held: u32, analog: [i8; 2]) {
        self.pressed = held & !self.held;
        self.released = self.held & !held;
        self.held = held;
        self.analog = analog;
    }
    pub fn clear(&mut self) {
        self.update(0, [0; 2]);
    }
}
/// Starts paused. Time spent suspended does not advance the wrapping counter.
#[derive(Default)]
pub struct FrameClock<const HZ: u32> {
    since: Option<Instant>,
    elapsed: Duration,
}
impl<const HZ: u32> FrameClock<HZ> {
    pub fn restart(&mut self) {
        self.since = Some(Instant::now());
        self.elapsed = Duration::ZERO;
    }
    pub fn freeze(&mut self, paused: bool) {
        if paused {
            if let Some(start) = self.since.take() {
                self.elapsed += start.elapsed();
            }
        } else {
            self.since.get_or_insert_with(Instant::now);
        }
    }
    pub fn frames(&self) -> u32 {
        let active = self.elapsed + self.since.map_or(Duration::ZERO, |s| s.elapsed());
        (active.as_nanos() * u128::from(HZ) / 1_000_000_000) as u32
    }
}
#[path = "boot.rs"]
pub mod boot;
