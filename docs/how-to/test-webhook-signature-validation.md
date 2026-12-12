# Test Webhook Signature Validation

Use this guide when a webhook consumer needs deterministic signed requests and
realistic rejection cases for GitHub-style, Stripe-style, or Slack-style HMAC
verification.

## Copy this

For Rust tests using the published API:

```toml
[dev-dependencies]
uselesskey = { version = "0.9.1", default-features = false, features = ["webhook"] }
```

```rust
use uselesskey::{Factory, NearMissScenario, WebhookFactoryExt, WebhookPayloadSpec};

let fx = Factory::deterministic_from_str("webhook-signature-tests");
let fixture = fx.webhook_stripe("payment", WebhookPayloadSpec::Canonical);

let stale = fixture.near_miss_stale_timestamp(300);
let wrong_secret = fixture.near_miss_wrong_secret();
let mut tampered = fixture.near_miss_tampered_payload();
// Restore what the sender actually signed on 0.9.1 and 0.10.0.
tampered.headers.clone_from(&fixture.headers);
tampered.signature_input.clone_from(&fixture.signature_input);
assert!(tampered.payload == format!("{}\n", fixture.payload));

assert_eq!(stale.scenario, NearMissScenario::StaleTimestamp);
assert_eq!(wrong_secret.scenario, NearMissScenario::WrongSecret);
assert_eq!(tampered.scenario, NearMissScenario::TamperedPayload);
```

Verify the raw request body with the original configured secret. In this
checkout, `near_miss_tampered_payload()` retains the original headers and
signed input while appending a newline to the delivered body. Versions 0.9.1
and 0.10.0 re-sign the changed bytes, so the example restores the original
headers and signed input. You can omit those two assignments with the
corrected helper. The CLI bundle already preserves the original signature.

Use the configured `fixture.secret` for the wrong-secret case as well.

## Next pre-1.0 minor helpers

The current repository checkout also provides two deterministic rejection
helpers that are not part of published `0.9.1`. They will be available in the
next pre-1.0 minor release. Do not add a future version to a copyable dependency
snippet before publication; use a path dependency when testing this checkout.

```rust
let near_signature = fixture.near_miss_signature();
let malformed = fixture.near_miss_malformed_canonical_payload();

assert_eq!(near_signature.scenario, NearMissScenario::NearMissSignature);
assert_eq!(
    malformed.scenario,
    NearMissScenario::MalformedCanonicalPayload
);
```

`NearMissScenario` is non-exhaustive because the negative-fixture taxonomy can
gain new rejection classes. Downstream `match` expressions must include a
wildcard arm, otherwise they fail to compile against a newer minor release.

For file-based CI fixtures:

```bash
uselesskey bundle --profile webhook --out target/webhook-fixtures
uselesskey verify-bundle target/webhook-fixtures
uselesskey inspect-bundle target/webhook-fixtures
uselesskey audit-bundle target/webhook-fixtures --ci --expect-profile webhook --policy strict --out target/webhook-fixtures-audit
```

## What you get

The Rust path gives a signed request fixture with:

- provider-shaped headers such as `Stripe-Signature`,
  `X-Hub-Signature-256`, or `X-Slack-Signature`;
- canonical or raw payload bytes;
- a deterministic fixture secret;
- near-miss fixtures for freshness, secret, body, digest, and JSON parsing
  failures.

The installed CLI bundle writes:

| File | Stable class | Intended failure |
| --- | --- | --- |
| `requests/valid.json` | valid request accepted | verifier accepts the provider base string and HMAC |
| `requests/negative-tampered-body.json` | `webhook_tampered_body` | verifier rejects a body that no longer matches signed bytes |
| `requests/negative-wrong-secret.json` | `webhook_wrong_secret` | verifier rejects a signature made with another secret |
| `requests/negative-stale-timestamp.json` | `webhook_stale_timestamp` | verifier rejects a timestamp outside tolerance |
| `requests/negative-missing-signature.json` | `webhook_missing_signature` | verifier rejects a missing signature header |
| `requests/negative-malformed-signature.json` | `webhook_malformed_signature` | verifier rejects an unparsable signature header |

The bundle also writes `manifest.json`, `evidence/webhook-profile.md`, and
metadata receipts under `receipts/`.

## Positive path: valid request accepted

A positive webhook test reconstructs the provider base string, recomputes
HMAC-SHA256 with the fixture secret, and compares it with the fixture header.

| Profile | Header | Base string |
| --- | --- | --- |
| GitHub | `X-Hub-Signature-256: sha256=<hex>` | `body` |
| Stripe | `Stripe-Signature: t=<ts>,v1=<hex>` | `format!("{ts}.{body}")` |
| Slack | `X-Slack-Signature: v0=<hex>` and `X-Slack-Request-Timestamp` | `format!("v0:{ts}:{body}")` |

The [external verifier](../../examples/external/webhook-verifier/) parses
the headers and authenticates the **delivered bytes** for all three profiles.
It tests the GitHub reference vector, UTF-8 content, and whitespace that
would be lost by reserializing JSON. Parse the body only after checking the
signature. The example uses a fixed clock and a 300-second tolerance for
Stripe and Slack. The GitHub HMAC does not authenticate a timestamp.

## Negative path

Use the near-miss constructors when a Rust test should assert a specific
verifier rejection:

| Fixture or constructor | Stable class | Expected downstream rejection |
| --- | --- | --- |
| `near_miss_stale_timestamp(300)` | `webhook_stale_timestamp` | Stripe or Slack signature verifies, then freshness check rejects |
| `near_miss_wrong_secret()` | `webhook_wrong_secret` | signature compare rejects unknown secret |
| `near_miss_tampered_payload()` | `webhook_tampered_body` | signature compare rejects changed body bytes |
| `near_miss_signature()` | `webhook_near_miss_signature` | verifier rejects a well-formed header whose digest differs by one hex digit |
| `near_miss_malformed_canonical_payload()` | `webhook_malformed_canonical_payload` | signature verifies, then the application rejects malformed JSON |
| `requests/negative-missing-signature.json` | `webhook_missing_signature` | verifier rejects a request without the signature credential |
| `requests/negative-malformed-signature.json` | `webhook_malformed_signature` | parser or verifier rejects invalid signature encoding |

The two Rust-only helpers are intentionally not added to the webhook bundle.
`near_miss_signature()` keeps the provider header shape valid so the rejection
comes from digest comparison. `near_miss_malformed_canonical_payload()` signs
the malformed bytes as delivered. The external example uses a raw payload
and a one-digit signature edit to exercise these cases on 0.9.1 too.

Use the installed bundle when the test needs JSON request fixtures and
metadata-only audit receipts.

## Verify

For the clean-project facade example:

```bash
cargo test --manifest-path examples/external/webhook-verifier/Cargo.toml
```

For the installed bundle path:

```bash
uselesskey verify-bundle target/webhook-fixtures
uselesskey inspect-bundle target/webhook-fixtures
USELESSKEY_WEBHOOK_BUNDLE="$PWD/target/webhook-fixtures" \
  cargo test --manifest-path examples/external/webhook-verifier/Cargo.toml \
  -- --ignored --exact verify_cli_webhook_bundle
```

Repo-local proof for this workflow:

```bash
cargo xtask external-adoption-smoke --path . --library-examples
cargo xtask external-adoption-smoke --path .
cargo xtask no-blob
```

## Audit / receipt

Write a metadata-only reviewer packet with the strict CI preset:

```bash
uselesskey audit-bundle \
  target/webhook-fixtures \
  --ci \
  --expect-profile webhook \
  --policy strict \
  --out target/webhook-fixtures-audit
```

Attach:

```text
target/webhook-fixtures-audit/bundle-audit.json
target/webhook-fixtures-audit/bundle-audit.md
```

The audit receipt records paths, counts, profile metadata, stable failure
classes, and boundaries. It must not copy webhook request bodies, secrets, or
signature headers into reviewer packets.

## What this does not prove

- It does not prove production provider compatibility.
- It does not prove webhook delivery, retry, or back-off behavior.
- It does not prove replay protection beyond timestamp tolerance checks.
- It does not prove production secret custody or rotation policy.
- It does not prove transport security.

## See also

- [`../../crates/uselesskey-webhook/README.md`](../../crates/uselesskey-webhook/README.md)
- [`../specs/USELESSKEY-SPEC-0011-webhook-contract-pack.md`](../specs/USELESSKEY-SPEC-0011-webhook-contract-pack.md)
- [`test-jwt-negative-validation.md`](test-jwt-negative-validation.md)
