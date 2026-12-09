use super::{DecodedMediaPacket, FfmpegPlaybackDecoder, MediaPlaybackConfig, Stream, decode_error};
use crate::CoreError;
use std::sync::atomic::AtomicBool;

impl Stream for FfmpegPlaybackDecoder {
    fn config(&self) -> MediaPlaybackConfig {
        self.playback_config()
    }
    fn next(&mut self, _: &AtomicBool) -> Result<Option<DecodedMediaPacket>, CoreError> {
        self.read_next().map_err(decode_error)
    }
    fn seek(&mut self, position: u64, _: &AtomicBool) -> Result<u64, CoreError> {
        self.seek(position).map_err(decode_error)
    }
    fn close(&mut self) -> Result<(), CoreError> {
        self.cancel().map_err(decode_error)
    }
}
