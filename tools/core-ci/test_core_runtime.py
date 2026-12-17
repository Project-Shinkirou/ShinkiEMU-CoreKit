"""Verify producer/consumer runtime descriptors against the shared wire cases."""

import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
import zipfile

from core_runtime import SCHEMA_V2, validate_runtime
from stage_core import ABI, PRODUCT_COMMIT, SCHEMA, SIGNED, STANDALONE, digest, stage
from verify_core_asset import manifest_records, verify_signed_input, verify_standalone


class RuntimeContract(unittest.TestCase):
    def test_nightly_owner(self):
        from stage_core import fork_owner
        repo = "https://github.com/Project-Shinkirou/CrySirror"
        fork_owner(repo, "CrySirror")
        fork_owner(repo, "crysirror-nightly")
        for other in (repo.lower(), repo + "-other", repo.replace("Project-Shinkirou", "other")):
            with self.assertRaises(ValueError):
                fork_owner(other, "crysirror-nightly")

    def test_wire_cases(self):
        cases = json.loads(Path(__file__).with_name("core-runtime-v2.json").read_bytes())
        for kind, rows in cases.items():
            for row in rows:
                with self.subTest(row=row):
                    if kind == "valid":
                        self.assertEqual(validate_runtime(row, row["target"], STANDALONE.keys() | SIGNED.keys()), row)
                    else:
                        with self.assertRaises(ValueError):
                            validate_runtime(row, row["target"], STANDALONE.keys() | SIGNED.keys())

    def test_manifest_schema_and_target(self):
        commit = "1" * 40
        origin = {"repo": "https://github.com/Project-Shinkirou/shinki-emu-demo",
                  "commit": commit, "target": "x86_64-pc-windows-msvc"}
        manifest = {"schema": SCHEMA, "plugin_id": "shinki.emu.demo", "version": "1.0.0",
                    "abi": ABI, "library": "shinki_emu_demo.dll", "files": [
                        {"path": "shinki_emu_demo.dll", "sha256": "0" * 64},
                        {"path": "licenses/NOTICE", "sha256": "0" * 64},
                        {"path": PRODUCT_COMMIT, "sha256": hashlib.sha256(commit.encode()).hexdigest()},
                    ]}
        def records():
            return manifest_records(json.dumps(manifest).encode(), manifest["plugin_id"], origin)
        self.assertIn(manifest["library"], records())
        manifest["runtime"] = {"display_name": "Demo", "target": origin["target"],
                               "android_context": "optional", "implementations": [
                                   {"plugin_id": "shinki.emu.demo", "family_id": "fvp"},
                               ]}
        with self.assertRaises(ValueError):
            records()
        manifest["schema"] = SCHEMA_V2
        self.assertIn(manifest["library"], records())
        manifest["runtime"]["target"] = "x86_64-linux-android"
        with self.assertRaises(ValueError):
            records()

    def test_exact_checkout_stages_standalone_and_signed(self):
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "producer"
            spec = source / ".shinki"
            spec.mkdir(parents=True)
            repo = "https://github.com/Project-Shinkirou/shinki-emu-demo"
            plugin = "shinki.emu.demo"
            (spec / "core.toml").write_text(
                f'repo = "{repo}"\nplugin_id = "{plugin}"\n'
                '[ohos]\nproducer = "demo"\nlibrary_package = "demo"\n'
                '[ohos.targets.aarch64-unknown-linux-ohos]\n'
                'soname = "libshinki_emu_demo.so"\nworkflow = false\n', encoding="utf-8", newline="\n")
            (spec / "runtime.json").write_text(json.dumps({
                "display_name": "Demo", "android_context": {"aarch64-linux-android": "required"},
                "implementations": [{"plugin_id": plugin, "family_id": "fvp"}],
            }), encoding="utf-8")
            def git(*args):
                return subprocess.check_output(["git", "-C", str(source), *args], text=True).strip()
            git("init", "-q")
            git("remote", "add", "origin", repo + ".git")
            git("add", ".shinki")
            git("-c", "user.name=Runtime Fixture", "-c", "user.email=fixture@example.invalid",
                "-c", "commit.gpgsign=false", "-c", "core.hooksPath=.git", "commit", "-qm", "Fixture")
            commit = git("rev-parse", "HEAD")
            for target, mode, context in [
                ("aarch64-linux-android", "standalone", "required"),
                ("aarch64-unknown-linux-ohos", "signed-input", "optional"),
            ]:
                with self.subTest(target=target):
                    work = root / target
                    work.mkdir()
                    library = work / "libshinki_emu_demo.so"
                    header = bytearray(64)
                    header[:7] = b"\x7fELF\x02\x01\x01"
                    header[16:20] = b"\x03\x00\xb7\x00"
                    library.write_bytes(header)
                    notice = work / "NOTICE"
                    notice.write_bytes(b"Synthetic fixture")
                    report = work / "core-build.json"
                    package = "demo"
                    package_id = (source / "Cargo.toml").as_uri() + "#demo@1.0.0"
                    report.write_text(json.dumps({
                        "plugin_id": plugin, "target": target, "artifact_kind": "native-shared",
                        "native_library": str(library), "resources": [],
                        "licenses": [{"source": str(notice), "dest": "licenses/NOTICE"}],
                    }), encoding="utf-8")
                    log, closure, out = [work / name for name in ("cargo.jsonl", "closure.json", "out")]
                    log.write_text("\n".join(map(json.dumps, [
                        {"reason": "compiler-artifact", "package_id": package_id,
                         "manifest_path": str(source / "Cargo.toml")},
                        {"reason": "build-script-executed", "out_dir": str(work), "package_id": package_id},
                        {"reason": "build-finished", "success": True},
                    ])), encoding="utf-8")
                    notices = ["licenses/rust-licenses.html", "licenses/pinned-sources.txt"]
                    if mode == "standalone":
                        notices.extend(("licenses/android-ndk/NOTICE", "licenses/android-ndk/NOTICE.toolchain"))
                    closure.write_text(json.dumps({
                        "target": target, "library": {"source": str(library), "sha256": digest(library)},
                        "runtime": [], "resources": [], "licenses": [
                            {"source": str(notice), "dest": name, "sha256": digest(notice)} for name in notices
                        ],
                    }), encoding="utf-8")
                    args = argparse.Namespace(source=source, repo=repo, commit=commit, plugin_id=plugin,
                                              target=target, mode=mode, attribution=None, version="1.0.0",
                                              producer=package, library_package=None, cargo_messages=log,
                                              closure=closure, output=out)
                    stage(args)
                    if mode == "standalone":
                        verify_standalone(out, plugin, target)
                        with zipfile.ZipFile(next(out.glob("*.zip"))) as archive:
                            data = archive.read("core.json")
                    else:
                        verify_signed_input(out, plugin, target)
                        data = (out / target / plugin / "core.json").read_bytes()
                        # The workflow runs from producer/ and supplies relative paths.
                        prefix = Path("..") / target
                        subprocess.run([
                            sys.executable, "-B", str(Path(__file__).with_name("archive_signed_input.py").resolve()),
                            "--source", ".", "--stage", str(prefix / out.name),
                            "--cargo-messages", str(prefix / log.name),
                            "--closure", str(prefix / closure.name), "--output", str(prefix / "release"),
                            "--target", target, "--plugin-id", plugin, "--producer", package,
                            "--library-package", package,
                        ], cwd=source, check=True)
                        release = work / "release"
                        verify_standalone(release, plugin, target)
                        with zipfile.ZipFile(next(release.glob("*.zip"))) as archive:
                            self.assertEqual(archive.read("core.json"), data)
                            self.assertNotIn("origin.json", archive.namelist())
                    manifest = json.loads(data)
                    self.assertEqual(manifest["schema"], SCHEMA_V2)
                    self.assertEqual(manifest["runtime"]["target"], target)
                    self.assertEqual(manifest["runtime"]["android_context"], context)


if __name__ == "__main__":
    unittest.main()
