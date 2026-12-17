# CoreKit v4 experimental contract

The native entry point is `shinki_emu_query(4, &api)`. Use the generated [C header](Source/FamilyApi/shinki-emu-abi/include/shinki_emu.h). Check status, non-null and alignment, header size, ABI version and `ShinkiEmuCORE_LAYOUT` before using any callbacks. A mismatch is fatal to that load. ABI v3 and pre-layout v4 modules are unsupported.

## Discovery and sessions

The resident table provides discovery through `describe` and `extension`. Session operations are `open`, `input`, `state`, `cancel`, `close`. The host serializes ordinary session calls. Cancellation may run concurrently. Open failures release their resources. Close consumes a live handle exactly once, after the host has stopped new work. Never release a module while its frame leases are live.

A multi-engine module exposes `shinki.emu.multi_core` version 1. The directory binds unique implementation IDs and family IDs to immutable API tables. Select a known ID directly. The optional path selector must return a table from that directory. The package ID is a router alias. Do not register logical implementations individually in Manager.

## Extension tables

Pass the exact UTF-8 name and independent version. Unsupported extensions return UNSUPPORTED and a null pointer. Pointers are valid for the resident module lifetime. The host rejects truncated or misaligned tables. The SDK can use `standard_extensions!` and `CoreApi::table` to construct and read the standard tables.

| Core-provided name | Version 1 table | Use |
|---|---|---|
| shinki.emu.diagnostics | DiagnosticsSinkV1 | Bind a host log sink |
| shinki.emu.probe | ProbeV1 | Extra read-only recognition, optional |
| shinki.emu.cpu_frame | CpuFrameV1 | Poll and release immutable software frames |
| shinki.emu.session_control | SessionControlV1 | Submit menu actions |
| shinki.emu.session_pause | SessionPauseV1 | Pause or resume on the owner thread |
| shinki.emu.cooperative_pump | CooperativePumpV1 | Advance a cooperative VM once per scheduling step |
| shinki.emu.callback | CallbackV1 | Session callbacks and results |

Select at least one usable output. A game that requires capture needs a readable frame path. A cooperative core must not also run an autonomous clock. The SDK maintains the service list only for open. Copy individual tables before returning. Context pointers are scoped to the session.

Host services include `shinki.emu.async_text`, `shinki.emu.directories`, `shinki.emu.audio_output`, `shinki.emu.gpu_scene` and `shinki.emu.asset_upscale`. Resource upscaling is negotiated independently from the scene table. It uses the same scene target and context. When the host declines a registration the core must upload the original texture. Keep the original crop and input coordinates. See `gpu_scene::register_scaled_assets` for cropped sprites.

## Bidirectional callbacks

Bind a copy of the core endpoint to the returned session. The host may pass its own endpoint through the open service list. A method index addresses the peer declaration for that binding. Match method name and version before use. Messages carry a session, context generation, nonzero request ID, optional parent, operation and bounded UTF-8 payload. Use JSON strings for 64-bit business IDs.

CALL, RETURN and CANCEL share the same callback. The immediate status reports delivery. A reply carries a separate status and payload, so the JSON value false is a valid result. Never wait inside the entry point. Enqueue results on the receiving side. Reject nested state changes even when the outer call can use them. Revalidate context before applying a reply. Drop stale results and cancel outstanding work before close. A PE or WASM pointer never crosses a worker boundary.

See the independent Lucifen adapter for optional pause, safe save-menu requests, and a read-only callback. The Emscripten session bridge in `Source/SDK/shinki-emu-browser` is shared by Rust and libretro producers. The desktop Luau execution path and the browser bridge do not yet expose the same set of services.
