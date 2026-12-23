//! A producer and a consumer can share a frame without pulling in the SDK.
use shinki_emu_abi::*;
use std::sync::Arc;

fn main() {
    let size = Extent {
        width: 1,
        height: 1,
    };
    let info = SurfaceInfo {
        kind: SURFACE_CPU,
        pixel_format: PIXEL_RGBA8,
        color: COLOR_SRGB,
        alpha: ALPHA_OPAQUE,
        rows: ROWS_TOP_DOWN,
        logical: size,
        raster: size,
        stride: 4,
    };
    let id = FrameIdentity {
        session_epoch: 1,
        output_epoch: 1,
        generation: 1,
    };
    let pixels = Arc::new(vec![255, 0, 0, 255]);
    let raw = FrameSurface::snapshot(FrameIdentity::default(), id, info, 0, || {
        Some(CpuLease::share(&pixels, Vec::as_slice))
    });
    drop(pixels);
    // SAFETY: the snapshot above owns one reference to immutable CPU bytes.
    let frame = unsafe { CpuFrame::adopt(raw, 1) }.unwrap();
    assert_eq!(frame.identity(), id);
    let unchanged = FrameSurface::snapshot(id, id, info, 0, || panic!("no second lease"));
    assert_eq!(unchanged.state, FRAME_UNCHANGED);
    drop(frame);
}
