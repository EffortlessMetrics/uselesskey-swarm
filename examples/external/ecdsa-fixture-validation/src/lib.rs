#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_core::negative::CorruptPem;
#[cfg(test)]
use uselesskey_ecdsa::{EcdsaFactoryExt, EcdsaSpec};

#[cfg(test)]
type TestResult<T = ()> = Result<T, &'static str>;

#[cfg(test)]
fn check(condition: bool, message: &'static str) -> TestResult {
    condition.then_some(()).ok_or(message)
}

#[test]
fn ecdsa_fixtures_exercise_es256_pkcs8_and_spki_parse_paths() -> TestResult {
    use p256::pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};

    let fx = Factory::deterministic_from_str("external-ecdsa-es256-parse");
    let key = fx.ecdsa("release-signer-es256", EcdsaSpec::es256());

    check(
        key.label() == "release-signer-es256",
        "unexpected ES256 label",
    )?;
    check(key.spec() == EcdsaSpec::es256(), "unexpected ES256 spec")?;
    check(
        key.private_key_pkcs8_pem().contains("BEGIN PRIVATE KEY"),
        "missing private PEM marker",
    )?;
    check(
        key.public_key_spki_pem().contains("BEGIN PUBLIC KEY"),
        "missing public PEM marker",
    )?;

    p256::SecretKey::from_pkcs8_pem(key.private_key_pkcs8_pem())
        .map_err(|_| "failed to parse ES256 private PEM")?;
    p256::PublicKey::from_public_key_pem(key.public_key_spki_pem())
        .map_err(|_| "failed to parse ES256 public PEM")?;
    p256::SecretKey::from_pkcs8_der(key.private_key_pkcs8_der())
        .map_err(|_| "failed to parse ES256 private DER")?;
    p256::PublicKey::from_public_key_der(key.public_key_spki_der())
        .map_err(|_| "failed to parse ES256 public DER")?;

    Ok(())
}

#[test]
fn ecdsa_fixtures_exercise_es384_pkcs8_and_spki_parse_paths() -> TestResult {
    use p384::pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};

    let fx = Factory::deterministic_from_str("external-ecdsa-es384-parse");
    let key = fx.ecdsa("release-signer-es384", EcdsaSpec::es384());

    check(
        key.label() == "release-signer-es384",
        "unexpected ES384 label",
    )?;
    check(key.spec() == EcdsaSpec::es384(), "unexpected ES384 spec")?;

    p384::SecretKey::from_pkcs8_pem(key.private_key_pkcs8_pem())
        .map_err(|_| "failed to parse ES384 private PEM")?;
    p384::PublicKey::from_public_key_pem(key.public_key_spki_pem())
        .map_err(|_| "failed to parse ES384 public PEM")?;
    p384::SecretKey::from_pkcs8_der(key.private_key_pkcs8_der())
        .map_err(|_| "failed to parse ES384 private DER")?;
    p384::PublicKey::from_public_key_der(key.public_key_spki_der())
        .map_err(|_| "failed to parse ES384 public DER")?;

    Ok(())
}

#[test]
fn ecdsa_fixture_negative_inputs_are_stable_without_committed_payloads() -> TestResult {
    use p256::pkcs8::{DecodePrivateKey as _, DecodePublicKey as _};

    let fx = Factory::deterministic_from_str("external-ecdsa-negatives");
    let key = fx.ecdsa("policy-signer-es256", EcdsaSpec::es256());

    let corrupt_pem = key.private_key_pkcs8_pem_corrupt(CorruptPem::BadBase64);
    check(
        corrupt_pem != key.private_key_pkcs8_pem(),
        "corrupt PEM is unchanged",
    )?;
    check(
        p256::SecretKey::from_pkcs8_pem(&corrupt_pem).is_err(),
        "corrupt PEM was accepted",
    )?;

    let truncated_der = key.private_key_pkcs8_der_truncated(16);
    check(truncated_der.len() == 16, "unexpected truncated DER length")?;
    check(
        p256::SecretKey::from_pkcs8_der(&truncated_der).is_err(),
        "truncated DER was accepted",
    )?;

    let mismatched_der = key.mismatched_public_key_spki_der();
    check(
        mismatched_der != key.public_key_spki_der(),
        "mismatched public key is unchanged",
    )?;
    p256::PublicKey::from_public_key_der(&mismatched_der)
        .map_err(|_| "failed to parse mismatched ES256 public key")?;

    Ok(())
}

#[test]
fn ecdsa_fixture_debug_output_omits_key_material() -> TestResult {
    let fx = Factory::deterministic_from_str("external-ecdsa-debug");
    let key = fx.ecdsa("debug-signer-es384", EcdsaSpec::es384());
    let debug = format!("{key:?}");

    check(debug.contains("EcdsaKeyPair"), "missing key type in Debug")?;
    check(
        debug.contains("debug-signer-es384"),
        "missing label in Debug",
    )?;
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
