# Webhook Verifier Fixtures

Use this downstream-shaped example when a webhook consumer test needs
deterministic HMAC request fixtures plus realistic rejection cases.

## Copy this

```toml
[dev-dependencies]
hex = "0.4"
hmac = "0.13"
serde = { version = "1", features = ["derive"] }
serde_json = "1"
sha2 = "0.11"
uselesskey = { version = "0.9.1", default-features = false, features = ["webhook"] }
```

```rust
use uselesskey::{Factory, WebhookFactoryExt, WebhookPayloadSpec};

let fx = Factory::deterministic_from_str("external-webhook-verifier");
let fixture = fx.webhook_stripe("payment", WebhookPayloadSpec::Canonical);

let stale = fixture.near_miss_stale_timestamp(300);
let wrong_secret = fixture.near_miss_wrong_secret();
let tampered = fixture.near_miss_tampered_payload();
let changed_request = (&fixture.headers, tampered.payload.as_bytes());
```

## What you get

The [tests](src/lib.rs) authenticate GitHub, Stripe, and Slack request
fixtures with RustCrypto HMAC-SHA256. They use the original verifier secret,
parse the delivered headers, and verify the raw body before parsing JSON.
The [GitHub reference vector](https://docs.github.com/en/webhooks/using-webhooks/validating-webhook-deliveries)
checks the verifier independently of the fixture factory.

## Positive path

```text
Factory::deterministic_from_str("external-webhook-verifier")
  -> fx.webhook_stripe("payment", WebhookPayloadSpec::Canonical)
  -> signed request with Stripe-Signature header and canonical payload
```

## Negative path

Keep the original headers when testing an altered body. Published 0.9.1
re-signed that body, while the current checkout preserves the original
signature. Only Stripe and Slack sign a timestamp. The test clock accepts
a 300-second difference and rejects 301 seconds. A malformed header, an
incorrect but well-formed digest, and signed malformed JSON fail at different
steps.

```text
near_miss_stale_timestamp(300)
  -> webhook_stale_timestamp: verifier rejects freshness window

near_miss_wrong_secret()
  -> webhook_wrong_secret: verifier rejects signature from another secret

near_miss_tampered_payload()
  -> webhook_tampered_body: verifier rejects changed body bytes
```

## Verify

```bash
cargo test
```

An ordinary copy uses published crates. From the repository root,
`cargo xtask external-adoption-smoke --path .` runs the same tests against
local crates and also runs the opt-in bundle test below.

## Audit / receipt

For generated CLI bundles, use:

```bash
uselesskey bundle --profile webhook --out target/uselesskey-webhook
uselesskey verify-bundle target/uselesskey-webhook
uselesskey inspect-bundle target/uselesskey-webhook
uselesskey audit-bundle target/uselesskey-webhook --out target/uselesskey-webhook-audit
USELESSKEY_WEBHOOK_BUNDLE="$PWD/target/uselesskey-webhook" \
  cargo test -- --ignored --exact verify_cli_webhook_bundle
```

The bundle test reads the six Stripe-shaped requests and uses the valid
request's clock and verifier secret for all six. GitHub, Slack, the one-digit
digest change, and the signed invalid JSON case are library examples.

The installed audit output is metadata-only. It records paths, counts, profile
metadata, stable failure classes, and boundaries without copying request bodies,
fixture secrets, or signature headers into reviewer packets.

## What this does not prove

- It checks these single-signature fixture formats with a reference verifier.
- It does not prove provider compatibility, production secret management,
  replay protection completeness, delivery behavior, transport security,
  release readiness, or downstream verifier correctness.
