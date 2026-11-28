use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use sha2::{Digest, Sha256};
use shinki_emu_build::BuildAsset;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub(crate) fn portable(name: &str) -> Result<()> {
    ensure!(!name.is_empty() && name.len() <= 512, "invalid package path {name:?}");
    for part in name.split('/') {
        let stem = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end()
            .to_ascii_uppercase();
        if part.is_empty()
            || !part.as_bytes()[0].is_ascii_alphanumeric() && part.as_bytes()[0] != b'_'
            || !part.bytes().all(|byte| {
                byte.is_ascii() && !byte.is_ascii_control() && !b"\\:<>|?*\"".contains(&byte)
            })
            || part.ends_with(['.', ' '])
            || ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && matches!(stem.as_bytes()[3], b'1'..=b'9'))
        {
            bail!("unsafe package path {name}");
        }
    }
    Ok(())
}

pub(crate) fn plain(path: &Path) -> Result<()> {
    ensure!(
        path.is_absolute()
            && !path.components().any(|part| part == std::path::Component::ParentDir),
        "expected a normalized absolute path: {}",
        path.display()
    );
    for component in path.ancestors() {
        let metadata = fs::symlink_metadata(component)
            .with_context(|| format!("reading {}", component.display()))?;
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            ensure!(metadata.file_attributes() & 0x400 == 0, "reparse input {}", component.display());
        }
        ensure!(
            !metadata.file_type().is_symlink() && (metadata.is_file() || metadata.is_dir()),
            "linked or special input {}", component.display()
        );
    }
    Ok(())
}

pub(crate) fn sha256(path: &Path) -> Result<String> {
    plain(path)?;
    let mut reader = fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let len = reader.read(&mut buffer)?;
        if len == 0 {
            return Ok(hex::encode(hash.finalize()));
        }
        hash.update(&buffer[..len]);
    }
}

#[derive(Serialize)]
pub(crate) struct Asset {
    pub source: PathBuf,
    pub dest: String,
    pub sha256: String,
}

impl Asset {
    pub(crate) fn new(source: PathBuf, dest: String) -> Result<Self> {
        portable(&dest)?;
        let sha256 = sha256(&source)?;
        Ok(Self { source, dest, sha256 })
    }
}

pub(crate) fn asset_entries(asset: &BuildAsset, prefix: &str) -> Result<Vec<(PathBuf, String)>> {
    plain(&asset.source)?;
    portable(&asset.dest)?;
    let is_dir = asset.source.is_dir();
    ensure!(
        asset.dest.strip_prefix(prefix).is_some_and(|rest| rest.starts_with('/'))
            || is_dir && asset.dest == prefix,
        "invalid {prefix} asset: {}", asset.dest
    );
    if !is_dir {
        return Ok(vec![(asset.source.clone(), asset.dest.clone())]);
    }
    let mut files = Vec::new();
    for entry in walkdir::WalkDir::new(&asset.source).follow_links(false).sort_by_file_name() {
        let entry = entry?;
        plain(entry.path())?;
        if entry.file_type().is_file() {
            let relative = entry.path().strip_prefix(&asset.source)?
                .to_str().context("non-UTF-8 package path")?.replace('\\', "/");
            let dest = format!("{}/{relative}", asset.dest);
            portable(&dest)?;
            files.push((entry.into_path(), dest));
        }
    }
    ensure!(!files.is_empty(), "empty asset directory: {}", asset.source.display());
    Ok(files)
}
