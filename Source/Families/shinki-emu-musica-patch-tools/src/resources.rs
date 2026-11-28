use crate::CoreError;
use serde::{Deserialize, Serialize};
use std::path::{Component, Path, PathBuf};

/// Physical sources do not rename archive roles or the stable musica:/ URIs.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MusicaResourcePaths {
    #[serde(default)]
    pub scr_archive: String,
    #[serde(default)]
    pub sys_archive: String,
    #[serde(default)]
    pub script_directory: String,
}

pub(crate) fn relative_resource(path: &str) -> Result<(), CoreError> {
    if path.is_empty()
        || path.len() > 4096
        || path.contains(['\\', ':', '\0'])
        || path
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
        || Path::new(path)
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(CoreError::invalid(
            "SHINKI_EMU_MUSICA_RESOURCE_PATH",
            "resource path must be game-relative",
        ));
    }
    Ok(())
}

pub(crate) fn resource_file(root: &Path, relative: &str) -> Result<PathBuf, CoreError> {
    relative_resource(relative)?;
    shinki_emu_sdk::resolve_game_file(root, relative).map_err(|_| {
        CoreError::invalid(
            "SHINKI_EMU_MUSICA_RESOURCE_PATH",
            "resource file is missing or outside the game directory",
        )
    })
}

pub(crate) fn read_resource(root: &Path, relative: &str, limit: u64) -> Result<Vec<u8>, CoreError> {
    use std::io::Read;
    let path = resource_file(root, relative)?;
    let file = std::fs::File::open(path).map_err(|_| {
        CoreError::invalid(
            "SHINKI_EMU_MUSICA_RESOURCE_READ",
            "resource cannot be opened",
        )
    })?;
    let mut bytes = Vec::new();
    file.take(limit + 1).read_to_end(&mut bytes).map_err(|_| {
        CoreError::invalid("SHINKI_EMU_MUSICA_RESOURCE_READ", "resource cannot be read")
    })?;
    if bytes.len() as u64 > limit {
        return Err(CoreError::invalid(
            "SHINKI_EMU_MUSICA_RESOURCE_BOUND",
            "resource exceeds the supported byte bound",
        ));
    }

    Ok(bytes)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_external_and_ambiguous_paths() {
        for path in [
            "", "../a", "a/../b", "/a", "C:/a", "a\\b", "a//b", "a/./b", "a\0b",
        ] {
            assert!(relative_resource(path).is_err());
        }
        assert!(relative_resource("localized/scripts").is_ok());
    }
}
