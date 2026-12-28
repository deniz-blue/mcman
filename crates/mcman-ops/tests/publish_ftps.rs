#![cfg(target_os = "linux")]

mod common;

use common::{
    ftp::{publish, with_causes, Certificate, FtpServer, PASSWORD},
    ScratchProject,
};
use rcgen::CertifiedKey;
use tempfile::TempDir;

fn certificate(folder: &TempDir, name: &str) -> Certificate {
    let CertifiedKey { cert, signing_key } =
        rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).expect("a certificate");
    let made = Certificate {
        certificate: folder.path().join(format!("{name}.pem")),
        key: folder.path().join(format!("{name}.key")),
    };
    std::fs::write(&made.certificate, cert.pem()).expect("writes the certificate");
    std::fs::write(&made.key, signing_key.serialize_pem()).expect("writes the key");
    made
}

#[tokio::test]
async fn tls_is_used_when_offered_and_an_untrusted_certificate_stops_the_publish() {
    let _ = suppaftp::tokio_rustls::rustls::crypto::ring::default_provider().install_default();
    let folder = TempDir::new().expect("a temp dir");
    let trusted = certificate(&folder, "trusted");
    // rustls-native-certs reads this instead of the system's certificates.
    std::env::set_var("SSL_CERT_FILE", &trusted.certificate);
    let project = ScratchProject::new("use file \"./a.txt\"\ntarget smp path=\"./smp\"\n");
    project.write("a.txt", "one");

    let server = FtpServer::start(Some(trusted));
    for scheme in ["ftp", "ftps"] {
        let said = publish(&project, &server.address(scheme), PASSWORD)
            .await
            .expect("publishes");

        assert!(!said.unencrypted, "{said:?}");
    }
    assert_eq!(server.read("mc/a.txt"), "one");

    let stranger = FtpServer::start(Some(certificate(&folder, "stranger")));
    for scheme in ["ftp", "ftps"] {
        let error = publish(&project, &stranger.address(scheme), PASSWORD)
            .await
            .expect_err("refused");

        let said = with_causes(&error);
        assert!(said.contains("certificate"), "{said}");
        assert!(!stranger.path("mc").exists());
    }
}
