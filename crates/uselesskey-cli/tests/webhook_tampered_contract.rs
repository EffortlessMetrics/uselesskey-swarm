#![cfg(feature = "generate")]

use std::fs;
use std::path::Path;

use assert_cmd::Command;
use ring::hmac;
use serde_json::Value;
use tempfile::tempdir;
use uselesskey_test_support::{TestResult, ensure, ensure_eq, require_ok, require_some};

#[test]
fn webhook_bundle_tampered_request_preserves_the_valid_signed_pair() -> TestResult<()> {
    let temp = require_ok(tempdir(), "tempdir")?;
    let bundle_dir = temp.path().join("webhook");
    let mut cmd = require_ok(Command::cargo_bin("uselesskey"), "uselesskey bin")?;
    cmd.args([
        "bundle",
        "--profile",
        "webhook",
        "--seed",
        "webhook-cli-tamper-contract",
        "--label",
        "payment",
        "--out",
    ])
    .arg(&bundle_dir)
    .assert()
    .success();

    let requests = bundle_dir.join("requests");
    let valid = read_json(&requests.join("valid.json"))?;
    let tampered = read_json(&requests.join("negative-tampered-body.json"))?;
    let wrong = read_json(&requests.join("negative-wrong-secret.json"))?;

    ensure_eq!(valid["expected_result"], "accept");
    ensure_eq!(tampered["expected_result"], "reject");
    ensure_eq!(tampered["rejection_class"], "tampered_body");
    ensure!(valid["verifier_secret"] == tampered["verifier_secret"]);
    ensure!(valid["verifier_secret"] == wrong["verifier_secret"]);
    ensure!(valid["headers"] == tampered["headers"]);
    ensure_eq!(valid["timestamp"], tampered["timestamp"]);
    ensure_eq!(valid["signature_profile"], tampered["signature_profile"]);

    let secret = require_some(valid["verifier_secret"].as_str(), "configured secret")?;
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let valid_body = require_some(valid["body"].as_str(), "valid body")?;
    let tampered_body = require_some(tampered["body"].as_str(), "tampered body")?;
    ensure!(tampered_body == format!("{valid_body}\n"));
    ensure!(verify(&key, &valid, valid_body)?);
    ensure!(!verify(&key, &tampered, tampered_body)?);
    ensure!(verify(&key, &tampered, valid_body)?);
    ensure!(wrong["body"] == valid["body"]);
    ensure!(!verify(&key, &wrong, valid_body)?);
    Ok(())
}

// Parse the emitted header independently. A missing or malformed signature
// fails the test instead of satisfying the negative verification assertion.
fn verify(key: &hmac::Key, request: &Value, body: &str) -> TestResult<bool> {
    let signature = require_some(
        request["headers"]["Stripe-Signature"].as_str(),
        "Stripe signature header",
    )?;
    let (time, digest) = require_some(signature.split_once(",v1="), "signature version")?;
    let timestamp = require_some(time.strip_prefix("t="), "timestamp prefix")?;
    let parsed = require_ok(timestamp.parse::<i64>(), "timestamp")?;
    ensure_eq!(request["timestamp"].as_i64(), Some(parsed));
    let tag = require_ok(hex::decode(digest), "hex signature")?;
    ensure_eq!(tag.len(), 32);
    Ok(hmac::verify(key, format!("{timestamp}.{body}").as_bytes(), &tag).is_ok())
}

fn read_json(path: &Path) -> TestResult<Value> {
    let bytes = require_ok(fs::read(path), format!("read {}", path.display()))?;
    require_ok(serde_json::from_slice(&bytes), "parse request")
}
