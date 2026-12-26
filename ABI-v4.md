# CoreKit v4 experimental contract

The native entry point is `shinki_emu_query(4, &api)`. Use the generated [C header](Source/FamilyApi/shinki-emu-abi/include/shinki_emu.h). Check status, non-null and alignment, header size, ABI version and `ShinkiEmuCORE_LAYOUT` before using any callbacks. A mismatch is fatal to that load. ABI v3 and pre-layout v4 modules are unsupported.

## Output behaviors

Use these optional version 1 names in `Descriptor.behavior` to report the paths
implemented by each logical core on the current target. The service offered by
a host, its wire version, and user settings do not declare core behavior.

- `shinki.emu.caption_output` publishes external captions via the
  `shinki.emu.caption` service. It can coexist with in-game text replacement
  (`shinki.emu.text_hook`) or work independently, with the original text intact.
- `shinki.emu.gpu_scene` submits scene commands to the host renderer.
  Direct surface presentation and CPU frames have their own declarations.
- `shinki.emu.asset_upscale` registers individual assets for host scaling.
  A larger render extent or a final-frame filter alone does not qualify.

## Discovery and sessions

The resident table provides discovery through `describe` and `extension`. Session operations are `open`, `input`, `state`, `cancel`, `close`. The host serializes ordinary session calls. Cancellation may run concurrently. Open failures release their resources. Close consumes a live handle exactly once, after the host has stopped new work. Never release a module while its frame leases are live.

A multi-engine module exposes `shinki.emu.multi_core` version 1. The directory binds unique implementation IDs and family IDs to immutable API tables. Select a known ID directly. The optional path selector must return a table from that directory. The package ID is a router alias. Do not register logical implementations individually in Manager.

## Named negotiation (layout 53484b4900040002)

A key is the direction, case-sensitive name (1–128 printable ASCII bytes,
no spaces), and nonzero exact u32 version. A single version is a singleton
range. For multiple versions offer each supported pair and try the preferred
versions in descending order. Never infer support between two versions.
Use OK for a match, UNSUPPORTED for an absent name, INCOMPATIBLE for a
known name with no such version, and INVALID_ARGUMENT for invalid keys,
duplicate offers, missing or malformed tables. Failed extension queries
write null. A caller may retry a different supported version on INCOMPATIBLE.
A missing optional endpoint remains disabled. Reject missing required
endpoints, malformed offers and unmet dependencies before starting the VM.

| Direction | Lookup | Ownership |
|---|---|---|
| Core behavior | Descriptor.behavior(name, version) | Pure declaration, no table |
| Core extension | CoreApi.extension(name, version, out) | Immutable module table, valid until unload |
| Host service | OpenRequest::service(name, version) or matching ServiceEntry | Borrowed during open, copy table before return |

Core behavior v1 names use the prefix `shinki.emu.` and suffixes
`cpu_surface`, `direct_surface`, `text_hook`, `async_text`,
`live_configuration`, `render_extent`, `native_script_identity`,
`configured_font_priority`, `native_embedded_text`, `native_name_resources`,
`authored_gallery_clip`. Async text requires text hook. CPU output also
requires a working cpu_frame table. A declared behavior cannot supply
a missing callback. Resolve each logical implementation separately.
HostServices is the fixed bootstrap for cancellation, window and text.
The additional service span has no protocol count ceiling. Check count
multiplication, alignment, readable size and every required handler before
use. ServiceEntry supplies the size and version for unprefixed tables.
For header-prefixed tables check the inner header too. Core extension
headers use the requested version unless an existing contract explicitly
specifies the ABI header. Cache typed dispatch at discovery/open only.
Never retain the service array. Host contexts expire on failed open or
after close returns and all callbacks have stopped.

Audio_output offers a core marker and a separate host AudioOutputV1.
Callback has independent core and host tables. Neither direction implies
the reverse. Use the negotiated pair only when both endpoints are usable.
Numeric patch receipt flags remain private to the patch format. Rebuild
all components together. Never load layout 53484b4900040001 as layout 2.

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

See [session audio](host-audio.md) for the optional `shinki.emu.audio_output.control` v2 service, discard semantics and V1 fallback.

Host services include `shinki.emu.async_text`, `shinki.emu.directories`, `shinki.emu.audio_output`, `shinki.emu.gpu_scene` and `shinki.emu.asset_upscale`. Resource upscaling is negotiated independently from the scene table. It uses the same scene target and context. When the host declines a registration the core must upload the original texture. Keep the original crop and input coordinates. See `gpu_scene::register_scaled_assets` for cropped sprites.

## Bidirectional callbacks

Bind a copy of the core endpoint to the returned session. The host may pass its own endpoint through the open service list. A method index addresses the peer declaration for that binding. Match method name and version before use. Messages carry a session, context generation, nonzero request ID, optional parent, operation and bounded UTF-8 payload. Use JSON strings for 64-bit business IDs.

CALL, RETURN and CANCEL share the same callback. The immediate status reports delivery. A reply carries a separate status and payload, so the JSON value false is a valid result. Never wait inside the entry point. Enqueue results on the receiving side. Reject nested state changes even when the outer call can use them. Revalidate context before applying a reply. Drop stale results and cancel outstanding work before close. A PE or WASM pointer never crosses a worker boundary.

See the independent Lucifen adapter for optional pause, safe save-menu requests, and a read-only callback. The Emscripten session bridge in `Source/SDK/shinki-emu-browser` is shared by Rust and libretro producers. The desktop Luau execution path and the browser bridge do not yet expose the same set of services.

## Optional gamepad input

A core that returns a static Header of version 1 for `shinki.emu.gamepad` accepts
additional InputEvent kind 0x10001 on port zero. The existing array stride stays
unchanged. For button numbers 0 through 15 (libretro joypad order), x is 0 or 1.
For numbers 16 through 19, x is the signed normalized left X, left Y, right X
or right Y respectively. Positive Y points down. Drop held state on focus loss,
suspension or disconnect. Hosts must negotiate the marker before emitting this kind.

## Optional caption snapshots

Use only the highest supported version of the host service `shinki.emu.caption`.
Version 1 accepts plain text. Version 2 uses the same table layout, with a bounded
UTF-8 JSON snapshot in the source argument and empty translated bytes. Publish
commits a view and preview only displays it. The session, context and sequence
are passed separately. Increment the sequence on each new visible ordering.
The host tracks lines by ID and source revision, not position. Use a stable
decimal string ID per occurrence. An empty lines array clears the visible view.

```json
{"history":false,"lines":[{"id":"12","revision":0,"speaker":"A","text":"Hello"}]}
```

A view is limited to 64 KiB and 128 lines. Reuse IDs in the history view.
Change context on loading a save so old results can never update new text.

## Optional routed input

Query `shinki.emu.input` version 1 for an immutable `InputV1` table with
`Header::of::<InputV1>()`. Hosts without this extension still send ordinary
v4 input. Keep the legacy handler. The SDK exposes the shared types and
router under `shinki_emu_sdk::input` (runtime feature).

Choose exactly one game touch mode per module. LEGACY preserves pointer
conversion. CONTACT reports Down, Move, Up or Cancel with a stable active ID.
GESTURE reports a tap (within 12 logical pixels and 500 ms) or an upward
swipe over 36 logical pixels at release. ACTION replaces these gestures by
the profile's nonzero tap / swipe_up codes. No replay as mouse input.
Mouse and keyboard retain their existing path. PREFER_TOUCH requests a hidden
pad by default. HANDLE_BACK opts into a separate BACK request even in LEGACY
mode. Write 1 to handled only after accepting it, otherwise leave zero.
Dispatch must not run the VM or retain borrowed pointers. Host UI wins hit
testing. Contacts never transfer owners mid-press. Losing focus cancels them.

## Optional GPU scene services

These independent version 1 services are entries in `OpenRequest.services`.
Check the entry name, version, size, alignment and header. Copy tables at open,
stop all callers before close and keep the original GPU scene service layout.

* `shinki.emu.presentation_feedback` supplies `GpuPresentationFeedbackV1`.
  Pass the session epoch and either a null identity for the latest accepted
  scene or the exact `InputV1.displayed` identity for a historical hit test.
  On OK the result includes the complete identity, target and submitted
  sequence. PENDING means no matching retained presentation. STALE_CONTEXT
  denotes a different or expired session. The callback never waits for GPU
  completion. Acceptance is the renderer updating the interaction surface.
  It does not establish physical scanout. Unpresented submissions may be
  skipped. Manager retains the last 256 accepted scene records, including
  native raster frames. Target destruction does not invalidate old input.
* `shinki.emu.sprite_sampling` supplies a Header marker. With this marker use
  `GPU_SAMPLED_SPRITE` (16) with the same fields as `GPU_SPRITE`. Combine a
  blend mode in the low byte of `mode` with `GPU_SAMPLE_LINEAR` (0) or
  `GPU_SAMPLE_NEAREST` (0x100) and optional `GPU_CLAMP_TO_SOURCE` (0x200).
  Other bits are invalid. Source rectangles are half-open logical texel
  regions. An absent source selects the entire texture. Clamping limits the
  interpolated UVs to physical texel centers inside that rectangle after
  asset scaling, without shrinking the quad. Without clamping, linear
  samples may include neighboring atlas entries. The original sprite opcode
  retains its original behavior. This setting does not change final window scaling.

Rust producers using the gpu-render feature can query a hosted target through
`SceneOutput::hosted_target()`. Check `supports_presentation_feedback()` and
call `latest_displayed()` or `resolve_displayed(identity)`. Match both target
and sequence against the retained game state. If no match exists, discard
stale clicks instead of guessing the latest submitted sequence. Maintain a
game-side load generation to reject input predating a rollback.

Use `SceneOutput::supports_sprite_sampling()` before submitting
`SceneCommand::SampledSprite` with `TextureFilter2D::Nearest` or
`TextureFilter2D::Linear` and `clamp_to_source`. On older hosts choose
`SceneCommand::Sprite` explicitly or use an isolated texture. Unnegotiated
sampled commands are rejected before submission. Use the same Roukaku
revision as the SDK for Rust scene types and handle the new enum variant in
exhaustive matches.
