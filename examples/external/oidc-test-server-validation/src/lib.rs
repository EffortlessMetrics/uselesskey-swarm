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
#[tokio::test]
async fn oidc_test_server_serves_discovery_and_jwks() -> Result<(), &'static str> {
    let server = OidcTestServer::start(
        Factory::deterministic_from_str("external-oidc-test-server"),
        OidcServerSpec::localhost_static(JwksSpec::single_rsa("issuer", RsaSpec::rs256())),
    )
    .await
    .map_err(|_| "server starts")?;

    let client = http_client()?;
    let discovery = get_json(&client, server.discovery_url()).await?;
    let base_url = server.base_url();
    let jwks_url = server.jwks_url();
    assert_eq!(
        discovery.get("issuer").and_then(Value::as_str),
        Some(base_url)
    );
    assert_eq!(
        discovery.get("jwks_uri").and_then(Value::as_str),
        Some(jwks_url.as_str())
    );

    let jwks = get_json(&client, jwks_url).await?;
    let first_key = single_key(&jwks)?;
    assert_eq!(first_key.get("kty").and_then(Value::as_str), Some("RSA"));
    assert_eq!(first_key.get("alg").and_then(Value::as_str), Some("RS256"));

    server.shutdown().await;
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn oidc_test_server_switches_deterministic_jwks_phases() -> Result<(), &'static str> {
    let server = OidcTestServer::start(
        Factory::deterministic_from_str("external-oidc-rotation"),
        rotated_spec(),
    )
    .await
    .map_err(|_| "server starts")?;

    let client = http_client()?;
    let primary = jwks_kid(&client, server.jwks_url()).await?;
    assert_eq!(server.active_phase_name(), "primary");

    server.with_phase("rotated").map_err(|_| "switch phase")?;
    let rotated = jwks_kid(&client, server.jwks_url()).await?;

    assert_eq!(server.active_phase_name(), "rotated");
    assert_ne!(primary, rotated);
    assert!(server.with_phase("missing").is_err());
    assert_eq!(server.active_phase_name(), "rotated");
    assert_eq!(jwks_kid(&client, server.jwks_url()).await?, rotated);

    server.with_phase("primary").map_err(|_| "restore phase")?;
    assert_eq!(jwks_kid(&client, server.jwks_url()).await?, primary);

    server.shutdown().await;
    Ok(())
}

#[cfg(test)]
#[tokio::test]
async fn oidc_test_server_exercises_cache_headers_and_route_flags() -> Result<(), &'static str> {
    let mut spec = rotated_spec();
    spec.cache_headers = Some(CachePolicySpec {
        max_age_seconds: 30,
        emit_etag: true,
    });

    let server =
        OidcTestServer::start(Factory::deterministic_from_str("external-oidc-cache"), spec)
            .await
            .map_err(|_| "server starts")?;
    let client = http_client()?;

    let first = client
        .get(server.jwks_url())
        .send()
        .await
        .map_err(|_| "jwks response")?;
    assert_eq!(first.status(), StatusCode::OK);
    assert_eq!(
        first
            .headers()
            .get(CACHE_CONTROL)
            .and_then(|h| h.to_str().ok()),
        Some("public, max-age=30")
    );
    let etag = first
        .headers()
        .get(ETAG)
        .and_then(|h| h.to_str().ok())
        .ok_or("etag header")?
        .to_owned();

    let not_modified = client
        .get(server.jwks_url())
        .header(IF_NONE_MATCH, &etag)
        .send()
        .await
        .map_err(|_| "cached jwks response")?;
    assert_eq!(not_modified.status(), StatusCode::NOT_MODIFIED);
    assert!(
        not_modified
            .bytes()
            .await
            .map_err(|_| "304 body")?
            .is_empty()
    );

    // The old validator must stop matching as soon as the key set rotates.
    server.with_phase("rotated").map_err(|_| "switch phase")?;
    let refreshed = client
        .get(server.jwks_url())
        .header(IF_NONE_MATCH, &etag)
        .send()
        .await
        .map_err(|_| "rotated jwks response")?;
    assert_eq!(refreshed.status(), StatusCode::OK);
    let new_etag = refreshed
        .headers()
        .get(ETAG)
        .and_then(|h| h.to_str().ok())
        .ok_or("rotated etag header")?;
    assert_ne!(new_etag, etag);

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
    .map_err(|_| "disabled discovery server starts")?;

    let response = client
        .get(disabled.discovery_url())
        .send()
        .await
        .map_err(|_| "disabled discovery response")?;
    assert_eq!(response.status(), StatusCode::NOT_FOUND);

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
async fn get_json(client: &reqwest::Client, url: String) -> Result<Value, &'static str> {
    let response = client
        .get(url)
        .send()
        .await
        .map_err(|_| "request to local server failed")?;
    assert_eq!(response.status(), StatusCode::OK);
    response.json().await.map_err(|_| "invalid JSON response")
}

#[cfg(test)]
fn single_key(jwks: &Value) -> Result<&Value, &'static str> {
    let keys = jwks
        .get("keys")
        .and_then(Value::as_array)
        .ok_or("keys array")?;
    assert_eq!(keys.len(), 1);
    keys.first().ok_or("first JWKS key")
}

#[cfg(test)]
async fn jwks_kid(client: &reqwest::Client, url: String) -> Result<String, &'static str> {
    let jwks = get_json(client, url).await?;
    Ok(single_key(&jwks)?
        .get("kid")
        .and_then(Value::as_str)
        .filter(|kid| !kid.is_empty())
        .ok_or("nonempty kid")?
        .to_owned())
}

#[cfg(test)]
fn http_client() -> Result<reqwest::Client, &'static str> {
    reqwest::Client::builder()
        .no_proxy()
        .build()
        .map_err(|_| "http client")
}
