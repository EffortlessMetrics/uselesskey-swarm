#![cfg(feature = "generate")]

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, ensure};
use serde_json::Value;
use tempfile::tempdir;

fn cli(args: &[&str], path: &Path) -> Result<Output> {
    Ok(Command::new(env!("CARGO_BIN_EXE_uselesskey"))
        .args(args)
        .arg(path)
        .output()?)
}

fn generate(bundle: &Path, profile: &str, seed: &str) -> Result<Output> {
    cli(
        &["bundle", "--profile", profile, "--seed", seed, "--out"],
        bundle,
    )
}

fn readers(bundle: &Path, success: bool) -> Result<()> {
    for args in [
        &["verify-bundle"][..],
        &["inspect-bundle"],
        &["audit-bundle", "--ci", "--policy", "strict"],
        &["export", "k8s", "--name", "lifecycle", "--bundle-dir"],
        &["export", "vault-kv-json", "--bundle-dir"],
    ] {
        let output = cli(args, bundle)?;
        ensure!(
            output.status.success() == success,
            "unexpected status for {args:?}"
        );
        if success && args == ["verify-bundle"] {
            let result: Value = serde_json::from_slice(&output.stdout)?;
            ensure!(result["verify_bundle"]["scope"] == "directory");
        }
    }
    Ok(())
}

fn snapshot(path: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>> {
    let mut files = BTreeMap::new();
    let mut pending = vec![path.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else {
                files.insert(
                    entry.path().strip_prefix(path)?.to_owned(),
                    fs::read(entry.path())?,
                );
            }
        }
    }
    Ok(files)
}

#[test]
fn absent_and_empty_destinations_match_and_identical_retries_write_nothing() -> Result<()> {
    let root = tempdir()?;
    let fresh = root.path().join("new").join("bundle");
    let empty = root.path().join("existing");
    fs::create_dir(&empty)?;
    for bundle in [&fresh, &empty] {
        ensure!(generate(bundle, "webhook", "one")?.status.success());
        let before = snapshot(bundle)?;
        let manifest = bundle.join("manifest.json");
        fs::File::options()
            .write(true)
            .open(&manifest)?
            .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000_000))?;
        let modified = manifest.metadata()?.modified()?;
        ensure!(generate(bundle, "webhook", "one")?.status.success());
        ensure!(manifest.metadata()?.modified()? == modified);
        ensure!(snapshot(bundle)? == before, "retry changed the bundle");
        readers(bundle, true)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for file in before.keys() {
                ensure!(bundle.join(file).metadata()?.permissions().mode() & 0o077 == 0);
            }
        }
    }
    ensure!(
        snapshot(&fresh)? == snapshot(&empty)?,
        "staging path leaked into bundle"
    );
    Ok(())
}

#[test]
fn changed_seed_or_profile_preserves_the_last_usable_bundle() -> Result<()> {
    let root = tempdir()?;
    let bundle = root.path().join("bundle");
    ensure!(generate(&bundle, "webhook", "one")?.status.success());
    let before = snapshot(&bundle)?;
    for (profile, seed) in [("webhook", "two"), ("scanner-safe", "one")] {
        let attempt = generate(&bundle, profile, seed)?;
        ensure!(!attempt.status.success());
        ensure!(String::from_utf8(attempt.stderr)?.contains("new or empty --out"));
        ensure!(
            snapshot(&bundle)? == before,
            "different recipe changed the original"
        );
        readers(&bundle, true)?;
    }
    Ok(())
}

#[test]
fn foreign_and_modified_files_are_preserved_and_rejected() -> Result<()> {
    let root = tempdir()?;
    let bundle = root.path().join("bundle");
    ensure!(generate(&bundle, "webhook", "one")?.status.success());
    let foreign = root.path().join("foreign");
    fs::create_dir(&foreign)?;
    let changed = root.path().join("changed");
    ensure!(generate(&changed, "webhook", "one")?.status.success());
    fs::write(
        changed.join("receipts/audit-surface.json"),
        "locally edited",
    )?;
    for path in [&bundle, &foreign] {
        fs::create_dir(path.join("nested"))?;
        fs::write(path.join("nested/retain.txt"), "preserve this content")?;
    }
    for path in [&bundle, &foreign, &changed] {
        let before = snapshot(path)?;
        ensure!(!generate(path, "webhook", "one")?.status.success());
        readers(path, false)?;
        ensure!(snapshot(path)? == before, "preexisting files changed");
    }
    let report = cli(&["audit-bundle", "--ci", "--policy", "strict"], &bundle)?;
    let json = String::from_utf8(report.stdout)?;
    ensure!(json.contains("unexpected_artifact") && !json.contains("preserve this content"));
    Ok(())
}

#[test]
fn downstream_outputs_cannot_invalidate_a_verified_bundle() -> Result<()> {
    let root = tempdir()?;
    let bundle = root.path().join("bundle");
    ensure!(generate(&bundle, "webhook", "one")?.status.success());
    let before = snapshot(&bundle)?;
    let path = bundle
        .to_str()
        .context("temporary directory must be UTF-8")?;
    for args in [
        &["inspect-bundle", path, "--out"][..],
        &["audit-bundle", path, "--ci", "--out"],
        &["export", "vault-kv-json", "--bundle-dir", path, "--out"],
        &[
            "export",
            "k8s",
            "--name",
            "unit",
            "--bundle-dir",
            path,
            "--out",
        ],
    ] {
        for output in [
            bundle.clone(),
            bundle.join("manifest.json"),
            bundle.join("nested/file"),
        ] {
            let result = cli(args, &output)?;
            ensure!(!result.status.success());
            ensure!(String::from_utf8(result.stderr)?.contains("outside the input bundle"));
        }
    }
    ensure!(
        snapshot(&bundle)? == before,
        "read command modified the bundle"
    );
    readers(&bundle, true)
}

#[cfg(unix)]
#[test]
fn neither_directory_nor_file_links_are_followed() -> Result<()> {
    use std::os::unix::fs::symlink;

    let root = tempdir()?;
    let bundle = root.path().join("bundle");
    ensure!(generate(&bundle, "webhook", "one")?.status.success());
    let alias = root.path().join("alias");
    symlink(&bundle, &alias)?;
    ensure!(
        !generate(&alias.join(""), "webhook", "one")?
            .status
            .success()
    );
    readers(&alias, false)?;
    let manifest = bundle.join("manifest.json");
    let original = root.path().join("original.json");
    fs::rename(&manifest, &original)?;
    symlink(&original, &manifest)?;
    ensure!(!generate(&bundle, "webhook", "one")?.status.success());
    readers(&bundle, false)?;
    fs::remove_file(&manifest)?;
    fs::rename(&original, &manifest)?;
    let receipts = bundle.join("receipts");
    let outside = root.path().join("outside");
    fs::rename(&receipts, &outside)?;
    symlink(&outside, &receipts)?;
    ensure!(!generate(&bundle, "webhook", "one")?.status.success());
    readers(&bundle, false)?;
    ensure!(outside.join("audit-surface.json").is_file());
    Ok(())
}

#[cfg(unix)]
#[test]
fn linked_reports_cannot_overwrite_or_add_bundle_files() -> Result<()> {
    use std::os::unix::fs::symlink;
    let root = tempdir()?;
    let bundle = root.path().join("bundle");
    ensure!(generate(&bundle, "webhook", "one")?.status.success());
    let before = snapshot(&bundle)?;
    let manifest = bundle.join("manifest.json");
    let path = bundle
        .to_str()
        .context("temporary directory must be UTF-8")?;
    let dangling = root.path().join("dangling");
    symlink(bundle.join("unmanaged"), &dangling)?;
    let hard = root.path().join("alias");
    fs::hard_link(&manifest, &hard)?;
    for output in [dangling, hard] {
        for args in [
            &["inspect-bundle", path, "--out"][..],
            &["export", "vault-kv-json", "--bundle-dir", path, "--out"],
        ] {
            ensure!(!cli(args, &output)?.status.success());
            ensure!(
                snapshot(&bundle)? == before,
                "linked report changed the bundle"
            );
        }
    }
    for (name, other) in [
        ("bundle-audit.json", "bundle-audit.md"),
        ("bundle-audit.md", "bundle-audit.json"),
    ] {
        let dir = root.path().join(name);
        fs::create_dir(&dir)?;
        symlink(&manifest, dir.join(name))?;
        ensure!(
            !cli(&["audit-bundle", path, "--ci", "--out"], &dir)?
                .status
                .success()
        );
        ensure!(!dir.join(other).try_exists()?, "partial audit report");
        ensure!(
            snapshot(&bundle)? == before,
            "linked audit report changed the bundle"
        );
    }
    readers(&bundle, true)
}

#[test]
fn failure_receipts_cannot_create_the_missing_input_directory() -> Result<()> {
    let root = tempdir()?;
    let bundle = root.path().join("absent").join("bundle");
    let path = bundle
        .to_str()
        .context("temporary directory must be UTF-8")?;
    for output in [bundle.clone(), bundle.join("reports")] {
        let result = cli(&["audit-bundle", path, "--ci", "--out"], &output)?;
        ensure!(!result.status.success());
        ensure!(!bundle.try_exists()?, "audit created input");
    }
    let separate = root.path().join("audit");
    let result = cli(&["audit-bundle", path, "--ci", "--out"], &separate)?;
    ensure!(!result.status.success());
    ensure!(!bundle.try_exists()?);
    ensure!(fs::read_to_string(separate.join("bundle-audit.json"))?.contains("missing_manifest"));
    Ok(())
}

#[test]
fn removing_only_artifacts_cannot_downgrade_current_verification() -> Result<()> {
    let root = tempdir()?;
    let bundle = root.path().join("bundle");
    ensure!(generate(&bundle, "webhook", "one")?.status.success());
    let path = bundle.join("manifest.json");
    let mut manifest: Value = serde_json::from_slice(&fs::read(&path)?)?;
    manifest
        .as_object_mut()
        .context("manifest object")?
        .remove("artifacts");
    fs::write(&path, serde_json::to_vec_pretty(&manifest)?)?;
    readers(&bundle, false)?;
    fs::write(bundle.join("extra"), "unmanaged")?;
    readers(&bundle, false)
}

#[cfg(unix)]
#[test]
fn non_utf8_output_paths_do_not_panic_after_publication() -> Result<()> {
    use std::os::unix::ffi::OsStrExt;
    let root = tempdir()?;
    let bundle = root
        .path()
        .join(std::ffi::OsStr::from_bytes(b"bundle-\xff"));
    let result = generate(&bundle, "webhook", "one")?;
    ensure!(result.status.success());
    let summary: Value = serde_json::from_slice(&result.stdout)?;
    ensure!(summary["bundle_dir"].is_string());
    readers(&bundle, true)
}

#[test]
fn audit_checks_both_file_destinations_before_replacing_either_receipt() -> Result<()> {
    let root = tempdir()?;
    let bundle = root.path().join("bundle");
    ensure!(generate(&bundle, "webhook", "one")?.status.success());
    let path = bundle
        .to_str()
        .context("temporary directory must be UTF-8")?;
    let reports = root.path().join("reports");
    fs::create_dir_all(reports.join("bundle-audit.md"))?;
    let previous = reports.join("bundle-audit.json");
    fs::write(&previous, "previous")?;
    for args in [
        vec!["audit-bundle", path, "--out"],
        vec!["audit-bundle", path, "--ci", "--out"],
    ] {
        ensure!(!cli(&args, &reports)?.status.success());
        ensure!(
            fs::read_to_string(&previous)? == "previous",
            "replaced the first receipt before rejecting the second"
        );
    }
    Ok(())
}
