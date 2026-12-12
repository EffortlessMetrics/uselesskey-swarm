#![cfg(test)]

use std::io::{Read, Write};
use std::sync::Arc;
use std::time::Duration;

use rustls::pki_types::UnixTime;
use rustls::{CertificateError, ClientConnection, Connection, ServerConnection};
use uselesskey::{ChainSpec, Factory, X509Chain, X509FactoryExt};
use uselesskey_rustls::{RustlsClientConfigExt, RustlsServerConfigExt};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;
const HOST: &str = "valid.tls.uselesskey.test";

#[derive(Debug)]
struct FixtureClock;

impl rustls::time_provider::TimeProvider for FixtureClock {
    fn current_time(&self) -> Option<UnixTime> {
        // 2026-01-01 UTC lies inside the good chain's validity window.
        Some(UnixTime::since_unix_epoch(Duration::from_secs(
            1_767_225_600,
        )))
    }
}

fn chain(label: &str) -> X509Chain {
    Factory::deterministic_from_str("external-tls-chain-validation")
        .x509_chain(label, ChainSpec::new(HOST))
}

fn transfer(sender: &mut Connection, receiver: &mut Connection) -> Result {
    let mut bytes = Vec::new();
    sender.write_tls(&mut bytes)?;
    let mut wire = bytes.as_slice();
    while !wire.is_empty() {
        if receiver.read_tls(&mut wire)? == 0 {
            return Err("TLS peer stopped reading".into());
        }
        receiver.process_new_packets()?;
    }
    Ok(())
}

fn handshake(identity: &X509Chain, trusted: &X509Chain) -> Result<(Connection, Connection)> {
    // The example enables ring as its only provider and trusts one fixture root.
    let mut config = trusted.client_config_rustls();
    config.time_provider = Arc::new(FixtureClock);
    let mut client = Connection::Client(ClientConnection::new(Arc::new(config), HOST.try_into()?)?);
    let mut server = Connection::Server(ServerConnection::new(Arc::new(
        identity.server_config_rustls(),
    ))?);
    for _ in 0..10 {
        transfer(&mut client, &mut server)?;
        transfer(&mut server, &mut client)?;
        if !client.is_handshaking() && !server.is_handshaking() {
            return Ok((client, server));
        }
    }
    Err("incomplete TLS handshake".into())
}

#[test]
fn trusted_chain_exchanges_application_data() -> Result {
    let trusted = chain("service");
    let (mut client, mut server) = handshake(&trusted, &trusted)?;
    let mut received = [0u8; 4];
    client.writer().write_all(b"ping")?;
    transfer(&mut client, &mut server)?;
    server.reader().read_exact(&mut received)?;
    assert_eq!(&received, b"ping");
    server.writer().write_all(b"pong")?;
    transfer(&mut server, &mut client)?;
    client.reader().read_exact(&mut received)?;
    assert_eq!(&received, b"pong");
    Ok(())
}

fn rejection(identity: &X509Chain, trusted: &X509Chain) -> Result<CertificateError> {
    match handshake(identity, trusted) {
        Ok(_) => Err("unexpected successful handshake".into()),
        Err(err) => match err.downcast_ref::<rustls::Error>() {
            Some(rustls::Error::InvalidCertificate(reason)) => Ok(reason.clone()),
            _ => Err(err),
        },
    }
}

#[test]
fn expired_leaf_is_rejected() -> Result {
    let trusted = chain("service");
    assert!(matches!(
        rejection(&trusted.expired_leaf(), &trusted)?,
        CertificateError::Expired | CertificateError::ExpiredContext { .. }
    ));
    Ok(())
}

#[test]
fn future_leaf_is_rejected() -> Result {
    let trusted = chain("service");
    assert!(matches!(
        rejection(&trusted.not_yet_valid_leaf(), &trusted)?,
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. }
    ));
    Ok(())
}

#[test]
fn wrong_hostname_is_rejected() -> Result {
    let trusted = chain("service");
    let wrong = trusted.hostname_mismatch("wrong.tls.uselesskey.test");
    assert!(matches!(
        rejection(&wrong, &trusted)?,
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. }
    ));
    Ok(())
}

#[test]
fn untrusted_root_is_rejected() -> Result {
    let trusted = chain("service");
    let error = rejection(&trusted.unknown_ca(), &trusted)?;
    assert_eq!(error, CertificateError::UnknownIssuer);
    Ok(())
}
