//! Common opt-in path for immutable sprite textures with explicit source rectangles.
use super::*;
use crate::StageCanvas;
use std::collections::BTreeSet;

/// Preserve original coordinates and uploads until the host accepts a resource.
/// The engine supplies its own transient-resource policy.
pub fn register_scaled_assets<E>(
    canvas: StageCanvas,
    commands: &mut Vec<SceneCommand>,
    eligible: impl Fn(&TextureFrame) -> bool,
    mut register: impl FnMut(&str, Extent, &OwnedPixelBuffer, Extent, u32) -> Result<bool, E>,
) -> Result<(), E> {
    let scale = canvas.logical_to_raster_transform();
    let mut filtered = BTreeSet::new();
    for command in commands.iter() {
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
                let SceneCommand::Sprite {
                    texture_id,
                    source: Some(crop),
                    destination,
                    ..
                } = command
                else {
                    return None;
                };
                if texture_id != resource_id || crop.width == 0 || crop.height == 0 {
                    return None;
                }
                // Sprite source coordinates remain in the original texture extent.
                let width =
                    (f64::from(frame.width) * f64::from(destination.width) * f64::from(scale.m11)
                        / f64::from(crop.width))
                    .ceil() as u32;
                let height =
                    (f64::from(frame.height) * f64::from(destination.height) * f64::from(scale.m22)
                        / f64::from(crop.height))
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
                .chunks_exact(4)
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
    commands.retain(|command| !matches!(command, SceneCommand::UploadTexture { resource_id, .. } if filtered.contains(resource_id)));
    Ok(())
}
