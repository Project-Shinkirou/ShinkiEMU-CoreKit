# Independent core build and staging contract

This contract builds and packages one core from its own Git checkout. The reusable workflow has read-only repository permissions, disables credential persistence, and uploads CI artifacts only. It never dispatches a release. The opt-in OHOS setup fetches just the pinned Manager SDK installer.

Set `platform-setup: true` for native hosted builds. Use Linux for Linux and Android (NDK 30.0.16248370, API 28), macOS hosts with the target SDK for Apple targets, and Windows for MSVC and OHOS. For OHOS, declare the workflow target and SONAME in `.shinki/core.toml`. Cargo receives target-specific linker flags. Preserve them when adding engine flags. The optional `.shinki/check-stage.py` runs from the workspace before mandatory verification. Set `verify-product-runtime: true` to validate product descriptors and manifests. Use `archive-signed-input: true` for signed-host release ZIPs and include both `signed-input` and `standalone` artifacts in the publication pattern.

## Producer and workflow inputs

1. In each producer repo, own the checked-in lockfile, native dependency pins and target setup, and a `.shinki/core-ci.py` entry point. The workflow calls it with `--target TRIPLE --mode standalone|signed-input --out BUILD_INPUT_DIR`. It must provision verified inputs, run the adapter's relevant tests, and capture the JSON stdout of one successful `cargo build` or `cargo rustc` with `--locked --release --lib --target TRIPLE --message-format=json` in `BUILD_INPUT_DIR/cargo.jsonl`. Do not prepend stdout from installers or append a second Cargo build to that log. Tests and smoke runs must use repository-owned fixtures, not user games.
2. Select the actual local adapter Cargo package as `producer`. For `native-shared`, the packer takes the absolute native path reported in that build script's `core-build.json`. For `rust-cdylib`, it takes the only dynamic library reported by Cargo for `producer` or an explicit local `library-package`. The signed iOS path also supports a `native-static` report with an already linked Cargo cdylib; the `.a`/`.lib` is not the packaged library. The target and plugin ID must match the build report. The packer never walks `target/` looking for an apparent library.
3. The workflow invokes CoreKit's `shinki-emu-core-closure` after the producer build. It reads the real Cargo output, resolves target dependencies, collects licenses with pinned `cargo-about 0.9.3`, and writes `BUILD_INPUT_DIR/closure.json`. The producer must surface by-name runtime modules and all required adapter/inventory notices in its build outputs. Preserve runner values needed by closure resolution (such as `ANDROID_NDK_HOME` and `VCToolsRedistDir`) across steps through `GITHUB_ENV`; pass the optional `about-config` input for reviewed per-core license policy. `native-inputs.json` contains search candidates and notices; it is not a resolved closure. A failed installer, missing redistributable, unresolved import, or absent license fails the job.
4. For fork artifacts, pass a reviewed attribution JSON tracked in the exact producer commit. The `plugin_id` must equal the owning organization repository's name, including case, except that `shinki-leaf` owns the existing ABI ID `whitealbum2-Android`. Attribution fields are `adapter_branch`, `release_sequence`, and `upstream_identity` with `repo`, `ref_kind`, `ref_name`, `commit`. The packer derives the adapter URL/SHA from the designated repository and verified clean checkout and computes the existing `CoreIdentity` version. Check the current public catalog and allocator before accepting a number for a new build. Never reuse a published sequence; a previously reserved but unpublished number is usable only with the release owner's confirmation. The workflow has no sequence counter and no publish job.
5. For product artifacts, pass `version` instead of `attribution` and track `.shinki/core.toml` with the exact owning `repo` URL (HTTPS without `.git`) and `plugin_id`. A `Project-Shinkirou/shinki-emu-<kind>` repo owns `shinki.emu.<kind>`. The workflow injects `SHINKI_EMU_PRODUCT_VERSION` and `SHINKI_EMU_PRODUCT_SOURCE_COMMIT` before the build. The core should test that its descriptor reports its own repo version and commit. `source-commit.txt` is the exact 40-byte core checkout SHA, covered by the package manifest; it is not Manager's SHA.

The fork calls `.github/workflows/core-ci.yml` from this repository at a reviewed full SHA and passes the same SHA as `corekit-rev` for its tools checkout. Add a matrix row only when its native setup, tests, and resolved closure are implemented. For iOS use native macOS/Xcode; OHOS tooling remains local to an SDK-equipped producer. The staging CLI also runs locally with Python 3.11+.

### Self-describing core packages

Track `.shinki/runtime.json` to emit `shinki.emu.core_package.v2` for both standalone ZIPs and signed composition inputs. The producer file contains `display_name`, `android_context`, and `implementations`. Each implementation contains the exact ABI `plugin_id` and the stable `family_id`; sort by `plugin_id` and list only selectable implementations, not the container ID unless it is itself selectable. The packer inserts the actual Rust target from the build. `android_context` accepts `required` or `optional` for all Android builds, or an object keyed by Android target triple; other targets emit `optional`.

The publisher compares every staged descriptor to the tracked file at the tagged commit. Producers must also verify the declared implementations against the built adapter's native descriptor and selection callbacks. Producers without a tracked runtime file continue to emit v1. Do not replace a published v1 asset with a v2 package under the same tag.

### First-party OpenHarmony inputs

`build_first_party_ohos.py` builds one row from the owning repository, resolves
its runtime and notice closure, and verifies the staged `signed-input`. It does
not build, sign, or upload a HAP.

Declare each supported OpenHarmony target and its exact ELF SONAME in the
producer's `.shinki/core.toml`. At most one row may set `workflow = true`;
other rows can only be built locally. For example:

```toml
repo = "https://github.com/Project-Shinkirou/shinki-emu-musica"
plugin_id = "shinki.emu.musica"

[ohos]
producer = "shinki-emu-musica"
library_package = "shinki-emu-core-shinki-emu-musica"

[ohos.targets]
aarch64-unknown-linux-ohos = { soname = "libshinki_emu_core_musica.so", workflow = true }
x86_64-unknown-linux-ohos = { soname = "libshinki_emu_core_musica.so", workflow = false }
```

Use the producer's exact approved SemVer. `--version` has no default.

Use a Windows x64 runner with DevEco Studio and the OpenHarmony 5.0.5 native
SDK (API 17), Visual Studio C++ Build Tools and Windows SDK for host tools,
Git/Git LFS, Python 3.11+, Rust stable with the selected OHOS target, and
`cargo-about 0.9.3` on `PATH`. The SDK must include its LLVM toolchain, sysroot,
CMake/Ninja, redistributable `libc++_shared.so` and notices. Allow the producer's
locked Cargo and vcpkg dependencies to resolve from their pinned sources or
preseed the runner's caches. GitHub-hosted runners do not carry this SDK; use a
local workstation or a private SDK-equipped runner.

Open the **x64 Native Tools Command Prompt for VS**, then launch
`"%ProgramFiles%\Git\bin\bash.exe" --login` (adjust for your Git install). Use the
native Windows Python and DevEco tools from that shell. The path pair below must
be two sibling checkouts: the exact owning producer with the HTTPS `origin`
declared in `.shinki/core.toml` (an optional `.git` suffix is accepted), and a clean
`CoreKit` at `480d8e1b53c7653402967d7f764bd5b935807f52` with LFS files present.
The producer Cargo manifests resolve their ABI, SDK and native recipes through
`../CoreKit`; run the launcher from the checkout that contains it and leave the
pinned sibling at the tooling revision.

```bash
export OHOS_SDK_NATIVE='D:/Huawei/DevEco Studio/sdk/default/openharmony/native'
export RUSTUP_TOOLCHAIN=stable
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
uses `--no-undefined`, a 4 KiB maximum page size, and the SONAME from the
producer's tracked row. The command preserves the already-linked library and
uses the producer's own version and exact `HEAD` for provenance.
`--dry-run` prints the same argv, environment overrides and response file
contents without needing an installed SDK. It still validates the producer's
clean `HEAD`, origin and tracked specification. Use a dedicated
`CARGO_TARGET_DIR` to share a Cargo cache across runs; the default is the
row's `--out/target`.

On the SDK-equipped workstation, run the last command for each required local
row. Hand off
`--out/artifact/<target>/<plugin_id>/` and its `origin.json` to the separate
Manager composition input lock review.
Keep the staged files on the runner by default. HAP assembly, signing, and
publication are separate.

`first-party-ohos.yml` selects the producer's one workflow row. Owner release tags use a hosted Windows runner with a pinned HarmonyOS command-line SDK and upload a verified release ZIP. A manually dispatched build from the owner's `main` retains the private DevEco runner and requires either a private repository or branch protection. Private producers can explicitly upload the composition input. The workflow does not assemble or sign the HAP.

Use `archive_signed_input.py` for public iOS device and OpenHarmony ZIPs. It verifies the composition input and checks it against the locked Cargo build and native closure. The reusable `core-publish.yml` accepts these alongside the standalone desktop and Android receipts. A producer that needs additional corresponding source for OpenHarmony may supply `.shinki/release-source.py`, called with `--target`, `--corekit`, `--cargo-messages`, and `--closure` before staging. The hook can add reviewed license and source files to the closure.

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

- **Standalone:** `shinki-emu-core-<slug>-<version>-<platform>-<arch>.zip`, detached `core.json`, and `receipt.json`. The ZIP has `core.json` at its root and the exact native library, resources, licenses and each resolved runtime file alongside it as declared in the manifest. The archive keeps `shinki.emu.core_package.v1` and ABI `shinki.emu.native.c.v4`; the sidecar binds the archive size/SHA-256, original build report and closure digests, manifest digest and repo/commit/target. macOS desktop retains the existing `@rpath` install-name and ad-hoc signing pass on staged copies before final hashing.
- **Signed composition input:** `<output>/<triple>/<plugin_id>/` with the already linked library, `core.json`, every hashed payload file, and `origin.json` with exactly `{repo, commit, target, manifest_sha256}`. This mode emits no standalone ZIP and does not sign or relink the library. iOS requires the correct image architecture/platform, install name `@rpath/<plugin_id>.framework/<plugin_id>`, query export and no private dynamic dependencies. OHOS includes its redistributable runtime closure without copying device-owned libraries. Manager is responsible for bundle signing and separately reviews a lock of the `origin.json` hashes; `origin.json` is not signed attestation.
- Android host Java/AAR assets from `shinki/android-host` are a separate Manager composition input. They do not belong in the standalone native ZIP or the iOS/OHOS stage and need their own reviewed host receipt.

## Narrow acceptance

After one migrated producer creates a real `cargo.jsonl` and `closure.json`, run `python stage_core.py --help` for the explicit input flags, then stage that single target. Run `python -B verify_core_asset.py OUTPUT --plugin-id ID --target TRIPLE --mode standalone` (or `signed-input`). The checker reads every staged member and checks the manifest, receipt and actual digests. For a negative gate, copy the closure outside the checkout and change one required file digest or its target: staging must exit nonzero and leave no new output. For signed composition, additionally verify the CoreKit/Manager reviewed lock before consumption. No native installer or target acceptance is inferred from a legacy release ZIP.

## Publishing an independent core

Review the producer revision, applicable licenses and standalone targets before tagging. Use the owning repository's source at that exact commit and keep the original notices in every binary package. For forks, use the reviewed Git-tracked attribution; never reuse a release sequence or push an upstream tag to start this workflow.

Use the tag convention in the [organization charter](https://github.com/Project-Shinkirou/.github/blob/main/CHARTER.md): exact SemVer for a product core (`0.1.0-beta.1`) or `<upstream-version>-shinki-<release-sequence>` for a fork (`0.4.0-fix.1-shinki-9`). The embedded package and catalog identity still use their full provenance digest. The GitHub reusable workflow requires a commit on the owner's default branch. The Forgejo candidate path below verifies the pinned producer revision independently. CI validates all standalone ZIPs and checks that a Manager release is public before publishing only those ZIPs.

For local validation without publication, run `publish_core.py --help` for the tag, target list and exact staged artifact arguments. After publication, use the normal metadata review to add the verified owner-repo asset URLs and hashes to the Manager catalog.

### Unified libretro releases on Forgejo

Use the private Forgejo producer's manual platforms.yml workflow. Each run pins
a public GitHub producer commit on `shinki` (historical pins retain `shinki/release`), a CoreKit commit, and a
candidate tag. A dispatch builds all ten ZIPs without publishing. The jobs use
the existing Forgejo Linux, Android, OpenHarmony, Windows, macOS and iOS runners.
They need read-only source access. No GitHub release credentials are passed to
the build jobs. GitHub tag pushes do not run this build.

The producer Rust package calls its native or Emscripten recipe via build.rs.
forgejo-libretro.sh fetches the pinned checkout, resolves licenses and native
dependencies and stages one verified ZIP with core.json and receipt.json.
For iOS and OpenHarmony it verifies signed-input before archiving. A host still
needs assembly and signing. Web uses the Manager browser packer and stage_web.py.

Track the version and complete target list in .shinki/libretro.json. Reserve
the next unused sequence in .shinki/attribution.json. Select the same
<upstream-version>-shinki-<sequence> in the Forgejo workflow. Pin all sources
again after any change. Never move a published tag.

Download and independently verify the candidate directories from Forgejo.
Use publish_core.py with the exact GitHub source, tag, attribution, all ten
targets and one --artifact per directory. Run without --publish first.
After release approval, create the immutable tag at that same commit and use
the authenticated maintainer gh environment for --publish. Catalog, Web
profile and portal review remain separate. Never substitute a local build for
a missing runner artifact.

### Reviewed native fork bundles

A non-libretro fork publishing a native matrix with signed-host inputs tracks
`.shinki/native-release.json` containing exactly `plugin_id`, `tag` and `targets`.
The list includes all standalone and signed-host Rust triples for that release.
When the fork also ships a browser ZIP, list exactly one Web triple matching
the tracked `.shinki/web-target.json`. The same tag, attribution and receipt
checks apply to the whole matrix, including the signed-host inputs.
The tag must match the reviewed attribution sequence. The publisher compares
the complete set to verified v2 receipts at the tagged commit. Libretro keeps its
own plan. Set `archive-signed-input: true` for signed-host rows and download both
artifact modes in the publisher. With `platform-setup: true`, fork OHOS builds
receive the pinned SDK and supply engine-specific compiler flags in the producer.

### Unreleased native adapters

Set `candidate-only: true` for a read-only check before release attribution is
allocated. Omit `version`, `attribution`, `upload`, `verify-product-runtime`
and `archive-signed-input`. The same producer, locked Cargo build, dependency
closure and license checks run. No package, receipt or artifact is generated or
uploaded, including in private repositories. A candidate run cannot supply
release inputs. Use the normal tagged workflow with reviewed identity and
complete target verification for publication.


### Cross-compilation and load checks

Set the caller repository variable `SHINKI_BUILD_RUNNERS` to a JSON object such as
`{"aarch64-apple-darwin":"macos-15-intel","x86_64-apple-darwin":"macos-15-intel"}`
to route selected targets to available SDK hosts before dispatch. Unlisted targets
use the caller's runner. Routing does not install arbitrary foreign SDKs or retry
queued jobs. Keep the original target in the build, closure, artifact and publisher.
For Darwin, use the target-specific CMake toolchain provided by setup_native.py.
Do not run host tests against foreign binaries.

With platform setup, foreign targets skip native loading automatically. Set
`verify-dynamic-load: false` to opt out on a matching runner. Keep
`verify-product-runtime: true` for first-party manifest and provenance checks.
Producer-specific probes should honor `SHINKI_VERIFY_DYNAMIC_LOAD=false`.
The command-line verifier also accepts `--skip-dynamic-load`. Record actual
execution separately from static checks and cross-compilation.

## Browser implementation subsets

By default Web uses every implementation in `.shinki/runtime.json`. If a Web
build exposes fewer logical cores, track `.shinki/web-runtime.json` with the
same three source fields. Copy `display_name` and `android_context` exactly,
including any target-specific Android mapping. Keep a nonempty proper subset
of the native `implementations`, sorted by unique plugin ID, with each plugin
and family pair unchanged. Omit the extra file for identical rosters.

List those same rows in the browser descriptor's `implementations`. The
runner ZIP must contain that runtime with the declared Web target and
`android_context` set to `optional`. Native artifacts always use the original
roster. To compare a staged artifact against its exact checkout, append
`--source /path/to/producer` to `verify_core_asset.py`. The publisher always
compares the staged runtime with the source commit.

## Threaded Rust producers

A versioned standalone build for `wasm32-unknown-emscripten` uses
`threaded_web.py` through the same reusable workflow. Declare
`.shinki/web-target.json` with the target, descriptor path
`.shinki/web/web.json` and Cargo features. The browser descriptor must declare
`requiresSharedMemory: true`, `crate: "bindings"`, explicit user file grants
and the same implementations as the tracked runtime. An optional
`prepare: true` loads the producer's `web_environment()` from
`.shinki/core-ci.py` for reviewed build inputs.

Build Rust std with atomics for the pinned nightly and link the reported
staticlib with the Emscripten pthread bridge. The driver retains Cargo messages,
generates notices for the target, runs Manager's packager and stages through
the same receipt and ZIP verifier used by the publisher. Add Web to the
release target inventory together with the tracked plan. Keep a single
representative PR job. Games and user saves must stay outside the package.

### Recovering an interrupted upload or staging failure

For a failed tag run with valid standalone receipts, the default branch can
call the same publisher from a maintainer dispatch with `recover-run` set to
the original numeric run ID. This mode accepts a failed same-repository tag
push only, with a lightweight tag still pointing at its original SHA. Check
out that SHA with `source-commit` when building missing targets. Supply the
complete original target set to the publisher. Duplicate targets, foreign
identities and changes to the public tag or previously published assets
remain errors. The archive step reads the same attribution file as staging.
