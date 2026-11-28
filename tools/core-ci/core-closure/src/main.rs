mod binary;
mod cargo;
mod licenses;
mod native;
mod package;

use anyhow::{Context, Result, bail, ensure};
use clap::{Parser, ValueEnum};
use package::Asset;
use serde::Serialize;
use std::{
    fs,
    io::{BufWriter, Write},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Mode {
    Standalone,
    SignedInput,
}

#[derive(Parser)]
#[command(about = "Resolve and hash the runtime and license closure of an actual Cargo core build")]
struct Args {
    /// Workspace that produced the Cargo stream.
    #[arg(long)]
    source: PathBuf,
    /// CoreKit checkout when used as the pinned local dependency source.
    #[arg(long)]
    corekit: Option<PathBuf>,
    /// Package whose build script writes core-build.json.
    #[arg(long)]
    producer: String,
    /// Cdylib entry package when different from the producer.
    #[arg(long)]
    library_package: Option<String>,
    #[arg(long)]
    plugin_id: String,
    #[arg(long)]
    target: String,
    #[arg(long, value_enum)]
    mode: Mode,
    /// JSON-lines stream from one successful Cargo build or rustc command.
    #[arg(long)]
    cargo_messages: PathBuf,
    /// Reviewed cargo-about settings, if the core overrides the shared policy.
    #[arg(long)]
    about_config: Option<PathBuf>,
    #[arg(long)]
    output: PathBuf,
}

#[derive(Serialize)]
struct Library {
    source: PathBuf,
    sha256: String,
}

#[derive(Serialize)]
struct Closure {
    target: String,
    library: Library,
    runtime: Vec<Asset>,
    resources: Vec<Asset>,
    licenses: Vec<Asset>,
}

fn main() -> Result<()> {
    let args = Args::parse();
    let (ext, ios) = match (args.mode, args.target.as_str()) {
        (Mode::Standalone, "x86_64-pc-windows-msvc") => ("dll", false),
        (Mode::Standalone, "x86_64-unknown-linux-gnu" | "aarch64-linux-android" | "x86_64-linux-android") => ("so", false),
        (Mode::Standalone, "x86_64-apple-darwin" | "aarch64-apple-darwin") => ("dylib", false),
        (Mode::SignedInput, "aarch64-apple-ios" | "aarch64-apple-ios-sim" | "x86_64-apple-ios") => ("dylib", true),
        (Mode::SignedInput, "aarch64-unknown-linux-ohos" | "x86_64-unknown-linux-ohos") => ("so", false),
        _ => bail!("unsupported mode for target {}", args.target),
    };
    let source = dunce::canonicalize(args.source)?;
    let build = cargo::read(
        &source,
        &args.cargo_messages,
        &args.producer,
        args.library_package.as_deref().unwrap_or(&args.producer),
        &args.plugin_id,
        &args.target,
        ext,
        ios,
    )?;
    let native::Native { runtime, resources, mut licenses } = native::collect(
        &build, &args.target, args.mode == Mode::SignedInput, ios,
    )?;
    let output_name = args.output.file_name().context("closure output needs a filename")?;
    let parent = args.output.parent().filter(|path| !path.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;
    let parent = dunce::canonicalize(parent)?;
    let output = parent.join(output_name);
    ensure!(!output.exists(), "closure output exists: {}", output.display());
    let mut scratch_name = output_name.to_os_string();
    scratch_name.push("-notices");
    let scratch = parent.join(scratch_name);
    fs::create_dir(&scratch)?;
    let config = args.about_config.as_deref().map(dunce::canonicalize).transpose()?;
    let generated = licenses::entries(
        args.corekit.as_deref(),
        &args.target,
        &build,
        &scratch,
        config,
    )?;
    for notice in generated {
        ensure!(
            !licenses.iter().any(|asset| asset.dest.eq_ignore_ascii_case(&notice.dest)),
            "duplicate notice {}", notice.dest
        );
        licenses.push(notice);
    }
    licenses.sort_unstable_by(|a, b| a.dest.cmp(&b.dest));
    let closure = Closure {
        target: args.target,
        library: Library {
            sha256: package::sha256(&build.library)?,
            source: build.library,
        },
        runtime,
        resources,
        licenses,
    };
    let mut file = BufWriter::new(fs::OpenOptions::new().write(true).create_new(true).open(output)?);
    serde_json::to_writer_pretty(&mut file, &closure)?;
    file.write_all(b"\n")?;
    file.flush()?;
    Ok(())
}
