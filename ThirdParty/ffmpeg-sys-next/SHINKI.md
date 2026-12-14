# FFmpeg bindings

This directory carries the build inputs from [ffmpeg-sys-next 9.0.1](https://github.com/zmwangx/rust-ffmpeg-sys/tree/ba293c6ffa4a5f2f745df024c96b54b5c94abd84) under the upstream WTFPL license. The Rust bindings, headers and hardware stubs are unchanged. FFmpeg and its native dependencies retain their own licenses.

## Updating

Compare against the upstream tag before updating. Import only Cargo.toml, README.md, build.rs, src, hwcontext_stubs and the two top-level headers. Keep the local shinki.rs module, the path build dependency on shinki-emu-build, publish = false and the three integration points in build.rs.

The normal build installs the CoreKit FFmpeg manifest before bindgen runs. The same build script writes native-inputs.json for the packaging tools. MSVC uses vcpkg import libraries. Other targets use the manifest's pkg-config directories. Apple static links use the frameworks reported by the installed libraries. Android and Apple bindgen use the target SDK. The upstream build-from-source feature is outside the supported packaging path.

## Verification

In a consuming workspace, pin ffmpeg-sys-next under [patch.crates-io] to the CoreKit Git commit. The tool is independent of the runtime SDK pin. Build the consumer with --locked and --message-format=json-render-diagnostics. Check that the binding build script reports licenses/ffmpeg/copyright and that dynamic targets stage their runtime libraries. On Apple targets inspect the final link and run video playback on the target platform.
