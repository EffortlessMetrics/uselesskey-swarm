# Upgrade the native crypto adapters

This guide covers the **unreleased source checkout**. Use one source for all
`uselesskey-*` crates in a test. A native Rust key belongs to the exact crate
and version that defined it. Mixing versions can produce a type mismatch even
when both types print with the same name.

## Match the adapter and the consumer

| Consumer | Dependency for this checkout | What changes in a test |
| --- | --- | --- |
| JWT | `jsonwebtoken = { version = "12", features = ["use_pem", "rust_crypto"] }` | `JwtKeyExt` still returns keys directly. Use `TryJwtKeyExt` to propagate errors. Direct `EncodingKey::from_secret` and `DecodingKey::from_secret` now return a result. |
| Ed25519 | `ed25519-dalek = { version = "3", features = ["pkcs8", "pem"] }` | Import the version 3 signing and verifying keys. Use `signature` 3 if you import the traits separately. |
| ECDSA | `p256` and `p384` 0.14 with `ecdsa`, `pkcs8`, and optionally `pem` | Replace `ToEncodedPoint` and `to_encoded_point(false)` with `ToSec1Point` and `to_sec1_point(false)`. |
| RSA | `rsa = { version = "0.10", features = ["pkcs1v15"] }` | Use `rsa::PrivateKey` and `rsa::PublicKey`. The `sha2` feature is gone. Use `n().bit_width()` to inspect a modulus. |
| OpenSSH | `ssh-key` 0.7 with `std`, `ed25519`, and `rsa` | A native certificate returned by `SshCertFixture::certificate()` is a 0.7 certificate. Existing text consumers can keep parsing the OpenSSH output. |
| OpenPGP | Enable `native` on `uselesskey-pgp` | Import `PgpNativeExt`, `SignedSecretKey`, and `SignedPublicKey` from `uselesskey_pgp::native` to use the pinned rPGP types. |

For JWT, choose one provider. Replace `rust_crypto` with `aws_lc_rs` if your
test application uses AWS-LC. The adapter leaves provider choice to the
application. The [published 0.9.1 example](../../examples/external/jsonwebtoken-adapter-validation/)
still pairs that adapter with `jsonwebtoken` 10.

For example, a test using the checkout's HMAC and JWT adapters can return
construction errors to the test harness.

```rust
use uselesskey_core::Factory;
use uselesskey_hmac::{HmacFactoryExt, HmacSpec};
use uselesskey_jsonwebtoken::TryJwtKeyExt;

#[test]
fn jwt_keys() -> jsonwebtoken::errors::Result<()> {
    let fx = Factory::deterministic_from_str("jwt test");
    let secret = fx.hmac("issuer", HmacSpec::hs256());
    let _signer = secret.try_encoding_key()?;
    let _verifier = secret.try_decoding_key()?;
    Ok(())
}
```

If you only consume PEM, DER, OpenSSH text, or transferable OpenPGP packets,
you can parse those bytes with your own library. No native key crosses the
crate boundary in that case.

## Deterministic output

The V1 identity and seed derivation are unchanged. RSA 0.10 searches for
primes differently, so the default fixture generators still use RSA 0.9.10
for the V1 prime search. Keep `legacy-rsa09` enabled on `uselesskey-rsa` if
your tests depend on V1 bytes. The SSH generator retains the RSA-only
`ssh-key` 0.6.7 encoder for its check integers. Ed25519 keys and SSH
certificates use the new provider.
The existing RSA timing advisory exception is limited in intent to disposable
test material. Never use these fixtures as production secrets.

The RSA adapter for OpenPGP passes the key components to rPGP as OpenPGP
multiprecision integers. This keeps the V1 prime search independent of the
RSA type that rPGP accepts. The checkout at `219fad7` already used derived
OpenPGP timestamps. Its Ed25519, RSA-2048 and RSA-3072 packets, armor,
fingerprints and mismatched public keys are preserved.

The published `uselesskey-pgp` 0.10.0 used the
wall clock. A fingerprint recorded from that release can differ even when
the seed and label match. Regenerate the expected fingerprint from the
fixture if you previously captured a wall-clock value.

The changed webhook tampering helper now keeps the original signature over
the original bytes. A verifier given the modified body should reject it.
Valid webhook fixtures and CLI bundle output are unchanged.

## OpenPGP release constraint

Both lockfiles resolve `crypto-bigint` 0.7.12 and `curve25519-dalek` 5.1.0,
addressing [RUSTSEC-2026-0387](https://rustsec.org/advisories/RUSTSEC-2026-0387.html)
and [RUSTSEC-2026-0620](https://rustsec.org/advisories/RUSTSEC-2026-0620.html).
The crates.io release of `pgp` 0.22.1 still pulls both older dependency lines.
The workspace therefore pins [rPGP commit 4113869](https://github.com/rpgp/rpgp/commit/4113869140cae807474ce8c1be5a0618c35aeaee).
The first build needs access to GitHub or a populated Cargo cache.

## Check the lockfiles

The workspace lockfile also updates `rand` 0.9 to 0.9.5 and `rustix` to
1.1.6 for [RUSTSEC-2026-0097](https://rustsec.org/advisories/RUSTSEC-2026-0097.html)
and [RUSTSEC-2026-0486](https://rustsec.org/advisories/RUSTSEC-2026-0486.html).
Updating Hyper removes its dependency on the unmaintained `pin-utils`.

The private BDD runner pins [Cucumber commit f70b802](https://github.com/cucumber-rs/cucumber/commit/f70b802e61c3fc4eb438f618da6fd22a0a19411e)
to remove `humantime` ([RUSTSEC-2026-0542](https://rustsec.org/advisories/RUSTSEC-2026-0542.html)).
The published crates do not depend on Cucumber. Switch the runner back to
a registry release once it includes the duration parser change. Run
`cargo xtask bdd` and check both lockfiles after the switch.

For an independent check of all locked packages, including optional ones,
run `cargo audit --file Cargo.lock` and `cargo audit --file fuzz/Cargo.lock`.
These commands do not apply the repository's `deny.toml` policy. Both report
[RUSTSEC-2023-0071](https://rustsec.org/advisories/RUSTSEC-2023-0071.html)
for the RSA 0.9.10 compatibility dependency described above.

## Check packaged crates

Run `cargo xtask publish-preflight` to package the workspace together.
Cargo stages the sibling crates locally, so their updated features resolve
against each other. This command uses `--no-verify` and does not build the
resulting archives or publish anything. To also build each archive, run
`cargo xtask publish-check`. Both commands accept `--allow-dirty` to check
uncommitted changes locally. Neither command uploads packages.

**Before publishing**, replace the rPGP Git pin with a registry release containing
the RustCrypto migration. Cargo strips the Git source from packaged manifests,
so a successful package build can still use the old dependencies. Recheck the
packaged dependency tree and downstream consumers as well as the source build.

## Verify the migration

```bash
cargo deny check advisories
cargo test --locked -p uselesskey-integration-tests --features determinism-regression --test determinism_regression
cargo xtask external-adoption-smoke --path . --library-examples
```

The regression snapshots store only metadata and digests. The external smoke
command copies the examples, points the fixture dependencies at the selected
checkout, and matches the JWT provider version to that checkout. To test the
registry examples alone, copy an example directory elsewhere and run
`cargo test` without a path override.
