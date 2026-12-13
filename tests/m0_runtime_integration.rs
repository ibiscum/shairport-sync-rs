use std::io::Read;
use std::net::TcpStream;
use std::process::{Command, Stdio};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

fn test_rsa_key_path() -> &'static std::path::Path {
    use rand::thread_rng;
    use rsa::pkcs1::{EncodeRsaPrivateKey, LineEnding};
    use rsa::RsaPrivateKey;

    static TEST_RSA_KEY_PATH: OnceLock<std::path::PathBuf> = OnceLock::new();
    TEST_RSA_KEY_PATH.get_or_init(|| {
        let pem = {
            let mut rng = thread_rng();
            RsaPrivateKey::new(&mut rng, 2048)
                .expect("test RSA key generation")
                .to_pkcs1_pem(LineEnding::LF)
                .expect("encode test RSA key to PKCS#1 PEM")
                .to_string()
        };
        let path = std::env::temp_dir().join(format!(
            "shairport-sync-rs-test-rsa-{}.pem",
            std::process::id()
        ));
        std::fs::write(&path, pem).expect("write test RSA key file");
        path
    })
}

fn pick_free_port() -> u16 {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind ephemeral port");
    let port = listener
        .local_addr()
        .expect("read local addr for ephemeral port")
        .port();
    drop(listener);
    port
}

fn wait_for_tcp_listen(child: &mut std::process::Child, port: u16, timeout: Duration) {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if TcpStream::connect(("127.0.0.1", port)).is_ok()
            || TcpStream::connect(("::1", port)).is_ok()
        {
            return;
        }
        if let Some(status) = child.try_wait().expect("poll child exit status while waiting") {
            let mut stdout = String::new();
            if let Some(mut pipe) = child.stdout.take() {
                let _ = pipe.read_to_string(&mut stdout);
            }
            let mut stderr = String::new();
            if let Some(mut pipe) = child.stderr.take() {
                let _ = pipe.read_to_string(&mut stderr);
            }
            panic!(
                "server exited before listening on loopback port {port}; status={status}; stdout={stdout:?}; stderr={stderr:?}"
            );
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("server did not listen on loopback port {port} before timeout");
}

fn wait_for_exit(child: &mut std::process::Child, timeout: Duration) -> std::process::ExitStatus {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Some(status) = child.try_wait().expect("poll child exit status") {
            return status;
        }
        thread::sleep(Duration::from_millis(100));
    }
    panic!("child process did not exit before timeout");
}

#[test]
fn m0_runtime_starts_in_ap1_and_stops_cleanly_on_sigint() {
    let exe = env!("CARGO_BIN_EXE_shairport-sync-rs");
    let port = pick_free_port();

    let mut child = Command::new(exe)
        .args([
            "--name",
            "SSR M0 Integration",
            "--port",
            &port.to_string(),
            "--backend",
            "null",
            "--airplay-mode",
            "ap1",
            "--ap1-codecs",
            "pcm,alac",
            "--ap1-encryption",
            "none",
            "--rsa-key-path",
            test_rsa_key_path()
                .to_str()
                .expect("test RSA key path should be valid UTF-8"),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn shairport-sync-rs test instance");

    wait_for_tcp_listen(&mut child, port, Duration::from_secs(15));

    let status = Command::new("kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .expect("send SIGINT to test instance");
    assert!(status.success(), "kill command failed with status: {status}");

    let exit_status = wait_for_exit(&mut child, Duration::from_secs(10));
    assert!(
        exit_status.success(),
        "server did not exit cleanly after SIGINT: {exit_status}"
    );
}
