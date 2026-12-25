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
