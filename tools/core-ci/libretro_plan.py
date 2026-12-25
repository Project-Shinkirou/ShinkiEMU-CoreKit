"""One tagged libretro release, with one immutable set of targets."""
import argparse
import re
from pathlib import Path

from stage_core import decode_json, tracked_bytes, require

WEB = "wasm32-unknown-emscripten"
BRANCH = "shinki"
LEGACY_BRANCH = "shinki/release"
TARGETS = {
    "x86_64-pc-windows-msvc": "windows-latest",
    "x86_64-unknown-linux-gnu": "ubuntu-latest",
    "aarch64-linux-android": "android-latest",
    "x86_64-linux-android": "android-latest",
    "aarch64-unknown-linux-ohos": "ohos-latest",
    "x86_64-unknown-linux-ohos": "ohos-latest",
    WEB: "ubuntu-latest",
    "aarch64-apple-darwin": "macos-latest",
    "x86_64-apple-darwin": "macos-latest",
    "aarch64-apple-ios": "ios-latest",
}


def selected(plan, plugin, attribution, tag):
    require(plan["plugin_id"] == plugin and attribution["adapter_branch"] in (BRANCH, LEGACY_BRANCH),
            "wrong libretro producer or release branch")
    require(re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", plan["version"]), "invalid upstream version")
    require(len(plan["targets"]) == len(TARGETS) and set(plan["targets"]) == set(TARGETS),
            "incomplete libretro target plan")
    match = re.fullmatch(re.escape(plan["version"]) + r"-shinki-([1-9][0-9]*)", tag)
    require(match and attribution["release_sequence"] <= int(match[1]) <= 9007199254740991,
            "expected a new <upstream-version>-shinki-<sequence> tag")
    return dict(attribution, release_sequence=int(match[1]))


def read_plan(source, commit):
    return decode_json(tracked_bytes(source, source / ".shinki/libretro.json", commit))


def matrix():
    return [dict(target=t, runner=runner, mode="signed-input" if t.endswith(("-ios", "-ohos")) else "standalone")
            for t, runner in TARGETS.items()]


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for key in ("source", "commit", "plugin", "tag", "target"):
        parser.add_argument("--" + key, required=True)
    args = parser.parse_args()
    root = Path(args.source).resolve()
    plan = read_plan(root, args.commit)
    attribution = decode_json(tracked_bytes(root, root / ".shinki/attribution.json", args.commit))
    selected(plan, args.plugin, attribution, args.tag)
    require(args.target in plan["targets"], "target not in reviewed release plan")
    print(args.plugin, args.tag, args.commit, args.target)
