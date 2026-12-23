//! Same-directory staging for a single file. The engine validates names,
//! chooses the destination and orders multi-file updates.
use std::{
    io::{self, Write},
    path::Path,
    time::SystemTime,
};
use tempfile::NamedTempFile;

pub fn stage_bytes(
    dir: &Path,
    bytes: &[u8],
    modified: Option<SystemTime>,
) -> io::Result<NamedTempFile> {
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(bytes)?;
    if let Some(time) = modified {
        file.as_file().set_modified(time)?;
    }
    file.as_file().sync_all()?;
    Ok(file)
}
/// Replace only a known target. For a new slot use stage_bytes and persist_noclobber.
pub fn replace_file(path: &Path, bytes: &[u8], modified: Option<SystemTime>) -> io::Result<()> {
    let dir = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    stage_bytes(dir, bytes, modified)?
        .persist(path)
        .map_err(|e| e.error)?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keep_unknown_slot_and_clean_up_on_abort() {
        let root = tempfile::tempdir().unwrap();
        let slot = root.path().join("slot");
        std::fs::write(&slot, b"old").unwrap();
        assert!(
            stage_bytes(root.path(), b"new", None)
                .unwrap()
                .persist_noclobber(&slot)
                .is_err()
        );
        drop(stage_bytes(root.path(), b"uncommitted", None).unwrap());
        assert_eq!(std::fs::read(&slot).unwrap(), b"old");
        replace_file(&slot, b"new", None).unwrap();
        assert_eq!(std::fs::read(&slot).unwrap(), b"new");
        assert_eq!(std::fs::read_dir(root.path()).unwrap().count(), 1);
        assert!(replace_file(&root.path().join("missing/file"), b"x", None).is_err());
    }
}
