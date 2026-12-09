use shinki_emu_sdk::video::*;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};
#[test]
fn worker_open_error_is_reported_and_stops_further_requests() {
    let mut worker =
        VideoDecoderWorker::open_preferred_bytes(&[1u8, 2, 3], None, VideoLimits::default(), None)
            .unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        match worker.poll() {
            Err(error) => {
                let expected = if cfg!(feature = "video-ffmpeg") {
                    "SHINKI_EMU_VIDEO_DECODE"
                } else {
                    "SHINKI_EMU_VIDEO_UNSUPPORTED"
                };
                assert_eq!(error.code(), expected);
                break;
            }
            Ok(None) => {
                assert!(Instant::now() < deadline);
                std::thread::sleep(Duration::from_millis(1));
            }
            Ok(Some(_)) => panic!("invalid input was accepted"),
        }
    }
    assert!(worker.request_next(1, 64 * 1024 * 1024).is_err());
    worker.close().unwrap();
}

#[test]
fn cancelling_file_preparation_joins_and_removes_partial_source() {
    use std::{
        io::Write,
        sync::atomic::{AtomicBool, Ordering},
    };
    let observed = Arc::new(AtomicBool::new(false));
    let cancellation = observed.clone();
    let (created, path) = std::sync::mpsc::sync_channel(1);
    let worker = VideoDecoderWorker::open_preferred_file(
        move |stop| {
            let mut file = tempfile::NamedTempFile::new().unwrap();
            file.write_all(b"partial encoded source").unwrap();
            created.send(file.path().to_owned()).unwrap();
            let deadline = Instant::now() + Duration::from_secs(5);
            while !stop.load(Ordering::Acquire) && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
            cancellation.store(stop.load(Ordering::Acquire), Ordering::Release);
            Ok(file)
        },
        None,
        VideoLimits::default(),
        None,
    )
    .unwrap();
    let path = path.recv_timeout(Duration::from_secs(5)).unwrap();
    worker.close().unwrap();
    assert!(observed.load(Ordering::Acquire));
    assert!(!path.exists());
}
