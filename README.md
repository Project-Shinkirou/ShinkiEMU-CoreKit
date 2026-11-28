# ShinkiEMU CoreKit

Shared ABI, SDK, native build inputs, and format readers for ShinkiEMU core repositories and Manager. The initial extraction is from [ShinkiEMU `1114b4ccf772557637dc6545d153356b31c0f1c4`](https://github.com/Project-Shinkirou/ShinkiEMU/tree/1114b4ccf772557637dc6545d153356b31c0f1c4). The C ABI remains `shinki.emu.native.c.v3`.

| Cargo package | Path |
| --- | --- |
| `shinki-emu-abi` | `Source/FamilyApi/shinki-emu-abi` |
| `shinki-emu-sdk` | `Source/SDK/shinki-emu-sdk` |
| `shinki-emu-build` | `Source/Tools/shinki-emu-build` |
| `shinki-emu-ffmpeg` | `Source/Native/shinki-emu-ffmpeg` |
| `roukaku-libass` | `Source/Native/roukaku-libass` |
| `shinki-emu-lucifen-formats` | `Source/Families/shinki-emu-lucifen-formats` |
| `shinki-emu-musica-format` | `Source/Families/shinki-emu-musica-format` |
| `shinki-emu-musica-keys` | `Source/Families/shinki-emu-musica-keys` |

C and C++ consumers use `Source/FamilyApi/shinki-emu-abi/include/shinki_emu.h`. CI runs the Rust ABI contract tests, regenerates the header with cbindgen 0.29.2, compares it with the committed header, and checks C syntax.

## Consuming CoreKit

Cargo consumers pin all CoreKit crates to one commit of `https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit`. When using RoukakuEngine directly, use the same Engine revision as the CoreKit workspace (`794891a13f4daae32046871cba5fa4ca3e3b87db` at extraction) so that shared Rust types and native link producers resolve to one source.

Cargo only applies patches from the consuming workspace. Mirror the relevant patches from this workspace's `Cargo.toml`:

- FFmpeg builds: use the pinned `ffmpeg-sys-next` patch from `[patch.crates-io]`. Patch that fork's `shinki-emu-build` and `shinki-emu-ffmpeg` dependencies under `[patch."https://github.com/Project-Shinkirou/ShinkiEMU"]` to the same CoreKit Git revision.
- Subtitle builds: patch `roukaku-libass` under `[patch."https://github.com/Project-Shinkirou/RoukakuEngine"]` to that same CoreKit revision.
- SDK audio builds: use the workspace's pinned `kira` patch from `[patch.crates-io]`.

Build scripts get recipes, overlays, and `Assets/Fonts` from `shinki_emu_build::corekit_root()`. Treat this directory as read-only. In each consuming workspace's `.cargo/config.toml`, set:

```toml
[env]
SHINKI_EMU_WORK_ROOT = { value = ".work", relative = true }
```

Cargo supplies the absolute path to the consumer's work directory; without that setting, the helper uses the calling build script's `OUT_DIR/.work`. The vcpkg checkout, installs, downloads, and cache live there. `SHINKI_EMU_VCPKG_ROOT` can select an existing checkout at the pinned revision; a relative value is resolved beside the work directory. Native redistribution inputs and notices remain in `native-inputs.json` in the producing crate's Cargo `OUT_DIR`.

`Assets/Fonts` contains public Noto fonts and their original OFL texts. The public CC0 video fixture under `Fixtures/Media` supports SDK decoder regressions. The font and video blobs are stored directly in Git so Cargo Git checkouts contain the actual bytes. See [third-party notices](THIRD_PARTY_NOTICES.md).
