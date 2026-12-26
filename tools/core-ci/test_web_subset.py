"""Offline checks for tracked browser subsets and mixed fork releases."""
from copy import deepcopy
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from unittest import TestCase
from unittest.mock import patch
import hashlib
import json
import subprocess
import sys
import zipfile

from native_release_plan import checked_targets
from publish_core import validate
from stage_core import (ABI, SCHEMA_V2, canonical_version, digest, git, json_bytes,
                        tracked_runtime, web_runtime_subset, write_release_zip)
from stage_web import stage
from verify_core_asset import verify_standalone

WEB = "wasm32-unknown-emscripten"
OTHER_WEB = "wasm32-unknown-unknown"
ANDROID = "aarch64-linux-android"
SIGNED = "aarch64-apple-ios"
ROWS = [dict(plugin_id="demo-" + n, family_id=n) for n in ("a", "b", "c")]
NATIVE = dict(display_name="Demo", android_context={ANDROID: "required"}, implementations=ROWS)
SUBSET = dict(NATIVE, implementations=ROWS[::2])


class SubsetRules(TestCase):
    def test_exact_nonempty_proper_subset(self):
        for context in ("required", "optional", {ANDROID: "required"}):
            native = dict(NATIVE, android_context=context)
            for rows in ([ROWS[1]], ROWS[::2]):
                web = dict(native, implementations=rows)
                before = deepcopy((native, web))
                self.assertIs(web_runtime_subset(native, web), web)
                self.assertEqual((native, web), before)

    def test_reject_invalid_descriptors(self):
        for changes in [
            dict(implementations=[]), dict(implementations=ROWS),
            dict(implementations=ROWS[::-1]), dict(implementations=[ROWS[1], ROWS[1]]),
            dict(implementations=[dict(ROWS[0], family_id="b")]),
            dict(implementations=[dict(ROWS[0], plugin_id="unlisted")]),
            dict(implementations=[dict(ROWS[0], extra=True)]),
            dict(android_context="optional"), dict(display_name="Changed"),
            dict(target=WEB), dict(extra=True),
        ]:
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                web_runtime_subset(NATIVE, dict(SUBSET, **changes))
        for bad in [None, {}, dict(NATIVE, implementations=ROWS + [ROWS[0]]),
                    dict(NATIVE, android_context={WEB: "optional"})]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                web_runtime_subset(bad, SUBSET)

    def test_mixed_plan_requires_one_matching_web_target(self):
        targets = [ANDROID, SIGNED]
        for configured, extras, accepted in [
            (WEB, [WEB], True), (OTHER_WEB, [OTHER_WEB], True),
            (WEB, [], False), (WEB, [OTHER_WEB], False), (None, [WEB], False),
            (WEB, [WEB, WEB], False), (WEB, [WEB, OTHER_WEB], False),
        ]:
            plan = dict(plugin_id="demo", tag="1.2.3-shinki-1", targets=targets + extras)
            with self.subTest(configured=configured, extras=extras), \
                 patch("native_release_plan.tracked_web_target", return_value=configured), \
                 patch("native_release_plan.tracked_bytes", return_value=json_bytes(plan)):
                args = (Path("."), "a" * 40, "demo", 1)
                if accepted:
                    self.assertEqual(checked_targets(*args), set(plan["targets"]))
                else:
                    with self.assertRaises(ValueError):
                        checked_targets(*args)


class MixedRelease(TestCase):
    def setUp(self):
        tmp = TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name).resolve()
        self.source = self.root / "producer"
        config = self.source / ".shinki"
        (config / "web").mkdir(parents=True)
        self.repo = "https://github.com/Project-Shinkirou/demo"
        self.targets = [ANDROID, SIGNED, WEB]
        self.tag = "1.2.3-shinki-1"
        self.attr = ".shinki/release-attribution.json"
        self.spec = dict(plugin_id="demo", target=WEB, version=self.tag,
                         abi_layout="53484b4900040002", implementations=SUBSET["implementations"])
        for name, data in {
            "runtime": NATIVE, "web-runtime": SUBSET,
            "web-target": dict(target=WEB, descriptor=".shinki/web/web.json"),
            "native-release": dict(plugin_id="demo", tag=self.tag, targets=self.targets),
            "release-attribution": dict(adapter_branch="shinki", release_sequence=1,
                upstream_identity=dict(repo="https://github.com/example/demo", ref_kind="branch",
                                       ref_name="main", commit="a"*40)),
            "web/web": self.spec,
        }.items():
            (config / (name + ".json")).write_bytes(json_bytes(data))
        (config / "web/adapter.js").write_bytes(b"adapter")
        git(self.source, "init", "-q")
        git(self.source, "remote", "add", "origin", self.repo)
        git(self.source, "add", ".")
        git(self.source, "-c", "user.name=Test", "-c", "user.email=test@example.invalid",
            "-c", "commit.gpgsign=false", "commit", "-qm", "fixture")
        self.commit = git(self.source, "rev-parse", "HEAD")
        self.version, self.identity, _ = canonical_version(
            self.source, self.repo, self.commit, "demo", None, self.source / self.attr)
        self.runtime = dict(SUBSET, target=WEB, android_context="optional")

    def payload(self, target, runtime, spec=None, runner=False):
        directory = self.root / target / ("runner" if runner else "files")
        (directory / "licenses").mkdir(parents=True, exist_ok=True)
        (directory / "licenses/demo").write_bytes(b"fixture")
        if target == WEB:
            library = "shinki_emu_core.wasm"
            (directory / "web.json").write_bytes(json_bytes(spec))
            (directory / "adapter.js").write_bytes(b"adapter")
            (directory / "bindings.js").write_bytes(b"bindings")
            (directory / library).write_bytes(bytes.fromhex("0061736d01000000"))
        else:
            library = "demo.dylib" if target == SIGNED else "demo.so"
            (directory / library).write_bytes(b"fixture")
        if runner:
            (directory / "source-commit.txt").write_bytes(self.commit.encode())
        manifest = dict(schema=SCHEMA_V2, abi=ABI, plugin_id="demo", runtime=runtime,
                        version=self.tag if runner else self.version, library=library,
                        files=[dict(path=f.relative_to(directory).as_posix(), sha256=digest(f))
                               for f in directory.rglob("*") if f.is_file() and f.name != "core.json"])
        if not runner:
            manifest["identity"] = self.identity
        raw = json_bytes(manifest)
        (directory / "core.json").write_bytes(raw)
        if runner:
            path = directory.parent / "runner.zip"
            with zipfile.ZipFile(path, "w") as z:
                for f in directory.rglob("*"):
                    if f.is_file():
                        z.write(f, f.relative_to(directory).as_posix())
            return path
        origin = dict(repo=self.repo, commit=self.commit, target=target,
                      manifest_sha256=hashlib.sha256(raw).hexdigest())
        output = directory.parent / "artifact"
        output.mkdir()
        write_release_zip(directory, output, manifest, raw, origin, directory / library, directory / library)
        return output

    def test_stage_verify_publish(self):
        native = tracked_runtime(self.source, self.commit, ANDROID)
        signed = tracked_runtime(self.source, self.commit, SIGNED)
        self.assertEqual(native, dict(NATIVE, target=ANDROID, android_context="required"))
        self.assertEqual(signed, dict(NATIVE, target=SIGNED, android_context="optional"))
        self.assertEqual(tracked_runtime(self.source, self.commit, WEB), self.runtime)
        with self.assertRaisesRegex(ValueError, "matching Web target"):
            tracked_runtime(self.source, self.commit, OTHER_WEB)
        for ok in (False, True):
            runtime = self.runtime if ok else dict(self.runtime, implementations=ROWS)
            bundle = self.payload(WEB, runtime, self.spec, runner=True)
            output = self.root / ("web" if ok else "bad")
            args = (self.source, self.repo, self.commit, "demo", WEB, bundle, output)
            if ok:
                stage(*args, attribution=self.attr)
            else:
                with self.assertRaisesRegex(ValueError, "runner runtime"):
                    stage(*args, attribution=self.attr)
        subprocess.run([sys.executable, "-B", str(Path(__file__).with_name("verify_core_asset.py")),
                        str(output), "--source", str(self.source), "--plugin-id", "demo",
                        "--mode", "standalone", "--target", WEB], check=True)
        args = SimpleNamespace(source=self.source, repo=self.repo, commit=self.commit, plugin_id="demo",
                               tag=self.tag, targets=json.dumps(self.targets), attribution=self.attr,
                               artifacts=[self.payload(ANDROID, native), self.payload(SIGNED, signed), output])
        self.assertEqual(len(validate(args)[3]), 3)
        # An internally consistent but over-claiming package must fail at publication.
        args.artifacts[-1] = self.payload(WEB, dict(self.runtime, implementations=ROWS),
                                          dict(self.spec, version=self.version, implementations=ROWS))
        verify_standalone(args.artifacts[-1], "demo", WEB)
        with self.assertRaisesRegex(ValueError, "runtime descriptor differs"):
            validate(args)

    def test_reject_inconsistent_web_descriptor(self):
        output = self.payload(WEB, self.runtime, dict(self.spec, implementations=ROWS, version=self.version))
        with self.assertRaisesRegex(ValueError, "Web implementations differ"):
            verify_standalone(output, "demo", WEB)
