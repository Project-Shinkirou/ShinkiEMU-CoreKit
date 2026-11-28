use super::*;
use crate::test_fixture::FIXTURE_ARCHIVE_ROLES;
use roukaku_core::Hash256;
use shinki_emu_musica_keys::{MUSICA_KEY_FILE, MUSICA_KEY_SCHEMA, MusicaArchiveKey};
use std::fs::File;

fn key_file() -> MusicaKeyFile {
    MusicaKeyFile {
        schema: MUSICA_KEY_SCHEMA.into(),
        paz_version: 2,
        index_size_xor: 123,
        rc4_skip_crc: false,
        archive_keys: FIXTURE_ARCHIVE_ROLES
            .into_iter()
            .map(|role| {
                (
                    role.into(),
                    MusicaArchiveKey {
                        required: true,
                        index_key_hex: "01aB23CD".into(),
                        data_key_hex: if role == "mov" {
                            String::new()
                        } else {
                            "aB0123cd".into()
                        },
                        type_passwords: BTreeMap::new(),
                        archive_xor: Some(123),
                        video_key_hex: None,
                    },
                )
            })
            .collect(),
        texture_overrides: BTreeMap::new(),
        texture_variants: BTreeMap::new(),
    }
}

#[test]
fn validated_keys_decode_into_paz_role_schemes() {
    let mut key = key_file();
    key.archive_keys.get_mut("bg").unwrap().type_passwords = BTreeMap::from([
        ("png".into(), "public-image-password".into()),
        ("sc".into(), "public-script-password".into()),
    ]);
    key.archive_keys.get_mut("mov").unwrap().type_passwords = BTreeMap::from([
        ("avi".into(), "public-movie-password".into()),
        ("ogg".into(), "public-audio-password".into()),
    ]);
    key.archive_keys.get_mut("mov").unwrap().video_key_hex = Some("aB".repeat(256));
    key.validate().unwrap();
    let schemes = into_schemes(&key);
    assert_eq!(schemes["bg"].index_key, [1, 0xab, 0x23, 0xcd]);
    assert_eq!(schemes["bg"].data_key, [0xab, 1, 0x23, 0xcd]);
    assert!(schemes["mov"].data_key.is_empty());
    assert_eq!(schemes["mov"].video_key, Some([0xab; 256]));
    assert_eq!(schemes["mov"].archive_xor, Some(123));
    assert_eq!(
        schemes["mov"].type_passwords["avi"],
        "public-movie-password"
    );
    assert_eq!(schemes["bg"].type_passwords["png"], "public-image-password");
    assert!(!schemes["bg"].rc4_skip_crc);
    MusicaPazDecryptProvider::new(Hash256::from_sha256(b"public-test"), schemes).unwrap();
}

#[test]
fn canonical_toml_mount_preserves_raw_hash_decryption_and_path_confinement() {
    let root = tempfile::tempdir().unwrap();
    crate::test_fixture::game(root.path(), b".end\r\n");
    let path = root.path().join(MUSICA_KEY_FILE);
    let original = fs::read(&path).unwrap();
    let archive = mount_musica(root.path(), Path::new(MUSICA_KEY_FILE)).unwrap();
    assert_eq!(
        archive.manifest().private_profile_hash,
        Hash256::from_sha256(&original)
    );
    assert_eq!(
        archive.manifest().mount_profile_hash,
        Hash256::from_sha256(&original)
    );
    assert_eq!(
        archive.manifest().entries.len(),
        FIXTURE_ARCHIVE_ROLES.len()
    );
    assert_eq!(
        archive
            .read_range("musica:/scr/test.sc", 0, 6)
            .unwrap()
            .bytes
            .as_slice(),
        b".end\r\n"
    );
    let mut changed = original.clone();
    changed.extend_from_slice(b"\n# public formatting change\n");
    let outside = tempfile::NamedTempFile::new().unwrap();
    fs::write(outside.path(), &changed).unwrap();
    let external = mount_musica(root.path(), outside.path()).unwrap();
    assert_eq!(
        external.manifest().mount_profile_hash,
        Hash256::from_sha256(&changed)
    );
    assert_ne!(
        archive.manifest().mount_profile_hash,
        external.manifest().mount_profile_hash
    );
    assert_eq!(
        mount_musica(root.path(), Path::new("../key.toml"))
            .err()
            .unwrap()
            .code(),
        "SHINKI_EMU_PROFILE_PATH"
    );
    fs::write(&path, b"{\"schema\":\"shinki.emu.musica.profile.v1\"}").unwrap();
    assert_eq!(
        mount_musica(root.path(), &path).err().unwrap().code(),
        "SHINKI_EMU_PROFILE_FORMAT"
    );
    assert_eq!(fs::read(outside.path()).unwrap(), changed);
}

#[test]
fn canonical_toml_texture_resolution_preserves_file_bounds() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("hd")).unwrap();
    let path = root.path().join("hd/BG.png");
    fs::write(&path, [1, 2, 3]).unwrap();
    let mut key = key_file();
    key.texture_overrides
        .insert("musica:/bg/BG.png".into(), "hd/BG.png".into());
    key.validate().unwrap();
    let resolved = resolve_texture_overrides(&key, root.path()).unwrap();
    assert_eq!(resolved["musica:/bg/BG.png"], path.canonicalize().unwrap());
    for size in [0, MAX_TEXTURE_OVERRIDE_BYTES + 1] {
        File::options()
            .write(true)
            .open(&path)
            .unwrap()
            .set_len(size)
            .unwrap();
        assert_eq!(
            resolve_texture_overrides(&key, root.path())
                .err()
                .unwrap()
                .code(),
            "SHINKI_EMU_MUSICA_TEXTURE_OVERRIDE_BOUND"
        );
    }
    key.texture_overrides
        .insert("musica:/bg/BG.png".into(), "hd/missing.png".into());
    assert_eq!(
        resolve_texture_overrides(&key, root.path())
            .err()
            .unwrap()
            .code(),
        "SHINKI_EMU_MUSICA_TEXTURE_OVERRIDE_PATH"
    );
}

#[test]
fn canonical_key_errors_preserve_codes_and_do_not_echo_private_details() {
    for code in [
        "SHINKI_EMU_PROFILE_MISSING",
        "SHINKI_EMU_PROFILE_PERMISSION",
        "SHINKI_EMU_PROFILE_OPEN",
        "SHINKI_EMU_PROFILE_FILE",
        "SHINKI_EMU_PROFILE_READ",
        "SHINKI_EMU_PROFILE_BOUND",
        "SHINKI_EMU_PROFILE_PATH",
    ] {
        let error = configured_key_error(CoreError::invalid(code, "private-secret-sentinel"));
        assert_eq!(error.code(), code);
        assert!(!error.message().contains("private-secret-sentinel"));
    }
    let root_error = CoreError::invalid("SHINKI_EMU_PROFILE_ROOT", "game directory is unavailable");
    assert_eq!(configured_key_error(root_error.clone()), root_error);
    let root = tempfile::tempdir().unwrap();
    let error = mount_musica(root.path(), Path::new(MUSICA_KEY_FILE))
        .err()
        .unwrap();
    assert_eq!(error.code(), "SHINKI_EMU_PROFILE_MISSING");
}

#[test]
fn declared_custom_roles_allow_missing_optional_files_and_report_required_paths() {
    let root = tempfile::tempdir().unwrap();
    crate::test_fixture::game(root.path(), b".end\r\n");
    let profile_path = root.path().join(MUSICA_KEY_FILE);
    let mut key = shinki_emu_musica_keys::load_musica_key_file(&profile_path).unwrap();
    key.archive_keys
        .retain(|role, _| role == "scr" || role == "mov");
    key.archive_keys.get_mut("mov").unwrap().required = false;
    key.archive_keys
        .insert("arbitrary".into(), key.archive_keys["scr"].clone());
    crate::test_fixture::asset(root.path(), "arbitrary", "resource.bin", b"payload");
    std::fs::remove_file(root.path().join("mov.paz")).unwrap();
    std::fs::write(&profile_path, toml::to_string(&key).unwrap()).unwrap();
    let archive = mount_musica(root.path(), Path::new(MUSICA_KEY_FILE)).unwrap();
    assert_eq!(
        &*archive
            .read_range("musica:/arbitrary/resource.bin", 0, 7)
            .unwrap()
            .bytes,
        b"payload"
    );
    std::fs::remove_file(root.path().join("scr.paz")).unwrap();
    let error = mount_musica(root.path(), Path::new(MUSICA_KEY_FILE))
        .err()
        .unwrap();
    assert!(error.message().contains("scr"));
    assert!(
        error
            .message()
            .contains(root.path().join("scr.paz").to_str().unwrap())
    );
}
