use super::*;
use std::{ptr, sync::Mutex};

const LOGICAL: Extent = Extent {
    width: 640,
    height: 480,
};
const RASTER: Extent = Extent {
    width: 2,
    height: 1,
};
const CHECKPOINT: [u8; 8] = [1, 2, 3, 4, 5, 6, 7, 8];

fn wire_frame(commands: &[GpuSceneCommandV1]) -> GpuSceneFrameV1 {
    GpuSceneFrameV1 {
        header: Header::of::<GpuSceneFrameV1>(),
        sequence: 19,
        logical: LOGICAL,
        raster: RASTER,
        clear_rgba: [13, 14, 15, 16],
        commands: commands.as_ptr(),
        command_count: commands.len(),
    }
}

#[test]
fn legacy_linear_glyph_run_decodes_and_reencodes_as_glyph_run() {
    let glyph = GpuGlyphV1 {
        resource: label_bytes("glyph").unwrap(),
        x: -3,
        y: 5,
        rotation_quadrants: 2,
    };
    let wire = GpuSceneCommandV1 {
        op: GPU_LINEAR_GLYPH_RUN,
        mode: u32::MAX,
        id: label_bytes("legacy").unwrap(),
        color: [1, 2, 3, 4],
        opacity: 0.5,
        glyphs: &glyph,
        glyph_count: 1,
        ..GpuSceneCommandV1::default()
    };
    let mut decoded = Vec::new();
    unsafe { decode(&wire_frame(&[wire]), &mut decoded) }.unwrap();
    assert_eq!(
        decoded,
        [SceneCommand::GlyphRun {
            id: "legacy".into(),
            glyphs: Arc::from([GlyphInstance {
                resource_id: "glyph".into(),
                x: -3,
                y: 5,
                rotation_quadrants: 2,
                raster_placement: None,
            }]),
            rgba: [1, 2, 3, 4],
            opacity: 0.5,
            blend: BlendMode::Alpha,
        }],
    );
    let mut glyphs = Vec::new();
    let encoded = encode_command(&decoded[0], &mut glyphs).unwrap();
    assert_eq!(encoded.op, GPU_GLYPH_RUN);
    assert_eq!(encoded.mode, GPU_BLEND_ALPHA);
}

#[test]
fn retained_pixels_survive_the_source_frame_without_copying() {
    let pixels = Arc::new([21, 22, 23, 24]);
    let weak = Arc::downgrade(&pixels);
    let allocation = pixels.as_ptr();
    let source = [SceneCommand::UploadTexture {
        resource_id: "stage".into(),
        frame: TextureFrame {
            width: 1,
            height: 1,
            rgba8: OwnedPixelBuffer::from_owned(OwnedByteBuffer::from_owner(pixels, |bytes| {
                bytes.as_slice()
            })),
        },
    }];
    let mut wire = Vec::new();
    encode(&source, &mut wire, &mut Vec::new()).unwrap();
    let mut decoded = Vec::new();
    unsafe { decode(&wire_frame(&wire), &mut decoded) }.unwrap();
    drop(wire);
    drop(source);

    let SceneCommand::UploadTexture { frame, .. } = decoded.pop().unwrap() else {
        panic!("expected a retained texture");
    };
    assert_eq!(frame.rgba8.allocation_ptr(), allocation);
    assert!(weak.upgrade().is_some());
    std::thread::spawn(move || assert_eq!(frame.rgba8.as_slice(), &[21, 22, 23, 24]))
        .join()
        .unwrap();
    assert!(weak.upgrade().is_none());
}

#[test]
fn malformed_wire_clears_partial_commands_and_keeps_capacity() {
    let texture = TextureFrame::from_vec(1, 1, vec![1, 2, 3, 4]).unwrap();
    let image = encode_texture(&texture).unwrap();
    let valid = GpuSceneCommandV1 {
        op: GPU_UPLOAD_TEXTURE,
        resource: Bytes::from_static(b"stage"),
        image,
        ..Default::default()
    };
    let invalid_glyph = GpuSceneCommandV1 {
        op: GPU_UPLOAD_GLYPH,
        image: GpuImageV1 {
            format: GPU_IMAGE_R8,
            ..image
        },
        ..valid
    };
    let invalid_transform = GpuSceneCommandV1 {
        op: GPU_PUSH_TRANSFORM,
        transform: [1.0, 0.0, 0.0, 1.0, f32::NAN, 0.0],
        ..Default::default()
    };
    let mut decoded = Vec::with_capacity(8);
    let capacity = decoded.capacity();
    for invalid in [invalid_glyph, invalid_transform] {
        assert_eq!(
            unsafe { decode(&wire_frame(&[valid, invalid]), &mut decoded) },
            Err(INVALID_ARGUMENT)
        );
        assert!(decoded.is_empty());
        assert_eq!(decoded.capacity(), capacity);
    }
}

#[derive(Default)]
struct HostProbe {
    epoch: Option<u64>,
    submitted: Option<(u64, Extent, Extent, [u8; 4])>,
    commands: Vec<SceneCommand>,
    captures: usize,
    destroyed: bool,
}

unsafe extern "C" fn create(
    context: *mut c_void,
    epoch: u64,
    out: *mut u64,
    _: *mut Error,
) -> Status {
    let probe = unsafe { &*context.cast::<Mutex<HostProbe>>() };
    probe.lock().unwrap().epoch = Some(epoch);
    unsafe { out.write(17) };
    OK
}

unsafe extern "C" fn submit(
    context: *mut c_void,
    target: u64,
    frame: *const GpuSceneFrameV1,
    _: *mut Error,
) -> Status {
    if target != 17 {
        return INVALID_STATE;
    }
    let probe = unsafe { &*context.cast::<Mutex<HostProbe>>() };
    let mut probe = probe.lock().unwrap();
    let frame = unsafe { &*frame };
    if let Err(status) = unsafe { decode(frame, &mut probe.commands) } {
        return status;
    }
    probe.submitted = Some((
        frame.sequence,
        frame.logical,
        frame.raster,
        frame.clear_rgba,
    ));
    OK
}

unsafe extern "C" fn capture(
    context: *mut c_void,
    target: u64,
    pixels: *mut u8,
    len: usize,
    _: *mut Error,
) -> Status {
    let probe = unsafe { &*context.cast::<Mutex<HostProbe>>() };
    let mut probe = probe.lock().unwrap();
    if target != 17 || len != CHECKPOINT.len() || probe.submitted.is_none() {
        return INVALID_STATE;
    }
    unsafe { ptr::copy_nonoverlapping(CHECKPOINT.as_ptr(), pixels, len) };
    probe.captures += 1;
    OK
}

unsafe extern "C" fn destroy(context: *mut c_void, target: u64) {
    let probe = unsafe { &*context.cast::<Mutex<HostProbe>>() };
    let mut probe = probe.lock().unwrap();
    probe.destroyed = target == 17;
    probe.commands.clear();
}

fn open_prefix() -> OpenRequest {
    OpenRequest {
        header: Header::of::<OpenRequest>(),
        game_path: Bytes::EMPTY,
        session_epoch: 23,
        configuration: ptr::null(),
        configuration_count: 0,
        window: WindowState {
            drawable_width: RASTER.width,
            drawable_height: RASTER.height,
            scale_factor: 1.0,
            focused: 1,
            suspended: 0,
        },
        host: HostServices {
            header: Header::of::<HostServices>(),
            text: TextService {
                context: ptr::null_mut(),
                request: None,
                acknowledge: None,
                invalidate: None,
            },
            window: WindowService {
                context: ptr::null_mut(),
                request: None,
                invalidate: None,
            },
            cancellation: CancellationService {
                context: ptr::null_mut(),
                is_cancelled: None,
            },
        },
        module_owner: ptr::null_mut(),
        render_extent: RASTER,
    }
}

unsafe extern "C" fn unsupported(_: *mut c_void, _: u64, _: *mut u64, _: *mut Error) -> Status {
    UNSUPPORTED
}

fn supplied_host(request: &OpenRequestGpuV1) -> GpuSceneHost {
    let base = ptr::from_ref(request).cast::<OpenRequest>();
    unsafe { GpuSceneHost::from_request(base) }
        .unwrap()
        .unwrap()
}

unsafe extern "C" fn asset_raster_stub(
    _: *mut c_void,
    _: u64,
    _: *const GpuRasterFrameV2,
    _: *mut Error,
) -> Status {
    UNSUPPORTED
}

unsafe extern "C" fn register_asset(
    _: *mut c_void,
    target: u64,
    raw: *const GpuAssetScaleRequestV3,
    _: *mut Error,
) -> Status {
    let asset = match unsafe { decode_asset_scale(&*raw) } {
        Ok(asset) => asset,
        Err(status) => return status,
    };
    if target != 17
        || asset.target != LOGICAL
        || asset.source != RASTER
        || asset.pixels.as_slice() != CHECKPOINT
    {
        return INVALID_ARGUMENT;
    }
    match asset.resource.as_str() {
        "stage" if asset.flags == GPU_ASSET_FILTER_OPAQUE => OK,
        "native" if asset.flags == 0 => UNSUPPORTED,
        _ => CORE_ERROR,
    }
}

#[test]
fn asset_filter_negotiates_v1_v2_and_v3_tables() {
    use std::mem::size_of;

    let probe = Mutex::new(HostProbe::default());
    let v1 = GpuSceneServiceV1 {
        version: GPU_SCENE_VERSION,
        size: size_of::<GpuSceneServiceV1>() as u32,
        context: ptr::from_ref(&probe).cast_mut().cast(),
        create: Some(create),
        submit: Some(submit),
        capture: Some(capture),
        destroy: Some(destroy),
    };
    let v2 = GpuSceneServiceV2 {
        base: GpuSceneServiceV1 {
            size: size_of::<GpuSceneServiceV2>() as u32,
            ..v1
        },
        present_raster: Some(asset_raster_stub),
    };
    let mut v3 = GpuSceneServiceV3 {
        base: v2,
        register_filtered_asset: Some(register_asset),
    };
    v3.base.base.size = size_of::<GpuSceneServiceV3>() as u32;
    let v3_without_callback = GpuSceneServiceV3 {
        register_filtered_asset: None,
        ..v3
    };
    let mut base = open_prefix();
    base.header = Header::of::<OpenRequestGpuV1>();
    let mut request = OpenRequestGpuV1 {
        text: OpenRequestTextV1 {
            base,
            text_async: ptr::null(),
        },
        gpu_scene: &v1,
    };
    let texture = TextureFrame::from_vec(RASTER.width, RASTER.height, CHECKPOINT.to_vec()).unwrap();
    for (table, raster, filter) in [
        (ptr::from_ref(&v1), false, false),
        (ptr::from_ref(&v2).cast(), true, false),
        (ptr::from_ref(&v3_without_callback).cast(), true, false),
        (ptr::from_ref(&v3).cast(), true, true),
    ] {
        request.gpu_scene = table;
        let host = supplied_host(&request);
        assert_eq!(host.present_raster.is_some(), raster);
        let output = SceneOutput::try_hosted(Some(host), SceneRequirements::Sprites)
            .unwrap()
            .unwrap();
        assert_eq!(output.supports_asset_filter(), filter);
        assert_eq!(
            output
                .register_filtered_asset(
                    "stage",
                    RASTER,
                    &texture.rgba8,
                    LOGICAL,
                    GPU_ASSET_FILTER_OPAQUE
                )
                .unwrap(),
            filter
        );
        assert!(
            !output
                .register_filtered_asset("native", RASTER, &texture.rgba8, LOGICAL, 0)
                .unwrap()
        );
        if filter {
            assert!(
                output
                    .register_filtered_asset("error", RASTER, &texture.rgba8, LOGICAL, 0)
                    .is_err()
            );
        }
    }
}

#[test]
fn asset_decode_validates_metadata_and_retains_source_pixels() {
    let texture = TextureFrame::from_vec(RASTER.width, RASTER.height, CHECKPOINT.to_vec()).unwrap();
    let raw = GpuAssetScaleRequestV3 {
        header: Header::of::<GpuAssetScaleRequestV3>(),
        resource: label_bytes("sprite").unwrap(),
        image: encode_image(RASTER.width, RASTER.height, GPU_IMAGE_RGBA8, &texture.rgba8).unwrap(),
        target: Extent::default(),
        flags: GPU_ASSET_FILTER_ALPHA_SAFE,
        reserved: 0,
    };
    let invalid_utf8 = [0xff];
    let oversized = [b'x'; GPU_MAX_LABEL_BYTES + 1];
    let invalid = [
        GpuAssetScaleRequestV3 {
            header: Header::of::<Header>(),
            ..raw
        },
        GpuAssetScaleRequestV3 { flags: 3, ..raw },
        GpuAssetScaleRequestV3 { reserved: 1, ..raw },
        GpuAssetScaleRequestV3 {
            resource: Bytes::EMPTY,
            ..raw
        },
        GpuAssetScaleRequestV3 {
            resource: Bytes::new(&invalid_utf8),
            ..raw
        },
        GpuAssetScaleRequestV3 {
            resource: Bytes::new(&oversized),
            ..raw
        },
        GpuAssetScaleRequestV3 {
            target: Extent {
                width: 0,
                height: 1,
            },
            ..raw
        },
        GpuAssetScaleRequestV3 {
            target: Extent {
                width: MAX_RENDER_EXTENT + 1,
                height: 1,
            },
            ..raw
        },
        GpuAssetScaleRequestV3 {
            target: Extent {
                width: MAX_RENDER_EXTENT,
                height: MAX_RENDER_EXTENT,
            },
            ..raw
        },
        GpuAssetScaleRequestV3 {
            image: GpuImageV1 {
                format: 0,
                ..raw.image
            },
            ..raw
        },
        GpuAssetScaleRequestV3 {
            image: GpuImageV1 {
                retain: None,
                ..raw.image
            },
            ..raw
        },
        GpuAssetScaleRequestV3 {
            image: GpuImageV1 {
                release: None,
                ..raw.image
            },
            ..raw
        },
    ];
    for request in invalid {
        assert_eq!(
            unsafe { decode_asset_scale(&request) }.err(),
            Some(INVALID_ARGUMENT)
        );
    }
    let decoded = unsafe { decode_asset_scale(&raw) }.unwrap();
    assert_eq!(
        decoded.pixels.allocation_ptr(),
        texture.rgba8.allocation_ptr()
    );
    drop(texture);
    assert_eq!(decoded.pixels.as_slice(), &CHECKPOINT);
    assert_eq!(decoded.resource, "sprite");
    assert_eq!(decoded.source, RASTER);
    assert_eq!(decoded.target, Extent::default());
    assert_eq!(decoded.flags, GPU_ASSET_FILTER_ALPHA_SAFE);
}

#[test]
fn client_preserves_scene_order_and_captures_only_on_request() {
    let mut base = open_prefix();
    assert!(
        unsafe { GpuSceneHost::from_request(&base) }
            .unwrap()
            .is_none()
    );
    base.header = Header::of::<OpenRequestTextV1>();
    let mut text = OpenRequestTextV1 {
        base,
        text_async: ptr::null(),
    };
    assert!(
        unsafe { GpuSceneHost::from_request(ptr::from_ref(&text).cast()) }
            .unwrap()
            .is_none()
    );

    let probe = Mutex::new(HostProbe::default());
    let service = GpuSceneServiceV1 {
        version: GPU_SCENE_VERSION,
        size: std::mem::size_of::<GpuSceneServiceV1>() as u32,
        context: ptr::from_ref(&probe).cast_mut().cast(),
        create: Some(create),
        submit: Some(submit),
        capture: Some(capture),
        destroy: Some(destroy),
    };
    text.base.header = Header::of::<OpenRequestGpuV1>();
    let unsupported_service = GpuSceneServiceV1 {
        create: Some(unsupported),
        ..service
    };
    let request = OpenRequestGpuV1 {
        text,
        gpu_scene: &unsupported_service,
    };
    assert!(supplied_host(&request).create().unwrap().is_none());

    let request = OpenRequestGpuV1 {
        text,
        gpu_scene: &service,
    };
    let host = supplied_host(&request);
    std::thread::scope(|scope| {
        let probe = &probe;
        scope
            .spawn(move || {
                let mut client = host.create().unwrap().unwrap();
                let glyphs: Arc<[_]> = [GlyphInstance {
                    resource_id: "glyph".into(),
                    x: -1,
                    y: 5,
                    rotation_quadrants: 3,
                    raster_placement: None,
                }]
                .into();
                let destination = RectI::new(-2, 1, 6, 4);
                let texture = TextureFrame::from_vec(1, 1, vec![6, 7, 8, 9]).unwrap();
                let frame = SceneFrame {
                    sequence: 21,
                    width: RASTER.width,
                    height: RASTER.height,
                    clear_rgba: [10, 20, 30, 40],
                    semantics: None,
                    commands: vec![
                        SceneCommand::Clear {
                            rgba: [0, 0, 0, 255],
                        },
                        SceneCommand::rect("rect", 1, 2, 3, 4, [1, 2, 3, 4]),
                        SceneCommand::UploadTexture {
                            resource_id: "stage".into(),
                            frame: texture.clone(),
                        },
                        SceneCommand::UpdateTextureRegion {
                            resource_id: "stage".into(),
                            x: 0,
                            y: 0,
                            width: 1,
                            height: 1,
                            rgba8: vec![33, 44, 55, 66].into(),
                        },
                        SceneCommand::UploadGlyph {
                            resource_id: "glyph".into(),
                            glyph: GlyphBitmap::from_vec(1, 1, GlyphBitmapFormat::Alpha8, vec![80])
                                .unwrap(),
                        },
                        SceneCommand::PushClip { rect: destination },
                        SceneCommand::PushTransform {
                            transform: Transform2D::translation(-2.5, 14.0),
                        },
                        SceneCommand::Sprite {
                            id: "sprite".into(),
                            texture_id: "stage".into(),
                            source: Some(RectI::new(0, 0, 1, 1)),
                            destination,
                            opacity: 0.25,
                            blend: BlendMode::Multiply,
                        },
                        SceneCommand::GlyphRun {
                            id: "first".into(),
                            glyphs: glyphs.clone(),
                            rgba: [0, 1, 2, 3],
                            opacity: 0.75,
                            blend: BlendMode::Add,
                        },
                        SceneCommand::GlyphRun {
                            id: "second".into(),
                            glyphs,
                            rgba: [10, 11, 12, 13],
                            opacity: 0.5,
                            blend: BlendMode::Alpha,
                        },
                        SceneCommand::Texture {
                            id: "texture".into(),
                            frame: texture.clone(),
                            destination,
                            opacity: 0.75,
                            blend: BlendMode::ScreenRgb,
                        },
                        SceneCommand::MaskReveal {
                            id: "mask".into(),
                            frame: texture.clone(),
                            mask: texture,
                            destination,
                            mode: MaskRevealMode::Gradient,
                            phase: 256.0,
                            opacity: 1.0,
                        },
                        SceneCommand::PopTransform,
                        SceneCommand::PopClip,
                        SceneCommand::ReleaseResource {
                            resource_id: "stage".into(),
                        },
                    ],
                };
                assert!(client.capture(RASTER).is_err());
                client.submit(&frame, LOGICAL).unwrap();
                {
                    let probe = probe.lock().unwrap();
                    assert_eq!(probe.epoch, Some(23));
                    assert_eq!(
                        probe.submitted,
                        Some((21, LOGICAL, RASTER, frame.clear_rgba))
                    );
                    assert_eq!(probe.commands, frame.commands);
                    assert_eq!(probe.captures, 0);
                }
                assert_eq!(client.capture(RASTER).unwrap().as_ref(), &CHECKPOINT);
                drop(client);
            })
            .join()
            .unwrap();
    });
    let probe = probe.into_inner().unwrap();
    assert_eq!(probe.captures, 1);
    assert!(probe.destroyed && probe.commands.is_empty());
}
