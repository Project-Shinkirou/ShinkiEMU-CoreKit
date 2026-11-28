# Independent core build and staging contract

This contract builds and packages one core from its own Git checkout. The reusable workflow has read-only repository permissions, disables credential persistence, and uploads CI artifacts only. It never checks out Manager or dispatches a release.

`forks.toml` records all 11 organization adapter pins from ShinkiEMU `1114b4ccf772557637dc6545d153356b31c0f1c4`. It includes actual fork Cargo manifests, ABI-exporting features, reported artifact kind, target modes, and notice inventory. The pins match the resolved commits in that revision's `Cargo.lock` and the inspected local fork checkouts. This file records the migration baseline; it is not a workflow matrix or a release allocator.

## Producer and workflow inputs

1. In each producer repo, own the checked-in lockfile, native dependency pins and target setup, and a `.shinki/core-ci.py` entry point. The workflow calls it with `--target TRIPLE --mode standalone|signed-input --out BUILD_INPUT_DIR`. It must provision verified inputs, run the adapter's relevant tests, and capture the JSON stdout of one successful `cargo build` or `cargo rustc` with `--locked --release --lib --target TRIPLE --message-format=json` in `BUILD_INPUT_DIR/cargo.jsonl`. Do not prepend stdout from installers or append a second Cargo build to that log. Tests and smoke runs must use repository-owned fixtures, not user games.
2. Select the actual local adapter Cargo package as `producer`. For `native-shared`, the packer takes the absolute native path reported in that build script's `core-build.json`. For `rust-cdylib`, it takes the only dynamic library reported by Cargo for `producer` or an explicit local `library-package`. The signed iOS path also supports a `native-static` report with an already linked Cargo cdylib; the `.a`/`.lib` is not the packaged library. The target and plugin ID must match the build report. The packer never walks `target/` looking for an apparent library.
3. The workflow invokes CoreKit's `shinki-emu-core-closure` after the producer build. It reads the real Cargo output, resolves target dependencies, collects licenses with pinned `cargo-about 0.9.3`, and writes `BUILD_INPUT_DIR/closure.json`. The producer must surface by-name runtime modules and all required adapter/inventory notices in its build outputs. Preserve runner values needed by closure resolution (such as `ANDROID_NDK_HOME` and `VCToolsRedistDir`) across steps through `GITHUB_ENV`; pass the optional `about-config` input for reviewed per-core license policy. `native-inputs.json` contains search candidates and notices; it is not a resolved closure. A failed installer, missing redistributable, unresolved import, or absent license fails the job.
4. For fork artifacts, pass a reviewed, Git-tracked attribution JSON relative to the producer checkout. Fields: `adapter_branch`, `release_sequence`, and `upstream_identity` with `repo`, `ref_kind`, `ref_name`, `commit`. The packer derives the adapter URL/SHA from the explicitly designated repository and verified clean checkout; it computes the existing `CoreIdentity` version from those fields. `frozen_attribution` is historical input for planning, not proof of a new reservation. Check the current public catalog and allocator before accepting a number for a new build. Never reuse a published sequence; a previously reserved but unpublished number is usable only with the release owner's confirmation. The workflow has no sequence counter and no publish job.
5. For first-party artifacts, pass `version` instead of `attribution`. The workflow injects `SHINKI_EMU_PRODUCT_VERSION` and `SHINKI_EMU_PRODUCT_SOURCE_COMMIT` before the build. The core should test that its descriptor reports its own repo version and commit. `source-commit.txt` is the exact 40-byte core checkout SHA, covered by the package manifest; it is not Manager's SHA.

The fork calls `.github/workflows/core-ci.yml` from this repository at a reviewed full SHA and passes the same SHA as `corekit-rev` for its tools checkout. Add a matrix row only when its native setup, tests, and resolved closure are implemented. For iOS use native macOS/Xcode; OHOS tooling remains local to an SDK-equipped producer. The staging CLI also runs locally with Python 3.11+.

### First-party OpenHarmony inputs

`build_first_party_ohos.py` builds one row from the owning repository, resolves
its runtime and notice closure, and verifies the staged `signed-input`. It does
not build, sign, or upload a HAP.

| `--kind` | `--target` | Example `--version` | Use |
| --- | --- | --- | --- |
| `adv32`, `lucifen` | `aarch64-unknown-linux-ohos` | `0.1.0-beta.1` | ARM64 device composition |
| `cmvs` | `aarch64-unknown-linux-ohos` | `0.1.0-beta.5` | ARM64 device composition |
| `musica` | `aarch64-unknown-linux-ohos` | `0.1.0-beta.6` | ARM64 device composition |
| `musica` | `x86_64-unknown-linux-ohos` | `0.1.0-beta.6` | Local simulator QA only |

Pass the exact approved version for the selected producer. `--version` has no default.

Use a Windows x64 runner with DevEco Studio and the OpenHarmony 5.0.5 native
SDK (API 17), Visual Studio C++ Build Tools and Windows SDK for host tools,
Git/Git LFS, Python 3.11+, Rust 1.99.1 with the selected OHOS target, and
`cargo-about 0.9.3` on `PATH`. The SDK must include its LLVM toolchain, sysroot,
CMake/Ninja, redistributable `libc++_shared.so` and notices. Allow the producer's
locked Cargo and vcpkg dependencies to resolve from their pinned sources or
preseed the runner's caches. GitHub-hosted runners do not carry this SDK; use a
local workstation or a private SDK-equipped runner.

Open the **x64 Native Tools Command Prompt for VS**, then launch
`"%ProgramFiles%\Git\bin\bash.exe" --login` (adjust for your Git install). Use the
native Windows Python and DevEco tools from that shell. The path pair below must
be two sibling checkouts: the exact owning producer with its HTTPS `origin`
(`https://github.com/Project-Shinkirou/shinki-emu-<kind>.git`), and a clean
`CoreKit` at `58d00070ebe02030de1cde9e3d91abd696201067` with LFS files present.
The producer Cargo manifests resolve their ABI, SDK and native recipes through
`../CoreKit`; run the launcher from the checkout that contains it and leave the
pinned sibling at the tooling revision.

```bash
export OHOS_SDK_NATIVE='D:/Huawei/DevEco Studio/sdk/default/openharmony/native'
export RUSTUP_TOOLCHAIN=1.99.1
root='E:/shinki-ohos'
corekit="$root/CoreKit"
target=aarch64-unknown-linux-ohos
launcher='/path/to/reviewed/CoreKit/tools/core-ci/build_first_party_ohos.py'

rustup target add "$target"
cargo install cargo-about --version 0.9.3 --locked --features cli --bin cargo-about
CARGO_TARGET_DIR="$root/host-tools" cargo build --locked \
  --manifest-path "$corekit/tools/core-ci/core-closure/Cargo.toml" \
  -p shinki-emu-core-closure

args=(--source "$root/Musica" --kind musica --target "$target" \
      --version 0.1.0-beta.6 --out "$root/private/$target/musica" \
      --closure-tool "$root/host-tools/debug/shinki-emu-core-closure.exe")
python -B "$launcher" "${args[@]}" --dry-run
python -B "$launcher" "${args[@]}"
```

The Windows launcher calls `llvm/bin/clang.exe`, `clang++.exe` and `llvm-ar.exe`
directly, not the SDK's `*-clang.sh` wrappers. A target-specific `@clang-target.rsp`
quotes the SDK sysroot even when it contains spaces; keep `--out` a new,
space-free path because `cc` splits its flags on whitespace. The Rust linker
uses `--no-undefined`, a 4 KiB maximum page size, and the Manager-facing
`libshinki_emu_core_<kind>.so` SONAME. The command preserves the already-linked
library and uses the producer's own version and exact `HEAD` for provenance.
`--dry-run` prints the same argv, environment overrides and response file
contents without needing an installed SDK. It still reads the producer's Git
`HEAD`. Use a dedicated `CARGO_TARGET_DIR` if sharing a Cargo cache across runs;
the default is the row's `--out/target`.

In a private workflow, run the last command once for each declared row after
checking out those same inputs and provisioning the host resolver. Hand off
`--out/artifact/<target>/shinki.emu.<kind>/` and its `origin.json` to the separate
Manager composition input lock review. Keep the staged files on the runner by
default, with no artifact upload step. The x86_64 row stays local-only. HAP
assembly, signing, and publication are separate.

The reusable `first-party-ohos.yml` workflow runs only by manual dispatch from the owning repository's `main`; a public repository needs branch protection. The Windows x64 self-hosted runner labeled `shinki-ohos` must provide the DevEco native SDK and the `OHOS_SDK_NATIVE` repository variable. Only a private producer can retain the inputs as an Actions artifact, and only when explicitly requested. The workflow does not assemble or sign the HAP.

### Closure JSON

| Field | Required contents |
| --- | --- |
| `target` | Exact Rust target, equal to Cargo's reported target. |
| `library` | `{source, sha256}` for the actual Cargo/native shared library. |
| `runtime` | Flat `{source, dest, sha256}` records with loader basenames for redistributable dependencies. Empty only when the resolver establishes no bundled runtime. |
| `resources` | Extra target-specific `{source, dest, sha256}` records under `Resources/`. |
| `licenses` | Extra target-specific `{source, dest, sha256}` records under `licenses/`. |

`source` is an absolute regular-file path on the same runner, with links/reparse points rejected. For an explicitly permitted Linux SONAME link, the resolver records its real file under the original loader basename. Assets named by `core-build.json` are added directly without rewriting the original receipt. A repeated destination must refer to the same file with the same spelling and digest. Include the existing Cargo-native license assets, `licenses/rust-licenses.html` from `cargo about generate --locked --fail --target TRIPLE` against the actual target and features, and `licenses/pinned-sources.txt` from the resolved Git source commits in `Cargo.lock`. Android also includes the exact NDK's `NOTICE` and `NOTICE.toolchain` under `licenses/android-ndk/`. Continue carrying inventory notices and redistribution source/relink materials required by each license; a package hash does not establish a redistribution grant.

## Outputs

- **Standalone:** `shinki-emu-core-<slug>-<version>-<platform>-<arch>.zip`, detached `core.json`, and `receipt.json`. The ZIP has `core.json` at its root and the exact native library, resources, licenses and each resolved runtime file alongside it as declared in the manifest. The archive keeps `shinki.emu.core_package.v1` and ABI `shinki.emu.native.c.v3`; the sidecar binds the archive size/SHA-256, original build report and closure digests, manifest digest and repo/commit/target. macOS desktop retains the existing `@rpath` install-name and ad-hoc signing pass on staged copies before final hashing.
- **Signed composition input:** `<output>/<triple>/<plugin_id>/` with the already linked library, `core.json`, every hashed payload file, and `origin.json` with exactly `{repo, commit, target, manifest_sha256}`. This mode emits no standalone ZIP and does not sign or relink the library. iOS requires the correct image architecture/platform, install name `@rpath/<plugin_id>.framework/<plugin_id>`, query export and no private dynamic dependencies. OHOS includes its redistributable runtime closure without copying device-owned libraries. Manager is responsible for bundle signing and separately reviews a lock of the `origin.json` hashes; `origin.json` is not signed attestation.
- Android host Java/AAR assets from `shinki/android-host` are a separate Manager composition input. They do not belong in the standalone native ZIP or the iOS/OHOS stage and need their own reviewed host receipt.

## Per-fork migration still required

| Forks | Required migration |
| --- | --- |
| RFVP, Siglus, Artemis, Sena, Ethornell, ReMinori, cmvs-rs | Repoint ABI/SDK/build crates from old ShinkiEMU Git revisions to released CoreKit pins and lock the selected adapter graph. Preserve the features in `forks.toml`. Freeze each target's dependency setup and licenses: RFVP needs Linux's GStreamer/ALSA plus target-specific host glue; Artemis needs its actual FFmpeg/libass closure; Sena's embedded MS PGothic requires authorization or a separately accepted replacement. Retain Android Activity/audio behavior where supported, and use a fork-owned Apple entry link for the iOS-enabled rows. |
| Kiri web and Impacto | Keep the actual CMake install outputs and dynamically loaded libraries, not the Rust build-driver rlib. Move the vcpkg overlays and pinned native inputs into a CoreKit/fork-owned setup, retain Windows DLL compatibility (notably shared `fmt`), and preserve the FFmpeg redistribution closure. Keep Kiri web host Java separate. |
| Ren’Py | Keep the hash-pinned SDK/Python/Cython/SDL2 inputs, platform-specific interpreter and replacement chain, and the complete CPython/native material and notice set. An Android host or FFmpeg recipe does not implicitly provide these. No iOS row until its native build is real. |
| KrKr2 | Use the Android report's CMake `.so` and independent Java/AAR staging. Move the iOS private static link/query wrapper out of Manager; keep the independently linked framework install name and `cores/krkr2` resource placement. Preserve Bison >= 3.8.2 and the exact target's vcpkg inputs. No desktop ZIP rows. |

For every row, reconcile any Cargo patches previously injected by the Manager workspace (Roukaku/FFmpeg/cpal among them) with the fork's own lock. A successful upstream-engine build does not alone prove the Shinki ABI adapter, target closure, or license gates.

## Narrow acceptance

After one migrated producer creates a real `cargo.jsonl` and `closure.json`, run `python stage_core.py --help` for the explicit input flags, then stage that single target. Run `python -B verify_core_asset.py OUTPUT --plugin-id ID --target TRIPLE --mode standalone` (or `signed-input`). The checker reads every staged member and checks the manifest, receipt and actual digests. For a negative gate, copy the closure outside the checkout and change one required file digest or its target: staging must exit nonzero and leave no new output. For signed composition, additionally verify the CoreKit/Manager reviewed lock before consumption. No native installer or target acceptance is inferred from a legacy release ZIP.

## Publishing an independent core

After the split Manager release is public, prepare `redistribution.zip` with a root `SOURCE.md`, all applicable source or relink materials, and the original notices. Keep private grants and signing credentials out of the archive. Review the actual archives and keep a local `redistribution.json` with:

- `manager`: exact public Manager `tag` and `commit`.
- `repo` and `source_commit`: the owning core repository URL and exact producer SHA.
- `packages`: a map from each selected platform ZIP name to its reviewed SHA-256.
- `archive`: `{name, size, sha256}` for `redistribution.zip`.
- `attachments`: additional `{name, size, sha256}` records for any `redistribution-*.zip`; otherwise `[]`.

From a clean checkout of the owning producer, verify local evidence before publication:

```sh
python -B /path/to/CoreKit/tools/core-ci/publish_core.py \
  --source . --review /path/to/redistribution.json \
  --artifact /path/to/windows --artifact /path/to/linux
```

Pass `--publish` only after review. It checks the Manager release and exact core source anonymously, creates a draft in the owning repo, compares all uploaded archive hashes, reserves a new tag at the exact producer commit, and promotes the draft. Existing tags are not overwritten. The command does not edit the Manager catalog; add its verified public URLs and byte digests to the catalog through the normal metadata review.
