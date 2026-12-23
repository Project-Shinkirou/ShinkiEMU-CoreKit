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

### Confirmed single-file replacement

Use optional `shinki.emu.file_commit` version 1 when a dependent operation
must wait for storage. This service is independent of FileTreeV1.write and
flush. Existing hosts and native save implementations need no changes.
Keep native temporary-file, sync and atomic replacement code on native hosts.

* Copy `FileCommitV1::from_request(req)` during open or look up the matching
  C table. A missing service means no confirmed commits. Require it if save
  correctness depends on receipts. Do not silently substitute a queued write.
* On the session thread call `submit(context, id, path, bytes)` with a fresh
  increasing nonzero u32 ID. OK accepts a copy, including zero bytes. Use
  the same grants and limits as FileTreeV1. One slot per session. Finish
  polling before another mutation. Do not mix unconfirmed writes into the
  dependency chain.
* Call `poll(context, id)` on subsequent ticks. Yield on PENDING. A terminal
  result consumes the slot. Only OK permits a dependent save. Reads see the
  previous complete snapshot until host confirmation, then the new file.
  Each file has its own commit point. No multi-file atomicity is implied.
* `cancel(context, id)` before Worker microtask dispatch returns OK and poll
  reports CANCELLED. After dispatch cancel returns PENDING until settlement,
  or INVALID_STATE if already settled. Always poll. Closing drops unsent work
  and abandons outstanding observations. To guarantee a receipt, finish the
  save state machine before closing. Manager drains its posted queue on exit.
* The Worker offers the service only with save grants and a `host.commitFile`
  function. It returns a Promise resolving to true only after Manager awaits
  the ordered storage.persist call. A per-request MessagePort carries the
  receipt. Manager 13e13bb needs the receipt integration before use.
  IndexedDB transaction completion commits the whole journal record.
  With a directory grant the host must also await conflict checking, any
  replacement stream close and journal finalization. A failed or missing
  receipt is CORE_ERROR. The journal may already contain the complete new
  record even if directory write-back failed. The Worker rejects further
  mutations until remount and reconciliation. This is logical single-file
  replacement under one writer, with no promise of physical fsync, rollback,
  cross-tab isolation or simultaneous visibility across storage backends.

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

### Optional MP4 decode in a Worker

This path uses Manager's existing immutable file list and synchronous range
reader. It needs no Manager change, page element, audio device, new v4 service
or native decoder thread. It is separate from the MPEG-PS path above.

1. Link `movie.cpp` into the Emscripten producer with the same v4 headers as
   `session.cpp`. Include `movie.h` in C/C++ or enable the Rust SDK feature
   `browser-movie` on wasm32-unknown-emscripten.
2. Import `installMovie` from this directory's `movie.js` into the producer
   adapter. Bundle that adapter as **one browser ESM file**, including
   Mediabunny 1.66.8 (MPL-2.0). Keep its license and corresponding source
   available with the producer. Do not ship a bare package import, load
   scripts from a CDN, or append this code to every core.
3. Call `installMovie(module.instance(), host)` in adapter.open before
   `openSession`. Pass an exact relative name from host.paths, e.g.
   `movies/clip.mp4`, without a /game prefix. Skip the in-memory mount for
   movie-only files. Archive resolution and candidate selection stay in the
   producer. The adapter never searches for replacement assets.
4. On each playing tick, pull up to a small packet budget while the consumer
   has room. Stop on PENDING and return to the event loop. Suspend pulls when
   paused. The decoder may prefetch a bounded queue. Do not spin or use a
   blocking cutscene loop.

Rust: `BrowserMovieDecoder::open(path, limits, generation)` starts an
asynchronous open. Supply the nonzero generation used by your PCM queue.
`poll()` returns None, a one-packet DecodeCompletion::Packets, drained EOF,
or an error. There is no separate Opened event. Drop the decoder to cancel.
Feed audio to PcmQueue and the existing mixer. Use the producer's presentation
clock to schedule video. Complete a movie after its queued output has played.

C/C++: `shinki_movie_open` returns a nonzero instance-local handle. A zero
handle rejects the open. Poll with null destination and zero capacity to
probe. CAPACITY describes the pending packet. Retry with that many bytes
without yielding. OK with kind 1 is BGRA8, kind 2 is little-endian signed
16-bit interleaved stereo at 48000 Hz, and kind 0 is drained EOF. Timestamps
and durations are in microseconds. Close on skip, error and EOF. A late poll
on a closed handle returns CANCELLED. These are local link symbols only.

One MP4 at a time. The browser must decode its primary video and any primary
audio. The two-argument installer accepts 48 kHz mono or stereo. For 32 and
44.1 kHz mono or stereo, pass AudioResampler as the third argument. Bundle it
from the same pinned package via the relative path in tests/browser.py.
This uses internal buffer fields of 1.66.8 to limit output blocks to 1024
frames. Recheck those fields and run the Worker fixture before upgrading.
Conversion preserves the input timeline and drains the partial final block.
Discontinuous converted tracks fail. No seek, subtitles,
archive parser, GPU surface or UI is included. The adapter caps each host read
at 64 KiB, demux range at 16 MiB and source cache at 2 MiB. The ready FIFO
holds at most four packets. Codec and demuxer internal allocations are
separate. Unsupported inputs fail instead of silently dropping audio.

For the optional Chrome smoke test, set COREKIT_MOVIE_TOOLS to an isolated
directory with Node dependencies installed using
`npm install --ignore-scripts --no-audit --no-fund --save-exact mediabunny@1.66.8 esbuild@0.25.12`.
Use the browser test below with FFmpeg (libx264 and AAC) on PATH. It generates
one second of synthetic video with B-frames and tone plus a silent remux.
It checks bounded reads, cancellation, reopen, undersized limits, short reads,
packet copy retry, BGRA order, monotone PTS, sample counts and full drain.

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
fixture uses a synthetic snapshot, records legacy writes in memory and tests
confirmed writes against real IndexedDB transactions including abort and
reopen. It does not exercise a real game or a deployed player.

Set COREKIT_SHARED_HEAP=1 for cross-origin isolation and extra calls with
a shared WebAssembly.Memory in the same Chrome Worker. These exercise path
decoding, file reads and (with COREKIT_MOVIE_TOOLS) movie output directly.
The synthetic Emscripten session itself still uses ordinary memory.
