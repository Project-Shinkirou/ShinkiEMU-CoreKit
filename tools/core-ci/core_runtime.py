"""Data-only v2 runtime descriptor validation for CoreKit packagers."""

import re
import unicodedata

SCHEMA_V2 = "shinki.emu.core_package.v2"


def validate_runtime(runtime, target, allowed_targets):
    if type(runtime) is not dict or runtime.keys() != {
        "display_name", "target", "android_context", "implementations"
    }:
        raise ValueError("invalid runtime descriptor fields")
    if type(target) is not str or target not in allowed_targets or runtime["target"] != target:
        raise ValueError("runtime target differs from the build target")
    label = runtime["display_name"]
    if (type(label) is not str or not 1 <= len(label) <= 64 or not label.strip()
            or any(unicodedata.category(c) in ("Cc", "Cs") for c in label)):
        raise ValueError("invalid runtime display name")
    context = runtime["android_context"]
    if context != "optional" and not (context == "required" and target.endswith("-android")):
        raise ValueError("invalid runtime Android context requirement")
    implementations = runtime["implementations"]
    if type(implementations) is not list or not 1 <= len(implementations) <= 128:
        raise ValueError("invalid runtime implementation count")
    previous = ""
    for row in implementations:
        if type(row) is not dict or row.keys() != {"plugin_id", "family_id"}:
            raise ValueError("invalid runtime implementation fields")
        plugin, family = row["plugin_id"], row["family_id"]
        if (type(plugin) is not str or not re.fullmatch(r"[A-Za-z0-9._-]{1,128}", plugin)
                or ".." in plugin or plugin.endswith(".") or plugin <= previous
                or re.fullmatch(r"CON|PRN|AUX|NUL|COM[0-9]|LPT[0-9]", plugin.split('.')[0], re.I)):
            raise ValueError("invalid or unordered runtime plugin ID")
        if type(family) is not str or not re.fullmatch(r"[a-z][a-z0-9-]{0,63}", family):
            raise ValueError("invalid runtime engine family")
        previous = plugin
    return runtime
