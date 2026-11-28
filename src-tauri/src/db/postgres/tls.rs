use std::sync::Arc;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, aws_lc_rs};
use rustls::pki_types::pem::PemObject;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::db::types::SslFiles;
use crate::error::{AppError, AppResult};

#[derive(Debug)]
struct AcceptAnyCertificate {
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for AcceptAnyCertificate {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

type ClientAuth = (Vec<CertificateDer<'static>>, PrivateKeyDer<'static>);

fn set(path: Option<&String>) -> Option<&str> {
    path.map(String::as_str).filter(|value| !value.is_empty())
}

fn load_certificates(kind: &str, path: &str) -> AppResult<Vec<CertificateDer<'static>>> {
    let certificates = CertificateDer::pem_file_iter(path)
        .map_err(|error| AppError::connection(format!("{kind} {path}: {error}")))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| AppError::connection(format!("{kind} {path}: {error}")))?;
    if certificates.is_empty() {
        return Err(AppError::connection(format!(
            "{kind} {path}: no certificate found"
        )));
    }
    Ok(certificates)
}

fn load_client_auth(files: Option<&SslFiles>) -> AppResult<Option<ClientAuth>> {
    let cert = files.and_then(|files| set(files.cert_path.as_ref()));
    let key = files.and_then(|files| set(files.key_path.as_ref()));
    match (cert, key) {
        (Some(cert), Some(key)) => {
            let chain = load_certificates("client certificate", cert)?;
            let key = PrivateKeyDer::from_pem_file(key)
                .map_err(|error| AppError::connection(format!("client key {key}: {error}")))?;
            Ok(Some((chain, key)))
        }
        (None, None) => Ok(None),
        _ => Err(AppError::connection(
            "client certificate and client key must both be set",
        )),
    }
}

fn load_roots(files: Option<&SslFiles>) -> AppResult<RootCertStore> {
    let mut roots = RootCertStore::empty();
    match files.and_then(|files| set(files.ca_path.as_ref())) {
        Some(ca) => {
            for certificate in load_certificates("CA certificate", ca)? {
                roots.add(certificate).map_err(|error| {
                    AppError::connection(format!("CA certificate {ca}: {error}"))
                })?;
            }
        }
        None => roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned()),
    }
    Ok(roots)
}

pub fn has_ca(files: Option<&SslFiles>) -> bool {
    files.is_some_and(|files| set(files.ca_path.as_ref()).is_some())
}

pub fn connector(lenient: bool, files: Option<&SslFiles>) -> AppResult<MakeRustlsConnect> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let builder = ClientConfig::builder_with_provider(Arc::clone(&provider))
        .with_safe_default_protocol_versions()
        .map_err(AppError::connection)?;
    let client_auth = load_client_auth(files)?;
    let verified = if lenient {
        builder
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(AcceptAnyCertificate {
                algorithms: provider.signature_verification_algorithms,
            }))
    } else {
        builder.with_root_certificates(load_roots(files)?)
    };
    let config = match client_auth {
        Some((chain, key)) => verified
            .with_client_auth_cert(chain, key)
            .map_err(|error| AppError::connection(format!("client certificate: {error}")))?,
        None => verified.with_no_client_auth(),
    };
    Ok(MakeRustlsConnect::new(config))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_both_connector_flavours() {
        assert!(connector(true, None).is_ok());
        assert!(connector(false, None).is_ok());
    }

    fn files(ca: Option<&str>, cert: Option<&str>, key: Option<&str>) -> SslFiles {
        SslFiles {
            ca_path: ca.map(str::to_owned),
            cert_path: cert.map(str::to_owned),
            key_path: key.map(str::to_owned),
        }
    }

    #[test]
    fn unreadable_ca_is_a_connection_error() {
        let given = files(Some("/nonexistent/ca.pem"), None, None);
        let error = connector(false, Some(&given)).err().unwrap();
        assert!(matches!(error, AppError::Connection(_)));
        assert!(error.to_string().contains("/nonexistent/ca.pem"));
    }

    #[test]
    fn unreadable_client_files_are_connection_errors() {
        let given = files(None, Some("/nonexistent/c.pem"), Some("/nonexistent/k.pem"));
        assert!(matches!(
            connector(true, Some(&given)).err().unwrap(),
            AppError::Connection(_)
        ));
    }

    #[test]
    fn client_certificate_requires_its_key() {
        let given = files(None, Some("/nonexistent/c.pem"), None);
        assert!(connector(true, Some(&given)).is_err());
    }

    #[test]
    fn garbage_ca_file_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ca.pem");
        std::fs::write(&path, "not a certificate").unwrap();
        let given = files(Some(&path.to_string_lossy()), None, None);
        assert!(connector(false, Some(&given)).is_err());
    }

    #[test]
    fn lenient_mode_without_client_auth_ignores_the_ca() {
        let given = files(Some("/nonexistent/ca.pem"), None, None);
        assert!(connector(true, Some(&given)).is_ok());
    }

    #[test]
    fn ca_presence_is_detected() {
        assert!(!has_ca(None));
        assert!(has_ca(Some(&files(Some("/ca.pem"), None, None))));
        assert!(!has_ca(Some(&files(Some(""), None, None))));
    }
}
