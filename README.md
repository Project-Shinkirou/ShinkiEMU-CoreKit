# ShinkiEMU CoreKit

Shared C ABI, SDK, native dependency recipes and packaging tools for ShinkiEMU Manager and independent core repositories. Each producer owns its engine, formats, platform matrix and release identity. The base ABI remains `shinki.emu.native.c.v3`.

| Cargo package | Path |
| --- | --- |
| `shinki-emu-abi` | `Source/FamilyApi/shinki-emu-abi` |
| `shinki-emu-sdk` | `Source/SDK/shinki-emu-sdk` |
| `shinki-emu-build` | `Source/Tools/shinki-emu-build` |
| `shinki-emu-ffmpeg` | `Source/SDK/shinki-emu-sdk/native/shinki-emu-ffmpeg` |
| `roukaku-libass` | `Source/SDK/shinki-emu-sdk/native/roukaku-libass` |

C and C++ consumers use `Source/FamilyApi/shinki-emu-abi/include/shinki_emu.h`. CI runs the Rust ABI contract tests, regenerates the header with cbindgen 0.29.2, compares it with the committed header, and checks C syntax.

`shinki.emu.patch_transform` v1 is an optional `CoreApi.extension`: the host passes one resource and JSON parameters, and the selected core emits bytes to a host-owned sink. It does not open a game session, access game paths or grant a recipe filesystem privileges.

## Consuming CoreKit

Cargo consumers pin all CoreKit crates to one commit of `https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit`. When using RoukakuEngine directly, use the same Engine revision as the CoreKit workspace (`794891a13f4daae32046871cba5fa4ca3e3b87db` at extraction) so that shared Rust types and native link producers resolve to one source.

Cargo only applies patches from the consuming workspace. Mirror the relevant patches from this workspace's `Cargo.toml`:

- Legacy FFmpeg consumers pin their own `ffmpeg-sys-next` fork. Patch that fork's `shinki-emu-build` and `shinki-emu-ffmpeg` dependencies under `[patch."https://github.com/Project-Shinkirou/ShinkiEMU"]` to the same CoreKit Git revision.
- Subtitle builds: patch `roukaku-libass` under `[patch."https://github.com/Project-Shinkirou/RoukakuEngine"]` to that same CoreKit revision.
- SDK audio uses crates.io Kira with its default device backend disabled. The native helpers remain separate packages because their direct dependents consume distinct Cargo link metadata.

Build scripts get recipes, overlays, and `Assets/Fonts` from `shinki_emu_build::corekit_root()`. Treat this directory as read-only. In each consuming workspace's `.cargo/config.toml`, set:

```toml
[env]
SHINKI_EMU_WORK_ROOT = { value = ".work", relative = true }
```

Cargo supplies the absolute path to the consumer's work directory; without that setting, the helper uses the calling build script's `OUT_DIR/.work`. The vcpkg checkout, installs, downloads, and cache live there. `SHINKI_EMU_VCPKG_ROOT` can select an existing checkout at the pinned revision; a relative value is resolved beside the work directory. Native redistribution inputs and notices remain in `native-inputs.json` in the producing crate's Cargo `OUT_DIR`.

`Assets/Fonts` contains public Noto fonts and their original OFL texts. The font blobs are stored directly in Git so Cargo Git checkouts contain the actual bytes. See [third-party notices](THIRD_PARTY_NOTICES.md).

## Licensing

The SDK is [GPL-3.0-only](LICENSE-GPL-3.0). The ABI, build tools, CI tools and native link helpers are [Apache-2.0](LICENSE-APACHE). Earlier grants remain valid for the code they cover. Retain the original [MIT](LICENSE-MIT) and [Apache](LICENSE-APACHE) notices. Third-party code and assets keep their own licenses.
