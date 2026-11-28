use blowfish::{
    Blowfish,
    cipher::{BlockCipherEncrypt, KeyInit},
};
use shinki_emu_musica_keys::{MUSICA_KEY_FILE, MUSICA_KEY_SCHEMA, MusicaArchiveKey, MusicaKeyFile};
use std::{collections::BTreeMap, path::Path};
pub(crate) const FIXTURE_ARCHIVE_ROLES: [&str; 8] =
    ["bg", "bgm", "scr", "st", "sys", "se", "voice", "mov"];
const KEY: &[u8] = b"public-fixture-key";
const KEY_HEX: &str = "7075626c69632d666978747572652d6b6579";
fn encrypt(bytes: &[u8]) -> Vec<u8> {
    let cipher: Blowfish = Blowfish::new_from_slice(KEY).unwrap();
    let mut bytes = bytes.to_vec();
    for chunk in bytes.as_chunks_mut::<8>().0 {
        chunk[..4].reverse();
        chunk[4..].reverse();
        cipher.encrypt_block((&mut *chunk).into());
        chunk[..4].reverse();
        chunk[4..].reverse();
    }
    bytes
}
fn archive(role: &str, name: &str, payload: &[u8]) -> Vec<u8> {
    archive_entries(role, &[(name, payload)])
}
fn archive_entries(role: &str, entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut index = (entries.len() as u32).to_le_bytes().to_vec();
    if role == "mov" {
        index.extend(0u8..=255);
    }
    let mut offsets = Vec::new();
    for (name, payload) in entries {
        index.extend_from_slice(name.as_bytes());
        index.push(0);
        offsets.push(index.len());
        index.extend_from_slice(&[0; 8]);
        index.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        index.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        index.extend_from_slice(&((payload.len().div_ceil(8) * 8) as u32).to_le_bytes());
        index.extend_from_slice(&0u32.to_le_bytes());
    }
    index.resize(index.len().div_ceil(8) * 8, 0);
    let mut end = 4 + index.len();
    let mut data = Vec::new();
    for ((_, payload), offset) in entries.iter().zip(offsets) {
        index[offset..offset + 8].copy_from_slice(&(end as u64).to_le_bytes());
        let mut bytes = payload.to_vec();
        bytes.resize(payload.len().div_ceil(8) * 8, 0);
        end += bytes.len();
        if role != "mov" {
            bytes = encrypt(&bytes);
        }
        data.extend(bytes);
    }
    let mut bytes = (index.len() as u32).to_le_bytes().to_vec();
    bytes.extend(encrypt(&index));
    bytes.extend(data);
    bytes
}

pub(crate) fn assets(root: &Path, role: &str, entries: &[(&str, &[u8])]) {
    std::fs::write(
        root.join(format!("{role}.paz")),
        archive_entries(role, entries),
    )
    .unwrap();
}
pub(crate) fn game(root: &Path, script: &[u8]) {
    for role in FIXTURE_ARCHIVE_ROLES {
        let (name, payload) = match role {
            "scr" => ("test.sc", script),
            "bg" => ("BG.png", &b"image-directory-fixture"[..]),
            "bgm" => ("tone.ogg", &b"music-directory-fixture"[..]),
            _ => ("fixture.bin", &b"fixture\0"[..]),
        };
        std::fs::write(
            root.join(format!("{role}.paz")),
            archive(role, name, payload),
        )
        .unwrap();
    }
    let key = MusicaKeyFile {
        schema: MUSICA_KEY_SCHEMA.into(),
        paz_version: 0,
        index_size_xor: 0,
        rc4_skip_crc: true,
        texture_overrides: BTreeMap::new(),
        texture_variants: BTreeMap::new(),
        archive_keys: FIXTURE_ARCHIVE_ROLES
            .iter()
            .map(|role| {
                (
                    (*role).into(),
                    MusicaArchiveKey {
                        required: true,
                        index_key_hex: KEY_HEX.into(),
                        data_key_hex: if *role == "mov" {
                            String::new()
                        } else {
                            KEY_HEX.into()
                        },
                        type_passwords: BTreeMap::new(),
                        archive_xor: None,
                        video_key_hex: None,
                    },
                )
            })
            .collect(),
    };
    std::fs::write(
        root.join(MUSICA_KEY_FILE),
        toml::to_string_pretty(&key).unwrap(),
    )
    .unwrap();
}

pub(crate) fn asset(root: &Path, role: &str, name: &str, bytes: &[u8]) {
    std::fs::write(root.join(format!("{role}.paz")), archive(role, name, bytes)).unwrap();
}
