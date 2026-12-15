# CoreKit libretro adapter (ABI v4, experimental)

This C++17 frontend links one standard libretro software renderer into one module. Windows x64 uses a private clock thread and WinMM. Emscripten uses the browser clock and produces stereo samples for the Manager AudioWorklet. A module has one active session. Steam, RetroArch and external frontend processes are unnecessary.

## Port a core

1. Build the core with its normal libretro sources, without its standalone main. Supply a current libretro.h, including the VFS and v1 core options declarations. Keep the producer's third-party notices.
2. Define one RetroProducer as in example.cpp. Use stable family, plugin, display, system and format names. resolve(path, out, false) must validate content without writes. The true call prepares the session and sets content, system and save paths. Empty content requests no-content startup. Use isolated writable media when the engine writes to disk images.
3. Include this directory with add_subdirectory. Call shinki_libretro_core(shinki_emu_sample producer.cpp include_dir sources...) and link any extra libraries on that target. No hardware rendering context is provided. The optional text hook installs a UTF-8 callback and must detach it when passed null. Call shinki_retro_redraw on the emulation thread for a replaceable text block. Use the append callback for a stream of glyphs without coordinates.
4. Register the family and structural evidence in Manager. Build a v2 ZIP with the module, its source identity, dependencies and notices. The standalone browser wrapper expects the virtual game tree at /game. Append bindings.js to Emscripten's ES module after removing the generated default export. The producer adapter mounts only the granted files, presents RGBA pixels and persists saves. See the NP2kai producer for a complete build example.

## Captions

The optional shinki.emu.caption version 1 service is declared in shinki_emu_caption.h. Hosts copy UTF-8 before returning. Preview replaces the visible block while it changes. Publish commits a stable block after ten emulated frames or updates its translation. Empty source clears the display. Each new draft cancels the previous asynchronous request. Hosts without captions may omit this service. Windows uses shinki.emu.async_text when supplied. The browser host performs translation after publication.

## Validation

Use libretro-samples revision 7c2ad112d7a5176de2191e473369668da8946b16, tests/test/libretro-test.c. Place a matching current libretro.h alongside the sample. Configure CMake with -DLIBRETRO_TEST_DIR pointing to this pair. Compile smoke.cpp separately with the same include directories, with assertions enabled. Run smoke.exe DLL GAME_DIRECTORY. The optional fourth argument enables the two-disk and quick-state checks and requires an appropriate disposable game.

## Limits

The bridge supports CPU frames, legacy variables and option defaults, VFS v1/v2, single-port keyboard/mouse and keyboard-backed digital pad input. The v2 option parser is compiled with a v2-capable header. Runtime option editing, hardware contexts, physical analog axes and external MIDI remain unverified or unavailable. The browser uses Emscripten FS and host read/write callbacks. It currently materializes images in memory. Producers must bound large files and own their save layout. Use a dedicated directory for testing.
