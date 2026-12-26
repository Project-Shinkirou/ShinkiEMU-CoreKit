"""Synthetic standalone-plan regression. No network, tags, release or browser."""
import hashlib
import json
import subprocess
import tempfile
import unittest
import zipfile
from pathlib import Path
from types import SimpleNamespace

from publish_core import validate
from stage_core import ABI, SCHEMA_V2, json_bytes, write_release_zip
from stage_web import stage
from verify_core_asset import verify_standalone


class TestBrowserReceipt(unittest.TestCase):
    def test_single_tag(self):
        self.stage_fixture(False)

    def test_multi_implementation_tag(self):
        self.stage_fixture(True)

    def stage_fixture(self, multi):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            source = root / "source"
            config = source / ".shinki"
            config.mkdir(parents=True)
            repo = "https://github.com/Project-Shinkirou/shinki-emu-fixture"
            plugin = "shinki.emu.fixture"
            target = "wasm32-unknown-emscripten"
            windows = "x86_64-pc-windows-msvc"
            version = "1.2.3"
            sha = lambda raw: hashlib.sha256(raw).hexdigest()
            git = lambda *args: subprocess.check_output(["git", "-C", str(source), *args], text=True).strip()
            git("init", "-q")
            git("remote", "add", "origin", repo)
            runtime = dict(display_name="Fixture", android_context="optional",
                           implementations=[dict(plugin_id=plugin, family_id="fixture")])
            if multi:
                runtime["implementations"] = [
                    dict(plugin_id=f"{plugin}.{n}", family_id=f"fixture-{n}") for n in ("one", "two")
                ]
            (config / "runtime.json").write_bytes(json_bytes(runtime))
            (config / "core.toml").write_text(f'repo = "{repo}"\nplugin_id = "{plugin}"\n')
            web = config / "web" if multi else source
            web.mkdir(exist_ok=True)
            descriptor = (web / "web.json").relative_to(source).as_posix()
            (config / "web-target.json").write_bytes(json_bytes(dict(target=target, descriptor=descriptor)))
            spec = dict(plugin_id=plugin, version="0.1.0-web.1", family_id="fixture",
                        target=target, abi_layout="53484b4900040002")
            if multi:
                del spec["family_id"]
                spec["implementations"] = runtime["implementations"]
            (web / "web.json").write_bytes(json_bytes(spec))
            (web / "adapter.js").write_bytes(b"adapter")
            git("add", ".")
            git("-c", "user.name=Fixture", "-c", "user.email=test@example.invalid", "commit", "-qm", "fixture")
            commit = git("rev-parse", "HEAD")
            payload = {"source-commit.txt": commit.encode(), "licenses/test": b"MIT"}
            files = lambda values: [dict(path=k, sha256=sha(v)) for k, v in values.items()]
            native = root / "native"
            native.mkdir()
            payload["fixture.dll"] = b"fixture only"
            manifest = dict(schema=SCHEMA_V2, abi=ABI, plugin_id=plugin, version=version,
                            runtime=dict(runtime, target=windows), library="fixture.dll", files=files(payload))
            raw = json_bytes(manifest)
            for key, value in {**payload, "core.json": raw}.items():
                (root / key).parent.mkdir(exist_ok=True)
                (root / key).write_bytes(value)
            origin = dict(repo=repo, commit=commit, target=windows, manifest_sha256=sha(raw))
            write_release_zip(root, native, manifest, raw, origin, web / "web.json", web / "adapter.js")
            del payload["fixture.dll"]
            payload.update({"web.json": json_bytes(spec), "adapter.js": b"adapter", "bindings.js": b"glue",
                            "shinki_emu_core.wasm": bytes.fromhex("0061736d01000000")})
            manifest.update(version=spec["version"], runtime=dict(runtime, target=target),
                            library="shinki_emu_core.wasm", files=files(payload))
            bundle = root / "bundle.zip"
            with zipfile.ZipFile(bundle, "x") as z:
                for key, value in {**payload, "core.json": json_bytes(manifest)}.items():
                    z.writestr(key, value)
            browser = root / "browser"
            notices = root / "notices.html" if multi else None
            if notices:
                notices.write_text("test notices")
            stage(source, repo, commit, plugin, target, bundle, browser, version, notices=notices)
            repeat = root / "repeat"
            stage(source, repo, commit, plugin, target, bundle, repeat, version, notices=notices)
            self.assertEqual(next(repeat.glob("*.zip")).read_bytes(), next(browser.glob("*.zip")).read_bytes())
            args = SimpleNamespace(repo=repo, commit=commit, plugin_id=plugin, source=source,
                                   tag=version, targets=json.dumps([windows, target]), attribution=None,
                                   artifacts=[native, browser])
            self.assertEqual(len(validate(args)[3]), 2)
            args.artifacts = [native]
            with self.assertRaises(ValueError):
                validate(args)
            args.targets = json.dumps([windows])
            with self.assertRaises(ValueError):
                validate(args)
            with next(browser.glob("*.zip")).open("ab") as dest:
                dest.write(b"tampered")
            with self.assertRaises(ValueError):
                verify_standalone(browser, plugin, target)


if __name__ == "__main__":
    unittest.main()
