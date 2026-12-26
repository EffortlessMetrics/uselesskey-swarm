+++
id = "USELESSKEY-SPEC-0013"
kind = "spec"
title = "External adoption smoke"
status = "accepted"
owner = "EffortlessMetrics"
created = "2026-05-17"
milestone = "v0.10.0"
linked_proposal = "USELESSKEY-PROP-0001"
linked_adrs = [
  "USELESSKEY-ADR-0002",
  "USELESSKEY-ADR-0003",
]
linked_plan = "plans/v0.10.0-external-adoption/implementation-plan.md"
linked_specs = [
  "USELESSKEY-SPEC-0003",
  "USELESSKEY-SPEC-0006",
  "USELESSKEY-SPEC-0009",
  "USELESSKEY-SPEC-0012",
]
support_tier_impact = []
policy_impact = []
+++

# USELESSKEY-SPEC-0013: External Adoption Smoke

## Problem

`uselesskey` now has strong repo-local proof: claim reports, claim-proof,
verification packs, adoption-regression receipts, PR-lite, and release-evidence
lanes. Those prove the repository, but a new user experiences the product from
outside the repo:

```text
cargo install uselesskey-cli --locked
uselesskey bundle --profile webhook --out target/uselesskey-webhook
cargo test
```

The repo needs a clean-project adoption proof that exercises the documented user
paths without relying on hidden workspace state, checked-out examples, or
maintainer-only `xtask` knowledge.

Without that proof, docs can drift into commands that work only in this
workspace, the installed CLI can feel secondary to repo automation, and
reviewers cannot tell which adoption paths were actually checked.

## Behavior

`cargo xtask external-adoption-smoke` proves that `uselesskey` can be adopted
from clean projects and installed-style CLI workflows.

The primary buildout mode is local path mode:

```bash
cargo xtask external-adoption-smoke --path .
cargo xtask external-adoption-smoke --path . --format json
```

Facade/library example mode is explicit and bounded:

```bash
cargo xtask external-adoption-smoke --path . --library-examples
cargo xtask external-adoption-smoke --path . --library-examples --format json
```

Library example mode must run only the clean-project Rust examples that prove
facade-first adoption. It must not build the installed CLI, run bundle profiles,
or exercise downstream CI recipes.

Downstream CI recipe mode is explicit, opt-in, and focused:

```bash
cargo xtask external-adoption-smoke --path . --ci-recipes
cargo xtask external-adoption-smoke --path . --ci-recipes --format json
```

CI recipe mode must build or install the CLI needed for downstream commands,
compile the clean-project Rust examples that back the recipe pack, and execute
the documented generate, verify, inspect, and strict
`audit-bundle --ci --expect-profile <profile> --policy strict --out <audit-dir>`
command sequence for supported downstream CI profiles. It must verify that the
audit JSON reports the expected profile, top-level `status: "pass"`, at least
one `checks[]` entry, and only passing checks with stable `failure_class`
values. It must also verify that the JSON includes metadata-only
`boundaries[]` entries and `does_not_prove[]` entries that keep production
security out of scope, and that the Markdown audit receipt preserves the same
metadata-only boundary and production non-claim for reviewers. It must verify
that `inspect-bundle` reports the expected profile, verification success,
generated files, and artifact posture without exposing fixture payload markers.
It must not make default external adoption smoke heavier. It must not run the
default installed CLI discovery matrix as a prerequisite for CI recipe proof.
It must keep all generated fixture payloads and audit receipts under
`target/external-adoption-smoke/`.

Local path mode must create clean temporary projects under the repository's
`target/external-adoption-smoke/` tree, use the current checkout through path
dependencies or a local CLI binary, and run only documented user-facing
commands. Generated fixture payloads and temp project outputs must stay under
that `target/` subtree. Clean-project Cargo build artifacts must use an
external-adoption-specific child of the caller's `CARGO_TARGET_DIR` when that
environment variable is set; otherwise they may share a Cargo target directory
under `target/external-adoption-smoke/work/cargo-target/`. Receipts must record
the actual build-artifact path so reviewers can distinguish fixture outputs
from dependency build caches. The receipt boundary list must also state that
child Cargo build caches may use `CARGO_TARGET_DIR` and are not fixture
payloads.

Published-version mode is an audit/reference mode:

```bash
cargo xtask external-adoption-smoke --version 0.9.1
```

Published-version mode may install or depend on the named crates.io version. It
must not prepare, tag, publish, or otherwise imply release execution for a new
version. Because a named version may predate the current CLI, the smoke must
probe `uselesskey --help` and run only the discovery commands that version
advertises. An unavailable command is an explicit `skipped` receipt step with
the version and reason; it is not silently omitted. Current checkout mode
remains the proof of the current CLI command contract and must fail if its
required discovery commands are missing. The same boundary applies to
current-main audit JSON, audit Markdown, and bundle-receipt shape assertions:
published-version mode runs advertised bundle commands, but records those
newer contract assertions as skipped when they cannot be compared honestly to
an older release.

The command must write receipts:

```text
target/external-adoption-smoke/report.md
target/external-adoption-smoke/report.json
```

All external-adoption smoke modes in one checkout share that receipt tree and
its output lock. Operators and agents must run `--path`, `--library-examples`,
`--ci-recipes`, and `--format json` variants sequentially in the same checkout.
Running variants concurrently is invalid because each run resets
`target/external-adoption-smoke/` before writing the next receipt.

The receipts must summarize:

- command mode (`path` or `version`);
- whether CI recipe mode ran;
- repo path or published version used;
- temp project paths;
- snippets or examples exercised;
- CLI commands run;
- bundle profiles generated;
- verify/inspect results;
- generated output roots;
- skipped checks and skip reasons;
- failure command, stdout/stderr pointers, and remediation hints where
  practical.
- timed-out child commands must be recorded distinctly from ordinary command
  failures, with the timeout duration and preserved stdout/stderr pointers.

### Copied project receipts

Schema version 2 adds `projects[].consumer` for copied Cargo examples. Version 1
records command outcomes only. CLI projects and skipped compatibility checks
have no consumer test claim.

When Cargo reuses an `xtask` built in a different checkout, the compiled
workspace root can point at the wrong examples. A mismatch between Cargo's
runtime and build manifest directories stops the command before it touches
either checkout's receipts. Use a separate `CARGO_TARGET_DIR` per checkout.

The top-level `mode` and `source` identify the request. The `git_sha` field
identifies the checkout running the harness. Each project records
the product packages from its own host-filtered Cargo resolution, including
transitive products, manifest paths and enabled features. Path mode requires
the selected facade and its local siblings. Version mode requires crates.io,
the requested version and a manifest inside Cargo's registry source cache.
Directory replacements can retain a crates.io source ID. The manifest check
rejects them. Unpublished helpers and mixed origins fail before
test execution. Cargo metadata shares the five-minute child deadline and is
limited to 16 MiB. Its logs retain only the validated product fields.

The [example inventory](../../xtask/src/external_adoption_smoke.rs) declares a
target and the expected cases for each copied project. Cargo must enable that
target for ordinary `cargo test`. The harness lists the named target, then runs
the complete default suite so additional integration tests and doctests also
affect the outcome. Both commands use the host platform and the lockfile
resolved by metadata. On Rust 1.95, libtest JSON needs nightly. The harness
compares stable `--list --format terse` entries and named `--format pretty`
successes with the inventory. A missing, ignored, duplicate or unexpected
case fails the project. Empty auxiliary targets add no credit. Only a successful
nonempty behavioral inventory earns `coverage = "behavior"`. The downstream
CI marker is `compile-only` even when its name check runs. Failed projects
remain `unverified`. A null count means the stage supplied no verified count.

The [source candidate record](https://github.com/EffortlessMetrics/uselesskey/blob/53eba4e49f96597f703bc31ba627c0dc9a1a1445/docs/release/v0.10.0-candidate-evidence.md)
owns archive inventories and hashes. A checkout run cannot establish registry
or extracted-archive consumption. Keep full published-version runs at the
release or adoption boundary.

The initial adoption matrix must cover these user jobs:

| User job | Required smoke shape |
| --- | --- |
| Rust test fixtures | A clean Cargo project that depends on the facade crate and runs a small deterministic fixture test. |
| Scanner-safe bundle | Installed-style CLI generation plus `verify-bundle` and `inspect-bundle` for the scanner-safe profile. |
| TLS verifier fixtures | Installed-style CLI generation plus `verify-bundle` and `inspect-bundle` for the TLS profile. |
| OIDC/JWKS verifier fixtures | Installed-style CLI generation plus `verify-bundle` and `inspect-bundle` for the OIDC profile. |
| Webhook verifier fixtures | Installed-style CLI generation plus `verify-bundle` and `inspect-bundle` for the webhook profile. |

Installed-style CLI commands should prefer the product surface:

```bash
uselesskey profiles
uselesskey profile webhook --explain
uselesskey bundle --profile webhook --out target/uselesskey-webhook
uselesskey verify-bundle target/uselesskey-webhook
uselesskey inspect-bundle target/uselesskey-webhook
```

The smoke command may use a local binary path in `--path .` mode, but receipts
and docs must make that local substitution visible.

## Non-goals

This spec does not prepare or cut v0.10.0.

This spec does not require a version bump, tag, crates.io publish, GitHub
release, or shipper migration.

This spec does not add a new public claim, contract pack, README badge, fixture
family, provider compatibility matrix, or production security assurance.

This spec does not move claim-proof, verification-pack, or release evidence out
of repo-local `xtask` commands.

This spec does not permit installed CLI proof commands to shell out to ambient
`cargo xtask` commands or execute claim-ledger strings.

This spec does not require copying generated secret-shaped payloads into a
shareable reviewer bundle.

## Required Evidence

Docs-only changes to this spec should run:

```bash
cargo xtask spec-check --strict
cargo xtask docs-sync --check
cargo xtask typos
git diff --check
```

The initial command implementation should run:

```bash
cargo test -p xtask external_adoption_smoke
cargo xtask external-adoption-smoke --path .
cargo xtask external-adoption-smoke --path . --format json
cargo xtask external-adoption-smoke --path . --ci-recipes --format json
cargo xtask pr-lite
git diff --check
```

Clean-project example changes should run:

```bash
cargo xtask external-adoption-smoke --path .
cargo xtask docs-sync --check
cargo xtask typos
git diff --check
```

## Acceptance

This spec is accepted when:

- it defines local path mode for clean-project adoption smoke;
- it defines published-version mode as audit/reference only;
- it defines `--ci-recipes` as an explicit downstream CI recipe proof mode;
- it defines Markdown and JSON receipt paths;
- it names the initial Rust test, scanner-safe, TLS, OIDC/JWKS, and webhook
  adoption jobs;
- it requires generated outputs to stay under `target/`;
- it permits shared clean-project Cargo build artifacts only under the
  external-adoption smoke `target/` receipt tree;
- it keeps installed CLI commands separate from repo-local proof commands;
- it preserves claim and production-security boundaries.

This spec is implemented when:

- `cargo xtask external-adoption-smoke --path .` creates clean projects and
  proves the initial adoption matrix;
- `--format json` writes `target/external-adoption-smoke/report.json`;
- the default Markdown receipt writes
  `target/external-adoption-smoke/report.md`;
- `--version <published>` exercises a crates.io version without release action;
- published-version command discovery is version-aware and records unsupported
  newer commands and current-main-only receipt assertions as explicit skips;
- generated fixture payloads and temp-project output stay under `target/`;
- failures name the project, command, and reproducible next command;
- external adoption can be run from adoption-regression only through an explicit
  external flag.

## Acceptance Examples

Valid local path smoke:

```bash
cargo xtask external-adoption-smoke --path .
```

Valid receipt summary:

```text
external-adoption-smoke: pass
mode: path
source: C:\Code\Rust\uselesskey

projects:
- rust-test-fixtures: pass
- scanner-safe-cli: pass
- tls-cli: pass
- oidc-cli: pass
- webhook-cli: pass

outputs:
- target/external-adoption-smoke/work/webhook-cli/target/uselesskey-webhook
- target/external-adoption-smoke/work/cargo-target/external-examples
  # or <CARGO_TARGET_DIR>/external-adoption-smoke/external-examples
```

Valid published-version audit:

```bash
cargo xtask external-adoption-smoke --version 0.9.1
```

Invalid release trigger:

```text
external-adoption-smoke --version 0.10.0
  -> bumps Cargo.toml versions
  -> tags v0.10.0
  -> publishes crates
```

Invalid proof claim:

```text
External adoption smoke passed, so release evidence is complete.
```

Use this instead:

```text
External adoption smoke passed for clean-project user paths. Release evidence
and claim-proof remain separate repo-local proof surfaces.
```

## Test Mapping

External adoption smoke maps to:

- `cargo xtask external-adoption-smoke --path .` for current-checkout adoption;
- `cargo xtask external-adoption-smoke --path . --format json` for
  machine-readable receipts;
- `cargo xtask external-adoption-smoke --path . --library-examples --format json`
  for bounded facade-first Rust example proof;
- `cargo xtask external-adoption-smoke --path . --ci-recipes --format json` for
  focused downstream CI recipe proof;
- `cargo xtask external-adoption-smoke --version <published>` for crates.io
  audit/reference smoke;
- generated clean Cargo projects for documented dependency snippets;
- default installed-style CLI runs for profile discovery, bundle generation,
  `verify-bundle`, `inspect-bundle`, and strict
  `audit-bundle --ci --expect-profile <profile> --policy strict`;
- focused CI recipe runs for bundle generation, `verify-bundle`,
  `inspect-bundle`, and strict
  `audit-bundle --ci --expect-profile <profile> --policy strict --out
  <audit-dir>` without the default profile discovery matrix;
- `cargo xtask docs-sync --check` for documented snippet drift;
- `cargo xtask user-path-smoke` and `cargo xtask adoption-regression` as
  repo-local complements, not replacements;
- `cargo xtask no-blob` and file-policy checks where generated-output posture
  changes.

## Implementation Mapping

External adoption smoke is owned by:

- `xtask` command parsing and receipt code for `external-adoption-smoke`;
- `target/external-adoption-smoke/` for temp projects, generated fixture
  outputs, logs, and receipts;
- `CARGO_TARGET_DIR` when set, or `target/external-adoption-smoke/work/cargo-target/`
  otherwise, for dependency build artifacts created by child Cargo commands;
- `examples/external/` for clean-project examples exercised by smoke modes;
- `crates/uselesskey-cli` for installed-style profile, bundle, verify, and
  inspect commands;
- `docs/how-to/start-here.md`, `docs/contract-packs/`, and task-first how-tos
  for the copyable user paths;
- `USELESSKEY-SPEC-0012` for the CLI proof handoff boundary.

## CI Proof

Docs-only spec PR:

```bash
cargo xtask spec-check --strict
cargo xtask docs-sync --check
cargo xtask typos
git diff --check
```

Initial tooling PR:

```bash
cargo test -p xtask external_adoption_smoke
cargo xtask external-adoption-smoke --path .
cargo xtask external-adoption-smoke --path . --format json
cargo xtask external-adoption-smoke --path . --ci-recipes --format json
cargo xtask pr-lite
git diff --check
```

External adoption plus regression PR:

```bash
cargo xtask adoption-regression
cargo xtask adoption-regression --external
cargo xtask external-adoption-smoke --path .
cargo xtask pr-lite
git diff --check
```

## Metrics / Promotion Rule

This spec remains `accepted` while the lane builds the smoke command, examples,
docs separation, and optional adoption-regression external mode.

It can move to `implemented` when:

- local path mode covers the initial adoption matrix;
- published-version mode is available and documented as audit/reference only;
- receipts are stable enough to use in PR and closeout evidence;
- docs route installed users to `uselesskey ...` commands before `xtask`;
- the lane closeout records no version bump, tag, publish, new badge, or new
  contract pack.
