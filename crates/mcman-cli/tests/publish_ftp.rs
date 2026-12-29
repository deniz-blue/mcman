mod common;

use std::{
    io::{BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    sync::Arc,
    thread,
};

use rcgen::CertifiedKey;
use rustls::{
    crypto::ring,
    pki_types::{PrivateKeyDer, PrivatePkcs8KeyDer},
    ServerConfig, ServerConnection, StreamOwned,
};
use tempfile::TempDir;

fn smp_project() -> TempDir {
    let project = TempDir::new().expect("a temp dir");
    let write = |name: &str, contents: &str| {
        std::fs::write(project.path().join(name), contents).expect("writes the file");
    };
    write(
        "mcman.kdl",
        "use file \"./options.txt\"\ntarget smp path=\"./smp\"\n",
    );
    write("options.txt", "fov:90");

    project
}

struct FtpsThatRefusesEveryPassword {
    address: String,
    fingerprint: String,
}

impl FtpsThatRefusesEveryPassword {
    fn start() -> Self {
        let CertifiedKey { cert, signing_key } =
            rcgen::generate_simple_self_signed(["127.0.0.1".to_owned()]).expect("a certificate");
        let key = PrivateKeyDer::from(PrivatePkcs8KeyDer::from(signing_key.serialize_der()));
        let config = ServerConfig::builder_with_provider(Arc::new(ring::default_provider()))
            .with_safe_default_protocol_versions()
            .expect("versions")
            .with_no_client_auth()
            .with_single_cert(vec![cert.der().clone()], key)
            .expect("a server");
        let config = Arc::new(config);
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = listener.local_addr().expect("a port").port();
        thread::spawn(move || {
            for connection in listener.incoming().flatten() {
                refuse_the_password(connection, config.clone());
            }
        });
        let digits = mcman_io::checksum::ChecksumAlgorithm::Sha256
            .digest(cert.der())
            .to_uppercase();
        let pairs: Vec<&str> = (0..digits.len())
            .step_by(2)
            .map(|at| &digits[at..at + 2])
            .collect();

        Self {
            address: format!("ftp://me@127.0.0.1:{port}/mc"),
            fingerprint: pairs.join(":"),
        }
    }
}

fn refuse_the_password(mut connection: TcpStream, config: Arc<ServerConfig>) {
    let mut request = String::new();
    let started = connection.write_all(b"220 ready\r\n").is_ok()
        && BufReader::new(&connection).read_line(&mut request).is_ok()
        && connection.write_all(b"234 go ahead\r\n").is_ok();
    if !started {
        return;
    }
    let session = ServerConnection::new(config).expect("a session");
    let mut secured = BufReader::new(StreamOwned::new(session, connection));
    request.clear();
    while secured.read_line(&mut request).is_ok_and(|read| read > 0) {
        let reply: &[u8] = match request.split_whitespace().next() {
            Some("USER") => b"331 and the password\r\n",
            Some("PASS") => b"530 no\r\n",
            _ => b"200 ok\r\n",
        };
        if secured.get_mut().write_all(reply).is_err() {
            return;
        }
        request.clear();
    }
}

#[test]
fn an_unknown_certificate_prints_an_option_that_can_be_copied_and_that_trusts_it() {
    let (project, server) = (smp_project(), FtpsThatRefusesEveryPassword::start());
    let publish = |option: Option<&str>, variable: Option<&str>| {
        let output = common::mcman(project.path(), |command| {
            command
                .args(["publish", "smp", &server.address, "--yes"])
                .args(option)
                .env("FTP_PASSWORD", "hunter2");
            if let Some(fingerprint) = variable {
                command.env("FTP_CERTIFICATE_SHA256", fingerprint);
            }
        });
        assert!(!output.status.success());

        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let option = format!("--certificate-sha256={}", server.fingerprint);

    let unknown = publish(None, None);
    let by_option = publish(Some(&option), None);
    let by_variable = publish(None, Some(&server.fingerprint));
    let another = publish(None, Some(&"00".repeat(32)));

    assert!(unknown.contains(&option), "{unknown}");
    assert!(by_option.contains("refused the login"), "{by_option}");
    assert!(by_variable.contains("refused the login"), "{by_variable}");
    assert!(another.contains(&option), "{another}");
}

#[test]
fn a_certificate_fingerprint_is_for_ftp_and_must_be_a_sha256_one() {
    let project = smp_project();
    let publish = |address: &str, option: &str, variable: Option<&str>| {
        let output = common::mcman(project.path(), |command| {
            command.args(["publish", "smp", address, "--dry-run", option]);
            if let Some(fingerprint) = variable {
                command.env("FTP_CERTIFICATE_SHA256", fingerprint);
            }
        });
        assert!(!output.status.success());

        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    let whole = format!("--certificate-sha256={}", "ab".repeat(32));

    let ftp = "ftp://me@127.0.0.1:1/mc";
    let over_ssh = publish("ssh://127.0.0.1/mc", &whole, None);
    let too_short = publish(ftp, "--certificate-sha256=AB:CD", None);
    let in_the_environment = publish(ftp, "--yes", Some("AB:CD"));

    assert!(over_ssh.contains("is for an FTP server"), "{over_ssh}");
    assert!(too_short.contains("64 hex characters"), "{too_short}");
    assert!(
        in_the_environment.contains("FTP_CERTIFICATE_SHA256"),
        "{in_the_environment}"
    );
}

#[test]
fn an_ftp_password_in_the_environment_stands_in_for_a_terminal() {
    let project = smp_project();
    let publish = |password: Option<&str>| {
        let output = common::mcman(project.path(), |command| {
            command.args(["publish", "smp", "ftp://me@127.0.0.1:1/mc", "--yes"]);
            if let Some(password) = password {
                command.env("FTP_PASSWORD", password);
            }
        });
        assert!(!output.status.success());

        String::from_utf8_lossy(&output.stderr).into_owned()
    };

    let without = publish(None);
    let with = publish(Some("hunter2"));

    assert!(without.contains("FTP_PASSWORD"), "{without}");
    assert!(with.contains("could not connect"), "{with}");
    assert!(!with.contains("hunter2"), "{with}");
}
