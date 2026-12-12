use crate::{TestResult, ensure, require_ok};
use std::{env, ffi::OsStr, process::Command};

const CHILD: &str = "USELESSKEY_ISOLATED_TEST";

/// Run a test with one environment variable set or removed, without mutating
/// shared process state. Pass the exact name printed by `cargo test -- --list`.
///
/// The child uses the same test binary. The completion marker distinguishes
/// a successful check from a filter matching zero tests after a rename.
pub fn with_test_env(
    test: &str,
    key: &str,
    value: Option<&str>,
    check: impl FnOnce(&str) -> TestResult<()>,
) -> TestResult<()> {
    const DONE: &str = "uselesskey isolated check completed";
    ensure!(
        !key.eq_ignore_ascii_case(CHILD),
        "reserved environment variable for the test runner"
    );
    if env::var(CHILD).as_deref() == Ok(test) {
        ensure!(
            env::var_os(key).as_deref() == value.map(OsStr::new),
            "unexpected environment for {test}"
        );
        check(key)?;
        println!("{DONE}");
        return Ok(());
    }

    let mut child = Command::new(require_ok(env::current_exe(), "locate test binary")?);
    child
        .args(["--exact", test, "--nocapture"])
        .env(CHILD, test);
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
        String::from_utf8_lossy(&output.stdout).contains(DONE),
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
    fn isolated_test_cannot_clear_its_child_marker() {
        let result = with_test_env("unused", "uselesskey_isolated_test", None, |_| Ok(()));
        assert!(result.is_err_and(|error| error.0.contains("reserved")));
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
        if env::var(CHILD).as_deref() == Ok(TEST) {
            return result;
        }
        ensure!(result.is_err_and(|error| error.0.contains("intentional child error")));
        ensure!(env::var_os(KEY) == parent);
        Ok(())
    }
}
