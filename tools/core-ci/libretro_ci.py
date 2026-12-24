"""Shared .shinki/core-ci.py implementation for native libretro Cargo producers."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    parser.add_argument("--mode", choices=("standalone", "signed-input"), required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    file = Path(".shinki/libretro.json")
    if not file.exists():
        file = Path(".shinki/libretro-apple.json")
    plan = json.loads(file.read_bytes())
    if args.target not in plan["targets"] or (args.mode == "signed-input") != args.target.endswith(("-ios", "-ohos")):
        parser.error("target or staging mode differs from the producer plan")
    kit = Path(__file__).resolve().parents[2]
    if args.target == "wasm32-unknown-emscripten":
        from stage_core import canonical_version, git
        source = Path.cwd().resolve()
        plugin = plan["plugin_id"]
        version, _, _ = canonical_version(source, "https://github.com/Project-Shinkirou/"+plugin,
                                          git(source, "rev-parse", "HEAD"), plugin, None,
                                          source/".shinki/attribution.json")
        os.environ["SHINKI_CORE_VERSION"] = version
    os.environ["SHINKI_COREKIT_ROOT"] = str(kit)
    os.environ["SHINKI_PYTHON"] = sys.executable
    args.out.mkdir(parents=True, exist_ok=True)
    installed = subprocess.check_output(["rustup", "target", "list", "--installed"], text=True)
    if args.target not in installed.splitlines():
        subprocess.run(["rustup", "target", "add", args.target], check=True)
    # Keep the engine checkout free of Cargo intermediates during staging.
    os.environ["CARGO_TARGET_DIR"] = str(args.out.resolve() / "cargo")
    with (args.out/"cargo.jsonl").open("wb") as log:
        subprocess.run(["cargo", "build", "--locked", "--release", "--lib", "--target",
                        args.target, "--message-format=json"], stdout=log, check=True)

    if args.target == "wasm32-unknown-emscripten":
        import runpy
        source = Path.cwd()
        web = runpy.run_path(str(kit.parent/"manager/Platforms/Web/web.py"))
        descriptor = source / "shinki/web.json"
        spec = json.loads(descriptor.read_bytes())
        out = descriptor.parent / spec["prebuilt"]
        with (out / "core.js").open("rb") as js:
            subprocess.run(["node", "--input-type=module", "--check"], stdin=js, check=True)
        web["package_core"](source, descriptor, out, args.out, "http://localhost/")
