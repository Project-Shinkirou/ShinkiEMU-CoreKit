//! Native blocking command loop. Cooperative browser drivers call their VM directly.
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError},
    time::{Duration, Instant},
};

pub struct CommandPump<C> {
    receiver: Receiver<C>,
    timeout: Duration,
    previous: Instant,
}
pub struct Tick<C> {
    /// None is a timer tick, not disconnection.
    pub command: Option<C>,
    pub elapsed_ns: u64,
}
impl<C> CommandPump<C> {
    pub fn new(receiver: Receiver<C>, timeout: Duration) -> Self {
        Self {
            receiver,
            timeout,
            previous: Instant::now(),
        }
    }
    /// Call after a long host operation or a pause, according to guest semantics.
    pub fn reset_clock(&mut self) {
        self.previous = Instant::now()
    }
    /// Returns None on cancellation or disconnect. The caller may also send
    /// a wake command to interrupt the wait before the timeout expires.
    pub fn next_tick(&mut self, mut cancelled: impl FnMut() -> bool) -> Option<Tick<C>> {
        if cancelled() {
            return None;
        }
        let command = match self.receiver.recv_timeout(self.timeout) {
            Ok(value) => Some(value),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return None,
        };
        if cancelled() {
            return None;
        }
        let now = Instant::now();
        let elapsed_ns = now
            .saturating_duration_since(self.previous)
            .as_nanos()
            .min(u128::from(u64::MAX)) as u64;
        self.previous = now;
        Some(Tick {
            command,
            elapsed_ns,
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;
    #[test]
    fn timeout_is_not_disconnect() {
        let (tx, rx) = sync_channel(1);
        let mut pump = CommandPump::new(rx, Duration::ZERO);
        assert_eq!(pump.next_tick(|| false).unwrap().command, None);
        tx.send(42).unwrap();
        assert!(pump.next_tick(|| true).is_none());
        assert_eq!(pump.next_tick(|| false).unwrap().command, Some(42));
        drop(tx);
        assert!(pump.next_tick(|| false).is_none());
    }
    #[test]
    fn cancellation_after_receive_suppresses_dispatch() {
        let (tx, rx) = sync_channel(1);
        tx.send(42).unwrap();
        let mut pump = CommandPump::new(rx, Duration::ZERO);
        let mut calls = 0;
        assert!(
            pump.next_tick(|| {
                calls += 1;
                calls == 2
            })
            .is_none()
        );
        assert_eq!(calls, 2);
    }
}
