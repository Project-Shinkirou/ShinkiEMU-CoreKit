#!/usr/bin/env python3
"""Create a public release ZIP from a verified first-party signed input."""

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
    require(manifest["schema"] == SCHEMA_V2 and "identity" not in manifest,
            "expected a first-party v2 signed input")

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
    parser.add_argument("--target", required=True, choices=SIGNED_RELEASE_PLATFORMS)
    try:
        archive(parser.parse_args())
    except (OSError, ValueError, KeyError, TypeError, zipfile.LargeZipFile) as error:
        parser.exit(1, f"archive_signed_input: {error}\n")


if __name__ == "__main__":
    main()
