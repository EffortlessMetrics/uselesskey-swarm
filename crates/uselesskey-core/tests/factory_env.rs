#![cfg(feature = "std")]
#![forbid(unsafe_code)]

use uselesskey_core::{Error, Factory, Mode, Seed};
use uselesskey_test_support::{TestResult, ensure, require_ok, with_test_env};

const SEED_VAR: &str = "USELESSKEY_TEST_SEED";

#[test]
fn deterministic_from_env_reads_seed() -> TestResult<()> {
    with_test_env(
        "deterministic_from_env_reads_seed",
        SEED_VAR,
        Some("test-seed"),
        |var| {
            let fx = require_ok(Factory::deterministic_from_env(var), "read test seed")?;
            let expected = Seed::from_text("test-seed");
            ensure!(
                matches!(fx.mode(), Mode::Deterministic { master } if master.bytes() == expected.bytes())
            );
            Ok(())
        },
    )
}

#[test]
fn deterministic_from_env_missing_var_is_error() -> TestResult<()> {
    with_test_env(
        "deterministic_from_env_missing_var_is_error",
        SEED_VAR,
        None,
        |var| {
            ensure!(matches!(
                Factory::deterministic_from_env(var),
                Err(Error::MissingEnvVar { var: got }) if got == var
            ));
            Ok(())
        },
    )
}

#[test]
fn deterministic_from_env_invalid_seed_is_error() -> TestResult<()> {
    let bad = "g".repeat(64);
    with_test_env(
        "deterministic_from_env_invalid_seed_is_error",
        SEED_VAR,
        Some(&bad),
        |var| {
            ensure!(matches!(
                Factory::deterministic_from_env(var),
                Err(Error::InvalidSeed { var: got, message })
                    if got == var && message.contains("invalid hex char") && !message.contains(&bad)
            ));
            Ok(())
        },
    )
}
