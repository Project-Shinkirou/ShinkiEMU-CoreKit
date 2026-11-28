#[path = "../src/test_fixture.rs"]
mod fixture;

use roukaku_core::Hash256;
use serde_json::json;
use shinki_emu_musica_patch_tools::{
    MusicaResourcePaths, MusicaTranslationTable, ScLineKind, ScOpcodeCatalog, ScriptEncoding,
    decode_sc_literal, embed_sc_localization, mount_musica, mount_musica_with_resources,
    musica_display_hash, parse_musica_message_markup, parse_sc_with_encoding, read_expanded_script,
    validate_musica_title_frontend,
};
use std::{fs, path::Path};

#[test]
fn separate_overlay_title_checks_included_labels_and_resources_without_writes() {
    let source = tempfile::tempdir().unwrap();
    let overlay = tempfile::tempdir().unwrap();
    fixture::game(source.path(), b".include labels.sc\r\n.end\r\n");
    fixture::assets(
        source.path(),
        "scr",
        &[
            ("test.sc", b".include labels.sc\r\n.end\r\n"),
            ("labels.sc", b"[j].label Again\r\n[e].label Chinese\r\n"),
        ],
    );
    fixture::asset(source.path(), "st", "layer.png", b"foreground directory fixture");
    let archive = mount_musica(source.path(), Path::new("key.toml")).unwrap();
    let image = "musica:/bg/BG.png";
    let original_archive = fs::read(source.path().join("scr.paz")).unwrap();
    let mut layout = json!({"screens":[{
        "id":"gallery", "layers":[{"resource":image}], "buttons":[
            {"rect":[10,20,60,38], "preview":{"resource":image},
             "action":{"kind":"script", "resource":"musica:/scr/test.sc", "label":"Again"}},
            {"rect":[100,20,60,38], "action":{"kind":"view", "viewed_only":true,
             "images":[{"base":image, "layers":[{"resource":"musica:/st/layer.png", "at":[0,0], "blend":"screen"}]}]}}
        ]
    }]});
    let mut frontend = json!({"gallery_layout":"layout.json", "titles":[{
        "background":image, "requires":{"chapter_done":0},
        "buttons":[{"rect":[20,30,100,40], "action":"memories"}]
    }]});
    let validate = |layout: &serde_json::Value, frontend: &serde_json::Value, encoding| {
        let bytes = layout.to_string();
        fs::write(overlay.path().join("layout.json"), &bytes).unwrap();
        let result = validate_musica_title_frontend(
            overlay.path(), &archive, &frontend.to_string(), encoding, 640, 360,
        );
        assert_eq!(fs::read_to_string(overlay.path().join("layout.json")).unwrap(), bytes);
        result
    };
    let sjis = ScriptEncoding::ShiftJis;
    let label_error = "SHINKI_EMU_MUSICA_RUNTIME_LABEL";
    validate(&layout, &frontend, sjis).unwrap();
    assert_eq!(validate(&layout, &frontend, ScriptEncoding::Gbk).unwrap_err().code(), label_error);
    layout["screens"][0]["buttons"][0]["action"]["label"] = json!("Absent");
    assert_eq!(validate(&layout, &frontend, sjis).unwrap_err().code(), label_error);
    layout["screens"][0]["buttons"][0]["action"]["label"] = json!("Again");

    let foreground = &mut layout["screens"][0]["buttons"][1]["action"]["images"][0]["layers"][0];
    foreground["blend"] = json!("multiply");
    assert_eq!(validate(&layout, &frontend, sjis).unwrap_err().code(), "SHINKI_EMU_MUSICA_GALLERY_LAYOUT");
    let foreground = &mut layout["screens"][0]["buttons"][1]["action"]["images"][0]["layers"][0];
    foreground["blend"] = json!("add");
    foreground["resource"] = json!("musica:/st/absent.png");
    assert_eq!(validate(&layout, &frontend, sjis).unwrap_err().code(), "SHINKI_EMU_VFS_NOT_FOUND");
    layout["screens"][0]["buttons"][1]["action"]["images"][0]["layers"][0]["resource"] = json!("musica:/st/layer.png");

    frontend["titles"][0]["requires"]["chapter_done"] = json!(1);
    let error = validate(&layout, &frontend, sjis).unwrap_err();
    assert!(error.message().contains("fresh game"));
    frontend["titles"][0]["requires"]["chapter_done"] = json!(0);
    frontend["titles"][0]["buttons"][0]["rect"] = json!([600,20,60,38]);
    let error = validate(&layout, &frontend, sjis).unwrap_err();
    assert!(error.message().contains("outside the logical canvas"));
    frontend["titles"][0]["buttons"][0]["rect"] = json!([10,20,60,38]);
    validate(&layout, &frontend, sjis).unwrap();
    assert_eq!(fs::read(source.path().join("scr.paz")).unwrap(), original_archive);
    assert!(!source.path().join("layout.json").exists());
    assert!(!overlay.path().join("scr.paz").exists());
}

#[test]
fn localization_keeps_literal_unicode_separate_from_native_controls_and_branches() {
    let root = tempfile::tempdir().unwrap();
    let original = b".message 1 voice @Speaker Hello\\a\\v\r\n.select First:done Second:done\r\n.label done\r\n.end\r\n";
    fixture::game(root.path(), original);
    let archive = mount_musica(root.path(), Path::new("key.toml")).unwrap();
    let bytes = read_expanded_script(&archive, "musica:/scr/test.sc").unwrap();
    let encoding = ScriptEncoding::Gbk;
    let catalog = ScOpcodeCatalog::observed_musica();
    let parsed = parse_sc_with_encoding(&bytes, &catalog, encoding).unwrap();
    let ScLineKind::Command { command } = &parsed.lines[0].kind else { panic!("message") };
    let (body_hash, speaker_hash) = command.message_display_hashes().unwrap();
    let record = |hash: u32, source: &[u8], text: &str| {
        json!({"source_hash":hash,"source_sha256":Hash256::from_sha256(source).to_hex(),"text":text})
    };
    let translated = "译文\\a\\v";
    let table = MusicaTranslationTable::from_json(&serde_json::to_vec(&json!({
        "version":2,"source_encoding":"gbk","hash_collision_policy":"first_record",
        "names":[record(speaker_hash.unwrap(), b"@Speaker", "姓名"),
                 record(musica_display_hash(b"First"), b"First", "选项: 一")],
        "dialogue":[record(body_hash, b"Hello\\a\\v", translated)]
    })).unwrap()).unwrap();
    let (encoded, replacements) = embed_sc_localization(&bytes, &table, encoding).unwrap();
    assert_eq!(replacements, 3);
    let reparsed = parse_sc_with_encoding(&encoded, &catalog, encoding).unwrap();
    let ScLineKind::Command { command } = &reparsed.lines[0].kind else { panic!("message") };
    let message = command.tokens().unwrap();
    assert_eq!(&message[..2], ["1", "voice"]);
    assert_eq!(decode_sc_literal(&message[2]).unwrap(), "@姓名");
    let markup = parse_musica_message_markup(&message[3]).unwrap();
    assert!(markup.auto_advance() && markup.waits_for_voice());
    assert_eq!(markup.controls.len(), 2);
    assert_eq!(decode_sc_literal(&markup.visible_text).unwrap(), translated);
    let ScLineKind::Command { command } = &reparsed.lines[1].kind else { panic!("select") };
    let choices = command.tokens().unwrap();
    let (literal, target) = choices[0].split_once(':').unwrap();
    assert_eq!(decode_sc_literal(literal).unwrap(), "选项: 一");
    assert_eq!(target, "done");
    assert_eq!(choices[1], "Second:done");
    assert!(encoded.ends_with(b".label done\r\n.end\r\n"));
    assert_eq!(read_expanded_script(&archive, "musica:/scr/test.sc").unwrap(), original);
}

#[test]
fn bounded_name_resource_wins_over_the_read_only_executable() {
    const NAMES: &[u8] = b".pragma shinki_name_unknown \\u{672a}\\u{77e5}\r\n.pragma shinki_history_name_unknown \\u{3010}\\u{672a}\\u{77e5}\\u{3011}\r\n";
    let root = tempfile::tempdir().unwrap();
    fixture::game(root.path(), b".end\r\n");
    let script_dir = root.path().join("scripts");
    fs::create_dir(&script_dir).unwrap();
    let mut executable = vec![0; 0x121f30];
    for (offset, text) in [(0x112098, "？？？"), (0x121f18, "【？？？】")] {
        let bytes = ScriptEncoding::ShiftJis.encode(text).unwrap();
        executable[offset..offset + bytes.len()].copy_from_slice(&bytes);
    }
    let executable_path = root.path().join("yorino.exe");
    fs::write(&executable_path, &executable).unwrap();
    let profile = Path::new("key.toml");
    let fallback = mount_musica(root.path(), profile).unwrap();
    let fallback = fallback.name_resources().unwrap();
    assert_eq!(fallback.unknown(), "？？？");
    assert_eq!(fallback.history_unknown(), "【？？？】");
    assert_eq!(fallback.resource_identity(), None);
    fs::write(script_dir.join("shinki-names.sc"), NAMES).unwrap();
    let resources = MusicaResourcePaths {
        script_directory: "scripts".into(),
        ..Default::default()
    };
    let load = || mount_musica_with_resources(root.path(), profile, &resources).unwrap().0;
    let patched = load();
    let names = patched.name_resources().unwrap();
    assert_eq!(names.unknown(), "未知");
    assert_eq!(names.history_unknown(), "【未知】");
    assert_eq!(names.resource_identity(), Some(Hash256::from_sha256(NAMES)));
    assert_eq!(fs::read(&executable_path).unwrap(), executable);
    fs::write(&executable_path, b"not read").unwrap();
    assert_eq!(load().name_resources(), Some(names));
}
