# TLS Chain Validation Fixtures

Use this example to test rustls certificate validation over an in-memory
connection. It needs no network or changes to the system trust store.

## Copy this

```toml
[dev-dependencies]
rustls = { version = "0.23.40", default-features = false, features = ["std", "ring"] }
uselesskey = { version = "0.9.1", default-features = false, features = ["x509"] }
uselesskey-rustls = { version = "0.9.1", features = ["tls-config", "rustls-ring"] }
```

```rust
use uselesskey::{ChainSpec, Factory, X509FactoryExt};
use uselesskey_rustls::{RustlsClientConfigExt, RustlsServerConfigExt};

let fx = Factory::deterministic_from_str("external-tls-chain-validation");
let chain = fx.x509_chain(
    "service",
    ChainSpec::new("valid.tls.uselesskey.test"),
);

let server = chain.server_config_rustls();
let client = chain.client_config_rustls();
```

## What you get

The [tests](src/lib.rs) use rustls 0.23 with the ring provider. The client
trusts a generated root, verifies the intermediate-signed leaf for
`valid.tls.uselesskey.test`, and checks the certificate dates at
2026-01-01 UTC. The server sends its fixture chain during the handshake.

## Positive path

```text
Factory::deterministic_from_str("external-tls-chain-validation")
  -> fx.x509_chain("service", ChainSpec::new("valid.tls.uselesskey.test"))
  -> trusted_chain_exchanges_application_data sends ping and receives pong
```

## Negative path

Each negative must fail during certificate verification. The table also
identifies the corresponding certificate in the CLI `tls` bundle.

| Test | rustls rejection | Bundle certificate |
| --- | --- | --- |
| `expired_leaf_is_rejected` | expired | `negative-expired-leaf.pem` |
| `future_leaf_is_rejected` | not valid yet | `negative-not-yet-valid.pem` |
| `wrong_hostname_is_rejected` | name mismatch | `negative-wrong-hostname.pem` |
| `untrusted_root_is_rejected` | unknown issuer | `negative-untrusted-root.pem` |

These file-based fixtures contain certificates only. Use the Rust fixture
when a handshake needs the matching private key.

## Verify

```bash
cargo test
```

In repo-local adoption smoke, `cargo xtask external-adoption-smoke --path .`
copies this project under `target/` and patches the dependencies to the current
checkout.

## Audit / receipt

For generated CLI bundles, use:

```bash
uselesskey bundle --profile tls --out target/uselesskey-tls
uselesskey verify-bundle target/uselesskey-tls
uselesskey inspect-bundle target/uselesskey-tls
uselesskey audit-bundle target/uselesskey-tls --out target/uselesskey-tls-audit
```

The installed audit output is metadata-only. It records paths, counts, profile
metadata, fixture posture, and boundaries without copying PEM private keys or
generated certificate payloads into reviewer packets.

## What this does not prove

- It proves the handshake, application-data round trip, and four rejections above.
- It does not prove production PKI, revocation, certificate transparency,
  mTLS, browser trust-store behavior, production CA custody, release readiness,
  or downstream verifier correctness.
