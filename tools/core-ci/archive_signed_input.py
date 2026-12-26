#!/usr/bin/env python3
"""Create a public release ZIP from a verified signed input."""

import argparse
import os
from pathlib import Path
import tempfile
from types import SimpleNamespace
import zipfile

from stage_core import (
    SCHEMA_V2, SIGNED, SIGNED_RELEASE_PLATFORMS, cargo_outputs, digest,
    json_doc, plain, require, write_release_zip,
)
from verify_core_asset import verify_signed_input, verify_standalone


def attribution_path(source, path):
    relative = Path(path or ".shinki/attribution.json")
    require(not relative.is_absolute() and not relative.drive and ".." not in relative.parts
            and relative.suffix == ".json", "invalid fork attribution path")
    return source / relative


def archive(args):
    stage = Path(os.path.abspath(args.stage))
    closure_path = Path(os.path.abspath(args.closure))
    output = Path(os.path.abspath(args.output))
    plain(output.parent)
    require(not output.exists(), f"output must be new: {output}")

    target, plugin = args.target, args.plugin_id
    verify_signed_input(stage, plugin, target)
    directory = stage / target / plugin
    manifest_path = directory / "core.json"
    manifest = json_doc(manifest_path)
    origin = json_doc(directory / "origin.json")
    require(manifest["schema"] == SCHEMA_V2, "expected a v2 signed input")
    if "identity" in manifest:
        from stage_core import canonical_version, checked_source, tracked_runtime
        source = args.source.resolve()
        repo, commit = origin["repo"], origin["commit"]
        checked_source(source, repo, commit)
        version, identity, _ = canonical_version(
            source, repo, commit, plugin, None, attribution_path(source, getattr(args, "attribution", None)))
        allowed = {"aarch64-apple-ios"}
        if (source / ".shinki/libretro.json").exists():
            from libretro_plan import read_plan
            allowed = set(read_plan(source, commit)["targets"]) & SIGNED_RELEASE_PLATFORMS.keys()
        elif (source / ".shinki/native-release.json").exists():
            from native_release_plan import checked_targets
            allowed = checked_targets(source, commit, plugin, identity["release_sequence"], upstream=identity["upstream"])
        require(target in allowed and manifest["identity"] == identity
                and manifest["version"] == version and manifest["runtime"] == tracked_runtime(source, commit, target),
                "unverified fork assembly input")

    build_args = SimpleNamespace(**vars(args), mode="signed-input")
    build_args.cargo_messages = Path(os.path.abspath(args.cargo_messages))
    report, _, library, _ = cargo_outputs(build_args, args.source.resolve(), SIGNED[target])
    closure = json_doc(closure_path)
    require(library.name == manifest["library"] and closure["target"] == target
            and digest(library) == closure["library"]["sha256"]
            and digest(directory / library.name) == closure["library"]["sha256"],
            "signed input does not match the Cargo library and closure")
    with tempfile.TemporaryDirectory(dir=output.parent, prefix=".signed-core-") as temp:
        staged = Path(temp) / "artifact"
        staged.mkdir()
        write_release_zip(directory, staged, manifest, manifest_path.read_bytes(),
                          origin, report, closure_path)
        verify_standalone(staged, plugin, target)
        staged.rename(output)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("stage", "source", "cargo-messages", "closure", "output"):
        parser.add_argument(f"--{name}", required=True, type=Path)
    for name in ("plugin-id", "producer", "library-package"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--attribution", help="The same tracked attribution used for staging")
    parser.add_argument("--target", required=True, choices=SIGNED_RELEASE_PLATFORMS)
    try:
        archive(parser.parse_args())
    except (OSError, ValueError, KeyError, TypeError, zipfile.LargeZipFile) as error:
        parser.exit(1, f"archive_signed_input: {error}\n")


if __name__ == "__main__":
    main()
