from stage_core import (PLATFORMS, SIGNED_RELEASE_PLATFORMS, WEB_TARGETS, decode_json, exact,
                        fields, require, tracked_bytes, tracked_web_target)


def checked_targets(source, commit, plugin, sequence, tag=None, *, upstream=None):
    """Validate the complete, tracked native fork matrix before staging or publishing."""
    require(not (source / ".shinki/libretro-apple.json").exists()
            and not (source / ".shinki/libretro.json").exists(),
            "libretro releases must use the libretro plan")
    plan = fields(decode_json(tracked_bytes(source, source / ".shinki/native-release.json", commit)),
                  "plugin_id tag targets", "native release plan")
    require(plan["plugin_id"] == plugin, "unexpected native producer")
    if plan["tag"].startswith("snapshot-"):
        require(upstream and upstream["ref_kind"] == "branch" and
                plan["tag"] == f"snapshot-{upstream['commit'][:12]}-shinki-{sequence}",
                "snapshot must match the reviewed upstream branch commit and release sequence")
    else:
        exact(r"[0-9]+\.[0-9]+\.[0-9]+-shinki-" + str(sequence), plan["tag"], "allocated release tag")
    require(tag is None or tag == plan["tag"], "unreviewed native release tag")
    targets = plan["targets"]
    require(type(targets) is list and all(type(t) is str for t in targets)
            and len(targets) == len(set(targets))
            and set(targets) <= PLATFORMS.keys() | SIGNED_RELEASE_PLATFORMS.keys() | WEB_TARGETS.keys()
            and set(targets) & SIGNED_RELEASE_PLATFORMS.keys(),
            "expected distinct native targets including a signed host")
    web = tracked_web_target(source, commit)
    require(set(targets) & WEB_TARGETS.keys() == ({web} if web else set()),
            "Web target differs from native release plan")
    return set(targets)
