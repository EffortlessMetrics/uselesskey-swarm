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

#[test]
fn pgp_armored_fixtures_exercise_private_and_public_parse_paths() -> Result<(), &'static str> {
    let fx = Factory::deterministic_from_str("external-pgp-armored-validation");
    let key = fx.pgp("release signer", PgpSpec::ed25519());

    assert!(
        key.private_key_armored()
            .contains("BEGIN PGP PRIVATE KEY BLOCK")
    );
    assert!(
        key.public_key_armored()
            .contains("BEGIN PGP PUBLIC KEY BLOCK")
    );
    assert_eq!(
        key.user_id(),
        "release signer <release-signer@uselesskey.test>"
    );

    let (secret, _) = SignedSecretKey::from_armor_single(Cursor::new(key.private_key_armored()))
        .map_err(|_| "armored private key parses")?;
    let (public, _) = SignedPublicKey::from_armor_single(Cursor::new(key.public_key_armored()))
        .map_err(|_| "armored public key parses")?;

    secret
        .verify_bindings()
        .map_err(|_| "invalid secret key binding")?;
    public
        .verify_bindings()
        .map_err(|_| "invalid public key binding")?;
    assert_eq!(secret.fingerprint().to_string(), key.fingerprint());
    assert_eq!(public.fingerprint().to_string(), key.fingerprint());
    Ok(())
}

#[test]
fn pgp_binary_fixtures_exercise_transferable_key_paths() -> Result<(), &'static str> {
    let fx = Factory::deterministic_from_str("external-pgp-binary-validation");
    let key = fx.pgp("binary signer", PgpSpec::rsa_2048());

    let secret = SignedSecretKey::from_bytes(Cursor::new(key.private_key_binary()))
        .map_err(|_| "binary private key parses")?;
    let public = SignedPublicKey::from_bytes(Cursor::new(key.public_key_binary()))
        .map_err(|_| "binary public key parses")?;

    secret
        .verify_bindings()
        .map_err(|_| "invalid secret key binding")?;
    public
        .verify_bindings()
        .map_err(|_| "invalid public key binding")?;
    assert_eq!(secret.fingerprint().to_string(), key.fingerprint());
    assert_eq!(public.fingerprint().to_string(), key.fingerprint());
    assert!(!key.private_key_binary().is_empty());
    assert!(!key.public_key_binary().is_empty());
    Ok(())
}

#[test]
fn pgp_fixture_negative_inputs_are_stable_without_committed_payloads() -> Result<(), &'static str> {
    let fx = Factory::deterministic_from_str("external-pgp-negative-paths");
    let key = fx.pgp("policy signer", PgpSpec::ed25519());

    let corrupt = key.private_key_armored_corrupt(CorruptPem::BadBase64);
    assert!(corrupt != key.private_key_armored());
    assert!(SignedSecretKey::from_armor_single(Cursor::new(&corrupt)).is_err());

    let truncated = key.private_key_binary_truncated(32);
    assert_eq!(truncated.len(), 32);
    assert!(SignedSecretKey::from_bytes(Cursor::new(&truncated)).is_err());

    let mismatched = key.mismatched_public_key_armored();
    let (mismatched_public, _) = SignedPublicKey::from_armor_single(Cursor::new(&mismatched))
        .map_err(|_| "mismatched public key parses")?;
    assert!(mismatched_public.fingerprint().to_string() != key.fingerprint());

    let debug = format!("{key:?}");
    assert!(!debug.contains("BEGIN PGP PRIVATE KEY BLOCK"));
    assert!(!debug.contains("BEGIN PGP PUBLIC KEY BLOCK"));
    Ok(())
}
