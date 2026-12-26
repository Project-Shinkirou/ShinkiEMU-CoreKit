#!/usr/bin/env python3
"""Verify standalone core CI artifacts and publish the existing owner tag."""

import argparse
import json
from pathlib import Path
import subprocess
from urllib.parse import quote
import zipfile

from core_runtime import SCHEMA_V2
from stage_core import WEB_TARGETS, tracked_bytes, decode_json, COMMIT, PLATFORMS, SIGNED_RELEASE_PLATFORMS, canonical_version, checked_source
from stage_core import exact, json_doc, plain, product_version, repo_parts, require
from stage_core import SCHEMA, tracked_runtime
from verify_core_asset import verify_standalone

ORG = "Project-Shinkirou"
MANAGER = f"{ORG}/ShinkiEMU"


def gh(*args, body=None):
    return subprocess.check_output(["gh", *args], input=None if body is None else json.dumps(body).encode())


def github(path, *, body=None, method="POST"):
    options = () if body is None else ("--method", method, "--input", "-")
    return json.loads(gh("api", path, *options, body=body))


def require_public_repo(repo):
    repository = github(f"repos/{repo}")
    require(repository["private"] is False and repository["visibility"] == "public"
            and repository["full_name"] == repo, f"{repo} must be the exact public source repository")


def public_release(repo, tag, commit):
    name = quote(tag, safe="")
    release = github(f"repos/{repo}/releases/tags/{name}")
    require(release["draft"] is False and release["published_at"], f"{repo}/{tag} is not public")
    require(tag_commit(f"repos/{repo}", tag) == commit, f"{repo}/{tag} uses a different commit")
    return release


def manager_tag():
    require_public_repo(MANAGER)
    releases = github(f"repos/{MANAGER}/releases?per_page=100")
    tags = [r for r in releases if not r["draft"] and r["published_at"]
            and is_manager_release(r)]
    require(tags, "publish Manager before publishing any standalone core")
    return max(tags, key=lambda r: r["published_at"])["tag_name"]

def is_manager_release(release):
    tag = release["tag_name"]
    if tag.startswith("manager-v"):
        version = tag.removeprefix("manager-v")
    elif any(asset["name"].startswith("ShinkiEMU-Manager-") for asset in release["assets"]):
        version = tag
    else:
        return False
    try:
        product_version(version)
    except ValueError:
        return False
    return True


def validate(args):
    owner, name = repo_parts(args.repo)
    require(owner == ORG, "release is outside Project-Shinkirou")
    commit = exact(COMMIT, args.commit, "core source commit")
    source = args.source.resolve()
    checked_source(source, args.repo, commit)
    attribution = source / args.attribution if args.attribution else None
    tag = args.tag
    matrix = json.loads(args.targets)
    release_targets = WEB_TARGETS.keys() | PLATFORMS.keys() | SIGNED_RELEASE_PLATFORMS.keys()
    require(type(matrix) is list and matrix and len(matrix) == len(set(matrix)) and set(matrix) <= release_targets,
            "expected a nonempty standalone target list without duplicates")
    opt_in = source / ".shinki" / "web-target.json"
    configured = {decode_json(tracked_bytes(source, opt_in, commit))["target"]} if opt_in.exists() else set()
    require(configured <= WEB_TARGETS.keys() and set(matrix) & WEB_TARGETS.keys() == configured,
            "Web target differs from producer plan")
    identity, targets, uploads = None, set(), {}
    for directory in args.artifacts:
        root = plain(directory.absolute())
        receipt = json_doc(root / "receipt.json")
        plugin_id, version, target = receipt["plugin_id"], receipt["version"], receipt["target"]
        require((receipt["repo"], receipt["commit"], plugin_id) == (args.repo, commit, args.plugin_id),
                "artifact was not built by the tagged repository and commit")
        require(target in matrix and target not in targets, f"unexpected or duplicated standalone target {target}")
        targets.add(target)
        verify_standalone(root, plugin_id, target)
        manifest = json_doc(root / "core.json")
        expected_runtime = tracked_runtime(source, commit, target)
        expected_schema = SCHEMA if expected_runtime is None else SCHEMA_V2
        require(manifest["schema"] == expected_schema and manifest.get("runtime") == expected_runtime,
                "artifact runtime descriptor differs from the exact tagged producer")
        current = version, manifest.get("identity")
        identity = identity or current
        require(identity == current, "selected targets have different release identities")
        filename = receipt["archive"]["name"]
        require(filename not in uploads, f"duplicate archive {filename}")
        uploads[filename] = (root / filename, receipt["archive"])
    require(targets == set(matrix), f"missing target(s): {', '.join(sorted(set(matrix) - targets))}")
    version, fork = identity
    if fork and (source / ".shinki/libretro.json").exists():
        from libretro_plan import read_plan, selected
        plan = read_plan(source, commit)
        allocation = decode_json(tracked_bytes(source, attribution, commit))
        checked = selected(plan, args.plugin_id, allocation, tag)
        require(checked["release_sequence"] == fork["release_sequence"]
                and targets == set(plan["targets"]) and expected_schema == SCHEMA_V2,
                "all declared libretro targets must match this release tag")
    elif fork and (source / ".shinki/native-release.json").exists():
        from native_release_plan import checked_targets
        require(expected_schema == SCHEMA_V2 and
                targets == checked_targets(source, commit, args.plugin_id, fork["release_sequence"], tag, upstream=fork["upstream"]),
                "native release must contain every reviewed target")
    elif fork and targets & SIGNED_RELEASE_PLATFORMS.keys():
        plan = decode_json(tracked_bytes(source, source / ".shinki/libretro-apple.json", commit))
        require(plan["plugin_id"] == args.plugin_id and plan["tag"] == tag
                and targets <= set(plan["targets"])
                and targets <= {"aarch64-apple-ios", "aarch64-apple-darwin", "x86_64-apple-darwin"}
                and expected_schema == SCHEMA_V2, "unreviewed Apple fork release")
    product = fork is None
    expected_version, expected_fork, _ = canonical_version(
        source, args.repo, commit, args.plugin_id, version if product else None, attribution, release_tag=tag)
    require((version, fork) == (expected_version, expected_fork),
            "release identity does not match the tracked producer evidence")
    nightly = args.plugin_id == "crysirror-nightly"
    if configured and product:
        require(tag == version, "Web and native artifacts must share one version tag")
    if nightly:
        require(fork and fork["adapter"]["branch"] == "nightly"
                and tag == f"nightly-{fork['release_sequence']}-{commit[:12]}",
                "nightly tag must identify the exact generated revision")
    prerelease = nightly or (product and "-" in version.split("+", 1)[0])
    return f"{owner}/{name}", tag, commit, uploads, prerelease


def tag_commit(base, tag):
    name = quote(tag, safe="")
    obj = github(f"{base}/git/ref/tags/{name}")["object"]
    while obj["type"] == "tag":
        obj = github(f"{base}/git/tags/{obj['sha']}")["object"]
    require(obj["type"] == "commit", "release tag does not identify a commit")
    return obj["sha"]


def publish(plan):
    repo, tag, commit, uploads, prerelease = plan
    manager = manager_tag()
    base = f"repos/{repo}"
    require(tag_commit(base, tag) == commit, "release tag changed or does not identify the built commit")
    require_public_repo(repo)
    notes = (f"Producer: [`{commit}`](https://github.com/{repo}/tree/{commit}). "
             f"Manager: [{manager}](https://github.com/{MANAGER}/releases/tag/{quote(manager, safe='')}).")
    if all(name.endswith(("-macos-aarch64.zip", "-macos-x86_64.zip", "-ios-aarch64.zip")) for name in uploads):
        notes += ("\n\nApple builds only. Compilation and package checks passed. Game execution and audio "
                  "were not tested. iOS ZIPs require assembly and signing. Other platforms remain on their earlier tags.")
    if any(n.endswith("-ohos-x86_64.zip") for n in uploads):
        notes += ("\n\nDesktop, Android and Web packages are standalone. iOS and OpenHarmony "
                  "require assembly and signing. OpenHarmony x86_64 is for QA. "
                  "Build and packaging checks do not establish game or device compatibility.")
    pages = json.loads(gh("api", "--paginate", "--slurp", f"{base}/releases?per_page=100"))
    existing = [row for page in pages for row in page if row["tag_name"] == tag]
    require(len(existing) <= 1 and all(r["draft"] and r["target_commitish"] == commit for r in existing),
            "refusing to alter an existing public release or a different draft")
    release = existing[0] if existing else github(f"{base}/releases", body={
        "tag_name": tag, "target_commitish": commit, "name": tag,
        "body": notes, "draft": True, "prerelease": prerelease,
    })
    endpoint = f"{base}/releases/{release['id']}"
    expected = {name: (record["size"], f"sha256:{record['sha256']}") for name, (_, record) in uploads.items()}

    def assets():
        return {r["name"]: (r["size"], r.get("digest")) for r in github(f"{endpoint}/assets?per_page=100")}

    current = assets()
    require(current.keys() <= expected.keys(), "draft contains an unexpected (non-binary) attachment")
    for name, (path, _) in uploads.items():
        if current.get(name) != expected[name]:
            gh("release", "upload", tag, str(path), "--repo", repo, "--clobber")
    require(assets() == expected, "GitHub assets do not match the verified binary set")
    require(tag_commit(base, tag) == commit, "release tag moved during upload")
    marked = github(endpoint, body={"draft": False, "body": notes, "prerelease": prerelease}, method="PATCH")
    require(marked["draft"] is False and marked["published_at"], "GitHub did not confirm publication")
    published = public_release(repo, tag, commit)
    actual = {asset["name"]: (asset["size"], asset["digest"]) for asset in published["assets"]}
    require(actual == expected, "public release assets differ from the verified set")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, type=Path, help="clean owning repo checkout")
    parser.add_argument("--repo", required=True, help="owning repository HTTPS URL")
    parser.add_argument("--commit", required=True)
    parser.add_argument("--tag", required=True, help="existing owner release tag")
    parser.add_argument("--plugin-id", required=True)
    parser.add_argument("--targets", required=True, help="JSON array of exact standalone targets")
    parser.add_argument("--attribution", help="Git-tracked fork attribution JSON, relative to --source")
    parser.add_argument("--artifact", dest="artifacts", required=True, action="append", type=Path)
    parser.add_argument("--publish", action="store_true", help="publish CI output; otherwise validate local evidence only")
    args = parser.parse_args()
    try:
        plan = validate(args)
        if args.publish:
            publish(plan)
        print(f"{plan[0]} {plan[1]} {'published' if args.publish else 'local evidence verified'}")
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError, zipfile.BadZipFile) as exc:
        parser.exit(1, f"publish_core: {exc}\n")


if __name__ == "__main__":
    main()
