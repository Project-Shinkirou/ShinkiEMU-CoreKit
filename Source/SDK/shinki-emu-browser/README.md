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
  `render_audio`) or opt into the service below.
* The host grants a file set and persists writes. Producers map relative names
  and select writable save paths. Lucifen uses `host.readAt` for immutable
  files and flushes changed saves. Existing adapters remain opt-in.

## Portable Worker adapter

Build the existing Emscripten producer with `session.cpp` and the layout 2
headers. Append `bindings.js` then `portable.js` to the modularized createCore
glue. Export HEAPU8, UTF8ToString, malloc and free as before. Replace the
producer-specific file mount with a small adapter, for example

```js
export function open(module, query, host) {
  return module.openPortableSession(host, {userFiles: ['save/', 'settings.dat']})
}
```

Use exactly the same grants as the producer manifest. Keep the same native
engine open, input, save serialization and mixer functions. During open copy
`FileTreeV1::from_request(req)` and, if needed, `AudioOutputV1::from_request(req)`
in Rust or look up the equivalent named v1 service entries in C. Check status,
size and version. Reject missing required capabilities. Native hosts can keep
their existing filesystem and device paths when the optional services are
absent. Do not retain request pointers. Stop using the copied tables before
close returns. No new binary interface or thread policy is required.

### Files and close

* `shinki.emu.file_tree` uses relative UTF-8 names, slash separators and an
  empty root for enumeration. The Worker folds case and rejects ambiguous
  names. Entry returns the child basename without NUL, byte length, file
  size and kind (1 file, 2 directory). CAPACITY reports required name bytes,
  NO_MATCH ends enumeration or signals absence. Restart enumeration after a
  mutation. Read-at may short-read (1 MiB maximum per call), with zero at EOF.
  The engine must budget I/O per tick. Manager's FileReaderSync is synchronous
  on the Worker. There is no wait on a Promise or the UI thread.
* Manager 0.6.3 supplies paths, files, readAt and a preloaded save Map.
  Write copies a whole save (up to 64 MiB), remove posts a deletion. Changes
  immediately enter Manager's ordered persistence queue and are visible to
  subsequent reads. Flush means all requests were handed off. Only Manager's
  queue completion after close can establish IndexedDB success. Do not
  terminate the Worker before the close event. Directory creation is implicit
  on write. Atomic rename and explicit mkdir return UNSUPPORTED. Engines
  requiring atomic multi-file transactions need a stronger host contract.
* Cancellation becomes visible during close. Finish releases the frame and
  lets the core post final saves before clearing the session. Keep native GPU,
  texture leases and native threads on their existing paths. This adapter
  requires the cooperative pump and CPU surface, and does not advertise GPU
  services. The file table does not emulate libc paths or mount an archive.

### PCM and Manager integration

Only append the portable module's `renderAudio` once. Replace custom audio
glue when enabling `audio: true`. The core must expose the v1 audio marker.
This requires a 48 kHz output and `host.audioClock === 1`. Manager 0.6.3
alone lacks this feedback and will fail the opt-in open. File-only use does
not require a Manager change. To retain a producer's existing audio glue,
omit portable.js's audio exports at bundling time or use a separate module
namespace and re-export the desired renderer.

* `shinki.emu.audio_output` copies stereo f32 into a bounded 16384-frame ring.
  Write is all-or-nothing. On CAPACITY, yield and retry a smaller block or
  wait for the next tick. Flush commits data for pulls without waiting for
  playback. Cancel is terminal. Pause stops new pulls of valid samples.
  Already transferred chunks may drain until the host suspends the device.
* The Manager Worker can advertise audioClock 1 when its worklet implements
  consumption feedback. For modules exporting `acknowledgeAudio`, send
  `{chunk, epoch, frames}` using the metadata returned by `renderAudio(chunk)`.
  The worklet reports `{type:'played', epoch, played}` cumulatively when it
  consumes each valid prefix. Exclude zero padding and underruns. Forward
  this to `module.acknowledgeAudio(epoch, played)`. Legacy modules still send
  plain Float32Array. Progress counts accepted and worklet-consumed frames,
  with chunk granularity, not physical speaker latency. Stale receipts are
  ignored. Close the session's port and device before reusing a player.

### Media

With SDK feature `video`, `MpegProgramStreamDecoder::open(path, limits, audio)`
uses the existing Rust MPEG-1/MP2 decoder. Poll Opened, request a bounded
batch (1–16 packets, up to 256 MiB), poll once, and stop at EOF or error.
Duration zero means unknown. The reader is synchronous and requires an
immutable filesystem path. Stage a bounded source if needed. Keep large reads
and decode work off the UI thread. Native VideoDecoderWorker stays available.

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

With em++, Python Playwright and Chrome installed, run `python tests/browser.py`
for the synthetic Wasm Worker test. An optional path to a feedback-enabled
Manager audio-worklet.js adds a muted worklet consumption test. A second
path to Manager's core-loader.js also exercises instantiate and checkedQuery
on the compiled Wasm and synthetic adapter through blob imports. The Worker
fixture uses a synthetic snapshot and records persistence messages in memory.
It does not exercise IndexedDB, a real game or a deployed player.
