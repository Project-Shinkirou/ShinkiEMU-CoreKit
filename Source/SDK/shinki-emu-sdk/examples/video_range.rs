//! Decode one video-only frame from a bounded member of a local archive.
//! Arguments: file, byte offset, byte length, explicit size budget, output BGRA.
use shinki_emu_sdk::video::*;
use std::{
    fs::File,
    time::{Duration, Instant},
};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() != 6 {
        return Err("expected archive offset length budget output".into());
    }
    let mut file = File::open(&args[1])?;
    let number = |i: usize| args[i].to_string_lossy().parse::<u64>();
    let offset = number(2)?;
    let end = offset.checked_add(number(3)?).ok_or("overflow")?;
    let limits = VideoLimits {
        max_encoded_bytes: usize::try_from(number(4)?)?,
        ..Default::default()
    };
    let mut worker = VideoDecoderWorker::open_preferred_file(
        move |stop| stage_movie_range(&mut file, offset..end, None, limits, stop),
        None,
        limits,
        None,
    )?;
    let mut expected_generation = None;
    let deadline = Instant::now() + Duration::from_secs(120);
    loop {
        if Instant::now() > deadline {
            return Err("decode timeout".into());
        }
        match worker.poll()? {
            None => std::thread::sleep(Duration::from_millis(5)),
            Some(DecodeCompletion::Opened(_)) => worker.request_seek(10_000_000)?,
            Some(DecodeCompletion::Seeked { generation }) => {
                expected_generation = Some(generation);
                worker.request_next(1, limits.max_video_frame_bytes)?;
            }
            Some(DecodeCompletion::Packets { packets, eof }) => {
                for item in packets {
                    if let DecodedMediaPacket::Video { bgra8, .. } = &item {
                        let view = BgraView::from_packet(
                            &item,
                            expected_generation.ok_or("missing seek completion")?,
                        )
                        .ok_or("invalid frame")?;
                        println!(
                            "{} {} {} {} {}",
                            view.width, view.height, view.pts_us, view.duration_us, view.generation
                        );
                        let bytes: &[u8] = bgra8.as_ref();
                        std::fs::write(&args[5], bytes)?;
                        worker.close()?;
                        return Ok(());
                    }
                }
                if eof {
                    return Err("video stream exhausted".into());
                }
                worker.request_next(1, limits.max_video_frame_bytes)?;
            }
        }
    }
}
