//! Publish a generated fixture set without overwriting a user's directory.

use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail, ensure};

use super::{
    BundleManifest, bundle_manifest_path_context, display_path, ensure_manifest_paths_safe,
};

const MANIFEST: &str = "manifest.json";

/// Build everything, including receipts and the manifest, before touching the
/// destination. Only the temporary directory is ever owned by the cleanup guard.
pub(super) fn publish(
    destination: &Path,
    build: impl FnOnce(&Path) -> Result<BundleManifest>,
) -> Result<BundleManifest> {
    // Trailing separators must not make a link to a directory look like the
    // directory itself when checking its metadata.
    let destination = destination.components().as_path();
    let existing = match destination.symlink_metadata() {
        Ok(metadata) => {
            ensure!(
                metadata.is_dir() && !is_link(&metadata),
                "bundle destination must be a directory, not a link or file"
            );
            Some(destination.canonicalize()?)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(error.into()),
    };
    let destination = existing.as_deref().unwrap_or(destination);
    let parent = destination
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut builder = tempfile::Builder::new();
    builder.prefix(".uselesskey-stage-");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let stage = builder
        .tempdir_in(parent)
        .context("create bundle staging directory")?;
    let manifest = build(stage.path())?;
    ensure_manifest_paths_safe(&manifest)?;
    let manifest_bytes = serde_json::to_vec_pretty(&manifest)?;
    write_new(&stage.path().join(MANIFEST), &manifest_bytes)?;
    check_inventory(stage.path(), &manifest.files)?;

    if existing.is_none() {
        fs::rename(stage.path(), destination)
            .with_context(|| format!("publish bundle to {}", destination.display()))?;
        // The old staging name no longer belongs to this process.
        let _ = stage.keep();
    } else if fs::read_dir(destination)?.next().transpose()?.is_none() {
        // Directory replacement is not portable and could change ownership or
        // permissions. Reserve the manifest exclusively, then populate it last.
        // An interrupted install has an invalid manifest and cannot pass audit.
        install_in_empty(stage.path(), destination, &manifest.files, &manifest_bytes)?;
    } else {
        // Never infer ownership from an existing manifest. Compare against the
        // complete freshly generated candidate and perform no writes on a match.
        require_identical(stage.path(), destination, &manifest.files)
            .with_context(|| format!(
                "refusing to overwrite non-matching bundle directory {}. Use a new or empty --out directory",
                destination.display()
            ))?;
    }
    Ok(manifest)
}

fn create_new(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(path)
        .with_context(|| format!("create bundle file {}", path.display()))
}

pub(super) fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    create_new(path)?.write_all(bytes)?;
    Ok(())
}

fn install_in_empty(
    stage: &Path,
    destination: &Path,
    files: &[String],
    manifest: &[u8],
) -> Result<()> {
    let mut marker = create_new(&destination.join(MANIFEST))?;
    let mut created = BTreeSet::new();
    for name in files {
        let relative = Path::new(name);
        let mut dir = destination.to_path_buf();
        if let Some(parent) = relative.parent() {
            for part in parent {
                dir.push(part);
                if created.insert(dir.clone()) {
                    fs::create_dir(&dir)?;
                }
            }
        }
        let mut source = File::open(stage.join(name))?;
        let mut output = create_new(&destination.join(name))?;
        io::copy(&mut source, &mut output)?;
    }
    check_inventory(destination, files)?;
    marker.write_all(manifest)?;
    Ok(())
}

fn require_identical(stage: &Path, destination: &Path, files: &[String]) -> Result<()> {
    check_manifest(&destination.join(MANIFEST))?;
    check_inventory(destination, files)?;
    for name in std::iter::once(MANIFEST).chain(files.iter().map(String::as_str)) {
        let actual = destination.join(name);
        let expected = fs::read(stage.join(name))?;
        ensure!(
            actual.metadata()?.len() == expected.len() as u64 && fs::read(actual)? == expected,
            "bundle content differs at {name}"
        );
    }
    Ok(())
}

pub(super) fn check_manifest(path: &Path) -> Result<()> {
    let parent = path.parent().context("manifest has no parent directory")?;
    let root = parent.symlink_metadata()?;
    ensure!(root.is_dir() && !is_link(&root), "path_escape: bundle root");
    let meta = path.symlink_metadata()?;
    ensure!(meta.is_file() && !is_link(&meta), "path_escape: {MANIFEST}");
    Ok(())
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        // Reject junctions and other reparse points as well as symlinks.
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    meta.is_symlink()
}

/// Collect native paths before formatting diagnostics. A literal backslash in
/// a Unix filename must never be equated with a directory separator.
pub(super) fn check_inventory(root: &Path, files: &[String]) -> Result<()> {
    inventory(root, files, false)
}

pub(super) fn check_legacy_paths(root: &Path, files: &[String]) -> Result<()> {
    inventory(root, files, true)
}

fn inventory(root: &Path, files: &[String], legacy: bool) -> Result<()> {
    let mut missing: BTreeSet<_> = files.iter().map(PathBuf::from).collect();
    ensure!(
        missing.len() == files.len() && missing.insert(PathBuf::from(MANIFEST)),
        "invalid_manifest: duplicate or reserved bundle filename"
    );
    let mut unexpected = BTreeSet::new();
    let mut pending = vec![PathBuf::new()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(root.join(&dir))? {
            let entry = entry?;
            let relative = dir.join(entry.file_name());
            let metadata = entry.metadata()?;
            if is_link(&metadata) || (!metadata.is_dir() && !metadata.is_file()) {
                bail!(
                    "path_escape: {}",
                    bundle_manifest_path_context(&display_path(&relative))
                );
            }
            if metadata.is_dir() {
                pending.push(relative);
            } else if !missing.remove(&relative) && !legacy {
                unexpected.insert(relative);
            }
        }
    }
    let names = |paths: &BTreeSet<PathBuf>| {
        paths
            .iter()
            .map(|p| bundle_manifest_path_context(&display_path(p)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    ensure!(missing.is_empty(), "missing_artifact: {}", names(&missing));
    ensure!(
        unexpected.is_empty(),
        "unexpected_artifact: {}",
        names(&unexpected)
    );
    Ok(())
}

/// Resolve the existing portion of a path, then append any missing components.
/// This keeps a failed audit from creating its missing input as the report directory.
fn location(path: &Path) -> Result<PathBuf> {
    let absolute = std::path::absolute(path)?;
    for ancestor in absolute.ancestors() {
        match ancestor.canonicalize() {
            Ok(mut existing) => {
                let missing = absolute.strip_prefix(ancestor)?;
                if !missing.as_os_str().is_empty() {
                    existing.push(missing);
                }
                return Ok(existing);
            }
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                ensure!(
                    ancestor.file_name().is_some(),
                    "ambiguous missing directory in output path"
                );
            }
            Err(err) => return Err(err.into()),
        }
    }
    bail!("cannot resolve bundle or output path")
}

/// Refuse aliases before creating anything. A dangling link would otherwise
/// make it possible to add a file to a bundle that just passed verification.
pub(super) fn check_output(bundle: &Path, output: Option<&Path>) -> Result<()> {
    let Some(output) = output else { return Ok(()) };
    ensure!(
        !location(output)?.starts_with(location(bundle)?),
        "choose an --out path outside the input bundle"
    );
    match output.components().as_path().symlink_metadata() {
        Ok(meta) => {
            ensure!(
                !is_link(&meta) && (meta.is_file() || meta.is_dir()),
                "refusing a linked or special --out path"
            );
            #[cfg(unix)]
            if meta.is_file() {
                use std::os::unix::fs::MetadataExt;
                ensure!(meta.nlink() == 1, "refusing a hard-linked --out file");
            }
            Ok(())
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

/// Replacing the output directory entry preserves other links to the old
/// file, even on platforms without a portable link-count check.
pub(super) fn write_report(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(bytes)?;
    temporary
        .persist(path)
        .with_context(|| format!("publish output {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BundleArgs, BundleProfile, Format, build_bundle, build_bundle_audit};

    fn webhook(stage: &Path) -> Result<BundleManifest> {
        build_bundle(
            BundleArgs {
                seed: "lifecycle".into(),
                label: "retry".into(),
                format: Format::Jwk,
                profile: BundleProfile::Webhook,
                out: None,
                explain: false,
            },
            stage,
        )
    }

    #[test]
    fn candidate_failures_keep_the_previous_bundle_and_clean_up_staging() -> Result<()> {
        let root = tempfile::tempdir()?;
        let bundle = root.path().join("bundle");
        publish(&bundle, webhook)?;
        let original = fs::read(bundle.join(MANIFEST))?;
        for failure in ["generation", "receipt", "manifest"] {
            let result = publish(&bundle, |stage| {
                match failure {
                    "generation" => {
                        write_new(&stage.join("partial"), b"unfinished")?;
                        bail!("generation failed")
                    }
                    "receipt" => write_new(&stage.join("receipts"), b"occupied")?,
                    _ => write_new(&stage.join(MANIFEST), b"occupied")?,
                }
                webhook(stage)
            });
            ensure!(result.is_err(), "{failure} injection did not fail");
            ensure!(fs::read(bundle.join(MANIFEST))? == original);
            build_bundle_audit(&bundle)?;
            ensure!(fs::read_dir(root.path())?.count() == 1);
        }
        Ok(())
    }

    #[test]
    fn incomplete_empty_directory_copy_cannot_pass_audit_or_be_overwritten() -> Result<()> {
        let stage = tempfile::tempdir()?;
        let destination = tempfile::tempdir()?;
        let manifest = webhook(stage.path())?;
        let last = manifest.files.last().context("expected receipt")?;
        fs::remove_file(stage.path().join(last))?;
        ensure!(
            install_in_empty(
                stage.path(),
                destination.path(),
                &manifest.files,
                &serde_json::to_vec_pretty(&manifest)?
            )
            .is_err()
        );
        ensure!(fs::metadata(destination.path().join(MANIFEST))?.len() == 0);
        ensure!(build_bundle_audit(destination.path()).is_err());
        ensure!(publish(destination.path(), webhook).is_err());
        ensure!(fs::metadata(destination.path().join(MANIFEST))?.len() == 0);
        Ok(())
    }
}
