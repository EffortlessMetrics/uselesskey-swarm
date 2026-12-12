# uselesskey-rustcrypto

RustCrypto adapter traits for `uselesskey` fixtures.

Converts fixture key material into native RustCrypto types (`rsa`, `p256`/`p384`, `ed25519-dalek`, `hmac`).

## Features

| Feature | Description |
|---------|-------------|
| `rsa` | `rsa::PrivateKey` / `rsa::PublicKey` adapters |
| `ecdsa` | P-256 and P-384 signing/verifying key adapters |
| `ed25519` | `ed25519_dalek::SigningKey` / `VerifyingKey` adapters |
| `hmac` | `hmac::Hmac<Sha256/Sha384/Sha512>` adapters |
| `all` | All adapters |

## Example

For a path dependency on this checkout, use
`rsa = { version = "0.10", features = ["pkcs1v15"] }`. Other native types
come from `p256` and `p384` 0.14, `ed25519-dalek` 3, and `hmac` 0.13.

The **published 0.9.1** crates below require a pre-release of `rsa` that
still provides the `sha2` feature. The signing example works with either
set of matching dependencies.

```toml
[dev-dependencies]
uselesskey-core = "0.9.1"
uselesskey-rsa = "0.9.1"
rsa = { version = "=0.10.0-rc.19", features = ["sha2"] }
uselesskey-rustcrypto = { version = "0.9.1", features = ["rsa"] }
```

```rust
use rsa::pkcs1v15::{SigningKey, VerifyingKey};
use rsa::signature::{Signer, Verifier};
use rsa::sha2::Sha256;
use uselesskey_core::Factory;
use uselesskey_rsa::{RsaFactoryExt, RsaSpec};
use uselesskey_rustcrypto::RustCryptoRsaExt;

let fx = Factory::random();
let keypair = fx.rsa("signer", RsaSpec::rs256());

let signing_key = SigningKey::<Sha256>::new_unprefixed(keypair.rsa_private_key());
let verifying_key = VerifyingKey::<Sha256>::new_unprefixed(keypair.rsa_public_key());

let signature = signing_key.sign(b"hello");
verifying_key.verify(b"hello", &signature).unwrap();
```

## License

Licensed under either of [Apache License, Version 2.0](https://www.apache.org/licenses/LICENSE-2.0)
or [MIT license](https://opensource.org/licenses/MIT) at your option.

See the [`uselesskey` crate](https://crates.io/crates/uselesskey) for full
documentation.

