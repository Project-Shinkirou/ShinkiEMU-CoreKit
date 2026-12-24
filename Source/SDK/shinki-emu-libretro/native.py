"""Apple libretro build driver. Engine make rules belong to the producer."""
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
import tempfile

BRIDGE = Path(__file__).resolve().parent
KIT = BRIDGE.parents[2]
sys.path.insert(0, str(KIT / "tools/core-ci"))
from stage_core import (canonical_version, check_image,
                        checked_source, git, json_bytes, portable, require)


def run(args, **kwargs):
    subprocess.run(args, check=True, **kwargs)


class Build:
    apple = True
    android = ohos = False
    cc = "clang"
    cxx = "clang++"

    def __init__(self, target, root, plugin):
        self.root, self.plugin, self.target = root.resolve(), plugin, target
        self.ios = target == "aarch64-apple-ios"
        require(self.ios or target in ("aarch64-apple-darwin", "x86_64-apple-darwin"), "unsupported Apple target")
        self.repo = "https://github.com/Project-Shinkirou/" + plugin
        self.commit = git(root, "rev-parse", "HEAD")
        checked_source(self.root, self.repo, self.commit)
        self.version, self.identity, _ = canonical_version(
            self.root, self.repo, self.commit, plugin, None, self.root / ".shinki/attribution.json")
        self.arch = "arm64" if target.startswith("aarch64") else "x86_64"
        sdk = "iphoneos" if self.ios else "macosx"
        self.sdk = subprocess.check_output(["xcrun", "--sdk", sdk, "--show-sdk-path"], text=True).strip()
        triple = self.arch + ("-apple-ios16.0" if self.ios else "-apple-macos12.0")
        self.flags = ["-target", triple, "-isysroot", self.sdk, "-fPIC"]
        self.out = Path(os.environ["OUT_DIR"]).resolve()
        self.out.mkdir(parents=True, exist_ok=True)

    def build(self, recipe, headers, name):
        library = self.out / ("libshinki_emu_" + name + ".dylib")
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "src"
            shutil.copytree(self.root, src, symlinks=True, ignore=shutil.ignore_patterns(".git", "out", "target", "__pycache__"))
            flags = shlex.join([*self.flags, "-Wno-error=implicit-function-declaration",
                                "-Wno-error=incompatible-pointer-types", "-Wno-error=int-conversion"])
            args = ["make", "-j"+str(min(os.cpu_count() or 2, 6)), "STATIC_LINKING=1", "TARGET=retro.a",
                    "CC=clang "+flags, "CXX=clang++ "+flags, "AR=ar"]
            os.environ.pop("MAKEFLAGS", None)
            os.environ.pop("CARGO_MAKEFLAGS", None)
            objects, libs = recipe(self, src, args)
            install = "@rpath/" + (f"{self.plugin}.framework/{self.plugin}" if self.ios else library.name)
            run(["clang++", *self.flags, "-std=c++17", "-O2", "-fvisibility=hidden",
                 '-DSHINKI_VERSION="'+self.version+'"', "-I"+str(KIT/"Source/FamilyApi/shinki-emu-abi/include"),
                 "-I"+str(BRIDGE), "-I"+str(src/headers), BRIDGE/"bridge.cpp", src/"shinki/producer.cpp",
                 *objects, *libs, "-framework", "Foundation", "-framework", "Security",
                 "-framework", "SystemConfiguration", "-dynamiclib", "-Wl,-dead_strip",
                 "-Wl,-exported_symbol,_shinki_emu_query", "-install_name", install, "-o", library])
        check_image(library, self.target, self.plugin)
        exports = subprocess.check_output(["nm", "-gUj", library], text=True).splitlines()
        require("_shinki_emu_query" in exports, "missing ABI query")
        run(["otool", "-L", library])
        return library

    def report(self, library, files):
        checked_source(self.root, self.repo, self.commit)
        report = dict(plugin_id=self.plugin, target=self.target, artifact_kind="native-shared",
                      native_library=str(library), resources=[], licenses=[])
        for p in KIT.glob("LICENSE*"):
            if p.is_file():
                files["CoreKit-"+p.name] = p.read_bytes()
        for name, data in sorted(files.items()):
            resource = name.startswith("system/")
            name = name.removeprefix("LICENSES/").replace("全体説明.txt", "overview-ja.txt")
            dest = portable(("Resources/" if resource else "licenses/") + name)
            path = self.out / "inputs" / dest
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            report["resources" if resource else "licenses"].append(dict(source=str(path), dest=dest))
        (self.out / "core-build.json").write_bytes(json_bytes(report))
