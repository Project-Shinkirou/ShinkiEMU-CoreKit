use crate::{binary, cargo::Build, package::{self, Asset}};
use anyhow::{Context, Result, bail, ensure};
use shinki_emu_build::ohos::Target as OhosTarget;
use std::{
    collections::{BTreeMap, BTreeSet},
    env, fs,
    path::PathBuf,
    process::Command,
};

pub(crate) struct Native {
    pub runtime: Vec<Asset>,
    pub resources: Vec<Asset>,
    pub licenses: Vec<Asset>,
}

pub(crate) fn collect(build: &Build, target: &str, signed_input: bool, ios: bool) -> Result<Native> {
    let dir = build.library.parent().context("core library directory")?;
    let mut search = BTreeSet::from([dir.to_owned()]);
    let mut roots = BTreeSet::from([build.library.clone()]);
    let mut runtime = BTreeMap::new();
    let mut resources = BTreeMap::new();
    let mut licenses = BTreeMap::new();
    let mut packaged_libraries = BTreeSet::new();

    for asset in &build.manifest.resources {
        for (source, dest) in package::asset_entries(asset, "Resources")? {
            insert(&mut resources, Asset::new(source, dest)?)?;
        }
    }
    for asset in &build.manifest.licenses {
        for (source, dest) in package::asset_entries(asset, "licenses")? {
            insert(&mut licenses, Asset::new(source, dest)?)?;
        }
    }

    for input in &build.native {
        for runtime in &input.runtime {
            search.insert(runtime.parent().context("native runtime directory")?.to_owned());
        }
        for notice in &input.licenses {
            for (source, dest) in package::asset_entries(notice, "licenses")? {
                insert(&mut licenses, Asset::new(source, dest)?)?;
            }
        }
        if signed_input {
            for asset in &input.package_files {
                for (source, dest) in package::asset_entries(asset, "Resources")? {
                    insert(&mut resources, Asset::new(source, dest)?)?;
                }
            }
        }
    }
    add_platform_inputs(build, target, &mut search, &mut licenses)?;
    if let Some(native) = &build.manifest.native_library {
        let dir = native.parent().context("native producer directory")?;
        search.insert(dir.to_owned());
        search.insert(dir.join("lib"));
    }

    // A declared CMake install directory also owns modules loaded by name
    // rather than by a platform import table (e.g. ANGLE's DLLs).
    if build.manifest.artifact_kind == "native-shared" {
        for item in fs::read_dir(dir)? {
            let item = item?;
            let path = item.path();
            if path == build.library || !path.is_file() {
                continue;
            }
            let name = item.file_name().into_string().map_err(|_| anyhow::anyhow!("non-UTF-8 native filename"))?;
            if !is_runtime(&name) {
                continue;
            }
            if target == "x86_64-unknown-linux-gnu" && binary::system(soname(&name), target) {
                continue;
            }
            ensure!(!binary::system(&name, target), "native build directory includes a system library: {name}");
            let source = binary::runtime_source(&path, dir, target)?;
            roots.insert(source.clone());
            insert(&mut runtime, Asset::new(source, name)?)?;
        }
    }

    // Manifest resources may include additional runtime images. They keep their
    // declared destinations and their own imports participate in resolution.
    for asset in resources.values().filter(|asset| is_runtime(&asset.dest)) {
        packaged_libraries.insert(asset.source.clone());
        roots.insert(asset.source.clone());
    }
    for path in &roots {
        search.insert(path.parent().context("runtime image directory")?.to_owned());
    }
    let search: Vec<_> = search.into_iter().collect();
    for root in roots {
        // A macOS bundle can be opened explicitly, but not linked as a dylib.
        let allow_bundle = root != build.library && packaged_libraries.contains(&root);
        for (source, dest) in binary::closure(&root, &search, target, allow_bundle)? {
            if source == build.library || target.contains("apple") && packaged_libraries.contains(&source) {
                continue;
            }
            let key = dest.to_ascii_lowercase();
            if let Some(previous) = runtime.get(&key)
                && previous.source == source && previous.dest == dest
            {
                continue;
            }
            insert(&mut runtime, Asset::new(source, dest)?)?;
        }
    }
    ensure!(!ios || runtime.is_empty() && packaged_libraries.is_empty(), "iOS framework inputs must be statically closed; loose runtime libraries are unsupported");
    Ok(Native {
        runtime: runtime.into_values().collect(),
        resources: resources.into_values().collect(),
        licenses: licenses.into_values().collect(),
    })
}

fn insert(entries: &mut BTreeMap<String, Asset>, asset: Asset) -> Result<()> {
    let key = asset.dest.to_ascii_lowercase();
    match entries.entry(key) {
        std::collections::btree_map::Entry::Vacant(entry) => { entry.insert(asset); }
        std::collections::btree_map::Entry::Occupied(entry) => {
            let previous = entry.get();
            ensure!(previous.dest == asset.dest && previous.sha256 == asset.sha256, "conflicting package input {}", asset.dest);
            // Notices/resources must be traceable to the reported file path,
            // not a coincidentally identical file from a different producer.
            ensure!(!asset.dest.contains('/') || previous.source == asset.source, "ambiguous asset source for {}", asset.dest);
        }
    }
    Ok(())
}

fn is_runtime(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name.ends_with(".dll") || name.ends_with(".dylib") || name.ends_with(".pyd")
        || name.ends_with(".so") || name.contains(".so.")
}

fn soname(name: &str) -> &str {
    let Some(offset) = name.find(".so.").map(|offset| offset + 4) else { return name; };
    name[offset..].find('.').map_or(name, |end| &name[..offset + end])
}

fn add_platform_inputs(
    build: &Build,
    target: &str,
    search: &mut BTreeSet<PathBuf>,
    licenses: &mut BTreeMap<String, Asset>,
) -> Result<()> {
    if target.ends_with("-windows-msvc")
        && let Some(redist) = env::var_os("VCToolsRedistDir")
    {
        let root = PathBuf::from(redist).join("x64");
        if root.is_dir() {
            for entry in fs::read_dir(root)? {
                let path = entry?.path();
                if path.is_dir() {
                    search.insert(path);
                }
            }
        }
    }
    if let Some(target) = OhosTarget::from_rust_target(target) {
        let sdk = dunce::canonicalize(PathBuf::from(env::var_os("OHOS_SDK_NATIVE").context("select the DevEco native SDK with OHOS_SDK_NATIVE")?))?;
        search.insert(target.cxx_runtime_dir(&sdk));
        for (name, dest) in [("NOTICE.txt", "NOTICE.txt"), ("llvm/NOTICE", "llvm-NOTICE")] {
            insert(licenses, Asset::new(sdk.join(name), format!("licenses/ohos-sdk/{dest}"))?)?;
        }
    }
    if target.ends_with("-linux-android") {
        let ndk = dunce::canonicalize(shinki_emu_build::android_ndk()?)?;
        let host = if cfg!(windows) { "windows-x86_64" }
            else if cfg!(target_os = "macos") { "darwin-x86_64" } else { "linux-x86_64" };
        let prebuilt = ndk.join("toolchains/llvm/prebuilt").join(host);
        if build.native.iter().any(|input| input.ndk_openmp) {
            let clang = prebuilt.join("bin").join(if cfg!(windows) { "clang.exe" } else { "clang" });
            let output = Command::new(clang)
                .arg(format!("--target={target}{}", binary::ANDROID_API))
                .arg("--print-file-name=libomp.so").output()?;
            if !output.status.success() {
                bail!("Android Clang could not locate the OpenMP runtime: {}", String::from_utf8_lossy(&output.stderr));
            }
            let path = dunce::canonicalize(std::str::from_utf8(&output.stdout)?.trim())?;
            ensure!(path.starts_with(&ndk) && path.is_file(), "OpenMP runtime is outside the selected NDK");
            search.insert(path.parent().context("OpenMP runtime directory")?.to_owned());
        }
        // Look only at the first-level redistributables, never the numeric API
        // directories that hold system link stubs.
        search.insert(prebuilt.join("sysroot/usr/lib").join(target));
        for notice in ["NOTICE", "NOTICE.toolchain"] {
            insert(licenses, Asset::new(ndk.join(notice), format!("licenses/android-ndk/{notice}"))?)?;
        }
    }
    Ok(())
}
