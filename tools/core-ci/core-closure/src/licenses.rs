use crate::{cargo::Build, package::Asset};
use anyhow::{Context, Result, ensure};
use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    process::Command,
};

pub(crate) fn entries(
    corekit: Option<&Path>,
    target: &str,
    build: &Build,
    scratch: &Path,
    about_config: Option<PathBuf>,
) -> Result<[Asset; 2]> {
    let tools = Path::new(env!("CARGO_MANIFEST_DIR"));
    let report = scratch.join("rust-licenses.html");
    let configuration = about_config.unwrap_or_else(|| tools.join("about.toml"));
    let corekit = corekit.map(dunce::canonicalize).transpose()?;
    let mut command = Command::new("cargo-about");
    command.current_dir(&build.workspace)
        .args(["generate", "--locked", "--fail", "--manifest-path"])
        .arg(&build.license_manifest)
        .arg("--config").arg(configuration)
        .arg("--output-file").arg(&report)
        .args(["--target", target, "--no-default-features"]);
    if !build.features.is_empty() {
        command.args(["--features", &build.features.join(" ")]);
    }
    if let Some(corekit) = &corekit {
        command.arg("--include-local").arg(corekit);
    }
    let status = command.arg(tools.join("about.hbs")).status()
        .context("run cargo-about 0.9.3 to generate the selected core's Rust notices")?;
    ensure!(status.success(), "cargo-about failed for {target}: {status}");
    ensure!(fs::metadata(&report)?.len() > 0, "empty Rust license report");

    let mut links = locked_source_links(&fs::read_to_string(build.workspace.join("Cargo.lock"))?)?;
    if let Some(corekit) = &corekit {
        let output = Command::new("git").current_dir(corekit).args(["rev-parse", "HEAD"]).output()?;
        ensure!(output.status.success(), "could not determine the exact CoreKit checkout commit");
        let commit = std::str::from_utf8(&output.stdout)?.trim();
        ensure!(git_commit(commit), "invalid CoreKit Git commit");
        links.insert(format!("https://github.com/Project-Shinkirou/ShinkiEMU-CoreKit/tree/{commit}"));
    }
    ensure!(!links.is_empty(), "core must record its pinned upstream sources");
    let sources = scratch.join("pinned-sources.txt");
    fs::write(&sources, links.into_iter().collect::<Vec<_>>().join("\n") + "\n")?;
    Ok([
        Asset::new(report, "licenses/rust-licenses.html".into())?,
        Asset::new(sources, "licenses/pinned-sources.txt".into())?,
    ])
}

fn locked_source_links(lock: &str) -> Result<BTreeSet<String>> {
    let lock: toml::Value = toml::from_str(lock)?;
    let packages = lock["package"].as_array().context("Cargo.lock packages")?;
    let mut links = BTreeSet::new();
    for package in packages {
        let Some(source) = package.get("source").and_then(toml::Value::as_str)
            .and_then(|source| source.strip_prefix("git+https://github.com/")) else {
            continue;
        };
        let (repository, commit) = source.rsplit_once('#').context("missing locked Git commit")?;
        ensure!(git_commit(commit), "invalid locked Git commit: {source}");
        let repository = repository.split('?').next().unwrap_or(repository).trim_end_matches(".git");
        links.insert(format!("https://github.com/{repository}/tree/{commit}"));
    }
    Ok(links)
}

fn git_commit(commit: &str) -> bool {
    commit.len() == 40 && commit.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
