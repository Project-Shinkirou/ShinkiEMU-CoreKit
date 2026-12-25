//! Optional shared facilities for ported emulator cores, independent of engine sessions.
#[cfg(feature = "runtime")]
pub use shinki_emu_input as input;
#[cfg(feature = "afs")]
pub use shinki_emu_formats::afs;
#[cfg(feature = "psp")]
pub use shinki_emu_formats::psp;
#[cfg(feature = "audio")]
mod audio;
#[cfg(feature = "audio")]
pub use audio::decode_audio;
#[cfg(feature = "audio-converter")]
mod device_audio;
#[cfg(feature = "audio-converter")]
pub use device_audio::NativeAudioConverter;
#[cfg(feature = "archive")]
mod archive;
#[cfg(feature = "archive")]
mod profile;
#[cfg(feature = "archive")]
pub use profile::{read_configured_profile_bytes, read_game_profile, resolve_game_file};
#[cfg(feature = "cache")]
mod cache;
mod error;
mod stage;
#[cfg(feature = "storage")]
pub mod storage;
#[cfg(feature = "archive")]
pub use archive::*;
#[cfg(feature = "cache")]
pub use cache::*;
#[cfg(feature = "image")]
mod scene_textures;
#[cfg(feature = "text")]
mod text;
#[cfg(feature = "image")]
mod texture;

pub use error::CoreError;
#[cfg(feature = "gpu-render")]
pub mod gpu_scene;
#[cfg(feature = "gpu-render")]
pub use roukaku_platform_common::{WgpuOffscreenRenderer, native_wgpu_instance};
#[cfg(feature = "image")]
pub use scene_textures::SceneTextureResidency;
pub use stage::{StageCanvas, TextureAsset};
#[cfg(feature = "text")]
pub use text::{TextOutline, TextScene, TextSceneLayout, packaged_font};
#[cfg(feature = "image")]
pub use texture::TextureCache;

#[cfg(feature = "video")]
pub mod video;

#[cfg(feature = "subtitle")]
pub use roukaku_subtitle as subtitle;
#[cfg(feature = "subtitle")]
mod subtitle_scene;
#[cfg(feature = "subtitle")]
pub use subtitle_scene::AssScene;

#[cfg(feature = "runtime")]
pub mod runtime;

#[cfg(feature = "device-audio")]
mod native_audio;
#[cfg(feature = "device-audio")]
pub use native_audio::{NativeAudioOutput, NativeAudioProgressReader};
#[cfg(any(
    feature = "device-audio",
    all(feature = "runtime", target_env = "ohos")
))]
pub use runtime::audio::NativeAudioProgress;

#[cfg(all(target_os = "android", feature = "device-audio"))]
pub mod android_audio;

#[cfg(feature = "runtime")]
pub mod native;
#[cfg(feature = "resources")]
pub use shinki_emu_resources::ResourceCache;
#[cfg(feature = "runtime")]
pub mod host_audio;

#[cfg(feature = "runtime")]
pub mod presentation;

#[cfg(feature = "runtime")]
pub mod native_input;
