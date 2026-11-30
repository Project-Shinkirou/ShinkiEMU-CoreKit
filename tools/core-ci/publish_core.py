#!/usr/bin/env python3
"""Verify standalone core CI artifacts and publish the existing owner tag."""

import argparse
import json
from pathlib import Path
import re
import subprocess
from urllib.parse import quote, urlsplit
from urllib.request import Request, urlopen
import zipfile

from stage_core import COMMIT, PLATFORMS, canonical_version, checked_source
from stage_core import exact, fields, json_doc, plain, repo_parts, require
from verify_core_asset import verify_standalone

ORG = "Project-Shinkirou"
MANAGER = f"{ORG}/ShinkiEMU"
SOURCE_BASE = f"https://github.com/{ORG}/ShinkiEMU-Sources/releases/download"
TAG = r"[a-zA-Z0-9._+-]{1,128}"


def gh(*args, body=None):
    return subprocess.check_output(["gh", *args], input=None if body is None else json.dumps(body).encode())


def github(path, *, body=None, method="POST"):
    options = () if body is None else ("--method", method, "--input", "-")
    return json.loads(gh("api", path, *options, body=body))


def public(path, limit=2 * 1024 * 1024):
    request = Request(f"https://api.github.com/{path}", headers={"Accept": "application/vnd.github+json"})
    with urlopen(request, timeout=30) as response:
        data = response.read(limit + 1)
    require(len(data) <= limit, "GitHub response exceeds bound")
    return json.loads(data)


def public_release(repo, tag, commit):
    name = quote(tag, safe="")
    release = public(f"repos/{repo}/releases/tags/{name}")
    require(release["draft"] is False and release["published_at"], f"{repo}/{tag} is not public")
    require(public(f"repos/{repo}/commits/{name}")["sha"] == commit, f"{repo}/{tag} uses a different commit")
    return release


def https(value):
    url = urlsplit(value)
    require(url.scheme == "https" and url.hostname and not url.username and not url.password
            and not url.fragment and re.fullmatch(r"[\x21-\x7e]+", value)
            and not any(c in value for c in "<>()\\"), "expected an anonymous HTTPS URL")
    return value


def check_sources(repo, tag, commit, targets):
    manifest = f"{SOURCE_BASE}/{quote(tag, safe='')}/manifest.json"
    with urlopen(manifest, timeout=30) as response:
        https(response.url)
        raw = response.read(65537)
    require(len(raw) <= 65536, "corresponding-source manifest exceeds 64 KiB")
    review = json.loads(raw)
    require((review["tag"], review["repo"], review["source_commit"]) == (tag, repo, commit),
            "corresponding-source manifest describes a different producer tag")
    require(type(review["targets"]) is dict and set(review["targets"]) == targets,
            "public source manifest does not cover every production target")
    manager = fields(review["manager"], "tag commit", "Manager release")
    exact(r"manager-v[0-9][A-Za-z0-9.+-]{1,117}", manager["tag"], "Manager release tag")
    exact(COMMIT, manager["commit"], "Manager commit")
    public_release(MANAGER, manager["tag"], manager["commit"])
    instructions = https(review["instructions"])
    for url in {instructions, *(https(url) for url in review["targets"].values())}:
        with urlopen(Request(url, method="HEAD"), timeout=30) as response:
            require(response.status == 200, "corresponding source is not publicly downloadable")
            https(response.url)
    return manifest, instructions, manager


def validate(args):
    owner, name = repo_parts(args.repo)
    require(owner == ORG, "release is outside Project-Shinkirou")
    commit = exact(COMMIT, args.commit, "core source commit")
    source = args.source.resolve()
    checked_source(source, args.repo, commit)
    attribution = source / args.attribution if args.attribution else None
    matrix = json.loads(args.targets)
    require(type(matrix) is list and matrix and len(matrix) == len(set(matrix)) and set(matrix) <= PLATFORMS.keys(),
            "expected a nonempty standalone target list without duplicates")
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
        current = version, manifest.get("identity")
        identity = identity or current
        require(identity == current, "selected targets have different release identities")
        filename = receipt["archive"]["name"]
        require(filename not in uploads, f"duplicate archive {filename}")
        uploads[filename] = (root / filename, receipt["archive"])
    require(targets == set(matrix), f"missing target(s): {', '.join(sorted(set(matrix) - targets))}")
    version, fork = identity
    product = fork is None
    expected_version, expected_fork, _ = canonical_version(
        source, args.repo, commit, args.plugin_id, version if product else None, attribution)
    require((version, fork) == (expected_version, expected_fork),
            "release identity does not match the tracked producer evidence")
    slug = args.plugin_id.lower().replace(".", "-").replace("_", "-")
    tag = exact(TAG, f"core-{slug}-{'v' if product else ''}{version}", "core release tag")
    require(tag == args.tag, f"tag must be {tag} for these exact build artifacts")
    return f"{owner}/{name}", tag, commit, uploads, product and "-" in version.split("+", 1)[0], targets


def tag_commit(base, tag):
    name = quote(tag, safe="")
    obj = github(f"{base}/git/ref/tags/{name}")["object"]
    while obj["type"] == "tag":
        obj = github(f"{base}/git/tags/{obj['sha']}")["object"]
    require(obj["type"] == "commit", "release tag does not identify a commit")
    return obj["sha"]


def publish(plan, links):
    repo, tag, commit, uploads, prerelease, _ = plan
    manifest, instructions, manager = links
    base = f"repos/{repo}"
    require(tag_commit(base, tag) == commit, "release tag changed or does not identify the built commit")
    repository = public(base)
    require(repository["private"] is False and repository["full_name"] == repo,
            "core source must be public at the exact owning repository")
    notes = (f"Producer commit: `{commit}`. Requires published Manager {manager['tag']}.\n\n"
             f"[Corresponding source and relinking instructions]({instructions}) · [Source manifest]({manifest}).")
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
    parser.add_argument("--tag", required=True, help="existing core-* release tag")
    parser.add_argument("--plugin-id", required=True)
    parser.add_argument("--targets", required=True, help="JSON array of exact standalone targets")
    parser.add_argument("--attribution", help="Git-tracked fork attribution JSON, relative to --source")
    parser.add_argument("--artifact", dest="artifacts", required=True, action="append", type=Path)
    parser.add_argument("--publish", action="store_true", help="publish CI output; otherwise validate local evidence only")
    args = parser.parse_args()
    try:
        plan = validate(args)
        if args.publish:
            publish(plan, check_sources(args.repo, plan[1], plan[2], plan[-1]))
        print(f"{plan[0]} {plan[1]} {'published' if args.publish else 'local evidence verified'}")
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError, zipfile.BadZipFile) as exc:
        parser.exit(1, f"publish_core: {exc}\n")


if __name__ == "__main__":
    main()
