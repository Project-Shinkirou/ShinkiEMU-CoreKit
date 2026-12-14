// Native setup for ShinkiEMU. The FFmpeg port owns the static framework list.
use super::{LIBRARIES, apple_sdk_name, is_apple_simulator};
use std::{env, path::PathBuf, process::Command};

pub(super) fn install(os: &str) -> Vec<PathBuf> {
    let target = env::var("TARGET").unwrap();
    let native = shinki_emu_build::vcpkg::install_shared("ffmpeg").expect("install pinned FFmpeg");
    native
        .report("ffmpeg", &target)
        .expect("record FFmpeg inputs");
    if os == "windows" {
        #[cfg(target_env = "msvc")]
        {
            // vcpkg-rs requires this opt-in for dynamic MSVC triplets.
            unsafe { env::set_var("VCPKGRS_DYNAMIC", "1") };
            return vcpkg::Config::new()
                .vcpkg_root(native.install_root)
                .target_triplet(&native.triplet)
                .copy_dlls(false)
                .find_package("ffmpeg")
                .expect("FFmpeg vcpkg manifest output")
                .include_paths;
        }
        #[cfg(not(target_env = "msvc"))]
        panic!("Windows FFmpeg requires an MSVC host");
    }
    let program = native
        .pkg_config_program(&target)
        .expect("target pkg-config");
    shinki_emu_build::configure_pkg_config(&target, &native.pkg_config_dirs(), &program).unwrap();
    for lib in LIBRARIES {
        if lib
            .feature_name()
            .is_none_or(|feature| env::var_os(feature).is_some())
        {
            pkg_config::Config::new()
                .statik(os != "linux" || target.ends_with("ohos"))
                .probe(&format!("lib{}", lib.name))
                .unwrap_or_else(|e| panic!("missing FFmpeg library {}: {e}", lib.name));
        }
    }
    vec![native.prefix.join("include")]
}

pub(super) fn sdk(builder: bindgen::Builder, os: &str) -> bindgen::Builder {
    let target = env::var("TARGET").unwrap();
    if os == "android" {
        let api = env::var("CARGO_NDK_PLATFORM").unwrap_or_else(|_| "28".into());
        let root =
            env::var("CARGO_NDK_SYSROOT_PATH").expect("select the Android SDK with cargo ndk");
        return builder
            .clang_arg(format!("--target={target}{api}"))
            .clang_arg(format!("--sysroot={root}"));
    }
    if target.contains("-apple-") {
        let root = env::var("SDKROOT").unwrap_or_else(|_| {
            let name = apple_sdk_name(os, is_apple_simulator()).expect("Apple SDK name");
            let output = Command::new("xcrun")
                .args(["--sdk", name, "--show-sdk-path"])
                .output()
                .expect("xcrun");
            assert!(output.status.success(), "cannot resolve {name} SDK");
            String::from_utf8(output.stdout).unwrap().trim().into()
        });
        return builder.clang_args(["-isysroot", &root]);
    }
    builder
}
