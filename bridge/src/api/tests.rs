use super::*;

#[test]
fn windows_expire_and_evict_least_recently_used_without_affecting_other_sources() {
    let mut rates = Windows::new();
    let now = Instant::now();
    for ip in 0..512 {
        *rates.touch(ip, now, RATE_WINDOW) = 60;
    }
    assert_eq!(*rates.touch(0, now, RATE_WINDOW), 60);
    assert_eq!(*rates.touch(512, now, RATE_WINDOW), 0);
    assert!(!rates.entries.contains_key(&1));
    assert_eq!(rates.entries.len(), 512);
    assert_eq!(*rates.touch(0, now + RATE_WINDOW, RATE_WINDOW), 0);
}

#[test]
fn pair_failure_window_and_code_expiry_are_independent_per_ip() {
    let now = Instant::now();
    let one: IpAddr = "10.0.0.1".parse().unwrap();
    let two: IpAddr = "10.0.0.2".parse().unwrap();
    let mut pairing = Pairing {
        code: Some((*b"12345678", now + PAIR_WINDOW)),
        failures: Windows::new(),
    };
    for _ in 0..5 {
        assert_eq!(
            pairing.attempt(one, b"12345679", now).unwrap_err().0,
            StatusCode::FORBIDDEN
        );
    }
    assert_eq!(
        pairing.attempt(one, b"12345678", now).unwrap_err().0,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert!(pairing.attempt(two, b"12345678", now).is_ok());
    assert!(pairing.code.is_none());
    pairing.code = Some((*b"12345678", now + PAIR_WINDOW));
    assert_eq!(
        pairing
            .attempt(one, b"12345678", now + PAIR_WINDOW)
            .unwrap_err()
            .0,
        StatusCode::FORBIDDEN
    );
    pairing.code = Some((*b"12345678", now + PAIR_WINDOW * 2));
    assert!(pairing.attempt(one, b"12345678", now + PAIR_WINDOW).is_ok());
    assert!(!pairing.failures.entries.contains_key(&one));
}
