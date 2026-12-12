use rand_core::RngCore;
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyUsagePurpose,
    SerialNumber,
};
use time::Duration as TimeDuration;
use time::OffsetDateTime;

use super::X509ChainError;
use crate::srp::derive::{
    deterministic_base_time_from_parts, deterministic_serial_number_with_rng,
};
use crate::srp::spec::{ChainSpec, KeyUsage, NotBeforeOffset};

pub(super) struct LeafParams {
    pub(super) params: CertificateParams,
    pub(super) serial_number: SerialNumber,
}

pub(super) fn deterministic_base_time(label: &str, spec: &ChainSpec) -> OffsetDateTime {
    let rsa_bits = (spec.rsa_bits as u32).to_be_bytes();
    deterministic_base_time_from_parts(&[
        label.as_bytes(),
        spec.leaf_cn.as_bytes(),
        spec.root_cn.as_bytes(),
        &rsa_bits,
    ])
}

pub(super) fn root_ca_params(
    spec: &ChainSpec,
    base_time: OffsetDateTime,
    rng: &mut impl RngCore,
) -> Result<CertificateParams, X509ChainError> {
    let mut params = CertificateParams::default();
    params
        .distinguished_name
        .push(DnType::CommonName, spec.root_cn.clone());
    params.is_ca = IsCa::Ca(BasicConstraints::Constrained(1));
    params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    set_validity(&mut params, base_time, None, spec.root_validity_days)?;
    params.serial_number = Some(next_serial_number(rng));
    Ok(params)
}

pub(super) fn intermediate_ca_params(
    spec: &ChainSpec,
    base_time: OffsetDateTime,
    rng: &mut impl RngCore,
) -> Result<CertificateParams, X509ChainError> {
    let mut params = CertificateParams::default();
    params
        .distinguished_name
        .push(DnType::CommonName, spec.intermediate_cn.clone());
    params.is_ca = if spec.intermediate_is_ca.unwrap_or(true) {
        IsCa::Ca(BasicConstraints::Constrained(0))
    } else {
        IsCa::NoCa
    };
    params.key_usages =
        key_usage_purposes(spec.intermediate_key_usage.unwrap_or_else(KeyUsage::ca));
    set_validity(
        &mut params,
        base_time,
        spec.intermediate_not_before,
        spec.intermediate_validity_days,
    )?;
    params.serial_number = Some(next_serial_number(rng));
    Ok(params)
}

pub(super) fn leaf_params(
    spec: &ChainSpec,
    base_time: OffsetDateTime,
    rng: &mut impl RngCore,
) -> Result<LeafParams, X509ChainError> {
    let mut params = CertificateParams::default();
    params
        .distinguished_name
        .push(DnType::CommonName, spec.leaf_cn.clone());
    params.is_ca = IsCa::NoCa;
    params.key_usages = vec![
        KeyUsagePurpose::DigitalSignature,
        KeyUsagePurpose::KeyEncipherment,
    ];
    params.extended_key_usages = vec![
        ExtendedKeyUsagePurpose::ServerAuth,
        ExtendedKeyUsagePurpose::ClientAuth,
    ];
    add_sorted_dns_sans(&mut params, &spec.leaf_sans);
    set_validity(
        &mut params,
        base_time,
        spec.leaf_not_before,
        spec.leaf_validity_days,
    )?;

    let serial_number = next_serial_number(rng);
    params.serial_number = Some(serial_number.clone());

    Ok(LeafParams {
        params,
        serial_number,
    })
}

fn add_sorted_dns_sans(params: &mut CertificateParams, sans: &[String]) {
    let mut sorted_sans = sans.to_vec();
    sorted_sans.sort();
    sorted_sans.dedup();

    for san in &sorted_sans {
        // Skip entries that are not valid IA5String DNS names (e.g. non-ASCII
        // hostnames) instead of panicking, mirroring the self-signed cert path
        // in `cert/params.rs`. Callers pass arbitrary strings via
        // `ChainSpec::with_sans` and the `hostname_mismatch` negative fixture,
        // so a bad SAN must not crash the whole test process.
        if let Ok(dns_name) = san.clone().try_into() {
            params
                .subject_alt_names
                .push(rcgen::SanType::DnsName(dns_name));
        }
    }
}

fn set_validity(
    params: &mut CertificateParams,
    base: OffsetDateTime,
    offset: Option<NotBeforeOffset>,
    validity_days: u32,
) -> Result<(), X509ChainError> {
    // rcgen uses four-digit ASN.1 years. A date can fit in time's range
    // while still being impossible to encode in a certificate.
    let encodable = |date: &OffsetDateTime| (0..=9999).contains(&date.year());
    let start = match offset.unwrap_or_default() {
        NotBeforeOffset::DaysAgo(days) => base.checked_sub(TimeDuration::days(days.into())),
        NotBeforeOffset::DaysFromNow(days) => base.checked_add(TimeDuration::days(days.into())),
    }
    .filter(encodable)
    .ok_or(X509ChainError::Validity)?;
    let end = start
        .checked_add(TimeDuration::days(validity_days.into()))
        .filter(encodable)
        .ok_or(X509ChainError::Validity)?;
    params.not_before = start;
    params.not_after = end;
    Ok(())
}

fn key_usage_purposes(key_usage: KeyUsage) -> Vec<KeyUsagePurpose> {
    let mut purposes = Vec::new();
    if key_usage.key_cert_sign {
        purposes.push(KeyUsagePurpose::KeyCertSign);
    }
    if key_usage.crl_sign {
        purposes.push(KeyUsagePurpose::CrlSign);
    }
    if key_usage.digital_signature {
        purposes.push(KeyUsagePurpose::DigitalSignature);
    }
    if key_usage.key_encipherment {
        purposes.push(KeyUsagePurpose::KeyEncipherment);
    }
    purposes
}

fn next_serial_number(rng: &mut impl RngCore) -> SerialNumber {
    deterministic_serial_number_with_rng(|bytes| rng.fill_bytes(bytes))
}
