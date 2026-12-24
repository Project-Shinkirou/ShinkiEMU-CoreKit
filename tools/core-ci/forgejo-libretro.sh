#!/usr/bin/env bash
# Run in a clean Forgejo job containing the pinned CoreKit checkout.
set -euo pipefail
export GIT_TERMINAL_PROMPT=0 CARGO_BUILD_JOBS=2 CARGO_INCREMENTAL=0
export PYTHONUTF8=1 PYTHONDONTWRITEBYTECODE=1
export PATH="$HOME/.cargo/bin:$PATH"
unset TARGET
job=$(pwd -P)
kit=corekit/tools/core-ci
repo="https://github.com/Project-Shinkirou/$CORE_PLUGIN"
[[ "$CORE_PLUGIN" =~ ^[a-zA-Z0-9._-]+$ ]]
[[ "$CORE_COMMIT" =~ ^[a-f0-9]{40}$ ]]
[[ "$(git -C corekit rev-parse HEAD)" == "$COREKIT_REV" ]]
fetch_pin() {
  git init -q "$1"
  git -C "$1" remote add origin "$2"
  git -C "$1" fetch --quiet --no-tags --depth=1 origin "$3"
  git -C "$1" checkout -q --detach FETCH_HEAD
  test "$(git -C "$1" rev-parse HEAD)" = "$3"
}
fetch_pin producer "$repo.git" "$CORE_COMMIT"
python3 -B "$kit/libretro_plan.py" --source producer --commit "$CORE_COMMIT" \
  --plugin "$CORE_PLUGIN" --tag "$SHINKI_RELEASE_TAG" --target "$CORE_TARGET"
if [[ "$CORE_PLUGIN" == ppsspp ]]; then
  git -C producer submodule update --init --jobs 2 -- libretro/libretro-common ext/armips \
    ext/glslang ext/SPIRV-Cross ext/rapidjson ext/miniupnp ext/zstd ext/cpu_features \
    ext/rcheevos ext/libchdr ext/libadrenotools ext/OpenXR-SDK ext/lua ext/freetype ext/nanosvg ext/aemu_postoffice
fi
if [[ "$CORE_TARGET" == x86_64-unknown-linux-gnu ]]; then
  bash -n "$kit/setup-libretro.sh"
  python3 -B -m unittest discover -s "$kit" -p 'test_libretro_plan.py'
fi
source "$kit/setup-libretro.sh"
mode=standalone
case "$CORE_TARGET" in *-ios|*-ohos) mode=signed-input ;; esac
producer="shinki-$(printf '%s' "$CORE_PLUGIN" | tr '[:upper:]' '[:lower:]')-producer"
(
  cd producer
  python3 -B .shinki/core-ci.py --target "$CORE_TARGET" --mode "$mode" --out ../build-input
)
if [[ "$CORE_TARGET" == wasm32-unknown-emscripten ]]; then
  python3 -B "$kit/stage_web.py" --source producer --repo "$repo" --commit "$CORE_COMMIT" \
    --plugin "$CORE_PLUGIN" --target "$CORE_TARGET" --attribution .shinki/attribution.json \
    --bundle "build-input/v2/$CORE_PLUGIN-web.zip" --output core-artifact
else
  if ! cargo-about --version 2>/dev/null | grep -F 0.9.3 >/dev/null; then
    cargo install cargo-about --locked --version 0.9.3 --features cli --bin cargo-about --root "$job/tools"
    export PATH="$job/tools/bin:$PATH"
  fi
  common=(--source producer --producer "$producer" --plugin-id "$CORE_PLUGIN"
          --target "$CORE_TARGET" --cargo-messages build-input/cargo.jsonl)
  cargo run --locked --manifest-path corekit/Cargo.toml -p shinki-emu-core-closure \
    --target host-tuple --target-dir closure-tools -- "${common[@]}" --corekit corekit \
    --mode "$mode" --output build-input/closure.json
  output=core-artifact
  if [[ "$mode" == signed-input ]]; then output=assembly-input; fi
  python3 -B "$kit/stage_core.py" "${common[@]}" --mode "$mode" --repo "$repo" \
    --commit "$CORE_COMMIT" --attribution producer/.shinki/attribution.json \
    --closure build-input/closure.json --output "$output"
  if [[ "$mode" == signed-input ]]; then
    python3 -B "$kit/archive_signed_input.py" "${common[@]}" --stage "$output" \
      --library-package "$producer" --closure build-input/closure.json --output core-artifact
  fi
fi
python3 -B "$kit/verify_core_asset.py" core-artifact --plugin-id "$CORE_PLUGIN" \
  --target "$CORE_TARGET" --mode standalone
cat core-artifact/receipt.json
