use crate::{TestResult, ensure, require_ok};
use std::{env, ffi::OsStr, panic::Location, process::Command};

// libtest accepts a skip filter with --exact. This one cannot name a Rust
// test and, unlike an environment variable, cannot leak in from the caller.
const CHILD_ARG: &str = "--skip=uselesskey/isolated-child";

fn is_child() -> bool {
    env::args_os().skip(1).any(|arg| arg == CHILD_ARG)
}

/// Run a test with one environment variable set or removed, without mutating
/// shared process state. Pass the exact name printed by `cargo test -- --list`.
///
/// The child uses the same test binary. A marker tied to this call site
/// catches filters that run no tests or select a different test by mistake.
#[track_caller]
pub fn with_test_env(
    test: &str,
    key: &str,
    value: Option<&str>,
    check: impl FnOnce(&str) -> TestResult<()>,
) -> TestResult<()> {
    let done = format!(
        "uselesskey isolated check completed [{}]",
        Location::caller()
    );
    if is_child() {
        ensure!(
            env::var_os(key).as_deref() == value.map(OsStr::new),
            "unexpected environment for {test}"
        );
        check(key)?;
        println!("{done}");
        return Ok(());
    }

    let mut child = Command::new(require_ok(env::current_exe(), "locate test binary")?);
    child.args(["--exact", test, "--nocapture", CHILD_ARG]);
    match value {
        Some(value) => child.env(key, value),
        None => child.env_remove(key),
    };
    let output = require_ok(child.output(), "start isolated test")?;
    ensure!(
        output.status.success(),
        "isolated test {test} failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    ensure!(
        String::from_utf8_lossy(&output.stdout).contains(&done),
        "isolated test {test} did not run"
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TestError;

    #[test]
    fn isolated_test_rejects_an_unmatched_filter() {
        let result = with_test_env("absent_test_name", "USELESSKEY_UNUSED", None, |_| Ok(()));
        assert!(result.is_err_and(|error| error.0.contains("did not run")));
    }

    #[test]
    fn isolated_test_can_set_the_old_marker() -> TestResult<()> {
        const TEST: &str = "environment::tests::isolated_test_can_set_the_old_marker";
        with_test_env(TEST, "USELESSKEY_ISOLATED_TEST", Some(TEST), |_| Ok(()))
    }

    #[test]
    fn isolated_test_rejects_a_different_existing_check() {
        const OTHER: &str = "environment::tests::isolated_test_can_set_the_old_marker";
        let result = with_test_env(OTHER, "USELESSKEY_ISOLATED_TEST", Some(OTHER), |_| Ok(()));
        assert!(result.is_err_and(|error| error.0.contains("did not run")));
    }

    #[test]
    fn isolates_parent_even_when_check_fails() -> TestResult<()> {
        const TEST: &str = "environment::tests::isolates_parent_even_when_check_fails";
        const KEY: &str = "USELESSKEY_CHECK_ENV_FAILURE";
        let parent = env::var_os(KEY);
        let result = with_test_env(TEST, KEY, Some("child"), |_| {
            Err(TestError("intentional child error".into()))
        });
        // Let the child harness report the failure. The parent must observe
        // that failure and still have its original environment.
        if is_child() {
            return result;
        }
        ensure!(result.is_err_and(|error| error.0.contains("intentional child error")));
        ensure!(env::var_os(KEY) == parent);
        Ok(())
    }
}
