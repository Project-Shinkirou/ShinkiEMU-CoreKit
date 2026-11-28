use crate::{CoreError, MusicaMountedVfs, error};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryLayout {
    pub screens: Vec<GalleryScreen>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryScreen {
    pub id: String,
    pub layers: Vec<GalleryLayer>,
    pub buttons: Vec<GalleryButton>,
    pub hover: Option<String>,
    pub selection: Option<GalleryLayer>,
    pub playing: Option<GalleryLayer>,
    pub initial_focus: Option<usize>,
    pub initial_selection: Option<usize>,
    pub track_group: Option<String>,
    #[serde(default)]
    pub wrap_focus: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryLayer {
    pub resource: String,
    #[serde(default)]
    pub at: [i32; 2],
    pub clip: Option<[i32; 4]>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryButton {
    pub rect: [i32; 4],
    pub action: GalleryAction,
    #[serde(default)]
    pub requires: BTreeMap<String, i64>,
    #[serde(default)]
    pub requires_viewed: Vec<String>,
    pub hover: Option<String>,
    pub thumbnail: Option<String>,
    pub locked_thumbnail: Option<String>,
    pub preview: Option<GalleryLayer>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum GalleryAction {
    Open {
        screen: String,
    },
    PreviousPage {
        screen: String,
    },
    NextPage {
        screen: String,
    },
    Back,
    View {
        images: Vec<GalleryImage>,
        #[serde(default)]
        viewed_only: bool,
    },
    Script {
        resource: String,
        label: Option<String>,
    },
    Track {
        resource: String,
        #[serde(default)]
        select_only: bool,
    },
    PlaySelected,
    Stop,
    PreviousTrack,
    NextTrack,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum GalleryImage {
    Plain(String),
    Composite(GalleryComposite),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryComposite {
    pub base: String,
    pub layers: Vec<GalleryForeground>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryForeground {
    pub resource: String,
    pub at: [i32; 2],
    pub blend: GalleryBlend,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GalleryBlend {
    Alpha,
    Screen,
    Add,
}

impl GalleryImage {
    pub fn base_uri(&self) -> &str {
        match self {
            Self::Plain(uri) => uri,
            Self::Composite(composite) => &composite.base,
        }
    }
}

impl GalleryLayout {
    pub fn load(
        root: &std::path::Path,
        path: &str,
        archive: &MusicaMountedVfs,
        width: u32,
        height: u32,
    ) -> Result<Self, CoreError> {
        let bytes = crate::resources::read_resource(root, path, 1024 * 1024)?;
        let layout: Self = serde_json::from_slice(&bytes)
            .map_err(|_| layout_error("invalid authored gallery JSON"))?;
        // Large authored galleries reference thousands of exact PAZ members.
        // The member lookup avoids a directory scan for every image.
        layout.validate(width, height, |uri| archive.entry_descriptor(uri).map(|_| ()))?;
        Ok(layout)
    }

    fn validate(
        &self,
        width: u32,
        height: u32,
        mut resource: impl FnMut(&str) -> Result<(), CoreError>,
    ) -> Result<(), CoreError> {
        if self.screens.is_empty()
            || self.screens.len() > 256
            || self.screens.iter().map(|s| s.buttons.len()).sum::<usize>() > 4096
        {
            return Err(layout_error(
                "invalid authored gallery screen or button count",
            ));
        }
        let mut ids = BTreeSet::new();
        for screen in &self.screens {
            if screen.id.is_empty() || !ids.insert(&screen.id) || screen.buttons.is_empty() {
                return Err(layout_error(
                    "gallery screens must have unique IDs and buttons",
                ));
            }
        }
        for screen in &self.screens {
            if screen.layers.is_empty() || screen.layers.len() > 32 {
                return Err(layout_error("invalid gallery layer count"));
            }
            for layer in screen
                .layers
                .iter()
                .chain(&screen.selection)
                .chain(&screen.playing)
            {
                resource(&layer.resource)?;
                if layer
                    .clip
                    .is_some_and(|rect| !inside_canvas(rect, width, height))
                {
                    return Err(layout_error(
                        "gallery layer clip is outside the logical canvas",
                    ));
                }
            }
            if let Some(uri) = &screen.hover {
                resource(uri)?;
            }
            if screen
                .initial_focus
                .is_some_and(|i| i >= screen.buttons.len())
            {
                return Err(layout_error("initial gallery focus is outside the screen"));
            }
            if screen.initial_selection.is_some_and(|i| {
                !matches!(
                    screen.buttons.get(i).map(|b| &b.action),
                    Some(GalleryAction::Track { .. })
                )
            }) {
                return Err(layout_error(
                    "initial gallery selection must be a track button",
                ));
            }
            for button in &screen.buttons {
                if !inside_canvas(button.rect, width, height) {
                    return Err(layout_error("gallery button is outside the logical canvas"));
                }
                for uri in button
                    .thumbnail
                    .iter()
                    .chain(&button.locked_thumbnail)
                    .chain(&button.hover)
                {
                    resource(uri)?;
                }
                if let Some(preview) = &button.preview {
                    resource(&preview.resource)?;
                    if preview
                        .clip
                        .is_some_and(|rect| !inside_canvas(rect, width, height))
                    {
                        return Err(layout_error(
                            "gallery preview clip is outside the logical canvas",
                        ));
                    }
                }
                if button.requires_viewed.len() > 256 {
                    return Err(layout_error("invalid viewed CG requirement count"));
                }
                for uri in &button.requires_viewed {
                    validate_viewed_uri(uri)?;
                    resource(uri)?;
                }
                match &button.action {
                    GalleryAction::Open { screen: target }
                    | GalleryAction::PreviousPage { screen: target }
                    | GalleryAction::NextPage { screen: target } => {
                        if target == &screen.id || !ids.contains(target) {
                            return Err(layout_error("invalid gallery screen destination"));
                        }
                    }
                    GalleryAction::View {
                        images,
                        viewed_only,
                    } => {
                        if images.is_empty() || images.len() > 256 {
                            return Err(layout_error("invalid gallery image count"));
                        }
                        for image in images {
                            let base = image.base_uri();
                            if *viewed_only {
                                validate_viewed_uri(base)?;
                            }
                            resource(base)?;
                            if let GalleryImage::Composite(composite) = image {
                                if composite.layers.is_empty() || composite.layers.len() > 32 {
                                    return Err(layout_error(
                                        "invalid composite CG foreground count",
                                    ));
                                }
                                for layer in &composite.layers {
                                    resource(&layer.resource)?;
                                }
                            }
                        }
                    }
                    GalleryAction::Script {
                        resource: uri,
                        label,
                    } => {
                        if !uri.starts_with("musica:/scr/") {
                            return Err(layout_error("gallery script must use the script archive"));
                        }
                        if label.as_ref().is_some_and(|value| {
                            value.is_empty()
                                || value.len() > 256
                                || value
                                    .chars()
                                    .any(|ch| ch == '#' || ch.is_control() || ch.is_whitespace())
                        }) {
                            return Err(layout_error("invalid gallery script label"));
                        }
                        resource(uri)?;
                    }
                    GalleryAction::Track { resource: uri, .. } => {
                        if !uri.starts_with("musica:/bgm/") {
                            return Err(layout_error("gallery track must use the music archive"));
                        }
                        resource(uri)?;
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
}

fn inside_canvas([x, y, w, h]: [i32; 4], width: u32, height: u32) -> bool {
    x >= 0
        && y >= 0
        && w > 0
        && h > 0
        && i64::from(x) + i64::from(w) <= i64::from(width)
        && i64::from(y) + i64::from(h) <= i64::from(height)
}

fn validate_viewed_uri(uri: &str) -> Result<(), CoreError> {
    if !uri.starts_with("musica:/bg/") {
        return Err(layout_error(
            "viewed CG requirements must use the background archive",
        ));
    }
    Ok(())
}

fn layout_error(message: &str) -> CoreError {
    error("SHINKI_EMU_MUSICA_GALLERY_LAYOUT", message)
}
