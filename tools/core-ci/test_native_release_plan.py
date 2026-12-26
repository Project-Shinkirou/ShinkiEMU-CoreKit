from pathlib import Path
from unittest import TestCase
from unittest.mock import patch
import json
from native_release_plan import checked_targets


class NativeReleasePlan(TestCase):
    def test_plan(self):
        plan = dict(plugin_id="demo", tag="0.2.0-shinki-14",
                    targets=["x86_64-pc-windows-msvc", "aarch64-unknown-linux-ohos"])
        def read(**changes):
            with patch("native_release_plan.tracked_bytes", return_value=json.dumps(plan | changes).encode()):
                return checked_targets(Path("."), "a"*40, "demo", 14, plan["tag"])
        self.assertEqual(read(), set(plan["targets"]))
        for change in [dict(plugin_id="other"), dict(tag="0.2.0-shinki-15"),
                       dict(tag="0.2.1-shinki-14"), dict(targets=[]),
                       dict(targets=plan["targets"]*2), dict(targets=plan["targets"][:1]),
                       dict(targets=plan["targets"] + ["wasm32-unknown-unknown"]), dict(unknown=True)]:
            with self.subTest(change=change), self.assertRaises(ValueError):
                read(**change)

    def test_branch_snapshot(self):
        source = {"ref_kind":"branch", "commit":"a"*40}
        plan = dict(plugin_id="demo", tag="snapshot-aaaaaaaaaaaa-shinki-14",
                    targets=["x86_64-pc-windows-msvc", "aarch64-apple-ios"])
        with patch("native_release_plan.tracked_bytes", return_value=json.dumps(plan).encode()):
            def check(upstream):
                return checked_targets(Path("."), "b"*40, "demo", 14, plan["tag"], upstream=upstream)
            self.assertEqual(check(source), set(plan["targets"]))
            for bad in [None, dict(source, commit="c"*40), dict(source, ref_kind="tag")]:
                with self.assertRaises(ValueError):
                    check(bad)

    def test_assembly_reads_the_same_attribution_as_staging(self):
        from archive_signed_input import attribution_path
        root = Path("producer")
        self.assertEqual(attribution_path(root, ""), root / ".shinki/attribution.json")
        self.assertEqual(attribution_path(root, ".shinki/release-attribution.json"),
                         root / ".shinki/release-attribution.json")
        for bad in ("../other.json", str(Path("unrelated.json").resolve()), ".shinki/notes.md"):
            with self.assertRaises(ValueError):
                attribution_path(root, bad)
