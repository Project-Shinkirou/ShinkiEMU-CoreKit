// SPDX-License-Identifier: MIT OR Apache-2.0
//! Bounded session worker. Cancellation callbacks must be nonblocking and idempotent.
use std::{
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::mpsc::{Receiver, SyncSender, TrySendError, sync_channel},
    thread::{self, JoinHandle},
};
pub struct Worker<C> {
    tx: Option<SyncSender<C>>,
    join: Option<JoinHandle<bool>>,
    cancel: Box<dyn Fn() -> C + Send + Sync>,
}
impl<C: Send + 'static> Worker<C> {
    pub fn start(
        name: &str,
        capacity: usize,
        run: impl FnOnce(Receiver<C>) -> io::Result<()> + Send + 'static,
        finish: impl FnOnce(bool) + Send + 'static,
        cancel: impl Fn() -> C + Send + Sync + 'static,
    ) -> io::Result<Self> {
        let (tx, rx) = sync_channel(capacity);
        let join = thread::Builder::new().name(name.into()).spawn(move || {
            let ok = matches!(catch_unwind(AssertUnwindSafe(|| run(rx))), Ok(Ok(())));
            finish(ok);
            ok
        })?;
        Ok(Self {
            tx: Some(tx),
            join: Some(join),
            cancel: Box::new(cancel),
        })
    }
    pub fn try_send(&self, cmd: C) -> Result<(), TrySendError<C>> {
        self.tx.as_ref().expect("active worker").try_send(cmd)
    }
}
impl<C> Worker<C> {
    pub fn cancel(&self) {
        if let Some(tx) = &self.tx {
            let _ = tx.try_send((self.cancel)());
        }
    }
    fn shutdown(&mut self) -> bool {
        if let Some(handle) = self.join.take() {
            self.cancel();
            self.tx.take(); // Also wake consumers draining a full queue.
            return handle.join().unwrap_or(false);
        }
        true
    }
    pub fn stop(mut self) -> bool {
        self.shutdown()
    }
}
impl<C> Drop for Worker<C> {
    fn drop(&mut self) {
        self.shutdown();
    }
}
