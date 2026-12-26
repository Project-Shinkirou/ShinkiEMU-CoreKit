#!/usr/bin/env python3
"""Stage a locally built ShinkiEMU ABI-v4 core; requires Python 3.11+."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import tomllib
import zipfile

from core_runtime import SCHEMA_V2, validate_runtime

ABI = "shinki.emu.native.c.v4"
SCHEMA = "shinki.emu.core_package.v1"
STANDALONE = {
    "x86_64-pc-windows-msvc": ".dll",
    "x86_64-unknown-linux-gnu": ".so",
    "aarch64-apple-darwin": ".dylib",
    "x86_64-apple-darwin": ".dylib",
    "aarch64-linux-android": ".so",
    "x86_64-linux-android": ".so",
}
IOS = {"aarch64-apple-ios", "aarch64-apple-ios-sim", "x86_64-apple-ios"}
OHOS = {"aarch64-unknown-linux-ohos", "x86_64-unknown-linux-ohos"}
SIGNED = {**dict.fromkeys(IOS, ".dylib"), **dict.fromkeys(OHOS, ".so")}
WEB_TARGETS = {"wasm32-unknown-unknown": "web-wasm32", "wasm32-unknown-emscripten": "web-wasm32"}
PLATFORMS = {
    "x86_64-pc-windows-msvc": "windows-x86_64",
    "x86_64-unknown-linux-gnu": "linux-x86_64",
    "aarch64-apple-darwin": "macos-aarch64",
    "x86_64-apple-darwin": "macos-x86_64",
    "aarch64-linux-android": "android-aarch64",
    "x86_64-linux-android": "android-x86_64",
}
SIGNED_RELEASE_PLATFORMS = {
    "aarch64-apple-ios": "ios-aarch64",
    "aarch64-unknown-linux-ohos": "ohos-aarch64",
    "x86_64-unknown-linux-ohos": "ohos-x86_64",
}
# Public platform libraries are provided by the device, not redistributed.
ANDROID_SYSTEM = frozenset("""
    libc.so libm.so libdl.so liblog.so libandroid.so libEGL.so libGLESv1_CM.so
    libGLESv2.so libGLESv3.so libvulkan.so libaaudio.so libcamera2ndk.so
    libOpenSLES.so libmediandk.so libnativewindow.so libz.so libjnigraphics.so libsync.so
""".split())
OHOS_SYSTEM = frozenset("""
    libc.so libace_napi.z.so libace_ndk.z.so libnative_window.so libnative_buffer.so
    libnative_vsync.so libohaudio.so libhilog_ndk.z.so libtime_service_ndk.so
    librawfile.z.so libEGL.so libGLESv3.so libz.so
""".split())
COMMIT = r"[0-9a-f]{40}"
DIGEST = r"[0-9a-f]{64}"
REPO_PART = r"[A-Za-z0-9._-]{1,100}"
PLUGIN_ID = r"[A-Za-z0-9_][A-Za-z0-9._-]{0,127}"
CARGO_PACKAGE = r"[A-Za-z0-9_][A-Za-z0-9_-]{0,127}"
CORE_PREFIXES = ("shinki_emu_", "libshinki_emu_")
PRODUCT_COMMIT = "source-commit.txt"
MAX_MANIFEST = 1024 * 1024
MAX_ARCHIVE = 512 * 1024 * 1024
MAX_EXTRACTED = 2 * 1024 * 1024 * 1024
MAX_ENTRIES = 8192


def write_release_zip(directory, output, manifest, manifest_bytes, origin, report, closure):
    """Write the catalog ZIP and receipt for an already checked payload."""
    target = origin["target"]
    platform = (PLATFORMS | WEB_TARGETS | SIGNED_RELEASE_PLATFORMS)[target]
    plugin = manifest["plugin_id"]
    version = manifest["version"]
    slug = plugin.lower().replace(".", "-").replace("_", "-")
    name = f"shinki-emu-core-{slug}-{version}-{platform}.zip"
    archive = output / name
    names = sorted(["core.json", *(file["path"] for file in manifest["files"])])
    require(sum((directory / name).stat().st_size for name in names) <= MAX_EXTRACTED,
            "package exceeds extraction bounds")
    with zipfile.ZipFile(archive, "x", compression=zipfile.ZIP_DEFLATED, allowZip64=False) as zip_file:
        for member in names:
            if target in WEB_TARGETS:
                # Bind reproducibility to package bytes irrespective of runner filesystem mtimes.
                info = zipfile.ZipInfo(member)
                info.create_system = 3
                info.external_attr = 0o100644 << 16
                # Manager bounds every Web member by the archive length.
                info.compress_type = zipfile.ZIP_STORED
                with zip_file.open(info, "w") as dest, (directory / member).open("rb") as src:
                    shutil.copyfileobj(src, dest)
            else:
                zip_file.write(directory / member, member)
    size = archive.stat().st_size
    require(size <= MAX_ARCHIVE, "ZIP exceeds catalog package bounds")
    (output / "core.json").write_bytes(manifest_bytes)
    receipt = {**origin, "plugin_id": plugin, "version": version,
               "core_build_sha256": digest(report), "closure_sha256": digest(closure),
               "archive": {"name": name, "size": size, "sha256": digest(archive)}}
    (output / "receipt.json").write_bytes(json_bytes(receipt))


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fields(value, names, label):
    require(type(value) is dict and value.keys() == set(names.split()), f"invalid {label} fields")
    return value


def exact(pattern, value, label):
    require(isinstance(value, str) and re.fullmatch(pattern, value) is not None, f"invalid {label}: {value!r}")
    return value


def plain(path, *, file=False):
    require(path.is_absolute() and ".." not in path.parts, f"expected absolute path: {path}")
    for part in (path, *path.parents):
        info = part.lstat()
        require(not getattr(info, "st_file_attributes", 0) & 0x400 and
                (stat.S_ISDIR(info.st_mode) or stat.S_ISREG(info.st_mode)), f"linked or special input: {part}")
    require(not file or path.is_file(), f"expected regular file: {path}")
    return path


def portable(name):
    require(isinstance(name, str) and 0 < len(name) <= 512, f"invalid package path: {name!r}")
    for part in name.split("/"):
        require(re.fullmatch(r"[A-Za-z0-9_][\x20-\x7e]*", part) is not None and
                not any(c in part for c in '\\:<>|?*"') and not part.endswith((".", " ")) and
                not re.fullmatch(r"CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9]", part.split(".")[0].rstrip().upper()),
                f"unsafe package path: {name}")
    return name


def runtime_name(name):
    name = name.lower()
    return name.endswith((".dll", ".pyd", ".dylib", ".so")) or ".so." in name


def decode_json(data):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, f"duplicate JSON field: {key}")
            result[key] = value
        return result

    return json.loads(data, object_pairs_hook=unique)


def json_doc(path):
    return decode_json(plain(path, file=True).read_bytes())


def json_bytes(value):
    return (json.dumps(value, indent=2, ensure_ascii=True) + "\n").encode("ascii")


def digest(path):
    with plain(path, file=True).open("rb") as file:
        return hashlib.file_digest(file, "sha256").hexdigest()


def git(source, *args):
    return subprocess.check_output(["git", "-C", str(source), *args], text=True).strip()


def repo_parts(value):
    exact(rf"https://github\.com/{REPO_PART}/{REPO_PART}", value, "repository")
    owner, name = value.removeprefix("https://github.com/").split("/")
    require(owner not in {".", ".."} and name not in {".", ".."} and not name.lower().endswith(".git"),
            "invalid GitHub repository slug")
    return owner, name


def checked_source(source, repo, commit):
    owner, _ = repo_parts(repo)
    require(owner == "Project-Shinkirou", "checkout must come from Project-Shinkirou")
    exact(COMMIT, commit, "checkout commit")
    plain(source)
    require(Path(git(source, "rev-parse", "--show-toplevel")).resolve() == source.resolve(),
            "--source must be the Git checkout root")
    require(git(source, "remote", "get-url", "origin").removesuffix(".git").lower() == repo.lower(),
            "checkout origin differs from the designated repository")
    require(git(source, "rev-parse", "HEAD") == commit, "checkout HEAD differs from the exact commit")
    require(not git(source, "status", "--porcelain", "--untracked-files=no", "--ignore-submodules=none"),
            "checkout has tracked changes")


def tracked_bytes(source, path, commit):
    relative = plain(path, file=True).relative_to(source).as_posix()
    return subprocess.check_output(["git", "-C", str(source), "cat-file", "blob", f"{commit}:{relative}"])


def _runtime_source(source, commit, relative):
    mode = git(source, "ls-tree", commit, "--", relative)
    if not mode:
        require(not (source / relative).exists(), "untracked runtime descriptor")
        return None
    require(mode.startswith("100644 blob ") or mode.startswith("100755 blob "),
            "runtime descriptor must be a tracked regular file")
    raw = tracked_bytes(source, source / relative, commit)
    require(len(raw) <= MAX_MANIFEST, "runtime descriptor exceeds manifest bounds")
    return fields(decode_json(raw), "display_name android_context implementations", "runtime source")


def _expand_runtime(spec, target):
    fields(spec, "display_name android_context implementations", "runtime source")
    context = spec["android_context"]
    if isinstance(context, dict):
        for row, value in context.items():
            require(row in STANDALONE and row.endswith("-android") and
                    value in ("optional", "required"), "invalid target-specific Android context")
        if target.endswith("-android"):
            require(target in context, "runtime source does not declare context for this Android target")
        context = context.get(target, "optional")
    else:
        require(context in ("optional", "required"), "invalid Android context requirement")
        if not target.endswith("-android"):
            context = "optional"
    return validate_runtime({**spec, "target": target, "android_context": context},
                            target, STANDALONE.keys() | SIGNED.keys() | WEB_TARGETS.keys())


def web_runtime_subset(native_spec: dict, web_spec: dict) -> dict:
    """Validate raw producer records before the Android policy is normalized."""
    for spec in (native_spec, web_spec):
        _expand_runtime(spec, "wasm32-unknown-emscripten")
    require(all(web_spec[key] == native_spec[key] for key in ("display_name", "android_context")),
            "Web runtime must preserve native display name and Android policy")
    native = native_spec["implementations"]
    web = web_spec["implementations"]
    # validate_runtime already enforces nonempty, ordered, unique plugin IDs.
    require(len(web) < len(native) and all(row in native for row in web),
            "Web implementations must be a strict subset of native plugin and family pairs")
    return web_spec


def tracked_web_target(source, commit):
    """Return the single target explicitly opted into by the producer, if any."""
    path = source / ".shinki/web-target.json"
    if not path.exists():
        require(not (source / ".shinki/web-runtime.json").exists(),
                "Web runtime requires a tracked Web target")
        return None
    plan = decode_json(tracked_bytes(source, path, commit))
    require(type(plan) is dict and type(plan.get("target")) is str and plan["target"] in WEB_TARGETS,
            "invalid Web target")
    return plan["target"]


def tracked_runtime(source, commit, target):
    spec = _runtime_source(source, commit, ".shinki/runtime.json")
    if target in WEB_TARGETS:
        web = _runtime_source(source, commit, ".shinki/web-runtime.json")
        if web is not None:
            require(spec is not None and tracked_web_target(source, commit) == target,
                    "Web subset requires the native runtime and matching Web target")
            spec = web_runtime_subset(spec, web)
    return _expand_runtime(spec, target) if spec is not None else None


def check_web_implementations(spec, runtime):
    implementations = runtime["implementations"]
    if "implementations" in spec:
        require(spec["implementations"] == implementations,
                "Web implementations differ from the runtime")
    elif "family_id" in spec:
        require({"family_id": spec["family_id"], "plugin_id": spec["plugin_id"]} in implementations,
                "Web family missing in runtime")
    else:
        # Older single-plugin packages only record their container ID.
        require(len(implementations) == 1 and implementations[0]["plugin_id"] == spec["plugin_id"],
                "Web descriptor must identify its implementations")


def product_owner(repo, plugin_id):
    _, name = repo_parts(repo)
    require(name.startswith("shinki-emu-") and
            plugin_id == f"shinki.emu.{name.removeprefix('shinki-emu-')}",
            "product plugin does not match the designated repository")


def fork_owner(repo, plugin_id):
    if plugin_id == "crysirror-nightly":
        require(repo == "https://github.com/Project-Shinkirou/CrySirror",
                "nightly producer must be the CrySirror fork")
        return
    _, name = repo_parts(repo)
    # Legacy package IDs survive repository migrations. Never normalize arbitrary owners.
    if name == "xsystem35-sdl2" or plugin_id == "shinki-emu-xsystem35":
        require(repo == "https://github.com/Project-Shinkirou/xsystem35-sdl2"
                and plugin_id == "shinki-emu-xsystem35", "unexpected System 3.5 owner or plugin")
        return
    expected = {"shinki-leaf": "whitealbum2-Android", "OnscripterYuri": "onscripter-yuri"}.get(name, name)
    if plugin_id == "onscripter-yuri":
        require(repo == "https://github.com/Project-Shinkirou/OnscripterYuri", "unexpected ONScripter owner")
    require(not name.startswith("shinki-emu-") and plugin_id == expected,
            "fork plugin does not match the designated repository")


def product_spec(source, commit):
    spec = tomllib.loads(tracked_bytes(source, source / ".shinki/core.toml", commit).decode("utf-8"))
    fields(spec, "repo plugin_id ohos" if "ohos" in spec else "repo plugin_id", "producer specification")
    portable(exact(PLUGIN_ID, spec["plugin_id"], "plugin ID"))
    product_owner(spec["repo"], spec["plugin_id"])
    return spec


def ohos_spec(spec):
    ohos = fields(spec.get("ohos"), "producer library_package targets", "OpenHarmony producer specification")
    for name in ("producer", "library_package"):
        exact(CARGO_PACKAGE, ohos[name], name)
    targets = ohos["targets"]
    require(type(targets) is dict and targets and targets.keys() <= OHOS,
            "invalid OpenHarmony targets in producer specification")
    for target, row in targets.items():
        fields(row, "soname workflow", f"{target} row")
        exact(r"lib[A-Za-z0-9_][A-Za-z0-9_.+-]{0,126}\.so", row["soname"], "OpenHarmony SONAME")
        require(type(row["workflow"]) is bool, f"{target} workflow must be a boolean")
    require(sum(row["workflow"] for row in targets.values()) <= 1,
            "producer specification must designate at most one OpenHarmony workflow target")
    return ohos


def product_version(version):
    n = r"(?:0|[1-9][0-9]*)"
    pre = rf"(?:{n}|[0-9]*[A-Za-z-][A-Za-z0-9-]*)"
    exact(rf"{n}\.{n}\.{n}(?:-{pre}(?:\.{pre})*)?(?:\+[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)*)?",
          version, "product SemVer")
    require(len(version) <= 64 and version != "0.0.0-local", "expected a real product version")
    return version


def fork_version(repo, commit, attribution):
    fields(attribution, "adapter_branch release_sequence upstream_identity", "attribution")
    upstream = fields(attribution["upstream_identity"], "repo ref_kind ref_name commit", "upstream identity")
    require(repo_parts(upstream["repo"])[0].lower() != "project-shinkirou", "upstream cannot be the adapter org")
    require(upstream["ref_kind"] in ("tag", "branch"), "invalid upstream ref kind")
    exact(COMMIT, upstream["commit"], "upstream commit")
    branch = attribution["adapter_branch"]
    for ref in (upstream["ref_name"], branch):
        exact(r"[A-Za-z0-9._+/-]{1,256}", ref, "Git ref")
        require(".." not in ref and not ref.endswith(".") and
                all(x and not x.startswith(".") and not x.endswith(".lock") for x in ref.split("/")),
                f"invalid Git ref: {ref}")
    sequence = attribution["release_sequence"]
    require(type(sequence) is int and 1 <= sequence <= 9_007_199_254_740_991,
            "release_sequence must come from the reviewed allocation")
    # Matches CoreIdentity::version; changing field order changes the public version.
    entries = (upstream["repo"], upstream["ref_kind"], upstream["ref_name"], upstream["commit"],
               repo, branch, commit, str(sequence))
    identity_hash = hashlib.sha256(("\n".join(entries) + "\n").encode("ascii")).hexdigest()
    readable = re.sub(r"[^a-z0-9]", "-", upstream["ref_name"][:16].lower())
    identity = {"upstream": upstream, "adapter": {"repo": repo, "branch": branch, "commit": commit},
                "release_sequence": sequence}
    return f"{upstream['ref_kind']}-{readable}-{identity_hash}", identity


def canonical_version(source, repo, commit, plugin_id, version, attribution, *, release_tag=None):
    require((version is None) != (attribution is None), "supply exactly one of --version and --attribution")
    if version is not None:
        spec = product_spec(source, commit)
        require((repo, plugin_id) == (spec["repo"], spec["plugin_id"]),
                "product identity differs from the tracked producer specification")
        return product_version(version), None, spec
    fork_owner(repo, plugin_id)
    allocation = decode_json(tracked_bytes(source, attribution, commit))
    if (source / ".shinki/libretro.json").exists():
        from libretro_plan import read_plan, selected
        plan = read_plan(source, commit)
        tag = release_tag or os.environ.get("SHINKI_RELEASE_TAG") or f"{plan['version']}-shinki-{allocation['release_sequence']}"
        allocation = selected(plan, plugin_id, allocation, tag)
    version, identity = fork_version(repo, commit, allocation)
    return version, identity, None


def package_name(package_id):
    # Cargo package ID specs: path+file:///.../crate#version or #package@version.
    from urllib.parse import unquote, urlsplit
    base, sep, fragment = package_id.rpartition("#")
    require(sep, f"unexpected Cargo package ID: {package_id}")
    if "@" in fragment:
        return fragment.rsplit("@", 1)[0]
    return unquote(urlsplit(base).path.rstrip("/").rsplit("/", 1)[-1])


def cargo_outputs(args, source, extension):
    packages = {}
    artifacts = []
    runs = []
    finished = []
    with plain(args.cargo_messages.absolute(), file=True).open(encoding="utf-8") as log:
        for line in log:
            item = decode_json(line)
            reason = item["reason"]
            if reason == "build-finished":
                finished.append(item["success"])
            elif reason == "compiler-artifact":
                package = item["package_id"]
                manifest = Path(item["manifest_path"])
                if manifest.is_absolute() and manifest.resolve().is_relative_to(source.resolve()):
                    packages.setdefault(package_name(package), set()).add(package)
                    artifacts.append(item)
            elif reason == "build-script-executed":
                runs.append(item)
    require(len(finished) == 1 and finished[0] is True, "expected one successful Cargo build/rustc JSON stream")
    producer = packages.get(args.producer, set())
    require(len(producer) == 1, f"missing or ambiguous checkout Cargo package: {args.producer}")
    core_reports = []
    native_reports = set()
    for item in runs:
        out = Path(item["out_dir"])
        if item["package_id"] in producer and (out / "core-build.json").is_file():
            core_reports.append(out / "core-build.json")
        if (out / "native-inputs.json").is_file():
            native_reports.add(out / "native-inputs.json")
    require(len(core_reports) == 1, "expected one producer-emitted core-build.json in Cargo OUT_DIR")
    report = fields(json_doc(core_reports[0]), "plugin_id target artifact_kind native_library resources licenses",
                    "core-build.json")
    require(report["target"] == args.target and report["plugin_id"] == args.plugin_id,
            "core-build.json target/plugin differs from the requested core")
    kind = report["artifact_kind"]
    native = report["native_library"]
    if kind == "native-shared":
        library = plain(Path(native), file=True)
    else:
        if kind == "native-static" and args.mode == "signed-input" and args.target in IOS:
            static = plain(Path(native), file=True)
            require(static.suffix in {".a", ".lib"}, "native-static report must point to an archive")
            with static.open("rb") as file:
                require(file.read(8) == b"!<arch>\n", "native-static report does not point to a regular archive")
        else:
            require(kind == "rust-cdylib" and native is None, "artifact kind cannot produce this package")
        package = args.library_package or args.producer
        selected = packages.get(package, set())
        require(len(selected) == 1, f"missing or ambiguous checkout cdylib package: {package}")
        libraries = {Path(path) for item in artifacts if item["package_id"] in selected and
                     "cdylib" in item["target"]["crate_types"] for path in item["filenames"]
                     if Path(path).suffix.lower() == extension}
        require(len(libraries) == 1, f"Cargo did not emit exactly one {extension} cdylib for {package}")
        library = plain(libraries.pop(), file=True)
    return core_reports[0], report, library, sorted(native_reports)


def check_image(library, target, plugin_id):
    arm = target.startswith("aarch64-")
    with library.open("rb") as file:
        head = file.read(64)
        if target.endswith("-windows-msvc"):
            require(len(head) == 64 and head[:2] == b"MZ", "expected a PE DLL")
            file.seek(int.from_bytes(head[60:64], "little"))
            pe = file.read(26)
            require(len(pe) == 26 and pe[:6] == b"PE\0\0\x64\x86" and pe[23] & 0x20
                    and pe[24:] == b"\x0b\x02", "expected a PE32+ x86_64 DLL")
        elif "-apple-" in target:
            require(len(head) == 64 and head[:4] == b"\xcf\xfa\xed\xfe", "expected a thin Mach-O64 dylib")
            cpu, _, filetype = struct.unpack_from("<III", head, 4)
            require(cpu == (0x0100000C if arm else 0x01000007) and filetype == 6,
                    "Mach-O architecture or file type does not match target")
        else:
            require(len(head) == 64 and head[:7] == b"\x7fELF\x02\x01\x01", "expected a little-endian ELF64 DSO")
            require(struct.unpack_from("<HH", head, 16) == (3, 183 if arm else 62),
                    "ELF architecture or file type does not match target")
    if target in IOS:
        # Same framework install name and platform policy as the app composer.
        install_name = f"@rpath/{plugin_id}.framework/{plugin_id}"
        load = subprocess.check_output(["otool", "-l", str(library)], text=True)
        platform = r"(?:IOS|2)" if target == "aarch64-apple-ios" else r"(?:IOSSIMULATOR|7)"
        versions = re.findall(r"^\s*platform\s+(\S+)\s*\n\s*minos\s+([0-9.]+)", load, re.MULTILINE)
        require(len(versions) == 1 and re.fullmatch(platform, versions[0][0]) and
                tuple(map(int, (versions[0][1] + ".0.0").split(".")[:3])) <= (16, 0, 0),
                "iOS library does not match the platform or deployment target")
        dylibs = subprocess.check_output(["otool", "-L", str(library)], text=True).splitlines()[1:]
        names = [line.strip().split(" (compatibility version", 1)[0] for line in dylibs]
        require(names and names[0] == install_name, f"iOS library must use install name {install_name}")
        require(all(name.startswith(("/usr/lib/", "/System/Library/Frameworks/")) for name in names[1:]),
                "iOS library has loose private dependencies")
        exports = subprocess.check_output(["nm", "-gUj", str(library)], text=True).splitlines()
        require("_shinki_emu_query" in exports, "iOS library must export shinki_emu_query")


def entries(asset, prefix):
    fields(asset, "source dest", "build asset")
    source = plain(Path(asset["source"]))
    dest = portable(asset["dest"])
    require(dest.startswith(prefix + "/") or (dest == prefix and source.is_dir()), f"invalid {prefix} asset: {dest}")
    if not source.is_dir():
        yield source, dest
        return
    paths = []
    for directory, subdirs, files in os.walk(source, onerror=lambda error: (_ for _ in ()).throw(error)):
        current = Path(directory)
        for subdir in subdirs:
            plain(current / subdir)
        for name in files:
            path = plain(current / name, file=True)
            paths.append((path, portable(f"{dest}/{path.relative_to(source).as_posix()}")))
    require(paths, f"empty asset directory: {source}")
    yield from sorted(paths, key=lambda entry: entry[1])


def collect(args, report, library, native_reports):
    closure_path = args.closure.absolute()
    closure = fields(json_doc(closure_path), "target library runtime resources licenses", "target closure")
    require(closure["target"] == args.target, "target closure does not match Cargo target")
    lib = fields(closure["library"], "source sha256", "closure library")
    require(plain(Path(lib["source"]), file=True).samefile(library), "closure was resolved for a different library")
    result = {}
    directories = {}
    has_license = False

    system = (ANDROID_SYSTEM if args.target.endswith("-linux-android") else
              OHOS_SYSTEM if args.target.endswith("-linux-ohos") else ())

    def add(path, name, expected=None):
        nonlocal has_license
        portable(name)
        key = name.lower()
        root = key.split("/", 1)[0]
        require(root not in {"origin.json", "core.json", PRODUCT_COMMIT}, f"reserved package path: {name}")
        require(not (args.target.endswith("-linux-android") and
                     key.split("/")[:2] == ["resources", "android-host"]), "APK host assets require separate staging")
        require(name.rsplit("/", 1)[-1] not in system, f"package would ship a device system library: {name}")
        require(args.target not in IOS or name == library.name or not runtime_name(name),
                f"iOS input contains an independently loadable runtime: {name}")
        require(key not in directories, f"file/directory collision: {name}")
        parts = name.split("/")
        for i in range(1, len(parts)):
            parent = "/".join(parts[:i])
            require(parent.lower() not in result and directories.setdefault(parent.lower(), parent) == parent,
                    f"package directory spelling collision: {parent}")
        if key in result:
            existing, spelling, old_hash = result[key]
            require(name == spelling and path.samefile(existing) and
                    (expected is None or old_hash in (None, expected)), f"conflicting package entry: {name}")
            expected = old_hash or expected
        result[key] = (path, name, expected)
        has_license |= name.startswith("licenses/")

    add(library, library.name, exact(DIGEST, lib["sha256"], "library SHA-256"))
    for asset in closure["runtime"]:
        fields(asset, "source dest sha256", "runtime entry")
        name = portable(asset["dest"])
        require("/" not in name and runtime_name(name) and not name.lower().startswith(CORE_PREFIXES),
                f"invalid runtime dependency basename: {name}")
        require(args.target not in IOS, "iOS inputs must already be linked; loose runtime libraries are unsupported")
        add(plain(Path(asset["source"]), file=True), name, exact(DIGEST, asset["sha256"], "runtime SHA-256"))
    for key, prefix in (("resources", "Resources"), ("licenses", "licenses")):
        for asset in report[key]:
            for path, name in entries(asset, prefix):
                add(path, name)
        for asset in closure[key]:
            fields(asset, "source dest sha256", "closure asset")
            name = portable(asset["dest"])
            require(name.startswith(prefix + "/"), f"invalid {prefix} closure asset: {name}")
            add(plain(Path(asset["source"]), file=True), name, exact(DIGEST, asset["sha256"], "asset SHA-256"))
    # CoreKit's native-inputs.json lists candidates, not an import resolution.
    # Require its notices and signed-input package files in the staged payload.
    for path in native_reports:
        native = fields(json_doc(path), "runtime licenses package_files ndk_openmp", "native-inputs.json")
        required = [(asset, "licenses") for asset in native["licenses"]]
        if args.mode == "signed-input":
            required.extend((asset, "Resources") for asset in native["package_files"])
        for asset, prefix in required:
            for source, name in entries(asset, prefix):
                item = result.get(name.lower())
                require(item is not None and item[1] == name and item[0].samefile(source),
                        f"closure omitted Cargo native input: {name}")
    require(has_license, "core package requires license files")
    for notice in ("licenses/rust-licenses.html", "licenses/pinned-sources.txt"):
        item = result.get(notice)
        require(item is not None and item[2] is not None and item[0].stat().st_size > 0,
                f"closure omitted Rust redistribution evidence: {notice}")
    if args.target.endswith("-linux-android"):
        for notice in ("NOTICE", "NOTICE.toolchain"):
            name = f"licenses/android-ndk/{notice}"
            item = result.get(name.lower())
            require(item is not None and item[1] == name and item[2] is not None and item[0].stat().st_size > 0,
                    f"closure omitted Android NDK {notice}")
    return sorted(result.values(), key=lambda entry: entry[1])


def sign_macos(path):
    if path.suffix.lower() == ".dylib":
        subprocess.run(["install_name_tool", "-id", f"@rpath/{path.name}", str(path)], check=True)
    subprocess.run(["codesign", "--force", "--sign", "-", str(path)], check=True)
    subprocess.run(["codesign", "--verify", "--strict", str(path)], check=True)


def stage(args):
    source = args.source.absolute()
    exact(PLUGIN_ID, args.plugin_id, "plugin ID")
    portable(args.plugin_id)
    allowed = STANDALONE if args.mode == "standalone" else SIGNED
    require(args.target in allowed, f"{args.target} is not a {args.mode} target")
    checked_source(source, args.repo, args.commit)
    runtime = tracked_runtime(source, args.commit, args.target)
    attribution = args.attribution.absolute() if args.attribution is not None else None
    version, identity, spec = canonical_version(source, args.repo, args.commit, args.plugin_id,
                                                args.version, attribution)
    if args.target in OHOS and spec is not None:
        ohos = ohos_spec(spec)
        require(args.target in ohos["targets"] and args.producer == ohos["producer"] and
                (args.library_package or args.producer) == ohos["library_package"],
                "OpenHarmony build differs from the tracked producer specification")
    report_path, report, library, native_reports = cargo_outputs(args, source, allowed[args.target])
    require(library.suffix.lower() == allowed[args.target] and library.name.lower().startswith(CORE_PREFIXES),
            f"invalid native core basename for {args.target}: {library.name}")
    check_image(library, args.target, args.plugin_id)
    payload = collect(args, report, library, native_reports)
    out = args.output.absolute()
    plain(out.parent)
    require(not out.exists() and not out.is_symlink(), f"output must be new: {out}")
    with tempfile.TemporaryDirectory(prefix=".core-stage-", dir=out.parent) as temp:
        scratch = Path(temp)
        stage_dir = scratch / "output"
        stage_dir.mkdir()
        if args.mode == "standalone":
            directory = scratch / "payload"
        else:
            directory = stage_dir / args.target / args.plugin_id
        directory.mkdir(parents=True)
        files = []
        for path, name, expected in payload:
            staged = directory / name
            staged.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, staged)
            hashed = digest(staged)
            require(expected is None or hashed == expected, f"closure SHA-256 mismatch: {name}")
            if args.mode == "standalone" and args.target.endswith("-apple-darwin") and runtime_name(name):
                sign_macos(staged)
                hashed = digest(staged)
            files.append({"path": name, "sha256": hashed})
        if identity is None:
            commit_bytes = args.commit.encode("ascii")
            (directory / PRODUCT_COMMIT).write_bytes(commit_bytes)
            files.append({"path": PRODUCT_COMMIT, "sha256": hashlib.sha256(commit_bytes).hexdigest()})
        manifest = {"schema": SCHEMA, "plugin_id": args.plugin_id, "library": library.name,
                    "version": version, "abi": ABI, "files": sorted(files, key=lambda file: file["path"])}
        if identity is not None:
            manifest["identity"] = identity
        if runtime is not None:
            manifest.update(schema=SCHEMA_V2, runtime=runtime)
        manifest_bytes = json_bytes(manifest)
        require(len(manifest_bytes) <= MAX_MANIFEST and len(files) + 1 <= MAX_ENTRIES, "manifest exceeds package bounds")
        (directory / "core.json").write_bytes(manifest_bytes)
        origin = {"repo": args.repo, "commit": args.commit, "target": args.target,
                  "manifest_sha256": hashlib.sha256(manifest_bytes).hexdigest()}
        if args.mode == "signed-input":
            (directory / "origin.json").write_bytes(json_bytes(origin))
        else:
            write_release_zip(directory, stage_dir, manifest, manifest_bytes, origin,
                              report_path, args.closure.absolute())
        # Reserve the destination only once the entire artifact is assembled.
        out.mkdir()
        for item in stage_dir.iterdir():
            item.rename(out / item.name)
    print(out)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("source", "cargo-messages", "closure", "output"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    for name in ("repo", "commit", "plugin-id", "producer", "target"):
        parser.add_argument(f"--{name}", required=True)
    parser.add_argument("--mode", choices=("standalone", "signed-input"), required=True)
    parser.add_argument("--library-package")
    parser.add_argument("--attribution", type=Path)
    parser.add_argument("--version")
    try:
        stage(parser.parse_args())
    except (OSError, ValueError, KeyError, TypeError, subprocess.CalledProcessError, zipfile.LargeZipFile) as error:
        print(f"stage_core: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
