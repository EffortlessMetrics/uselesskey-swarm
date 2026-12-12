# Roadmap

The development repository is `EffortlessMetrics/uselesskey-swarm`. The
[source repository](https://github.com/EffortlessMetrics/uselesskey)
owns releases, tags, signing, publication and source synchronization.

## Published baseline

The latest release is [v0.10.0](https://github.com/EffortlessMetrics/uselesskey/releases/tag/v0.10.0).
The [source audit](https://github.com/EffortlessMetrics/uselesskey/blob/4c307ab159743472679087898a80a900d70c2109/docs/release/post-release-audit-v0.10.0.md)
records its crate inventory, docs.rs status and installed CLI and facade
checks. Some swarm manifests and copyable examples still target `0.9.1`.
[Issue #667](https://github.com/EffortlessMetrics/uselesskey-swarm/issues/667)
tracks the package and example versions. A path dependency selects the
checkout and can include changes that neither published version contains.

## Now

The [consumer testing program](https://github.com/EffortlessMetrics/uselesskey-swarm/issues/655)
starts with small projects that exercise real validators. Recent development changes include the following.

- [#672](https://github.com/EffortlessMetrics/uselesskey-swarm/pull/672) preserves
  the original signature when a webhook body changes. Versions 0.9.1 and
  0.10.0 re-sign the changed bytes. See the [compatibility example](../how-to/test-webhook-signature-validation.md).
- [#694](https://github.com/EffortlessMetrics/uselesskey-swarm/pull/694) removes
  private workspace dependencies from eight [standalone projects](../../examples/external/README.md).
- [#697](https://github.com/EffortlessMetrics/uselesskey-swarm/pull/697) adds
  checked X.509 chain generation and propagates errors from TLS bundles.

## Next

- Verify webhook signatures over delivered bytes, complete the rustls
  handshake examples and test signed JWT claim rejections.
- Record the packages each copied project resolved and the cases it ran.
  Separate source, packaged and installed-version results.
- Compare fixture bytes and serialized outputs before accepting changes to
  dependencies, derivation or bundle recipes. Preserve existing bundles
  when generation fails or a destination contains different files.
- Select a bounded set of verified changes for the next source handoff.

For development checks, see [routed PR validation](../ci/routed-rust-workflow.md).
Use the [Rails index](../../.rails/index.toml) for current work selection.

## Completed Swarm Lanes

- Prepared the v0.10.0 readiness packet, package dry runs and installed CLI
  and facade checks. The source repository published the release on June 20, 2026.
- Added PR body generation, repository contract reporting and closeout generation.
- Connected OIDC/JWKS, JWT and token negatives, webhook and TLS fixtures to
  downstream CI recipes and metadata-only audit packets.
- Archived [v0.7.0 follow-up work](roadmap-followups-0251.md).

## Shipped

### v0.10.0 (2026-06-20)

The [release tag](https://github.com/EffortlessMetrics/uselesskey/tree/5ea65e1cc6309042731cf4ec91cb39f00a91253a)
identifies the source used to publish the fixture crates, facade, adapters
and CLI. The release added external consumer examples, installed bundle
audits and CI receipts. Its verification covered registry installation,
CLI profiles and the published facade.

### v0.6.0 (2026-04-08)

*Lane-choice, materialization, and release economics*

- Added `uselesskey-entropy` for deterministic high-entropy byte fixtures and scanner-safe placeholder data.
- Added `uselesskey-cli materialize` / `verify` manifest workflows, including build-time `OUT_DIR` examples for shape-only fixtures and explicit RSA PKCS#8 materialization.
- Added `cargo xtask economics` and `cargo xtask audit-surface` so lane cost and advisory-island receipts are generated as repo artifacts.
- Reframed public docs around lane choice first: entropy, token, runtime semantic fixtures, and build-time materialized fixtures.

### v0.5.1 (2026-03-27)

*X.509 negative-fixture expansion and dependency-lane stabilization*

- Added the first X.509 chain-negative wave for not-yet-valid fixtures and
  intermediate path-validation failures, while preserving default deterministic
  certificate outputs.
- Landed the queued maintenance dependency refreshes, including `toml`,
  `insta`, and `sha2`, plus the supporting RustCrypto/HMAC compatibility fixes
  needed to keep adapters, fuzz targets, and CI aligned.
- Prepared the `0.5.1` release manifests, changelog, and release-facing
  dependency snippets.

### v0.5.0 (2026-03-25)

*Adapter-wave release and docs/infrastructure alignment*

- Added a reusable adapter-scaffold template and established adapter acceptance
  requirements.
- Added `uselesskey-jose-openid` and `uselesskey-pgp-native` adapter
  microcrates with runtime examples and smoke/integration coverage.
- Added docs metadata source, `docs-sync`, and examples-smoke coverage to PR
  checks, and aligned release-facing docs to avoid drift.

### v0.4.0 (2026-03)

*RNG boundary cleanup and API hardening*

- [x] Hide rand ABI behind seed boundaries
- [x] Public API no longer leaks rand types
- [x] `Seed` is now the stable boundary between user code and RNG
  implementation
- [x] Support crates and fuzz targets consume the seed-oriented helper APIs

### v0.3.0 (2026-03)

*Facade ergonomics and lightweight token path*

- [x] Empty facade defaults (no default features)
- [x] Token-only lightweight path
- [x] `Seed::from_text` for ergonomic seed creation
- [x] `Factory::deterministic_from_str` convenience method
- [x] Dogfooding smoke coverage via test fixtures
- [x] Updated documentation and README examples

### v0.2.x

*Core functionality - Key types, adapters, and X.509*

- [x] **ECDSA fixtures** (`uselesskey-ecdsa`)
  - P-256 (ES256), P-384 (ES384) via `p256`/`p384` crates
  - PKCS#8/SEC1 private key, SPKI public key
  - `EcdsaFactoryExt` trait
- [x] **Ed25519 fixtures** (`uselesskey-ed25519`)
  - Via `ed25519-dalek`
  - PKCS#8 private key, SPKI public key
  - `Ed25519FactoryExt` trait
- [x] **JWK output methods** on all key types
  - `private_key_jwk()`, `public_key_jwk()`
  - Deterministic `kid` derived from key material (stable in deterministic mode)
  - Symmetric keys (HS256/HS384/HS512) for completeness
- [x] **JWKS builder**
  - Combine multiple public keys into a JWKS
  - Stable key ordering in deterministic mode
- [x] **HMAC fixtures** (`uselesskey-hmac`)
  - HS256/HS384/HS512 secrets
  - JWK/JWKS (`kty=oct`)
- [x] **X.509 leaf certificates** (`uselesskey-x509`)
  - Self-signed certs via `rcgen`
  - Configurable: CN, SANs, validity period, key usage
  - `X509FactoryExt` trait
- [x] **X.509 cert chain fixtures** (`uselesskey-x509`)
  - Root CA -> Intermediate -> Leaf
  - Deterministic serial numbers and validity periods
  - Chain PEM (leaf + intermediate, no root) for standard TLS server usage
  - Individual cert access (root, intermediate, leaf)
- [x] **X.509 negative fixtures** (`uselesskey-x509`)
  - Expired leaf/intermediate certificates
  - Hostname mismatch (wrong SAN)
  - Unknown CA (untrusted root)
  - Revoked leaf with CRL signed by intermediate CA
  - Self-signed leaf, reversed chain, wrong issuer
- [x] **Token fixtures** (`uselesskey-token`)
  - API key, bearer token, and OAuth access token (JWT-shape) fixtures
  - `TokenFactoryExt` trait on `Factory`: `fx.token("issuer", TokenSpec::api_key())`
- [x] **OpenPGP fixtures** (`uselesskey-pgp`)
  - RSA 2048/3072 and Ed25519 transferable keys
  - Armored and binary keyblock outputs
  - `PgpFactoryExt` trait on `Factory`: `fx.pgp("issuer", PgpSpec::ed25519())`
- [x] **Deterministic corruption variants** (`uselesskey-core`)
  - `corrupt_pem_deterministic(pem, variant)` and `corrupt_der_deterministic(der, variant)`
  - Enables stable `corrupt:*` fixture patterns tied to artifact identity
- [x] **`no_std` support in `uselesskey-core`**
  - `std` is now an opt-out default feature
  - Deterministic derivation, artifact identity, and negative helpers compile without `std`
- [x] **Adapter crates**
  - `uselesskey-jsonwebtoken`: Returns `jsonwebtoken::EncodingKey` / `DecodingKey` directly
  - `uselesskey-rustls`: Returns `rustls::pki_types::PrivateKeyDer`, `CertificateDer`
  - `uselesskey-tonic`: Returns `tonic::transport::Identity` / `Certificate` from X.509 fixtures
  - `uselesskey-ring`: Native `ring` 0.17 signing key types
  - `uselesskey-aws-lc-rs`: Native `aws-lc-rs` key types with `native` feature for wasm-safe builds
  - `uselesskey-rustcrypto`: RustCrypto native types (`rsa::RsaPrivateKey`, `p256::ecdsa::SigningKey`, etc.)
- [x] **BDD test suite** (38 feature files, 523 declared scenarios and
  scenario outlines; declaration count, not a semantic coverage claim)
  - RSA, ECDSA, Ed25519, HMAC, X.509, JWK, JWKS, chains, cross-key, JWT, TLS, PGP, tokens, negative fixtures, edge cases
- [x] **Examples** (22 runnable examples)
  - JWT signing, TLS server chains, negative fixtures, tempfiles, JWKS builder, PGP keys, tokens, adapter integration, gRPC TLS

### v0.1.x

*Foundation - Core factory and RSA*

- [x] Core factory with random and deterministic modes
- [x] Order-independent derivation (BLAKE3 keyed hash)
- [x] DashMap-based concurrent caching
- [x] RSA fixtures via `RsaFactoryExt` trait
- [x] Output formats: PKCS#8 PEM/DER, SPKI PEM/DER
- [x] Tempfile outputs with restrictive permissions
- [x] Negative fixtures: corrupt PEM, truncated DER, mismatched keypairs

## Non-goals

These are explicitly out of scope:

- Production key management
- Hardware-backed keys (HSM, TPM)
- Rotation servers or key lifecycle management
- Perfect scanner evasion (if a scanner flags runtime output, that's a downstream issue)
- Signing/verification APIs (artifacts only)

## Versioning Policy

- **Derivation stability**: Changing the derivation algorithm requires bumping the derivation version field. Existing tests should not break.
- **Semver**: Breaking API changes bump the minor version until 1.0, then major version.
- **Feature flags**: New key types are opt-in via Cargo features to keep compile times reasonable.

[roadmap-followups]: roadmap-followups-0251.md
