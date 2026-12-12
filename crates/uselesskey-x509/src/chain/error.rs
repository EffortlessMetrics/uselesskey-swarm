use std::fmt;

/// Failure to produce an X.509 chain. No key, label, or certificate data is included.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[non_exhaustive]
pub enum X509ChainError {
    /// RSA key size is outside the signing backend's supported range.
    RsaBits,
    /// A certificate date is outside the encodable year range.
    Validity,
    /// The signing backend rejected a generated private key.
    KeyRejected,
    /// The root certificate could not be self-signed.
    RootCertificate,
    /// The root could not sign the intermediate certificate.
    IntermediateCertificate,
    /// The intermediate could not sign the leaf certificate.
    LeafCertificate,
    /// The intermediate could not issue the requested revocation list.
    RevocationList,
}

impl fmt::Display for X509ChainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::RsaBits => "X.509 chain requires an RSA key size from 2048 through 4096 bits",
            Self::Validity => "X.509 chain validity exceeds the encodable date range",
            Self::KeyRejected => "X.509 chain signing key rejected",
            Self::RootCertificate => "X.509 root certificate generation failed",
            Self::IntermediateCertificate => "X.509 intermediate certificate generation failed",
            Self::LeafCertificate => "X.509 leaf certificate generation failed",
            Self::RevocationList => "X.509 revocation list generation failed",
        })
    }
}

impl std::error::Error for X509ChainError {}
