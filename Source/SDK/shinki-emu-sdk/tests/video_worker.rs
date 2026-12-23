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
                assert_eq!(error.code(), "SHINKI_EMU_VIDEO_UNSUPPORTED");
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

// Synthetic clip, generated with FFmpeg:
// ffmpeg -f lavfi -i color=red:s=32x32:r=25:d=0.48 -f lavfi \
//   -i sine=frequency=1000:sample_rate=48000:duration=0.48 \
//   -c:v mpeg1video -bf 0 -g 12 -c:a mp2 -b:a 64k -f mpeg synthetic.mpg
const MPEG: &[u8] = include_bytes!("synthetic.mpg");

fn staged(bytes: &[u8]) -> tempfile::NamedTempFile {
    use std::io::Write;
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(bytes).unwrap();
    file
}

fn pull(
    file: &tempfile::NamedTempFile,
    limits: VideoLimits,
) -> Result<MpegProgramStreamDecoder, shinki_emu_sdk::CoreError> {
    MpegProgramStreamDecoder::open(
        file.path(),
        limits,
        AudioOutputFormat {
            sample_rate: 48000,
            channels: 2,
        },
    )
}

#[test]
fn mpeg_pull_rejects_invalid_input_and_stops_on_packet_overflow() {
    for bytes in [&b"not MPEG"[..], &MPEG[..3], &MPEG[..4]] {
        assert!(pull(&staged(bytes), VideoLimits::default()).is_err());
    }
    let file = staged(MPEG);
    for limits in [
        VideoLimits {
            max_encoded_bytes: MPEG.len() - 1,
            ..Default::default()
        },
        VideoLimits {
            max_video_frame_bytes: 1,
            ..Default::default()
        },
    ] {
        assert!(pull(&file, limits).is_err());
    }
    let mut decoder = pull(&file, VideoLimits::default()).unwrap();
    decoder.poll().unwrap();
    assert!(decoder.request_next(1, 1).is_err());
    assert!(decoder.request_next(1, 8192).is_err());
    decoder.close().unwrap();
}

#[test]
fn mpeg_pull_preserves_packets_across_budgets_and_reopen() {
    let file = staged(MPEG);
    let mut skipped = pull(&file, VideoLimits::default()).unwrap();
    skipped.poll().unwrap();
    skipped.request_next(16, 8192).unwrap();
    skipped.close().unwrap();
    for budget in [4608, 32 * 1024 * 1024] {
        let mut decoder = pull(&file, VideoLimits::default()).unwrap();
        assert!(decoder.request_next(1, budget).is_err());
        let Some(DecodeCompletion::Opened(info)) = decoder.poll().unwrap() else {
            panic!()
        };
        assert_eq!(info.duration_us, 0);
        assert!(decoder.poll().unwrap().is_none());
        for (count, bytes) in [
            (0, budget),
            (17, budget),
            (1, 0),
            (1, 256 * 1024 * 1024 + 1),
        ] {
            assert!(decoder.request_next(count, bytes).is_err());
        }
        let (mut video, mut audio, mut last, mut peak) = (0, 0, 0, 0);
        for _ in 0..40 {
            decoder.request_next(16, budget).unwrap();
            let Some(DecodeCompletion::Packets { packets, eof }) = decoder.poll().unwrap() else {
                panic!()
            };
            assert!(packets.len() <= 16);
            let mut used = 0;
            for p in packets {
                let pts = match p {
                    DecodedMediaPacket::Video { packet, bgra8, .. } => {
                        assert_eq!(bgra8.len(), 32 * 32 * 4);
                        assert!(bgra8[2] > 200 && bgra8[1] < 30 && bgra8[0] < 30);
                        assert_eq!(packet.duration_us, 40000);
                        assert!((10000..=10100).contains(&(packet.pts_us - video * 40000)));
                        used += bgra8.len();
                        video += 1;
                        packet.pts_us
                    }
                    DecodedMediaPacket::Audio {
                        packet, samples, ..
                    } => {
                        assert_eq!(packet.pts_us, audio * 24000);
                        peak = peak.max(samples.iter().map(|s| s.unsigned_abs()).max().unwrap());
                        used += samples.len() * 2;
                        audio += 1;
                        packet.pts_us
                    }
                };
                assert!(pts >= last);
                last = pts;
            }
            assert!(used <= budget);
            if eof {
                break;
            }
        }
        assert_eq!((video, audio), (12, 20));
        assert!(peak > 1000);
        assert!(decoder.request_next(1, budget).is_err());
        decoder.close().unwrap();
    }
    file.close().unwrap();
}
