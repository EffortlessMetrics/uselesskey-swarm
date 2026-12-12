#[cfg(test)]
use reqwest::StatusCode;
#[cfg(test)]
use reqwest::header::{CACHE_CONTROL, ETAG, IF_NONE_MATCH};
#[cfg(test)]
use serde_json::Value;
#[cfg(test)]
use uselesskey_core::Factory;
#[cfg(test)]
use uselesskey_rsa::RsaSpec;
#[cfg(test)]
use uselesskey_test_server::{
    CachePolicySpec, IssuerUrlMode, JwksPhase, JwksRotation, JwksSpec, OidcServerSpec,
    OidcTestServer,
};

#[cfg(test)]
type TestResult<T = ()> = Result<T, &'static str>;

#[cfg(test)]
fn check(condition: bool, message: &'static str) -> TestResult {
    condition.then_some(()).ok_or(message)
}

#[cfg(test)]
#[tokio::test]
async fn oidc_test_server_serves_discovery_and_jwks() -> TestResult {
    let server = OidcTestServer::start(
        Factory::deterministic_from_str("external-oidc-test-server"),
        OidcServerSpec::localhost_static(JwksSpec::single_rsa("issuer", RsaSpec::rs256())),
    )
    .await
    .map_err(|_| "server failed to start")?;

    let client = http_client()?;
    let discovery = get_json(&client, server.discovery_url()).await?;
    let base_url = server.base_url();
    let jwks_url = server.jwks_url();
    check(
        discovery.get("issuer").and_then(Value::as_str) == Some(base_url),
        "unexpected discovery issuer",
    )?;
    check(
        discovery.get("jwks_uri").and_then(Value::as_str) == Some(jwks_url.as_str()),
        "unexpected discovery jwks_uri",
    )?;

    let jwks = get_json(&client, jwks_url).await?;
    let first_key = single_key(&jwks)?;
    check(
        first_key.get("kty").and_then(Value::as_str) == Some("RSA"),
        "unexpected JWKS kty",
    )?;
    check(
        first_key.get("alg").and_then(Value::as_str) == Some("RS256"),
        "unexpected JWKS alg",
    )?;

    server.shutdown().await;
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn oidc_test_server_switches_deterministic_jwks_phases() -> TestResult {
    let server = OidcTestServer::start(
        Factory::deterministic_from_str("external-oidc-rotation"),
        rotated_spec(),
    )
    .await
    .map_err(|_| "server failed to start")?;

    let client = http_client()?;
    let primary = jwks_kid(&client, server.jwks_url()).await?;
    check(
        server.active_phase_name() == "primary",
        "unexpected initial active phase",
    )?;

    server
        .with_phase("rotated")
        .map_err(|_| "phase switch failed")?;
    let rotated = jwks_kid(&client, server.jwks_url()).await?;

    check(
        server.active_phase_name() == "rotated",
        "unexpected rotated active phase",
    )?;
    check(primary != rotated, "rotation must change the active kid")?;
    check(
        server.with_phase("missing").is_err(),
        "unknown phase must be rejected",
    )?;
    check(
        server.active_phase_name() == "rotated"
            && jwks_kid(&client, server.jwks_url()).await? == rotated,
        "unknown phase changed the active key",
    )?;
    server.with_phase("primary").map_err(|_| "restore phase")?;
    check(
        jwks_kid(&client, server.jwks_url()).await? == primary,
        "restoring the phase changed the primary key",
    )?;

    server.shutdown().await;
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn oidc_test_server_exercises_cache_headers_and_route_flags() -> TestResult {
    let mut spec = rotated_spec();
    spec.cache_headers = Some(CachePolicySpec {
        max_age_seconds: 30,
        emit_etag: true,
    });

    let server =
        OidcTestServer::start(Factory::deterministic_from_str("external-oidc-cache"), spec)
            .await
            .map_err(|_| "server failed to start")?;
    let client = http_client()?;

    let first = client
        .get(server.jwks_url())
        .send()
        .await
        .map_err(|_| "failed to obtain jwks response")?;
    check(
        first.status() == StatusCode::OK,
        "unexpected first JWKS status",
    )?;
    check(
        first
            .headers()
            .get(CACHE_CONTROL)
            .and_then(|header| header.to_str().ok())
            == Some("public, max-age=30"),
        "unexpected cache-control header",
    )?;
    let etag = first
        .headers()
        .get(ETAG)
        .and_then(|header| header.to_str().ok())
        .ok_or("missing etag header")?
        .to_owned();

    let not_modified = client
        .get(server.jwks_url())
        .header(IF_NONE_MATCH, &etag)
        .send()
        .await
        .map_err(|_| "failed to obtain cached jwks response")?;
    check(
        not_modified.status() == StatusCode::NOT_MODIFIED,
        "unexpected conditional JWKS status",
    )?;
    check(
        not_modified
            .bytes()
            .await
            .map_err(|_| "read 304 body")?
            .is_empty(),
        "304 response had a body",
    )?;

    server.with_phase("rotated").map_err(|_| "switch phase")?;
    let refreshed = client
        .get(server.jwks_url())
        .header(IF_NONE_MATCH, &etag)
        .send()
        .await
        .map_err(|_| "failed to obtain rotated JWKS response")?;
    check(
        refreshed.status() == StatusCode::OK,
        "rotated JWKS was still cached",
    )?;
    let new_etag = refreshed
        .headers()
        .get(ETAG)
        .and_then(|header| header.to_str().ok())
        .ok_or("missing rotated etag")?;
    check(new_etag != etag, "rotation did not change the etag")?;

    server.shutdown().await;

    let disabled = OidcTestServer::start(
        Factory::deterministic_from_str("external-oidc-disabled"),
        OidcServerSpec {
            issuer_url_mode: IssuerUrlMode::RandomPortLocalhost,
            jwks_rotation: JwksRotation::Static(JwksSpec::single_rsa("disabled", RsaSpec::rs256())),
            cache_headers: None,
            serve_discovery: false,
            serve_jwks: true,
        },
    )
    .await
    .map_err(|_| "disabled discovery server failed to start")?;

    let response = client
        .get(disabled.discovery_url())
        .send()
        .await
        .map_err(|_| "failed to obtain disabled discovery response")?;
    check(
        response.status() == StatusCode::NOT_FOUND,
        "unexpected disabled discovery status",
    )?;

    disabled.shutdown().await;
    Ok(())
}

#[cfg(test)]
fn rotated_spec() -> OidcServerSpec {
    OidcServerSpec {
        issuer_url_mode: IssuerUrlMode::RandomPortLocalhost,
        jwks_rotation: JwksRotation::Sequence(vec![
            JwksPhase::new("primary", JwksSpec::single_rsa("issuer", RsaSpec::rs256())),
            JwksPhase::new(
                "rotated",
                JwksSpec::single_rsa("issuer-rotated", RsaSpec::rs256()),
            ),
        ]),
        cache_headers: None,
        serve_discovery: true,
        serve_jwks: true,
    }
}

#[cfg(test)]
async fn get_json(client: &reqwest::Client, url: String) -> TestResult<Value> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| "request to local server failed")?;
    check(
        response.status() == StatusCode::OK,
        "unexpected HTTP status",
    )?;
    response.json().await.map_err(|_| "invalid JSON response")
}

#[cfg(test)]
fn single_key(jwks: &Value) -> TestResult<&Value> {
    let keys = jwks
        .get("keys")
        .and_then(Value::as_array)
        .ok_or("missing keys array")?;
    check(keys.len() == 1, "unexpected JWKS key count")?;
    keys.first().ok_or("missing first JWKS key")
}

#[cfg(test)]
async fn jwks_kid(client: &reqwest::Client, url: String) -> TestResult<String> {
    let jwks = get_json(client, url).await?;
    Ok(single_key(&jwks)?
        .get("kid")
        .and_then(Value::as_str)
        .filter(|kid| !kid.is_empty())
        .ok_or("missing kid string")?
        .to_owned())
}

#[cfg(test)]
fn http_client() -> TestResult<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .build()
        .map_err(|_| "failed to obtain http client")
}
