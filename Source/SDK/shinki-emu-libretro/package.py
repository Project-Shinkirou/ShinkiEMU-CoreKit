"""Local Windows package writer for libretro producers."""
from pathlib import Path
import hashlib
import json
import subprocess
from zipfile import ZIP_DEFLATED, ZipFile


def package(root, library, output, *, plugin, family, name, version, files):
    payload = dict(files)
    payload[library.name] = library.read_bytes()
    payload["source-commit.txt"] = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=root
    ).strip()
    manifest = {
        "schema": "shinki.emu.core_package.v2",
        "plugin_id": plugin, "version": version,
        "abi": "shinki.emu.native.c.v4", "library": library.name,
        "runtime": {
            "display_name": name, "target": "x86_64-pc-windows-msvc",
            "android_context": "optional",
            "implementations": [{"plugin_id": plugin, "family_id": family}],
        },
        "files": [
            {"path": path, "sha256": hashlib.sha256(data).hexdigest()}
            for path, data in sorted(payload.items())
        ],
    }
    output.parent.mkdir(exist_ok=True, parents=True)
    with ZipFile(output, "w", ZIP_DEFLATED) as archive:
        archive.writestr("core.json", json.dumps(manifest))
        for path, data in sorted(payload.items()):
            archive.writestr(path, data)
