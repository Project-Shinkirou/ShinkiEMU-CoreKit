import json
from pathlib import Path
from unittest import TestCase
from unittest.mock import patch

from release_branch import verify


class BranchPolicy(TestCase):
    def check(self, branch, expected):
        source = Path("producer")
        sha = "f" * 40
        attribution = dict(adapter_branch=branch, release_sequence=1, upstream_identity=dict(
            repo="https://github.com/example/demo", ref_kind="branch", ref_name="main", commit="a"*40))
        with patch("release_branch.tracked_bytes", return_value=json.dumps(attribution).encode()) as read, \
             patch("release_branch.subprocess.run") as run:
            verify(source, "https://github.com/Project-Shinkirou/demo", "demo", sha, "master",
                   ".shinki/attribution.json" if branch else "")
            if branch:
                read.assert_called_once_with(source, source / ".shinki/attribution.json", sha)
            else:
                read.assert_not_called()
            run.assert_called_with(["git", "-C", source, "merge-base", "--is-ancestor", sha,
                                    "refs/remotes/origin/" + expected], check=True)

    def test_canonical_branch(self):
        for branch in ("shinki", "Shinki", "master", ""):
            self.check(branch, branch or "master")

    def test_unreviewed_branch(self):
        for branch in ("side", "feature/shinki", "shinki~1", "shinki..etc"):
            with self.subTest(branch=branch), self.assertRaises(ValueError):
                self.check(branch, branch)

import unittest

class ProducerNames(unittest.TestCase):
    def test_system35_legacy_identity_is_exclusive(self):
        from stage_core import fork_owner
        base = "https://github.com/Project-Shinkirou/"
        owner, plugin = base + "xsystem35-sdl2", "shinki-emu-xsystem35"
        fork_owner(owner, plugin)
        for repo, name in [(base + plugin, plugin), (base + "Another", plugin),
                           ("https://github.com/kichikuou/xsystem35-sdl2", plugin),
                           (owner, "xsystem35-sdl2"), (owner, "shinki.emu.xsystem35")]:
            with self.subTest(repo=repo, name=name), self.assertRaises(ValueError):
                fork_owner(repo, name)

    def test_yuri_owner_is_exact(self):
        from stage_core import fork_owner
        base = "https://github.com/Project-Shinkirou/"
        fork_owner(base + "OnscripterYuri", "onscripter-yuri")
        for name, plugin in [("OnscripterYuri", "OnscripterYuri"), ("onscripter-yuri", "onscripter-yuri"),
                             ("Another", "onscripter-yuri")]:
            with self.assertRaises(ValueError):
                fork_owner(base + name, plugin)
