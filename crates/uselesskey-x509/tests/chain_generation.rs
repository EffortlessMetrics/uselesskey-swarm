//! Distinguish a requested negative certificate from a generation error.

use rstest::rstest;
use uselesskey_core::Factory;
use uselesskey_x509::{ChainNegative, ChainSpec, NotBeforeOffset, X509ChainError, X509FactoryExt};

fn spec() -> ChainSpec {
    ChainSpec::new("service.example")
}

#[rstest]
#[case::zero(0)]
#[case::undersized(1024)]
#[case::odd_width(2049)]
#[case::unsupported_prime_width(2560)]
#[case::oversized(4097)]
#[case::overflow(usize::MAX)]
fn invalid_rsa_size_never_publishes_partial_material(#[case] bits: usize) {
    let fx = Factory::deterministic_from_str("chain-failure");
    let invalid = spec().with_rsa_bits(bits);
    assert!(matches!(
        fx.try_x509_chain("service", invalid.clone()),
        Err(X509ChainError::RsaBits)
    ));
    let chain = fx.x509_chain("service", invalid);
    assert_eq!(chain.generation_error(), Some(X509ChainError::RsaBits));
    assert!(chain.root_cert_der().is_empty());
    assert!(chain.intermediate_cert_pem().is_empty());
    assert!(chain.leaf_private_key_pkcs8_der().is_empty());
    assert!(chain.chain_pem().is_empty());
    assert!(chain.full_chain_pem().is_empty());
    assert!(chain.crl_pem().is_none());
    assert!(chain.write_chain_pem().is_err());
    assert!(chain.write_full_chain_pem().is_err());
    assert!(chain.write_root_cert_pem().is_err());
    assert!(chain.write_leaf_cert_der().is_err());
    assert!(chain.write_leaf_cert_pem().is_err());
    assert!(chain.write_leaf_private_key_pem().is_err());
    assert!(matches!(
        chain.try_negative(ChainNegative::ExpiredLeaf),
        Err(X509ChainError::RsaBits)
    ));
}

#[rstest]
#[case::root(spec().with_root_validity_days(u32::MAX))]
#[case::intermediate(spec().with_intermediate_validity_days(u32::MAX))]
#[case::leaf(spec().with_leaf_validity_days(u32::MAX))]
#[case::before_epoch(spec().with_leaf_not_before(NotBeforeOffset::DaysAgo(1_000_000)))]
#[case::past(spec().with_intermediate_not_before(NotBeforeOffset::DaysAgo(u32::MAX)))]
#[case::future(spec().with_leaf_not_before(NotBeforeOffset::DaysFromNow(u32::MAX)))]
fn unencodable_dates_are_reported_before_signing(#[case] invalid: ChainSpec) {
    let fx = Factory::deterministic_from_str("invalid-interval");
    assert!(matches!(
        fx.try_x509_chain("service", invalid),
        Err(X509ChainError::Validity)
    ));
}

#[test]
fn a_negative_cannot_mask_a_failed_chain() {
    let fx = Factory::deterministic_from_str("invalid-parent");
    let parent = fx.x509_chain("service", spec().with_leaf_validity_days(u32::MAX));
    // ExpiredLeaf overwrites the invalid interval, so recomputing would
    // silently recover a failed parent and expose unrelated key material.
    let negative = parent.expired_leaf();
    assert_eq!(negative.generation_error(), Some(X509ChainError::Validity));
    assert!(negative.leaf_private_key_pkcs8_der().is_empty());
    assert!(negative.write_chain_pem().is_err());
    assert!(matches!(
        parent.try_negative(ChainNegative::ExpiredLeaf),
        Err(X509ChainError::Validity)
    ));
}

#[test]
fn issuer_without_crl_signing_usage_reports_failure() -> Result<(), X509ChainError> {
    let fx = Factory::deterministic_from_str("chain-revocation");
    let valid = fx.try_x509_chain("service", spec())?;
    let issuer = valid.try_negative(ChainNegative::IntermediateWrongKeyUsage)?;
    assert!(matches!(
        issuer.try_negative(ChainNegative::RevokedLeaf),
        Err(X509ChainError::RevocationList)
    ));
    let failed = issuer.revoked_leaf();
    assert!(failed.crl_der().is_none());
    assert!(failed.leaf_cert_der().is_empty());
    let next = failed.expired_leaf();
    assert_eq!(
        next.generation_error(),
        Some(X509ChainError::RevocationList)
    );
    assert!(next.write_leaf_private_key_pem().is_err());
    assert!(matches!(failed.write_crl_der(), Some(Err(_))));
    assert!(matches!(failed.write_crl_pem(), Some(Err(_))));
    assert!(valid.write_crl_pem().is_none());
    let revoked = valid.try_negative(ChainNegative::RevokedLeaf)?;
    assert!(revoked.crl_der().is_some_and(|der| !der.is_empty()));
    assert!(revoked.crl_pem().is_some_and(|pem| !pem.is_empty()));
    Ok(())
}

#[test]
fn accepts_3072_bit_signing_keys() -> Result<(), X509ChainError> {
    let fx = Factory::deterministic_from_str("chain-sizes");
    let chain = fx.try_x509_chain("service", spec().with_rsa_bits(3072))?;
    assert!(!chain.leaf_cert_der().is_empty());
    Ok(())
}

#[test]
fn valid_generation_shares_cache_with_existing_api() -> Result<(), X509ChainError> {
    let fx = Factory::random();
    let original = fx.x509_chain("service", spec());
    let checked = fx.try_x509_chain("service", spec())?;
    assert!(std::ptr::eq(
        original.leaf_cert_der(),
        checked.leaf_cert_der()
    ));
    assert!(!checked.leaf_cert_der().is_empty());
    assert!(
        checked
            .try_negative(ChainNegative::ExpiredLeaf)?
            .generation_error()
            .is_none()
    );
    #[cfg(target_pointer_width = "64")]
    assert!(matches!(
        fx.try_x509_chain("service", spec().with_rsa_bits((1usize << 32) + 2048)),
        Err(X509ChainError::RsaBits)
    ));
    Ok(())
}
