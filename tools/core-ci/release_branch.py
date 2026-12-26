"""Require published tags to be reachable from the reviewed producer branch."""
import os
from pathlib import Path
import subprocess

from stage_core import decode_json, fork_owner, fork_version, require, tracked_bytes


def verify(source, repo, plugin, commit, default, attribution):
    branch = default
    if attribution:
        fork_owner(repo, plugin)
        record = decode_json(tracked_bytes(source, source / attribution, commit))
        _, identity = fork_version(repo, commit, record)
        branch = identity["adapter"]["branch"]
        allowed = {default, "shinki", "Shinki"}
        if (source / ".shinki/libretro.json").exists():
            from libretro_plan import BRANCH, read_plan
            require(read_plan(source, commit)["plugin_id"] == plugin, "unexpected libretro producer")
            allowed = {BRANCH}
        require(branch in allowed, "unreviewed fork adapter branch")
    ref = "refs/remotes/origin/" + branch
    subprocess.run(["git", "-C", source, "check-ref-format", ref], check=True)
    subprocess.run(["git", "-C", source, "merge-base", "--is-ancestor", commit, ref], check=True)


if __name__ == "__main__":
    verify(Path("producer").resolve(), os.environ["CORE_REPO"], os.environ["CORE_PLUGIN"],
           os.getenv("VERIFIED_COMMIT", os.environ["GITHUB_SHA"]), os.environ["DEFAULT_BRANCH"], os.environ["CORE_ATTRIBUTION"])
