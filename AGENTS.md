
## ShinkiEMU native core builds

Use a thin Rust producer package for native engines, including C/C++ libretro cores. Its build.rs invokes the engine's build system and reports the actual target library, resources and license notices in CoreKit's core-build.json format. Keep engine-specific build flags and dependency pins in the producer. Share platform setup, validation, staging and publication through CoreKit.

Use the standard .shinki/core-ci.py entry point and locked Cargo build. For libretro, run the pinned CoreKit driver on Forgejo via the manual platforms.yml workflow. Keep build jobs read-only and use the separate maintainer publication step after reviewing the downloaded artifacts. Preserve the Cargo message log, dependency closure, tracked runtime descriptor and release identity. Use the common release verifier and publisher for standalone and signed-host ZIPs. Do not maintain a parallel per-engine packager or release workflow that bypasses those checks. Record compilation, assembly and device testing separately.

## Target and execution checks

A target identifies the artifact. Select a compatible SDK host independently. Keep the requested target in Cargo, native build reports, closure checks and publication. Respect SHINKI_VERIFY_DYNAMIC_LOAD in producer hooks. Explicitly report skipped execution when cross-compiling. Validate package bytes, dependency architecture and tracked descriptors even when dynamic loading is disabled.

Before dispatch, check the repository Actions switch and default-branch workflow registration as well as existing runs. A queued run with no jobs can predate Actions enablement. Check actual job labels after rerouting. For browser cores use the tracked Web plan, pinned toolchain and common verifier. Exercise Manager worker loading, granted saves, clocked null PCM, changing game frames and shutdown. Keep candidates separate from accepted releases.
