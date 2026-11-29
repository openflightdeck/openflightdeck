//! iOS-Build: `ofd-ffi` als XCFramework mit Swift-Bindings.
//!
//! Ergebnis liegt in `apps/ios/OFDCore/` (Swift Package) und ist nicht
//! eingecheckt; nach jeder Änderung an `ofd-ffi` neu bauen.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Result, cargo};

/// Rust-Ziele für das iPad und für den Simulator auf einem Mac mit Apple
/// Silicon.
const DEVICE: &str = "aarch64-apple-ios";
const SIMULATOR: &str = "aarch64-apple-ios-sim";
/// Älteste iOS-Version, auf der die App läuft; muss zu `deploymentTarget` in
/// `apps/ios/project.yml` passen. Ohne die Angabe baut der C-Compiler das
/// eingebettete SQLite für die neueste Version, und der Linker warnt.
const DEPLOYMENT_TARGET: &str = "17.0";
const LIB: &str = "libofd_ffi.a";
const FFI_MODULE: &str = "ofd_ffiFFI";

fn root() -> Result<PathBuf> {
    let manifest = env!("CARGO_MANIFEST_DIR");
    Path::new(manifest)
        .parent()
        .map(Path::to_path_buf)
        .ok_or_else(|| "Workspace-Wurzel nicht gefunden".into())
}

fn run(cmd: &mut Command) -> Result<()> {
    let status = cmd.status()?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{cmd:?} endete mit {status}").into())
    }
}

/// Baut `ofd-ffi`, erzeugt die Swift-Bindings und packt alles als
/// XCFramework in das Swift Package `apps/ios/OFDCore`. Mit
/// `simulator_only` entsteht nur der Teil für den Simulator; das reicht für
/// den Bau in der CI und spart die Hälfte der Zeit.
pub(crate) fn build(simulator_only: bool) -> Result<()> {
    let root = root()?;
    let targets: &[&str] = if simulator_only {
        &[SIMULATOR]
    } else {
        &[DEVICE, SIMULATOR]
    };
    let cargo_bin = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    for target in targets {
        run(Command::new(&cargo_bin)
            .args([
                "build",
                "--package",
                "ofd-ffi",
                "--release",
                "--target",
                target,
            ])
            .env("IPHONEOS_DEPLOYMENT_TARGET", DEPLOYMENT_TARGET))?;
    }
    let first = targets.first().ok_or("kein Ziel")?;

    let device_lib = root.join("target").join(first).join("release").join(LIB);
    let gen_dir = root.join("target/uniffi-swift");
    if gen_dir.exists() {
        fs::remove_dir_all(&gen_dir)?;
    }
    fs::create_dir_all(&gen_dir)?;

    let device_lib_str = device_lib.to_str().ok_or("Pfad ist kein UTF-8")?;
    let gen_dir_str = gen_dir.to_str().ok_or("Pfad ist kein UTF-8")?;
    cargo(&[
        "run",
        "--quiet",
        "--package",
        "xtask",
        "--bin",
        "uniffi-bindgen",
        "--",
        "generate",
        "--library",
        device_lib_str,
        "--language",
        "swift",
        "--out-dir",
        gen_dir_str,
    ])?;

    // Header und modulemap für das XCFramework.
    let headers = gen_dir.join("headers");
    fs::create_dir_all(&headers)?;
    fs::copy(
        gen_dir.join(format!("{FFI_MODULE}.h")),
        headers.join(format!("{FFI_MODULE}.h")),
    )?;
    fs::copy(
        gen_dir.join(format!("{FFI_MODULE}.modulemap")),
        headers.join("module.modulemap"),
    )?;

    let package = root.join("apps/ios/OFDCore");
    let xcframework = package.join(format!("{FFI_MODULE}.xcframework"));
    if xcframework.exists() {
        fs::remove_dir_all(&xcframework)?;
    }
    let mut cmd = Command::new("xcodebuild");
    cmd.arg("-create-xcframework");
    for target in targets {
        cmd.arg("-library")
            .arg(root.join("target").join(target).join("release").join(LIB))
            .arg("-headers")
            .arg(&headers);
    }
    cmd.arg("-output").arg(&xcframework);
    run(&mut cmd)?;

    let sources = package.join("Sources/OFDCore");
    fs::create_dir_all(&sources)?;
    fs::copy(gen_dir.join("ofd_ffi.swift"), sources.join("ofd_ffi.swift"))?;

    println!("Swift Package bereit: {}", package.display());
    Ok(())
}
