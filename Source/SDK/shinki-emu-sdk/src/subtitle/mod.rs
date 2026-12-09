mod color;

pub use color::{VideoColorSpace, YcbcrMatrix};
use rassa_core::{ImagePlane, Size};
use rassa_fonts::{AttachedFontProvider, FontAttachment, FontMatch, FontProvider, FontQuery};
use std::{cell::Cell, fmt, sync::Arc};

#[derive(Clone)]
pub struct FontData {
    /// Attachment label, not a substitute for the font's internal family name.
    pub name: String,
    pub bytes: Arc<[u8]>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Stage {
    Initialize,
    Fonts,
    Parse,
    Render,
    Color,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorKind {
    Version,
    Input,
    Native,
    MissingFont,
    MissingGlyph,
    Bounds,
    Memory,
    ColorSpace,
}

/// Contains only a safe category and stage, never native diagnostic text.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SubtitleError {
    pub kind: ErrorKind,
    pub stage: Stage,
}
impl SubtitleError {
    pub(crate) const fn new(kind: ErrorKind, stage: Stage) -> Self {
        Self { kind, stage }
    }
}
impl fmt::Display for SubtitleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "subtitle {:?} at {:?}", self.kind, self.stage)
    }
}
impl std::error::Error for SubtitleError {}

/// Position-only changes do not require
/// uploading masks again; both positions and colors belong to ordered runs.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FrameChange {
    Unchanged,
    Positions,
    Content,
}

pub struct SubtitleFrame<'a> {
    pub changed: bool,
    pub change: FrameChange,
    pub matrix: YcbcrMatrix,
    pub runs: Vec<BitmapRun<'a>>,
}

#[derive(Clone, Copy, Debug)]
pub struct BitmapRun<'a> {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
    pub stride: usize,
    /// Packed 0xRRGGBBAA, with inverted ASS alpha (0 is opaque).
    pub color: u32,
    /// Exact `stride * (h - 1) + w` bytes; padding is initialized but not
    /// coverage. Consume only `w` bytes of each row. Borrowed until next render.
    pub alpha: &'a [u8],
}
impl BitmapRun<'_> {
    pub fn opacity(&self) -> u8 {
        255 - (self.color as u8)
    }
    /// Effective 8-bit straight alpha at a valid mask pixel, rounded to nearest.
    pub fn pixel_alpha(&self, coverage: u8) -> u8 {
        ((u16::from(coverage) * u16::from(self.opacity()) + 127) / 255) as u8
    }
    /// Straight RGBA for actual SDR video metadata; mask coverage is separate.
    pub fn rgba_for_video(
        &self,
        matrix: YcbcrMatrix,
        video: VideoColorSpace,
    ) -> Result<[u8; 4], SubtitleError> {
        let rgb = matrix.rgb_for_video(
            [
                (self.color >> 24) as u8,
                (self.color >> 16) as u8,
                (self.color >> 8) as u8,
            ],
            video,
        )?;
        Ok([rgb[0], rgb[1], rgb[2], self.opacity()])
    }
}

struct PrivateFonts {
    provider: AttachedFontProvider,
    missing: Cell<bool>,
    aliases: std::collections::HashMap<String, String>,
}

impl FontProvider for PrivateFonts {
    fn resolve(&self, query: &FontQuery) -> FontMatch {
        let mut font = self.provider.resolve(query);
        if font.path.is_none() {
            if let Some(family) = self.aliases.get(&query.family.to_lowercase()) {
                let mut alias = query.clone();
                alias.family.clone_from(family);
                font = self.provider.resolve(&alias);
            }
        }
        if font.path.is_none() {
            self.missing.set(true);
        }
        font
    }
}

pub struct AssRenderer {
    track: rassa_parse::ParsedTrack,
    renderer: rassa_render::RenderEngine,
    fonts: PrivateFonts,
    _font_directory: Option<tempfile::TempDir>,
    matrix: YcbcrMatrix,
    planes: Vec<ImagePlane>,
    last: Option<(u64, Size, Size)>,
}

impl AssRenderer {
    pub fn new(ass_utf8: &[u8], fonts: &[FontData]) -> Result<Self, SubtitleError> {
        Self::with_cache_directory(ass_utf8, fonts, None)
    }

    pub fn with_cache_directory(
        ass_utf8: &[u8],
        fonts: &[FontData],
        cache_directory: Option<&std::path::Path>,
    ) -> Result<Self, SubtitleError> {
        let script = std::str::from_utf8(ass_utf8)
            .ok()
            .filter(|script| !script.is_empty() && !script.contains('\0'))
            .ok_or(SubtitleError::new(ErrorKind::Input, Stage::Parse))?;
        let mut track = rassa_parse::parse_script_text(script)
            .map_err(|_| SubtitleError::new(ErrorKind::Input, Stage::Parse))?;
        track.attachments.clear();
        let matrix = YcbcrMatrix::from_native(track.ycbcr_matrix as i32)?;
        let mut aliases = std::collections::HashMap::new();
        let attachments = fonts
            .iter()
            .enumerate()
            .map(|(index, font)| {
                if font.name.is_empty() || font.name.contains('\0') || font.bytes.is_empty() {
                    return Err(SubtitleError::new(ErrorKind::Input, Stage::Fonts));
                }
                let face = ttf_parser::Face::parse(&font.bytes, 0)
                    .map_err(|_| SubtitleError::new(ErrorKind::Input, Stage::Fonts))?;
                use ttf_parser::name_id::{
                    FAMILY, FULL_NAME, POST_SCRIPT_NAME, TYPOGRAPHIC_FAMILY,
                };
                let names = |id| {
                    face.names().into_iter().filter_map(move |name| {
                        (name.name_id == id).then(|| name.to_string()).flatten()
                    })
                };
                let family = names(TYPOGRAPHIC_FAMILY)
                    .next()
                    .or_else(|| names(FAMILY).next())
                    .ok_or(SubtitleError::new(ErrorKind::Input, Stage::Fonts))?;
                for alias in names(FAMILY)
                    .chain(names(FULL_NAME))
                    .chain(names(POST_SCRIPT_NAME))
                {
                    aliases
                        .entry(alias.to_lowercase())
                        .or_insert_with(|| family.clone());
                }
                Ok(FontAttachment {
                    name: format!("font-{index}.ttf"),
                    data: font.bytes.to_vec(),
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let font_directory = if attachments.is_empty() {
            None
        } else {
            Some(
                match cache_directory {
                    Some(path) => tempfile::tempdir_in(path),
                    None => tempfile::tempdir(),
                }
                .map_err(|_| SubtitleError::new(ErrorKind::Input, Stage::Fonts))?,
            )
        };
        let provider = font_directory
            .as_ref()
            .map(|directory| {
                AttachedFontProvider::from_attachments_in_dir(&attachments, Some(directory.path()))
            })
            .unwrap_or_default();
        Ok(Self {
            track,
            renderer: rassa_render::RenderEngine::new(),
            fonts: PrivateFonts {
                provider,
                missing: Cell::new(false),
                aliases,
            },
            _font_directory: font_directory,
            matrix,
            planes: Vec::new(),
            last: None,
        })
    }

    pub fn render(
        &mut self,
        position_ms: u64,
        storage: (u32, u32),
        raster: (u32, u32),
    ) -> Result<SubtitleFrame<'_>, SubtitleError> {
        let storage = render_size(storage)?;
        let raster = render_size(raster)?;
        let key = (position_ms, storage, raster);
        let mut change = FrameChange::Unchanged;
        if self.last != Some(key) {
            let timestamp = i64::try_from(position_ms).map_err(|_| bounds())?;
            let mut config = rassa_render::default_renderer_config(&self.track);
            config.frame = raster;
            config.storage = storage;
            self.fonts.missing.set(false);
            let mut planes = self.renderer.render_frame_with_provider_and_config(
                &self.track,
                &self.fonts,
                timestamp,
                &config,
            );
            if self.fonts.missing.get() {
                return Err(SubtitleError::new(ErrorKind::MissingFont, Stage::Render));
            }
            planes.retain(|plane| plane.size.width > 0 && plane.size.height > 0);
            let mut mask_bytes = 0usize;
            for plane in &planes {
                let run = bitmap_run(plane)?;
                mask_bytes = mask_bytes.checked_add(run.alpha.len()).ok_or_else(bounds)?;
            }
            if mask_bytes > 64 * 1024 * 1024 {
                return Err(bounds());
            }
            if self.last.is_none() || !same_masks(&self.planes, &planes) {
                change = FrameChange::Content;
            } else if self.planes != planes {
                change = FrameChange::Positions;
            }
            self.planes = planes;
            self.last = Some(key);
        }
        Ok(SubtitleFrame {
            changed: change != FrameChange::Unchanged,
            change,
            matrix: self.matrix,
            runs: self
                .planes
                .iter()
                .map(bitmap_run)
                .collect::<Result<_, _>>()?,
        })
    }
}

fn same_masks(previous: &[ImagePlane], current: &[ImagePlane]) -> bool {
    previous.len() == current.len()
        && previous
            .iter()
            .zip(current)
            .all(|(a, b)| a.size == b.size && a.stride == b.stride && a.bitmap == b.bitmap)
}

fn bitmap_run(plane: &ImagePlane) -> Result<BitmapRun<'_>, SubtitleError> {
    let x = u32::try_from(plane.destination.x).map_err(|_| bounds())?;
    let y = u32::try_from(plane.destination.y).map_err(|_| bounds())?;
    let w = u32::try_from(plane.size.width).map_err(|_| bounds())?;
    let h = u32::try_from(plane.size.height).map_err(|_| bounds())?;
    let stride = usize::try_from(plane.stride).map_err(|_| bounds())?;
    if stride < w as usize {
        return Err(bounds());
    }
    let len = stride
        .checked_mul(h as usize - 1)
        .and_then(|offset| offset.checked_add(w as usize))
        .ok_or_else(bounds)?;
    let alpha = plane.bitmap.get(..len).ok_or_else(bounds)?;
    Ok(BitmapRun {
        x,
        y,
        w,
        h,
        stride,
        color: plane.color.0,
        alpha,
    })
}

fn render_size((width, height): (u32, u32)) -> Result<Size, SubtitleError> {
    if width == 0 || height == 0 || width > 8192 || height > 8192 {
        return Err(bounds());
    }
    Ok(Size {
        width: width as i32,
        height: height as i32,
    })
}

fn bounds() -> SubtitleError {
    SubtitleError::new(ErrorKind::Bounds, Stage::Render)
}
