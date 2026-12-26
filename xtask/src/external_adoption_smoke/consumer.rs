//! Test identities are owned by the example inventory, never learned from the run.

use std::process::Command;

use anyhow::{Result, ensure};
use serde::Serialize;

use super::origins::Product;

#[derive(Clone, Copy, Debug)]
pub(super) enum TestPlan {
    Library(&'static [&'static str]),
    Integration(&'static str, &'static [&'static str]),
    CompileOnly(&'static [&'static str]),
}

impl TestPlan {
    pub(super) fn behavioral(self) -> bool {
        !matches!(self, Self::CompileOnly(_))
    }

    pub(super) fn list_command(self) -> Command {
        // Bind the inventory to its target even when another suite uses
        // the same case names.
        let mut cmd = test_command();
        match self {
            Self::Integration(target, _) => cmd.args(["--test", target]),
            _ => cmd.arg("--lib"),
        };
        cmd.args(["--", "--list", "--format", "terse"]);
        cmd
    }
}

pub(super) fn test_command() -> Command {
    // Preserve the consumer's default cargo test suite. A failing integration
    // test or doctest must still fail a project whose named library tests pass.
    let mut cmd = Command::new("cargo");
    cmd.args(["test", "--locked", "--target", "host-tuple"])
        .env_remove("RUST_TEST_NOCAPTURE");
    cmd
}

#[derive(Debug, Serialize)]
pub(super) struct ConsumerProof {
    #[serde(skip)]
    behavioral: bool,
    pub(super) products: Vec<Product>,
    pub(super) coverage: &'static str,
    target: &'static str,
    expected_cases: &'static [&'static str],
    pub(super) expected_count: usize,
    discovered_count: Option<usize>,
    pub(super) executed_count: Option<usize>,
    executed_cases: Vec<&'static str>,
}

impl ConsumerProof {
    pub(super) fn new(tests: TestPlan) -> Self {
        let (target, expected_cases) = match tests {
            TestPlan::Library(cases) | TestPlan::CompileOnly(cases) => ("lib", cases),
            TestPlan::Integration(target, cases) => (target, cases),
        };
        Self {
            behavioral: tests.behavioral(),
            products: Vec::new(),
            coverage: "unverified",
            target,
            expected_cases,
            expected_count: expected_cases.len(),
            discovered_count: None,
            executed_count: None,
            executed_cases: Vec::new(),
        }
    }

    pub(super) fn check_listing(&mut self, output: &str) -> Result<()> {
        let listed: Vec<_> = output
            .lines()
            .filter_map(|line| line.strip_suffix(": test"))
            .collect();
        self.discovered_count = Some(listed.len());
        ensure!(
            !self.behavioral || self.expected_count > 0,
            "behavior requires a nonempty expected test inventory"
        );
        ensure!(
            self.expected_cases
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>()
                .len()
                == self.expected_count,
            "duplicate expected test case"
        );
        self.match_cases("discovered", &listed)
    }

    pub(super) fn check_execution(&mut self, output: &str) -> Result<()> {
        // Stable libtest on the MSRV reserves JSON for nightly. Require the
        // exact named successes, not an aggregate count or Cargo exit alone.
        ensure!(
            self.discovered_count == Some(self.expected_count),
            "test inventory was not verified"
        );
        // Ignore reasons can contain arbitrary text, including a newline
        // followed by what looks like a successful test result.
        ensure!(
            !output.lines().any(|line| line.starts_with("test ")
                && (line.contains(" ... ignored") || line.ends_with(" ... FAILED"))),
            "a listed test was ignored or failed"
        );
        let passed: Vec<_> = output
            .lines()
            .filter_map(|line| line.strip_prefix("test ")?.strip_suffix(" ... ok"))
            .collect();
        self.match_cases("passed", &passed)?;
        // Only report the validated set, in stable inventory order even if
        // libtest completed the cases in a different order.
        self.executed_count = Some(passed.len());
        self.executed_cases = self.expected_cases.to_vec();
        self.coverage = if self.behavioral {
            "behavior"
        } else {
            "compile-only"
        };
        Ok(())
    }

    fn match_cases(&self, stage: &str, actual: &[&str]) -> Result<()> {
        for case in self.expected_cases {
            ensure!(
                actual.iter().filter(|name| *name == case).count() == 1,
                "{} expected {case} exactly once, {stage} {} of {} tests",
                self.target,
                actual.len(),
                self.expected_count
            );
        }
        ensure!(
            actual.len() == self.expected_count,
            "{} {stage} {} tests, expected {}",
            self.target,
            actual.len(),
            self.expected_count
        );
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{
        ExternalExample, LOG_DIR, OutputFormat, REPORT_JSON, REPORT_MD, RunOptions,
        run_external_examples, run_with_matrix,
    };
    use super::*;
    use std::fs;

    #[test]
    fn discovery_requires_the_declared_cases_once_each() {
        for output in [
            "",
            "a: test\n",
            "a: test\nc: test\n",
            "a: test\na: test\n",
            "a: test\nb: test\nc: test\n",
        ] {
            let mut proof = ConsumerProof::new(TestPlan::Library(&["a", "b"]));
            assert!(proof.check_listing(output).is_err());
            assert_eq!(proof.executed_count, None);
            assert_eq!(proof.coverage, "unverified");
        }
        let mut duplicate = ConsumerProof::new(TestPlan::Library(&["a", "a"]));
        assert!(duplicate.check_listing("a: test\nb: test\n").is_err());
    }

    #[test]
    fn aggregate_pass_and_ignored_or_unrelated_tests_are_not_execution() -> Result<()> {
        for output in [
            "running 0 tests\n",
            "test result: ok. 2 passed; 0 failed; 0 ignored\n",
            "test a ... ok\ntest b ... ignored, unsupported\n",
            "test a ... ok\ntest b ... ignored, skipped\ntest b ... ok\n",
            "test a ... ok\ntest a ... ok\n",
            "test a ... ok\ntest b_extra ... ok\n",
            "test a ... ok\ntest b ... ok\ntest extra ... ok\n",
            "test a ... ok\ntest b ... FAILED\n",
        ] {
            let mut proof = ConsumerProof::new(TestPlan::Integration("validation", &["a", "b"]));
            proof.check_listing("a: test\nb: test\n")?;
            assert!(proof.check_execution(output).is_err());
            assert_eq!(proof.coverage, "unverified");
            assert_eq!(proof.executed_count, None);
            assert!(proof.executed_cases.is_empty());
        }
        Ok(())
    }

    #[test]
    fn empty_cases_are_only_valid_for_explicit_compile_evidence() -> Result<()> {
        assert!(
            ConsumerProof::new(TestPlan::Library(&[]))
                .check_listing("")
                .is_err()
        );
        let mut proof = ConsumerProof::new(TestPlan::CompileOnly(&[]));
        proof.check_listing("")?;
        proof.check_execution("running 0 tests\n")?;
        assert_eq!(proof.coverage, "compile-only");
        assert_eq!(proof.executed_count, Some(0));
        Ok(())
    }

    #[test]
    fn evidence_records_the_target_and_full_case_identities() -> Result<()> {
        let mut proof =
            ConsumerProof::new(TestPlan::Integration("validation", &["a", "module::b"]));
        proof.check_listing("a: test\r\nmodule::b: test\r\n")?;
        proof.check_execution("test module::b ... ok\r\ntest a ... ok\r\n")?;
        let value = serde_json::to_value(&proof)?;
        assert_eq!(value["target"], "validation");
        assert_eq!(value["coverage"], "behavior");
        assert_eq!(value["expected_count"], 2);
        assert_eq!(value["discovered_count"], 2);
        assert_eq!(value["executed_count"], 2);
        assert_eq!(value["executed_cases"], value["expected_cases"]);
        Ok(())
    }

    #[test]
    fn copied_project_rejects_empty_missing_ignored_and_extra_tests() -> Result<()> {
        // Exercise both real Cargo steps with a path-only product, no registry
        // or installed CLI. The copied root shares the product name prefix.
        let root = tempfile::tempdir()?;
        let root = root.path();
        let facade = root.join("crates/uselesskey");
        fs::create_dir_all(facade.join("src"))?;
        fs::write(facade.join("src/lib.rs"), "pub fn value() -> u8 { 7 }")?;
        fs::write(
            facade.join("Cargo.toml"),
            r#"
            [package]
            name = "uselesskey"
            version = "0.1.0"
            edition = "2024"
            [package.metadata]
            private = "omit-this-marker"
        "#,
        )?;
        let example = ExternalExample {
            name: "probe",
            source_dir: "example",
            tests: TestPlan::Library(&["exercise"]),
        };
        let source = root.join(example.source_dir);
        fs::create_dir_all(source.join("src"))?;
        fs::write(
            source.join("Cargo.toml"),
            r#"
            [workspace]
            [package]
            name = "uselesskey-external-probe"
            version = "0.0.0"
            edition = "2024"
            [dependencies]
            uselesskey = "0.1"
        "#,
        )?;
        let valid = "#[test] fn exercise() { assert_eq!(uselesskey::value(), 7); }";
        let run = Some("external-example-probe");
        for (body, extra, failed_step) in [
            (valid, None, None),
            (
                "#[cfg(any())] #[test] fn exercise() {}",
                None,
                Some("list-probe"),
            ),
            ("#[test] fn different() {}", None, Some("list-probe")),
            ("#[test] #[ignore] fn exercise() {}", None, run),
            // The inventoried lib still passes in both cases. A separate
            // integration target must not disappear from normal cargo test.
            (valid, Some("#[test] fn extra_case() {}"), run),
            (
                valid,
                Some("#[test] fn extra_case() { assert_eq!(uselesskey::value(), 8); }"),
                run,
            ),
        ] {
            fs::write(source.join("src/lib.rs"), body)?;
            if let Some(extra) = extra {
                fs::create_dir_all(source.join("tests"))?;
                fs::write(source.join("tests/additional.rs"), extra)?;
            }
            let result = run_with_matrix(
                root,
                RunOptions {
                    path: Some(facade.clone()),
                    version: None,
                    ci_recipes: false,
                    library_examples: true,
                    format: OutputFormat::Human,
                },
                |root, selected, work, logs, _, _, receipt| {
                    run_external_examples(root, selected, &[example], work, logs, receipt)
                },
            );
            let json = fs::read_to_string(root.join(REPORT_JSON))?;
            let receipt: serde_json::Value = serde_json::from_str(&json)?;
            let project = &receipt["projects"][0];
            let proof = &project["consumer"];
            assert_eq!(receipt["schema_version"], 2);
            assert_eq!(receipt["mode"], "path");
            assert_eq!(proof["expected_count"], 1);
            assert_eq!(proof["products"][0]["kind"], "path");
            assert!(!json.contains("omit-this-marker"));
            let logged = fs::read_to_string(root.join(LOG_DIR).join("metadata-probe.stdout.txt"))?;
            assert!(!logged.contains("omit-this-marker"));
            if let Some(step) = failed_step {
                assert!(result.is_err());
                assert_eq!(receipt["status"], "failed");
                assert_eq!(project["status"], "failed");
                assert_eq!(proof["coverage"], "unverified");
                assert!(proof["executed_count"].is_null());
                assert!(
                    receipt["steps"]
                        .as_array()
                        .is_some_and(|steps| steps.iter().any(|s| {
                            s["name"] == step && s["status"] == "failed" && s["details"].is_string()
                        }))
                );
            } else {
                result?;
                assert_eq!(receipt["status"], "pass");
                assert_eq!(proof["executed_count"], 1);
                assert_eq!(proof["coverage"], "behavior");
                assert!(
                    fs::read_to_string(root.join(REPORT_MD))?.contains("probe | behavior | 1 | 1")
                );
            }
        }
        Ok(())
    }
}
