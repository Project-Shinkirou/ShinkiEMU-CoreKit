//! Standalone, synthetic example. No game, window, GPU device or host required.
use roukaku_media_core::{BlendMode, Extent2D, SceneCommand, TextureFrame};
use shinki_emu_sdk::{
    ResourceCache, SceneTextureResidency, StageCanvas,
    gpu_scene::SceneOutput,
    native::async_text::{AsyncTextClient, PendingReplacement},
    runtime::SessionResult,
};
use std::sync::Arc;

// A producer calls this before submit. Keep residency across frames and reset
// it when replacing the output. Empty sources means all sprites use full images.
pub fn prepare(
    output: &SceneOutput,
    cache: &mut SceneTextureResidency,
    canvas: StageCanvas,
    commands: &mut Vec<SceneCommand>,
) -> SessionResult<()> {
    output.prepare_sprites(cache, canvas, commands, &[])
}

// Keep the handle alongside the VM event until poll returns Some. If the
// player skips the line, cancel the same handle before discarding the event.
pub fn begin(client: &AsyncTextClient, id: u64, text: &str) -> SessionResult<PendingReplacement> {
    client.submit(id, &[(shinki_emu_abi::TEXT_DIALOGUE, text)])
}
pub fn step(
    client: &AsyncTextClient,
    pending: &mut PendingReplacement,
    skip: bool,
) -> SessionResult<Option<Vec<String>>> {
    if skip {
        client.cancel(pending);
        return Ok(None);
    }
    client.poll(pending)
}
fn main() {
    let mut cache = ResourceCache::<String, Arc<[u8]>>::new(2, 8);
    let pixels: Arc<[u8]> = Arc::from([255, 0, 0, 255]);
    assert!(cache.insert("tile".into(), pixels.clone(), pixels.len()));
    let texture = TextureFrame {
        width: 1,
        height: 1,
        rgba8: cache.get("tile").unwrap().to_vec().into(),
    };
    let canvas = StageCanvas::new(Extent2D::new(1, 1), Extent2D::new(2, 2)).unwrap();
    let mut residency = SceneTextureResidency::default();
    for expected_uploads in [1, 0] {
        let mut commands = vec![SceneCommand::Texture {
            id: "tile".into(),
            frame: texture.clone(),
            destination: canvas.viewport_rect().unwrap(),
            opacity: 1.,
            blend: BlendMode::Alpha,
        }];
        // Verify residency without creating a rendering device.
        residency.prepare(&mut commands).unwrap();
        assert_eq!(
            commands
                .iter()
                .filter(|c| matches!(c, SceneCommand::UploadTexture { .. }))
                .count(),
            expected_uploads
        );
    }
    println!("Shared texture reused across two frames");
}
