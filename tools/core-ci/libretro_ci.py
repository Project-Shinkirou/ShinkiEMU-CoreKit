"""Shared .shinki/core-ci.py implementation for native libretro Cargo producers."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", required=True)
    parser.add_argument("--mode", choices=("standalone", "signed-input"), required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    plan = json.loads(Path(".shinki/libretro-apple.json").read_bytes())
    if args.target not in plan["targets"] or (args.mode == "signed-input") != args.target.endswith("-ios"):
        parser.error("target or staging mode differs from the producer plan")
    kit = Path(__file__).resolve().parents[2]
    os.environ["SHINKI_COREKIT_ROOT"] = str(kit)
    os.environ["SHINKI_PYTHON"] = sys.executable
    args.out.mkdir(parents=True, exist_ok=True)
    subprocess.run(["rustup", "target", "add", args.target], check=True)
    with (args.out/"cargo.jsonl").open("wb") as log:
        subprocess.run(["cargo", "build", "--locked", "--release", "--lib", "--target",
                        args.target, "--message-format=json"], stdout=log, check=True)
