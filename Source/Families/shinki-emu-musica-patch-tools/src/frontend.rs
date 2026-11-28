use crate::{
    CoreError, MusicaMountedVfs, ScControlFlow, ScLineKind, ScOpcodeCatalog, ScOperand, ScScript,
    ScriptEncoding, error, gallery::{GalleryAction, GalleryLayout}, parse_sc_with_encoding,
    script_loader::{parse_script, read_expanded_script},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Native menus implemented in executable code have no SC layout table. Their
/// release preset supplies this data; script-owned menus run through direct mode.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct FrontendData {
    pub titles: Vec<TitleVariant>,
    pub replays: Vec<GalleryEntry>,
    pub movies: Vec<GalleryEntry>,
    pub cg: Vec<GalleryEntry>,
    pub bgm: Vec<GalleryEntry>,
    pub replay_index: Option<String>,
    pub movie_index: Option<String>,
    pub gallery_layout: Option<String>,
    #[serde(skip)]
    pub authored_gallery: Option<GalleryLayout>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitleVariant {
    pub background: String,
    #[serde(default)]
    pub hover: Option<String>,
    #[serde(default)]
    pub requires: BTreeMap<String, i64>,
    pub buttons: Vec<TitleButton>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitleButton {
    pub rect: [i32; 4],
    pub action: TitleAction,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleAction {
    NewGame,
    Load,
    Config,
    Memories,
    Exit,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GalleryEntry {
    pub label: String,
    pub resource: String,
    #[serde(default)]
    pub requires: BTreeMap<String, i64>,
}
fn use_discovered(entries: &mut Vec<GalleryEntry>, mut discovered: Vec<GalleryEntry>) {
    if discovered.is_empty() {
        return;
    }
    // Native membership/order wins; metadata supplies semantics the directory
    // cannot encode, including localized labels and unlock requirements.
    let metadata = std::mem::take(entries)
        .into_iter()
        .map(|entry| (entry.resource, (entry.label, entry.requires)))
        .collect::<BTreeMap<_, _>>();
    for entry in &mut discovered {
        if let Some((label, requires)) = metadata.get(&entry.resource) {
            entry.label.clone_from(label);
            entry.requires.clone_from(requires);
        }
    }
    *entries = discovered;
}
impl FrontendData {
    pub fn load(
        root: &std::path::Path,
        archive: &MusicaMountedVfs,
        json: &str,
        encoding: ScriptEncoding,
        width: u32,
        height: u32,
    ) -> Result<Self, CoreError> {
        let mut data: Self = if json.is_empty() {
            Self::default()
        } else {
            serde_json::from_str(json)
                .map_err(|_| error("SHINKI_EMU_MUSICA_FRONTEND", "invalid frontend JSON"))?
        };
        if let Some(path) = &data.gallery_layout {
            data.authored_gallery = Some(GalleryLayout::load(
                root, path, archive, width, height,
            )?);
        }
        // An explicitly identified original index contains native .chain entries.
        // Do not classify arbitrary story scripts as recollections by their names.
        for (index, entries) in [
            (&data.replay_index, &mut data.replays),
            (&data.movie_index, &mut data.movies),
        ] {
            if let Some(uri) = index {
                let script = parse_script(&read_expanded_script(archive, uri)?, encoding)?;
                let mut discovered = Vec::new();
                for line in &script.lines {
                    if let ScLineKind::Command { command } = &line.kind
                        && let ScControlFlow::Chain { target } = &command.control_flow
                    {
                        let resource = format!("musica:/scr/{target}");
                        archive.stat(&resource)?;
                        discovered.push(GalleryEntry {
                            label: target.clone(),
                            resource,
                            requires: BTreeMap::new(),
                        });
                    }
                }
                use_discovered(entries, discovered);
            }
        }
        // Physical directory entries reliably identify music, unlike replay purpose.
        let tracks = archive
            .manifest()
            .entries
            .iter()
            .filter(|entry| {
                entry.uri.starts_with("musica:/bgm/")
                    && entry
                        .uri
                        .rsplit_once('.')
                        .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("ogg"))
            })
            .map(|entry| GalleryEntry {
                label: entry.uri.rsplit('/').next().unwrap_or(&entry.uri).into(),
                resource: entry.uri.clone(),
                requires: BTreeMap::new(),
            })
            .collect::<Vec<_>>();
        use_discovered(&mut data.bgm, tracks);
        // Standalone movie wrappers have executable semantics; filenames do not.
        if data.movie_index.is_none() && data.authored_gallery.is_none() {
            let mut discovered = Vec::new();
            let mut scanned_bytes = 0usize;
            for (index, entry) in archive
                .manifest()
                .entries
                .iter()
                .filter(|e| {
                    e.uri.starts_with("musica:/scr/")
                        && e.uri
                            .rsplit_once('.')
                            .is_some_and(|(_, ext)| ext.eq_ignore_ascii_case("sc"))
                })
                .enumerate()
            {
                if index >= 4096 {
                    return Err(error(
                        "SHINKI_EMU_MUSICA_FRONTEND",
                        "movie discovery exceeds the script count bound; supply an original movie_index",
                    ));
                }
                let bytes = read_expanded_script(archive, &entry.uri)?;
                scanned_bytes = scanned_bytes
                    .checked_add(bytes.len())
                    .filter(|count| *count <= 64 * 1024 * 1024)
                    .ok_or_else(|| {
                        error(
                            "SHINKI_EMU_MUSICA_FRONTEND",
                            "movie discovery exceeds 64 MiB; supply an original movie_index",
                        )
                    })?;
                if !bytes.windows(6).any(|w| w.eq_ignore_ascii_case(b".movie")) {
                    continue;
                }
                let script = parse_sc_with_encoding(
                    &bytes,
                    &ScOpcodeCatalog::observed_musica(),
                    ScriptEncoding::detect(&bytes, encoding),
                )
                .map_err(|_| {
                    error(
                        "SHINKI_EMU_MUSICA_FRONTEND",
                        "movie script cannot be parsed",
                    )
                })?;
                let mut movie = None;
                let standalone = script.lines.iter().all(|line| match &line.kind {
                    ScLineKind::Blank | ScLineKind::Comment => true,
                    ScLineKind::Command { command } => match command.opcode.as_str() {
                        "movie" if movie.is_none() => {
                            movie = Some(command);
                            true
                        }
                        "end" | "wait" => true,
                        _ => false,
                    },
                    _ => false,
                });
                if standalone && let Some(command) = movie {
                    let label = command
                        .operands
                        .get(1)
                        .and_then(|operand| match operand {
                            ScOperand::Symbol { value } | ScOperand::Text { value } => {
                                Some(value.clone())
                            }
                            _ => None,
                        })
                        .unwrap_or_else(|| entry.uri.clone());
                    match archive.stat(&format!("musica:/mov/{label}")) {
                        Ok(_) => {}
                        Err(cause) if cause.code() == "SHINKI_EMU_VFS_NOT_FOUND" => continue,
                        Err(cause) => return Err(cause),
                    }
                    discovered.push(GalleryEntry {
                        label,
                        resource: entry.uri.clone(),
                        requires: BTreeMap::new(),
                    });
                }
            }
            use_discovered(&mut data.movies, discovered);
        }
        if data.titles.len() > 256
            || [&data.replays, &data.movies, &data.cg, &data.bgm]
                .iter()
                .any(|entries| entries.len() > 4096)
        {
            return Err(error(
                "SHINKI_EMU_MUSICA_FRONTEND",
                "frontend count exceeds bounds",
            ));
        }
        for title in &data.titles {
            archive.stat(&title.background)?;
            if let Some(hover) = &title.hover {
                archive.stat(hover)?;
            }
            if title.buttons.is_empty() || title.buttons.len() > 256 {
                return Err(error(
                    "SHINKI_EMU_MUSICA_FRONTEND",
                    "title must contain menu buttons",
                ));
            }
            for button in &title.buttons {
                let [x, y, w, h] = button.rect;
                if x < 0
                    || y < 0
                    || w <= 0
                    || h <= 0
                    || i64::from(x) + i64::from(w) > i64::from(width)
                    || i64::from(y) + i64::from(h) > i64::from(height)
                {
                    return Err(error(
                        "SHINKI_EMU_MUSICA_FRONTEND",
                        "title hit region is outside the logical canvas",
                    ));
                }
            }
        }
        for entry in data
            .replays
            .iter()
            .chain(&data.movies)
            .chain(&data.cg)
            .chain(&data.bgm)
        {
            if entry.label.is_empty() || entry.label.len() > 512 {
                return Err(error("SHINKI_EMU_MUSICA_FRONTEND", "invalid gallery label"));
            }
            archive.stat(&entry.resource)?;
        }
        Ok(data)
    }
}

/// Validates title-launch configuration and its referenced resources offline.
pub fn validate_musica_title_frontend(
    root: &std::path::Path,
    archive: &MusicaMountedVfs,
    json: &str,
    encoding: ScriptEncoding,
    width: u32,
    height: u32,
) -> Result<(), CoreError> {
    let frontend = FrontendData::load(root, archive, json, encoding, width, height)?;
    if !frontend
        .titles
        .iter()
        .any(|title| title.requires.values().all(|&value| value == 0))
    {
        return Err(error(
            "SHINKI_EMU_MUSICA_FRONTEND",
            "title configuration has no variant for a fresh game",
        ));
    }
    if let Some(layout) = &frontend.authored_gallery {
        let mut scripts = BTreeMap::<&str, BTreeSet<&str>>::new();
        for button in layout.screens.iter().flat_map(|screen| &screen.buttons) {
            if let GalleryAction::Script {
                resource,
                label: Some(label),
            } = &button.action
            {
                scripts.entry(resource).or_default().insert(label);
            }
        }
        for (uri, required_labels) in scripts {
            let script = parse_script(&read_expanded_script(archive, uri)?, encoding)?;
            let label_error = || {
                error(
                    "SHINKI_EMU_MUSICA_RUNTIME_LABEL",
                    "invalid authored gallery script label",
                )
            };
            let labels = active_labels(&script).ok_or_else(label_error)?;
            if required_labels
                .iter()
                .any(|label| !labels.contains_key(*label))
            {
                return Err(label_error());
            }
        }
    }
    Ok(())
}

fn active_labels(script: &ScScript) -> Option<BTreeMap<&str, u32>> {
    if script.schema != crate::MUSICA_SCRIPT_IR_SCHEMA {
        return None;
    }
    let mut labels = BTreeMap::new();
    for (line_index, line) in script.lines.iter().enumerate() {
        let ScLineKind::Command { command } = &line.kind else {
            continue;
        };
        if command.encoding != script.encoding {
            return None;
        }
        if line
            .language_guard
            .is_some_and(|language| language != script.encoding.language())
        {
            continue;
        }
        if let ScControlFlow::Label { id } = &command.control_flow {
            let target = u32::try_from(line_index + 1).ok()?;
            if labels.insert(id.as_str(), target).is_some() {
                return None;
            }
        }
    }
    Some(labels)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_indexes_and_standalone_movies_discover_entries_without_name_patterns() {
        let root = tempfile::tempdir().unwrap();
        crate::test_fixture::game(root.path(), b".end\r\n");
        crate::test_fixture::assets(
            root.path(),
            "scr",
            &[
                ("test.sc", b".end\r\n"),
                ("index.sc", b".chain recollection.sc\r\n.end\r\n"),
                ("recollection.sc", b".message 1   Memory\r\n.end\r\n"),
                (
                    "standalone.sc",
                    b".movie 1 authored.avi 640 360 t\r\n.end\r\n",
                ),
                (
                    "story.sc",
                    b".message 1   Story\r\n.movie 1 authored.avi 640 360 t\r\n.end\r\n",
                ),
            ],
        );
        // Discovery reads the PAZ directory, not the movie payload or decoder.
        crate::test_fixture::asset(root.path(), "mov", "authored.avi", b"directory-fixture");
        let archive = crate::mount_musica(root.path(), std::path::Path::new("key.toml")).unwrap();
        let data = FrontendData::load(
            root.path(),
            &archive,
            r#"{"replay_index":"musica:/scr/index.sc"}"#,
            crate::ScriptEncoding::ShiftJis,
            640,
            360,
        )
        .unwrap();
        assert_eq!(data.replays.len(), 1);
        assert_eq!(data.replays[0].resource, "musica:/scr/recollection.sc");
        assert_eq!(data.movies.len(), 1);
        assert_eq!(data.movies[0].resource, "musica:/scr/standalone.sc");
        assert_eq!(data.movies[0].label, "authored.avi");
        assert!(FrontendData::load(root.path(), &archive, r#"{"titles":[{"background":"musica:/mov/authored.avi","buttons":[{"rect":[600,0,100,40],"action":"exit"}]}]}"#, crate::ScriptEncoding::ShiftJis, 640, 360).is_err());
    }
}
