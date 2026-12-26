import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from setup_native import darwin_env
import verify_product_runtime as verifier


class CrossBuildTests(unittest.TestCase):
    def test_darwin_architectures(self):
        with tempfile.TemporaryDirectory() as temp:
            for cpu, arch in (("aarch64", "arm64"), ("x86_64", "x86_64")):
                env = darwin_env(cpu + "-apple-darwin", Path(temp))
                path = env[f"CMAKE_TOOLCHAIN_FILE_{cpu}_apple_darwin"]
                self.assertIn("CMAKE_OSX_ARCHITECTURES " + arch, Path(path).read_text())
                self.assertNotIn("CMAKE_TOOLCHAIN_FILE", env)

    def test_static_checks_survive_opt_out(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            (root / "receipt.json").write_text(json.dumps({"archive": {"name": "core.zip"}}))
            with ZipFile(root / "core.zip", "w") as package:
                package.writestr("core.json", '{"library":"core.dylib"}')
                package.writestr("source-commit.txt", "abc")
            args = ["verify", temp, "--source", temp, "--mode", "standalone",
                    "--target", "aarch64-apple-darwin", "--plugin-id", "test"]
            for enabled, extra, calls in (("true", [], 1), ("false", [], 0),
                                           ("true", ["--skip-dynamic-load"], 0)):
                with patch.object(os, "environ", dict(os.environ, SHINKI_EMU_PRODUCT_VERSION="1.0.0",
                                SHINKI_VERIFY_DYNAMIC_LOAD=enabled)), patch("sys.argv", args + extra), \
                     patch.object(verifier, "verify_standalone") as package_check, \
                     patch.object(verifier, "verify_stage") as manifest_check, \
                     patch.object(verifier, "describe") as load:
                    verifier.main()
                    package_check.assert_called_once()
                    manifest_check.assert_called_once()
                    self.assertEqual(load.call_count, calls)
