# ShinkiEMU CoreKit Third-Party Notices

## Lucifen formats

The LPK and ELG readers reference [GARbro](https://github.com/morkt/GARbro/tree/master/ArcFormats/Lucifen). The LPK and SOB readers also reference [Lucifen-Tools](https://github.com/UBTL/Lucifen-Tools). Their MIT notices follow.

```text
Copyright (C) 2015-2017 by morkt
Copyright (c) 2025 Uncle Bane

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## Public fonts and media

Noto Sans JP and Noto Sans SC originated in AstraEngine's `Examples/NativeVN/Assets/Fonts` and `Engine/Fixtures/PublicDomainFonts`. The fonts use SIL Open Font License 1.1; preserve [OFL-NotoSansJP.txt](Assets/Fonts/OFL-NotoSansJP.txt) and [OFL-NotoSansSC.txt](Assets/Fonts/OFL-NotoSansSC.txt) with redistributed fonts.

`Fixtures/Media/flower-roar.mp4` is a CC0-1.0 decoder fixture derived from MDN interactive-examples media. It originated in AstraEngine's `Engine/Fixtures/PublicDomainMedia`.

## Native build inputs

- [FFmpeg](https://ffmpeg.org/) 7.1.2: the pinned [vcpkg manifest](build/vcpkg/ffmpeg/vcpkg.json) selects the components of the shared media stack. On Windows the recipe uses the shared-library `x64-windows` triplet, without GPL, version3, or nonfree features. Retain the actual vcpkg `copyright` files and meet the corresponding source and relinking requirements for the built configuration.
- [libass](https://github.com/libass/libass) 0.17.5 (ISC): the Windows `x64-windows-static-md-dynbidi` recipe statically links libass, FreeType, HarfBuzz, Brotli, bzip2, libpng and zlib; FriBidi stays dynamically linked. Preserve all installed copyright notices, including the FreeType Project attribution and FriBidi's LGPL-2.1 terms. The package must permit replacement of the compatible FriBidi DLL.
- The native producers report redistribution files and notices from the actual installed dependency trees. Other fetched build inputs keep their upstream terms; download hashes and exact archive references are recorded in [`build/dependencies.toml`](build/dependencies.toml).

SDK audio uses [CPAL](https://github.com/RustAudio/cpal) (Apache-2.0) and [Kira](https://github.com/Project-Shinkirou/kira) (MIT OR Apache-2.0). The Musica key reader uses [TOML](https://github.com/toml-rs/toml) (MIT OR Apache-2.0), with [winnow](https://github.com/winnow-rs/winnow) (MIT). See `Cargo.lock` for the exact Rust dependency sources and versions.
