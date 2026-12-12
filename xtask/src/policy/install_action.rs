//! Test-only policy for the two executed taiki-e/install-action steps.

use anyhow::{Context, Result, ensure};
use yaml_serde::Value;

const ACTION: &str = "taiki-e/install-action";
const TARGET: &str = "3a3daafd3b7f23b8f65d9f5ba2db203fb59b79e2";
const LEGACY_COVERAGE: &str = "1beb33eee6d086258184383af9a538940be190ed";
const LEGACY_TYPOS: &str = "v2.85.6";

fn is_installer(reference: &str) -> bool {
    let path = reference.split('@').next().unwrap_or_default().trim();
    path.eq_ignore_ascii_case(ACTION)
        || path
            .to_ascii_lowercase()
            .starts_with("taiki-e/install-action/")
}

// Read actual uses keys. Comments, command strings and other jobs cannot stand
// in for a missing install step. A second occurrence anywhere is an error.
fn revision(source: &str, job_id: &str, name: &str, tool: &str) -> Result<String> {
    let workflow: Value = yaml_serde::from_str(source).context("parse workflow YAML")?;
    let jobs = workflow
        .get("jobs")
        .and_then(Value::as_mapping)
        .context("missing jobs")?;
    let mut found = None;
    for (id, job) in jobs {
        ensure!(
            !job.get("uses")
                .and_then(Value::as_str)
                .is_some_and(is_installer),
            "{ACTION} must run as a step"
        );
        let Some(steps) = job.get("steps") else {
            continue;
        };
        for step in steps.as_sequence().context("expected steps list")? {
            let Some(reference) = step
                .get("uses")
                .and_then(Value::as_str)
                .filter(|s| is_installer(s))
            else {
                continue;
            };
            ensure!(found.is_none(), "duplicate {ACTION} in workflow");
            ensure!(
                id.as_str() == Some(job_id)
                    && step.get("name").and_then(Value::as_str) == Some(name)
                    && step
                        .get("with")
                        .and_then(|args| args.get("tool"))
                        .and_then(Value::as_str)
                        == Some(tool),
                "unexpected {ACTION} outside {job_id} / {name} for {tool}"
            );
            for key in ["if", "run", "continue-on-error"] {
                ensure!(step.get(key).is_none(), "{name} cannot set {key}");
            }
            let rev = reference
                .strip_prefix("taiki-e/install-action@")
                .context("unexpected installation action path")?;
            found = Some(rev.to_owned());
        }
    }
    found.with_context(|| format!("missing {job_id} / {name}"))
}

pub(super) fn check(coverage: &str, routed: &str) -> Result<()> {
    let coverage = revision(
        coverage,
        "coverage",
        "Install cargo-llvm-cov",
        "cargo-llvm-cov",
    )?;
    let typos = revision(
        routed,
        "uselesskey-docs-policy-light",
        "Install typos",
        "typos-cli",
    )?;
    // #642 activates both pins together. Remove the exact legacy pair in #651.
    ensure!(
        matches!(
            (coverage.as_str(), typos.as_str()),
            (TARGET, TARGET) | (LEGACY_COVERAGE, LEGACY_TYPOS)
        ),
        "unexpected install-action pair: coverage={coverage}, typos={typos}"
    );
    Ok(())
}

fn coverage(rev: &str) -> String {
    format!(
        "jobs:\n  coverage:\n    steps:\n      - name: Install cargo-llvm-cov\n        uses: '{ACTION}@{rev}'\n        with: {{ tool: cargo-llvm-cov }}\n"
    )
}

fn routed(rev: &str) -> String {
    format!(
        "jobs:\n  uselesskey-docs-policy-light:\n    steps:\n      - name: Install typos\n        uses: {ACTION}@{rev} # typos\n        with: {{ tool: typos-cli }}\n"
    )
}

#[test]
fn routed_install_action_accepts_only_coherent_pairs() -> Result<()> {
    check(&coverage(LEGACY_COVERAGE), &routed(LEGACY_TYPOS))?;
    check(&coverage(TARGET), &routed(TARGET))?;
    for (cov, typos) in [
        (LEGACY_COVERAGE, TARGET),
        (TARGET, LEGACY_TYPOS),
        (TARGET, "v2.90.2"),
        ("v2.90.2", TARGET),
        (TARGET, "main"),
        ("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", TARGET),
        (TARGET, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
    ] {
        assert!(
            check(&coverage(cov), &routed(typos)).is_err(),
            "accepted {cov}, {typos}"
        );
    }
    Ok(())
}

#[test]
fn routed_install_action_rejects_missing_duplicate_or_misplaced_steps() {
    let step = routed(TARGET);
    for bad in [
        step.replace("uses:", "# uses:"),
        step.replace("uses:", "run: echo"),
        step.replace("uselesskey-docs-policy-light:", "unrelated:"),
        step.replace("Install typos", "other"),
        step.replace("typos-cli", "cargo-llvm-cov"),
        step.replace("uses:", "if: false\n        uses:"),
        step.replace("uses:", "continue-on-error: true\n        uses:"),
        step.replace("uses:", "uses: taiki-e/install-action@main\n        uses:"),
        format!("{step}      - uses: {ACTION}@{TARGET}\n"),
        format!("{step}  other:\n    steps: [{{uses: 'TAIKI-E/install-action@main'}}]\n"),
        format!("{step}  other:\n    uses: {ACTION}@main\n"),
    ] {
        assert!(check(&coverage(TARGET), &bad).is_err(), "accepted {bad}");
    }
    assert!(check(&coverage(TARGET).replace("uses:", "# uses:"), &step).is_err());
}

#[test]
fn routed_install_action_ignores_history_and_shell_text() -> Result<()> {
    let step = routed(TARGET);
    check(
        &coverage(TARGET),
        &format!(
            "{step}      - run: |\n          echo 'uses: {ACTION}@old'\n# uses: {ACTION}@v2\n"
        ),
    )
}

/// Exercise both live steps under the existing routed_ filter, including during
/// the transition before the hosted job starts running the full coverage test.
#[test]
fn routed_install_action_rejects_changing_either_live_step_alone() -> Result<()> {
    let workflows = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.github/workflows");
    let coverage = std::fs::read_to_string(workflows.join("coverage.yml"))?;
    let routed = std::fs::read_to_string(workflows.join("em-ci-routed-rust.yml"))?;
    check(&coverage, &routed)?;
    let change = |source: &str| {
        source.replace(
            "taiki-e/install-action@",
            "taiki-e/install-action@unexpected-",
        )
    };
    assert!(check(&change(&coverage), &routed).is_err());
    assert!(check(&coverage, &change(&routed)).is_err());
    Ok(())
}
