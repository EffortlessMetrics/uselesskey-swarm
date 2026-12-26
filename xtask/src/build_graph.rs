//! Evidence from the selected Cargo invocation. Workspace-wide metadata unifies
//! other members' features, and a plain `cargo tree` includes test dependencies.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

pub(super) const MESSAGE_FORMAT: &str = "--message-format=json-render-diagnostics";

#[derive(Debug, Serialize)]
#[cfg_attr(test, derive(Default))]
pub(super) struct Environment {
    git_sha: Option<String>,
    pub rustc: String,
    pub cargo: String,
    pub target: String,
    pub profile: &'static str,
}

impl Environment {
    pub fn detect(profile: &'static str) -> Result<Self> {
        fn version(program: &str) -> Result<String> {
            let executable =
                std::env::var_os(program.to_ascii_uppercase()).unwrap_or_else(|| program.into());
            let output = Command::new(executable).arg("--version").output()?;
            ensure!(output.status.success(), "{program} --version failed");
            Ok(String::from_utf8(output.stdout)?.trim().to_owned())
        }
        Ok(Self {
            git_sha: crate::git_head_sha().ok(),
            rustc: version("rustc")?,
            cargo: version("cargo")?,
            target: crate::host_target_triple()?,
            profile,
        })
    }
}

#[derive(Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Product {
    pub name: String,
    pub features: Vec<String>,
    pub from_checkout: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub(super) struct Graph {
    pub packages: BTreeSet<String>,
    pub products: BTreeSet<Product>,
    pub opt_level: String,
}

#[derive(Debug, Default, Serialize)]
pub(super) struct Artifacts {
    pub rebuilt: usize,
    pub fresh: usize,
}

#[derive(Deserialize)]
#[serde(tag = "reason", rename_all = "kebab-case")]
enum Message {
    CompilerArtifact {
        manifest_path: PathBuf,
        package_id: String,
        features: Vec<String>,
        target: Target,
        profile: Profile,
        fresh: bool,
    },
    BuildFinished {
        success: bool,
    },
    #[serde(other)]
    Other,
}

#[derive(Deserialize)]
struct Target {
    kind: Vec<String>,
}

#[derive(Deserialize)]
struct Profile {
    opt_level: String,
}

// Read the package name, even for renamed dependencies and libraries whose
// target name differs from the owning package. Never log the Cargo stream.
fn package_name(path: &Path) -> Result<String> {
    #[derive(Deserialize)]
    struct Manifest {
        package: Package,
    }
    #[derive(Deserialize)]
    struct Package {
        name: String,
    }
    let manifest: Manifest = toml::from_str(&fs::read_to_string(path)?)
        .map_err(|_| anyhow::anyhow!("invalid package manifest in Cargo artifacts"))?;
    Ok(manifest.package.name)
}

pub(super) fn read(bytes: &[u8], root: &Path, selected: &str) -> Result<(Graph, Artifacts)> {
    let crates = root.canonicalize()?.join("crates");
    let mut names = BTreeMap::new();
    let mut products = BTreeSet::new();
    let mut artifacts = Artifacts::default();
    let mut opt_level = None;
    let mut finished = false;
    for message in serde_json::Deserializer::from_slice(bytes).into_iter::<Message>() {
        let message = message.map_err(|_| anyhow::anyhow!("invalid Cargo build message"))?;
        ensure!(!finished, "unexpected output after Cargo build");
        match message {
            Message::CompilerArtifact {
                manifest_path,
                package_id,
                mut features,
                profile,
                target,
                fresh,
            } => {
                if fresh {
                    artifacts.fresh += 1;
                } else {
                    artifacts.rebuilt += 1;
                }
                let name = match names.entry(manifest_path.clone()) {
                    std::collections::btree_map::Entry::Occupied(entry) => entry.into_mut(),
                    std::collections::btree_map::Entry::Vacant(entry) => {
                        entry.insert(package_name(&manifest_path)?)
                    }
                };
                let is_root =
                    name == selected && target.kind.iter().any(|k| k == "lib" || k == "bin");
                if is_root || name.starts_with("uselesskey") {
                    let from_checkout = package_id.starts_with("path+file:")
                        && manifest_path.canonicalize()? == crates.join(&*name).join("Cargo.toml");
                    if is_root {
                        ensure!(from_checkout, "unexpected source for {selected}");
                        opt_level = Some(profile.opt_level);
                    }
                    if name.starts_with("uselesskey") {
                        features.sort_unstable();
                        products.insert(Product {
                            name: name.clone(),
                            features,
                            from_checkout,
                        });
                    }
                }
            }
            Message::BuildFinished { success } => {
                ensure!(success, "Cargo reported a failed build");
                finished = true;
            }
            Message::Other => {}
        }
    }
    ensure!(finished, "missing Cargo build completion");
    let graph = Graph {
        packages: names.into_values().collect(),
        products,
        opt_level: opt_level.context("missing selected package in Cargo artifacts")?,
    };
    Ok((graph, artifacts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn artifact(dir: &Path, name: &str, fresh: bool) -> Result<Value> {
        fs::create_dir_all(dir)?;
        let path = dir.join("Cargo.toml");
        fs::write(&path, format!("[package]\nname = '{name}'\n"))?;
        Ok(json!({
            "reason": "compiler-artifact", "manifest_path": path, "fresh": fresh,
            "package_id": "path+file:///sample#0.0.1", "features": [],
            "target": {"kind": ["lib"], "name": "different_lib_name"},
            "profile": {"opt_level": "2"}
        }))
    }

    #[test]
    fn reads_owning_packages_and_detects_a_foreign_product_on_cache_hits() -> Result<()> {
        let root = tempfile::tempdir()?;
        let selected = artifact(&root.path().join("crates/uselesskey"), "uselesskey", false)?;
        let foreign = artifact(&root.path().join("elsewhere"), "uselesskey-token", true)?;
        let renamed = artifact(&root.path().join("vendor/alias"), "ring", true)?;
        let input = format!(
            "{selected}\n{foreign}\n{renamed}\n{}",
            json!({"reason":"build-finished","success":true})
        );
        let (graph, counts) = read(input.as_bytes(), root.path(), "uselesskey")?;
        assert!(graph.packages.contains("ring"));
        assert!(
            graph
                .products
                .iter()
                .any(|p| p.name == "uselesskey-token" && !p.from_checkout)
        );
        assert_eq!((counts.rebuilt, counts.fresh), (1, 2));
        Ok(())
    }

    #[test]
    fn requires_a_successful_complete_build_of_the_local_root() -> Result<()> {
        let root = tempfile::tempdir()?;
        let mut selected = artifact(&root.path().join("crates/uselesskey"), "uselesskey", true)?;
        let done = json!({"reason":"build-finished","success":true});
        let failed = json!({"reason":"build-finished","success":false});
        let rejected = |input: String| read(input.as_bytes(), root.path(), "uselesskey").is_err();
        assert!(rejected(done.to_string()));
        assert!(rejected(selected.to_string()));
        assert!(rejected(format!("{selected}\n{failed}")));
        assert!(rejected(format!("{selected}\n{done}\n{selected}")));
        selected["package_id"] = json!("registry+example#uselesskey@0.0.1");
        assert!(rejected(format!("{selected}\n{done}")));
        Ok(())
    }
}
