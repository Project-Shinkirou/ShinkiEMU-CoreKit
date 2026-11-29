#!/usr/bin/env python3
"""Publish an exact reviewed standalone build from its owning repository."""

import argparse
import json
from pathlib import Path
import re
import stat
import subprocess
import sys
from urllib.parse import quote
from urllib.request import Request, urlopen
import zipfile

from stage_core import COMMIT, DIGEST, PLATFORMS, canonical_version, checked_source, digest
from stage_core import exact, fields, json_doc, plain, portable, repo_parts, require
from verify_core_asset import verify_standalone

ORG = "Project-Shinkirou"
MANAGER = f"{ORG}/ShinkiEMU"
TAG = r"[a-zA-Z0-9._+-]{1,128}"


def gh_json(path, *, body=None, upload=None):
    args = ["gh", "api", path]
    if body is not None:
        args += ["--method", body[0], "--input", "-"]
    if upload is not None:
        args += ["--method", "POST", "--input", str(upload), "-H", "Content-Type: application/zip"]
    output = subprocess.check_output(args, input=None if body is None else json.dumps(body[1]).encode())
    return json.loads(output)


def public_api(path):
    request = Request(f"https://api.github.com/{path}", headers={"Accept": "application/vnd.github+json"})
    with urlopen(request, timeout=20) as response:
        data = response.read(2 * 1024 * 1024 + 1)
    require(len(data) <= 2 * 1024 * 1024, "GitHub response exceeds bound")
    return json.loads(data)


def public_release(repo, tag, commit):
    tag = quote(tag, safe="")
    release = public_api(f"repos/{repo}/releases/tags/{tag}")
    require(release["draft"] is False and release["published_at"], f"{repo}/{tag} is not public")
    require(public_api(f"repos/{repo}/commits/{tag}")["sha"] == commit, f"{repo}/{tag} uses a different commit")
    return release


def asset(root, record):
    fields(record, "name size sha256", "reviewed asset")
    name = portable(record["name"])
    require("/" not in name and name.endswith(".zip"), f"invalid archive name: {name}")
    exact(DIGEST, record["sha256"], "archive SHA-256")
    path = plain(root / name, file=True)
    require(0 < path.stat().st_size == record["size"] and digest(path) == record["sha256"],
            f"{name}: file differs from reviewed bytes")
    return path


def validate(args):
    review = fields(json_doc(args.review), "manager repo source_commit packages archive attachments", "redistribution review")
    manager = fields(review["manager"], "tag commit", "Manager release")
    exact(r"manager-v[0-9][A-Za-z0-9.+-]{1,117}", manager["tag"], "Manager release tag")
    exact(COMMIT, manager["commit"], "Manager commit")
    repo = review["repo"]
    source_commit = exact(COMMIT, review["source_commit"], "core source commit")
    source = args.source.resolve()
    checked_source(source, repo, source_commit)
    attribution = source / args.attribution if args.attribution is not None else None
    identity, targets, packages = None, set(), {}
    uploads = {}
    for directory in args.artifacts:
        root = plain(directory.absolute())
        receipt = json_doc(root / "receipt.json")
        plugin_id, version, target = receipt["plugin_id"], receipt["version"], receipt["target"]
        require(repo == receipt["repo"] and source_commit == receipt["commit"],
                "artifact was not built by the reviewed repository and commit")
        require(target in PLATFORMS and target not in targets, f"invalid or duplicated standalone target {target}")
        targets.add(target)
        verify_standalone(root, plugin_id, target)
        manifest = json_doc(root / "core.json")
        current = plugin_id, version, manifest.get("identity")
        identity = identity or current
        require(identity == current, "selected targets have different release identities")
        name = receipt["archive"]["name"]
        require(name not in packages, f"duplicate archive {name}")
        packages[name] = receipt["archive"]["sha256"]
        uploads[name] = (root / name, receipt["archive"])
    require(packages == review["packages"], "review does not cover exactly the selected binaries")
    require(review["archive"]["name"] == "redistribution.zip", "review requires redistribution.zip")
    for record in [review["archive"], *review["attachments"]]:
        path = asset(args.review.parent, record)
        name = path.name
        require(name not in uploads and (name == "redistribution.zip" or name.startswith("redistribution-")),
                f"duplicate or unexpected redistribution archive {name}")
        uploads[name] = (path, record)
    with zipfile.ZipFile(uploads["redistribution.zip"][0]) as archive:
        indexes = [entry for entry in archive.infolist() if entry.filename == "SOURCE.md"]
        require(len(indexes) == 1 and indexes[0].file_size > 0 and
                not stat.S_ISLNK(indexes[0].external_attr >> 16), "redistribution.zip requires one SOURCE.md file")
    plugin_id, version, fork = identity
    product = fork is None
    expected_version, expected_fork, _ = canonical_version(
        source, repo, source_commit, plugin_id, version if product else None, attribution)
    require((version, fork) == (expected_version, expected_fork),
            "release identity does not match the tracked producer evidence")
    slug = plugin_id.lower().replace(".", "-").replace("_", "-")
    tag = exact(TAG, f"core-{slug}-{'v' if product else ''}{version}", "core release tag")
    return "/".join(repo_parts(repo)), tag, source_commit, manager, uploads, product and "-" in version.split("+", 1)[0]


def publish(plan):
    repo, tag, commit, manager, uploads, prerelease = plan
    public_release(MANAGER, manager["tag"], manager["commit"])
    repository = public_api(f"repos/{repo}")
    require(repository["private"] is False and repository["full_name"] == repo,
            "core source must be public at the exact owning repository")
    require(public_api(f"repos/{repo}/commits/{commit}")["sha"] == commit, "core commit is not publicly available")
    release = gh_json(f"repos/{repo}/releases", body=("POST", {
        "tag_name": tag, "target_commitish": commit, "name": tag,
        "body": f"Producer commit: `{commit}`. See `redistribution.zip` for corresponding source and notices.",
        "draft": True, "prerelease": prerelease,
    }))
    release_id = release["id"]
    require(release["draft"] is True and release["tag_name"] == tag and release["target_commitish"] == commit,
            "draft identity does not match the reviewed release")
    for name, (path, record) in uploads.items():
        uploaded = gh_json(f"https://uploads.github.com/repos/{repo}/releases/{release_id}/assets?name={quote(name, safe='')}",
                           upload=path)
        require(uploaded["name"] == name and uploaded["state"] == "uploaded" and
                uploaded["size"] == record["size"] and uploaded.get("digest") == f"sha256:{record['sha256']}",
                f"GitHub did not confirm the reviewed SHA-256 for {name}")
    # Reserve the exact tag without overwriting an existing ref. GitHub ignores
    # target_commitish when a release tag already exists.
    ref = gh_json(f"repos/{repo}/git/refs", body=("POST", {"ref": f"refs/tags/{tag}", "sha": commit}))
    require(ref["ref"] == f"refs/tags/{tag}" and ref["object"]["sha"] == commit,
            "GitHub did not create the reviewed source tag")
    marked = gh_json(f"repos/{repo}/releases/{release_id}", body=("PATCH", {"draft": False}))
    require(marked["draft"] is False and marked["published_at"], "GitHub did not confirm publication")
    published = public_release(repo, tag, commit)
    actual = {asset["name"]: (asset["size"], asset["digest"]) for asset in published["assets"]}
    expected = {name: (record["size"], f"sha256:{record['sha256']}") for name, (_, record) in uploads.items()}
    require(actual == expected, "public release assets differ from the reviewed set")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", required=True, type=Path, help="clean owning repo checkout")
    parser.add_argument("--review", required=True, type=Path, help="maintainer-reviewed redistribution.json")
    parser.add_argument("--artifact", dest="artifacts", required=True, action="append", type=Path)
    parser.add_argument("--attribution", type=Path, help="Git-tracked fork attribution JSON, relative to --source")
    parser.add_argument("--publish", action="store_true", help="mutate GitHub; otherwise validate local evidence only")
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
