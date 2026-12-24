//! Read a producer-validated archive member without copying the containing file.
use super::{CoreError, VideoLimits, closed, source_error, stage_movie_file};
use std::io::{Read, Seek, SeekFrom, Write};
use std::sync::atomic::{AtomicBool, Ordering};

/// Use inside VideoDecoderWorker::open_preferred_file. The reader is left
/// after the member. Only the staging copy has constant memory overhead:
/// the selected platform decoder can still buffer the whole encoded movie.
pub fn stage_movie_range(
    source: &mut (impl Read + Seek),
    range: std::ops::Range<u64>,
    cache: Option<&std::path::Path>,
    limits: VideoLimits,
    stop: &AtomicBool,
) -> Result<tempfile::NamedTempFile, CoreError> {
    if stop.load(Ordering::Acquire) {
        return Err(closed());
    }
    if range.is_empty()
        || range.end - range.start > limits.max_encoded_bytes as u64
        || range.end > source.seek(SeekFrom::End(0)).map_err(source_error)?
    {
        return Err(CoreError::invalid(
            "SHINKI_EMU_VIDEO_SOURCE",
            "invalid movie range",
        ));
    }
    source
        .seek(SeekFrom::Start(range.start))
        .map_err(source_error)?;
    let mut file = stage_movie_file(cache, "shinki-range-").map_err(source_error)?;
    let mut buffer = vec![0u8; 1024 * 1024];
    let mut left = range.end - range.start;
    while left > 0 {
        if stop.load(Ordering::Acquire) {
            return Err(closed());
        }
        let count = left.min(buffer.len() as u64) as usize;
        source
            .read_exact(&mut buffer[..count])
            .map_err(source_error)?;
        file.write_all(&buffer[..count]).map_err(source_error)?;
        left -= count as u64;
    }
    file.rewind().map_err(source_error)?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archive_member_bounds_and_cleanup() {
        let dir = tempfile::tempdir().unwrap();
        let mut src = std::io::Cursor::new(b"prefixDATAafter");
        let stop = AtomicBool::new(false);
        let limits = VideoLimits {
            max_encoded_bytes: 4,
            ..Default::default()
        };
        let mut stage = |range| stage_movie_range(&mut src, range, Some(dir.path()), limits, &stop);
        for range in [0..0, 6..11, 15..16, 12..u64::MAX] {
            assert!(stage(range).is_err());
        }
        let file = stage(6..10).unwrap();
        assert_eq!(std::fs::read(file.path()).unwrap(), b"DATA");
        drop(file);
        stop.store(true, Ordering::Release);
        assert!(stage(6..10).is_err());
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
    }
}
