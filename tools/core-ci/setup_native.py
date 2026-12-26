"""Configure native cross compilers for the opt-in hosted runner setup."""
import os
from pathlib import Path
import sys

from stage_core import ohos_spec, product_spec


def cross_env(target, sdk, temp, soname=None):
    key = target.replace("-", "_")
    if target.endswith("-android"):
        tools = sdk / "toolchains/llvm/prebuilt/linux-x86_64/bin"
        prefix = target + "28-"
        suffix = ""
        values = {"ANDROID_NDK_HOME": str(sdk), "ANDROID_NDK_ROOT": str(sdk),
                  "SHINKI_EMU_ANDROID_NATIVE_API": "28"}
        flags = "-Clink-arg=-Wl,-z,max-page-size=16384"
    else:
        tools = sdk / "llvm/bin"
        prefix = ""
        suffix = ".exe"
        rsp = temp / "ohos-target.rsp"
        if any(c.isspace() for c in rsp.as_posix()):
            raise ValueError("the OHOS response file path must not contain whitespace")
        triple = target.replace("-unknown-", "-")
        sysroot = (sdk / "sysroot").as_posix()
        rsp.write_text(f'--target={triple}\n"--sysroot={sysroot}"\n', encoding="utf8", newline="\n")
        flags = (f"-Clink-arg=@{rsp.as_posix()} -Clink-arg=-Wl,--no-undefined,-z,max-page-size=4096"
                 f" -Clink-arg=-Wl,-soname,{soname}")
        values = {
            f"CFLAGS_{key}": "@" + rsp.as_posix(),
            f"CXXFLAGS_{key}": "@" + rsp.as_posix(),
            f"CXXSTDLIB_{key}": "c++_shared",
            f"CMAKE_GENERATOR_{key}": "Ninja",
            f"BINDGEN_EXTRA_CLANG_ARGS_{key}": f'--target={triple} --sysroot="{sysroot}"',
        }
    cc = str(tools / (prefix + "clang" + suffix))
    values.update({
        f"CC_{key}": cc,
        f"CXX_{key}": str(tools / (prefix + "clang++" + suffix)),
        f"AR_{key}": str(tools / ("llvm-ar" + suffix)),
        f"CARGO_TARGET_{key.upper()}_LINKER": cc,
        f"CARGO_TARGET_{key.upper()}_RUSTFLAGS": flags,
    })
    return values


def darwin_env(target, temp):
    # Use a target-specific toolchain. Do not redirect Cargo host dependencies.
    arch = {"aarch64-apple-darwin": "arm64", "x86_64-apple-darwin": "x86_64"}[target]
    key = target.replace("-", "_")
    toolchain = temp / f"{target}.cmake"
    toolchain.write_text(
        'set(CMAKE_SYSTEM_NAME Darwin)\n'
        f'set(CMAKE_SYSTEM_PROCESSOR {arch})\n'
        f'set(CMAKE_OSX_ARCHITECTURES {arch} CACHE STRING "Target slice")\n'
        'set(CMAKE_OSX_SYSROOT macosx CACHE STRING "Target SDK")\n',
        encoding="utf8",
    )
    return {
        f"CMAKE_TOOLCHAIN_FILE_{key}": str(toolchain),
        f"CFLAGS_{key}": f"-arch {arch}",
        f"CXXFLAGS_{key}": f"-arch {arch}",
    }


def main():
    target = os.environ["CORE_TARGET"]
    temp = Path(os.environ["RUNNER_TEMP"])
    if target.endswith("-apple-darwin"):
        env = darwin_env(target, temp)
    elif target.endswith("-android"):
        env = cross_env(target, Path(sys.argv[1]), temp)
    else:
        spec = product_spec(Path("producer").resolve(), os.environ["CORE_COMMIT"])
        row = ohos_spec(spec)["targets"][target]
        if not row["workflow"]:
            raise ValueError("OHOS target disabled by the producer")
        sdk = Path(os.environ["OHOS_SDK_NATIVE"])
        env = cross_env(target, sdk, temp, row["soname"])
        with open(os.environ["GITHUB_PATH"], "a", encoding="utf8") as out:
            print(sdk / "build-tools/cmake/bin", file=out)
    with open(os.environ["GITHUB_ENV"], "a", encoding="utf8") as out:
        for name, value in env.items():
            print(f"{name}={value}", file=out)


if __name__ == "__main__":
    main()
