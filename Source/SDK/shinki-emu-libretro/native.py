"""Native libretro build driver. Engine make rules belong to the producer."""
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
    ar = 'ar'
    cc = "clang"
    cxx = "clang++"

    def __init__(self, target, root, plugin):
        self.root, self.plugin, self.target = root.resolve(), plugin, target
        self.ios = target == "aarch64-apple-ios"
        from libretro_plan import TARGETS, WEB
        require(target in TARGETS and target != WEB, "unsupported native target")
        self.apple = "-apple-" in target
        self.windows = target.endswith("-windows-msvc")
        self.android = target.endswith("-android")
        self.ohos = target.endswith("-ohos")
        self.repo = "https://github.com/Project-Shinkirou/" + plugin
        self.commit = git(root, "rev-parse", "HEAD")
        checked_source(self.root, self.repo, self.commit)
        self.version, self.identity, _ = canonical_version(
            self.root, self.repo, self.commit, plugin, None, self.root / ".shinki/attribution.json")
        self.arch = "arm64" if target.startswith("aarch64") else "x86_64"
        self.flags = ["-fPIC"]
        if self.apple:
            sdk = "iphoneos" if self.ios else "macosx"
            self.sdk = subprocess.check_output(["xcrun", "--sdk", sdk, "--show-sdk-path"], text=True).strip()
            triple = self.arch + ("-apple-ios16.0" if self.ios else "-apple-macos12.0")
            self.flags = ["-target", triple, "-isysroot", self.sdk, "-fPIC"]
        elif self.android or self.ohos:
            if self.android:
                llvm = Path(os.environ["ANDROID_NDK_HOME"]) / "toolchains/llvm/prebuilt/linux-x86_64"
                sysroot = llvm / "sysroot"
                triple = target + "28"
            else:
                sdk = Path(os.environ["OHOS_SDK_NATIVE"])
                llvm, sysroot = sdk / "llvm", sdk / "sysroot"
                triple = target.replace("-unknown", "")
                self.flags += ["-D__OHOS__", "-D__MUSL__", "-D__OHOS_FAMILY__=1"]
            self.cc, self.cxx, self.ar = [str(llvm/"bin"/cmd) for cmd in ("clang","clang++","llvm-ar")]
            self.flags += ["--target="+triple, "--sysroot="+str(sysroot)]
        elif not self.windows:
            self.cc, self.cxx = "gcc", "g++"
        self.out = Path(os.environ["OUT_DIR"]).resolve()
        self.out.mkdir(parents=True, exist_ok=True)

    def build(self, recipe, headers, name):
        suffix = ".dll" if self.windows else ".dylib" if self.apple else ".so"
        library = self.out / (("" if self.windows else "lib") + "shinki_emu_" + name + suffix)
        with tempfile.TemporaryDirectory() as tmp:
            src = Path(tmp) / "src"
            shutil.copytree(self.root, src, symlinks=True, ignore=shutil.ignore_patterns(".git", "out", "target", "__pycache__"))
            os.environ.pop("MAKEFLAGS", None)
            os.environ.pop("CARGO_MAKEFLAGS", None)
            if self.windows:
                recipe(self, src, library)
            else:
                flags = list(self.flags)
                if self.cc != "gcc":
                    flags.extend(["-Wno-error=implicit-function-declaration",
                                  "-Wno-error=incompatible-pointer-types", "-Wno-error=int-conversion"])
                flags = shlex.join(flags)
                args = ["make", "-j"+str(min(os.cpu_count() or 2, 6)), "STATIC_LINKING=1",
                        "TARGET=retro.a", "CC="+self.cc+" "+flags, "CXX="+self.cxx+" "+flags, "AR="+self.ar]
                objects, libs = recipe(self, src, args)
                if self.apple:
                    install = "@rpath/" + (f"{self.plugin}.framework/{self.plugin}" if self.ios else library.name)
                    link = ["-framework","Foundation", "-framework","Security", "-framework","SystemConfiguration",
                            "-dynamiclib", "-Wl,-dead_strip", "-Wl,-exported_symbol,_shinki_emu_query", "-install_name", install]
                else:
                    exports = src / "shinki.exports"
                    exports.write_text("{ global: shinki_emu_query; local: *; };")
                    link = ["-shared", "-Wl,-z,defs", "-Wl,--gc-sections", "-Wl,--version-script="+str(exports),
                            "-Wl,-soname,"+library.name, "-ldl", "-lm"]
                    if self.android or self.ohos:
                        link += ["-static-libstdc++", "-Wl,-z,max-page-size=16384"]
                        if self.android:
                            link += ["-llog", "-landroid"]
                    else:
                        link += ["-pthread"]
                run([self.cxx, *self.flags, "-std=c++17", "-O2", "-fvisibility=hidden",
                     '-DSHINKI_VERSION="'+self.version+'"', "-I"+str(KIT/"Source/FamilyApi/shinki-emu-abi/include"),
                     "-I"+str(BRIDGE), "-I"+str(src/headers), BRIDGE/"bridge.cpp", src/"shinki/producer.cpp",
                     *objects, *libs, *link, "-o", library])
        check_image(library, self.target, self.plugin)
        if self.apple:
            exports = subprocess.check_output(["nm", "-gUj", library], text=True).splitlines()
            require("_shinki_emu_query" in exports, "missing ABI query")
            run(["otool", "-L", library])
        elif not self.windows:
            symbols = subprocess.check_output(["nm", "-D", "--defined-only", library], text=True)
            require("shinki_emu_query" in symbols.split(), "missing ABI query")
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
