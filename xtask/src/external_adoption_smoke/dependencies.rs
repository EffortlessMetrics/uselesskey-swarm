//! Select the public product dependencies of a copied standalone Cargo project.

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, ensure};
use toml::{Table, Value};

use super::FacadeDependency;
use crate::PUBLISH_CRATES;

pub(super) fn prepare(project: &Path, source: &FacadeDependency) -> Result<()> {
    for name in [".cargo/config.toml", ".cargo/config"] {
        ensure!(
            !project.join(name).try_exists()?,
            "portable examples cannot override Cargo configuration"
        );
    }
    let manifest = project.join("Cargo.toml");
    let input =
        fs::read_to_string(&manifest).with_context(|| format!("read {}", manifest.display()))?;
    let output = select_dependencies(&input, source)?;
    fs::write(&manifest, output).with_context(|| format!("write {}", manifest.display()))
}

fn select_dependencies(input: &str, source: &FacadeDependency) -> Result<String> {
    let mut manifest: Table = toml::from_str(input).context("parse example manifest")?;
    ensure!(
        manifest
            .get("workspace")
            .and_then(Value::as_table)
            .is_some_and(Table::is_empty),
        "portable example needs its own empty [workspace]"
    );
    ensure!(
        !manifest.contains_key("patch") && !manifest.contains_key("replace"),
        "portable example cannot override package sources"
    );
    ensure!(
        manifest
            .get("package")
            .and_then(|package| package.get("workspace"))
            .is_none(),
        "portable example must not reference another workspace"
    );
    select_in_table(&mut manifest, source)?;
    if let Some(targets) = manifest.get_mut("target") {
        for (_, target) in targets.as_table_mut().context("expected [target] table")? {
            select_in_table(
                target.as_table_mut().context("expected target table")?,
                source,
            )?;
        }
    }
    Ok(toml::to_string(&manifest)?)
}

fn select_in_table(manifest: &mut Table, source: &FacadeDependency) -> Result<()> {
    // Pre-2024 Cargo also accepts underscore spellings. Reject them even if
    // a canonical table is present, so dependencies cannot escape selection.
    ensure!(
        !manifest.contains_key("dev_dependencies") && !manifest.contains_key("build_dependencies"),
        "portable examples must use dev-dependencies and build-dependencies"
    );
    for section in ["dependencies", "dev-dependencies", "build-dependencies"] {
        let Some(deps) = manifest.get_mut(section) else {
            continue;
        };
        for (alias, dep) in deps.as_table_mut().context("expected dependency table")? {
            let name = dep.get("package").and_then(Value::as_str).unwrap_or(alias);
            ensure!(
                dep.get("path").is_none() && dep.get("workspace").is_none(),
                "portable dependency {name} must not rely on a workspace or path"
            );
            if name != "uselesskey" && !name.starts_with("uselesskey-") {
                continue;
            }
            ensure!(
                PUBLISH_CRATES.contains(&name),
                "unpublished product dependency {name}"
            );
            let mut spec = dep.as_table().cloned().unwrap_or_default();
            ensure!(
                dep.is_str() || spec.get("version").is_some_and(Value::is_str),
                "portable dependency {name} needs a registry version"
            );
            ensure!(
                !["git", "registry", "registry-index"]
                    .iter()
                    .any(|key| spec.contains_key(*key)),
                "portable dependency {name} must use crates.io"
            );
            match source {
                FacadeDependency::Path(facade) => {
                    let path = if name == "uselesskey" {
                        facade.clone()
                    } else {
                        facade
                            .parent()
                            .context("facade has no crates directory")?
                            .join(name)
                    };
                    let text = path
                        .to_str()
                        .context("Cargo dependency path must be UTF-8")?;
                    spec.remove("version");
                    spec.insert("path".into(), Value::String(text.to_owned()));
                }
                FacadeDependency::Version(version) => {
                    spec.insert("version".into(), Value::String(format!("={version}")));
                }
            }
            *dep = Value::Table(spec);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"
        [workspace]
        [dependencies]
        uselesskey = { version = "0.9.1", default-features = false, features = ["rsa", "jwk"] }
        unrelated = "1"
        [dev-dependencies]
        renamed = { package = "uselesskey-test-server", version = "0.9.1" }
        [target.'cfg(windows)'.build-dependencies]
        uselesskey-core = "0.9.1"
    "#;

    #[test]
    fn selects_public_crates_without_changing_features_or_aliases() -> Result<()> {
        let root = Path::new(r#"C:\example project\crates"#);
        let source = FacadeDependency::Path(root.join("uselesskey"));
        let doc: Table = toml::from_str(&select_dependencies(MANIFEST, &source)?)?;
        let facade = &doc["dependencies"]["uselesskey"];
        assert_eq!(facade["path"].as_str(), root.join("uselesskey").to_str());
        assert!(facade.get("version").is_none());
        assert_eq!(facade["default-features"].as_bool(), Some(false));
        assert_eq!(facade["features"].as_array().map(Vec::len), Some(2));
        assert_eq!(doc["dependencies"]["unrelated"].as_str(), Some("1"));
        assert_eq!(
            doc["dev-dependencies"]["renamed"]["path"].as_str(),
            root.join("uselesskey-test-server").to_str()
        );
        assert_eq!(
            doc["target"]["cfg(windows)"]["build-dependencies"]["uselesskey-core"]["path"].as_str(),
            root.join("uselesskey-core").to_str()
        );
        let version = FacadeDependency::Version("0.10.0".into());
        let doc: Table = toml::from_str(&select_dependencies(MANIFEST, &version)?)?;
        assert_eq!(
            doc["dependencies"]["uselesskey"]["version"].as_str(),
            Some("=0.10.0")
        );
        assert_eq!(
            doc["dev-dependencies"]["renamed"]["package"].as_str(),
            Some("uselesskey-test-server")
        );
        Ok(())
    }

    #[test]
    fn direct_facade_path_keeps_its_directory_and_selects_siblings() -> Result<()> {
        let root = Path::new("project/crates");
        let facade = root.join("consumer-selected-facade");
        let source = FacadeDependency::Path(facade.clone());
        let doc: Table = toml::from_str(&select_dependencies(MANIFEST, &source)?)?;
        assert_eq!(
            doc["dependencies"]["uselesskey"]["path"].as_str(),
            facade.to_str()
        );
        assert_eq!(
            doc["dev-dependencies"]["renamed"]["path"].as_str(),
            root.join("uselesskey-test-server").to_str()
        );
        Ok(())
    }

    #[cfg(unix)]
    #[test]
    fn non_utf8_facade_path_must_not_select_a_different_directory() {
        use std::os::unix::ffi::OsStrExt;
        let facade = Path::new("crates").join(std::ffi::OsStr::from_bytes(b"product-\xff"));
        let source = FacadeDependency::Path(facade);
        assert!(select_dependencies(MANIFEST, &source).is_err());
    }

    #[test]
    fn rejects_legacy_dependency_sections_in_root_and_target_tables() {
        for prefix in ["", "target.'cfg(unix)'."] {
            for section in ["dev_dependencies", "build_dependencies"] {
                let input = format!(
                    r#"[workspace]
[package]
edition = "2021"
[{prefix}{section}]
support = {{ package = "uselesskey-test-support", path = "../helper" }}"#
                );
                for source in [
                    FacadeDependency::Path("crates/uselesskey".into()),
                    FacadeDependency::Version("0.10.0".into()),
                ] {
                    assert!(
                        select_dependencies(&input, &source).is_err(),
                        "{prefix}{section}"
                    );
                }
            }
        }
    }

    #[test]
    fn rejects_workspace_helpers_aliases_and_overrides_in_both_modes() {
        for input in [
            r#"[dependencies]
uselesskey-test-support = { path = "../../../crates/uselesskey-test-support" }"#,
            r#"[dev-dependencies]
support = { package = "uselesskey-test-support", version = "0.9.1" }"#,
            r#"[target.'cfg(unix)'.dependencies]
helper = { path = "../helper" }"#,
            r#"[package]
workspace = "../workspace""#,
            r#"[patch.crates-io]
uselesskey = { path = "../workspace" }"#,
            r#"[dependencies]
uselesskey.workspace = true"#,
            r#"[dependencies]
uselesskey = { git = "https://example.invalid/product", version = "0.9.1" }"#,
        ] {
            for source in [
                FacadeDependency::Path("crates/uselesskey".into()),
                FacadeDependency::Version("0.9.1".into()),
            ] {
                assert!(select_dependencies(&format!("[workspace]\n{input}"), &source).is_err());
            }
        }
    }

    #[test]
    fn rejects_cargo_configuration_before_copying_registry_dependencies() -> Result<()> {
        let project = tempfile::tempdir()?;
        fs::write(project.path().join("Cargo.toml"), MANIFEST)?;
        fs::create_dir(project.path().join(".cargo"))?;
        fs::write(
            project.path().join(".cargo/config.toml"),
            "[patch.crates-io]",
        )?;
        assert!(prepare(project.path(), &FacadeDependency::Version("0.9.1".into())).is_err());
        Ok(())
    }

    #[test]
    fn every_portable_manifest_is_independent_before_selection() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .context("no workspace")?;
        let mut actual = std::collections::BTreeSet::new();
        for entry in fs::read_dir(root.join("examples/external"))? {
            let entry = entry?;
            if entry.path().join("Cargo.toml").is_file() {
                actual.insert(entry.file_name());
            }
        }
        for example in super::super::EXTERNAL_EXAMPLES {
            ensure!(
                actual.remove(std::ffi::OsStr::new(example.name)),
                "missing or duplicated example {}",
                example.name
            );
            let manifest = fs::read_to_string(root.join(example.source_dir).join("Cargo.toml"))?;
            select_dependencies(&manifest, &FacadeDependency::Version("0.9.1".into()))
                .with_context(|| format!("check standalone example {}", example.name))?;
        }
        ensure!(
            actual.is_empty(),
            "unclassified external projects: {actual:?}"
        );
        Ok(())
    }
}
