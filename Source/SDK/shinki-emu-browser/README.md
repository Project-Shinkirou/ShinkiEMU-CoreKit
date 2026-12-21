# Cooperative browser sessions

Lucifen mounts its selected files at `/game` and calls `openSession(host, options)`.
The Emscripten bridge queries the existing v4 core table (layout
`53484b4900040002`) and requires v1 cooperative pump and CPU frame tables.
BGI can keep its wasm-bindgen session and renderer. The following responsibilities
apply to both producers without requiring a shared compiler or a new ABI.

* The worker supplies monotonic milliseconds to `step`. The C++ bridge converts
  to nanoseconds for `advance`. The runtime bounds work per tick and handles
  pause/resume without blocking the worker.
* The runtime produces frames. The CPU bridge passes the previous identity,
  presents tightly packed RGBA8, and releases each lease once on replacement
  or close. The host scales the canvas and maps pointer coordinates back to
  the displayed raster. Producers with their own renderer keep that renderer.
* The host supplies the device sample rate and consumes PCM. Producers connect
  the runtime mixer to the existing browser audio path (e.g. BGI
  `render_audio`). The bridge does not inject `shinki.emu.audio_output`.
* The host grants a file set and persists writes. Producers map relative names
  and select writable save paths. Lucifen uses `host.readAt` for immutable
  files and flushes changed saves. The browser bridge does not currently
  supply the native `shinki.emu.file_tree` service.

## Local smoke tests

From this directory in an x64 MSVC developer command prompt with Node 22.7+:

```bat
cl /nologo /EHsc /std:c++17 /Itests /I../../FamilyApi/shinki-emu-abi/include tests/session.cpp /Fo%TEMP%\ckbrowser4.obj /Fe%TEMP%\ckbrowser4.exe
%TEMP%\ckbrowser4.exe
node --test tests/bindings.mjs
```

The C++ fixture stubs only Emscripten macros and supplies synthetic v4 tables.
Keep the tests include path out of producer builds. The JS fixture uses an
empty Wasm module and simulated canvas and exports. These tests do not run
a packaged producer, audio device or browser.
