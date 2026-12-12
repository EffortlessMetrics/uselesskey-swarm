# HMAC Signature Validation Example

Use this example when downstream tests need deterministic shared-secret
material for code paths that branch on HS256, HS384, or HS512 and reject
tampered messages, wrong secrets, or wrong algorithms.

```toml
[dev-dependencies]
hmac = "0.13"
sha2 = "0.11.0"
uselesskey-core = { version = "0.9.1", default-features = false }
uselesskey-hmac = "0.9.1"
```

The test crate covers:

- HS256, HS384, and HS512 secret sizes and algorithm labels;
- deterministic shared-secret generation for verifier-shaped tests;
- positive signature-policy acceptance;
- tampered-message, wrong-secret, and wrong-algorithm rejection;
- debug output that omits generated secret bytes.

Run it from this repo with:

```bash
cargo xtask external-adoption-smoke --path . --library-examples
```

## Boundary

This example uses RustCrypto's `hmac` crate to sign and verify the exact
message bytes. The wrong-algorithm check reuses the same secret so it
isolates the algorithm change. The fixture secrets are reproducible and
intended only for tests.
