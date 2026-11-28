use crate::package;
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, de::DeserializeOwned};
use shinki_emu_build::{CoreBuildManifest, NativeInputs};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::Command,
};

fn workspace_root(source: &Path, manifest: &Path) -> Result<PathBuf> {
    #[derive(Deserialize)]
    struct Metadata {
        workspace_root: PathBuf,
    }
    let output = Command::new("cargo")
        .current_dir(manifest.parent().context("Cargo manifest directory")?)
        .args(["metadata", "--locked", "--no-deps", "--format-version", "1", "--manifest-path"])
        .arg(manifest)
        .output()
        .context("running cargo metadata")?;
    ensure!(
        output.status.success(),
        "cargo metadata failed: {}", String::from_utf8_lossy(&output.stderr)
    );
    let data: Metadata = serde_json::from_slice(&output.stdout)?;
    let root = dunce::canonicalize(data.workspace_root)?;
    ensure!(root.starts_with(source), "Cargo workspace is outside the source checkout");
    Ok(root)
}

#[derive(Deserialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
enum Message {
    BuildFinished { success: bool },
    BuildScriptExecuted { package_id: String, out_dir: PathBuf },
    CompilerArtifact {
        package_id: String,
        manifest_path: PathBuf,
        target: Target,
        #[serde(default)]
        features: Vec<String>,
        filenames: Vec<PathBuf>,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
    crate_types: Vec<String>,
}

pub(crate) struct Build {
    pub library: PathBuf,
    pub manifest: CoreBuildManifest,
    pub native: Vec<NativeInputs>,
    pub workspace: PathBuf,
    pub license_manifest: PathBuf,
    pub features: Vec<String>,
}

fn json_file<T: DeserializeOwned>(path: &Path) -> Result<T> {
    package::plain(path)?;
    serde_json::from_reader(BufReader::new(fs::File::open(path)?))
        .with_context(|| format!("reading Cargo report {}", path.display()))
}

pub(crate) fn read(
    source: &Path,
    log: &Path,
    producer: &str,
    library_package: &str,
    plugin_id: &str,
    target: &str,
    extension: &str,
    ios: bool,
) -> Result<Build> {
    let log = dunce::canonicalize(log)?;
    package::plain(&log)?;
    let mut finished = None;
    let mut reports = Vec::new();
    let mut native = BTreeSet::new();
    let mut libraries = BTreeSet::new();
    let mut names = BTreeMap::new();
    let mut producer_id = None;
    let mut artifact = None;
    for (index, line) in BufReader::new(fs::File::open(&log)?).lines().enumerate() {
        let message = serde_json::from_str::<Message>(&line?)
            .with_context(|| format!("invalid Cargo message {}:{}", log.display(), index + 1))?;
        ensure!(finished.is_none(), "Cargo stream contains a message after build-finished");
        match message {
            Message::BuildFinished { success } => finished = Some(success),
            Message::BuildScriptExecuted { package_id, out_dir } => {
                let path = out_dir.join("core-build.json");
                if path.is_file() {
                    reports.push((package_id, path));
                }
                let path = out_dir.join(NativeInputs::FILE);
                if path.is_file() {
                    native.insert(path);
                }
            }
            Message::CompilerArtifact {
                package_id,
                manifest_path,
                target,
                features,
                filenames,
            } if manifest_path.starts_with(source) => {
                let manifest_path = dunce::canonicalize(manifest_path)?;
                ensure!(manifest_path.starts_with(source), "Cargo manifest escapes source checkout");
                let name = match names.entry(manifest_path.clone()) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        let cargo: toml::Value = toml::from_str(&fs::read_to_string(&manifest_path)?)?;
                        let name = cargo["package"]["name"].as_str().context("Cargo package name")?;
                        entry.insert(name.to_owned())
                    }
                };
                let name = name.as_str();
                if name == producer {
                    if let Some(id) = &producer_id {
                        ensure!(id == &package_id, "ambiguous Cargo package {producer}");
                    } else {
                        producer_id = Some(package_id.clone());
                    }
                }
                if name != library_package || target.kind.iter().any(|kind| kind == "custom-build") {
                    continue;
                }
                let current = (package_id, manifest_path, features);
                if let Some(previous) = &artifact {
                    ensure!(previous == &current, "ambiguous library package or feature set in Cargo build");
                } else {
                    artifact = Some(current);
                }
                if target.crate_types.iter().any(|kind| kind == "cdylib") {
                    libraries.extend(filenames.into_iter().filter(|file| {
                        file.extension().is_some_and(|ext| ext == extension)
                    }));
                }
            }
            _ => {}
        }
    }
    ensure!(finished == Some(true), "expected one successful Cargo build/rustc JSON stream");
    let producer_id = producer_id.context("missing core producer in Cargo build")?;
    let report: BTreeSet<_> = reports.into_iter()
        .filter_map(|(id, path)| (id == producer_id).then_some(path))
        .collect();
    ensure!(report.len() == 1, "expected one {plugin_id} core-build.json in Cargo OUT_DIR");
    let manifest: CoreBuildManifest = json_file(report.first().context("core-build.json")?)?;
    manifest.validate()?;
    ensure!(manifest.target == target && manifest.plugin_id == plugin_id, "core-build.json target/plugin mismatch");
    let library = match manifest.artifact_kind.as_str() {
        "native-shared" => manifest.native_library.clone().context("native shared library")?,
        "rust-cdylib" => unique_cdylib(libraries, extension)?,
        "native-static" if ios => unique_cdylib(libraries, extension)?,
        kind => anyhow::bail!("artifact kind {kind:?} cannot supply a {target} library"),
    };
    package::plain(&library)?;
    ensure!(library.is_file(), "library is not a regular file: {}", library.display());
    let native = native.iter().map(|path| json_file(path)).collect::<Result<_>>()?;
    let (_, license_manifest, features) = artifact.context("missing library compiler-artifact")?;
    let workspace = workspace_root(source, &license_manifest)?;
    Ok(Build {
        library,
        manifest,
        native,
        workspace,
        license_manifest,
        features,
    })
}

fn unique_cdylib(libraries: BTreeSet<PathBuf>, extension: &str) -> Result<PathBuf> {
    ensure!(libraries.len() == 1, "expected exactly one .{extension} Cargo cdylib");
    libraries.into_iter().next().context("Cargo cdylib")
}
