use std::{
    fmt::{self, Display},
    str::FromStr,
    sync::{Arc, OnceLock},
};

use mcman_io::checksum::{ChecksumAlgorithm, Checksums, ChecksumsError};
use miette::{Diagnostic, IntoDiagnostic, Result};
use rustls_platform_verifier::Verifier;
use serde::Deserialize;
use suppaftp::tokio_rustls::rustls::{
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    crypto::{ring, verify_tls12_signature, verify_tls13_signature, CryptoProvider},
    pki_types::{CertificateDer, ServerName, UnixTime},
    CertificateError, DigitallySignedStruct, Error as TlsError, SignatureScheme,
};
use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct CertificateFingerprint(String);

impl CertificateFingerprint {
    pub fn of(certificate: &[u8]) -> Self {
        Self(ChecksumAlgorithm::Sha256.digest(certificate))
    }
}

impl FromStr for CertificateFingerprint {
    type Err = ChecksumsError;

    fn from_str(text: &str) -> std::result::Result<Self, Self::Err> {
        let digits = text.replace(':', "").to_ascii_lowercase();
        Checksums::new(ChecksumAlgorithm::Sha256, digits.clone())?;

        Ok(Self(digits))
    }
}

impl TryFrom<String> for CertificateFingerprint {
    type Error = ChecksumsError;

    fn try_from(text: String) -> std::result::Result<Self, Self::Error> {
        text.parse()
    }
}

impl Display for CertificateFingerprint {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (at, digit) in self.0.chars().enumerate() {
            if at > 0 && at % 2 == 0 {
                formatter.write_str(":")?;
            }
            write!(formatter, "{}", digit.to_ascii_uppercase())?;
        }

        Ok(())
    }
}

#[derive(Clone, Debug, Error, Diagnostic)]
pub enum RefusedCertificate {
    #[error("`{host}` shows a certificate that mcman does not trust: {reason}")]
    #[diagnostic(
        code(mcman::certificate),
        help("if its SHA-256 fingerprint is the one your server has, trust this one certificate by adding\n--certificate-sha256={found}\nor by setting `FTP_CERTIFICATE_SHA256` to the fingerprint")
    )]
    Untrusted {
        host: String,
        reason: String,
        found: CertificateFingerprint,
    },

    #[error("`{host}` shows another certificate than the pinned one")]
    #[diagnostic(
        code(mcman::certificate_changed),
        help("pinned: {pinned}\nfound: {found}\nif the server's certificate was replaced, pin the new one with\n--certificate-sha256={found}")
    )]
    Changed {
        host: String,
        pinned: CertificateFingerprint,
        found: CertificateFingerprint,
    },
}

#[derive(Debug)]
enum Trusted {
    Only(CertificateFingerprint),
    SignedByAuthorities(Verifier),
}

#[derive(Debug)]
pub(crate) struct CertificateCheck {
    pub provider: Arc<CryptoProvider>,
    pub refused: OnceLock<RefusedCertificate>,
    trusted: Trusted,
}

impl CertificateCheck {
    pub fn new(pinned: Option<&CertificateFingerprint>) -> Result<Self> {
        let provider = Arc::new(ring::default_provider());
        let trusted = match pinned {
            Some(pinned) => Trusted::Only(pinned.clone()),
            None => {
                Trusted::SignedByAuthorities(Verifier::new(provider.clone()).into_diagnostic()?)
            }
        };

        Ok(Self {
            provider,
            refused: OnceLock::new(),
            trusted,
        })
    }
}

impl ServerCertVerifier for CertificateCheck {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp_response: &[u8],
        now: UnixTime,
    ) -> std::result::Result<ServerCertVerified, TlsError> {
        let found = CertificateFingerprint::of(end_entity);
        let host = server_name.to_str().into_owned();
        match &self.trusted {
            Trusted::Only(pinned) if *pinned == found => Ok(ServerCertVerified::assertion()),
            Trusted::Only(pinned) => {
                let pinned = pinned.clone();
                let _ = self.refused.set(RefusedCertificate::Changed {
                    host,
                    pinned,
                    found,
                });

                Err(CertificateError::ApplicationVerificationFailure.into())
            }
            Trusted::SignedByAuthorities(authorities) => authorities
                .verify_server_cert(end_entity, intermediates, server_name, ocsp_response, now)
                .inspect_err(|error| {
                    let reason = reason_for_refusal(error);
                    let _ = self.refused.set(RefusedCertificate::Untrusted {
                        host,
                        reason,
                        found,
                    });
                }),
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        let algorithms = &self.provider.signature_verification_algorithms;

        verify_tls12_signature(message, certificate, signature, algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, TlsError> {
        let algorithms = &self.provider.signature_verification_algorithms;

        verify_tls13_signature(message, certificate, signature, algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

fn reason_for_refusal(error: &TlsError) -> String {
    let TlsError::InvalidCertificate(certificate) = error else {
        return error.to_string();
    };
    let reason = match certificate {
        CertificateError::UnknownIssuer => "it is not signed by a known authority",
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => "it has expired",
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => {
            "it is not valid yet"
        }
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            "it was issued for another name"
        }
        _ => return error.to_string(),
    };

    reason.to_owned()
}
