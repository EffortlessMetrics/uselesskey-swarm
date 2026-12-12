#![allow(unused)]

use std::sync::OnceLock;

use uselesskey_core::{Factory, Seed};

static FX: OnceLock<Factory> = OnceLock::new();

pub(crate) fn fx() -> Factory {
    FX.get_or_init(|| {
        let seed = Seed::from_env_value("uselesskey-rustls-test-seed-v1")
            .expect("test seed should always parse");
        Factory::deterministic(seed)
    })
    .clone()
}

// Rustls deprecates ring for its lack of post-quantum support. These tests
// specifically cover the ring backend that the adapter still supports.
#[allow(
    deprecated,
    reason = "exercise the ring backend explicitly in compatibility tests"
)]
fn ring_crypto() -> rustls::crypto::CryptoProvider {
    rustls::crypto::ring::default_provider()
}

pub(crate) fn install_provider() {
    static INIT: std::sync::Once = std::sync::Once::new();
    INIT.call_once(|| {
        let _ = ring_crypto().install_default();
    });
}

pub(crate) fn ring_provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    std::sync::Arc::new(ring_crypto())
}
