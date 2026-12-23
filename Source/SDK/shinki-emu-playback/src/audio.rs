//! Lazy Kira output. The engine chooses loop regions, gains and retirement policy.
use kira::{
    AudioManager, AudioManagerSettings, Decibels, DefaultBackend, Tween,
    sound::static_sound::{StaticSoundData, StaticSoundHandle},
};
use std::{collections::BTreeMap, io, sync::atomic::AtomicBool};
// Apply changes to active sounds as well as newly started channels.
#[derive(Clone, Default)]
struct OutputMode(std::sync::Arc<AtomicBool>);
impl kira::effect::Effect for OutputMode {
    fn process(&mut self, input: &mut [kira::Frame], _dt: f64, _info: &kira::info::Info) {
        if self.0.load(std::sync::atomic::Ordering::Relaxed) {
            for frame in input {
                *frame = frame.as_mono();
            }
        }
    }
}

#[derive(Default)]
pub struct Channels {
    mode: OutputMode,
    output: Option<AudioManager<DefaultBackend>>,
    active: BTreeMap<usize, StaticSoundHandle>,
}
impl Channels {
    pub fn set_mono(&self, mono: bool) {
        self.mode
            .0
            .store(mono, std::sync::atomic::Ordering::Relaxed);
    }
    /// Only replace the previous sound once the backend accepts the new one.
    /// The caller owns the old handle and can fade or stop it.
    pub fn replace(
        &mut self,
        ch: usize,
        sound: StaticSoundData,
    ) -> io::Result<Option<StaticSoundHandle>> {
        if self.output.is_none() {
            let mut settings = AudioManagerSettings::default();
            settings
                .main_track_builder
                .add_built_effect(Box::new(self.mode.clone()));
            self.output = Some(
                AudioManager::new(settings)
                    .map_err(|e| io::Error::other(format!("audio backend: {e:?}")))?,
            );
        }
        let handle = self
            .output
            .as_mut()
            .unwrap()
            .play(sound)
            .map_err(io::Error::other)?;
        Ok(self.active.insert(ch, handle))
    }
    pub fn handle(&mut self, ch: usize) -> Option<&mut StaticSoundHandle> {
        self.active.get_mut(&ch)
    }
    pub fn take(&mut self, ch: usize) -> Option<StaticSoundHandle> {
        self.active.remove(&ch)
    }
    pub fn volume(&mut self, ch: usize, level: Decibels, tween: Tween) {
        if let Some(h) = self.handle(ch) {
            h.set_volume(level, tween)
        }
    }
    pub fn stop(&mut self, ch: usize, tween: Tween) {
        if let Some(mut h) = self.take(ch) {
            h.stop(tween)
        }
    }
    pub fn stop_all(&mut self, tween: Tween) {
        for (_, mut h) in std::mem::take(&mut self.active) {
            h.stop(tween)
        }
    }
    pub fn position(&self, ch: usize) -> f64 {
        self.active.get(&ch).map_or(0., StaticSoundHandle::position)
    }
    pub fn playing(&self, ch: usize) -> bool {
        self.active
            .get(&ch)
            .is_some_and(|h| h.state() != kira::sound::PlaybackState::Stopped)
    }
    pub fn pause_channel(&mut self, ch: usize, paused: bool, tween: Tween) {
        if let Some(sound) = self.active.get_mut(&ch) {
            if paused {
                sound.pause(tween)
            } else {
                sound.resume(tween)
            }
        }
    }

    pub fn pause(&mut self, paused: bool, tween: Tween) {
        for h in self.active.values_mut() {
            if paused {
                h.pause(tween)
            } else {
                h.resume(tween)
            }
        }
    }
}
