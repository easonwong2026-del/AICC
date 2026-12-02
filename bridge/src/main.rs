mod api;
mod magpie;
mod storage;
mod tls;

use api::State;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioIo, TokioTimer};
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::convert::Infallible;
use std::env;
use std::io::{self, BufRead, Read};
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::{TcpListener, TcpSocket, UdpSocket};
use tokio::signal::unix::{signal, SignalKind};
use tokio::sync::watch;
use tokio::task::{AbortHandle, JoinSet};
use tokio::time::{sleep, timeout};
use tokio_rustls::TlsAcceptor;

const VERSION: &str = include_str!("../../VERSION");
const CONNECTION_TIMEOUT: Duration = Duration::from_secs(10);
const LAN_CONNECTIONS: usize = 128;
const LAN_CONNECTIONS_PER_IP: usize = 8;
const LOOPBACK_CONNECTIONS: usize = 32;

fn enabled(key: &str) -> bool {
    env::var(key).as_deref() == Ok("1")
}

fn port(key: &str, default: u16) -> io::Result<u16> {
    match env::var(key) {
        Ok(value) => value
            .trim()
            .parse()
            .map_err(|_| io::Error::other(format!("invalid {key}"))),
        Err(env::VarError::NotPresent) => Ok(default),
        Err(error) => Err(io::Error::other(error)),
    }
}

fn token() -> io::Result<String> {
    if enabled("AICC_TOKEN_STDIN") {
        let mut supplied = String::new();
        io::stdin().lock().take(1025).read_line(&mut supplied)?;
        let token = supplied.trim();
        if supplied.len() > 1024 || token.chars().count() < 32 {
            return Err(io::Error::other("Missing bridge credential"));
        }
        return Ok(token.to_owned());
    }
    let mut bytes = [0; 32];
    tls::provider()
        .secure_random
        .fill(&mut bytes)
        .map_err(|_| io::Error::other("random source unavailable"))?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

fn bind(ip: Ipv4Addr, port: u16) -> io::Result<TcpListener> {
    let socket = TcpSocket::new_v4()?;
    socket.set_reuseaddr(true)?;
    socket.bind((ip, port).into())?;
    socket.listen(128)
}

fn hostname() -> String {
    let mut buffer = [0; 256];
    // gethostname writes at most the supplied length. Reserve a NUL ourselves.
    let result = unsafe { libc::gethostname(buffer.as_mut_ptr().cast(), buffer.len() - 1) };
    if result != 0 {
        return String::new();
    }
    let end = buffer.iter().position(|&a| a == 0).unwrap_or(buffer.len());
    String::from_utf8_lossy(&buffer[..end]).into()
}

fn discovery_payload(live: &Value) -> Vec<u8> {
    let https = &live["https"];
    let mut payload = json!({
        "name": "AICC Companion", "port": https["port"], "protocol": live["protocol"],
        "protocol_version": live["protocol_version"], "host_id": live["host_id"],
        "hostname": live["hostname"], "platform": live["platform"], "version": live["version"],
        "https": {"port": https["port"], "protocol_version": https["protocol_version"], "spki": https["spki"]}
    });
    let mut name = live["hostname"].as_str().unwrap_or_default().to_owned();
    loop {
        payload["hostname"] = json!(name);
        let bytes = payload.to_string().into_bytes();
        if bytes.len() < 512 {
            return bytes;
        }
        if name.pop().is_none() {
            return Vec::new();
        }
    }
}

async fn discover(port: u16, live: &Value) -> io::Result<()> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).await?;
    let response = discovery_payload(live);
    let mut bytes = [0; 512];
    loop {
        let (count, peer) = socket.recv_from(&mut bytes).await?;
        if !response.is_empty()
            && count < bytes.len()
            && bytes[..count].trim_ascii() == b"AI_EINK_DISCOVER"
        {
            let _ = socket.send_to(&response, peer).await;
        }
    }
}

async fn stop_requested(receiver: &mut watch::Receiver<bool>) {
    let _ = receiver.wait_for(|stop| *stop).await;
}

async fn serve_http(
    stream: impl AsyncRead + AsyncWrite + Unpin,
    peer: SocketAddr,
    state: Arc<State>,
    lan: bool,
    mut shutdown: watch::Receiver<bool>,
) {
    let mut builder = http1::Builder::new();
    builder
        .keep_alive(false)
        .timer(TokioTimer::new())
        .header_read_timeout(CONNECTION_TIMEOUT)
        .max_buf_size(16 * 1024);
    let connection = builder.serve_connection(
        TokioIo::new(stream),
        service_fn(move |request| {
            let state = Arc::clone(&state);
            async move { Ok::<_, Infallible>(state.handle(request, peer, lan).await) }
        }),
    );
    tokio::pin!(connection);
    tokio::select! {
        _ = &mut connection => {}
        _ = stop_requested(&mut shutdown) => {
            connection.as_mut().graceful_shutdown();
            let _ = timeout(Duration::from_secs(1), connection).await;
        }
    }
}

async fn accept(listener: TcpListener, tls: Option<TlsAcceptor>, state: Arc<State>) {
    let mut connections = JoinSet::new();
    let mut active: VecDeque<(AbortHandle, IpAddr)> = VecDeque::new();
    let mut shutdown = state.shutdown.subscribe();
    loop {
        tokio::select! {
            biased;
            _ = stop_requested(&mut shutdown) => break,
            Some(completed) = connections.join_next_with_id(), if !connections.is_empty() => {
                let id = match completed {
                    Ok((id, ())) => id,
                    Err(error) => error.id(),
                };
                active.retain(|(task, _)| task.id() != id);
            }
            accepted = listener.accept() => {
                let (stream, peer) = match accepted {
                    Ok(connection) => connection,
                    Err(_) => {
                        sleep(Duration::from_millis(100)).await;
                        continue;
                    }
                };
                let source = peer.ip();
                if tls.is_some() {
                    let from_source = active.iter().filter(|(_, ip)| *ip == source).count();
                    if active.len() >= LAN_CONNECTIONS || from_source >= LAN_CONNECTIONS_PER_IP {
                        continue;
                    }
                } else if active.len() >= LOOPBACK_CONNECTIONS {
                    // Local management calls must get a slot even when older clients stall.
                    if let Some((oldest, _)) = active.pop_front() {
                        oldest.abort();
                    }
                }
                let tls = tls.clone();
                let state = Arc::clone(&state);
                let mut shutdown = shutdown.clone();
                let task = connections.spawn(async move {
                    match tls {
                        Some(acceptor) => {
                            let handshake = timeout(CONNECTION_TIMEOUT, acceptor.accept(stream));
                            tokio::select! {
                                result = handshake => {
                                    if let Ok(Ok(stream)) = result {
                                        serve_http(stream, peer, state, true, shutdown).await;
                                    }
                                }
                                _ = stop_requested(&mut shutdown) => {}
                            }
                        }
                        None => serve_http(stream, peer, state, false, shutdown).await,
                    }
                });
                active.push_back((task, source));
            }
        }
    }
    drop(listener);
    let _ = timeout(Duration::from_secs(2), async {
        while connections.join_next().await.is_some() {}
    })
    .await;
}

async fn poll(gateway: Option<SocketAddr>, data: &Path, state: &State) {
    let Some(gateway) = gateway else {
        eprintln!("[magpie] address must be local HTTP with a port");
        return std::future::pending().await;
    };
    loop {
        let snapshot = magpie::collect(gateway, data, true, None)
            .await
            .unwrap_or_else(|| {
                eprintln!("[magpie] quota report unavailable, serving cache");
                magpie::load_cache(data).unwrap_or_else(magpie::empty_snapshot)
            });
        *state.snapshot.lock().expect("snapshot lock") = snapshot;
        sleep(Duration::from_secs(magpie::REFRESH_SECONDS)).await;
    }
}

async fn watch_parent(parent: Option<libc::pid_t>) {
    let Some(parent) = parent else {
        return std::future::pending().await;
    };
    loop {
        sleep(Duration::from_secs(3)).await;
        // Signal zero checks existence without delivering a signal to the parent.
        if unsafe { libc::kill(parent, 0) } != 0
            && io::Error::last_os_error().raw_os_error() == Some(libc::ESRCH)
        {
            return;
        }
    }
}

async fn run() -> io::Result<()> {
    let started_at = magpie::now();
    let token = token()?;
    let parent = env::var("AICC_PARENT_PID")
        .ok()
        .filter(|value| !value.is_empty())
        .map(|value| {
            value
                .trim()
                .parse::<libc::pid_t>()
                .ok()
                .filter(|&pid| pid > 0)
                .ok_or_else(|| io::Error::other("invalid AICC_PARENT_PID"))
        })
        .transpose()?;
    let support = storage::application_support()?;
    let data = storage::data_root(
        env::var_os("EINK_DATA_DIR")
            .filter(|value| !value.is_empty())
            .as_deref()
            .map(Path::new),
        &env::current_exe()?,
        &support,
    )?;
    let host_id = storage::host_id(&data)?;
    let gateway = match env::var("AICC_MAGPIE_URL") {
        Ok(url) => magpie::gateway(&url),
        Err(env::VarError::NotPresent) => magpie::gateway("http://127.0.0.1:3425"),
        Err(_) => None,
    };

    let loopback = bind(Ipv4Addr::LOCALHOST, port("EINK_PORT", 8765)?)?;
    let requested_lan = env::var("EINK_HOST").as_deref() == Ok("0.0.0.0");
    let cert_dir = env::var("EINK_CERT_DIR")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .map(|value| PathBuf::from(value.trim()))
        .unwrap_or_else(|| support.join("certs"));
    let material = tls::load(&cert_dir);
    let lan = if requested_lan {
        match material
            .as_ref()
            .map_err(|error| io::Error::other(error.to_string()))
            .and_then(|_| bind(Ipv4Addr::UNSPECIFIED, port("EINK_LAN_PORT", 8767)?))
        {
            Ok(listener) => Some(listener),
            Err(error) => {
                eprintln!("[bridge] LAN TLS unavailable, serving loopback: {error}");
                None
            }
        }
    } else {
        None
    };

    let mut live = json!({"protocol": "aicc", "companion": true, "version": VERSION.trim(),
        "host_id": host_id, "server_instance_id": uuid::Uuid::new_v4().to_string(),
        "hostname": hostname(), "platform": if cfg!(target_os = "macos") { "macOS" } else { "Linux" },
        "bind": if requested_lan { "lan" } else { "loopback" }, "lan_serving": lan.is_some(),
        "protocol_version": tls::PROTOCOL_VERSION, "status_schema": magpie::SCHEMA,
        "ok": true, "status": "live", "pairing_required": true, "pid": std::process::id(),
        "ppid": unsafe { libc::getppid() }, "started_at": started_at});
    if let Ok(build) = env::var("AICC_BUILD") {
        if !build.is_empty() {
            live["build"] = json!(build);
        }
    }
    let identity = material.ok();
    if let (Some(listener), Some(identity)) = (&lan, &identity) {
        live["https"] = identity.summary(listener.local_addr()?.port());
    }

    let (stop, mut shutdown) = watch::channel(false);
    let initial = magpie::load_cache(&data).unwrap_or_else(magpie::empty_snapshot);
    let state = Arc::new(State::new(
        live,
        initial,
        stop,
        token,
        identity.as_ref(),
        enabled("EINK_ACCESS_LOG"),
    ));
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut listeners = JoinSet::new();
    println!(
        "[bridge] loopback HTTP port {}",
        loopback.local_addr()?.port()
    );
    let discovery = lan.is_some() && enabled("EINK_DISCOVERY");
    listeners.spawn(accept(loopback, None, Arc::clone(&state)));
    if let (Some(listener), Some(identity)) = (lan, identity) {
        listeners.spawn(accept(
            listener,
            Some(TlsAcceptor::from(identity.config)),
            Arc::clone(&state),
        ));
    }
    let discovery = async {
        if discovery {
            match port("EINK_DISCOVERY_PORT", 8766) {
                Ok(port) => {
                    if let Err(error) = discover(port, &state.live).await {
                        eprintln!("[bridge] discovery unavailable: {error}");
                    }
                }
                Err(error) => eprintln!("[bridge] discovery unavailable: {error}"),
            }
        }
        std::future::pending::<()>().await;
    };
    tokio::select! {
        _ = stop_requested(&mut shutdown) => {}
        _ = interrupt.recv() => {}
        _ = terminate.recv() => {}
        _ = watch_parent(parent) => {}
        _ = poll(gateway, &data, &state) => {}
        _ = discovery => {}
    }
    state.shutdown.send_replace(true);
    while listeners.join_next().await.is_some() {}
    Ok(())
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let result = match env::args().nth(1).as_deref() {
        Some("--version") => {
            println!(
                "aicc-bridge {} protocol {}",
                VERSION.trim(),
                tls::PROTOCOL_VERSION
            );
            Ok(())
        }
        Some("--self-test") => tls::self_test().map_err(io::Error::other).and_then(|_| {
            if magpie::gateway("http://127.0.0.1:3425").is_none() {
                return Err(io::Error::other("local gateway self-test failed"));
            }
            println!(
                "aicc-bridge protocol {} self-test passed (TLS 1.3 / TLS 1.2)",
                tls::PROTOCOL_VERSION
            );
            Ok(())
        }),
        Some(_) => Err(io::Error::other(
            "usage: aicc-bridge [--version|--self-test]",
        )),
        None => run().await,
    };
    if let Err(error) = result {
        eprintln!("[bridge] {error}");
        std::process::exit(1);
    }
}
