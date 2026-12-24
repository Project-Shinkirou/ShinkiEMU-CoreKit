//! Common opt-in path for immutable sprite textures in hosted scenes.
use super::*;
use crate::StageCanvas;
use std::collections::BTreeSet;

/// Preserve original coordinates and uploads until the host accepts a resource.
/// The engine supplies its own transient-resource policy.
pub fn register_scaled_assets<E>(
    canvas: StageCanvas,
    commands: &mut Vec<SceneCommand>,
    eligible: impl Fn(&TextureFrame) -> bool,
    register: impl FnMut(&str, Extent, &OwnedPixelBuffer, Extent, u32) -> Result<bool, E>,
) -> Result<(), E> {
    let uploads = commands.len();
    register_uploads(canvas, commands, uploads, false, eligible, register)
}

impl SceneOutput {
    /// Prepare static textures and request optional host scaling in one step.
    /// Pass an empty slice for whole sprites, or one crop per input command.
    #[cfg(feature = "image")]
    pub fn prepare_sprites(
        &self,
        cache: &mut crate::SceneTextureResidency,
        canvas: StageCanvas,
        commands: &mut Vec<SceneCommand>,
        sources: &[Option<RectI>],
    ) -> Result<(), SessionError> {
        let original_len = commands.len();
        cache
            .prepare_with_sources(commands, sources)
            .map_err(|e| SessionError::invalid("SDK_TEXTURE_RESIDENCY", e.to_string()))?;
        self.register_new_sprites(canvas, commands, original_len)
    }

    /// Call immediately after residency preparation. Only newly prepended uploads
    /// are eligible. A missing source rectangle denotes the entire texture.
    pub fn register_new_sprites(
        &self,
        canvas: StageCanvas,
        commands: &mut Vec<SceneCommand>,
        original_len: usize,
    ) -> Result<(), SessionError> {
        if canvas.logical() == canvas.raster() || !self.supports_asset_filter() {
            return Ok(());
        }
        let uploads = commands.len().saturating_sub(original_len);
        register_uploads(
            canvas,
            commands,
            uploads,
            true,
            |_| true,
            |id, source, pixels, target, flags| {
                self.register_filtered_asset(id, source, pixels, target, flags)
            },
        )
    }
}

fn register_uploads<E>(
    canvas: StageCanvas,
    commands: &mut Vec<SceneCommand>,
    uploads: usize,
    whole: bool,
    eligible: impl Fn(&TextureFrame) -> bool,
    mut register: impl FnMut(&str, Extent, &OwnedPixelBuffer, Extent, u32) -> Result<bool, E>,
) -> Result<(), E> {
    let scale = canvas.logical_to_raster_transform();
    let mut filtered = BTreeSet::new();
    for command in &commands[..uploads] {
        let SceneCommand::UploadTexture { resource_id, frame } = command else {
            continue;
        };
        if !eligible(frame) {
            continue;
        }
        let source_extent = Extent {
            width: frame.width,
            height: frame.height,
        };
        let target = commands
            .iter()
            .filter_map(|command| {
                let (SceneCommand::SampledSprite {
                    texture_id,
                    source: crop,
                    destination,
                    ..
                }
                | SceneCommand::Sprite {
                    texture_id,
                    source: crop,
                    destination,
                    ..
                }) = command
                else {
                    return None;
                };
                let (cw, ch) = match crop {
                    Some(rect) => (rect.width, rect.height),
                    None if whole => (frame.width, frame.height),
                    None => return None,
                };
                if texture_id != resource_id || cw == 0 || ch == 0 {
                    return None;
                }
                // Sprite source coordinates remain in the original texture extent.
                let width =
                    (f64::from(frame.width) * f64::from(destination.width) * f64::from(scale.m11)
                        / f64::from(cw))
                    .ceil() as u32;
                let height =
                    (f64::from(frame.height) * f64::from(destination.height) * f64::from(scale.m22)
                        / f64::from(ch))
                    .ceil() as u32;
                let width = width.max(frame.width);
                let height = height.max(frame.height);
                ((width > frame.width || height > frame.height)
                    && width <= MAX_RENDER_EXTENT
                    && height <= MAX_RENDER_EXTENT
                    && u64::from(width) * u64::from(height) * 4 <= GPU_MAX_IMAGE_BYTES as u64)
                    .then_some(Extent { width, height })
            })
            .max_by_key(|extent| u64::from(extent.width) * u64::from(extent.height));
        if let Some(target) = target {
            let flags = if frame
                .rgba8
                .as_ref()
                .as_chunks::<4>()
                .0
                .iter()
                .all(|pixel| pixel[3] == 255)
            {
                GPU_ASSET_FILTER_OPAQUE
            } else {
                GPU_ASSET_FILTER_ALPHA_SAFE
            };
            if register(resource_id, source_extent, &frame.rgba8, target, flags)? {
                filtered.insert(resource_id.clone());
            }
        }
    }
    let mut remaining = uploads;
    commands.retain(|command| {
        if remaining == 0 { return true; }
        remaining -= 1;
        !matches!(command, SceneCommand::UploadTexture { resource_id, .. } if filtered.contains(resource_id))
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use roukaku_media_core::Extent2D;
    fn canvas() -> StageCanvas {
        StageCanvas::new(Extent2D::new(8, 8), Extent2D::new(16, 16)).unwrap()
    }
    fn scene(alpha: u8, crop: Option<RectI>) -> Vec<SceneCommand> {
        vec![
            SceneCommand::UploadTexture {
                resource_id: "a".into(),
                frame: TextureFrame {
                    width: 2,
                    height: 1,
                    rgba8: vec![0, 0, 0, alpha, 0, 0, 0, 255].into(),
                },
            },
            SceneCommand::Sprite {
                id: "sprite".into(),
                texture_id: "a".into(),
                source: crop,
                destination: RectI::new(0, 0, 2, 1),
                opacity: 1.,
                blend: BlendMode::Alpha,
            },
        ]
    }
    #[test]
    fn full_image_fallback_and_alpha() {
        let mut commands = scene(17, None);
        register_uploads(
            canvas(),
            &mut commands,
            1,
            true,
            |_| true,
            |_, _, _, target, flags| {
                assert_eq!((target.width, target.height), (4, 2));
                assert_eq!(flags, GPU_ASSET_FILTER_ALPHA_SAFE);
                Ok::<_, ()>(false)
            },
        )
        .unwrap();
        assert!(matches!(commands[0], SceneCommand::UploadTexture { .. }));
        register_uploads(
            canvas(),
            &mut commands,
            1,
            true,
            |_| true,
            |_, _, _, _, _| Ok::<_, ()>(true),
        )
        .unwrap();
        assert!(matches!(
            commands.as_slice(),
            [SceneCommand::Sprite { source: None, .. }]
        ));
    }
    #[test]
    fn crop_and_transient_policy() {
        let mut commands = scene(255, Some(RectI::new(0, 0, 1, 1)));
        register_scaled_assets::<()>(canvas(), &mut commands, |_| false, |_, _, _, _, _| panic!())
            .unwrap();
        assert_eq!(commands.len(), 2);
        register_scaled_assets(
            canvas(),
            &mut commands,
            |_| true,
            |_, _, _, target, flags| {
                assert_eq!((target.width, target.height), (8, 2));
                assert_eq!(flags, GPU_ASSET_FILTER_OPAQUE);
                Ok::<_, ()>(true)
            },
        )
        .unwrap();
        assert_eq!(commands.len(), 1);
        for crop in [None, Some(RectI::new(0, 0, 0, 1))] {
            let mut commands = scene(255, crop);
            register_scaled_assets::<()>(
                canvas(),
                &mut commands,
                |_| true,
                |_, _, _, _, _| panic!(),
            )
            .unwrap();
            assert_eq!(commands.len(), 2);
        }
    }
    #[test]
    fn failed_registration_preserves_commands() {
        let mut commands = scene(255, None);
        assert!(
            register_uploads(
                canvas(),
                &mut commands,
                1,
                true,
                |_| true,
                |_, _, _, _, _| Err(())
            )
            .is_err()
        );
        assert_eq!(commands.len(), 2);
        register_uploads::<()>(
            canvas(),
            &mut commands,
            0,
            true,
            |_| true,
            |_, _, _, _, _| panic!(),
        )
        .unwrap();
    }
}
