#[cfg(test)]
use ssh_key::{Certificate, PrivateKey, PublicKey, certificate::CertType};
#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_ssh::{
    SshCertFactoryExt, SshCertSpec, SshCertType, SshFactoryExt, SshSpec, SshValidity,
};

#[cfg(test)]
type TestResult<T = ()> = Result<T, &'static str>;

#[cfg(test)]
fn check(condition: bool, message: &'static str) -> TestResult {
    condition.then_some(()).ok_or(message)
}

#[test]
fn ssh_key_fixtures_exercise_private_and_authorized_key_paths() -> TestResult {
    let fx = Factory::deterministic_from_str("external-ssh-key-validation");

    let ed25519 = fx.ssh_key("deploy-ed25519", SshSpec::ed25519());
    check(
        ed25519.authorized_key_line().starts_with("ssh-ed25519 "),
        "bad Ed25519 prefix",
    )?;
    assert_private_and_public_round_trip(&ed25519)?;

    let rsa = fx.ssh_key("deploy-rsa", SshSpec::rsa());
    check(
        rsa.authorized_key_line().starts_with("ssh-rsa "),
        "bad RSA prefix",
    )?;
    assert_private_and_public_round_trip(&rsa)?;
    Ok(())
}

#[test]
fn ssh_certificate_fixtures_exercise_principals_and_validity_paths() -> TestResult {
    let fx = Factory::deterministic_from_str("external-ssh-cert-validation");
    let spec = SshCertSpec {
        principals: vec!["deploy".to_string(), "ci".to_string()],
        validity: SshValidity::new(1_700_000_000, 1_700_000_600),
        cert_type: SshCertType::User,
        critical_options: vec![(
            "force-command".to_string(),
            "/usr/local/bin/deploy".to_string(),
        )],
        extensions: vec![("permit-pty".to_string(), String::new())],
    };

    let fixture = fx.ssh_cert("deploy-user-cert", spec.clone());
    let parsed = Certificate::from_openssh(fixture.certificate_openssh())
        .map_err(|_| "failed to parse SSH cert")?;

    check(
        parsed.cert_type() == CertType::User,
        "expected user certificate",
    )?;
    check(
        parsed.valid_principals() == spec.principals.as_slice(),
        "principals changed",
    )?;
    check(
        parsed.valid_after() == spec.validity.valid_after,
        "start time changed",
    )?;
    check(
        parsed.valid_before() == spec.validity.valid_before,
        "end time changed",
    )?;
    check(
        parsed
            .critical_options()
            .get("force-command")
            .map(String::as_str)
            == Some("/usr/local/bin/deploy"),
        "force-command missing or incorrect",
    )?;
    check(
        parsed.extensions().get("permit-pty").map(String::as_str) == Some(""),
        "permit-pty missing or incorrect",
    )?;
    Ok(())
}

#[test]
fn ssh_fixture_negative_inputs_are_stable_without_committed_payloads() -> TestResult {
    let fx = Factory::deterministic_from_str("external-ssh-negative-paths");
    let key = fx.ssh_key("deploy", SshSpec::ed25519());

    let tampered_authorized_key = key
        .authorized_key_line()
        .replacen("ssh-ed25519", "ssh-rsa", 1);
    check(
        PublicKey::from_openssh(&tampered_authorized_key).is_err(),
        "tampered authorized key accepted",
    )?;

    let validity = SshValidity::new(1_700_000_000, 1_700_000_600);
    let user_cert = fx.ssh_cert("deploy-user", SshCertSpec::user(["deploy"], validity));
    let host_cert = fx.ssh_cert(
        "deploy-host",
        SshCertSpec::host(["deploy.internal"], validity),
    );

    let parsed_user = Certificate::from_openssh(user_cert.certificate_openssh())
        .map_err(|_| "failed to parse user cert")?;
    let parsed_host = Certificate::from_openssh(host_cert.certificate_openssh())
        .map_err(|_| "failed to parse host cert")?;

    check(
        parsed_user.cert_type() == CertType::User,
        "wrong user certificate type",
    )?;
    check(
        parsed_host.cert_type() == CertType::Host,
        "wrong host certificate type",
    )?;
    check(
        parsed_user.valid_principals() != parsed_host.valid_principals(),
        "user and host principals match",
    )?;

    let debug = format!("{key:?}");
    check(
        !debug.contains("BEGIN OPENSSH PRIVATE KEY"),
        "Debug includes a private key",
    )?;
    check(
        !debug.contains("ssh-ed25519 "),
        "Debug includes a public key",
    )?;
    Ok(())
}

#[cfg(test)]
fn assert_private_and_public_round_trip(key: &uselesskey_ssh::SshKeyPair) -> TestResult {
    let private = PrivateKey::from_openssh(key.private_key_openssh())
        .map_err(|_| "failed to parse OpenSSH private key")?;
    let public = PublicKey::from_openssh(key.authorized_key_line())
        .map_err(|_| "failed to parse authorized_keys line")?;

    let private_public = private
        .public_key()
        .to_openssh()
        .map_err(|_| "failed to encode private public key")?;
    let authorized_public = public
        .to_openssh()
        .map_err(|_| "failed to encode authorized key")?;
    check(
        private_public == authorized_public,
        "private and authorized keys disagree",
    )?;
    Ok(())
}
