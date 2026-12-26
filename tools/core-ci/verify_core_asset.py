#!/usr/bin/env python3
"""Verify a staged core artifact's complete manifest and byte digests."""

import argparse
import hashlib
from pathlib import Path
import stat
import sys
import zipfile

from core_runtime import SCHEMA_V2, validate_runtime
from stage_core import WEB_TARGETS, ABI, COMMIT, DIGEST, MAX_ARCHIVE, MAX_ENTRIES, MAX_EXTRACTED, MAX_MANIFEST
from stage_core import PRODUCT_COMMIT, SCHEMA, decode_json, digest, exact, fields, json_doc, plain, portable
from stage_core import fork_owner, fork_version, product_owner, product_version, repo_parts, require
from stage_core import SIGNED, STANDALONE, check_web_implementations, checked_source, tracked_runtime


def manifest_records(data, plugin_id, origin, version=None):
    require(len(data) <= MAX_MANIFEST, "core manifest exceeds package bounds")
    manifest = decode_json(data)
    require(manifest["schema"] in (SCHEMA, SCHEMA_V2) and manifest["abi"] == ABI and manifest["plugin_id"] == plugin_id and
            (version is None or manifest["version"] == version), "manifest does not match the build identity")
    if manifest["schema"] == SCHEMA_V2:
        validate_runtime(manifest["runtime"], origin["target"], STANDALONE.keys() | SIGNED.keys() | WEB_TARGETS.keys())
    else:
        require("runtime" not in manifest, "v1 manifest contains a runtime descriptor")
    library = portable(manifest["library"])
    require("/" not in library, "manifest native library is not a basename")
    records = {}
    seen = {"core.json", "origin.json"}
    for record in manifest["files"]:
        fields(record, "path sha256", "file record")
        name = portable(record["path"])
        require(name.lower() not in seen, f"duplicate file record: {name}")
        seen.add(name.lower())
        records[name] = exact(DIGEST, record["sha256"], "file SHA-256")
    require(library in records and any(name.startswith("licenses/") for name in records),
            "manifest must include the exact native library and license evidence")
    commit = exact(COMMIT, origin["commit"], "origin commit")
    repo = origin["repo"]
    require(repo_parts(repo)[0] == "Project-Shinkirou", "origin repo is outside Project-Shinkirou")
    if "identity" not in manifest:
        product_owner(repo, plugin_id)
        product_version(manifest["version"])
        require(records.get(PRODUCT_COMMIT) == hashlib.sha256(commit.encode("ascii")).hexdigest(),
                "product manifest does not bind the checkout commit")
    else:
        fork_owner(repo, plugin_id)
        identity = fields(manifest["identity"], "upstream adapter release_sequence", "fork identity")
        adapter = fields(identity["adapter"], "repo branch commit", "adapter identity")
        expected_version, expected_identity = fork_version(repo, commit, {
            "adapter_branch": adapter["branch"], "release_sequence": identity["release_sequence"],
            "upstream_identity": identity["upstream"],
        })
        require(identity == expected_identity and manifest["version"] == expected_version and
                PRODUCT_COMMIT not in records, "fork manifest does not match the checkout identity")
    return records


def verify_standalone(root, plugin_id, target):
    receipt = json_doc(root / "receipt.json")
    require(receipt["target"] == target and receipt["plugin_id"] == plugin_id, "receipt target or plugin mismatch")
    record = fields(receipt["archive"], "name size sha256", "archive record")
    filename = portable(record["name"])
    require("/" not in filename and filename.endswith(".zip"), "invalid standalone archive filename")
    archive = plain(root / filename, file=True)
    require(0 < archive.stat().st_size == record["size"] <= MAX_ARCHIVE and digest(archive) == record["sha256"],
            "standalone archive does not match the receipt")
    require({path.name for path in root.iterdir()} == {filename, "core.json", "receipt.json"},
            "unexpected standalone artifact output")
    data = plain(root / "core.json", file=True).read_bytes()
    require(hashlib.sha256(data).hexdigest() == receipt["manifest_sha256"], "manifest does not match receipt")
    expected = manifest_records(data, plugin_id, receipt, receipt["version"])
    with zipfile.ZipFile(archive) as package:
        members = package.infolist()
        require(len(members) == len(expected) + 1 <= MAX_ENTRIES and
                sum(member.file_size for member in members) <= MAX_EXTRACTED,
                "standalone archive exceeds package bounds")
        require(set(package.namelist()) == expected.keys() | {"core.json"}, "ZIP contains unlisted or missing files")
        require(package.getinfo("core.json").file_size == len(data) and package.read("core.json") == data,
                "embedded and detached manifests differ")
        if target in WEB_TARGETS:
            require(all(info.compress_type == 0 for info in package.infolist()),
                    "Web ZIP must use stored entries for bounded browser decoding")
            manifest = decode_json(data)
            require(manifest["schema"] == SCHEMA_V2 and manifest["library"] == "shinki_emu_core.wasm"
                    and {"bindings.js", "adapter.js", "web.json"} <= expected.keys(),
                    "incomplete browser package")
            require(package.getinfo("web.json").file_size <= MAX_MANIFEST, "oversized Web descriptor")
            spec = decode_json(package.read("web.json"))
            require((spec["plugin_id"], spec["version"], spec["target"], spec["abi_layout"]) ==
                    (plugin_id, receipt["version"], target, "53484b4900040002"), "Web descriptor mismatch")
            check_web_implementations(spec, manifest["runtime"])
            with package.open(manifest["library"]) as wasm:
                require(wasm.read(8) == bytes.fromhex("0061736d01000000"), "invalid WebAssembly")
        for member in members:
            require(not member.is_dir() and not stat.S_ISLNK(member.external_attr >> 16),
                    f"ZIP member is not a regular file: {member.filename}")
            if member.filename != "core.json":
                with package.open(member) as file:
                    require(hashlib.file_digest(file, "sha256").hexdigest() == expected[member.filename],
                            f"ZIP file hash mismatch: {member.filename}")


def verify_signed_input(root, plugin_id, target):
    directory = root / portable(target) / portable(plugin_id)
    origin = fields(json_doc(directory / "origin.json"), "repo commit target manifest_sha256", "origin record")
    require(origin["target"] == target, "origin target mismatch")
    data = plain(directory / "core.json", file=True).read_bytes()
    require(hashlib.sha256(data).hexdigest() == origin["manifest_sha256"], "manifest does not match origin")
    expected = manifest_records(data, plugin_id, origin)
    actual = set()
    for item in root.rglob("*"):
        plain(item)
        if item.is_file():
            actual.add(item.relative_to(directory).as_posix())
    require(actual == expected.keys() | {"core.json", "origin.json"}, "signed input has unlisted or missing files")
    for name, sha256 in expected.items():
        require(digest(directory / name) == sha256, f"signed input file hash mismatch: {name}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--source", type=Path, help="Compare the runtime to the exact producer checkout")
    parser.add_argument("--plugin-id", required=True)
    parser.add_argument("--target", required=True)
    parser.add_argument("--mode", choices=("standalone", "signed-input"), required=True)
    args = parser.parse_args()
    try:
        root = plain(args.output.absolute())
        if args.mode == "standalone":
            verify_standalone(root, args.plugin_id, args.target)
        else:
            verify_signed_input(root, args.plugin_id, args.target)
        if args.source:
            source = args.source.resolve()
            standalone = args.mode == "standalone"
            directory = root if standalone else root / args.target / args.plugin_id
            origin = json_doc(directory / ("receipt.json" if standalone else "origin.json"))
            checked_source(source, origin["repo"], origin["commit"])
            runtime = tracked_runtime(source, origin["commit"], args.target)
            require(json_doc(directory / "core.json").get("runtime") == runtime,
                    "artifact runtime descriptor differs from the exact producer")
    except (OSError, ValueError, KeyError, TypeError, zipfile.BadZipFile) as error:
        print(f"verify_core_asset: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
