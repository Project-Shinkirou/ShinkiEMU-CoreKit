# Native session and audio helpers

This crate works independently of the host ABI. It adapts the worker lifecycle from kid-engine and the MIT OR Apache-2.0 ShinkiEMU tilefix example at 23640ce9fdeccaa7a630493a1a13b7d8776f4183.

Use `worker::Worker::start` with a bounded input queue. The run callback owns the engine. It must poll a cancellation flag during long operations and stop on disconnection. The cancellation callback sets that flag and returns a wake command. It must tolerate repeated calls, including after the worker has finished. The finish callback observes success or failure, including unwinding panics. Both stop and drop join the thread. Keep the worker on the owning thread and release any locks needed by the loop before shutdown.

The optional `audio` feature enables Kira channels. Use `device` for CPAL output. Without a CPAL feature elsewhere in the dependency graph, `audio` alone uses Kira's mock backend. The manager is created on first playback. `replace` returns the previous handle only after the new sound starts. Stop or fade that handle according to the engine's policy. Channel numbers, volume scales and loop regions belong to the caller.

Run the mock tests with `cargo test --locked -p shinki-emu-playback --features audio`. Check the actual device configuration separately with `cargo check --locked -p shinki-emu-playback --features device`.
## Desktop FFmpeg pipes

On Windows, macOS and Linux, `ffmpeg::decode` accepts an absolute executable path supplied by the host, input bytes and fixed input/output enums. Use `Input::Avi`, `Input::H264` or `Input::Oma` and choose stereo S16LE or scaled RGBA. The child receives data on stdin and only the pipe protocol is enabled. No executable is bundled.

Drain the supplied reader to EOF on success. Return an error to abort. Enforce the core's byte and duration limits while consuming output. A cancellation flag can terminate a child during decoding. Disconnect bounded frame queues before joining so that a blocked consumer callback can also return. The core owns timestamps, publication order and fallback policy.
