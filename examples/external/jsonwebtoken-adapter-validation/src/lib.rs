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

#[cfg(test)]
mod claim_policy {
    use super::*;
    use jsonwebtoken::{TokenData, errors::ErrorKind};

    const ISSUER: &str = "fixture-issuer";
    const AUDIENCE: &str = "fixture-service";
    // A broad control window keeps v10's wall-clock checks away from both edges.
    const START: u64 = 946_684_800; // 2000-01-01 UTC
    const END: u64 = 4_102_444_800; // 2100-01-01 UTC

    #[derive(Clone, PartialEq, Serialize, Deserialize)]
    struct PolicyClaims {
        iss: String,
        aud: String,
        nbf: u64,
        exp: u64,
    }

    fn check_rejection(
        change: fn(&mut PolicyClaims),
        expected: ErrorKind,
    ) -> TestResult<TokenData<PolicyClaims>> {
        let fx = Factory::deterministic_from_str("external-jsonwebtoken-rs256");
        let issuer = fx.rsa("issuer", RsaSpec::rs256());
        let signing_key = issuer.encoding_key();
        let verifying_key = issuer.decoding_key();
        let sign = |claims: &PolicyClaims| {
            encode(&Header::new(Algorithm::RS256), claims, &signing_key)
                .map_err(|_| "failed to sign RS256 claims")
        };
        let mut policy = Validation::new(Algorithm::RS256);
        policy.set_required_spec_claims(&["iss", "aud", "nbf", "exp"]);
        policy.set_issuer(&[ISSUER]);
        policy.set_audience(&[AUDIENCE]);
        policy.validate_nbf = true;
        policy.leeway = 0;

        let mut claims = PolicyClaims {
            iss: ISSUER.into(),
            aud: AUDIENCE.into(),
            nbf: START,
            exp: END,
        };
        let control = decode::<PolicyClaims>(&sign(&claims)?, &verifying_key, &policy)
            .map_err(|_| "rejected valid RS256 claims")?;
        check(control.claims == claims, "RS256 control claims changed")?;

        // Sign again after changing one claim. v10 checks the signature before
        // claim validation, so a bad signature cannot satisfy this comparison.
        change(&mut claims);
        match decode::<PolicyClaims>(&sign(&claims)?, &verifying_key, &policy) {
            Err(error) if error.kind() == &expected => Ok(control),
            Err(_) => Err("unexpected RS256 rejection reason"),
            Ok(_) => Err("accepted invalid RS256 claims"),
        }
    }

    #[test]
    fn rs256_rejects_wrong_issuer() -> TestResult {
        check_rejection(|c| c.iss = "other-issuer".into(), ErrorKind::InvalidIssuer)?;
        Ok(())
    }

    #[test]
    fn rs256_rejects_wrong_audience() -> TestResult {
        check_rejection(
            |c| c.aud = "other-service".into(),
            ErrorKind::InvalidAudience,
        )?;
        Ok(())
    }

    // v10 cannot take an injected clock. Only the example checks exact
    // boundaries, using the control that already passed the full decode.
    fn check_window_at(verified: &TokenData<PolicyClaims>, now: u64) -> TestResult {
        check(now >= verified.claims.nbf, "not yet valid")?;
        check(now < verified.claims.exp, "expired")
    }

    #[test]
    fn rs256_rejects_expired() -> TestResult {
        let control = check_rejection(|c| c.exp = START + 1, ErrorKind::ExpiredSignature)?;
        check_window_at(&control, END - 1)?;
        check(
            check_window_at(&control, END) == Err("expired"),
            "expected local rejection at exp",
        )
    }

    #[test]
    fn rs256_rejects_not_yet_valid() -> TestResult {
        let control = check_rejection(|c| c.nbf = END - 1, ErrorKind::ImmatureSignature)?;
        check_window_at(&control, START)?;
        check(
            check_window_at(&control, START - 1) == Err("not yet valid"),
            "expected local rejection before nbf",
        )
    }
}
