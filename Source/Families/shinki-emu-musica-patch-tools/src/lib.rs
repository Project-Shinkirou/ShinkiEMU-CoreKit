//! Offline PAZ inspection, SC localization, and title/gallery validation.
//! Game execution and patch transaction writes are owned by the callers.

mod archive;
mod embed;
mod frontend;
pub mod gallery;
mod localization;
mod message;
mod name_resources;
mod paz;
mod profile;
mod resources;
mod script_loader;

pub use archive::*;
pub use embed::{decode_sc_literal, embed_sc_localization};
pub use frontend::{FrontendData, GalleryEntry, TitleAction, TitleButton, TitleVariant, validate_musica_title_frontend};
pub use localization::MusicaTranslationTable;
pub use message::*;
pub use name_resources::MusicaNameResources;
pub use paz::*;
pub use profile::{MusicaTextureOverrides, mount_musica, mount_musica_with_resources};
pub use resources::MusicaResourcePaths;
pub use script_loader::{LoadedScript, ScriptValidation, load_script, read_expanded_script, validate_musica_script};
pub use shinki_emu_musica_format::{
    ArchiveEntryDescriptor, MAX_ENTRY_BYTES, MAX_INDEX_BYTES, MUSICA_SCRIPT_IR_SCHEMA,
    PazRoleScheme, ScCensus, ScCommand, ScControlFlow, ScControlFlowKind, ScLine, ScLineKind,
    ScOpcodeCatalog, ScOpcodeSpec, ScOperand, ScParseError, ScScript, ScriptEncoding, SourceSpan,
    disassemble_sc, encode_sc, musica_display_cstr_hash, musica_display_hash, parse_sc,
    parse_sc_with_encoding,
};
pub use shinki_emu_sdk::CoreError;

pub const MUSICA_READER_ID: &str = "shinki.emu.musica.paz.v1";
pub const MUSICA_DECRYPT_PROVIDER_ID: &str = "shinki.emu.musica.paz.decrypt.v1";
pub const MUSICA_DECRYPT_DESCRIPTOR_SCHEMA: &str = "shinki.emu.musica.paz.decrypt_descriptor.v1";

fn error(code: &'static str, message: &str) -> CoreError {
    CoreError::invalid(code, message)
}

#[cfg(test)]
mod test_fixture;
