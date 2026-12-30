#![cfg(target_os = "linux")]

mod common;

use std::{path::Path, sync::LazyLock};

use common::ftp::{publish, publish_to, with_causes, Certificate, FtpServer, PASSWORD};
use mcman_io::checksum::ChecksumAlgorithm;
use mcman_publish::{destination::ServerDestination, upload::RemoteServer};
use mcman_resolve::context::Credentials;
use mcman_test_support::scratch_project::ScratchProject;
use rcgen::{date_time_ymd, CertificateParams, DnType, KeyPair};
use tempfile::TempDir;

struct Issued {
    files: Certificate,
    fingerprint: String,
}

impl Issued {
    fn self_signed(folder: &Path, name: &str, last_year: i32) -> Self {
        let mut params = CertificateParams::new(["127.0.0.1".to_owned()]).expect("a name");
        params.not_before = date_time_ymd(2000, 1, 1);
        params.not_after = date_time_ymd(last_year, 1, 1);
        params.distinguished_name.push(DnType::CommonName, name);
        let key = KeyPair::generate().expect("a key");
        let signed = params.self_signed(&key).expect("a certificate");
        let files = Certificate {
            certificate: folder.join(format!("{name}.pem")),
            key: folder.join(format!("{name}.key")),
        };
        std::fs::write(&files.certificate, signed.pem()).expect("writes the certificate");
        std::fs::write(&files.key, key.serialize_pem()).expect("writes the key");
        let digits = ChecksumAlgorithm::Sha256
            .digest(signed.der())
            .to_uppercase();
        let pairs: Vec<&str> = (0..digits.len())
            .step_by(2)
            .map(|at| &digits[at..at + 2])
            .collect();

        Self {
            files,
            fingerprint: pairs.join(":"),
        }
    }
}

static TRUSTED: LazyLock<Issued> = LazyLock::new(|| {
    let _ = suppaftp::tokio_rustls::rustls::crypto::ring::default_provider().install_default();
    let trusted = Issued::self_signed(Path::new(env!("CARGO_TARGET_TMPDIR")), "trusted", 4000);
    // rustls-native-certs reads this instead of the system's certificates.
    std::env::set_var("SSL_CERT_FILE", &trusted.files.certificate);

    trusted
});

fn pack() -> ScratchProject {
    LazyLock::force(&TRUSTED);
    let project = ScratchProject::new("use file \"./a.txt\"\ntarget smp path=\"./smp\"\n");
    project.write("a.txt", "one");

    project
}

fn pinned(address: &str, fingerprint: &str) -> ServerDestination {
    let mut destination: ServerDestination = address.parse().expect("an address");
    let ServerDestination::Ftp(ftp) = &mut destination else {
        panic!("not an FTP address: {address}");
    };
    ftp.pinned_certificate = Some(fingerprint.parse().expect("a fingerprint"));

    destination
}

fn said(error: &miette::Report) -> String {
    let help = error.help().map(|help| help.to_string());

    format!("{}\n{}", with_causes(error), help.unwrap_or_default())
}

fn trusting(fingerprint: &str) -> String {
    format!("--certificate-sha256={fingerprint}")
}

#[tokio::test]
async fn an_unknown_certificate_is_refused_before_any_password_with_the_option_that_trusts_it() {
    pack();
    let folder = TempDir::new().expect("a temp dir");
    let stranger = Issued::self_signed(folder.path(), "stranger", 4000);
    let server = FtpServer::start(Some(stranger.files.clone()));
    let asked = |_: &str| panic!("asked for the password");

    for scheme in ["ftp", "ftps"] {
        let address = server.address(scheme).parse().expect("an address");
        let error = RemoteServer::connect(address, &Credentials::default(), Some(&asked))
            .await
            .err()
            .expect("refused");

        let said = said(&error);
        assert!(said.contains("not signed by a known authority"), "{said}");
        assert!(said.contains(&trusting(&stranger.fingerprint)), "{said}");
    }
    assert_eq!(server.logins(), 0);
}

#[tokio::test]
async fn a_pinned_certificate_is_published_to_and_a_changed_one_is_refused_showing_both() {
    let project = pack();
    let folder = TempDir::new().expect("a temp dir");
    let kept = Issued::self_signed(folder.path(), "kept", 4000);
    let replaced = Issued::self_signed(folder.path(), "replaced", 4000);
    let server = FtpServer::start(Some(kept.files.clone()));
    let bare = kept.fingerprint.replace(':', "").to_lowercase();

    for (scheme, fingerprint) in [("ftp", &kept.fingerprint), ("ftps", &bare)] {
        let destination = pinned(&server.address(scheme), fingerprint);
        let published = publish_to(&project, destination, PASSWORD)
            .await
            .expect("publishes");

        assert!(!published.unencrypted, "{published:?}");
    }
    assert_eq!(server.read("mc/a.txt"), "one");
    assert!(server.logins() > 0);

    let changed = FtpServer::start(Some(replaced.files.clone()));
    let destination = pinned(&changed.address("ftp"), &kept.fingerprint);
    let error = publish_to(&project, destination, PASSWORD)
        .await
        .expect_err("refused");

    let said = said(&error);
    assert!(said.contains(&kept.fingerprint), "{said}");
    assert!(said.contains(&trusting(&replaced.fingerprint)), "{said}");
    assert_eq!(changed.logins(), 0);
}

#[tokio::test]
async fn an_expired_certificate_is_refused_unless_it_is_the_pinned_one() {
    let project = pack();
    let folder = TempDir::new().expect("a temp dir");
    let expired = Issued::self_signed(folder.path(), "expired", 2001);
    let server = FtpServer::start(Some(expired.files.clone()));

    let error = publish(&project, &server.address("ftps"), PASSWORD)
        .await
        .expect_err("refused");

    let said = said(&error);
    assert!(said.contains("expired"), "{said}");
    assert!(said.contains(&trusting(&expired.fingerprint)), "{said}");
    assert_eq!(server.logins(), 0);

    let destination = pinned(&server.address("ftps"), &expired.fingerprint);
    publish_to(&project, destination, PASSWORD)
        .await
        .expect("publishes");
    assert_eq!(server.read("mc/a.txt"), "one");
}

#[tokio::test]
async fn a_certificate_from_a_known_authority_needs_no_pin_and_is_still_held_to_one() {
    let project = pack();
    let server = FtpServer::start(Some(TRUSTED.files.clone()));
    for scheme in ["ftp", "ftps"] {
        let published = publish(&project, &server.address(scheme), PASSWORD)
            .await
            .expect("publishes");

        assert!(!published.unencrypted, "{published:?}");
    }
    assert_eq!(server.read("mc/a.txt"), "one");
    let logins = server.logins();

    let destination = pinned(&server.address("ftps"), &"00".repeat(32));
    let error = publish_to(&project, destination, PASSWORD)
        .await
        .expect_err("refused");

    let said = said(&error);
    assert!(said.contains(&trusting(&TRUSTED.fingerprint)), "{said}");
    assert_eq!(server.logins(), logins);
}

#[tokio::test]
async fn a_pin_is_not_given_up_for_a_server_without_tls() {
    let (server, project) = (FtpServer::start(None), pack());
    let destination = pinned(&server.address("ftp"), &"00".repeat(32));

    let error = publish_to(&project, destination, PASSWORD)
        .await
        .expect_err("refused");

    assert!(said(&error).contains("offers no TLS"), "{error:?}");
    assert_eq!(server.logins(), 0);
}
