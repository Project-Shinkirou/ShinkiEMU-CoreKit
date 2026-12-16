# Optional session audio output

Cores opt in by returning a pointer to the static `AUDIO_OUTPUT_MARKER` for
`shinki.emu.audio_output` version 1 in CoreApi.extension. The host appends
`OpenRequestAudioV1` to the ABI v3 open layout only for supporting cores.
The prefix remains `OpenRequestDirectoriesV1`. A missing service selects
the original output. Reject malformed services. Never open both devices.

With the SDK runtime feature, call unsafe `host_audio::HostAudioSink::from_request`
on the original request pointer during open. Pass the returned sink to the
audio worker when present. Configure interleaved stereo 48 kHz f32, submit
mixed PCM via AudioSink::write and flush before idling. The host copies borrowed
samples before return. Use progress().played_frames to observe playback.
The game retains decoding, mixing and media timing. On pause stop submitting
new samples. Cancel before joining blocked workers. No callback may survive
close or a failed open. A failed device is an error. A null output is explicit.
