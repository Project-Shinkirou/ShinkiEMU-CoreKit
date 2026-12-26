"""Build a locked pthread staticlib, package with Manager, then verify with CoreKit."""
import argparse
import json
import os
from pathlib import Path
import runpy
import shutil
import subprocess
import tempfile

from stage_core import checked_source, product_version, require, tracked_bytes
from stage_web import stage

BROWSER = Path(__file__).resolve().parents[2] / "Source/SDK/shinki-emu-browser"
TARGET = "wasm32-unknown-emscripten"


def build(root, plan, work, version, commit):
    env = dict(os.environ, CARGO_TARGET_DIR=str(work / "cargo"),
               CARGO_PROFILE_DEV_DEBUG="0", SHINKI_EMU_PRODUCT_VERSION=version,
               SHINKI_EMU_PRODUCT_SOURCE_COMMIT=commit)
    for var, tool in (("CC", "emcc"), ("CXX", "em++"), ("AR", "emar")):
        env[var + "_wasm32_unknown_emscripten"] = shutil.which(tool) or tool
    env["CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER"] = env["CC_wasm32_unknown_emscripten"]
    env["CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS"] = (
        "-Ctarget-feature=+atomics,+bulk-memory,+mutable-globals -Cpanic=abort -Cdebuginfo=0")
    for var in ("CFLAGS", "CXXFLAGS"):
        env[var + "_wasm32_unknown_emscripten"] = "-pthread -fwasm-exceptions"
    if plan.get("prepare"):
        hook = runpy.run_path(str(root / ".shinki/core-ci.py"))
        env.update(hook["web_environment"]())
    cmd = ["cargo", "rustc", "--locked", "-Zbuild-std=std,panic_abort", "--target", TARGET,
           "--lib", "--crate-type", "staticlib", "--message-format=json-render-diagnostics"]
    if plan.get("features"):
        cmd.extend(["--features", ",".join(plan["features"])])
    messages = work / "cargo.jsonl"
    with messages.open("wb") as log:
        subprocess.run(cmd, cwd=root, env=env, stdout=log, check=True)
    libraries = []
    for row in map(json.loads, messages.read_bytes().splitlines()):
        if row["reason"] == "compiler-artifact" and "staticlib" in row["target"]["crate_types"]:
            libraries.extend(Path(name) for name in row["filenames"] if name.endswith(".a"))
    require(len(libraries) == 1, "expected one producer staticlib")
    return libraries[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("source", "manager", "work", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    for name in ("repo", "commit", "plugin", "version"):
        parser.add_argument("--" + name, required=True)
    args = parser.parse_args()
    source = args.source.resolve()
    checked_source(source, args.repo, args.commit)
    version = product_version(args.version)
    plan = json.loads(tracked_bytes(source, source / ".shinki/web-target.json", args.commit))
    require(plan["target"] == TARGET and plan["descriptor"] == ".shinki/web/web.json",
            "invalid Emscripten plan")
    descriptor = source / plan["descriptor"]
    spec = json.loads(tracked_bytes(source, descriptor, args.commit))
    require(spec["plugin_id"] == args.plugin and spec["requiresSharedMemory"] is True and
            spec["crate"] == "bindings", "invalid threaded Web descriptor")
    work = args.work.resolve()
    work.mkdir(parents=True, exist_ok=True)
    library = build(source, plan, work, version, args.commit)
    with tempfile.TemporaryDirectory(dir=work) as tmp:
        pkg = Path(tmp)
        runpy.run_path(str(BROWSER / "link_threaded.py"))["link"](library, pkg)
        with (pkg / "bindings.js").open("a", encoding="utf8", newline="\n") as glue:
            glue.write("export const userFiles = " + json.dumps(spec["userFiles"]) + ";\n")
        (pkg / "shinki_emu_core.wasm").rename(pkg / "bindings_bg.wasm")
        subprocess.run(["node", "-e", """
            const fs = require('node:fs')
            const mod = new WebAssembly.Module(fs.readFileSync(process.argv[1]))
            const exportsByName = new Set(WebAssembly.Module.exports(mod).map(x=>x.name))
            for (const name of ['shinki_emu_query','malloc','free','start','step','finish'])
              if (!exportsByName.has(name)) throw Error('missing browser export '+name)
        """, str(pkg / "bindings_bg.wasm")], check=True)
        package = runpy.run_path(str(args.manager / "Platforms/Web/web.py"))["package_core"]
        package(source, descriptor, pkg, pkg, args.repo)
        bundle, = (pkg / "v2").glob("*.zip")
        tools = Path(__file__).resolve().parent / "core-closure"
        config = source / ".shinki/about.toml"
        notices = pkg / "rust-licenses.html"
        command = ["cargo-about", "generate", "--locked", "--fail", "--config",
                   str(config if config.is_file() else tools / "about.toml"),
                   "--target", TARGET, "--output-file", str(notices)]
        if plan.get("features"):
            command.extend(["--features", ",".join(plan["features"])])
        subprocess.run([*command, str(tools / "about.hbs")], cwd=source, check=True)
        stage(source, args.repo, args.commit, args.plugin, TARGET, bundle, args.output, version,
              notices=notices)


if __name__ == "__main__":
    main()
