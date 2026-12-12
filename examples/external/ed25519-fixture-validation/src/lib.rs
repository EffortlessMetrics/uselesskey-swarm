#[cfg(test)]
use ed25519_dalek::pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};
#[cfg(test)]
use ed25519_dalek::{SigningKey, VerifyingKey};
#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_core::negative::CorruptPem;
#[cfg(test)]
use uselesskey_ed25519::{Ed25519FactoryExt, Ed25519Spec};

#[cfg(test)]
type TestResult<T = ()> = Result<T, &'static str>;

#[cfg(test)]
fn check(condition: bool, message: &'static str) -> TestResult {
    condition.then_some(()).ok_or(message)
}

#[test]
fn ed25519_fixtures_exercise_pkcs8_and_spki_parse_paths() -> TestResult {
    let fx = Factory::deterministic_from_str("external-ed25519-parse");
    let key = fx.ed25519("release-signer", Ed25519Spec::new());

    check(key.label() == "release-signer", "unexpected Ed25519 label")?;
    check(key.spec() == Ed25519Spec::new(), "unexpected Ed25519 spec")?;
    check(
        key.private_key_pkcs8_pem().contains("BEGIN PRIVATE KEY"),
        "missing private PEM marker",
    )?;
    check(
        key.public_key_spki_pem().contains("BEGIN PUBLIC KEY"),
        "missing public PEM marker",
    )?;

    let private_pem = SigningKey::from_pkcs8_pem(key.private_key_pkcs8_pem())
        .map_err(|_| "failed to parse private PEM")?;
    let public_pem = VerifyingKey::from_public_key_pem(key.public_key_spki_pem())
        .map_err(|_| "failed to parse public PEM")?;
    check(
        private_pem.verifying_key().as_bytes() == public_pem.as_bytes(),
        "PEM keys disagree",
    )?;

    let private_der = SigningKey::from_pkcs8_der(key.private_key_pkcs8_der())
        .map_err(|_| "failed to parse private DER")?;
    let public_der = VerifyingKey::from_public_key_der(key.public_key_spki_der())
        .map_err(|_| "failed to parse public DER")?;
    check(
        private_der.verifying_key().as_bytes() == public_der.as_bytes(),
        "DER keys disagree",
    )?;

    Ok(())
}

#[test]
fn ed25519_fixture_negative_inputs_are_stable_without_committed_payloads() -> TestResult {
    let fx = Factory::deterministic_from_str("external-ed25519-negatives");
    let key = fx.ed25519("policy-signer", Ed25519Spec::new());

    let corrupt_pem = key.private_key_pkcs8_pem_corrupt(CorruptPem::BadBase64);
    check(
        corrupt_pem != key.private_key_pkcs8_pem(),
        "corrupt PEM is unchanged",
    )?;
    check(
        SigningKey::from_pkcs8_pem(&corrupt_pem).is_err(),
        "corrupt PEM was accepted",
    )?;

    let truncated_der = key.private_key_pkcs8_der_truncated(16);
    check(truncated_der.len() == 16, "unexpected truncated DER length")?;
    check(
        SigningKey::from_pkcs8_der(&truncated_der).is_err(),
        "truncated DER was accepted",
    )?;

    let mismatched_der = key.mismatched_public_key_spki_der();
    let mismatched_public = VerifyingKey::from_public_key_der(&mismatched_der)
        .map_err(|_| "failed to parse mismatched public key")?;
    let original_public = VerifyingKey::from_public_key_der(key.public_key_spki_der())
        .map_err(|_| "failed to parse public key")?;
    check(
        mismatched_public.as_bytes() != original_public.as_bytes(),
        "mismatched public key is unchanged",
    )?;

    Ok(())
}

#[test]
fn ed25519_fixture_debug_output_omits_key_material() -> TestResult {
    let fx = Factory::deterministic_from_str("external-ed25519-debug");
    let key = fx.ed25519("debug-signer", Ed25519Spec::new());
    let debug = format!("{key:?}");

    check(
        debug.contains("Ed25519KeyPair"),
        "missing key type in Debug",
    )?;
    check(debug.contains("debug-signer"), "missing label in Debug")?;
    check(
        !debug.contains("BEGIN PRIVATE KEY"),
        "Debug includes private PEM",
    )?;
    check(
        !debug.contains("BEGIN PUBLIC KEY"),
        "Debug includes public PEM",
    )?;
    check(
        !debug.contains(&format!("{:?}", key.private_key_pkcs8_der())),
        "Debug includes private DER",
    )?;
    check(
        !debug.contains(&format!("{:?}", key.public_key_spki_der())),
        "Debug includes public DER",
    )?;

    Ok(())
}
