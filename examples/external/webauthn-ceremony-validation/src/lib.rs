#[cfg(test)]
use serde_json::Value;
#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_webauthn::{AttestationMode, WebAuthnFactoryExt, WebAuthnSpec};

#[test]
fn webauthn_fixtures_exercise_registration_and_assertion_paths() -> Result<(), &'static str> {
    let fx = Factory::deterministic_from_str("external-webauthn-ceremony-validation");
    let mut spec = WebAuthnSpec::packed("login.example.com", b"challenge");
    spec.attestation_mode = AttestationMode::SelfAttestation;

    let registration = fx.webauthn_registration("alice", spec.clone());
    let assertion = fx.webauthn_assertion("alice", spec);

    let registration_client = client_data(&registration.client_data_json)?;
    assert_eq!(registration_client["type"], "webauthn.create");
    assert_eq!(registration_client["origin"], "https://login.example.com");
    assert_eq!(registration_client["challenge"], "Y2hhbGxlbmdl");
    assert_eq!(registration_client["crossOrigin"], false);

    let assertion_client = client_data(&assertion.client_data_json)?;
    assert_eq!(assertion_client["type"], "webauthn.get");
    assert_eq!(assertion_client["origin"], "https://login.example.com");
    assert_eq!(assertion_client["challenge"], "Y2hhbGxlbmdl");

    assert_eq!(
        &registration.authenticator_data[..32],
        &registration.rp_id_hash
    );
    assert_eq!(registration.authenticator_data[32] & 0x41, 0x41);
    assert_eq!(assertion.rp_id_hash, registration.rp_id_hash);
    assert_eq!(
        assertion_counter(&assertion.authenticator_data, &registration.rp_id_hash)?,
        assertion.sign_count
    );
    assert_eq!(
        assertion.sign_count,
        registration.sign_count.saturating_add(1)
    );
    assert_eq!(assertion.signature.len(), 32);
    Ok(())
}

#[test]
fn webauthn_negative_inputs_are_stable_without_committed_payloads() {
    let fx = Factory::deterministic_from_str("external-webauthn-negative-paths");
    let expected = fx.webauthn_registration(
        "alice",
        WebAuthnSpec::packed("login.example.com", b"challenge"),
    );
    let wrong_rp = fx.webauthn_registration(
        "alice",
        WebAuthnSpec::packed("attacker.example", b"challenge"),
    );

    let assertion = fx.webauthn_assertion(
        "alice",
        WebAuthnSpec::packed("login.example.com", b"challenge"),
    );
    assert_eq!(
        assertion_counter(&assertion.authenticator_data, &expected.rp_id_hash),
        Ok(assertion.sign_count)
    );
    assert_eq!(
        assertion_counter(&assertion.authenticator_data, &wrong_rp.rp_id_hash),
        Err("RP ID mismatch")
    );
    let mut tampered_authenticator_data = assertion.authenticator_data.clone();
    tampered_authenticator_data[32] ^= 0x40;
    assert_eq!(
        assertion_counter(&tampered_authenticator_data, &expected.rp_id_hash),
        Err("unexpected assertion flags")
    );
    assert_eq!(
        assertion_counter(&assertion.authenticator_data[..36], &expected.rp_id_hash),
        Err("invalid assertion length")
    );
    assert_eq!(client_data(b"{"), Err("invalid clientDataJSON"));
}

// This example expects the fixture's 37-byte assertion without extensions.
#[cfg(test)]
fn assertion_counter(data: &[u8], expected_rp: &[u8; 32]) -> Result<u32, &'static str> {
    const USER_PRESENT: u8 = 0x01;
    const ATTESTED_CREDENTIAL_DATA: u8 = 0x40;
    let data: &[u8; 37] = data.try_into().map_err(|_| "invalid assertion length")?;
    if &data[..32] != expected_rp {
        return Err("RP ID mismatch");
    }
    if data[32] & (USER_PRESENT | ATTESTED_CREDENTIAL_DATA) != USER_PRESENT {
        return Err("unexpected assertion flags");
    }
    Ok(u32::from_be_bytes([data[33], data[34], data[35], data[36]]))
}

#[cfg(test)]
fn client_data(bytes: &[u8]) -> Result<Value, &'static str> {
    serde_json::from_slice(bytes).map_err(|_| "invalid clientDataJSON")
}
