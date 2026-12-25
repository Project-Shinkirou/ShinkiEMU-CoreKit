"""Offline checks for the all-or-nothing libretro tag contract."""
import json
import hashlib
from types import SimpleNamespace
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from libretro_plan import BRANCH, TARGETS, WEB, matrix, selected
from stage_core import (PLATFORMS, SIGNED_RELEASE_PLATFORMS, WEB_TARGETS,
                        canonical_version, git)
import publish_core


class LibretroRelease(unittest.TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.plugin = "demo"
        self.repo = "https://github.com/Project-Shinkirou/demo"
        self.plan = dict(plugin_id=self.plugin, version="1.2.3", targets=list(TARGETS))
        self.attr = dict(adapter_branch=BRANCH, release_sequence=7,
                         upstream_identity=dict(repo="https://github.com/example/demo",
                                                ref_kind="branch", ref_name="main", commit="a"*40))
        folder = self.root/".shinki"
        folder.mkdir()
        for name, data in (("libretro", self.plan), ("attribution", self.attr),
                           ("web-target", {"target": WEB})):
            (folder/(name+".json")).write_text(json.dumps(data))
        runtime = dict(display_name="Demo", android_context="optional",
                       implementations=[dict(plugin_id=self.plugin, family_id="demo")])
        (folder/"runtime.json").write_text(json.dumps(runtime))
        git(self.root, "init", "-q")
        git(self.root, "remote", "add", "origin", self.repo)
        git(self.root, "add", ".shinki")
        git(self.root, "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
            "commit", "-qm", "fixture")
        self.commit = git(self.root, "rev-parse", "HEAD")

    def test_adapter_branch_migration(self):
        self.assertEqual(BRANCH, "shinki")
        for name in ("shinki", "shinki/release"):
            attr = dict(self.attr, adapter_branch=name)
            self.assertEqual(selected(self.plan, self.plugin, attr, "1.2.3-shinki-7"), attr)
        for name in ("main", "Shinki", "shinki/test"):
            with self.assertRaises(ValueError):
                selected(self.plan, self.plugin, dict(self.attr, adapter_branch=name), "1.2.3-shinki-7")

    def test_coverage(self):
        platforms = PLATFORMS | SIGNED_RELEASE_PLATFORMS | WEB_TARGETS
        self.assertEqual(len(TARGETS), 10)
        self.assertEqual(len({platforms[row["target"]] for row in matrix()}), 10)
        for row in matrix():
            self.assertEqual(row["mode"] == "signed-input", row["target"] in SIGNED_RELEASE_PLATFORMS)

    def test_tag_and_plan(self):
        for tag in ("1.2.3-shinki-6", "1.2.3-shinki-07", "1.2.4-shinki-7", "1.2.3-shinki-7-rc"):
            with self.assertRaises(ValueError):
                selected(self.plan, self.plugin, self.attr, tag)
        for bad in (list(TARGETS)[:-1], list(TARGETS)+[WEB]):
            with self.assertRaises(ValueError):
                selected(dict(self.plan, targets=bad), self.plugin, self.attr, "1.2.3-shinki-7")

    def test_tag_controls_allocation(self):
        versions = []
        for seq in (7, 8):
            v, identity, _ = canonical_version(
                self.root, self.repo, self.commit, self.plugin, None,
                self.root/".shinki/attribution.json", release_tag=f"1.2.3-shinki-{seq}")
            self.assertEqual(identity["release_sequence"], seq)
            versions.append(v)
        self.assertNotEqual(*versions)

    def test_publication_requires_complete_roster(self):
        args = SimpleNamespace(source=self.root, repo=self.repo, commit=self.commit, plugin_id=self.plugin,
                               tag="1.2.3-shinki-7", attribution=".shinki/attribution.json",
                               artifacts=[], targets=json.dumps(list(TARGETS)))
        with self.assertRaisesRegex(ValueError, "missing target"):
            publish_core.validate(args)
        args.targets = json.dumps([WEB, WEB])
        with self.assertRaisesRegex(ValueError, "duplicates"):
            publish_core.validate(args)


    def test_full_release_and_reduced_matrix(self):
        tag = "1.2.3-shinki-8"
        args = SimpleNamespace(source=self.root, repo=self.repo, commit=self.commit, plugin_id=self.plugin,
                               tag=tag, attribution=".shinki/attribution.json",
                               artifacts=[], targets=json.dumps(list(TARGETS)))
        version, identity, _ = canonical_version(
            self.root, self.repo, self.commit, self.plugin, None,
            self.root/args.attribution, release_tag=tag)
        from stage_core import tracked_runtime, write_release_zip, json_bytes, digest
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        for target in TARGETS:
            root = Path(temp.name).resolve()/target
            files = root/"files"
            (files/"licenses").mkdir(parents=True)
            (files/"licenses/demo").write_text("synthetic")
            name = "demo.dll" if target.endswith("msvc") else "demo.dylib" if "-apple-" in target else "demo.so"
            if target == WEB:
                name = "shinki_emu_core.wasm"
                (files/"web.json").write_bytes(json_bytes(dict(plugin_id=self.plugin, target=target,
                                                              version=version, abi_layout="53484b4900040002")))
                for path in ("adapter.js", "bindings.js"):
                    (files/path).write_text("// synthetic")
            (files/name).write_bytes(bytes.fromhex("0061736d01000000") if target == WEB else b"fixture")
            m = dict(schema="shinki.emu.core_package.v2", abi="shinki.emu.native.c.v4",
                     plugin_id=self.plugin, identity=identity, version=version, library=name,
                     runtime=tracked_runtime(self.root, self.commit, target),
                     files=[dict(path=f.relative_to(files).as_posix(), sha256=digest(f))
                            for f in files.rglob("*") if f.is_file()])
            raw = json_bytes(m)
            (files/"core.json").write_bytes(raw)
            origin = dict(repo=self.repo, commit=self.commit, target=target,
                          manifest_sha256=hashlib.sha256(raw).hexdigest())
            out = root/"stage"
            out.mkdir()
            write_release_zip(files, out, m, raw, origin, files/name, files/"core.json")
            args.artifacts.append(out)
        self.assertEqual(len(publish_core.validate(args)[3]), len(TARGETS))
        args.tag = "1.2.3-shinki-9"
        with self.assertRaises(ValueError):
            publish_core.validate(args)
        args.tag = tag
        args.targets = json.dumps(list(TARGETS)[1:])
        args.artifacts.pop(0)
        with self.assertRaisesRegex(ValueError, "all declared"):
            publish_core.validate(args)
