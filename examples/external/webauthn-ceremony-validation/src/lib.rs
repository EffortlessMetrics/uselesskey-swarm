#[cfg(test)]
use serde_json::Value;
#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_webauthn::{AttestationMode, WebAuthnFactoryExt, WebAuthnSpec};

#[cfg(test)]
type TestResult<T = ()> = Result<T, &'static str>;

#[cfg(test)]
fn check(condition: bool, message: &'static str) -> TestResult {
    condition.then_some(()).ok_or(message)
}

#[test]
fn webauthn_fixtures_exercise_registration_and_assertion_paths() -> TestResult {
    let fx = Factory::deterministic_from_str("external-webauthn-ceremony-validation");
    let mut spec = WebAuthnSpec::packed("login.example.com", b"challenge");
    spec.attestation_mode = AttestationMode::SelfAttestation;

    let registration = fx.webauthn_registration("alice", spec.clone());
    let assertion = fx.webauthn_assertion("alice", spec);

    check(
        registration.authenticator_data.len() > 32,
        "short registration data",
    )?;
    check(
        assertion.authenticator_data.len() > 32,
        "short assertion data",
    )?;
    let registration_client = client_data(&registration.client_data_json)?;
    check(
        registration_client["type"] == "webauthn.create",
        "wrong registration type",
    )?;
    check(
        registration_client["origin"] == "https://login.example.com",
        "wrong registration origin",
    )?;
    check(
        registration_client["challenge"] == "Y2hhbGxlbmdl",
        "wrong registration challenge",
    )?;
    check(
        registration_client["crossOrigin"] == false,
        "cross-origin registration",
    )?;

    let assertion_client = client_data(&assertion.client_data_json)?;
    check(
        assertion_client["type"] == "webauthn.get",
        "wrong assertion type",
    )?;
    check(
        assertion_client["origin"] == "https://login.example.com",
        "wrong assertion origin",
    )?;
    check(
        assertion_client["challenge"] == "Y2hhbGxlbmdl",
        "wrong assertion challenge",
    )?;

    check(
        registration.authenticator_data[..32] == registration.rp_id_hash,
        "registration RP hash mismatch",
    )?;
    check(
        registration.authenticator_data[32] & 0x41 == 0x41,
        "registration flags missing",
    )?;
    check(
        assertion.authenticator_data[..32] == assertion.rp_id_hash,
        "assertion RP hash mismatch",
    )?;
    check(
        assertion.authenticator_data[32] & 0x01 == 0x01,
        "assertion user presence flag missing",
    )?;
    check(
        assertion.sign_count == registration.sign_count.saturating_add(1),
        "unexpected sign count",
    )?;
    check(
        assertion.signature.len() == 32,
        "unexpected signature length",
    )?;
    Ok(())
}

#[test]
fn webauthn_negative_inputs_are_stable_without_committed_payloads() -> TestResult {
    let fx = Factory::deterministic_from_str("external-webauthn-negative-paths");
    let expected = fx.webauthn_registration(
        "alice",
        WebAuthnSpec::packed("login.example.com", b"challenge"),
    );
    let wrong_rp = fx.webauthn_registration(
        "alice",
        WebAuthnSpec::packed("attacker.example", b"challenge"),
    );

    check(
        wrong_rp.authenticator_data.len() >= 32 && expected.authenticator_data.len() >= 32,
        "missing RP hash",
    )?;
    check(
        wrong_rp.rp_id_hash != expected.rp_id_hash,
        "changing the RP preserved its hash",
    )?;
    check(
        wrong_rp.authenticator_data[..32] != expected.authenticator_data[..32],
        "changing the RP preserved authenticator data",
    )?;

    let assertion = fx.webauthn_assertion(
        "alice",
        WebAuthnSpec::packed("login.example.com", b"challenge"),
    );
    let mut tampered_authenticator_data = assertion.authenticator_data.clone();
    *tampered_authenticator_data
        .get_mut(32)
        .ok_or("missing authenticator flags")? ^= 0x40;

    check(
        tampered_authenticator_data != assertion.authenticator_data,
        "tampering left authenticator data unchanged",
    )?;
    Ok(())
}

#[cfg(test)]
fn client_data(bytes: &[u8]) -> TestResult<Value> {
    serde_json::from_slice(bytes).map_err(|_| "failed to parse clientDataJSON")
}
