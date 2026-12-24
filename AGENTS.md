
## ShinkiEMU native core builds

Use a thin Rust producer package for native engines, including C/C++ libretro cores. Its build.rs invokes the engine's build system and reports the actual target library, resources and license notices in CoreKit's core-build.json format. Keep engine-specific build flags and dependency pins in the producer. Share platform setup, validation, staging and publication through CoreKit.

Use the standard .shinki/core-ci.py entry point, locked Cargo build and reusable core-ci.yml workflow. Preserve the Cargo message log, dependency closure, tracked runtime descriptor and release identity. Use the common release verifier and publisher for standalone and signed-host ZIPs. Do not maintain a parallel per-engine packager or release workflow that bypasses those checks. Record compilation, assembly and device testing separately.
