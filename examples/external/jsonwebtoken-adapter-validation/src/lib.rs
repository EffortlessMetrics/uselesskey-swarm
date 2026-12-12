#[cfg(test)]
use jsonwebtoken::{Algorithm, Header, Validation, decode, encode};
#[cfg(test)]
use serde::{Deserialize, Serialize};
#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_hmac::{HmacFactoryExt, HmacSpec};
#[cfg(test)]
use uselesskey_jsonwebtoken::JwtKeyExt;
#[cfg(test)]
use uselesskey_rsa::{RsaFactoryExt, RsaSpec};

#[cfg(test)]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Claims {
    sub: String,
    exp: usize,
}

#[cfg(test)]
type TestResult<T = ()> = Result<T, &'static str>;

#[cfg(test)]
fn check(condition: bool, message: &'static str) -> TestResult {
    condition.then_some(()).ok_or(message)
}

#[test]
fn rs256_fixture_round_trips_and_wrong_key_rejects() -> TestResult {
    let fx = Factory::deterministic_from_str("external-jsonwebtoken-rs256");
    let issuer = fx.rsa("issuer", RsaSpec::rs256());
    let other_issuer = fx.rsa("other-issuer", RsaSpec::rs256());
    let claims = Claims {
        sub: "user-123".to_string(),
        exp: 2_000_000_000,
    };

    let token = encode(
        &Header::new(Algorithm::RS256),
        &claims,
        &issuer.encoding_key(),
    )
    .map_err(|_| "failed to encode RS256 token")?;
    let decoded = decode::<Claims>(
        &token,
        &issuer.decoding_key(),
        &Validation::new(Algorithm::RS256),
    )
    .map_err(|_| "failed to decode RS256 token")?;

    check(decoded.claims == claims, "RS256 claims changed")?;
    check(
        decode::<Claims>(
            &token,
            &other_issuer.decoding_key(),
            &Validation::new(Algorithm::RS256),
        )
        .is_err(),
        "accepted a different RSA issuer",
    )?;

    Ok(())
}

#[test]
fn hs256_fixture_round_trips_and_wrong_secret_rejects() -> TestResult {
    let fx = Factory::deterministic_from_str("external-jsonwebtoken-hs256");
    let secret = fx.hmac("session-secret", HmacSpec::hs256());
    let other_secret = fx.hmac("other-session-secret", HmacSpec::hs256());
    let claims = Claims {
        sub: "user-456".to_string(),
        exp: 2_000_000_000,
    };

    let token = encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &secret.encoding_key(),
    )
    .map_err(|_| "failed to encode HS256 token")?;
    let decoded = decode::<Claims>(
        &token,
        &secret.decoding_key(),
        &Validation::new(Algorithm::HS256),
    )
    .map_err(|_| "failed to decode HS256 token")?;

    check(decoded.claims == claims, "HS256 claims changed")?;
    check(
        decode::<Claims>(
            &token,
            &other_secret.decoding_key(),
            &Validation::new(Algorithm::HS256),
        )
        .is_err(),
        "accepted a different HMAC secret",
    )?;

    Ok(())
}

#[test]
fn verifier_policy_rejects_unexpected_algorithm_family() -> TestResult {
    let fx = Factory::deterministic_from_str("external-jsonwebtoken-alg-policy");
    let rsa = fx.rsa("issuer", RsaSpec::rs256());
    let secret = fx.hmac("session-secret", HmacSpec::hs256());
    let claims = Claims {
        sub: "user-789".to_string(),
        exp: 2_000_000_000,
    };

    let hs256_token = encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &secret.encoding_key(),
    )
    .map_err(|_| "failed to encode HS256 token")?;

    check(
        decode::<Claims>(
            &hs256_token,
            &rsa.decoding_key(),
            &Validation::new(Algorithm::RS256),
        )
        .is_err(),
        "accepted HS256 as RS256",
    )?;

    Ok(())
}
