# ShinkiEMU CoreKit Third-Party Notices

## Fonts

Noto Sans JP and Noto Sans SC originated in AstraEngine's `Examples/NativeVN/Assets/Fonts` and `Engine/Fixtures/PublicDomainFonts`. The fonts use SIL Open Font License 1.1; preserve [OFL-NotoSansJP.txt](Assets/Fonts/OFL-NotoSansJP.txt) and [OFL-NotoSansSC.txt](Assets/Fonts/OFL-NotoSansSC.txt) with redistributed fonts.

## Native build inputs

- [ffmpeg-sys-next 9.0.1](https://github.com/zmwangx/rust-ffmpeg-sys/tree/ba293c6ffa4a5f2f745df024c96b54b5c94abd84), WTFPL. See [source and build changes](ThirdParty/ffmpeg-sys-next/SHINKI.md).

- [FFmpeg](https://ffmpeg.org/) 7.1.2: the pinned [vcpkg manifest](build/vcpkg/ffmpeg/vcpkg.json) selects the components of the shared media stack. On Windows the recipe uses the shared-library `x64-windows` triplet, without GPL, version3, or nonfree features. Retain the actual vcpkg `copyright` files and meet the corresponding source and relinking requirements for the built configuration.
- [libass](https://github.com/libass/libass) 0.17.5 (ISC): the Windows `x64-windows-static-md-dynbidi` recipe statically links libass, FreeType, HarfBuzz, Brotli, bzip2, libpng and zlib; FriBidi stays dynamically linked. Preserve all installed copyright notices, including the FreeType Project attribution and FriBidi's LGPL-2.1 terms. The package must permit replacement of the compatible FriBidi DLL.
- The native producers report redistribution files and notices from the actual installed dependency trees. Other fetched build inputs keep their upstream terms; download hashes and exact archive references are recorded in [`build/dependencies.toml`](build/dependencies.toml).

SDK audio uses [CPAL](https://github.com/RustAudio/cpal) (Apache-2.0) and [Kira](https://crates.io/crates/kira/0.12.5) (MIT OR Apache-2.0). See `Cargo.lock` for the exact Rust dependency sources and versions.
