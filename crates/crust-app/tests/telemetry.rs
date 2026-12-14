//! Consent and privacy checks through the telemetry API.

use crust_app::telemetry::{Config, Event, Telemetry};
use std::io::{Read, Write};
use std::net::TcpListener;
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

#[expect(
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "bounded local HTTP test receiver reports malformed requests directly"
)]
fn receive(listener: &TcpListener, status: &str) -> serde_json::Value {
    let deadline = Instant::now() + Duration::from_secs(5);
    let (mut stream, _) = loop {
        match listener.accept() {
            Ok(connection) => break connection,
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(Instant::now() < deadline, "telemetry request timed out");
                thread::yield_now();
            }
            Err(error) => panic!("accept: {error}"),
        }
    };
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
    serde_json::from_slice(&request[body_start..body_start + length]).expect("JSON payload")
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
    let mut keys: Vec<_> = properties.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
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
    let config = Config::from_lookup(|key| match key {
        "CRUST_TELEMETRY" => Some("1".to_owned()),
        "CRUST_SENTRY_DSN" => Some("https://public@sentry.invalid/1".to_owned()),
        _ => None,
    });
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
