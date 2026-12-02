use super::*;

fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../tests/fixtures/magpie_quotas.json")).unwrap()
}

fn reference_time() -> f64 {
    timestamp(&json!("2026-10-14T13:32:00+08:00")).unwrap()
}

fn card<'a>(snapshot: &'a Value, provider: &str, index: usize) -> &'a Value {
    list(&snapshot["accounts"])
        .iter()
        .filter(|card| card["provider"] == provider)
        .nth(index)
        .unwrap()
}

#[test]
fn quota_fixture_preserves_card_ids_order_windows_counts_and_balance() {
    let input = fixture();
    let snapshot = parse_report(&input, reference_time()).unwrap();
    assert_eq!(
        snapshot["providers"],
        json!([
            "codex",
            "workbuddy",
            "antigravity",
            "zcode",
            "deepseek",
            "brandnew-vendor"
        ])
    );
    assert_eq!(
        snapshot["accounts"].as_array().unwrap().len(),
        list(&input["data"]).len()
    );
    assert_eq!(snapshot["state"], "Connected");
    assert_eq!(snapshot["schema_version"], 3);

    let codex = card(&snapshot, "codex", 0);
    assert_eq!(codex["id"], "magpie-242d9712d919");
    assert_eq!(codex["plan"], "team");
    assert_eq!(codex["resets_count"], 2);
    assert_eq!(codex["last"], true);
    assert_eq!(codex["stale"], false);
    assert_eq!(codex["items"][0]["name"], "5 hours");
    assert_eq!(codex["items"][1]["name"], "7 days");
    assert_eq!(codex["items"][0]["remaining_text"], "91%");
    assert_eq!(codex["items"][1]["remaining"].as_f64(), Some(88.0));

    let workbuddy = card(&snapshot, "workbuddy", 0);
    assert_eq!(workbuddy["provider_name"], "WorkBuddy");
    assert_eq!(workbuddy["plan"], "Free");
    let credits = &workbuddy["items"][0];
    assert_eq!(credits["name"], "Credits");
    assert_eq!(credits["amount"].as_f64(), Some(2.27));
    assert_eq!(credits["limit"].as_f64(), Some(4723.0));
    assert_eq!(credits["unit"], "credits");
    assert_eq!(credits["display"], "2.27 / 4723");
    assert_eq!(credits["remaining_text"], "4721");
    assert_eq!(credits["remaining"].as_f64(), Some(99.95));

    let zcode = card(&snapshot, "zcode", 0);
    assert_eq!(zcode["kind"], "plan");
    assert_eq!(zcode["items"][0]["name"], "prompts");
    assert_eq!(zcode["items"][0]["remaining_text"], "5");
    assert_eq!(zcode["renew"], "auto");
    assert_eq!(
        zcode["until"].as_f64(),
        timestamp(&json!("2026-11-20T00:00:00Z"))
    );

    let deepseek = card(&snapshot, "deepseek", 0);
    assert_eq!(deepseek["kind"], "balance");
    assert_eq!(deepseek["balance"], "12.34 USD");
    assert_eq!(deepseek["balance_parts"][0]["text"], "10.00 USD");
    assert_eq!(deepseek["balance_parts"][1]["text"], "2.34 USD");
    assert!(deepseek["balance_parts"][0]["percent"].is_null());
    assert_eq!(deepseek["items"], json!([]));

    let unknown = card(&snapshot, "brandnew-vendor", 0);
    assert_eq!(unknown["provider_name"], "Brandnew Vendor");
    assert_eq!(unknown["items"][0]["name"], "Monthly");
    assert_eq!(provider_name("my_own-provider"), "My Own Provider");
    assert_eq!(provider_name("---"), "Unknown");
}

#[test]
fn live_fixture_keeps_duplicate_named_windows_and_exact_time_fields() {
    let input = serde_json::from_str(include_str!(
        "../../../tests/fixtures/magpie_live_shape.json"
    ))
    .unwrap();
    let snapshot = parse_report(&input, reference_time()).unwrap();
    assert_eq!(
        snapshot["providers"],
        json!(["codex", "workbuddy", "antigravity"])
    );
    assert_eq!(
        list(&snapshot["accounts"])
            .iter()
            .filter(|row| row["provider"] == "workbuddy")
            .count(),
        3
    );
    let antigravity = card(&snapshot, "antigravity", 0);
    let names: Vec<_> = list(&antigravity["items"])
        .iter()
        .map(|item| item["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 7);
    assert_eq!(names.iter().filter(|name| **name == "7 days").count(), 2);
    assert!(names.contains(&"Gemini 3.8 Flash (High)"));
    let codex = card(&snapshot, "codex", 0);
    assert_eq!(codex["resets_count"], 2);
    assert_eq!(
        codex["until"].as_f64(),
        timestamp(&json!("2027-07-01T04:07:05Z"))
    );
    assert!(!snapshot.to_string().contains('@'));
}

#[test]
fn malformed_rows_windows_and_numbers_do_not_poison_other_cards() {
    for incomplete in [
        json!({}),
        json!([]),
        json!({"object":"list","data":null}),
        json!({"object":"other","data":[]}),
    ] {
        assert!(parse_report(&incomplete, reference_time()).is_none());
    }
    let mut input = fixture();
    input["data"].as_array_mut().unwrap().extend([
        Value::Null,
        json!({"provider":"x","kind":"unknown"}),
        json!("row"),
    ]);
    let baseline = parse_report(&input, reference_time()).unwrap();
    assert_eq!(
        baseline,
        parse_report(&fixture(), reference_time()).unwrap()
    );
    let mut windows: Vec<_> = [json!(true), json!("42"), json!(-1), json!(101), Value::Null].into_iter().map(|value| {
        json!({"name":"Invalid","used":value,"remaining":value,"resetsAt":"2026-13-40T99:99:99Z"})
    }).collect();
    windows.extend([
        json!({"name":"unlimited","unlimited":true,"used":20}),
        json!({"used":42}),
        json!("window"),
    ]);
    input["data"][0]["windows"] = json!(windows);
    input["data"][0]["readAt"] = json!("invalid");
    let invalid = parse_report(&input, reference_time()).unwrap();
    let codex = card(&invalid, "codex", 0);
    assert!(codex["read_at"].is_null());
    assert_eq!(codex["stale"], true);
    assert_eq!(list(&codex["items"]).len(), 6);
    for item in list(&codex["items"]) {
        assert!(["remaining", "remaining_text", "used", "reset"]
            .iter()
            .all(|key| item[key].is_null()));
    }
    assert_eq!(codex["items"][5]["unlimited"], true);
    let window = item(
        &json!({"name":"Credits","used":0,"display":"0 / 4224","limit":4224,"unit":"credits"}),
        &|_| true,
    )
    .unwrap();
    assert_eq!(window["remaining_text"], "4224");
    assert_eq!(percent(2.675), Some(2.67));
    assert_eq!(timestamp(&json!("2026-10-14T13:32:00")), None);
    assert_eq!(
        timestamp(&json!("2026-10-14T05:32:00Z")),
        Some(reference_time())
    );
}

#[test]
fn identifiers_are_stable_and_raw_identity_and_errors_never_enter_snapshot() {
    assert_eq!(caseless::UNICODE_VERSION, (16, 0, 0));
    let mut input = fixture();
    let first = parse_report(&input, reference_time()).unwrap();
    input["data"].as_array_mut().unwrap().reverse();
    let second = parse_report(&input, reference_time()).unwrap();
    let ids = |snapshot: &Value| {
        let mut ids: Vec<_> = list(&snapshot["accounts"])
            .iter()
            .map(|card| card["id"].as_str().unwrap().to_owned())
            .collect();
        ids.sort();
        ids
    };
    assert_eq!(ids(&first), ids(&second));
    let raw = first.to_string();
    assert!(
        !raw.contains('@') && !raw.contains("example.invalid") && !raw.contains("invalid_grant")
    );

    let row = json!({"provider":"codex","kind":"subscription","user":"Straße","alias":"STRASSE",
        "seat":"Seat 1","error":"upstream-secret","plan":"upstream-secret",
        "windows":[{"name":"quota","display":"staff@example.invalid"}]});
    let card = normalize(&row, reference_time()).unwrap();
    assert_eq!(card["account_label"], "Seat 1");
    assert!(card["plan"].is_null());
    assert!(card["items"][0]["display"].is_null());
    assert_eq!(card["failed"], true);
    assert_eq!(card["items"].as_array().unwrap().len(), 1);
    assert_eq!(
        mask_identity(&json!(" <élise@example.invalid> ")),
        Some("é***".into())
    );
    let mut folded = row;
    folded["user"] = json!("STRASSE");
    assert_eq!(
        normalize(&folded, reference_time()).unwrap()["id"],
        card["id"]
    );
}

#[test]
fn newer_duplicate_wins_and_freshness_remains_per_account() {
    let mut input = fixture();
    let mut newer = input["data"][0].clone();
    newer["readAt"] = json!("2026-10-14T13:31:00+08:00");
    newer["windows"][1]["remaining"] = json!(42);
    input["data"].as_array_mut().unwrap().push(newer);
    let mut snapshot = parse_report(&input, reference_time()).unwrap();
    assert_eq!(
        snapshot["accounts"].as_array().unwrap().len() + 1,
        input["data"].as_array().unwrap().len()
    );
    assert_eq!(
        card(&snapshot, "codex", 0)["items"][1]["remaining"].as_f64(),
        Some(42.0)
    );
    assert_eq!(card(&snapshot, "codex", 2)["failed"], true);
    assert_eq!(card(&snapshot, "workbuddy", 2)["deferred"], true);
    snapshot["accounts"][0]["read_at"] = json!(reference_time() - 300.0);
    snapshot["accounts"][1]["read_at"] = json!(reference_time());
    snapshot["accounts"][1]["stale"] = json!(false);
    age_accounts(&mut snapshot, reference_time());
    assert_eq!(snapshot["accounts"][0]["stale"], true);
    assert_eq!(snapshot["accounts"][1]["stale"], false);
    assert_eq!(snapshot["state"], "Connected");
    age_accounts(&mut snapshot, reference_time() + 600.0);
    assert_eq!(snapshot["stale"], true);
    assert_eq!(snapshot["state"], "Cached");
    let first = &mut input["data"][0];
    first["asOf"] = json!("2026-10-14T13:00:00+08:00");
    assert_eq!(normalize(first, reference_time()).unwrap()["stale"], true);
    first["asOf"] = Value::Null;
    first["windows"][0]["resetsAt"] = json!("2026-10-14T13:00:00+08:00");
    assert_eq!(normalize(first, reference_time()).unwrap()["stale"], true);
}

#[test]
fn legacy_skips_invalid_and_remote_cards_and_preserves_single_account_copies() {
    let item = json!({"name":"7 days","remaining":50,"reset":"reset"});
    let valid = json!({"provider":"codex","kind":"subscription","id":"a1","account_label":"Main","items":[null,item]});
    let mut invalid = valid.clone();
    invalid["account_label"] = Value::Null;
    let mut remote = valid.clone();
    remote["from"] = json!("remote");
    let snapshot =
        json!({"state":"Cached", "stale":true, "accounts":[valid, invalid, remote, null]});
    let result = legacy_view(&snapshot, 7.0);
    let codex = &result["codex"];
    assert_eq!(codex["accounts"].as_array().unwrap().len(), 1);
    assert_eq!(codex["accounts"][0]["label"], "Codex · Main");
    assert_eq!(
        codex["weekly"],
        json!({"remaining":50,"duration_minutes":10080,"reset":"reset"})
    );
    assert!(codex["five_hour"].is_null());
    assert_eq!(result["fetched_at"].as_f64(), Some(7.0));
}

#[test]
fn cache_validation_and_gateway_allowlist() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join(CACHE);
    std::fs::write(&path, b"{not json").unwrap();
    assert!(load_cache(root.path()).is_none());
    std::fs::write(
        &path,
        br#"{"source":"Magpie","schema_version":2,"accounts":[]}"#,
    )
    .unwrap();
    assert!(load_cache(root.path()).is_none());
    std::fs::write(
        &path,
        parse_report(&fixture(), reference_time())
            .unwrap()
            .to_string(),
    )
    .unwrap();
    let snapshot = load_cache(root.path()).unwrap();
    assert_eq!(snapshot["state"], "Cached");
    assert!(list(&snapshot["accounts"])
        .iter()
        .all(|card| card["stale"] == true));
    for url in [
        "https://127.0.0.1:3425",
        "http://127.0.0.1:3425@evil.invalid",
        "http://user:key@127.0.0.1:3425",
        "http://localhost:3425",
        "http://127.0.0.1",
        "http://127.0.0.1:bad",
        "http://127.0.0.1:3425/private",
        "http://127.0.0.1:3425?x=1",
        "http://127.0.0.1:3425#",
        "http://[::ffff:127.0.0.1]:3425",
    ] {
        assert_eq!(gateway(url), None, "{url}");
    }
    for url in ["http://127.0.0.1:3425/", "http://[::1]:3425"] {
        assert_eq!(gateway(url).unwrap().port(), 3425)
    }
}

#[test]
fn force_refresh_paths_match_the_gateway_contract() {
    assert_eq!(refresh_path(None), "/v1/magpie/quotas/refresh");
    assert_eq!(
        refresh_path(Some("workbuddy")),
        "/v1/magpie/quotas/refresh?provider=workbuddy"
    );
    assert_eq!(
        refresh_path(Some("test provider~/*")),
        "/v1/magpie/quotas/refresh?provider=test%20provider~%2F%2A"
    );
}

#[test]
fn redacted_shared_codex_card_stays_out_of_legacy_after_cache_reload() {
    let row = json!({
        "provider": "codex",
        "kind": "subscription",
        "user": "test-user",
        "from": "private@example.invalid",
        "windows": [{"name": "7 days", "remaining": 42}]
    });
    let now = reference_time();
    let snapshot = parse_report(&json!({"object": "list", "data": [row]}), now).unwrap();
    let directory = tempfile::tempdir().unwrap();
    let mut cache = snapshot.to_string();
    assert!(!cache.contains("private@example.invalid"));
    cache.push('\n');
    storage::atomic_write(&directory.path().join(CACHE), cache.as_bytes()).unwrap();
    let mut cached = load_cache(directory.path()).unwrap();
    age_accounts(&mut cached, now);
    assert_eq!(legacy_view(&cached, now)["codex"]["accounts"], json!([]));
    let public = public_view(cached, now);
    let card = &public["accounts"][0];
    assert_eq!(card["provider"], "codex");
    assert!(card["from"].is_null());
    assert!(card.get(REDACTED_ORIGIN).is_none());
    assert!(!public.to_string().contains("private@example.invalid"));
}

#[test]
fn age_accounts_skips_malformed_values() {
    let now = reference_time();
    let mut array = json!([{"accounts": []}]);
    age_accounts(&mut array, now);
    assert_eq!(array, json!([{"accounts": []}]));
    let mut snapshot = json!({"accounts": [null, [], "bad", {"read_at": now - 300.0}]});
    age_accounts(&mut snapshot, now);
    assert_eq!(
        snapshot["accounts"],
        json!([{"read_at": now - 300.0, "stale": true}])
    );
    assert_eq!(snapshot["state"], "Cached");
}
