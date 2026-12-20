"""Simulate the owner upload API, including draft and public channel readback."""
import unittest
from unittest.mock import patch

import publish_core as core


class Preview(unittest.TestCase):
    def setUp(self):
        self.plan = ("Project-Shinkirou/demo", "demo-shinki-8", "a" * 40,
                     {"a.zip": ("a.zip", {"size": 1, "sha256": "b" * 64})}, True, True)

    def test_channel_depends_on_verified_abi_and_identity(self):
        self.assertEqual(core.release_channel(False, False, "branch-main-id", None), (True, True))
        self.assertEqual(core.release_channel(False, True, "0.2.0-abi4.1", None), (True, True))
        self.assertEqual(core.release_channel(True, False, "branch-main-id", None), (True, False))
        with self.assertRaises(ValueError):
            core.release_channel(False, True, "0.2.0+abi4-dev", None)
        with self.assertRaises(ValueError):
            core.release_channel(False, True, "0.2.0-beta.1", None)
        with patch.object(core, "ABI", "shinki.emu.native.c.v3"):
            self.assertEqual(core.release_channel(False, False, "branch-main-id", None), (False, False))
            self.assertEqual(core.release_channel(False, True, "1.0.0-beta", None), (True, False))
            with self.assertRaises(ValueError):
                core.release_channel(False, False, "branch-main-id", "0.6.1")

    def test_no_implicit_manager(self):
        with patch.object(core, "gh") as gh:
            for tag in (None, "0.5.0"):
                with self.assertRaises(ValueError):
                    core.publish(self.plan, tag)
            gh.assert_not_called()

    def test_draft_and_upload(self):
        for scenario in ("success", "wrong-draft", "wrong-public", "bad-digest"):
            with self.subTest(scenario=scenario):
                self.exercise(scenario)

    def exercise(self, scenario):
        repo, tag, sha = self.plan[:3]
        assets = []
        release = {}
        def api(path, *, body=None, method="POST"):
            if path.endswith("/git/ref/tags/" + tag):
                return {"object": {"type": "commit", "sha": sha}}
            if path.endswith("/releases/tags/0.6.1"):
                return dict(tag_name="0.6.1", draft=False, published_at="now",
                            assets=[{"name": "ShinkiEMU-Manager-windows.zip"}])
            if path.endswith("/releases"):
                self.assertTrue(body["draft"] and body["prerelease"])
                self.assertIn(core.PREVIEW, body["body"])
                release.update(body, id=4)
                return release
            if path.endswith("/assets?per_page=100"):
                return assets
            if path.endswith("/releases/4"):
                self.assertEqual(method, "PATCH")
                self.assertTrue(body["prerelease"])
                release.update(body, published_at="now", assets=assets)
                return release
            if path.endswith("/releases/tags/" + tag):
                return dict(release, prerelease=scenario != "wrong-public")
            self.assertIn(path, ("repos/" + repo, "repos/" + core.MANAGER))
            return dict(private=False, visibility="public", full_name=path[6:])

        def gh(*args):
            if args[0] == "api":
                draft = dict(tag_name=tag, draft=True, target_commitish=sha, prerelease=False)
                return core.json.dumps([[draft]] if scenario == "wrong-draft" else [])
            self.assertEqual(args[:3], ("release", "upload", tag))
            assets.append(dict(name="a.zip", size=1, digest="sha256:" + "b" * 64
                               if scenario != "bad-digest" else "wrong"))

        with patch.object(core, "github", api), patch.object(core, "gh", gh):
            if scenario == "success":
                core.publish(self.plan, "0.6.1")
                self.assertEqual(len(assets), 1)
            else:
                with self.assertRaises(ValueError):
                    core.publish(self.plan, "0.6.1")
                if scenario == "wrong-draft":
                    self.assertFalse(assets)
