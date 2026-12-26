//! Validate Cargo's resolved graph before running any copied project's tests.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{self, Receiver};

use anyhow::{Context, Result, anyhow, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{
    CHILD_COMMAND_TIMEOUT, ExternalAdoptionSmokeReceipt, ExternalExample, FacadeDependency,
    StepOutput, TestPlan, run_command_step_with_timeout,
};
use crate::PUBLISH_CRATES;

const CRATES_IO: &str = "registry+https://github.com/rust-lang/crates.io-index";
const MAX_METADATA_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Serialize)]
pub(super) struct Product {
    pub(super) name: String,
    pub(super) version: String,
    manifest_path: PathBuf,
    features: Vec<String>,
    #[serde(flatten)]
    origin: Origin,
}

#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
enum Origin {
    Path {
        path: PathBuf,
    },
    Registry {
        source: &'static str,
        #[serde(skip_serializing_if = "Option::is_none")]
        checksum: Option<String>,
    },
}

#[derive(Deserialize)]
struct Metadata {
    packages: Vec<Package>,
    resolve: Resolve,
}

#[derive(Deserialize)]
struct Package {
    id: String,
    name: String,
    version: String,
    // Require explicit null for a path package. Missing is not evidence.
    source: Value,
    checksum: Option<String>,
    manifest_path: PathBuf,
    targets: Vec<Target>,
}

#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    test: bool,
}

#[derive(Deserialize)]
struct Resolve {
    root: String,
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Node {
    id: String,
    dependencies: Vec<String>,
    features: Vec<String>,
}

// Drain while Cargo runs, but never block beyond the same command deadline
// waiting for EOF (a descendant might have inherited the write end).
pub(super) fn read_metadata(reader: impl Read + Send + 'static) -> Receiver<Result<Vec<u8>>> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(read_bounded(reader));
    });
    rx
}

fn read_bounded(reader: impl Read) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    reader
        .take(MAX_METADATA_BYTES + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 <= MAX_METADATA_BYTES,
        "Cargo metadata exceeds size limit"
    );
    Ok(bytes)
}

pub(super) fn resolve(
    example: &ExternalExample,
    source: &FacadeDependency,
    project: &Path,
    target: &Path,
    logs: &Path,
    receipt: &mut ExternalAdoptionSmokeReceipt,
) -> Result<Vec<Product>> {
    let mut cmd = Command::new("cargo");
    cmd.args([
        "metadata",
        "--format-version",
        "1",
        "--filter-platform",
        "host-tuple",
    ])
    .current_dir(project)
    .env("CARGO_TARGET_DIR", target);
    let mut raw = Vec::new();
    let log = run_command_step_with_timeout(
        receipt,
        &format!("metadata-{}", example.name),
        cmd,
        project,
        logs,
        &[],
        StepOutput::Metadata(CHILD_COMMAND_TIMEOUT, &mut raw),
    )?;
    let home = std::env::var_os("CARGO_HOME")
        .filter(|value| !value.is_empty())
        .map(|path| project.join(path))
        .or_else(|| std::env::home_dir().map(|path| path.join(".cargo")));
    let products = validate(&raw, source, project, example.tests, home.as_deref())?;
    fs::write(log, serde_json::to_vec_pretty(&products)?)?;
    Ok(products)
}

fn validate(
    raw: &[u8],
    source: &FacadeDependency,
    project: &Path,
    tests: TestPlan,
    cargo_home: Option<&Path>,
) -> Result<Vec<Product>> {
    // Never propagate parser diagnostics containing raw metadata values.
    let Metadata { packages, resolve } =
        serde_json::from_slice(raw).map_err(|_| anyhow!("invalid Cargo metadata format 1"))?;
    let nodes: BTreeMap<_, _> = resolve.nodes.iter().map(|n| (&n.id, n)).collect();
    let ids: BTreeSet<_> = packages.iter().map(|p| &p.id).collect();
    ensure!(
        nodes.len() == resolve.nodes.len()
            && ids.len() == packages.len()
            && nodes.keys().all(|id| ids.contains(id))
            && resolve
                .nodes
                .iter()
                .all(|n| n.dependencies.iter().all(|id| nodes.contains_key(id))),
        "incomplete or ambiguous Cargo resolution"
    );
    let root = nodes
        .get(&resolve.root)
        .context("missing Cargo root node")?;
    let consumer = packages
        .iter()
        .find(|p| p.id == resolve.root)
        .context("missing consumer")?;
    ensure!(
        consumer.source.is_null()
            && consumer.manifest_path.is_absolute()
            && consumer.manifest_path.canonicalize()?
                == project.join("Cargo.toml").canonicalize()?,
        "metadata did not resolve the copied project"
    );
    // Cargo can list an explicitly selected target even with test = false.
    // A same-named case in a different target must not stand in for it.
    ensure!(
        matches!(tests, TestPlan::CompileOnly([]))
            || consumer.targets.iter().any(|target| {
                target.test
                    && match tests {
                        TestPlan::Integration(name, _) => {
                            target.kind == ["test"] && target.name == name
                        }
                        _ => target.kind == ["lib"],
                    }
            }),
        "the declared target is not enabled for default cargo test"
    );
    let mut products = Vec::new();
    let mut direct = false;
    for package in packages {
        // The standalone package itself also has a uselesskey- prefix.
        if package.id == resolve.root || !package.name.starts_with("uselesskey") {
            continue;
        }
        let name = &package.name;
        ensure!(
            PUBLISH_CRATES.contains(&name.as_str()),
            "unexpected private product package"
        );
        ensure!(
            package.manifest_path.is_absolute() && package.manifest_path.ends_with("Cargo.toml"),
            "invalid product manifest path"
        );
        let node = nodes
            .get(&package.id)
            .context("missing product resolution node")?;
        direct |= root.dependencies.contains(&package.id);
        let mut manifest_path = package.manifest_path;
        let origin = match source {
            FacadeDependency::Path(facade) => {
                ensure!(
                    package.source.is_null(),
                    "{name} must resolve to a path in the selected checkout"
                );
                let path = if name == "uselesskey" {
                    facade.clone()
                } else {
                    facade
                        .parent()
                        .context("missing crates directory")?
                        .join(name)
                };
                manifest_path = manifest_path.canonicalize()?;
                ensure!(
                    manifest_path == path.join("Cargo.toml"),
                    "{name} resolved outside the selected checkout"
                );
                Origin::Path { path }
            }
            FacadeDependency::Version(version) => {
                ensure!(
                    package.source.as_str() == Some(CRATES_IO),
                    "{name} must resolve to crates.io"
                );
                ensure!(
                    &package.version == version,
                    "{name} did not resolve to the requested version"
                );
                // A Cargo directory source replacement keeps the crates.io ID.
                // Require the actual registry/src/<index>/<name>-<version> tree.
                let registry = cargo_home
                    .context("missing Cargo home")?
                    .join("registry/src")
                    .canonicalize()?;
                manifest_path = manifest_path.canonicalize()?;
                let relative = manifest_path
                    .strip_prefix(&registry)
                    .with_context(|| format!("{name} resolved outside the Cargo registry cache"))?;
                ensure!(
                    relative.components().count() == 3
                        && relative
                            .ends_with(Path::new(&format!("{name}-{version}")).join("Cargo.toml")),
                    "unexpected registry manifest location for {name}"
                );
                if let Some(checksum) = &package.checksum {
                    ensure!(
                        checksum.len() == 64 && checksum.bytes().all(|b| b.is_ascii_hexdigit()),
                        "invalid registry checksum"
                    );
                }
                Origin::Registry {
                    source: CRATES_IO,
                    checksum: package.checksum,
                }
            }
        };
        products.push(Product {
            name: package.name,
            version: package.version,
            manifest_path,
            features: node.features.clone(),
            origin,
        });
    }
    ensure!(
        !tests.behavioral() || direct,
        "consumer resolved no direct product dependency"
    );
    Ok(products)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const PLAN: TestPlan = TestPlan::Library(&["exercise"]);

    fn graph(root: &Path, source: Value) -> Result<Value> {
        let mut packages = Vec::new();
        for name in [
            "uselesskey-external-consumer",
            "uselesskey",
            "uselesskey-core",
        ] {
            let consumer = name == "uselesskey-external-consumer";
            let dir = if consumer {
                root.to_path_buf()
            } else if source == CRATES_IO {
                root.join("registry/src/index")
                    .join(format!("{name}-0.10.0"))
            } else {
                root.join("crates").join(name)
            };
            fs::create_dir_all(&dir)?;
            let manifest = dir.join("Cargo.toml");
            fs::write(&manifest, "")?;
            packages.push(json!({
                "id": name, "name": name, "version": "0.10.0", "manifest_path": manifest,
                "source": if consumer { Value::Null } else { source.clone() },
                "targets": [{"name": name, "kind": ["lib"], "test": true}],
                "metadata": { "description": "must-not-be-copied" },
            }));
        }
        Ok(json!({
            "packages": packages,
            "resolve": { "root": "uselesskey-external-consumer", "nodes": [
                {"id": "uselesskey-external-consumer", "dependencies": ["uselesskey"], "features": []},
                {"id": "uselesskey", "dependencies": ["uselesskey-core"], "features": ["rsa"]},
                {"id": "uselesskey-core", "dependencies": [], "features": ["std"]},
            ]}
        }))
    }

    #[test]
    fn path_checks_transitive_products_and_rejects_helpers_and_wrong_checkouts() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let project = temp.path();
        let source = FacadeDependency::Path(project.canonicalize()?.join("crates/uselesskey"));
        let metadata = graph(project, Value::Null)?;
        let check = |doc: &Value| validate(&serde_json::to_vec(doc)?, &source, project, PLAN, None);
        let products = check(&metadata)?;
        assert_eq!(products.len(), 2);
        let core = products
            .iter()
            .find(|p| p.name == "uselesskey-core")
            .context("missing transitive core")?;
        assert_eq!(core.features, ["std"]);
        assert_eq!(
            core.manifest_path,
            project
                .join("crates/uselesskey-core/Cargo.toml")
                .canonicalize()?
        );
        for (field, replacement) in [
            ("source", json!(CRATES_IO)),
            ("manifest_path", json!(project.join("Cargo.toml"))),
            ("name", json!("uselesskey-test-support")),
            ("name", json!("uselesskey-external-unrelated")),
        ] {
            let mut wrong = metadata.clone();
            wrong["packages"][2][field] = replacement;
            assert!(check(&wrong).is_err(), "unexpected {field}");
        }
        Ok(())
    }

    #[test]
    fn version_checks_exact_registry_identity_and_redacts_other_sources() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let project = temp.path();
        let source = FacadeDependency::Version("0.10.0".into());
        let mut metadata = graph(project, json!(CRATES_IO))?;
        metadata["packages"][1]["checksum"] = json!("a".repeat(64));
        let check = |doc: &Value| {
            validate(
                &serde_json::to_vec(doc)?,
                &source,
                project,
                PLAN,
                Some(project),
            )
        };
        let products = serde_json::to_value(check(&metadata)?)?;
        assert_eq!(products[0]["version"], "0.10.0");
        assert_eq!(products[0]["kind"], "registry");
        assert_eq!(products[0]["source"], CRATES_IO);
        assert_eq!(products[0]["checksum"], "a".repeat(64));
        assert!(!products.to_string().contains("must-not-be-copied"));
        for (field, replacement) in [
            ("source", Value::Null),
            // cargo vendor preserves source and package ID for local replacements.
            ("manifest_path", json!(project.join("Cargo.toml"))),
            (
                "source",
                json!("registry+https://must-not-be-copied.invalid"),
            ),
            ("source", json!("git+https://must-not-be-copied.invalid")),
            ("version", json!("0.9.1")),
            ("checksum", json!("must-not-be-copied")),
            ("name", json!("uselesskey-test-support")),
        ] {
            let mut wrong = metadata.clone();
            wrong["packages"][2][field] = replacement;
            let error = check(&wrong)
                .err()
                .context("accepted invalid registry origin")?;
            assert!(!error.to_string().contains("must-not-be-copied"));
        }
        Ok(())
    }

    #[test]
    fn the_listed_target_must_run_by_default() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let project = temp.path();
        let source = FacadeDependency::Path(project.canonicalize()?.join("crates/uselesskey"));
        let mut metadata = graph(project, Value::Null)?;
        metadata["packages"][0]["targets"] = json!([
            {"name": "consumer", "kind": ["lib"], "test": false},
            {"name": "additional", "kind": ["test"], "test": true}
        ]);
        let bytes = serde_json::to_vec(&metadata)?;
        let check = |plan| validate(&bytes, &source, project, plan, None);
        assert!(check(PLAN).is_err());
        assert!(check(TestPlan::Integration("missing", &["exercise"])).is_err());
        check(TestPlan::Integration("additional", &["exercise"]))?;
        Ok(())
    }

    #[test]
    fn incomplete_or_rootless_resolution_is_not_origin_evidence() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let project = temp.path();
        let source = FacadeDependency::Version("0.10.0".into());
        let mut metadata = graph(project, json!(CRATES_IO))?;
        let check = |doc: &Value| {
            validate(
                &serde_json::to_vec(doc)?,
                &source,
                project,
                PLAN,
                Some(project),
            )
        };
        let mut missing = metadata.clone();
        missing["packages"]
            .as_array_mut()
            .context("packages")?
            .pop();
        assert!(check(&missing).is_err());
        metadata["resolve"]["nodes"][0]["dependencies"] = json!([]);
        assert!(check(&metadata).is_err());
        metadata["resolve"]["root"] = json!("uselesskey");
        assert!(check(&metadata).is_err());
        Ok(())
    }

    #[test]
    fn rejects_oversized_metadata_instead_of_parsing_a_prefix() {
        assert!(read_bounded(std::io::repeat(b' ')).is_err());
    }
}
