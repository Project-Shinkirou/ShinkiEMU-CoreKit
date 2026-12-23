//! Bounded async text transport. Engines own deadlines, retry and fallback.
use super::ServiceContext;
use crate::runtime::{SessionError, SessionResult};
use shinki_emu_abi as abi;
use std::sync::{Arc, atomic::Ordering};
fn error(code: &str, message: &str) -> SessionError {
    SessionError::invalid(code, message)
}
#[derive(Clone)]
pub struct AsyncTextClient {
    services: Arc<ServiceContext>,
    sink: abi::AsyncTextServiceV1,
    ack_invalid: bool,
    owner: Arc<()>,
}
// SAFETY: the constructor requires a thread-safe table valid through worker shutdown.
unsafe impl Send for AsyncTextClient {}
unsafe impl Sync for AsyncTextClient {}
pub struct PendingReplacement {
    id: u64,
    owner: Arc<()>,
    epoch: u64,
    settled: bool,
    kinds: Vec<u32>,
    bytes: Vec<u8>,
    ranges: Vec<abi::TextRange>,
}
impl AsyncTextClient {
    /// # Safety
    /// The host must keep the callback context alive and thread-safe until
    /// every clone has been dropped. Join workers before returning from close.
    pub unsafe fn new(
        services: Arc<ServiceContext>,
        sink: abi::AsyncTextServiceV1,
    ) -> Option<Self> {
        sink.validate().then_some(Self {
            services,
            sink,
            ack_invalid: false,
            owner: Arc::new(()),
        })
    }
    /// For engines which consume malformed completed responses and retain original text.
    pub fn acknowledge_invalid(mut self) -> Self {
        self.ack_invalid = true;
        self
    }
    pub fn services(&self) -> &Arc<ServiceContext> {
        &self.services
    }
    pub fn services_mut(&mut self) -> Option<&mut ServiceContext> {
        Arc::get_mut(&mut self.services)
    }
    pub fn invalidate(&self) {
        self.services.invalidate();
        unsafe {
            self.sink.invalidate.unwrap()(
                self.sink.context,
                self.services.session,
                self.services.epoch.load(Ordering::Acquire),
            )
        };
    }
    pub fn check_cancelled(&self) -> SessionResult<()> {
        if self.services.is_cancelled() {
            Err(error("SDK_CANCELLED", "native session was cancelled"))
        } else {
            Ok(())
        }
    }
    /// Request IDs must be unique among outstanding requests for this client.
    /// Keep the returned handle until completion or explicit cancellation.
    pub fn submit(&self, id: u64, source: &[(u32, &str)]) -> SessionResult<PendingReplacement> {
        let total = source
            .iter()
            .fold(0usize, |n, (_, text)| n.saturating_add(text.len()));
        if source.is_empty()
            || source.len() > 128
            || total > 1024 * 1024
            || source
                .iter()
                .any(|(_, text)| text.len() > crate::runtime::MAX_TEXT_BYTES)
        {
            return Err(error(
                "SDK_TEXT_BOUND",
                "semantic text request exceeds its bounds",
            ));
        }
        self.check_cancelled()?;
        let epoch = self.services.epoch.load(Ordering::Acquire);
        let items: Vec<_> = source
            .iter()
            .enumerate()
            .map(|(index, (kind, text))| abi::TextItem {
                id: index as u64 + 1,
                kind: *kind,
                reserved: 0,
                text: abi::Bytes::new(text.as_bytes()),
            })
            .collect();
        let request = abi::TextRequest {
            session_epoch: self.services.session,
            context_epoch: epoch,
            request_id: id,
            items: items.as_ptr(),
            item_count: items.len(),
        };
        let mut diagnostic = abi::Error::default();
        let status =
            unsafe { self.sink.submit.unwrap()(self.sink.context, &request, &mut diagnostic) };
        if let Err(cause) = self.check_epoch(epoch) {
            if status == abi::OK {
                self.cancel_at(epoch, id);
            }
            return Err(cause);
        }
        if status != abi::OK {
            return Err(service_error(&diagnostic));
        }
        Ok(PendingReplacement {
            id,
            owner: self.owner.clone(),
            settled: false,
            epoch,
            kinds: source.iter().map(|(kind, _)| *kind).collect(),
            bytes: vec![0; total.max(1024)],
            ranges: vec![
                abi::TextRange {
                    id: 0,
                    offset: 0,
                    len: 0
                };
                source.len()
            ],
        })
    }
    fn check_epoch(&self, epoch: u64) -> SessionResult<()> {
        if self.services.is_cancelled() || self.services.epoch.load(Ordering::Acquire) != epoch {
            Err(error("SDK_TEXT_CANCELLED", "late text result rejected"))
        } else {
            Ok(())
        }
    }
    /// Returns None while pending. Call cancel before abandoning a request.
    pub fn poll(&self, pending: &mut PendingReplacement) -> SessionResult<Option<Vec<String>>> {
        if !Arc::ptr_eq(&pending.owner, &self.owner) || pending.settled {
            return Err(error("SDK_TEXT_CANCELLED", "request is no longer active"));
        }
        self.check_epoch(pending.epoch)?;
        let mut resized = false;
        loop {
            let mut result = abi::TextResult {
                bytes: pending.bytes.as_mut_ptr(),
                byte_capacity: pending.bytes.len(),
                byte_count: 0,
                items: pending.ranges.as_mut_ptr(),
                item_capacity: pending.ranges.len(),
                item_count: 0,
            };
            let mut diagnostic = abi::Error::default();
            let status = unsafe {
                self.sink.poll.unwrap()(
                    self.sink.context,
                    self.services.session,
                    pending.epoch,
                    pending.id,
                    &mut result,
                    &mut diagnostic,
                )
            };
            self.check_epoch(pending.epoch)?;
            if status == abi::PENDING {
                return Ok(None);
            }
            if status == abi::CAPACITY {
                if resized
                    || result.byte_count > 1024 * 1024
                    || result.item_count != pending.kinds.len()
                    || result.byte_count <= pending.bytes.len()
                {
                    return Err(error("SDK_TEXT_BOUND", "invalid text result capacity"));
                }
                pending.bytes.resize(result.byte_count, 0);
                resized = true;
                continue;
            }
            if status != abi::OK {
                return Err(service_error(&diagnostic));
            }
            let transformed = (|| {
                if result.byte_count > pending.bytes.len()
                    || result.item_count != pending.kinds.len()
                {
                    return Err(error("SDK_TEXT_BOUND", "invalid text result length"));
                }
                let mut transformed = Vec::with_capacity(pending.kinds.len());
                for (index, range) in pending.ranges.iter().enumerate() {
                    let end = range
                        .offset
                        .checked_add(range.len)
                        .filter(|end| *end <= result.byte_count)
                        .ok_or_else(|| error("SDK_TEXT_BOUND", "invalid text range"))?;
                    let limit = if pending.kinds[index] == abi::TEXT_SPEAKER {
                        crate::runtime::MAX_SYMBOL_BYTES
                    } else {
                        crate::runtime::MAX_TEXT_BYTES
                    };
                    if range.id != index as u64 + 1 || range.len > limit {
                        return Err(error(
                            "SDK_TEXT_ID",
                            "text result identity or length differs",
                        ));
                    }
                    let text = std::str::from_utf8(&pending.bytes[range.offset..end])
                        .map_err(|_| error("SDK_TEXT_UTF8", "text result is not UTF-8"))?;
                    if text.contains('\0') {
                        return Err(error("SDK_TEXT_UTF8", "text result contains NUL"));
                    }
                    transformed.push(text.to_owned());
                }
                Ok(transformed)
            })();
            if transformed.is_err() && !self.ack_invalid {
                return transformed.map(Some);
            }
            if unsafe {
                self.sink.acknowledge.unwrap()(
                    self.sink.context,
                    self.services.session,
                    pending.epoch,
                    pending.id,
                )
            } != abi::OK
            {
                return Err(error("SDK_TEXT_ACK", "text result acknowledgement failed"));
            }
            pending.settled = true;
            self.check_epoch(pending.epoch)?;
            return transformed.map(Some);
        }
    }
    /// Cancel the original epoch even after a scene transition.
    pub fn cancel(&self, pending: &mut PendingReplacement) {
        if !pending.settled && Arc::ptr_eq(&pending.owner, &self.owner) {
            self.cancel_at(pending.epoch, pending.id);
            pending.settled = true;
        }
    }
    pub fn skip(&self, id: u64) {
        self.cancel_at(self.services.epoch.load(Ordering::Acquire), id)
    }
    fn cancel_at(&self, epoch: u64, id: u64) {
        unsafe { self.sink.cancel.unwrap()(self.sink.context, self.services.session, epoch, id) };
    }
}
fn service_error(diagnostic: &abi::Error) -> crate::runtime::SessionError {
    let code = std::str::from_utf8(
        &diagnostic.code[..(diagnostic.code_len as usize).min(diagnostic.code.len())],
    )
    .ok()
    .filter(|code| !code.is_empty())
    .unwrap_or("SDK_TEXT_FAILED");
    let message = std::str::from_utf8(
        &diagnostic.message[..(diagnostic.message_len as usize).min(diagnostic.message.len())],
    )
    .unwrap_or("text operation failed");
    error(code, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        ffi::c_void,
        sync::atomic::{AtomicBool, AtomicU64, AtomicUsize},
    };
    #[derive(Default)]
    struct Host {
        calls: AtomicUsize,
        ack: AtomicUsize,
        cancel_epoch: AtomicU64,
        mode: AtomicUsize,
    }
    unsafe extern "C" fn submit(
        _: *mut c_void,
        _: *const abi::TextRequest,
        _: *mut abi::Error,
    ) -> abi::Status {
        abi::OK
    }
    unsafe extern "C" fn invalidate(_: *mut c_void, _: u64, _: u64) {}
    unsafe extern "C" fn cancel(ctx: *mut c_void, _: u64, epoch: u64, _: u64) -> abi::Status {
        unsafe { &*ctx.cast::<Host>() }
            .cancel_epoch
            .store(epoch, Ordering::Release);
        abi::OK
    }
    unsafe extern "C" fn ack(ctx: *mut c_void, _: u64, _: u64, _: u64) -> abi::Status {
        unsafe { &*ctx.cast::<Host>() }
            .ack
            .fetch_add(1, Ordering::AcqRel);
        abi::OK
    }
    unsafe extern "C" fn poll(
        ctx: *mut c_void,
        _: u64,
        _: u64,
        _: u64,
        result: *mut abi::TextResult,
        _: *mut abi::Error,
    ) -> abi::Status {
        let host = unsafe { &*ctx.cast::<Host>() };
        let out = unsafe { &mut *result };
        let mode = host.mode.load(Ordering::Acquire);
        host.calls.fetch_add(1, Ordering::AcqRel);
        if mode == 1 {
            return abi::PENDING;
        }
        out.item_count = 1;
        if out.byte_capacity < 1025 || mode == 2 {
            out.byte_count = 1025;
            return abi::CAPACITY;
        }
        out.byte_count = 1;
        unsafe {
            out.bytes.write(match mode {
                3 => 0xff,
                4 => 0,
                _ => b'a',
            });
            out.items.write(abi::TextRange {
                id: if mode == 5 { 2 } else { 1 },
                offset: if mode == 6 { usize::MAX } else { 0 },
                len: 1,
            });
        }
        abi::OK
    }
    fn with_client(run: impl FnOnce(&Host, AsyncTextClient)) {
        let host = Host::default();
        let services = Arc::new(ServiceContext {
            session: 1,
            epoch: AtomicU64::new(7),
            cancelled: AtomicBool::new(false),
            waiting: AtomicBool::new(false),
            text: None,
            window: None,
            host_cancel: None,
        });
        let sink = abi::AsyncTextServiceV1 {
            version: 1,
            size: std::mem::size_of::<abi::AsyncTextServiceV1>() as u32,
            context: std::ptr::from_ref(&host).cast_mut().cast(),
            submit: Some(submit),
            poll: Some(poll),
            acknowledge: Some(ack),
            cancel: Some(cancel),
            invalidate: Some(invalidate),
        };
        // SAFETY: the mock remains live for this test and uses only atomic state.
        let client = unsafe { AsyncTextClient::new(services, sink) }.unwrap();
        run(&host, client);
    }
    #[test]
    fn retry_same_request_and_ack_once() {
        with_client(|host, client| {
            let mut pending = client.submit(1, &[(abi::TEXT_DIALOGUE, "source")]).unwrap();
            host.mode.store(1, Ordering::Release);
            assert!(client.poll(&mut pending).unwrap().is_none());
            host.mode.store(0, Ordering::Release);
            assert_eq!(client.clone().poll(&mut pending).unwrap().unwrap(), ["a"]);
            assert_eq!(host.calls.load(Ordering::Acquire), 3);
            assert!(client.poll(&mut pending).is_err());
            client.cancel(&mut pending);
            assert_eq!(host.ack.load(Ordering::Acquire), 1);
            assert_eq!(host.cancel_epoch.load(Ordering::Acquire), 0);
        })
    }
    #[test]
    fn stale_and_foreign_requests_are_rejected() {
        with_client(|host, client| {
            let mut pending = client.submit(1, &[(abi::TEXT_DIALOGUE, "source")]).unwrap();
            with_client(|_, other| assert!(other.poll(&mut pending).is_err()));
            client.invalidate();
            assert!(client.poll(&mut pending).is_err());
            client.cancel(&mut pending);
            assert_eq!(host.cancel_epoch.load(Ordering::Acquire), 7);
            assert_eq!(host.calls.load(Ordering::Acquire), 0);
        })
    }
    #[test]
    fn malformed_results_never_reach_the_game() {
        with_client(|host, client| {
            assert!(client.submit(1, &[]).is_err());
            for mode in 2..=6 {
                host.mode.store(mode, Ordering::Release);
                let mut request = client
                    .submit(mode as u64, &[(abi::TEXT_SPEAKER, "s")])
                    .unwrap();
                assert!(client.poll(&mut request).is_err());
                client.cancel(&mut request);
            }
            assert_eq!(host.ack.load(Ordering::Acquire), 0);
            let client = client.acknowledge_invalid();
            let mut request = client.submit(7, &[(abi::TEXT_DIALOGUE, "s")]).unwrap();
            assert!(client.poll(&mut request).is_err());
            assert_eq!(host.ack.load(Ordering::Acquire), 1);
        })
    }
}
