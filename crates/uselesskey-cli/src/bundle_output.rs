//! Publish generated files without replacing user-owned paths.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use tempfile::NamedTempFile;

use super::collect_bundle_files;

/// All names come from the profile, never from an existing manifest.
/// The final entry is the manifest, so a partial write cannot certify itself.
pub(super) fn publish(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<()> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if !meta.is_dir() => bail!("choose a directory for bundle --out"),
        Ok(_) => {
            if fs::read_dir(dir)?.next().transpose()?.is_none() {
                // Keep the caller's directory and its permissions. Replacing an
                // existing directory with rename is not portable to Windows.
                return write_files(dir, files);
            }
            if identical(dir, files)? {
                return Ok(());
            }
            bail!(
                "bundle destination {} is not empty and differs from this bundle. Choose a new --out directory",
                dir.display()
            )
        }
        Err(err) if err.kind() == ErrorKind::NotFound => {}
        Err(err) => return Err(err.into()),
    }

    let parent = dir
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let stage = tempfile::Builder::new()
        .prefix(".uselesskey-")
        .tempdir_in(parent)?;
    write_files(stage.path(), files)?;
    fs::rename(stage.path(), dir)
        .with_context(|| format!("failed to publish bundle at {}", dir.display()))?;
    // The directory has moved. Never clean up a subsequent occupant of its old name.
    let _ = stage.keep();
    Ok(())
}

fn identical(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<bool> {
    let actual = collect_bundle_files(dir)?;
    if actual.len() != files.len() {
        return Ok(false);
    }
    for (name, bytes) in files {
        let path = dir.join(name);
        if actual.binary_search(name).is_err()
            || fs::metadata(&path)?.len() != bytes.len() as u64
            || fs::read(&path)? != *bytes
        {
            return Ok(false);
        }
    }
    Ok(true)
}

fn write_files(dir: &Path, files: &[(String, Vec<u8>)]) -> Result<()> {
    for (name, bytes) in files {
        let path = dir.join(name);
        let parent = path.parent().context("bundle file needs a parent")?;
        fs::create_dir_all(parent)?;
        let mut temp = NamedTempFile::new_in(parent)?;
        temp.write_all(bytes)?;
        temp.persist_noclobber(&path)
            .with_context(|| format!("failed to create {}", path.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staging_failures_never_publish_partial_bundles() -> Result<()> {
        let parent = tempfile::tempdir()?;
        let destination = parent.path().join("bundle");
        for name in ["requests/a.json", "receipts/a.json", "manifest.json"] {
            // A child at the intended file path makes the later write fail
            // consistently, including on Windows and when running as root.
            let files = [
                (format!("{name}/blocker"), vec![]),
                ("requests/first.json".into(), vec![1]),
                (name.into(), vec![2]),
            ];
            assert!(publish(&destination, &files).is_err());
            assert!(!destination.exists());
            assert!(fs::read_dir(parent.path())?.next().is_none());
        }
        Ok(())
    }

    #[test]
    fn interrupted_empty_directory_has_no_manifest() -> Result<()> {
        let destination = tempfile::tempdir()?;
        let files = [
            ("receipts".into(), vec![1]),
            ("receipts/summary.json".into(), vec![2]),
            ("manifest.json".into(), vec![3]),
        ];
        assert!(publish(destination.path(), &files).is_err());
        assert!(!destination.path().join("manifest.json").exists());
        assert!(super::super::build_bundle_audit(destination.path()).is_err());
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn bundle_output_rejects_linked_directories() -> Result<()> {
        use std::os::unix::fs::symlink;
        let parent = tempfile::tempdir()?;
        let target = tempfile::tempdir()?;
        let link = parent.path().join("bundle");
        symlink(target.path(), &link)?;
        let files = [("manifest.json".into(), vec![1])];
        assert!(publish(&link, &files).is_err());
        assert!(fs::read_dir(target.path())?.next().is_none());
        assert!(publish(parent.path(), &files).is_err());
        Ok(())
    }
}
