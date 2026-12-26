# Jsonwebtoken Adapter Validation Example

Use this clean-project example when downstream tests already use
`jsonwebtoken` and need deterministic signing and verification keys without
committing PEM files or shared secrets.

```toml
[dev-dependencies]
jsonwebtoken = { version = "10", features = ["use_pem", "rust_crypto"] }
serde = { version = "1", features = ["derive"] }
uselesskey-core = { version = "0.9.1", default-features = false }
uselesskey-hmac = "0.9.1"
uselesskey-jsonwebtoken = { version = "0.9.1", features = ["rsa", "hmac"] }
uselesskey-rsa = "0.9.1"
```

The tests round-trip RS256 and HS256 through `JwtKeyExt`, reject a different
RSA key or HMAC secret, and reject HS256 under an RS256 policy.

## Signed claim checks

Each `claim_policy` test verifies a valid RS256 control, changes one claim,
and signs again with the same fixture key. Both tokens go through
`jsonwebtoken` v10 `decode` with the same policy. Signature verification
precedes claim validation. Only the expected claim error passes the test.

| Changed claim | Expected `ErrorKind` |
| --- | --- |
| Wrong issuer (`iss`) | `InvalidIssuer` |
| Wrong audience (`aud`) | `InvalidAudience` |
| Expired (`exp`) | `ExpiredSignature` |
| Future start (`nbf`) | `ImmatureSignature` |

The native checks use the system clock with zero leeway. The control window
runs from 2000 to 2100 UTC, and the two time negatives use one-second windows
at opposite ends of that interval. v10 has no clock parameter. Separately,
the example checks `nbf <= now < exp` one second before and exactly at each
boundary using only the control that already passed `decode`.

Run the copied project with `cargo test`, or run the repository's local
source checks from the repository root.

```bash
cargo xtask external-adoption-smoke --path . --library-examples
```

## Boundary

The tests generate disposable signed fixtures in memory. They cover one
consumer's claim rules with the `rust_crypto` provider. Key selection by
`kid`, lightweight token shapes, production authorization, provider
compatibility and release readiness are outside this example.
