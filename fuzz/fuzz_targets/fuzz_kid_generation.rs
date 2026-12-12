#![no_main]

use arbitrary::Arbitrary;
use libfuzzer_sys::fuzz_target;

use uselesskey_jwk::srp::kid::{
    DEFAULT_KID_PREFIX_BYTES, kid_from_bytes, kid_from_bytes_with_prefix,
};

#[derive(Arbitrary, Debug)]
struct KidInput {
    key_bytes: Vec<u8>,
    prefix_bytes: u8,
}

fuzz_target!(|input: KidInput| {
    // Cap input size to avoid excessive allocations.
    if input.key_bytes.len() > 8192 {
        return;
    }

    // kid_from_bytes must not panic and must be deterministic.
    let kid1 = kid_from_bytes(&input.key_bytes);
    let kid2 = kid_from_bytes(&input.key_bytes);
    assert_eq!(kid1, kid2, "kid_from_bytes must be deterministic");
    assert!(!kid1.is_empty());

    // kid must be URL-safe (base64url characters only).
    assert!(
        kid1.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'),
        "kid must be URL-safe: {kid1}"
    );

    // Default prefix produces a kid that decodes to DEFAULT_KID_PREFIX_BYTES.
    assert_decoded_len(&kid1, DEFAULT_KID_PREFIX_BYTES);

    // kid_from_bytes_with_prefix with valid prefix_bytes (1..=32).
    let prefix = clamp_prefix(input.prefix_bytes);
    let kid_custom = kid_from_bytes_with_prefix(&input.key_bytes, prefix);
    let kid_custom2 = kid_from_bytes_with_prefix(&input.key_bytes, prefix);
    assert_eq!(kid_custom, kid_custom2, "custom kid must be deterministic");

    assert_decoded_len(&kid_custom, prefix);

    // Changing the prefix length must change the result's length.
    let prefix_alt = clamp_prefix(input.prefix_bytes.wrapping_add(1));
    let kid_alt = kid_from_bytes_with_prefix(&input.key_bytes, prefix_alt);
    assert_decoded_len(&kid_alt, prefix_alt);
    assert_ne!(kid_custom.len(), kid_alt.len());
});

fn clamp_prefix(raw: u8) -> usize {
    (raw as usize % 32) + 1 // 1..=32
}

fn assert_decoded_len(kid: &str, expected: usize) {
    use base64::Engine as _;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    assert_eq!(
        URL_SAFE_NO_PAD.decode(kid).map(|bytes| bytes.len()),
        Ok(expected)
    );
}
