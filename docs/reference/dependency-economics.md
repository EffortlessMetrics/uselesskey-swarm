# Dependency Economics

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

| use case | recommended lane | check | smoke |
| --- | --- | --- | --- |
| facade-token | uselesskey | compile + graph | n/a |
| facade-entropy | uselesskey | compile + graph | n/a |
| facade-default | uselesskey | compile + graph | n/a |
| facade-no-default | uselesskey | compile + graph | n/a |
| entropy-only | uselesskey-entropy | compile + graph | ok |
| token-shape-only | uselesskey-token | compile + graph | ok |
| runtime-rsa | uselesskey-rsa | compile | ok |
| build-time-shape-fixtures | uselesskey-cli materialize (shape-only) | compile | ok |
| build-time-rsa-fixtures | uselesskey-cli materialize (rsa) | compile | ok |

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
