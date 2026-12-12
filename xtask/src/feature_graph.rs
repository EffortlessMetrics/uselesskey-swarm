//! Verify the dependency cost of narrow fixture selections independently.
//! Workspace-wide metadata unifies features from unrelated consumers.

use std::collections::BTreeSet;
use std::process::Command;

use anyhow::{Context, Result, bail, ensure};
use uselesskey_feature_grid::CORE_FEATURE_MATRIX;

pub(super) fn check() -> Result<()> {
    for (name, family) in [
        ("default", None),
        ("no-default", None),
        ("token", Some("uselesskey-token")),
        ("webhook", Some("uselesskey-webhook")),
        ("entropy", Some("uselesskey-entropy")),
        ("rsa", Some("uselesskey-rsa")),
        ("ecdsa", Some("uselesskey-ecdsa")),
    ] {
        let row = CORE_FEATURE_MATRIX
            .iter()
            .find(|entry| entry.name == name)
            .with_context(|| format!("missing feature matrix row {name}"))?;
        let mut expected = vec!["uselesskey", "uselesskey-core"];
        expected.extend(family);
        inspect(
            name,
            "uselesskey",
            row.cargo_args,
            "normal,no-proc-macro",
            &expected,
        )?;
    }
    inspect(
        "core-no-std",
        "uselesskey-core",
        &["--no-default-features"],
        "normal,no-proc-macro",
        &["uselesskey-core"],
    )?;
    inspect(
        "shape-build",
        "materialize-shape-buildrs-example",
        &[],
        "normal,build,no-proc-macro",
        &[
            "uselesskey-cli",
            "uselesskey-core",
            "uselesskey-token",
            "uselesskey-jwk",
        ],
    )?;
    Ok(())
}

fn inspect(name: &str, root: &str, args: &[&str], edges: &str, expected: &[&str]) -> Result<()> {
    let output = Command::new("cargo")
        .args([
            "tree", "--locked", "-p", root, "--prefix", "none", "--format", "{p}|{f}", "--edges",
            edges,
        ])
        .args(args)
        .output()
        .with_context(|| format!("cargo tree for {name}"))?;
    if !output.status.success() {
        bail!(
            "dep-guard: cargo tree for {name} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let tree = std::str::from_utf8(&output.stdout)?;
    validate(name, tree, expected)?;
    eprintln!("dep-guard: {name} dependencies verified");
    Ok(())
}

fn validate(name: &str, tree: &str, expected: &[&str]) -> Result<()> {
    let mut products = BTreeSet::new();
    for line in tree.lines() {
        let (package, features) = line
            .rsplit_once('|')
            .context("cargo tree missing feature list")?;
        let package = package
            .split_whitespace()
            .next()
            .context("cargo tree missing package name")?;
        if package == "uselesskey" || package.starts_with("uselesskey-") {
            products.insert(package);
        }
        let allowed = match package {
            "rsa" => name == "rsa",
            "p256" | "p384" => name == "ecdsa",
            "pgp" | "ssh-key" | "ed25519-dalek" | "jsonwebtoken" | "rcgen" | "rustls"
            | "aws-lc-rs" | "aws-lc-sys" | "aws-lc-fips-sys" | "ring" | "openssl-sys" => false,
            _ => true,
        };
        ensure!(
            allowed,
            "dep-guard: {name} enabled unexpected dependency {package}"
        );
        if name == "core-no-std" {
            ensure!(
                !features
                    .trim_end_matches(" (*)")
                    .split(',')
                    .any(|f| f == "std"),
                "dep-guard: {name} enabled {package}/std"
            );
        }
    }
    ensure!(
        products == expected.iter().copied().collect(),
        "dep-guard: {name} resolved {products:?}, expected {expected:?}"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str =
        "uselesskey v0.9.1 (/repo path)|default\nuselesskey-core v0.9.1|default,std\n";
    const EMPTY: &[&str] = &["uselesskey", "uselesskey-core"];

    #[test]
    fn narrow_selections_reject_extra_and_missing_products() -> Result<()> {
        validate("default", BASE, EMPTY)?;
        let token = ["uselesskey", "uselesskey-core", "uselesskey-token"];
        assert!(validate("token", BASE, &token).is_err());
        let tree = format!("{BASE}uselesskey-token v0.9.1|\n");
        assert!(validate("default", &tree, EMPTY).is_err());
        validate("token", &tree, &token)
    }

    #[test]
    fn expensive_dependencies_are_scoped_to_their_family() -> Result<()> {
        for package in ["rsa", "p384", "pgp", "rustls", "ring", "aws-lc-sys"] {
            let tree = format!("{BASE}{package} v1.0.0|default");
            assert!(validate("no-default", &tree, EMPTY).is_err(), "{package}");
        }
        validate("rsa", &format!("{BASE}rsa v1.0.0|std"), EMPTY)?;
        validate("ecdsa", &format!("{BASE}p256 v1.0.0|std"), EMPTY)
    }

    #[test]
    fn core_rejects_transitive_std_and_missing_evidence() -> Result<()> {
        let core = ["uselesskey-core"];
        let tree = "uselesskey-core v0.9.1|\nblake3 v1.8.5|";
        validate("core-no-std", tree, &core)?;
        for flags in ["std", "default,std (*)", "std,other"] {
            assert!(validate("core-no-std", &format!("{tree}{flags}"), &core).is_err());
        }
        assert!(validate("core-no-std", "", &core).is_err());
        assert!(validate("core-no-std", "uselesskey-core v0.9.1", &core).is_err());
        Ok(())
    }
}
