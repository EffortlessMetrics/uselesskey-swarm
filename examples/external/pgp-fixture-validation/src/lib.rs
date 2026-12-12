#[cfg(test)]
use std::io::Cursor;

#[cfg(test)]
use pgp::composed::{Deserializable, SignedPublicKey, SignedSecretKey};
#[cfg(test)]
use pgp::types::KeyDetails;
#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_core::negative::CorruptPem;
#[cfg(test)]
use uselesskey_pgp::{PgpFactoryExt, PgpSpec};

#[cfg(test)]
type TestResult<T = ()> = Result<T, &'static str>;

#[cfg(test)]
fn check(condition: bool, message: &'static str) -> TestResult {
    condition.then_some(()).ok_or(message)
}

#[test]
fn pgp_armored_fixtures_exercise_private_and_public_parse_paths() -> TestResult {
    let fx = Factory::deterministic_from_str("external-pgp-armored-validation");
    let key = fx.pgp("release signer", PgpSpec::ed25519());

    check(
        key.private_key_armored()
            .contains("BEGIN PGP PRIVATE KEY BLOCK"),
        "missing private armor",
    )?;
    check(
        key.public_key_armored()
            .contains("BEGIN PGP PUBLIC KEY BLOCK"),
        "missing public armor",
    )?;
    check(
        key.user_id() == "release signer <release-signer@uselesskey.test>",
        "wrong user ID",
    )?;

    let (secret, _) = SignedSecretKey::from_armor_single(Cursor::new(key.private_key_armored()))
        .map_err(|_| "failed to parse armored private key")?;
    let (public, _) = SignedPublicKey::from_armor_single(Cursor::new(key.public_key_armored()))
        .map_err(|_| "failed to parse armored public key")?;
    secret
        .verify_bindings()
        .map_err(|_| "invalid armored secret key binding")?;
    public
        .verify_bindings()
        .map_err(|_| "invalid armored public key binding")?;

    check(
        secret.fingerprint().to_string() == key.fingerprint(),
        "private armor fingerprint changed",
    )?;
    check(
        public.fingerprint().to_string() == key.fingerprint(),
        "public armor fingerprint changed",
    )?;
    Ok(())
}

#[test]
fn pgp_binary_fixtures_exercise_transferable_key_paths() -> TestResult {
    let fx = Factory::deterministic_from_str("external-pgp-binary-validation");
    for spec in [PgpSpec::ed25519(), PgpSpec::rsa_2048()] {
        let key = fx.pgp("binary signer", spec);

        let secret = SignedSecretKey::from_bytes(Cursor::new(key.private_key_binary()))
            .map_err(|_| "failed to parse binary private key")?;
        let public = SignedPublicKey::from_bytes(Cursor::new(key.public_key_binary()))
            .map_err(|_| "failed to parse binary public key")?;
        secret
            .verify_bindings()
            .map_err(|_| "invalid binary secret key binding")?;
        public
            .verify_bindings()
            .map_err(|_| "invalid binary public key binding")?;

        check(
            secret.fingerprint().to_string() == key.fingerprint(),
            "private binary fingerprint changed",
        )?;
        check(
            public.fingerprint().to_string() == key.fingerprint(),
            "public binary fingerprint changed",
        )?;
        check(!key.private_key_binary().is_empty(), "empty private key")?;
        check(!key.public_key_binary().is_empty(), "empty public key")?;
    }
    Ok(())
}

#[test]
fn pgp_fixture_negative_inputs_are_stable_without_committed_payloads() -> TestResult {
    let fx = Factory::deterministic_from_str("external-pgp-negative-paths");
    let key = fx.pgp("policy signer", PgpSpec::ed25519());

    let corrupt = key.private_key_armored_corrupt(CorruptPem::BadBase64);
    check(
        corrupt != key.private_key_armored(),
        "corrupted armor is unchanged",
    )?;
    check(
        SignedSecretKey::from_armor_single(Cursor::new(&corrupt)).is_err(),
        "corrupted armor was accepted",
    )?;

    let truncated = key.private_key_binary_truncated(32);
    check(truncated.len() == 32, "wrong truncated key size")?;
    check(
        SignedSecretKey::from_bytes(Cursor::new(&truncated)).is_err(),
        "truncated key was accepted",
    )?;

    let mismatched = key.mismatched_public_key_armored();
    let (mismatched_public, _) = SignedPublicKey::from_armor_single(Cursor::new(&mismatched))
        .map_err(|_| "failed to parse mismatched public key")?;
    check(
        mismatched_public.fingerprint().to_string() != key.fingerprint(),
        "mismatched key has the same fingerprint",
    )?;

    let debug = format!("{key:?}");
    check(
        !debug.contains("BEGIN PGP PRIVATE KEY BLOCK"),
        "Debug includes private armor",
    )?;
    check(
        !debug.contains("BEGIN PGP PUBLIC KEY BLOCK"),
        "Debug includes public armor",
    )?;
    Ok(())
}
