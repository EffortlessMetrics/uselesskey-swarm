#![cfg(test)]

use hmac::{Hmac, KeyInit, Mac};
use sha2::{Sha256, Sha384, Sha512};
use uselesskey_core::Factory;
use uselesskey_hmac::{HmacFactoryExt, HmacSecret, HmacSpec};

#[test]
fn hmac_fixtures_exercise_secret_lengths_and_algorithm_paths() {
    let fx = Factory::deterministic_from_str("external-hmac-shape-validation");

    for (label, spec, alg, byte_len) in [
        ("webhook-hs256", HmacSpec::hs256(), "HS256", 32),
        ("jwt-hs384", HmacSpec::hs384(), "HS384", 48),
        ("session-hs512", HmacSpec::hs512(), "HS512", 64),
    ] {
        let secret = fx.hmac(label, spec);

        assert_eq!(secret.label(), label);
        assert_eq!(secret.spec().alg_name(), alg);
        assert_eq!(secret.secret_bytes().len(), byte_len);
    }
}

#[test]
fn hmac_fixtures_drive_positive_and_negative_signature_policy() -> Result<(), &'static str> {
    check_tags::<Hmac<Sha256>, Hmac<Sha512>>(HmacSpec::hs256())?;
    check_tags::<Hmac<Sha384>, Hmac<Sha256>>(HmacSpec::hs384())?;
    check_tags::<Hmac<Sha512>, Hmac<Sha384>>(HmacSpec::hs512())
}

fn check_tags<M: KeyInit + Mac, Other: KeyInit + Mac>(spec: HmacSpec) -> Result<(), &'static str> {
    let fx = Factory::deterministic_from_str("external-hmac-policy-validation");
    let secret = fx.hmac("webhook-shared-secret", spec);
    let wrong_secret = fx.hmac("other-webhook-secret", spec);
    let message = br#"{"event":"invoice.paid","id":"evt_test"}"#;
    let tampered = br#"{"event":"invoice.voided","id":"evt_test"}"#;
    let tag = mac::<M>(&secret, message)?.finalize().into_bytes();

    assert!(mac::<M>(&secret, message)?.verify_slice(&tag).is_ok());
    assert!(mac::<M>(&secret, tampered)?.verify_slice(&tag).is_err());
    assert!(
        mac::<M>(&wrong_secret, message)?
            .verify_slice(&tag)
            .is_err()
    );
    // Change only the algorithm. Generating a different fixture would also
    // change the secret, so it wouldn't isolate this failure.
    assert!(mac::<Other>(&secret, message)?.verify_slice(&tag).is_err());
    Ok(())
}

#[test]
fn hmac_fixture_debug_output_omits_secret_material() {
    let fx = Factory::deterministic_from_str("external-hmac-debug-validation");
    let secret = fx.hmac("debug-webhook-secret", HmacSpec::hs384());
    let debug = format!("{secret:?}");

    assert!(debug.contains("HmacSecret"));
    assert!(debug.contains("debug-webhook-secret"));
    assert!(!debug.contains(&format!("{:?}", secret.secret_bytes())));
}

fn mac<M: KeyInit + Mac>(secret: &HmacSecret, message: &[u8]) -> Result<M, &'static str> {
    let mut mac = M::new_from_slice(secret.secret_bytes()).map_err(|_| "invalid HMAC key")?;
    mac.update(message);
    Ok(mac)
}
