use crate::{magpie, tls};
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::{Bytes, Incoming};
use hyper::header::{self, HeaderValue};
use hyper::http::uri::Authority;
use hyper::{Method, Request, Response, StatusCode};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use subtle::ConstantTimeEq;
use tokio::sync::watch;
use tokio::time::timeout;

const PAIR_WINDOW: Duration = Duration::from_secs(120);
const RATE_WINDOW: Duration = Duration::from_secs(60);
const MAX_ENTRIES: usize = 512;

type Reply = Response<Full<Bytes>>;

#[derive(Clone, Copy)]
struct Window {
    opened: Instant,
    count: u16,
}

struct Windows<K> {
    entries: HashMap<K, Window>,
    order: VecDeque<K>,
}

impl<K: Copy + Eq + std::hash::Hash> Windows<K> {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn touch(&mut self, key: K, now: Instant, duration: Duration) -> &mut u16 {
        if let Some(index) = self.order.iter().position(|&old| old == key) {
            self.order.remove(index);
        } else if self.order.len() == MAX_ENTRIES {
            let oldest = self.order.pop_front().expect("filled LRU");
            self.entries.remove(&oldest);
        }
        self.order.push_back(key);
        let window = self.entries.entry(key).or_insert(Window {
            opened: now,
            count: 0,
        });
        if now.duration_since(window.opened) >= duration {
            *window = Window {
                opened: now,
                count: 0,
            };
        }
        &mut window.count
    }

    fn forget(&mut self, key: K) {
        self.entries.remove(&key);
        self.order.retain(|&old| old != key);
    }
}

struct Pairing {
    code: Option<([u8; 8], Instant)>,
    failures: Windows<IpAddr>,
}

impl Pairing {
    fn create(&mut self) -> Option<String> {
        let random = tls::provider().secure_random;
        let mut bytes = [0; 4];
        let limit = u32::MAX - u32::MAX % 100_000_000;
        let number = loop {
            random.fill(&mut bytes).ok()?;
            let number = u32::from_ne_bytes(bytes);
            if number < limit {
                break number % 100_000_000;
            }
        };
        let code = format!("{number:08}");
        self.code = Some((
            code.as_bytes().try_into().expect("eight digits"),
            Instant::now() + PAIR_WINDOW,
        ));
        self.failures = Windows::new();
        Some(code)
    }

    fn attempt(
        &mut self,
        ip: IpAddr,
        code: &[u8],
        now: Instant,
    ) -> Result<(), (StatusCode, &'static str)> {
        let failures = self.failures.touch(ip, now, PAIR_WINDOW);
        if *failures >= 5 {
            return Err((
                StatusCode::TOO_MANY_REQUESTS,
                "Too many attempts, wait a moment",
            ));
        }
        if self
            .code
            .is_some_and(|(expected, until)| now < until && bool::from(expected.ct_eq(code)))
        {
            self.code = None;
            self.failures.forget(ip);
            Ok(())
        } else {
            *failures += 1;
            Err((StatusCode::FORBIDDEN, "Pairing code expired or incorrect"))
        }
    }
}

pub struct State {
    pub live: Value,
    pub snapshot: Mutex<Value>,
    pub shutdown: watch::Sender<bool>,
    token: String,
    authorization: [u8; 32],
    pair_response: Value,
    pairing: Mutex<Pairing>,
    rates: Mutex<Windows<(IpAddr, bool)>>,
    access_log: bool,
}

impl State {
    pub fn new(
        live: Value,
        snapshot: Value,
        shutdown: watch::Sender<bool>,
        token: String,
        identity: Option<&tls::Identity>,
        access_log: bool,
    ) -> Self {
        let authorization = Sha256::digest(format!("Bearer {token}")).into();
        let mut pair_response =
            json!({"host_id": live["host_id"], "protocol_version": tls::PROTOCOL_VERSION});
        if let Some(identity) = identity {
            pair_response["ca_pem"] = json!(identity.ca_pem);
            pair_response["spki"] = identity.metadata["spki"].clone();
            pair_response["generation"] = identity.metadata["generation"].clone();
        }
        Self {
            live,
            snapshot: Mutex::new(snapshot),
            shutdown,
            token,
            authorization,
            pair_response,
            pairing: Mutex::new(Pairing {
                code: None,
                failures: Windows::new(),
            }),
            rates: Mutex::new(Windows::new()),
            access_log,
        }
    }

    pub async fn handle(&self, request: Request<Incoming>, peer: SocketAddr, lan: bool) -> Reply {
        let reply = self.route(request, peer.ip(), lan).await;
        if self.access_log {
            eprintln!(
                "[bridge] {} {}",
                if lan { "LAN" } else { "loopback" },
                reply.status().as_u16()
            );
        }
        reply
    }

    async fn route(&self, request: Request<Incoming>, ip: IpAddr, lan: bool) -> Reply {
        let method = request.method();
        let post = method == Method::POST;
        let get = method == Method::GET;
        if post || get {
            let mut rates = self.rates.lock().expect("rate lock");
            let count = rates.touch((ip, post), Instant::now(), RATE_WINDOW);
            *count = count.saturating_add(1);
            if *count > if post { 10 } else { 60 } {
                return error(StatusCode::TOO_MANY_REQUESTS, "Too many requests");
            }
        }
        match (method, request.uri().path()) {
            (&Method::GET, "/api/health/live") => respond(StatusCode::OK, &self.live),
            (&Method::GET, "/api/status") => self.status(&request),
            (&Method::POST, "/api/pair") => self.pair(request, ip).await,
            _ if lan => error(
                StatusCode::FORBIDDEN,
                if get {
                    "Not available over LAN"
                } else {
                    "Read-only bridge"
                },
            ),
            (&Method::GET, "/api/health/ready") if local_request(&request, ip) => {
                respond(StatusCode::OK, &json!({"ok": true, "status": "ready"}))
            }
            (&Method::POST, "/api/shutdown") if local_request(&request, ip) => {
                self.shutdown.send_replace(true);
                respond(
                    StatusCode::OK,
                    &json!({"ok": true, "pid": std::process::id()}),
                )
            }
            (&Method::POST, "/api/pairing") if local_request(&request, ip) => {
                match self.pairing.lock().expect("pairing lock").create() {
                    Some(code) => respond(
                        StatusCode::OK,
                        &json!({"code": code, "expires_seconds": 120}),
                    ),
                    None => error(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        "Could not generate pairing code",
                    ),
                }
            }
            _ if get => error(StatusCode::NOT_FOUND, "Not found"),
            _ if post => error(StatusCode::FORBIDDEN, "Read-only bridge"),
            _ => error(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed"),
        }
    }

    fn status(&self, request: &Request<Incoming>) -> Reply {
        let supplied = request
            .headers()
            .get(header::AUTHORIZATION)
            .map_or(&[][..], HeaderValue::as_bytes);
        let actual: [u8; 32] = Sha256::digest(supplied).into();
        if !bool::from(self.authorization.ct_eq(&actual)) {
            return error(
                StatusCode::UNAUTHORIZED,
                "Pair this device in AICC settings",
            );
        }
        let query = request.uri().query().and_then(|query| {
            form_urlencoded::parse(query.as_bytes())
                .find(|(key, value)| key == "format" && !value.is_empty())
                .and_then(|(_, value)| parse_schema(&value))
        });
        let schema = query
            .or_else(|| {
                request
                    .headers()
                    .get("X-AICC-Schema")
                    .and_then(|value| parse_schema(value.to_str().ok()?))
            })
            .unwrap_or(magpie::SCHEMA);
        let mut snapshot = self.snapshot.lock().expect("snapshot lock").clone();
        let now = magpie::now();
        magpie::age_accounts(&mut snapshot, now);
        let payload = if schema == 2 {
            magpie::legacy_view(&snapshot, now)
        } else {
            snapshot["fetched_at"] = json!(now);
            snapshot
        };
        let mut response = respond(StatusCode::OK, &payload);
        response.headers_mut().insert(
            "X-AICC-Schema",
            HeaderValue::from_static(if schema == 2 { "2" } else { "3" }),
        );
        response
    }

    async fn pair(&self, request: Request<Incoming>, ip: IpAddr) -> Reply {
        let invalid = || error(StatusCode::BAD_REQUEST, "Invalid pairing code");
        let headers = request.headers();
        let length = headers
            .get(header::CONTENT_LENGTH)
            .and_then(|raw| raw.to_str().ok())
            .and_then(|text| text.parse::<usize>().ok());
        let Some(length @ 1..=256) = length else {
            return invalid();
        };
        if headers.contains_key(header::TRANSFER_ENCODING) {
            return invalid();
        }
        let Ok(Ok(body)) = timeout(
            Duration::from_secs(10),
            Limited::new(request.into_body(), length).collect(),
        )
        .await
        else {
            return invalid();
        };
        let bytes = body.to_bytes();
        if bytes.len() != length {
            return invalid();
        }
        let Ok(payload) = serde_json::from_slice::<Value>(&bytes) else {
            return invalid();
        };
        let Some(code) = payload["code"]
            .as_str()
            .filter(|code| code.len() == 8 && code.bytes().all(|b| b.is_ascii_digit()))
        else {
            return invalid();
        };

        if let Err((status, message)) =
            self.pairing
                .lock()
                .expect("pairing lock")
                .attempt(ip, code.as_bytes(), Instant::now())
        {
            return error(status, message);
        }
        let mut payload = self.pair_response.clone();
        payload["token"] = json!(self.token);
        respond(StatusCode::OK, &payload)
    }
}

fn parse_schema(value: &str) -> Option<u8> {
    match value {
        "2" => Some(2),
        "3" => Some(3),
        _ => None,
    }
}

fn local_request<T>(request: &Request<T>, peer: IpAddr) -> bool {
    if peer != IpAddr::V4(Ipv4Addr::LOCALHOST) && peer != IpAddr::V6(Ipv6Addr::LOCALHOST) {
        return false;
    }
    if request.headers().contains_key(header::ORIGIN) || request.uri().authority().is_some() {
        return false;
    }
    let mut host_headers = request.headers().get_all(header::HOST).iter();
    let Some(host) = host_headers.next() else {
        return false;
    };
    if host_headers.next().is_some() {
        return false;
    }
    host.to_str()
        .ok()
        .and_then(|value| value.parse::<Authority>().ok())
        .is_some_and(|authority| {
            matches!(
                authority.host().to_ascii_lowercase().as_str(),
                "127.0.0.1" | "localhost" | "[::1]"
            ) && !authority.as_str().contains('@')
        })
}

fn respond(status: StatusCode, payload: &Value) -> Reply {
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, "application/json; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-store")
        .header("X-Content-Type-Options", "nosniff")
        .header("X-AICC-Bridge", "rust")
        .body(Full::new(Bytes::from(payload.to_string())))
        .expect("static response headers")
}

fn error(status: StatusCode, message: &str) -> Reply {
    respond(status, &json!({"error": message}))
}

#[cfg(test)]
mod tests;
