#!/usr/bin/env python3
"""Build and stage one first-party OHOS signed composition input."""

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

from stage_core import (
    COMMIT, OHOS, checked_source, exact, git, json_doc, ohos_spec, plain,
    product_spec, product_version, require,
)


MINIMUM_TOOLKIT = "58d00070ebe02030de1cde9e3d91abd696201067"


def build_plan(spec, ohos, target, version, source, commit, sdk, out, closure_tool,
               corekit_rev, release_zip=False):
    corekit = (source.parent / "CoreKit").resolve()
    tools = Path(__file__).resolve().parent
    llvm = target.replace("-unknown-", "-")
    key = target.replace("-", "_")
    bin_dir = sdk / "llvm/bin"
    sysroot = (sdk / "sysroot").as_posix()
    exe = ".exe" if os.name == "nt" else ""
    rsp = out / "clang-target.rsp"
    flags = f"@{rsp.as_posix()}"
    if any(c.isspace() for c in flags):
        raise ValueError("--out must have no whitespace (cc splits CFLAGS and CXXFLAGS on whitespace)")
    response = f'--target={llvm}\n"--sysroot={sysroot}"\n'
    clang = str(bin_dir / f"clang{exe}")
    env = {
        "OHOS_SDK_NATIVE": str(sdk),
        f"CARGO_TARGET_{key.upper()}_LINKER": clang,
        f"CC_{key}": clang,
        f"CXX_{key}": str(bin_dir / f"clang++{exe}"),
        f"AR_{key}": str(bin_dir / f"llvm-ar{exe}"),
        f"CFLAGS_{key}": flags,
        f"CXXFLAGS_{key}": flags,
        f"CXXSTDLIB_{key}": "c++_shared",
        f"CMAKE_GENERATOR_{key}": "Ninja",
        f"BINDGEN_EXTRA_CLANG_ARGS_{key}": f'--target={llvm} --sysroot="{sysroot}"',
        "CARGO_ENCODED_RUSTFLAGS": "\x1f".join((
            "-C", f"link-arg={flags}", "-C", "link-arg=-Wl,--no-undefined,-z,max-page-size=4096",
        )),
        "CARGO_TARGET_DIR": str(Path(os.environ.get("CARGO_TARGET_DIR") or out / "target").resolve()),
        "SHINKI_EMU_PRODUCT_VERSION": version,
        "SHINKI_EMU_PRODUCT_SOURCE_COMMIT": commit,
    }
    producer = ohos["producer"]
    package = ohos["library_package"]
    soname = ohos["targets"][target]["soname"]
    plugin = spec["plugin_id"]
    repo = spec["repo"]
    artifact = out / "artifact"
    cargo_messages = out / "cargo.jsonl"
    closure = out / "closure.json"
    composition = ["--plugin-id", plugin, "--target", target, "--mode", "signed-input"]
    common = ["--source", str(source), "--producer", producer, "--library-package", package,
              "--cargo-messages", str(cargo_messages), *composition]
    plan = {
        "cwd": str(source),
        "corekit": str(corekit),
        "corekit_rev": corekit_rev,
        "path_prepend": str(sdk / "build-tools/cmake/bin"),
        "env": env,
        "response": {"path": str(rsp), "contents": response},
        "commands": {
            "cargo": ["cargo", "rustc", "--locked", "--release", "--lib", "-p", package,
                      "--target", target, "--message-format=json", "--", "-C",
                      f"link-arg=-Wl,-soname,{soname}"],
            "closure": [str(closure_tool), *common, "--corekit", str(corekit), "--output", str(closure)],
            "stage": [sys.executable, "-B", str(tools / "stage_core.py"), *common,
                      "--repo", repo, "--commit", commit, "--version", version,
                      "--closure", str(closure), "--output", str(artifact)],
            "verify": [sys.executable, "-B", str(tools / "verify_core_asset.py"), str(artifact), *composition],
        },
        "repo": repo,
        "staged_input": str(artifact / target / plugin),
    }
    if release_zip:
        hook = source / ".shinki/release-source.py"
        if hook.exists():
            plan["commands"]["release_source"] = [
                sys.executable, "-B", str(plain(hook, file=True)),
                "--target", target, "--corekit", str(corekit),
                "--cargo-messages", str(cargo_messages), "--closure", str(closure),
            ]
        plan["commands"]["archive"] = [
            sys.executable, "-B", str(tools / "archive_signed_input.py"),
            "--source", str(source), "--producer", producer, "--library-package", package,
            "--plugin-id", plugin, "--target", target, "--stage", str(artifact),
            "--cargo-messages", str(cargo_messages), "--closure", str(closure),
            "--output", str(out / "release-zip"),
        ]
        plan["llvm_nm"] = str(bin_dir / f"llvm-nm{exe}")
    return plan


def build(out, plan, workflow_target):
    source = Path(plan["cwd"])
    corekit = Path(plan["corekit"])
    revision = plan["corekit_rev"]
    if git(corekit, "rev-parse", "HEAD") != revision:
        raise ValueError(f"{corekit} must be checked out at {revision}")
    if git(corekit, "status", "--porcelain", "--untracked-files=no", "--ignore-submodules=none"):
        raise ValueError(f"{corekit} has tracked changes")
    if workflow_target is not None:
        subprocess.run(["rustup", "target", "add", workflow_target], check=True)

    env = {**os.environ, **plan["env"]}
    env["PATH"] = os.pathsep.join((plan["path_prepend"], env.get("PATH", os.defpath)))
    commands = plan["commands"]
    out.mkdir(parents=True)
    response = plan["response"]
    Path(response["path"]).write_text(response["contents"], encoding="utf-8", newline="\n")
    with (out / "cargo.jsonl").open("wb") as messages, (out / "compile.log").open("wb") as log:
        subprocess.run(commands["cargo"], cwd=source, env=env, stdout=messages, stderr=log, check=True)
    with (out / "closure.log").open("wb") as log:
        subprocess.run(commands["closure"], cwd=source, env=env, stdout=log, stderr=subprocess.STDOUT, check=True)
    if "release_source" in commands:
        subprocess.run(commands["release_source"], cwd=source, env=env, check=True)
    for step in ("stage", "verify"):
        subprocess.run(commands[step], cwd=source, env=env, check=True)
    if "archive" in commands:
        payload = Path(plan["staged_input"])
        library = payload / json_doc(payload / "core.json")["library"]
        exports = subprocess.check_output(
            [plan["llvm_nm"], "--dynamic", "--defined-only", str(library)], text=True, env=env,
        )
        require(any(line.split()[-2:] == ["T", "shinki_emu_query"] for line in exports.splitlines()),
                "missing OpenHarmony shinki_emu_query export")
        subprocess.run(commands["archive"], cwd=source, env=env, check=True)
    print(plan["staged_input"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--kind", required=True, help="expected kind from the producer's plugin ID")
    row = parser.add_mutually_exclusive_group(required=True)
    row.add_argument("--target", choices=sorted(OHOS), help="OpenHarmony target declared by the producer")
    row.add_argument("--workflow", action="store_true", help="select and install the producer's CI target")
    parser.add_argument("--source", type=Path, default=Path.cwd(), help="owning Git checkout (default: current directory)")
    parser.add_argument("--version", required=True, help="exact core product SemVer")
    parser.add_argument("--out", type=Path, required=True, help="new private build and staging directory")
    parser.add_argument("--closure-tool", type=Path, required=True, help="host resolver built from the pinned CoreKit")
    parser.add_argument("--corekit-rev", default=MINIMUM_TOOLKIT, help="exact sibling CoreKit SHA used to build the host resolver")
    parser.add_argument("--release-zip", action="store_true", help="also archive the verified input for public release")
    parser.add_argument("--dry-run", action="store_true", help="print the command plan without writing or probing the SDK")
    args = parser.parse_args()
    sdk = os.environ.get("OHOS_SDK_NATIVE")
    if not sdk:
        parser.error("set OHOS_SDK_NATIVE to the DevEco native SDK path")
    source, out = args.source.resolve(), args.out.resolve()
    try:
        commit = git(source, "rev-parse", "HEAD")
        spec = product_spec(source, commit)
        repo = spec["repo"]
        checked_source(source, repo, commit)
        require(spec["plugin_id"] == f"shinki.emu.{args.kind}", "--kind does not match the tracked producer")
        ohos = ohos_spec(spec)
        target = args.target
        if args.workflow:
            require(repo == f"https://github.com/{os.environ.get('GITHUB_REPOSITORY', '')}",
                    "tracked producer does not match the workflow repository")
            target = next((name for name, row in ohos["targets"].items() if row["workflow"]), None)
        require(target in ohos["targets"], "requested OpenHarmony row is not declared by the producer")
        version = product_version(args.version)
        plan = build_plan(spec, ohos, target, version, source, commit, Path(sdk).resolve(),
                          out, args.closure_tool.resolve(),
                          exact(COMMIT, args.corekit_rev, "CoreKit commit"), args.release_zip)
        if args.dry_run:
            print(json.dumps(plan, indent=2))
        else:
            build(out, plan, target if args.workflow else None)
    except subprocess.CalledProcessError as error:
        print(f"{parser.prog}: {error}; build logs (if created): {out}", file=sys.stderr)
        return 1
    except (OSError, ValueError) as error:
        print(f"{parser.prog}: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
