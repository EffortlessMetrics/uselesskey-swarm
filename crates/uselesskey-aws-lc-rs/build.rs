//! Build script for uselesskey-aws-lc-rs
//!
//! Checks for NASM availability and sets a cfg flag accordingly.
//! This allows tests to be skipped gracefully when NASM is not available.

use std::process::Command;

fn main() {
    // Tell cargo about our custom cfg to avoid warnings
    println!("cargo::rustc-check-cfg=cfg(has_nasm)");

    // Rerun only when this build script or PATH changes
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=PATH");

    // The Rust adapter only requires NASM on Windows. Check the target,
    // since this build script itself runs on the host.
    if std::env::var_os("CARGO_CFG_WINDOWS").is_none()
        || std::env::var_os("CARGO_FEATURE_NATIVE").is_none()
    {
        return;
    }

    let nasm_available = Command::new("nasm")
        .arg("-v")
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false);

    if nasm_available {
        println!("cargo::rustc-cfg=has_nasm");
    } else {
        println!(
            "cargo::warning=NASM not found on PATH. Install NASM for native Windows aws-lc-rs builds."
        );
    }
}
