# Routed Rust Workflow

The swarm repository routes Rust proof through
`.github/workflows/em-ci-routed-rust.yml`. Branch protection should depend on
the normalized `Uselesskey Rust Small Result` check, not the conditional runner
jobs.
The durable check role map lives in `policy/ci-checks.toml`; the human index is
[`docs/status/ci-check-policy.md`](../status/ci-check-policy.md).

## Runner Selection

The router first classifies the change:

| Change class | Target | Notes |
| --- | --- | --- |
| Docs, policy, plans, Rails, goal, issue-template, and selected metadata paths | `docs` | Runs the hosted docs/policy light path. |
| Workflows, action metadata, and actionlint, jactionlint or Dependabot configuration | `workflow` | Runs focused policy tests, the no-panic check, the no-bare-self-hosted guard and offline jactionlint on the hosted runner. |
| Rust or mixed implementation changes | self-hosted Rust runner when available | Uses org-level runner discovery and the CX43/CPX42/CX53 capacity contract. |
| Fork PRs | `github` | Hosted fallback is allowed for fork safety. |
| Push to `main`, or `workflow_dispatch` with `run_full_gate=true` | `main-full` | Runs the full gate on the organization `cx53` / `rust-large` self-hosted tier and makes the normalized result follow that job. |

## Proof Route Receipt

Every routed Rust run uploads a `proof-route` artifact from
`target/source-of-truth/proof-route.json`. The receipt records changed files,
changed surfaces, the selected target, the router reason, merge blockers,
required and advisory checks, skipped-by-policy notes, and local reproduction
commands.

For a PR test merge, the router checks that the second parent is the PR head
and the first parent includes the event base. It compares the tested tree with
that first parent so an intervening change on `main` cannot be attributed to
the PR. A direct head checkout uses the merge base. Renames count both paths.
For same-repository PRs, an unverifiable comparison fails with `invalid_pr_diff`.
Check the event SHAs and checkout history before retrying. Fork PRs take the
hosted route before classification.

The receipt also records the exact GitHub workflow `run_id`, `run_attempt`,
commit `sha`, and `ref` that produced the routing decision. These fields bind
the route evidence to one run; they do not replace the normalized check or
expand the receipt's bounded review role.

The receipt also includes `route_reasons[]` entries with the changed path, the
classified surface, the selected target family, and a short reason. This keeps
metadata-only paths such as issue templates, PR templates, policy ledgers,
Rails lanes, and goal manifests reviewable without reading the router script.
Unknown or implementation paths are recorded as Rust proof, not silently skipped.

Workflow PRs may include `xtask/src/policy.rs` because the workflow route runs
the pinned routed-workflow contract test. Workflow PRs mixed with other Rust or
unknown implementation paths fail routing with
`mixed_workflow_and_rust_requires_split` so maintainers split the behavior or
run a broader, explicit proof path instead of accidentally skipping Rust proof.

The receipt is review evidence only. It does not replace the normalized
`Uselesskey Rust Small Result`, make coverage blocking, or move release,
publish, signing, tag, GitHub release, crates.io, or source-sync authority into
the swarm repository.

The workflow cancels in-progress runs only for `push` events. Pull request and
merge-group runs keep the non-canceling heavy/core behavior, while main pushes
replace obsolete in-progress full gates so the latest main commit is the branch
state being proven. GitHub Actions may still keep only one pending replacement
run for the same concurrency group when cancellation is disabled for the event.

Pushes to `main` do not use PR runner discovery. They run
`Uselesskey Main Full Gate` on the organization runner label set
`[self-hosted, linux, x64, em-ci, cx53, rust-large, trusted-pr]`, and the
normalized `Uselesskey Rust Small Result` waits for that full gate so the branch
state is not marked red merely because no PR runner is idle.

## Main Branch Queue Behavior

Because main pushes share one routed Rust concurrency group and
`cancel-in-progress` is enabled for `push`, a newer main push cancels an older
in-progress `Uselesskey Main Full Gate`. Treat the cancellation on the older
commit as superseded proof, not a product failure. The newest main run is the
authoritative branch proof.

GitHub can still show the older run's normalized `Uselesskey Rust Small Result`
as failed or canceled when it observes the selected `main-full` job being
canceled. That stale context belongs to the superseded commit. Do not rerun the
older SHA just to make historical checks green; inspect the newest main run
instead.

Normal response:

- inspect the newest main run and confirm it has started or is waiting for
  GitHub runner capacity;
- inspect the latest main `Source of Truth` run separately;
- do not label a main run; the hosted fallback label is a PR-only routing
  control.

Escalate only when the newest active full gate fails, exceeds its timeout, or is
clearly stuck in the same step beyond the timeout policy.

Before merging another PR while a main full gate may be live, run the advisory
queue check:

```bash
cargo xtask check-merge-queue
```

It writes `target/source-of-truth/merge-queue-check.json` with the newest main
`EM CI Routed Rust` push run, the decision (`pass`, `hold`, `investigate`, or
`unknown`), merge blockers, and the required action. By default this is
advisory evidence and exits successfully so it can be used during review
without becoming a new branch-protection check. Use
`cargo xtask check-merge-queue --strict` only when an operator or future CI lane
intentionally wants unresolved main proof to fail the caller. Use
`--urgent-ci-repair` only for a narrow PR whose purpose is to repair the live
CI path.

## Main Full Gate Observability

The `Uselesskey Main Full Gate` runs the pinned `uselesskey-ci-rust:1.95`
container and wraps `cargo xtask ci` with a one-minute heartbeat line while the
command is still running. The container supplies the pinned Rust tools and NASM
without mutating the host runner. A long-running `xtask ci` step is expected on
`main`; the heartbeat exists so operators can distinguish a live full gate from
a silent no-output failure.

The job also uploads a `main-full-gate-receipt` artifact containing
`main-full-gate-receipt.json` from the per-run `/mnt/ci-scratch/target/` path.
The receipt records the run id, commit, ref, start and completion timestamps,
elapsed seconds, `xtask ci` exit code, final result, whether the heartbeat loop
ran, and the existing `target/xtask/receipt.json` artifact relationship. Each
run gets isolated Cargo home, target, and temporary paths; shared registry/git
cache directories are used only when readable, otherwise the run falls back to
its isolated Cargo cache. This is organization self-hosted main-branch
execution evidence; it does not replace `Uselesskey Rust Small Result` and does
not move release, publish, signing, tag, GitHub release, crates.io, or
source-sync authority.

When the job is still in progress, GitHub may not expose the step log through
`gh run view --job ... --log` yet. In that state, use the run and job metadata
to confirm the newest main run is still in the `xtask ci` step, then wait for
completion or timeout. Do not merge another main-changing PR just to refresh the
signal unless the newest run has failed, timed out, or produced an actionable
CI infrastructure error.

## Hosted Fallback

Use the `allow-github-hosted` PR label only when hosted proof is acceptable for
the specific PR. For same-repository Rust PRs, the label is an explicit hosted
route choice made before self-hosted runner discovery. This avoids selecting an
idle but unhealthy runner that will fail its capacity guard before proof starts.
It does not move the release/source boundary and does not authorize release,
publish, signing, tag, GitHub release, crates.io, or source-sync work.

Hosted routing can cost more or provide less machine-specific coverage than the
self-hosted fleet, so keep the label scoped to PRs where that tradeoff is
acceptable. PRs without the label retain the normal self-hosted routing and
no-idle failure behavior.

Dependabot PRs receive this hosted fallback automatically. Dependabot-triggered
workflow runs cannot read the `EM_RUNNER_READ_TOKEN` runner-discovery secret, so
self-hosted routing can never succeed for them; routing them to the GitHub-hosted
fallback (the same trust class as fork PRs) lets the required check report a real
`cargo check` proof instead of a perpetual `route-fail`. Docs-only and
workflow-only Dependabot updates still take their light routes; only Dependabot
changes that would otherwise need a self-hosted runner fall back to hosted.

If the router fails with one of these reasons, inspect the PR scope before
adding the label. A fresh labeled event records
`github_hosted_allowlisted` instead of waiting for one of these failures:

| Reason | Meaning | Normal response |
| --- | --- | --- |
| `github_hosted_allowlisted` | The PR explicitly selected hosted proof before self-hosted discovery. | Keep the label only when the hosted cost and coverage tradeoff is acceptable. |
| `self_hosted_not_marked_ready` | Repo variable says self-hosted runners are not ready. | Add the label only for a PR that can safely use hosted fallback. |
| `no_idle_runner` | No matching idle self-hosted runner was found. | Add the label when waiting for a self-hosted runner is not necessary. |
| `runner_token_missing`, `runner_token_unauthorized`, `runner_token_forbidden`, `runner_api_failed`, `parse_failed` | Runner discovery failed. | Treat as CI infrastructure triage; do not paper over repeated discovery failures without recording the reason. |

After adding the label, create a fresh `synchronize` event if the failed run was
already queued before the label existed. Rerunning the old workflow can reuse the
old event payload and miss the new label. A `workflow_dispatch` run with
`force_target=github` is useful as ad hoc branch proof, but it does not update
the PR's `pull_request` check rollup used by branch protection.

## Local Proof

When changing the routed workflow or its policy test, run:

```bash
cargo test -p xtask routed_
cargo test -p xtask coverage_workflow_uses_cx43_with_fork_guard_and_isolated_scratch
cargo test -p xtask workflow_validation_uses_pinned_offline_jactionlint
cargo test -p xtask workflow_hygiene_guard
cargo xtask no-panic check
bash ci/check-bare-self-hosted.sh .github/workflows
uvx --from jactionlint==2.5.0 jactionlint --profile correctness --no-online --shellcheck= --pyflakes=
git diff --check
```

The coverage job and the docs-policy job both install their tools with the
same immutable `taiki-e/install-action` revision. The coverage test above checks
both steps. Workflow validation runs that test even when coverage is skipped.

Add broader `xtask` policy tests when the change affects more than one routed
contract.
