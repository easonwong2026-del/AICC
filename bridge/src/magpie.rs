use crate::storage;
use chrono::{DateTime, Local, Utc};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::body::Bytes;
use hyper::client::conn::http1;
use hyper::{Method, Request};
use hyper_util::rt::TokioIo;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::time::Duration;
use tokio::{net::TcpStream, time::timeout};

pub const SCHEMA: u8 = 3;
pub const REFRESH_SECONDS: u64 = 300;
const REPORT_LIMIT: usize = 1024 * 1024;
const CACHE: &str = "magpie_last_success.json";
// Private cache metadata for a shared card whose public "from" was redacted.
const REDACTED_ORIGIN: &str = "_redacted_origin";

pub fn now() -> f64 {
    epoch(Utc::now())
}

fn epoch<T: chrono::TimeZone>(date: DateTime<T>) -> f64 {
    date.timestamp_micros() as f64 / 1_000_000.0
}

fn timestamp(value: &Value) -> Option<f64> {
    let text = value.as_str()?;
    DateTime::parse_from_rfc3339(text)
        .or_else(|_| DateTime::parse_from_str(text, "%Y-%m-%d %H:%M:%S%.f%#z"))
        .or_else(|_| DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.f%#z"))
        .ok()
        .map(epoch)
}

fn clock(value: Option<f64>) -> Option<String> {
    Some(
        DateTime::from_timestamp_micros((value? * 1_000_000.0).round() as i64)?
            .with_timezone(&Local)
            .format("%Y-%m-%d %H:%M")
            .to_string(),
    )
}

fn list(value: &Value) -> &[Value] {
    value.as_array().map(Vec::as_slice).unwrap_or_default()
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64().is_some_and(|number| number != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(value) => !value.is_empty(),
        Value::Object(value) => !value.is_empty(),
    }
}

fn text(value: &Value) -> Option<&str> {
    value.as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn clip(value: &str, length: usize) -> &str {
    value
        .char_indices()
        .nth(length)
        .map_or(value, |(end, _)| &value[..end])
}

fn mask_identity(value: &Value) -> Option<String> {
    let local = text(value)?
        .split('@')
        .next()?
        .trim()
        .trim_matches([' ', '<', '>', '(', ')', '[', ']']);
    Some(
        local
            .chars()
            .next()
            .map_or_else(|| "***".into(), |initial| format!("{initial}***")),
    )
}

fn display_label(row: &Value, display: impl Fn(&str) -> bool) -> String {
    ["alias", "seat"]
        .into_iter()
        .filter_map(|key| text(&row[key]))
        .find(|value| value.chars().count() <= 24 && display(value))
        .map(str::to_owned)
        .or_else(|| mask_identity(&row["user"]))
        .unwrap_or_else(|| "***".into())
}

fn provider_name(provider: &str) -> String {
    let name = match provider {
        "codex" => "Codex",
        "claude" | "anthropic" => "Claude",
        "openai" => "OpenAI",
        "gemini" => "Gemini",
        "antigravity" => "Antigravity",
        "workbuddy" => "WorkBuddy",
        "workbuddy-ai" => "WorkBuddy AI",
        "zcode" => "ZCode",
        "kiro" => "Kiro",
        "minimax-code" | "minimax-code-global" => "MiniMax Code",
        "qoder" => "Qoder",
        "qoder-cn" => "Qoder CN",
        "devin" => "Devin",
        "zed" => "Zed",
        "factory" => "Factory",
        "grok" => "Grok",
        "cursor" => "Cursor",
        "cline" => "Cline",
        "trae-cn" | "trae-global" => "Trae",
        "commandcode-plan" => "Command Code",
        "mimo-app" => "MiMo",
        "kimi-work" => "Kimi Work",
        "opencode-zen-free" => "OpenCode Zen",
        "opendesign" => "Open Design",
        "raccoon" => "Raccoon",
        "autoclaw" => "AutoClaw",
        "autoclaw-cn" => "AutoClaw CN",
        _ => {
            let name = provider
                .split(['-', '_'])
                .filter_map(|word| {
                    let mut chars = word.chars();
                    let initial: String = chars.next()?.to_uppercase().collect();
                    Some(initial + chars.as_str())
                })
                .collect::<Vec<_>>()
                .join(" ");
            return if name.trim().is_empty() {
                "Unknown".into()
            } else {
                name
            };
        }
    };
    name.into()
}

fn percent(number: f64) -> Option<f64> {
    (0.0..=100.0).contains(&number).then(|| {
        // Decimal formatting rounds the original binary value, as Python round(x, 2) does.
        format!("{number:.2}")
            .parse()
            .expect("formatted finite percentage")
    })
}

fn count(value: f64) -> String {
    if value >= 100.0 {
        return format!("{value:.0}");
    }
    format!("{value:.1}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn display_field<'a>(
    value: &'a Value,
    limit: usize,
    display: &impl Fn(&str) -> bool,
) -> Option<&'a str> {
    text(value)
        .filter(|value| display(value))
        .map(|value| clip(value, limit))
}

fn item(window: &Value, display: &impl Fn(&str) -> bool) -> Option<Value> {
    let name = display_field(&window["name"], 40, display)?;
    let unlimited = window["unlimited"] == true;
    let used = window["used"].as_f64().and_then(percent);
    let remaining = if unlimited {
        None
    } else {
        window["remaining"]
            .as_f64()
            .and_then(percent)
            .or_else(|| percent(100.0 - used?))
    };
    let shown = display_field(&window["display"], 32, display);
    let unit = display_field(&window["unit"], 16, display);
    let pool = display_field(&window["pool"], 32, display);
    let resets_at = timestamp(&window["resetsAt"]);
    let amount = window["amount"].as_f64();
    let limit = window["limit"].as_f64();
    let remaining_text = if unlimited {
        None
    } else {
        let count_text = limit.zip(unit).and_then(|(limit, _)| {
            let used_count = amount
                .or_else(|| (remaining == Some(100.0) || used == Some(0.0)).then_some(0.0))?;
            Some(count((limit - used_count).max(0.0)))
        });
        count_text
            .or_else(|| shown.map(str::to_owned))
            .or_else(|| remaining.map(|value| format!("{:.0}%", value + 0.0)))
    };

    Some(json!({
        "name": name, "used": if unlimited { None } else { used }, "remaining": remaining,
        "remaining_text": remaining_text, "display": shown, "amount": amount, "limit": limit,
        "unit": unit, "unlimited": unlimited, "resets_at": resets_at,
        "reset": clock(resets_at), "pool": pool
    }))
}

fn normalize(row: &Value, now: f64) -> Option<Value> {
    let user = row["user"].as_str().unwrap_or_default();
    let origin = row["from"].as_str().unwrap_or_default();
    let folded_user: String = caseless::default_case_fold_str(user);
    let raw_error = text(&row["error"]);
    // Only project quota display fields. Drop email-like text and fields echoing identity or error.
    let display = |value: &str| {
        !value.contains('@')
            && !raw_error.is_some_and(|error| value.contains(error))
            && (user.trim().is_empty() || {
                let folded: String = caseless::default_case_fold_str(value);
                let identity = folded_user.trim();
                folded != identity && (identity.chars().count() < 3 || !folded.contains(identity))
            })
    };
    let provider = display_field(&row["provider"], 40, &display)?;
    let kind = row["kind"].as_str()?;
    if !matches!(kind, "subscription" | "plan" | "balance") {
        return None;
    }
    let digest = Sha256::digest(format!("{origin}\0{provider}\0{kind}\0{folded_user}"));
    let id = format!("magpie-{:x}", digest);
    let items: Vec<_> = list(&row["windows"])
        .iter()
        .filter_map(|window| item(window, &display))
        .collect();
    let parts: Vec<_> = list(&row["balanceSplit"])
        .iter()
        .filter_map(|part| {
            Some(json!({
                "text": display_field(&part["text"], 32, &display)?,
                "label": display_field(&part["label"], 24, &display),
                "percent": part["percent"].as_f64().and_then(percent)
            }))
        })
        .collect();

    let failed = truthy(&row["error"]);
    let deferred = row["readDeferred"] == true;
    let as_of = timestamp(&row["asOf"]);
    let read_at = timestamp(&row["readAt"]).or(as_of);
    let stale = failed
        || deferred
        || as_of.is_some()
        || read_at.is_none_or(|read| now - read > REFRESH_SECONDS as f64 || read > now + 60.0)
        || items
            .iter()
            .filter_map(|item| item["resets_at"].as_f64())
            .any(|reset| reset <= now);
    let renew = row["renew"]
        .as_str()
        .filter(|value| matches!(*value, "auto" | "off"));

    let visible_origin = (!origin.is_empty() && display(origin)).then(|| clip(origin, 32));
    let mut card = json!({
        "id": &id[..19], "provider": provider, "provider_name": provider_name(provider),
        "account_label": display_label(row, display), "kind": kind,
        "plan": display_field(&row["plan"], 32, &display), "items": items,
        "balance": display_field(&row["balance"], 32, &display), "balance_parts": parts,
        "until": timestamp(&row["until"]), "renew": renew,
        "resets_count": row["resets"]["count"].as_u64(), "resets_until": timestamp(&row["resets"]["until"]),
        "last_served_at": timestamp(&row["lastServedAt"]), "last": row["last"] == true,
        "from": visible_origin,
        "failed": failed, "deferred": deferred, "stale": stale, "read_at": read_at
    });
    if !origin.is_empty() && visible_origin.is_none() {
        card[REDACTED_ORIGIN] = json!(true);
    }
    Some(card)
}

pub fn parse_report(document: &Value, now: f64) -> Option<Value> {
    let rows = document["data"]
        .as_array()
        .filter(|_| document["object"] == "list")?;
    let mut accounts: Vec<Value> = Vec::new();
    let mut slots: HashMap<String, usize> = HashMap::new();
    for account in rows.iter().filter_map(|row| normalize(row, now)) {
        let id = account["id"].as_str().expect("normalized account ID");
        if let Some(&index) = slots.get(id) {
            if account["read_at"].as_f64().unwrap_or_default()
                > accounts[index]["read_at"].as_f64().unwrap_or_default()
            {
                accounts[index] = account;
            }
        } else {
            slots.insert(id.to_owned(), accounts.len());
            accounts.push(account);
        }
    }
    let updated = accounts
        .iter()
        .filter_map(|account| account["read_at"].as_f64())
        .reduce(f64::max);
    let stale = !accounts.is_empty() && accounts.iter().all(|account| account["stale"] == true);
    let mut providers = Vec::new();
    for account in &accounts {
        if !providers.contains(&&account["provider"]) {
            providers.push(&account["provider"]);
        }
    }
    Some(json!({
        "schema_version": SCHEMA, "source": "Magpie", "available": !accounts.is_empty(),
        "state": state(accounts.is_empty(), stale), "stale": stale,
        "providers": providers, "accounts": accounts, "updated_at": clock(updated), "updated_epoch": updated,
        "refresh_seconds": REFRESH_SECONDS
    }))
}

fn state(empty: bool, stale: bool) -> &'static str {
    if empty {
        "Empty"
    } else if stale {
        "Cached"
    } else {
        "Connected"
    }
}

pub fn empty_snapshot() -> Value {
    json!({"schema_version": SCHEMA, "source": "Magpie", "available": false, "state": "Empty",
        "stale": true, "providers": [], "accounts": [], "updated_at": null, "updated_epoch": null,
        "refresh_seconds": REFRESH_SECONDS})
}

pub fn load_cache(root: &Path) -> Option<Value> {
    let raw = storage::read_file(&root.join(CACHE), 32 * REPORT_LIMIT as u64).ok()?;
    let mut snapshot: Value = serde_json::from_slice(&raw).ok()?;
    if snapshot["source"] != "Magpie" || snapshot["schema_version"] != SCHEMA {
        return None;
    }
    let accounts = snapshot["accounts"].as_array_mut()?;
    accounts.retain(Value::is_object);
    for account in accounts {
        account["stale"] = json!(true);
    }
    snapshot["stale"] = json!(true);
    snapshot["state"] = json!("Cached");
    Some(snapshot)
}

pub fn age_accounts(snapshot: &mut Value, now: f64) {
    let Some(snapshot) = snapshot.as_object_mut() else {
        return;
    };
    let Some(accounts) = snapshot.get_mut("accounts").and_then(Value::as_array_mut) else {
        return;
    };
    accounts.retain(Value::is_object);
    for account in accounts.iter_mut().filter_map(Value::as_object_mut) {
        let read_at = account.get("read_at").and_then(Value::as_f64);
        if read_at.is_none_or(|read| now - read >= REFRESH_SECONDS as f64 || read > now + 60.0) {
            account.insert("stale".into(), json!(true));
        }
    }
    let empty = accounts.is_empty();
    let all_stale = accounts.iter().all(|account| account["stale"] == true);
    let stale = all_stale || snapshot.get("stale").is_some_and(truthy);
    snapshot.insert("stale".into(), json!(stale));
    snapshot.insert("state".into(), json!(state(empty, stale)));
}

pub fn public_view(mut snapshot: Value, now: f64) -> Value {
    if let Some(snapshot) = snapshot.as_object_mut() {
        if let Some(accounts) = snapshot.get_mut("accounts").and_then(Value::as_array_mut) {
            for account in accounts.iter_mut().filter_map(Value::as_object_mut) {
                account.remove(REDACTED_ORIGIN);
            }
        }
        snapshot.insert("fetched_at".into(), json!(now));
    }
    snapshot
}

pub fn legacy_view(snapshot: &Value, now: f64) -> Value {
    let mut accounts = Vec::new();
    for card in list(&snapshot["accounts"]) {
        if card["provider"] != "codex"
            || card["kind"] != "subscription"
            || truthy(&card["from"])
            || card[REDACTED_ORIGIN] == true
        {
            continue;
        }
        let (Some(id), Some(label)) = (
            card["id"].as_str().filter(|text| !text.is_empty()),
            card["account_label"]
                .as_str()
                .filter(|text| !text.is_empty()),
        ) else {
            continue;
        };
        let mut entry = json!({"id": id, "label": format!("Codex · {label}"), "plan": card["plan"], "active": false,
            "needs_reauth": false, "stale": card["stale"].as_bool().unwrap_or(true), "read_at": card["read_at"]});
        for item in list(&card["items"]) {
            let (key, minutes) = match item["name"].as_str() {
                Some("7 days") => ("weekly", 10080),
                Some("5 hours") => ("five_hour", 300),
                _ => continue,
            };
            entry[key] = json!({"remaining": item["remaining"], "duration_minutes": minutes, "reset": item["reset"]});
        }
        if entry.get("weekly").is_some() || entry.get("five_hour").is_some() {
            accounts.push(entry);
        }
    }
    let mut codex = json!({"schema_version": 2, "source": "Magpie", "available": !accounts.is_empty(),
        "state": if accounts.is_empty() { json!("No Codex accounts") } else { snapshot["state"].clone() },
        "stale": snapshot["stale"].as_bool().unwrap_or(true), "accounts": accounts});
    if accounts.len() == 1 {
        codex["weekly"] = accounts[0]["weekly"].clone();
        codex["five_hour"] = accounts[0]["five_hour"].clone();
    }
    json!({"codex": codex, "fetched_at": now, "codex_account_display_mode": "all"})
}

pub fn gateway(base: &str) -> Option<SocketAddr> {
    let (scheme, authority) = base.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("http") {
        return None;
    }
    let authority = authority.strip_suffix('/').unwrap_or(authority);
    let (host, port) = authority.rsplit_once(':')?;
    let ip = match host {
        "127.0.0.1" => IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
        "[::1]" => IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
        _ => return None,
    };
    if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    Some(SocketAddr::new(ip, port.parse().ok()?))
}

async fn request(address: SocketAddr, method: Method, path: &str, seconds: u64) -> Option<Value> {
    timeout(Duration::from_secs(seconds), async {
        // Connect to the numeric loopback address directly. Do not use proxies or follow redirects.
        let stream = TcpStream::connect(address).await.ok()?;
        let (mut sender, connection) = http1::handshake(TokioIo::new(stream)).await.ok()?;
        let exchange = async {
            let request = Request::builder()
                .method(method)
                .uri(path)
                .header("Host", address.to_string())
                .header("Accept", "application/json")
                .header("Connection", "close")
                .body(Empty::<Bytes>::new())
                .ok()?;
            let response = sender.send_request(request).await.ok()?;
            if !response.status().is_success() {
                return None;
            }
            let body = Limited::new(response.into_body(), REPORT_LIMIT)
                .collect()
                .await
                .ok()?
                .to_bytes();
            serde_json::from_slice(&body).ok()
        };
        tokio::pin!(exchange);
        tokio::select! {
            biased;
            answer = &mut exchange => answer,
            finished = connection => {
                finished.ok()?;
                exchange.await
            }
        }
    })
    .await
    .ok()?
}

fn refresh_path(provider: Option<&str>) -> String {
    let mut path = String::from("/v1/magpie/quotas/refresh");
    if let Some(provider) = provider.filter(|name| !name.is_empty()) {
        use percent_encoding::{utf8_percent_encode, AsciiSet, NON_ALPHANUMERIC};
        const QUERY_VALUE: &AsciiSet = &NON_ALPHANUMERIC
            .remove(b'-')
            .remove(b'_')
            .remove(b'.')
            .remove(b'~');
        path.push_str("?provider=");
        path.extend(utf8_percent_encode(provider, QUERY_VALUE));
    }
    path
}

pub async fn collect(
    address: SocketAddr,
    root: &Path,
    force: bool,
    provider: Option<&str>,
) -> Option<Value> {
    let report = if force {
        let refreshed = request(address, Method::POST, &refresh_path(provider), 35).await;
        if refreshed.is_none() {
            eprintln!("[magpie] refresh unavailable");
        }
        refreshed
    } else {
        None
    };
    let report = match report {
        Some(report) => report,
        None => request(address, Method::GET, "/v1/magpie/quotas?kept=1", 15).await?,
    };
    let snapshot = parse_report(&report, now())?;
    let mut bytes = serde_json::to_vec(&snapshot).ok()?;
    bytes.push(b'\n');
    if storage::atomic_write(&root.join(CACHE), &bytes).is_err() {
        eprintln!("[magpie] could not save the quota cache");
    }
    Some(snapshot)
}

#[cfg(test)]
mod tests;
