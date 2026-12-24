//! Borrow decoded pixels for a synchronous call into a producer's native renderer.
use super::DecodedMediaPacket;
use std::marker::PhantomData;

/// C layout is declared in Source/SDK/include/shinki_video.h.
/// No pixel allocation or channel conversion. The decoder owns the buffer.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct BgraView<'a> {
    data: *const u8,
    len: usize,
    pub width: u32,
    pub height: u32,
    pub pts_us: u64,
    pub duration_us: u64,
    pub generation: u64,
    lifetime: PhantomData<&'a [u8]>,
}

impl<'a> BgraView<'a> {
    /// Excludes audio, stale frames, zero dimensions and malformed buffers.
    pub fn from_packet(packet: &'a DecodedMediaPacket, generation: u64) -> Option<Self> {
        let DecodedMediaPacket::Video { packet, bgra8 } = packet else {
            return None;
        };
        let len = (packet.width as usize)
            .checked_mul(packet.height as usize)?
            .checked_mul(4)?;
        if len == 0 || len != bgra8.len() || packet.generation != generation {
            return None;
        }
        let bytes: &[u8] = bgra8.as_ref();
        Some(Self {
            data: bytes.as_ptr(),
            len,
            width: packet.width,
            height: packet.height,
            pts_us: packet.pts_us,
            duration_us: packet.duration_us,
            generation,
            lifetime: PhantomData,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::video::VideoFramePacket;

    #[test]
    fn frame_view_borrows_only_current_complete_packets() {
        let mut video = DecodedMediaPacket::Video {
            packet: VideoFramePacket {
                generation: 3,
                sequence: 4,
                resource_id: "test".into(),
                pts_us: 42,
                duration_us: 5,
                width: 2,
                height: 1,
                color: Default::default(),
            },
            bgra8: vec![1u8; 8].into(),
        };
        assert!(BgraView::from_packet(&video, 2).is_none());
        let view = BgraView::from_packet(&video, 3).unwrap();
        assert_eq!((view.len, view.pts_us, view.duration_us), (8, 42, 5));
        if let DecodedMediaPacket::Video { bgra8, .. } = &video {
            let bytes: &[u8] = bgra8.as_ref();
            assert_eq!(view.data, bytes.as_ptr());
        }
        if let DecodedMediaPacket::Video { packet, .. } = &mut video {
            packet.width = u32::MAX;
            packet.height = u32::MAX;
        }
        assert!(BgraView::from_packet(&video, 3).is_none());
    }
}
