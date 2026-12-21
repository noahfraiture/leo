//! HTTPS for local Axis cameras. A factory Device ID names the hardware by serial number.
//! The bundled Axis Device ID CAs authenticate it even when the camera omits its chain.

use std::sync::Arc;

use rustls::{
    ClientConfig, DigitallySignedStruct, Error, RootCertStore, SignatureScheme,
    client::{
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
        verify_server_cert_signed_by_trust_anchor,
    },
    crypto::{WebPkiSupportedAlgorithms, aws_lc_rs},
    pki_types::{CertificateDer, ServerName, UnixTime, pem::PemObject},
    server::ParsedCertificate,
};
use rustls_platform_verifier::Verifier;

#[cfg(test)]
mod tests;

/// Authenticate a local camera by its factory Device ID or the platform's HTTPS policy.
pub fn config() -> Result<ClientConfig, Error> {
    let mut roots = RootCertStore::empty();
    let mut intermediates = Vec::new();
    // Axis publishes each bundle with its root last. Only that root is a trust anchor.
    for bundle in [
        include_bytes!("axis-device-id-ecc.pem").as_slice(),
        include_bytes!("axis-device-id-rsa.pem").as_slice(),
    ] {
        let mut chain = CertificateDer::pem_slice_iter(bundle)
            .collect::<Result<Vec<_>, _>>()
            .expect("bundled Axis Device ID certificates");
        roots.add(chain.pop().expect("bundled Axis Device ID root"))?;
        intermediates.extend(chain);
    }
    with_device_ids(roots, intermediates)
}

fn with_device_ids(
    roots: RootCertStore,
    intermediates: Vec<CertificateDer<'static>>,
) -> Result<ClientConfig, Error> {
    let provider = Arc::new(aws_lc_rs::default_provider());
    let verifier = CameraVerifier {
        platform: Verifier::new(provider.clone())?,
        algorithms: provider.signature_verification_algorithms,
        roots,
        intermediates,
    };
    Ok(ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth())
}

#[derive(Debug)]
struct CameraVerifier {
    platform: Verifier,
    algorithms: WebPkiSupportedAlgorithms,
    roots: RootCertStore,
    intermediates: Vec<CertificateDer<'static>>,
}

impl ServerCertVerifier for CameraVerifier {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let device_id = ParsedCertificate::try_from(leaf).and_then(|cert| {
            verify_server_cert_signed_by_trust_anchor(
                &cert,
                &self.roots,
                &self.intermediates,
                now,
                self.algorithms.all,
            )
        });
        match device_id {
            Ok(()) => Ok(ServerCertVerified::assertion()),
            Err(_) => self
                .platform
                .verify_server_cert(leaf, intermediates, name, ocsp, now),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.platform
            .verify_tls12_signature(message, cert, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        self.platform
            .verify_tls13_signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.platform.supported_verify_schemes()
    }
}
