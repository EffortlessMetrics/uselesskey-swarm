#[allow(
    deprecated,
    reason = "exercise the ring backend explicitly in compatibility tests"
)]
pub(super) fn ring_provider() -> std::sync::Arc<rustls::crypto::CryptoProvider> {
    std::sync::Arc::new(rustls::crypto::ring::default_provider())
}
