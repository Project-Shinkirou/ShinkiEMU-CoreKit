import tempfile
import unittest
from pathlib import Path

from setup_native import cross_env


class Toolchains(unittest.TestCase):
    def test_android(self):
        for target in ("x86_64-linux-android", "aarch64-linux-android"):
            env = cross_env(target, Path("sdk"), Path("tmp"))
            key = target.replace("-", "_")
            self.assertTrue(env["CC_" + key].endswith(target + "28-clang"))
            self.assertEqual(env["CARGO_TARGET_" + key.upper() + "_LINKER"], env["CC_" + key])
            self.assertNotIn("RUSTFLAGS", env)

    def test_ohos(self):
        with tempfile.TemporaryDirectory() as tmp:
            temp = Path(tmp)
            env = cross_env("aarch64-unknown-linux-ohos", Path("sdk dir"), temp, "libengine.so")
            rsp = (temp / "ohos-target.rsp").read_text()
            self.assertIn("--target=aarch64-linux-ohos", rsp)
            self.assertIn('"--sysroot=sdk dir/sysroot"', rsp)
            self.assertIn("-soname,libengine.so", env["CARGO_TARGET_AARCH64_UNKNOWN_LINUX_OHOS_RUSTFLAGS"])
            self.assertNotIn("RUSTFLAGS", env)
