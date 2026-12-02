use base64::{engine::general_purpose::STANDARD, Engine};
use rustls::crypto::ring;
use rustls::pki_types::{pem::PemObject, CertificateDer, ServerName};
use rustls::{
    ClientConfig, ClientConnection, RootCertStore, StreamOwned, SupportedProtocolVersion,
};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const BIN: &str = env!("CARGO_BIN_EXE_aicc-bridge");
const TOKEN: &str = "contract-test-token-from-standard-input";
const TIMEOUT: Duration = Duration::from_secs(3);

#[derive(Debug)]
struct Response {
    status: u16,
    headers: String,
    body: Value,
}

fn tcp_port() -> u16 {
    TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn stream(port: u16) -> io::Result<TcpStream> {
    stream_to((std::net::Ipv4Addr::LOCALHOST, port))
}

fn stream_to(address: (std::net::Ipv4Addr, u16)) -> io::Result<TcpStream> {
    let stream = TcpStream::connect(address)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    Ok(stream)
}

fn request(
    mut stream: impl Read + Write,
    method: &str,
    path: &str,
    headers: &str,
    body: &str,
) -> io::Result<Response> {
    write!(stream, "{method} {path} HTTP/1.1\r\n{headers}Connection: close\r\nContent-Length: {}\r\n\r\n{body}", body.len())?;
    stream.flush()?;
    let mut data = String::new();
    // A TLS peer without close_notify can end a complete Content-Length response with EOF.
    if let Err(error) = stream.read_to_string(&mut data) {
        if error.kind() != io::ErrorKind::UnexpectedEof {
            return Err(error);
        }
    }
    let (head, body) = data
        .split_once("\r\n\r\n")
        .ok_or_else(|| io::Error::other(format!("missing HTTP response: {data:?}")))?;
    let status = head.split_whitespace().nth(1).unwrap().parse().unwrap();
    Ok(Response {
        status,
        headers: head.to_ascii_lowercase(),
        body: serde_json::from_str(body)?,
    })
}

fn host_headers() -> &'static str {
    "Host: 127.0.0.1\r\n"
}

fn authorization() -> String {
    format!("{}Authorization: Bearer {TOKEN}\r\n", host_headers())
}

fn assert_json(response: &Response) {
    for header in [
        "content-type: application/json; charset=utf-8",
        "cache-control: no-store",
        "x-content-type-options: nosniff",
    ] {
        assert!(response.headers.contains(header), "{response:?}");
    }
}

struct Bridge {
    child: Child,
    port: u16,
}

impl Bridge {
    fn start(root: &Path, settings: &[(&str, String)]) -> Self {
        let mut child = Command::new(BIN)
            .env_clear()
            .env("HOME", root)
            .env("EINK_CERT_DIR", root.join("certs"))
            .env("EINK_DATA_DIR", root.join("data"))
            .env("EINK_PORT", "0")
            .env("AICC_TOKEN_STDIN", "1")
            .env("AICC_BUILD", "contract")
            .env("AICC_MAGPIE_URL", "http://127.0.0.1:1")
            .envs(settings.iter().map(|(key, value)| (*key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        writeln!(child.stdin.take().unwrap(), "{TOKEN}").unwrap();
        let mut listening = String::new();
        BufReader::new(child.stdout.take().unwrap())
            .read_line(&mut listening)
            .unwrap();
        let port = listening
            .trim()
            .strip_prefix("[bridge] loopback HTTP port ")
            .unwrap()
            .parse()
            .unwrap();
        let bridge = Self { child, port };
        until(|| {
            bridge
                .try_request("GET", "/api/health/live", host_headers(), "")
                .is_ok()
        });
        bridge
    }

    fn try_request(
        &self,
        method: &str,
        path: &str,
        headers: &str,
        body: &str,
    ) -> io::Result<Response> {
        request(stream(self.port)?, method, path, headers, body)
    }

    fn request(&self, method: &str, path: &str, headers: &str, body: &str) -> Response {
        self.try_request(method, path, headers, body).unwrap()
    }

    fn shutdown(&mut self) {
        let reply = self.request("POST", "/api/shutdown", host_headers(), "");
        assert_eq!(reply.status, 200, "{reply:?}");
        assert_eq!(reply.body, json!({"ok": true, "pid": self.child.id()}));
        self.wait();
    }

    fn wait(&mut self) {
        until(|| {
            self.child
                .try_wait()
                .unwrap()
                .is_some_and(|status| status.success())
        });
        assert!(stream(self.port).is_err(), "loopback remained open");
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn until(mut predicate: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(8);
    while !predicate() {
        assert!(Instant::now() < end, "condition timed out");
        thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn loopback_read_management_and_pairing_contract() {
    let root = TempDir::new().unwrap();
    let mut bridge = Bridge::start(
        root.path(),
        &[
            ("EINK_HOST", " 0.0.0.0 ".into()),
            ("EINK_DISCOVERY", "1".into()),
        ],
    );
    let live = bridge.request("GET", "/api/health/live", host_headers(), "");
    assert_json(&live);
    assert!(live.headers.contains("x-aicc-bridge: rust"));
    for (key, expected) in [
        ("protocol", json!("aicc")),
        ("companion", json!(true)),
        ("ok", json!(true)),
        ("status", json!("live")),
        ("build", json!("contract")),
        ("bind", json!("loopback")),
        ("lan_serving", json!(false)),
        ("pairing_required", json!(true)),
        ("protocol_version", json!(2)),
        ("status_schema", json!(3)),
        ("pid", json!(bridge.child.id())),
        ("ppid", json!(std::process::id())),
        ("version", json!(include_str!("../../VERSION").trim())),
    ] {
        assert_eq!(live.body[key], expected);
    }
    assert!(live.body.get("https").is_none());
    assert_eq!(live.body["host_id"].as_str().unwrap().len(), 32);
    assert!(uuid::Uuid::parse_str(live.body["server_instance_id"].as_str().unwrap()).is_ok());
    assert!(live.body["started_at"].is_number());
    assert!(live.body["hostname"].is_string());
    assert!(live.body["platform"].is_string());

    let unauthorized = bridge.request("GET", "/api/status", host_headers(), "");
    assert_eq!(unauthorized.status, 401);
    assert_eq!(
        unauthorized.body,
        json!({"error":"Pair this device in AICC settings"})
    );
    assert_json(&unauthorized);
    let empty = bridge.request("GET", "/api/status?format=3", &authorization(), "");
    assert_eq!(empty.body["state"], "Empty");
    assert_eq!(empty.body["available"], false);
    assert_eq!(empty.body["refresh_seconds"], 300);
    assert!(empty.headers.contains("x-aicc-schema: 3"));
    let old = bridge.request(
        "GET",
        "/api/status?format=2",
        &format!("{}X-AICC-Schema: 3\r\n", authorization()),
        "",
    );
    assert!(old.headers.contains("x-aicc-schema: 2"));
    assert_eq!(old.body["codex"]["available"], false);
    let header = bridge.request(
        "GET",
        "/api/status?format=invalid",
        &format!("{}X-AICC-Schema: 2\r\n", authorization()),
        "",
    );
    assert_eq!(header.body["codex"], old.body["codex"]);

    for host in ["127.0.0.1:8765", "localhost", "[::1]:8765"] {
        let ready = bridge.request("GET", "/api/health/ready", &format!("Host: {host}\r\n"), "");
        assert_eq!(ready.body, json!({"ok": true, "status": "ready"}));
    }
    for headers in [
        "Host: invalid.example\r\n",
        "Host: 127.0.0.1\r\nOrigin: null\r\n",
        "Host: user@127.0.0.1\r\n",
    ] {
        assert_eq!(
            bridge
                .request("GET", "/api/health/ready", headers, "")
                .status,
            404
        );
        assert_eq!(
            bridge.request("POST", "/api/pairing", headers, "").status,
            403
        );
    }
    assert_eq!(
        bridge
            .request("POST", "/api/accounts", host_headers(), "")
            .status,
        403
    );
    assert_eq!(
        bridge
            .request("GET", "/collectors/magpie.py", host_headers(), "")
            .status,
        404
    );

    for body in [
        "",
        "null",
        r#"{"code":"１２３４５６７８"}"#,
        &"a".repeat(257),
    ] {
        let pair = bridge.request("POST", "/api/pair", host_headers(), body);
        assert_eq!(pair.status, 400, "{pair:?}");
        assert_eq!(pair.body["error"], "Invalid pairing code");
    }
    bridge.shutdown();
}

#[test]
fn per_source_rate_and_pair_lock_on_the_real_binary() {
    let root = TempDir::new().unwrap();
    let bridge = Bridge::start(root.path(), &[]);
    let initial = bridge.request("POST", "/api/pairing", host_headers(), "");
    let code = initial.body["code"].as_str().unwrap();
    assert_eq!(initial.body["expires_seconds"], 120);
    assert_eq!(code.len(), 8);
    assert!(code.bytes().all(|b| b.is_ascii_digit()));
    let wrong = if code == "00000000" {
        "11111111"
    } else {
        "00000000"
    };
    let pair = |code: &str| {
        bridge.request(
            "POST",
            "/api/pair",
            host_headers(),
            &json!({"code":code}).to_string(),
        )
    };
    for _ in 0..5 {
        assert_eq!(pair(wrong).status, 403);
    }
    assert_eq!(pair(code).body["error"], "Too many attempts, wait a moment");
    let fresh = bridge.request("POST", "/api/pairing", host_headers(), "");
    let new_code = fresh.body["code"].as_str().unwrap();
    let paired = pair(new_code);
    assert_eq!(paired.status, 200);
    assert_eq!(paired.body["token"], TOKEN);
    assert_eq!(pair(new_code).status, 403);
    assert_eq!(pair(new_code).body["error"], "Too many requests");

    // The startup probe consumes one read from this source.
    for _ in 0..59 {
        assert_eq!(
            bridge
                .request("GET", "/api/health/live", host_headers(), "")
                .status,
            200
        );
    }
    let limited = bridge.request("GET", "/api/health/live", host_headers(), "");
    assert_eq!(limited.status, 429);
    assert_eq!(limited.body["error"], "Too many requests");
}

#[test]
fn stdin_credential_and_parent_watchdog() {
    let root = TempDir::new().unwrap();
    let output = Command::new(BIN)
        .env_clear()
        .env("HOME", root.path())
        .env("AICC_TOKEN_STDIN", "1")
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Missing bridge credential"));
    let mut process = Command::new(BIN)
        .env_clear()
        .env("HOME", root.path())
        .env("AICC_TOKEN_STDIN", "1")
        .stdin(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(process.stdin.take().unwrap(), "short").unwrap();
    assert!(!process.wait_with_output().unwrap().status.success());

    let mut parent = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let mut bridge = Bridge::start(root.path(), &[("AICC_PARENT_PID", parent.id().to_string())]);
    parent.kill().unwrap();
    parent.wait().unwrap();
    bridge.wait();
}

#[test]
fn concurrent_binary_startups_share_the_existing_or_repaired_host_id() {
    let root = TempDir::new().unwrap();
    fs::create_dir(root.path().join("data")).unwrap();
    fs::write(root.path().join("data/host_id"), "\n").unwrap();
    let ids: Vec<_> = thread::scope(|scope| {
        let bridges: Vec<_> = (0..8)
            .map(|_| {
                scope.spawn(|| {
                    let mut bridge = Bridge::start(root.path(), &[]);
                    let id = bridge
                        .request("GET", "/api/health/live", host_headers(), "")
                        .body["host_id"]
                        .clone();
                    bridge.shutdown();
                    id
                })
            })
            .collect();
        bridges
            .into_iter()
            .map(|bridge| bridge.join().unwrap())
            .collect()
    });
    let saved = fs::read_to_string(root.path().join("data/host_id")).unwrap();
    assert!(!saved.is_empty());
    assert!(ids.iter().all(|id| id == &saved));
}

#[test]
fn loopback_management_stays_available_with_full_header_slots() {
    let root = TempDir::new().unwrap();
    let mut bridge = Bridge::start(root.path(), &[]);
    let pending: Vec<_> = (0..32)
        .map(|_| {
            let mut connection = stream(bridge.port).unwrap();
            connection
                .write_all(b"GET /api/health/live HTTP/1.1\\r\\n")
                .unwrap();
            connection
        })
        .collect();
    let ready = bridge.request("GET", "/api/health/ready", host_headers(), "");
    assert_eq!(ready.status, 200);
    bridge.shutdown();
    drop(pending);
}

#[test]
fn missing_home_is_a_normal_startup_error() {
    let output = Command::new(BIN).env_clear().output().unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("home directory unavailable"));
}

#[test]
fn missing_certificates_keep_lan_and_discovery_closed() {
    let root = TempDir::new().unwrap();
    let lan = tcp_port();
    let udp = discovery_port();
    for host in ["0.0.0.0", "localhost"] {
        let mut bridge = Bridge::start(
            root.path(),
            &[
                ("EINK_HOST", host.into()),
                ("EINK_LAN_PORT", lan.to_string()),
                ("EINK_DISCOVERY", "1".into()),
                ("EINK_DISCOVERY_PORT", udp.to_string()),
            ],
        );
        let response = bridge.request("GET", "/api/health/live", host_headers(), "");
        assert_eq!(
            response.body["bind"],
            if host == "0.0.0.0" { "lan" } else { "loopback" }
        );
        assert_eq!(response.body["lan_serving"], false);
        assert!(response.body.get("https").is_none());
        assert!(stream(lan).is_err());
        let _unbound_udp = UdpSocket::bind(("0.0.0.0", udp)).unwrap();
        bridge.shutdown();
    }
}

fn worker_path() -> PathBuf {
    std::env::var_os("AICC_TEST_ACCOUNT_WORKER")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../account-worker/target/debug/aicc-account-worker")
        })
}

fn issue_certificate(root: &Path) -> Value {
    let mut worker = Command::new(worker_path())
        .env_clear()
        .env("HOME", root)
        .env("EINK_CERT_DIR", root.join("certs"))
        .env("AICC_ACCOUNT_DATA_DIR", root.join("accounts"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    writeln!(worker.stdin.take().unwrap(), "{}", json!({"jsonrpc":"2.0","id":1,"method":"tls.ensure","params":{"sans":["127.0.0.1","localhost"]}})).unwrap();
    let output = worker.wait_with_output().unwrap();
    assert!(output.status.success());
    let rpc: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(rpc["result"]["spki"].is_string(), "{rpc}");
    rpc["result"].clone()
}

fn openssl_spki(path: &Path) -> String {
    let public = Command::new("openssl")
        .args(["x509", "-pubkey", "-noout", "-in"])
        .arg(path)
        .output()
        .unwrap();
    assert!(
        public.status.success(),
        "{}",
        String::from_utf8_lossy(&public.stderr)
    );
    let mut pkey = Command::new("openssl")
        .args(["pkey", "-pubin", "-outform", "DER"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    pkey.stdin
        .take()
        .unwrap()
        .write_all(&public.stdout)
        .unwrap();
    let der = pkey.wait_with_output().unwrap();
    assert!(der.status.success());
    STANDARD.encode(Sha256::digest(der.stdout))
}

fn tls_stream(
    port: u16,
    ca: Option<&[u8]>,
    versions: &[&'static SupportedProtocolVersion],
    name: &'static str,
) -> io::Result<StreamOwned<ClientConnection, TcpStream>> {
    tls_on_stream(stream(port)?, ca, versions, name)
}

fn tls_on_stream(
    socket: TcpStream,
    ca: Option<&[u8]>,
    versions: &[&'static SupportedProtocolVersion],
    name: &'static str,
) -> io::Result<StreamOwned<ClientConnection, TcpStream>> {
    let mut roots = RootCertStore::empty();
    if let Some(pem) = ca {
        roots
            .add(CertificateDer::from_pem_slice(pem).unwrap())
            .unwrap();
    }
    let config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_protocol_versions(versions)
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connection =
        ClientConnection::new(Arc::new(config), ServerName::try_from(name).unwrap()).unwrap();
    let mut stream = StreamOwned::new(connection, socket);
    stream.conn.complete_io(&mut stream.sock)?;
    Ok(stream)
}

fn legacy_tls_refused(port: u16, flag: &str) {
    let output = Command::new("openssl")
        .args(["s_client", flag, "-connect", &format!("127.0.0.1:{port}")])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&output.stderr).to_ascii_lowercase();
    assert!(
        !output.status.success()
            && (error.contains("alert protocol version")
                || error.contains("alert handshake failure")),
        "{flag}: {error}"
    );
}

struct Mock {
    addr: String,
    seen: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    task: Option<thread::JoinHandle<()>>,
}

impl Mock {
    fn start(mode: u16) -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        listener.set_nonblocking(true).unwrap();
        let addr = format!("http://{}", listener.local_addr().unwrap());
        let stop = Arc::new(AtomicBool::new(false));
        let seen = Arc::new(Mutex::new(Vec::new()));
        let shared = Arc::clone(&stop);
        let log = Arc::clone(&seen);
        let fixture = include_str!("../../tests/fixtures/magpie_quotas.json");
        let task = thread::spawn(move || {
            while !shared.load(Ordering::Relaxed) {
                let Ok((mut client, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                // BSD accept may inherit the listener's nonblocking mode.
                client.set_nonblocking(false).unwrap();
                client.set_read_timeout(Some(TIMEOUT)).unwrap();
                client.set_write_timeout(Some(TIMEOUT)).unwrap();
                let mut header = Vec::new();
                let mut read = [0; 256];
                while !header.ends_with(b"\r\n\r\n") {
                    let count = client.read(&mut read).unwrap();
                    if count == 0 {
                        break;
                    }
                    header.extend_from_slice(&read[..count]);
                }
                let text = String::from_utf8_lossy(&header);
                let first = text.lines().next().unwrap_or_default();
                log.lock().unwrap().push(first.to_owned());
                let (status, extra, body) = match (mode, first.starts_with("POST")) {
                    (302, _) => (302, "Location: /unexpected\r\n", "redirect private-secret"),
                    (500, _) | (503, true) => (500, "", "private-secret@example.invalid"),
                    _ => (200, "", fixture),
                };
                write!(client, "HTTP/1.1 {status} Response\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            }
        });
        Self {
            addr,
            seen,
            stop,
            task: Some(task),
        }
    }
}

impl Drop for Mock {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(task) = self.task.take() {
            let result = task.join();
            if !thread::panicking() {
                result.expect("mock Magpie server thread panicked");
            }
        }
    }
}

fn discovery_port() -> u16 {
    UdpSocket::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

#[test]
#[ignore = "build aicc-account-worker and run this test with --ignored"]
fn worker_certificate_lan_tls_udp_and_magpie_interoperate() {
    let root = TempDir::new().unwrap();
    let certs = root.path().join("certs");
    let worker = issue_certificate(root.path());
    let ca = fs::read(certs.join("current/ca.pem")).unwrap();
    let pin = openssl_spki(&certs.join("current/ca.pem"));
    assert_eq!(worker["spki"], pin);
    let server_key = certs.join("current/server.key");
    fs::set_permissions(&server_key, fs::Permissions::from_mode(0o644)).unwrap();

    let standard = std::env::var_os("AICC_CONTRACT_STANDARD_PORTS").is_some();
    let lan_port = if standard { 8767 } else { tcp_port() };
    let udp_port = if standard { 8766 } else { discovery_port() };
    let mock = Mock::start(200);
    let settings = [
        ("EINK_HOST", "0.0.0.0".into()),
        ("EINK_LAN_PORT", lan_port.to_string()),
        ("EINK_DISCOVERY", "1".into()),
        ("EINK_DISCOVERY_PORT", udp_port.to_string()),
        ("AICC_MAGPIE_URL", mock.addr.clone()),
        ("http_proxy", "http://127.0.0.1:1".into()),
    ];
    eprintln!("contract ports: HTTPS {lan_port}, UDP {udp_port}");
    let mut bridge = Bridge::start(root.path(), &settings);
    let live = bridge
        .request("GET", "/api/health/live", host_headers(), "")
        .body;
    assert_eq!(live["bind"], "lan");
    assert_eq!(live["lan_serving"], true);
    assert_eq!(live["https"]["port"], lan_port);
    assert_eq!(live["https"]["spki"], pin);
    assert_eq!(live["https"]["generation"], worker["generation"]);
    assert_eq!(live["https"]["not_after"], worker["notAfter"]);
    assert_eq!(
        fs::metadata(server_key).unwrap().permissions().mode() & 0o777,
        0o600
    );

    let pending_tls: Vec<_> = (0..8).map(|_| stream(lan_port).unwrap()).collect();
    assert!(
        tls_stream(lan_port, Some(&ca), &[&rustls::version::TLS13], "127.0.0.1").is_err(),
        "ninth TLS connection from one source was accepted"
    );
    // Select the host's non-loopback IPv4 address without sending any traffic.
    let route = UdpSocket::bind(("0.0.0.0", 0)).unwrap();
    route.connect(("192.0.2.1", 9)).unwrap();
    let std::net::IpAddr::V4(local_ipv4) = route.local_addr().unwrap().ip() else {
        panic!("expected an IPv4 source");
    };
    assert!(!local_ipv4.is_loopback());
    let other_source = stream_to((local_ipv4, lan_port)).unwrap();
    assert_eq!(other_source.local_addr().unwrap().ip(), local_ipv4);
    let other_tls = tls_on_stream(
        other_source,
        Some(&ca),
        &[&rustls::version::TLS13],
        "127.0.0.1",
    )
    .unwrap();
    assert_eq!(
        request(other_tls, "GET", "/api/health/live", host_headers(), "")
            .unwrap()
            .status,
        200
    );
    assert_eq!(
        bridge
            .request("GET", "/api/health/ready", host_headers(), "")
            .status,
        200
    );
    drop(pending_tls);
    until(|| tls_stream(lan_port, Some(&ca), &[&rustls::version::TLS13], "127.0.0.1").is_ok());
    eprintln!(
        "LAN per-source limit preserves another source's HTTPS access and loopback readiness"
    );

    let stalled = stream(lan_port).unwrap();
    let start = Instant::now();
    let both = tls_stream(
        lan_port,
        Some(&ca),
        &[&rustls::version::TLS12, &rustls::version::TLS13],
        "127.0.0.1",
    )
    .unwrap();
    assert_eq!(
        both.conn.protocol_version(),
        Some(rustls::ProtocolVersion::TLSv1_3)
    );
    let v12 = tls_stream(lan_port, Some(&ca), &[&rustls::version::TLS12], "localhost").unwrap();
    assert_eq!(
        v12.conn.protocol_version(),
        Some(rustls::ProtocolVersion::TLSv1_2)
    );
    assert!(
        start.elapsed() < TIMEOUT,
        "stalled TCP connection blocked TLS"
    );
    let tls = || tls_stream(lan_port, Some(&ca), &[&rustls::version::TLS13], "127.0.0.1").unwrap();
    legacy_tls_refused(lan_port, "-tls1");
    legacy_tls_refused(lan_port, "-tls1_1");
    assert!(tls_stream(lan_port, None, &[&rustls::version::TLS13], "127.0.0.1").is_err());
    assert!(tls_stream(
        lan_port,
        Some(&ca),
        &[&rustls::version::TLS13],
        "wrong.invalid"
    )
    .is_err());
    assert!(request(
        stream(lan_port).unwrap(),
        "GET",
        "/api/health/live",
        host_headers(),
        ""
    )
    .is_err());
    eprintln!("TLS 1.3 preferred, TLS 1.2 served, TLS 1.0/1.1, plaintext, wrong hostname and unknown CA refused");

    let discovery = UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    discovery.set_read_timeout(Some(TIMEOUT)).unwrap();
    discovery
        .send_to(b"AI_EINK_DISCOVER", ("127.0.0.1", udp_port))
        .unwrap();
    let mut packet = [0; 512];
    let size = discovery.recv(&mut packet).unwrap();
    assert!(size < packet.len());
    let payload: Value = serde_json::from_slice(&packet[..size]).unwrap();
    for key in [
        "protocol",
        "protocol_version",
        "host_id",
        "hostname",
        "platform",
        "version",
    ] {
        assert_eq!(payload[key], live[key]);
    }
    assert_eq!(payload["name"], "AICC Companion");
    assert_eq!(payload["port"], lan_port);
    assert_eq!(
        payload["https"],
        json!({"port":lan_port,"protocol_version":2,"spki":pin})
    );
    assert!(!String::from_utf8_lossy(&packet[..size]).contains(TOKEN));
    eprintln!("UDP discovery {size} bytes, Android fields and independent OpenSSL root SPKI match");

    assert_eq!(
        request(both, "GET", "/api/health/live", host_headers(), "")
            .unwrap()
            .body,
        live
    );
    assert_eq!(
        request(v12, "GET", "/api/status", host_headers(), "")
            .unwrap()
            .status,
        401
    );
    for path in ["/api/health/ready", "/api/pair", "/api/accounts", "/"] {
        let reply = request(tls(), "GET", path, host_headers(), "").unwrap();
        assert_eq!(
            (reply.status, reply.body["error"].as_str()),
            (403, Some("Not available over LAN"))
        );
    }
    for path in [
        "/api/pairing",
        "/api/shutdown",
        "/api/accounts",
        "/api/refresh",
    ] {
        let reply = request(tls(), "POST", path, host_headers(), "").unwrap();
        assert_eq!(
            (reply.status, reply.body["error"].as_str()),
            (403, Some("Read-only bridge"))
        );
    }

    let code = bridge
        .request("POST", "/api/pairing", host_headers(), "")
        .body["code"]
        .clone();
    let body = json!({"code": code}).to_string();
    let paired = request(tls(), "POST", "/api/pair", host_headers(), &body).unwrap();
    assert_eq!(paired.status, 200);
    assert_eq!(
        paired.body,
        json!({"token":TOKEN,"host_id":live["host_id"],"protocol_version":2,"spki":pin,
        "ca_pem":std::str::from_utf8(&ca).unwrap(),"generation":worker["generation"]})
    );
    assert_eq!(
        request(tls(), "POST", "/api/pair", host_headers(), &body)
            .unwrap()
            .status,
        403
    );
    let cache = root.path().join("data/magpie_last_success.json");
    until(|| cache.is_file());
    assert_eq!(
        fs::metadata(&cache).unwrap().permissions().mode() & 0o777,
        0o600
    );
    let saved = fs::read_to_string(&cache).unwrap();
    assert!(!saved.contains('@') && !saved.contains("invalid_grant"));
    let snapshot = request(tls(), "GET", "/api/status", &authorization(), "").unwrap();
    let old = request(tls(), "GET", "/api/status?format=2", &authorization(), "").unwrap();
    assert_eq!(snapshot.body["schema_version"], 3);
    assert_eq!(old.body["codex"]["accounts"].as_array().unwrap().len(), 2);
    assert!(old.headers.contains("x-aicc-schema: 2"));
    assert!(!snapshot.body["accounts"].as_array().unwrap().is_empty());
    assert_eq!(
        mock.seen.lock().unwrap().as_slice(),
        ["POST /v1/magpie/quotas/refresh HTTP/1.1"]
    );
    let start = Instant::now();
    bridge.shutdown();
    assert!(
        start.elapsed() < TIMEOUT,
        "stalled handshake blocked shutdown"
    );
    drop(stalled);
    assert!(stream(lan_port).is_err());
    let _closed = UdpSocket::bind(("0.0.0.0", udp_port)).unwrap();
    drop(mock);

    let failure = Mock::start(500);
    let mut fallback = Bridge::start(root.path(), &[("AICC_MAGPIE_URL", failure.addr.clone())]);
    until(|| failure.seen.lock().unwrap().len() == 2);
    let cached = fallback
        .request("GET", "/api/status", &authorization(), "")
        .body;
    assert_eq!(cached["state"], "Cached");
    assert!(cached["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .all(|card| card["stale"] == true));
    assert_eq!(cached["providers"], snapshot.body["providers"]);
    assert!(!cached.to_string().contains("private-secret"));
    assert_eq!(fs::read_to_string(cache).unwrap(), saved);
    fallback.shutdown();
    eprintln!("LAN isolation and pairing, schemas 2/3, private normalized cache, fallback and graceful shutdown verified");

    // Flatten the public chain and leaf key to exercise pre-generation installations.
    for name in ["ca.pem", "server.pem", "server.key", "identity.json"] {
        fs::copy(certs.join("current").join(name), certs.join(name)).unwrap();
    }
    fs::remove_file(certs.join("current")).unwrap();
    let mut flat = Bridge::start(root.path(), &settings[..2]);
    assert_eq!(
        flat.request("GET", "/api/health/live", host_headers(), "")
            .body["lan_serving"],
        true
    );
    flat.shutdown();
    let current = certs.join("current");
    fs::create_dir(&current).unwrap();
    for name in ["ca.pem", "server.pem", "server.key", "identity.json"] {
        fs::rename(certs.join(name), current.join(name)).unwrap();
    }
    let mut directory = Bridge::start(root.path(), &settings[..2]);
    assert_eq!(
        directory
            .request("GET", "/api/health/live", host_headers(), "")
            .body["lan_serving"],
        true
    );
    directory.shutdown();

    for malformed in [
        "short".to_owned(),
        "!".repeat(43) + "=",
        STANDARD.encode([0; 32]),
    ] {
        let mut identity = worker.clone();
        identity["spki"] = json!(malformed);
        fs::write(current.join("identity.json"), identity.to_string()).unwrap();
        let mut closed = Bridge::start(root.path(), &settings[..2]);
        let live = closed
            .request("GET", "/api/health/live", host_headers(), "")
            .body;
        assert_eq!(live["bind"], "lan");
        assert_eq!(live["lan_serving"], false);
        assert!(stream(lan_port).is_err());
        closed.shutdown();
    }
}

#[test]
fn magpie_refresh_failure_uses_kept_read_without_following_redirects() {
    let root = TempDir::new().unwrap();
    let mock = Mock::start(503);
    let mut bridge = Bridge::start(root.path(), &[("AICC_MAGPIE_URL", mock.addr.clone())]);
    let cache = root.path().join("data/magpie_last_success.json");
    until(|| cache.is_file());
    assert_eq!(
        mock.seen.lock().unwrap().as_slice(),
        [
            "POST /v1/magpie/quotas/refresh HTTP/1.1",
            "GET /v1/magpie/quotas?kept=1 HTTP/1.1"
        ]
    );
    bridge.shutdown();

    let redirect = Mock::start(302);
    let mut bridge = Bridge::start(root.path(), &[("AICC_MAGPIE_URL", redirect.addr.clone())]);
    until(|| redirect.seen.lock().unwrap().len() >= 2);
    assert_eq!(
        redirect.seen.lock().unwrap().as_slice(),
        [
            "POST /v1/magpie/quotas/refresh HTTP/1.1",
            "GET /v1/magpie/quotas?kept=1 HTTP/1.1"
        ]
    );
    bridge.shutdown();
}
