use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;

use uselesskey_feature_grid::{CORE_FEATURE_MATRIX, FeatureSet};

use crate::build_graph::{self, Artifacts, Environment, Graph, Product};
use crate::target_output;

const ECONOMICS_JSON_PATH: &str = "target/xtask/economics/latest.json";
const ECONOMICS_MARKDOWN_PATH: &str = "target/xtask/economics/latest.md";
const ECONOMICS_DOCS_PATH: &str = "docs/reference/dependency-economics.md";
const LOCK_DIR: &str = "target/economics.lock";

pub(super) const LIGHTWEIGHT_FACADE: &[&str] = &["token", "entropy", "default", "no-default"];

#[derive(Clone, Copy)]
struct Lane {
    use_case: &'static str,
    recommended_lane: &'static str,
    package: &'static str,
    facade: Option<&'static FeatureSet>,
    smoke_args: Option<&'static [&'static str]>,
}

const LANES: &[Lane] = &[
    Lane {
        use_case: "entropy-only",
        recommended_lane: "uselesskey-entropy",
        package: "uselesskey-entropy",
        facade: None,
        smoke_args: Some(&["test", "-p", "uselesskey-entropy"]),
    },
    Lane {
        use_case: "token-shape-only",
        recommended_lane: "uselesskey-token",
        package: "uselesskey-token",
        facade: None,
        smoke_args: Some(&["test", "-p", "uselesskey-token", "--lib"]),
    },
    Lane {
        use_case: "runtime-rsa",
        recommended_lane: "uselesskey-rsa",
        package: "uselesskey-rsa",
        facade: None,
        smoke_args: Some(&["test", "-p", "uselesskey-rsa", "--lib"]),
    },
    Lane {
        use_case: "build-time-shape-fixtures",
        recommended_lane: "uselesskey-cli materialize (shape-only)",
        package: "materialize-shape-buildrs-example",
        facade: None,
        smoke_args: Some(&["test", "-p", "materialize-shape-buildrs-example"]),
    },
    Lane {
        use_case: "build-time-rsa-fixtures",
        recommended_lane: "uselesskey-cli materialize (rsa)",
        package: "materialize-buildrs-example",
        facade: None,
        smoke_args: Some(&["test", "-p", "materialize-buildrs-example"]),
    },
];

#[derive(Debug, Serialize)]
struct EconomicsReport {
    schema_version: u32,
    environment: Environment,
    entries: Vec<EconomicsEntry>,
}

#[derive(Debug, Serialize)]
struct EconomicsEntry {
    use_case: String,
    recommended_lane: String,
    package: String,
    dependency_count: Option<usize>,
    graph: Option<Graph>,
    first_artifacts: Option<Artifacts>,
    repeat_artifacts: Option<Artifacts>,
    lightweight_guard: bool,
    first_check_ms: u64,
    repeat_check_ms: u64,
    check_status: String,
    smoke_status: String,
    check_command: String,
    smoke_command: Option<String>,
    details: Option<String>,
}

impl Lane {
    fn facade(row: &'static FeatureSet) -> Self {
        Self {
            package: "uselesskey",
            use_case: row.name,
            recommended_lane: "uselesskey",
            facade: Some(row),
            smoke_args: None,
        }
    }

    fn guarded(&self) -> bool {
        self.facade.is_some() || matches!(self.package, "uselesskey-token" | "uselesskey-entropy")
    }

    fn check(&self, target: Option<&str>) -> Result<CommandRun> {
        let mut args = vec![
            "check",
            "--locked",
            "-p",
            self.package,
            build_graph::MESSAGE_FORMAT,
        ];
        if let Some(target) = target {
            args.extend(["--target", target]);
        }
        if let Some(row) = self.facade {
            args.extend(row.cargo_args);
        }
        run_cargo(&args, Some(self))
    }

    fn validate(&self, graph: &Graph) -> Result<()> {
        if !self.guarded() {
            return Ok(());
        }
        let product = |name: &str, features: &[&str]| Product {
            name: name.to_owned(),
            features: features.iter().map(|s| s.to_string()).collect(),
            from_checkout: true,
        };
        let mut expected = BTreeSet::from([product("uselesskey-core", &["default", "std"])]);
        if let Some(row) = self.facade {
            let feature = (row.name != "no-default").then_some(row.name);
            expected.insert(product("uselesskey", feature.as_slice()));
            if matches!(row.name, "token" | "entropy") {
                expected.insert(product(&format!("uselesskey-{}", row.name), &[]));
            }
        } else {
            expected.insert(product(self.package, &[]));
        }
        ensure!(
            graph.products == expected,
            "unexpected product origins or features for {}: expected {expected:?}, got {:?}",
            self.use_case,
            graph.products
        );
        // Include transitive and renamed dependencies and build tools. The
        // core's blake3 build legitimately uses cc.
        for name in &graph.packages {
            let forbidden = matches!(
                name.as_str(),
                "rsa"
                    | "pgp"
                    | "sequoia-openpgp"
                    | "ring"
                    | "rustls"
                    | "openssl"
                    | "native-tls"
                    | "rcgen"
                    | "x509-parser"
                    | "jsonwebtoken"
                    | "tonic"
                    | "p256"
                    | "p384"
                    | "ecdsa"
                    | "ed25519-dalek"
                    | "ssh-key"
            ) || name.starts_with("aws-lc-")
                || name.starts_with("rustls-")
                || name.starts_with("openssl-");
            ensure!(!forbidden, "{} unexpectedly compiled {name}", self.use_case);
        }
        Ok(())
    }
}

pub(super) fn check_facade(row: &'static FeatureSet) -> Result<()> {
    let run = Lane::facade(row).check(None)?;
    if let Some(detail) = run.details {
        bail!("{}: {detail}", run.command);
    }
    Ok(())
}

struct CommandRun {
    command: String,
    duration_ms: u64,
    details: Option<String>,
    graph: Option<Graph>,
    artifacts: Option<Artifacts>,
}

fn run_cargo(args: &[&str], check: Option<&Lane>) -> Result<CommandRun> {
    let command = format!("cargo {}", args.join(" "));
    let start = Instant::now();
    let output = Command::new("cargo")
        .args(args)
        .output()
        .with_context(|| format!("failed to run `{command}`"))?;
    let mut run = CommandRun {
        command,
        duration_ms: start.elapsed().as_millis() as u64,
        details: None,
        graph: None,
        artifacts: None,
    };
    if !output.status.success() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        run.details = Some(format!("Cargo failed with {}", output.status));
    } else if let Some(lane) = check {
        match build_graph::read(&output.stdout, &crate::workspace_root_path(), lane.package) {
            Ok((graph, counts)) => {
                run.details = lane.validate(&graph).err().map(|err| err.to_string());
                run.graph = Some(graph);
                run.artifacts = Some(counts);
            }
            Err(err) => run.details = Some(err.to_string()),
        }
    }
    Ok(run)
}

fn measure(lane: &Lane, target: &str) -> Result<EconomicsEntry> {
    let name = lane.facade.map_or_else(
        || lane.use_case.to_owned(),
        |row| format!("facade-{}", row.name),
    );
    eprintln!("==> economics {name}");
    let first = lane.check(Some(target))?;
    let repeat = lane.check(Some(target))?;
    let mut details = Vec::new();
    if let Some(detail) = &first.details {
        details.push(format!("first-check: {detail}"));
    }
    if let Some(detail) = &repeat.details {
        details.push(format!("repeat-check: {detail}"));
    }
    if first.graph.is_some() && repeat.graph.is_some() && first.graph != repeat.graph {
        details.push("the repeated check resolved a different graph".to_owned());
    }
    let checks_ok = details.is_empty();
    let mut smoke_command = None;
    let smoke_status = match lane.smoke_args {
        Some(args) if checks_ok => {
            let mut args = args.to_vec();
            args.extend(["--locked", "--target", target]);
            let smoke = run_cargo(&args, None)?;
            smoke_command = Some(smoke.command);
            if let Some(detail) = smoke.details {
                details.push(format!("smoke: {detail}"));
                "failed"
            } else {
                "ok"
            }
        }
        Some(_) => "skipped",
        None => "n/a",
    };

    Ok(EconomicsEntry {
        use_case: name,
        recommended_lane: lane.recommended_lane.to_string(),
        package: lane.package.to_string(),
        dependency_count: first.graph.as_ref().map(|g| g.packages.len() - 1),
        graph: first.graph,
        first_artifacts: first.artifacts,
        repeat_artifacts: repeat.artifacts,
        lightweight_guard: lane.guarded(),
        first_check_ms: first.duration_ms,
        repeat_check_ms: repeat.duration_ms,
        check_status: if checks_ok { "ok" } else { "failed" }.to_string(),
        smoke_status: smoke_status.to_owned(),
        check_command: first.command,
        smoke_command,
        details: (!details.is_empty()).then(|| details.join(" | ")),
    })
}

pub fn economics_cmd() -> Result<()> {
    let root = crate::workspace_root_path();
    let _output_lock = acquire_output_lock(&root)?;
    let environment = Environment::detect("dev")?;
    let mut entries = Vec::new();
    for &name in LIGHTWEIGHT_FACADE {
        let row = CORE_FEATURE_MATRIX
            .iter()
            .find(|row| row.name == name)
            .with_context(|| format!("missing feature grid row {name}"))?;
        entries.push(measure(&Lane::facade(row), &environment.target)?);
    }
    for lane in LANES {
        entries.push(measure(lane, &environment.target)?);
    }

    let report = EconomicsReport {
        schema_version: 2,
        environment,
        entries,
    };
    write_json_report(Path::new(ECONOMICS_JSON_PATH), &report)?;
    write_markdown_report(
        Path::new(ECONOMICS_MARKDOWN_PATH),
        render_table_markdown(&report, &root),
    )?;

    println!(
        "economics: wrote {} and {}",
        ECONOMICS_JSON_PATH, ECONOMICS_MARKDOWN_PATH
    );
    if let Some(issue) = report
        .entries
        .iter()
        .find_map(|entry| entry.details.as_ref())
    {
        bail!("economics failed: {issue}")
    }

    write_markdown_report(
        Path::new(ECONOMICS_DOCS_PATH),
        render_docs_markdown(&report),
    )?;
    Ok(())
}

fn acquire_output_lock(root: &Path) -> Result<target_output::TargetOutputLock> {
    target_output::acquire_lock(root, LOCK_DIR, "economics")
}

fn render_table_markdown(report: &EconomicsReport, root: &Path) -> String {
    let counts = |artifacts: &Option<Artifacts>| {
        artifacts.as_ref().map_or_else(
            || "n/a".to_owned(),
            |a| format!("{}/{}", a.rebuilt, a.fresh),
        )
    };
    let env = &report.environment;
    let mut out = format!(
        "{} · {} · {} · {}\n\n",
        env.rustc, env.cargo, env.target, env.profile
    );
    out.push_str("| use case | recommended lane | dep count | first ms | rebuilt/fresh | repeat ms | rebuilt/fresh | check | smoke |\n");
    out.push_str("| --- | --- | ---: | ---: | ---: | ---: | ---: | --- | --- |\n");
    for entry in &report.entries {
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
            entry.use_case,
            entry.recommended_lane,
            entry
                .dependency_count
                .map_or_else(|| "n/a".to_string(), |n| n.to_string()),
            entry.first_check_ms,
            counts(&entry.first_artifacts),
            entry.repeat_check_ms,
            counts(&entry.repeat_artifacts),
            entry.check_status,
            entry.smoke_status
        ));
    }
    out.push_str("\n[Economics JSON](latest.json)");
    if root.join("target/xtask/receipt.json").is_file() {
        out.push_str(" · [Shared xtask receipt](../receipt.json)");
    }
    if root.join(crate::PERF_LATEST_PATH).is_file() {
        out.push_str(" · [Latest benchmark JSON](../perf/latest.json)");
    }
    out.push('\n');
    out
}

fn render_docs_table_markdown(report: &EconomicsReport) -> String {
    let mut out = String::from("| use case | recommended lane | check | smoke |\n");
    out.push_str("| --- | --- | --- | --- |\n");
    for entry in &report.entries {
        out.push_str(&format!(
            "| {} | {} | {} | {} |\n",
            entry.use_case,
            entry.recommended_lane,
            if entry.lightweight_guard {
                "compile + graph"
            } else {
                "compile"
            },
            entry.smoke_status
        ));
    }
    out
}

fn render_docs_markdown(report: &EconomicsReport) -> String {
    format!(
        r#"# Dependency Economics

Run these commands from the repository root on the pinned toolchain.

```bash
cargo xtask feature-matrix
cargo xtask perf --compare
cargo xtask economics
```

Open `target/xtask/economics/latest.md` for the measured comparison and links
to the available local receipts. Check the revision in each file before comparing runs.

| Command | Machine receipt |
| --- | --- |
| `feature-matrix` | `target/xtask/receipt.json` |
| [`perf --compare`](../ci/test-evidence-lanes.md#performance-evidence) | `target/xtask/perf/latest.json` |
| `economics` | `target/xtask/economics/latest.json` |

Save each receipt before rerunning its command. Other xtask commands can overwrite the matrix receipt.

## Checked configurations

{}
The four facade rows use the [feature grid](../../crates/uselesskey-feature-grid/src/lib.rs).
`default` selects the empty default set. The other three disable defaults.
The graph checks require the local core with `default,std` and only the selected
product and feature set. They also reject known unrelated crypto, TLS and native
stacks among compiled dependencies, including renamed and build dependencies.
Counts cover distinct package names excluding the root. Test-only dependencies
of a later smoke test do not contribute.

## Reading the measurements

Economics runs one pair of locked `cargo check` invocations per row on the host
target. It records compiler, profile, optimization level, commands, selected
product features, elapsed milliseconds and rebuilt/fresh Cargo artifact counts.
Rows share build outputs. To measure a cold token check on Linux, first run
`cargo build --locked -p xtask`, then
`CARGO_TARGET_DIR="$(mktemp -d)" target/debug/xtask economics`.
In that run only the leading facade-token row starts with an empty artifact directory.
Registry and OS caches may be warm. Checking omits final code generation.

The release benchmark builds the `full` facade. Its `token.deterministic.*`
scenarios time three operations separately over 300 paired samples per process.
`setup` constructs a deterministic factory, `miss` generates the first API key
and `hit` repeats the same request on that factory. The benchmark checks shared
storage outside the timed intervals. Tests also compare exact output across
reordered requests and after clearing the cache. These timings are advisory.
Random mode carries no cross-process equality guarantee.

The [AWS-LC adapter](../../crates/uselesskey-aws-lc-rs/Cargo.toml) opts into
native tooling through `native`. Its Windows NASM prerequisite is specific to
that configuration. For the [portable core](../../crates/uselesskey-core/README.md),
check `cargo build --locked -p uselesskey-core --lib --no-default-features --target thumbv7em-none-eabi`
with that target installed. Host measurements do not establish cross-target support.
"#,
        render_docs_table_markdown(report)
    )
}

fn write_json_report(path: &Path, report: &EconomicsReport) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    let json =
        serde_json::to_string_pretty(report).context("failed to serialize economics JSON")?;
    fs::write(path, json).with_context(|| format!("failed to write {}", path.display()))
}

fn write_markdown_report(path: &Path, markdown: String) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(path, markdown).with_context(|| format!("failed to write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_graph() -> Graph {
        Graph {
            opt_level: "2".to_owned(),
            packages: ["uselesskey", "uselesskey-token", "uselesskey-core", "cc"]
                .into_iter()
                .map(str::to_owned)
                .collect(),
            products: [
                ("uselesskey", vec!["token"]),
                ("uselesskey-core", vec!["default", "std"]),
                ("uselesskey-token", vec![]),
            ]
            .into_iter()
            .map(|(name, features)| Product {
                name: name.to_owned(),
                features: features.into_iter().map(str::to_owned).collect(),
                from_checkout: true,
            })
            .collect(),
        }
    }

    #[test]
    fn guard_requires_exact_checkout_products_and_features() -> Result<()> {
        let row = CORE_FEATURE_MATRIX
            .iter()
            .find(|r| r.name == "token")
            .context("token row")?;
        let lane = Lane::facade(row);
        lane.validate(&token_graph())?;
        for other in CORE_FEATURE_MATRIX
            .iter()
            .filter(|r| r.name != "token" && LIGHTWEIGHT_FACADE.contains(&r.name))
        {
            assert!(Lane::facade(other).validate(&token_graph()).is_err());
        }
        let mut graph = token_graph();
        graph.products.retain(|p| p.name != "uselesskey-token");
        assert!(lane.validate(&graph).is_err());
        graph.products.insert(Product {
            name: "uselesskey-token".into(),
            features: vec![],
            from_checkout: false,
        });
        assert!(lane.validate(&graph).is_err());
        let mut graph = token_graph();
        graph.products.insert(Product {
            name: "uselesskey-rsa".into(),
            features: vec![],
            from_checkout: true,
        });
        assert!(lane.validate(&graph).is_err());
        Ok(())
    }

    #[test]
    fn direct_product_rejects_unrelated_transitive_stacks() -> Result<()> {
        let lane = LANES
            .iter()
            .find(|l| l.package == "uselesskey-token")
            .context("direct token lane")?;
        let mut graph = token_graph();
        graph.products.retain(|p| p.name != "uselesskey");
        graph.packages.remove("uselesskey");
        lane.validate(&graph)?;
        for name in [
            "rsa",
            "pgp",
            "ring",
            "rustls",
            "aws-lc-sys",
            "openssl-sys",
            "native-tls",
        ] {
            graph.packages.insert(name.to_owned());
            assert!(lane.validate(&graph).is_err(), "accepted {name}");
            graph.packages.remove(name);
        }
        Ok(())
    }

    fn example_report() -> EconomicsReport {
        EconomicsReport {
            schema_version: 2,
            environment: Environment::default(),
            entries: vec![EconomicsEntry {
                use_case: "entropy-only".to_string(),
                recommended_lane: "uselesskey-entropy".to_string(),
                package: "uselesskey-entropy".to_string(),
                dependency_count: Some(4),
                graph: None,
                first_artifacts: Some(Artifacts {
                    rebuilt: 5,
                    fresh: 0,
                }),
                repeat_artifacts: Some(Artifacts {
                    rebuilt: 0,
                    fresh: 5,
                }),
                lightweight_guard: true,
                first_check_ms: 1000,
                repeat_check_ms: 250,
                check_status: "ok".to_string(),
                smoke_status: "ok".to_string(),
                check_command: "cargo check -p uselesskey-entropy".to_string(),
                smoke_command: None,
                details: None,
            }],
        }
    }

    #[test]
    fn markdown_links_only_available_local_receipts() -> Result<()> {
        let root = tempfile::tempdir()?;
        let markdown = render_table_markdown(&example_report(), root.path());
        assert!(markdown.contains("| use case | recommended lane | dep count |"));
        assert!(markdown.contains(
            "| entropy-only | uselesskey-entropy | 4 | 1000 | 5/0 | 250 | 0/5 | ok | ok |"
        ));
        assert!(markdown.contains("(latest.json)"));
        assert!(!markdown.contains("(../"));
        fs::create_dir_all(root.path().join("target/xtask/perf"))?;
        fs::write(root.path().join("target/xtask/receipt.json"), "{}")?;
        fs::write(root.path().join(crate::PERF_LATEST_PATH), "{}")?;
        let markdown = render_table_markdown(&example_report(), root.path());
        assert!(markdown.contains("(../receipt.json)"));
        assert!(markdown.contains("(../perf/latest.json)"));
        Ok(())
    }

    #[test]
    fn docs_markdown_contains_regen_command() {
        let markdown = render_docs_markdown(&example_report());
        assert!(markdown.contains("cargo xtask economics"));
        assert!(markdown.contains("cargo xtask perf --compare"));
        assert!(markdown.contains(ECONOMICS_JSON_PATH));
        assert!(markdown.contains("target/xtask/perf/latest.json"));
        assert!(!markdown.contains("](../../target/"));
        assert!(markdown.contains("# Dependency Economics"));
    }

    #[test]
    fn docs_markdown_omits_timing_columns() {
        let markdown = render_docs_markdown(&example_report());
        assert!(markdown.contains("| use case | recommended lane | check | smoke |"));
        assert!(markdown.contains("| compile + graph | ok |\n\nThe four facade"));
        assert!(!markdown.contains("first ms"));
        assert!(!markdown.contains("repeat ms"));
        assert!(!markdown.contains("dep count"));
    }

    #[test]
    fn economics_output_lock_is_target_local() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let _lock = acquire_output_lock(dir.path())?;

        assert!(dir.path().join(LOCK_DIR).is_dir());
        Ok(())
    }
}
