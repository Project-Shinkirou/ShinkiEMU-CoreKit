# Optional session audio output

Cores opt in by returning a pointer to the static `AUDIO_OUTPUT_MARKER` for
`shinki.emu.audio_output` version 1 in CoreApi.extension. The host puts an `AudioOutputV1` service in
the ABI v4 `OpenRequest.services` array. Match both name and version. Copy
the table during open. A missing service selects
the original output. Reject malformed services. Never open both devices.

With the SDK runtime feature, call unsafe `host_audio::HostAudioSink::from_request`
on the original request pointer during open. Pass the returned sink to the
audio worker when present. Configure interleaved stereo 48 kHz f32, submit
mixed PCM via AudioSink::write and flush before idling. The host copies borrowed
samples before return. Use progress().played_frames to observe playback.
The game retains decoding, mixing and media timing. On pause stop submitting
new samples. Cancel before joining blocked workers. No callback may survive
close or a failed open. A failed device is an error. A null output is explicit.

## Load, rollback and seek

Keep the V1 marker. A supporting Manager also supplies the optional
`shinki.emu.audio_output.control` service at version 2 (`AudioOutputV2`).
It controls the same mixer and has the same session lifetime. No changes to
the V1 table, core query or ABI version are required. Never advertise the
control service as a core extension.

1. Stop scheduling old work. Invalidate stale decoder jobs and clear local PCM,
   mixer and resampler queues. Use one producer for V1 write/flush.
2. Call discard from a control thread without holding locks needed by the
   producer. It can interrupt a backpressured write/flush with `CANCELLED`
   for that call (SDK write returns `Ok(None)`). Do not replay that buffer.
   Synchronize with the old producer before resuming. Only discard can resume
   output after this interruption. V1 cancel always ends output permanently.
3. On success rebase the media clock and submit new PCM through V1.
   The device stream stays open. Hardware buffers already handed off can
   still play a short tail. A missing control service leaves V1 running.
   Permit a queued tail or defer the transition on those hosts. Do not
   substitute flush (pads/drains) or cancel (terminal) for discard.

Rust with the SDK runtime feature, after constructing the sink during open

```rust
use shinki_emu_sdk::{host_audio::HostAudioSink, runtime::SessionResult};

fn seek_audio(sink: &HostAudioSink) -> SessionResult<bool> {
    if !sink.discard_pending()? {
        return Ok(false); // V1-only host. No change to its queue.
    }
    Ok(true)
}
```

Use `supports_discard_pending()` before choosing a seek policy.
`progress_v2()?` returns an optional coherent snapshot. Counters use 48 kHz
source frames and remain cumulative across generations. Generation starts at
zero and advances once per successful discard. Pending frames equal
`accepted_frames - played_frames - discarded_frames`. Discard retires every
accepted frame not yet reported played, including device latency. Padding
accepted by flush can count toward the totals. V1 progress retains its two
monotonic counters and cannot distinguish discarded frames.

C or C++ callers copy a validated control table during open. Match the exact
key and `ShinkiEmuAUDIO_OUTPUT_CONTROL_VERSION`. Reject duplicates, a null or
misaligned table, short entry or header, wrong header version, null context
or missing functions. Pass NULL below when the optional service is absent.

```c
#include "shinki_emu.h"
static ShinkiEmuStatus on_load(const ShinkiEmuAudioOutputV2 *control,
                               ShinkiEmuAudioProgressV2 *snapshot) {
    if (!control) return ShinkiEmuUNSUPPORTED;
    ShinkiEmuStatus status = control->discard_pending(control->context);
    if (status != ShinkiEmuOK) return status;
    return control->progress(control->context, snapshot);
}
```
