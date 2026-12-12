#![cfg(test)]

use std::collections::BTreeMap;
use std::path::Path;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use uselesskey::{Factory, WebhookFactoryExt, WebhookPayloadSpec, WebhookProfile};

type Headers = BTreeMap<String, String>;
const PROFILES: [WebhookProfile; 3] = [
    WebhookProfile::GitHub,
    WebhookProfile::Stripe,
    WebhookProfile::Slack,
];
const WINDOW: u64 = 300;

#[derive(Debug, PartialEq, Eq)]
enum Rejection {
    MissingHeader,
    MalformedHeader,
    StaleTimestamp,
    InvalidSignature,
}

fn signature_header(profile: WebhookProfile) -> &'static str {
    match profile {
        WebhookProfile::GitHub => "X-Hub-Signature-256",
        WebhookProfile::Stripe => "Stripe-Signature",
        WebhookProfile::Slack => "X-Slack-Signature",
    }
}

// Reference verifier for the single-signature request shapes in this example.
// Read the timestamp from the delivered headers. The caller supplies the
// verifier secret and clock, never a prebuilt signature input.
fn verify(
    profile: WebhookProfile,
    secret: &str,
    headers: &Headers,
    body: &[u8],
    now: i64,
) -> Result<(), Rejection> {
    use Rejection::*;
    let header = headers
        .get(signature_header(profile))
        .ok_or(MissingHeader)?;
    let (prefix, timestamp, digest) = match profile {
        WebhookProfile::GitHub => (
            String::new(),
            None,
            header.strip_prefix("sha256=").ok_or(MalformedHeader)?,
        ),
        WebhookProfile::Stripe => {
            let (time, digest) = header
                .strip_prefix("t=")
                .and_then(|rest| rest.split_once(",v1="))
                .ok_or(MalformedHeader)?;
            (format!("{time}."), Some(time), digest)
        }
        WebhookProfile::Slack => {
            let time = headers
                .get("X-Slack-Request-Timestamp")
                .ok_or(MissingHeader)?;
            let digest = header.strip_prefix("v0=").ok_or(MalformedHeader)?;
            (format!("v0:{time}:"), Some(time.as_str()), digest)
        }
    };
    let mut tag = [0; 32];
    hex::decode_to_slice(digest, &mut tag).map_err(|_| MalformedHeader)?;
    let mut mac =
        Hmac::<Sha256>::new_from_slice(secret.as_bytes()).map_err(|_| InvalidSignature)?;
    mac.update(prefix.as_bytes());
    mac.update(body);
    mac.verify_slice(&tag).map_err(|_| InvalidSignature)?;
    if let Some(time) = timestamp {
        let signed_time = time.parse::<i64>().map_err(|_| MalformedHeader)?;
        if now.abs_diff(signed_time) > WINDOW {
            return Err(StaleTimestamp);
        }
    }
    Ok(())
}

#[test]
fn github_documented_test_vector() {
    // https://docs.github.com/en/webhooks/using-webhooks/validating-webhook-deliveries
    let headers = Headers::from([(
        "X-Hub-Signature-256".into(),
        "sha256=757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17".into(),
    )]);
    assert_eq!(
        verify(
            WebhookProfile::GitHub,
            "It's a Secret to Everybody",
            &headers,
            b"Hello, World!",
            0
        ),
        Ok(())
    );
}

#[test]
fn raw_body_and_configured_secret_are_required() {
    let fx = Factory::deterministic_from_str("external-webhook-verifier");
    for profile in PROFILES {
        let fixture = fx.webhook(profile, "payment", WebhookPayloadSpec::Canonical);
        let check =
            |headers, body| verify(profile, &fixture.secret, headers, body, fixture.timestamp);
        let body = fixture.payload.as_bytes();
        assert_eq!(check(&fixture.headers, body), Ok(()));
        assert!(!format!("{fixture:?}").contains(&fixture.secret));

        let wrong = fixture.near_miss_wrong_secret();
        assert_eq!(
            check(&wrong.headers, wrong.payload.as_bytes()),
            Err(Rejection::InvalidSignature)
        );
        assert!(!format!("{wrong:?}").contains(&wrong.secret));

        // Published 0.9.1 re-signed the changed body. Keep the original
        // delivery headers explicitly so this control also works there.
        let changed = fixture.near_miss_tampered_payload();
        assert_eq!(
            check(&fixture.headers, changed.payload.as_bytes()),
            Err(Rejection::InvalidSignature)
        );
    }
}

#[test]
fn malformed_headers_and_wrong_digests_fail_differently() -> Result<(), &'static str> {
    let fx = Factory::deterministic_from_str("external-webhook-verifier");
    for profile in PROFILES {
        let f = fx.webhook(profile, "payment", WebhookPayloadSpec::Canonical);
        let check = |headers: &Headers| {
            verify(
                profile,
                &f.secret,
                headers,
                f.payload.as_bytes(),
                f.timestamp,
            )
        };
        let mut headers = f.headers.clone();
        let name = signature_header(profile);
        let mut value = headers.remove(name).ok_or("no signature in control")?;
        assert_eq!(check(&headers), Err(Rejection::MissingHeader));
        headers.insert(name.into(), "invalid".into());
        assert_eq!(check(&headers), Err(Rejection::MalformedHeader));
        let last = value.pop().ok_or("empty signature in control")?;
        value.push(if last == '0' { '1' } else { '0' });
        headers.insert(name.into(), value);
        assert_eq!(check(&headers), Err(Rejection::InvalidSignature));
    }
    Ok(())
}

#[test]
fn only_stripe_and_slack_sign_a_timestamp() {
    let fx = Factory::deterministic_from_str("external-webhook-verifier");
    for profile in PROFILES {
        let f = fx.webhook(profile, "event", WebhookPayloadSpec::Canonical);
        let stale = f.near_miss_stale_timestamp(300);
        let check = |now| {
            verify(
                profile,
                &f.secret,
                &stale.headers,
                stale.payload.as_bytes(),
                now,
            )
        };
        assert_eq!(check(stale.timestamp), Ok(()));
        assert_eq!(check(f.timestamp - 1), Ok(()));
        if profile == WebhookProfile::GitHub {
            assert_eq!(check(f.timestamp), Ok(()));
        } else {
            assert_eq!(check(f.timestamp), Err(Rejection::StaleTimestamp));
        }
    }
}

#[test]
fn verify_delivered_bytes_before_parsing_json() -> Result<(), serde_json::Error> {
    let fx = Factory::deterministic_from_str("external-webhook-verifier");
    for profile in PROFILES {
        let raw = " { \"event\": \"café\" }\n";
        let f = fx.webhook(profile, "whitespace", WebhookPayloadSpec::Raw(raw.into()));
        let check = |bytes| verify(profile, &f.secret, &f.headers, bytes, f.timestamp);
        assert_eq!(check(raw.as_bytes()), Ok(()));
        let parsed: serde_json::Value = serde_json::from_str(raw)?;
        let reserialized = serde_json::to_vec(&parsed)?;
        assert_eq!(check(&reserialized), Err(Rejection::InvalidSignature));

        let bad = fx.webhook(profile, "malformed", WebhookPayloadSpec::Raw("{".into()));
        assert_eq!(
            verify(
                profile,
                &bad.secret,
                &bad.headers,
                bad.payload.as_bytes(),
                bad.timestamp
            ),
            Ok(())
        );
        assert!(serde_json::from_str::<serde_json::Value>(&bad.payload).is_err());
    }
    Ok(())
}

#[test]
#[ignore = "set USELESSKEY_WEBHOOK_BUNDLE to a generated webhook bundle"]
fn verify_cli_webhook_bundle() -> Result<(), Box<dyn std::error::Error>> {
    use Rejection::*;
    #[derive(serde::Deserialize)]
    struct Request {
        headers: Headers,
        body: String,
        verifier_secret: String,
        timestamp: i64,
    }

    let bundle = std::env::var("USELESSKEY_WEBHOOK_BUNDLE")?;
    let read = |name: &str| -> Result<Request, Box<dyn std::error::Error>> {
        let path = Path::new(&bundle)
            .join("requests")
            .join(format!("{name}.json"));
        Ok(serde_json::from_slice(&std::fs::read(path)?)?)
    };
    let control = read("valid")?;
    for (name, expected) in [
        ("valid", Ok(())),
        ("negative-tampered-body", Err(InvalidSignature)),
        ("negative-wrong-secret", Err(InvalidSignature)),
        ("negative-stale-timestamp", Err(StaleTimestamp)),
        ("negative-missing-signature", Err(MissingHeader)),
        ("negative-malformed-signature", Err(MalformedHeader)),
    ] {
        let request = read(name)?;
        assert_eq!(
            verify(
                WebhookProfile::Stripe,
                &control.verifier_secret,
                &request.headers,
                request.body.as_bytes(),
                control.timestamp
            ),
            expected,
            "{name}"
        );
    }
    Ok(())
}
