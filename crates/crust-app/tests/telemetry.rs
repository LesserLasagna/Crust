//! Consent and privacy checks through the telemetry API.

#![cfg(not(target_arch = "wasm32"))]

use crust_app::telemetry::{Config, Event, Telemetry};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use std::time::Instant;

fn config(address: std::net::SocketAddr, consent: &str, rollout: &str) -> Config {
    Config::from_lookup(|key| match key {
        "CRUST_TELEMETRY" => Some(consent.to_owned()),
        "CRUST_POSTHOG_KEY" => Some("local-test-key".to_owned()),
        "CRUST_POSTHOG_HOST" => Some(format!("http://{address}")),
        "CRUST_ANALYTICS_PERCENT" => Some(rollout.to_owned()),
        _ => None,
    })
}

fn sentry_config(consent: Option<&str>, dsn: &str) -> Config {
    Config::from_lookup(|key| match key {
        "CRUST_TELEMETRY" => consent.map(str::to_owned),
        "CRUST_SENTRY_DSN" => Some(dsn.to_owned()),
        _ => None,
    })
}

#[expect(
    clippy::expect_used,
    reason = "test assertions require JSON object payloads"
)]
fn sorted_keys(value: &serde_json::Value) -> Vec<&str> {
    let mut keys: Vec<_> = value
        .as_object()
        .expect("JSON object")
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    keys
}

#[expect(
    clippy::expect_used,
    reason = "bounded local HTTP test receiver reports malformed requests directly"
)]
fn receive(listener: &TcpListener, status: &str) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    let stream = loop {
        if let Some(stream) = try_accept(listener) {
            break stream;
        }
        assert!(Instant::now() < deadline, "telemetry request timed out");
        thread::yield_now();
    };
    serde_json::from_slice(&read_request_and_reply(stream, status)).expect("JSON payload")
}

#[expect(
    clippy::panic,
    reason = "bounded local HTTP test receiver reports accept failures directly"
)]
fn try_accept(listener: &TcpListener) -> Option<TcpStream> {
    match listener.accept() {
        Ok((stream, _)) => Some(stream),
        Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => None,
        Err(error) => panic!("accept: {error}"),
    }
}

/// Reads one HTTP request, answers it with `status`, and returns its body.
#[expect(
    clippy::expect_used,
    clippy::indexing_slicing,
    reason = "bounded local HTTP test receiver reports malformed requests directly"
)]
fn read_request_and_reply(mut stream: TcpStream, status: &str) -> Vec<u8> {
    stream
        .set_read_timeout(Some(Duration::from_secs(2)))
        .expect("timeout");
    let mut request = Vec::new();
    let body_start = loop {
        let mut buffer = [0; 1024];
        let count = stream.read(&mut buffer).expect("request");
        assert!(count > 0);
        request.extend_from_slice(&buffer[..count]);
        if let Some(at) = request.windows(4).position(|bytes| bytes == b"\r\n\r\n") {
            break at + 4;
        }
    };
    let headers = String::from_utf8_lossy(&request[..body_start]);
    let length: usize = headers
        .lines()
        .find_map(|line| {
            let (key, value) = line.split_once(':')?;
            key.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse().expect("length"))
        })
        .expect("content length");
    while request.len() < body_start + length {
        let mut buffer = [0; 1024];
        let count = stream.read(&mut buffer).expect("body");
        assert!(count > 0);
        request.extend_from_slice(&buffer[..count]);
    }
    stream
        .write_all(
            format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .as_bytes(),
        )
        .expect("response");
    request[body_start..body_start + length].to_vec()
}

/// Answers every request until `done` is set, returning each request body.
fn collect(listener: &TcpListener, done: &AtomicBool) -> Vec<Vec<u8>> {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut bodies = Vec::new();
    loop {
        if let Some(stream) = try_accept(listener) {
            bodies.push(read_request_and_reply(stream, "200 OK"));
        } else if done.load(Ordering::SeqCst) {
            return bodies;
        } else {
            assert!(Instant::now() < deadline, "Sentry receiver timed out");
            thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Splits a Sentry envelope into `(item type, item payload)` pairs.
#[expect(
    clippy::expect_used,
    reason = "test parser reports malformed envelopes directly"
)]
fn envelope_items(body: &[u8]) -> Vec<(String, serde_json::Value)> {
    let text = std::str::from_utf8(body).expect("UTF-8 envelope");
    let mut lines = text.lines().skip(1).filter(|line| !line.is_empty());
    let mut items = Vec::new();
    while let Some(header) = lines.next() {
        let header: serde_json::Value = serde_json::from_str(header).expect("item header");
        let kind = header
            .get("type")
            .and_then(serde_json::Value::as_str)
            .expect("item type")
            .to_owned();
        let payload = lines.next().expect("item payload");
        items.push((kind, serde_json::from_str(payload).expect("JSON item")));
    }
    items
}

#[test]
fn default_configuration_disables_all_outbound_telemetry() {
    let config = Config::from_lookup(|_| None);
    assert!(!config.enabled());
    let telemetry = Telemetry::new(config).expect("disabled telemetry");
    telemetry.record(Event::Save, false, Duration::ZERO);
    assert!(telemetry.flush(Duration::from_secs(1)));
}

#[test]
fn analytics_sends_only_allowlisted_session_data() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("local receiver");
    listener.set_nonblocking(true).expect("nonblocking");
    let telemetry = Telemetry::new(config(listener.local_addr().expect("address"), "1", "100"))
        .expect("telemetry");
    let receiver = thread::spawn(move || receive(&listener, "200 OK"));
    telemetry.record(Event::Save, true, Duration::from_millis(12));
    assert!(telemetry.flush(Duration::from_secs(4)));
    let body = receiver.join().expect("receiver");
    assert_eq!(body["event"], "save");
    assert_eq!(body["api_key"], "local-test-key");
    let properties = body["properties"].as_object().expect("properties");
    assert_eq!(
        sorted_keys(&body["properties"]),
        [
            "$geoip_disable",
            "$process_person_profile",
            "distinct_id",
            "duration_ms",
            "release",
            "success"
        ]
    );
    assert_eq!(properties["success"], true);
    assert_eq!(properties["duration_ms"], 12.0);
    assert_eq!(properties["$process_person_profile"], false);
    assert_eq!(properties["$geoip_disable"], true);
}

#[test]
fn credentials_do_not_override_consent_or_zero_percent_rollout() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("local receiver");
    listener.set_nonblocking(true).expect("nonblocking");
    let address = listener.local_addr().expect("address");
    for (consent, percent) in [("0", "100"), ("true", "100"), ("1", "0")] {
        let telemetry = Telemetry::new(config(address, consent, percent)).expect("telemetry");
        telemetry.record(Event::Save, true, Duration::ZERO);
        assert!(telemetry.flush(Duration::from_secs(1)));
        assert_eq!(
            listener.accept().expect_err("no network").kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
}

#[test]
fn analytics_opens_the_circuit_after_three_failures() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("local receiver");
    listener.set_nonblocking(true).expect("nonblocking");
    let telemetry = Telemetry::new(config(listener.local_addr().expect("address"), "1", "100"))
        .expect("telemetry");
    let receiver = thread::spawn(move || {
        for _ in 0..3 {
            receive(&listener, "503 Service Unavailable");
        }
        listener
    });
    for _ in 0..10 {
        telemetry.record(Event::Save, false, Duration::ZERO);
    }
    assert!(telemetry.flush(Duration::from_secs(4)));
    let listener = receiver.join().expect("receiver");
    assert_eq!(
        listener.accept().expect_err("circuit is open").kind(),
        std::io::ErrorKind::WouldBlock
    );
}

#[test]
fn sentry_strips_untrusted_messages_paths_and_identity() {
    let config = sentry_config(Some("1"), "https://public@sentry.invalid/1");
    let events = sentry::test::with_captured_events_options(
        || {
            sentry::configure_scope(|scope| {
                scope.set_user(Some(sentry::protocol::User {
                    email: Some("private@example.invalid".to_owned()),
                    ..Default::default()
                }));
                scope.set_extra("path", "/home/private/drawing.png".into());
            });
            sentry::capture_message("failed /home/private/drawing.png", sentry::Level::Error);
        },
        config.sentry_options().expect("opted-in Sentry"),
    );
    assert_eq!(events.len(), 1);
    let serialized = serde_json::to_string(&events).expect("event JSON");
    assert!(!serialized.contains("private"));
    assert!(!serialized.contains("drawing"));
    assert_eq!(events[0].message.as_deref(), Some("application failure"));
    assert!(Config::from_lookup(|_| None).sentry_options().is_none());
}

#[test]
fn log_writer_scrubs_home_paths_across_fragmented_writes() {
    let mut output = Vec::new();
    {
        let mut writer = crust_app::telemetry::RedactingWriter::new(
            &mut output,
            Some("/home/private".to_owned()),
        );
        writer
            .write_all(b"{\"path\":\"/home/")
            .expect("first fragment");
        writer
            .write_all(b"private/art.png\"}\n")
            .expect("second fragment");
        writer.flush().expect("flush");
    }
    assert_eq!(
        String::from_utf8(output).expect("UTF-8"),
        "{\"path\":\"~/art.png\"}\n"
    );
}

#[test]
fn sentry_keeps_crash_classification_without_the_panic_payload() {
    let config = Config::from_lookup(|key| match key {
        "CRUST_TELEMETRY" => Some("1".to_owned()),
        "CRUST_SENTRY_DSN" => Some("https://public@sentry.invalid/1".to_owned()),
        _ => None,
    });
    let events = sentry::test::with_captured_events_options(
        || {
            sentry::capture_event(sentry::protocol::Event {
                level: sentry::Level::Fatal,
                exception: vec![sentry::protocol::Exception {
                    ty: "private type".to_owned(),
                    value: Some("/home/private/drawing.png".to_owned()),
                    mechanism: Some(sentry::protocol::Mechanism {
                        handled: Some(false),
                        ..Default::default()
                    }),
                    ..Default::default()
                }]
                .into(),
                ..Default::default()
            });
        },
        config.sentry_options().expect("opted-in Sentry"),
    );
    let exception = events[0].exception.first().expect("sanitized crash marker");
    assert_eq!(exception.ty, "Panic");
    assert_eq!(
        exception
            .mechanism
            .as_ref()
            .and_then(|mechanism| mechanism.handled),
        Some(false)
    );
    let json = serde_json::to_string(&events).expect("event JSON");
    assert!(!json.contains("private"));
    assert!(!json.contains("drawing"));
}

#[test]
fn opted_in_failure_reaches_sentry_with_release_and_operation_only() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("local receiver");
    listener.set_nonblocking(true).expect("nonblocking");
    let dsn = format!(
        "http://public@{}/1",
        listener.local_addr().expect("address")
    );
    let config = sentry_config(Some("1"), &dsn);
    let done = Arc::new(AtomicBool::new(false));
    let receiver = {
        let done = Arc::clone(&done);
        thread::spawn(move || collect(&listener, &done))
    };
    let telemetry = Telemetry::new(config).expect("telemetry");
    telemetry.record(Event::Open, false, Duration::from_millis(7));
    assert!(telemetry.flush(Duration::from_secs(4)));
    drop(telemetry);
    done.store(true, Ordering::SeqCst);
    let bodies = receiver.join().expect("receiver");

    let items: Vec<_> = bodies
        .iter()
        .flat_map(|body| envelope_items(body))
        .collect();
    let events: Vec<_> = items
        .iter()
        .filter(|(kind, _)| kind == "event")
        .map(|(_, event)| event)
        .collect();
    assert_eq!(events.len(), 1, "items: {items:?}");
    let event = events[0];
    assert_eq!(
        sorted_keys(event),
        [
            "environment",
            "event_id",
            "message",
            "release",
            "tags",
            "timestamp"
        ]
    );
    assert_eq!(sorted_keys(&event["tags"]), ["operation", "session_id"]);
    assert_eq!(
        event["release"],
        concat!("crust@", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(event["environment"], "desktop");
    assert_eq!(event["message"], "application failure");
    assert_eq!(event["tags"]["operation"], "open");
    let home = std::env::var("HOME").unwrap_or_default();
    let user = std::env::var("USER").unwrap_or_default();
    let host = std::env::var("HOSTNAME").unwrap_or_default();
    let cwd = std::env::current_dir().expect("working directory");
    let private = [
        home.as_str(),
        cwd.to_str().expect("UTF-8 path"),
        env!("CARGO_MANIFEST_DIR"),
        user.as_str(),
        host.as_str(),
    ];
    for body in &bodies {
        let body = String::from_utf8_lossy(body);
        for needle in private.into_iter().filter(|needle| {
            needle.len() >= 4 && !matches!(*needle, "crust" | "desktop" | "open" | "root")
        }) {
            assert!(!body.contains(needle), "envelope leaks {needle}: {body}");
        }
    }
}

#[test]
fn sentry_dsn_requires_exact_consent_and_a_valid_dsn() {
    let listener = TcpListener::bind("127.0.0.1:0").expect("local receiver");
    listener.set_nonblocking(true).expect("nonblocking");
    let local_dsn = format!(
        "http://public@{}/1",
        listener.local_addr().expect("address")
    );
    let valid = "https://public@sentry.invalid/1";
    for consent in [None, Some("0"), Some("true"), Some(" 1"), Some("1 ")] {
        assert!(
            sentry_config(consent, valid).sentry_options().is_none(),
            "consent {consent:?}"
        );
        let telemetry = Telemetry::new(sentry_config(consent, &local_dsn)).expect("telemetry");
        telemetry.record(Event::Open, false, Duration::ZERO);
        assert!(telemetry.flush(Duration::from_secs(1)));
        assert_eq!(
            listener.accept().expect_err("no network traffic").kind(),
            std::io::ErrorKind::WouldBlock
        );
    }
    for dsn in [
        "",
        "not a dsn",
        "https://sentry.invalid/1",
        "https://public@sentry.invalid/",
    ] {
        assert!(
            sentry_config(Some("1"), dsn).sentry_options().is_none(),
            "dsn {dsn:?}"
        );
    }
    assert!(sentry_config(Some("1"), valid).sentry_options().is_some());
}

#[test]
fn env_example_keeps_telemetry_off_and_the_dsn_empty() {
    let template =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../.env.example"))
            .expect(".env.example");
    let settings: HashMap<_, _> = template
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .collect();
    assert_eq!(settings.get("CRUST_TELEMETRY"), Some(&"0"));
    assert_eq!(settings.get("CRUST_SENTRY_DSN"), Some(&""));
}
