#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_pkcs11_mock::{KeyHandle, Pkcs11MockFactoryExt, Pkcs11MockSpec};

#[cfg(test)]
type TestResult<T = ()> = Result<T, &'static str>;

#[cfg(test)]
fn check(condition: bool, message: &'static str) -> TestResult {
    condition.then_some(()).ok_or(message)
}

#[test]
fn pkcs11_mock_exercises_slot_key_and_signature_paths() -> TestResult {
    let fx = Factory::deterministic_from_str("external-pkcs11-mock-validation");
    let mut spec = Pkcs11MockSpec::basic("HSM-APP");
    spec.key_labels = vec!["signing-key".to_string(), "rotation-key".to_string()];

    let provider = fx.pkcs11_mock("tenant-a", spec);
    let slot = provider.slot_info();
    check(slot.token_label == "HSM-APP", "wrong token label")?;
    check(slot.manufacturer_id == "uselesskey", "wrong manufacturer")?;
    check(slot.model == "UK-PKCS11-MOCK", "wrong mock model")?;
    check(slot.serial_number.len() == 16, "invalid serial length")?;

    let handles = provider.key_handles();
    check(
        handles == vec![KeyHandle(1), KeyHandle(2)],
        "unexpected handles",
    )?;
    check(
        provider.key_label(KeyHandle(1)) == Some("signing-key"),
        "wrong signing key label",
    )?;
    check(
        provider.key_label(KeyHandle(2)) == Some("rotation-key"),
        "wrong rotation key label",
    )?;

    let message = b"statement to sign";
    let signature = provider
        .sign(KeyHandle(1), message)
        .ok_or("known handle failed to sign")?;
    check(
        provider.verify(KeyHandle(1), message, &signature),
        "valid signature rejected",
    )?;
    check(
        !provider.verify(KeyHandle(1), b"tampered message", &signature),
        "tampered message accepted",
    )?;

    let certificate = provider
        .certificate_der(KeyHandle(1))
        .ok_or("missing certificate for known handle")?;
    check(
        certificate.get(..2) == Some(&[0x30, 0x82][..]),
        "unexpected certificate prefix",
    )?;
    Ok(())
}

#[test]
fn pkcs11_mock_negative_paths_are_stable_without_committed_payloads() -> TestResult {
    let fx = Factory::deterministic_from_str("external-pkcs11-negative-paths");
    let provider = fx.pkcs11_mock("tenant-a", Pkcs11MockSpec::basic("HSM-APP"));
    let valid = *provider
        .key_handles()
        .first()
        .ok_or("expected at least one key handle")?;
    let signature = provider
        .sign(valid, b"payload")
        .ok_or("known handle failed to sign")?;

    check(
        provider.sign(KeyHandle(999), b"payload").is_none(),
        "unknown handle signed",
    )?;
    check(
        !provider.verify(KeyHandle(999), b"payload", &signature),
        "unknown handle verified",
    )?;
    check(
        provider.key_label(KeyHandle(999)).is_none(),
        "unknown handle has a label",
    )?;
    check(
        provider.certificate_der(KeyHandle(999)).is_none(),
        "unknown handle has a certificate",
    )?;
    check(
        provider.next_sign_count() == 1,
        "first sign count is incorrect",
    )?;
    check(
        provider.next_sign_count() == 2,
        "sign count did not advance",
    )?;
    Ok(())
}
