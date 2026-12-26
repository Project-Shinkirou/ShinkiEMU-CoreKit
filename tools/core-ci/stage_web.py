"""Stage browser runner output through the common standalone receipt writer."""
import argparse
import tempfile
import zipfile
from pathlib import Path

from stage_core import (ABI, MAX_ARCHIVE, MAX_MANIFEST, SCHEMA_V2, WEB_TARGETS,
                        canonical_version, check_web_implementations, checked_source, decode_json, digest,
                        json_bytes, plain, portable, require, tracked_bytes,
                        tracked_runtime, write_release_zip)
from verify_core_asset import verify_standalone


def stage(source, repo, commit, plugin, target, bundle, output, version=None, attribution=None, *, notices=None):
    source, bundle, output = (path.absolute() for path in (source, bundle, output))
    if attribution:
        attribution = source / attribution
    checked_source(source, repo, commit)
    plan = decode_json(tracked_bytes(source, source / ".shinki/web-target.json", commit))
    require(target in WEB_TARGETS and plan["target"] == target, "undeclared browser target")
    # The tracked producer descriptor lives outside the package. Only its basename
    # is shipped, under the fixed web.json entry.
    if plan["descriptor"] == ".shinki/web/web.json":
        descriptor = source / ".shinki/web/web.json"
    else:
        descriptor = source / portable(plan["descriptor"])
    spec = decode_json(tracked_bytes(source, descriptor, commit))
    require(spec["target"] == target and spec["plugin_id"] == plugin and
            spec["abi_layout"] == "53484b4900040002", "wrong Web identity")
    version, identity, _ = canonical_version(source, repo, commit, plugin, version, attribution)
    runtime = tracked_runtime(source, commit, target)
    require(runtime, "missing tracked Web runtime")
    subset = (source / ".shinki/web-runtime.json").exists()
    require("implementations" in spec or ("family_id" in spec and not subset),
            "Web subsets must list their implementations")
    check_web_implementations(spec, runtime)
    if identity and (source / ".shinki/native-release.json").exists():
        from native_release_plan import checked_targets
        checked_targets(source, commit, plugin, identity["release_sequence"], upstream=identity["upstream"])
    require(plain(bundle, file=True).stat().st_size <= MAX_ARCHIVE, "oversized bundle")
    output.mkdir(parents=True, exist_ok=False)
    with tempfile.TemporaryDirectory() as temp, zipfile.ZipFile(bundle) as z:
        root = Path(temp)
        require(z.getinfo("core.json").file_size <= MAX_MANIFEST, "oversized manifest")
        manifest = decode_json(z.read("core.json"))
        require(manifest["schema"] == SCHEMA_V2 and manifest["abi"] == ABI and
                manifest["runtime"]["target"] == target and manifest["plugin_id"] == plugin and
                manifest["version"] == spec["version"] and "identity" not in manifest,
                "wrong runner output")
        if subset:
            require(manifest["runtime"] == runtime, "runner runtime differs from tracked Web subset")
        require(len(z.infolist()) <= 8192 and sum(i.file_size for i in z.infolist()) <= MAX_ARCHIVE,
                "runner archive exceeds bounds")
        for item in manifest["files"]:
            path = root / portable(item["path"])
            path.parent.mkdir(parents=True, exist_ok=True)
            require(z.getinfo(item["path"]).file_size <= MAX_ARCHIVE, "oversized file")
            with path.open("xb") as dest:
                dest.write(z.read(item["path"]))
            require(item["sha256"] == digest(path), "runner file hash mismatch")
        require((root / "source-commit.txt").read_bytes() == commit.encode() and
                decode_json((root / "web.json").read_bytes()) == spec and
                (root / "adapter.js").read_bytes() == tracked_bytes(source, descriptor.with_name("adapter.js"), commit),
                "runner output does not match tagged producer")
        if notices is not None:
            destination = root / "licenses/rust-licenses.html"
            destination.parent.mkdir(exist_ok=True)
            with destination.open("xb") as file:
                file.write(plain(notices, file=True).read_bytes())
            require(destination.stat().st_size > 0, "empty Rust notices")
            manifest["files"].append({"path": "licenses/rust-licenses.html"})
        if identity:
            manifest["identity"] = identity
            manifest["files"] = [f for f in manifest["files"] if f["path"] != "source-commit.txt"]
        manifest.update(version=version, runtime=runtime)
        (root / "web.json").write_bytes(json_bytes(dict(spec, version=version)))
        for item in manifest["files"]:
            item["sha256"] = digest(root / item["path"])
        raw = json_bytes(manifest)
        (root / "core.json").write_bytes(raw)
        origin = dict(repo=repo, commit=commit, target=target, manifest_sha256=digest(root / "core.json"))
        write_release_zip(root, output, manifest, raw, origin, bundle, root / "web.json")
        verify_standalone(output, plugin, target)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for key in ("source", "bundle", "output"):
        parser.add_argument("--" + key, type=Path, required=True)
    for key in ("repo", "commit", "plugin", "target"):
        parser.add_argument("--" + key, required=True)
    parser.add_argument("--version")
    parser.add_argument("--attribution", type=Path)
    stage(**vars(parser.parse_args()))
