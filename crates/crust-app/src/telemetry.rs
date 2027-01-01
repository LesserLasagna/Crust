//! Explicitly consented, content-free application telemetry.

#[cfg(not(target_arch = "wasm32"))]
pub use crate::logging::RedactingWriter;
#[cfg(not(target_arch = "wasm32"))]
use crate::{
    analytics::Worker,
    flags::{self, Flag},
};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Arc, OnceLock};
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

/// Telemetry configuration. Missing or unrecognized consent disables everything.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct Config {
    consent: bool,
    session: uuid::Uuid,
    analytics: Option<(String, String)>,
    dsn: Option<sentry::types::Dsn>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Config {
    /// Returns an explicit process-level `CRUST_TELEMETRY` override if present:
    /// `Some(true)` for `"1"`, `Some(false)` for any other set value (including
    /// non-UTF-8 values, fail-closed), `None` when unset.
    #[must_use]
    pub fn env_consent_override_os(
        mut lookup: impl FnMut(&str) -> Option<std::ffi::OsString>,
    ) -> Option<bool> {
        lookup("CRUST_TELEMETRY").map(|val| val.to_str() == Some("1"))
    }

    /// Reads settings without mutating the process environment.
    #[must_use]
    pub fn from_lookup(lookup: impl FnMut(&str) -> Option<String>) -> Self {
        Self::from_lookup_with_preference(lookup, false)
    }

    /// Reads settings combining an optional persisted user opt-in preference with
    /// process environment overrides (`CRUST_TELEMETRY` always takes precedence).
    #[must_use]
    pub fn from_lookup_with_preference(
        mut lookup: impl FnMut(&str) -> Option<String>,
        telemetry_opt_in: bool,
    ) -> Self {
        Self::from_os_lookup_with_preference(
            |key| lookup(key).map(std::ffi::OsString::from),
            telemetry_opt_in,
        )
    }

    /// OS-string-aware variant of [`Self::from_lookup_with_preference`] that treats
    /// present non-UTF-8 `CRUST_TELEMETRY` values as invalid (fail-closed).
    #[must_use]
    pub fn from_os_lookup_with_preference(
        mut lookup: impl FnMut(&str) -> Option<std::ffi::OsString>,
        telemetry_opt_in: bool,
    ) -> Self {
        let consent = Self::env_consent_override_os(&mut lookup).unwrap_or(telemetry_opt_in);
        Self::build_with_consent(
            |key| lookup(key).and_then(|val| val.into_string().ok()),
            consent,
        )
    }

    fn build_with_consent(mut lookup: impl FnMut(&str) -> Option<String>, consent: bool) -> Self {
        let session = uuid::Uuid::new_v4();
        let analytics = if consent && flags::enabled(Flag::Analytics, session, &mut lookup) {
            let host = lookup("CRUST_POSTHOG_HOST")
                .unwrap_or_else(|| "https://us.i.posthog.com".to_owned());
            let valid_host = host.starts_with("https://")
                || host
                    .strip_prefix("http://127.0.0.1:")
                    .is_some_and(|port| port.parse::<u16>().is_ok());
            lookup("CRUST_POSTHOG_KEY")
                .filter(|key| !key.is_empty() && valid_host)
                .map(|key| (host, key))
        } else {
            None
        };
        Self {
            consent,
            session,
            analytics,
            dsn: consent
                .then(|| lookup("CRUST_SENTRY_DSN").and_then(|value| value.parse().ok()))
                .flatten(),
        }
    }

    /// Whether the user explicitly consented to outbound telemetry.
    #[must_use]
    pub const fn enabled(&self) -> bool {
        self.consent
    }

    /// Builds privacy-restricted SDK options only with consent and a valid DSN.
    #[must_use]
    pub fn sentry_options(&self) -> Option<sentry::ClientOptions> {
        let session = self.session.to_string();
        Some(
            sentry::ClientOptions::new()
                .dsn(&self.dsn.as_ref()?.to_string())
                .release(crust_core::version::sentry_release())
                .environment("desktop")
                .server_name("crust-desktop")
                .default_integrations(false)
                .add_integration(sentry::integrations::panic::PanicIntegration::default())
                .send_default_pii(false)
                .max_breadcrumbs(0)
                .traces_sample_rate(0.1)
                .shutdown_timeout(Duration::from_secs(2))
                .before_send(move |event| {
                    let unhandled = event.exception.iter().any(|exception| {
                        exception
                            .mechanism
                            .as_ref()
                            .is_some_and(|mechanism| mechanism.handled == Some(false))
                    });
                    let mut clean = sentry::protocol::Event {
                        event_id: event.event_id,
                        timestamp: event.timestamp,
                        level: event.level,
                        message: Some("application failure".to_owned()),
                        release: Some(crust_core::version::sentry_release().into()),
                        environment: Some("desktop".into()),
                        ..Default::default()
                    };
                    if unhandled {
                        clean.exception = vec![sentry::protocol::Exception {
                            ty: "Panic".to_owned(),
                            mechanism: Some(sentry::protocol::Mechanism {
                                handled: Some(false),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }]
                        .into();
                    }
                    clean.tags.insert("session_id".to_owned(), session.clone());
                    if let Some(operation) = event
                        .tags
                        .get("operation")
                        .filter(|name| matches!(name.as_str(), "save" | "open" | "tool"))
                    {
                        clean.tags.insert("operation".to_owned(), operation.clone());
                    }
                    Some(clean)
                })
                .before_send_log(|mut log| {
                    "application activity".clone_into(&mut log.body);
                    log.attributes.clear();
                    Some(log)
                })
                .before_send_metric(|mut metric| {
                    metric
                        .attributes
                        .retain(|key, _| matches!(key.as_ref(), "operation" | "success"));
                    Some(metric)
                }),
        )
    }
}

/// Closed vocabulary prevents paths, drawing content, or arbitrary text in events.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    /// Saving a PNG document.
    Save,
    /// Opening a PNG document.
    Open,
    /// Selecting a drawing tool.
    Tool,
}

#[cfg(not(target_arch = "wasm32"))]
impl Event {
    const fn name(self) -> &'static str {
        match self {
            Self::Save => "save",
            Self::Open => "open",
            Self::Tool => "tool",
        }
    }
}

/// Owns telemetry resources for one application session.
#[cfg(not(target_arch = "wasm32"))]
pub struct Telemetry {
    session: uuid::Uuid,
    analytics: Option<Worker>,
    key: String,
    hub: Option<Arc<sentry::Hub>>,
}

#[cfg(not(target_arch = "wasm32"))]
impl Telemetry {
    /// Starts a telemetry session.
    ///
    /// # Errors
    ///
    /// Returns an error if a background worker cannot start.
    pub fn new(config: Config) -> std::io::Result<Self> {
        let hub = config.sentry_options().map(|options| {
            let client = Arc::new(sentry::Client::from(sentry::apply_defaults(options)));
            let hub = Arc::new(sentry::Hub::new(
                Some(client),
                Arc::new(sentry::Scope::default()),
            ));
            hub.start_session();
            hub
        });
        let (analytics, key) = if let Some((host, key)) = config.analytics {
            (Some(Worker::new(host)?), key)
        } else {
            (None, String::new())
        };
        tracing::info!(session_id = %config.session, telemetry = config.consent, "session started");
        Ok(Self {
            session: config.session,
            analytics,
            key,
            hub,
        })
    }

    /// Records a content-free operation result.
    pub fn record(&self, event: Event, success: bool, elapsed: Duration) {
        let event = event.name();
        tracing::info!(
            operation = event,
            success,
            duration_ms = elapsed.as_secs_f64() * 1000.0,
            "operation completed"
        );
        if let Some(hub) = &self.hub {
            sentry::Hub::run(Arc::clone(hub), || record_sentry(event, success, elapsed));
        }
        if let Some(worker) = &self.analytics {
            worker.record(
                serde_json::json!({
                    "api_key": self.key,
                    "event": event,
                    "properties": {
                        "distinct_id": self.session.to_string(),
                        "$process_person_profile": false,
                        "$geoip_disable": true,
                        "success": success,
                        "duration_ms": elapsed.as_secs_f64() * 1000.0,
                        "release": crust_core::version::release_version()
                    }
                })
                .to_string(),
            );
        }
    }

    /// Waits at most `timeout` for queued events.
    #[must_use]
    pub fn flush(&self, timeout: Duration) -> bool {
        let started = std::time::Instant::now();
        let analytics = self
            .analytics
            .as_ref()
            .is_none_or(|worker| worker.flush(timeout));
        let sentry = self
            .hub
            .as_ref()
            .and_then(|hub| hub.client())
            .is_none_or(|client| client.flush(Some(timeout.saturating_sub(started.elapsed()))));
        analytics && sentry
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for Telemetry {
    fn drop(&mut self) {
        if let Some(hub) = &self.hub {
            hub.end_session();
            if let Some(client) = hub.client() {
                client.close(Some(Duration::from_secs(2)));
            }
        }
    }
}

/// Sends one operation's metrics, transaction, and failure event to the current hub.
#[cfg(not(target_arch = "wasm32"))]
fn record_sentry(event: &'static str, success: bool, elapsed: Duration) {
    sentry::metrics::counter("crust.operations", 1)
        .attribute("operation", event)
        .attribute("success", success)
        .capture();
    sentry::metrics::distribution("crust.operation.duration", elapsed.as_secs_f64() * 1000.0)
        .unit(sentry::protocol::Unit::Millisecond)
        .attribute("operation", event)
        .capture();
    let now = std::time::SystemTime::now();
    let transaction = sentry::start_transaction_with_timestamp(
        sentry::TransactionContext::new(event, "desktop.operation"),
        now.checked_sub(elapsed).unwrap_or(now),
    );
    // The release-health dashboard derives the success rate from
    // `1 - failure_rate()`, which reads this status.
    transaction.set_status(if success {
        sentry::protocol::SpanStatus::Ok
    } else {
        sentry::protocol::SpanStatus::InternalError
    });
    transaction.finish();
    if !success {
        sentry::with_scope(
            |scope| scope.set_tag("operation", event),
            || {
                sentry::capture_message("application failure", sentry::Level::Error);
            },
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
static GLOBAL: OnceLock<Telemetry> = OnceLock::new();

/// Initializes process telemetry once. Configuration errors leave the app usable.
#[cfg(not(target_arch = "wasm32"))]
pub fn initialize() {
    crate::logging::initialize();
    let prefs = crate::preferences::load_user_preferences();
    if let Ok(telemetry) = Telemetry::new(Config::from_os_lookup_with_preference(
        |key| std::env::var_os(key),
        prefs.telemetry_opt_in,
    )) {
        let _ = GLOBAL.set(telemetry);
    } else {
        tracing::warn!("telemetry initialization failed");
    }
}

/// Runs the desktop event loop with its session's Sentry hub.
#[cfg(not(target_arch = "wasm32"))]
pub fn run<T>(operation: impl FnOnce() -> T) -> T {
    if let Some(hub) = GLOBAL.get().and_then(|telemetry| telemetry.hub.as_ref()) {
        sentry::Hub::run(Arc::clone(hub), operation)
    } else {
        operation()
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
std::thread_local! {
    static TEST_EVENTS: std::cell::RefCell<Vec<(Event, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Captures `(Event, success)` calls made through [`record`] on the current thread during tests.
#[cfg(all(test, not(target_arch = "wasm32")))]
pub(crate) fn capture_test_events<T>(operation: impl FnOnce() -> T) -> (T, Vec<(Event, bool)>) {
    TEST_EVENTS.with(|events| events.borrow_mut().clear());
    let output = operation();
    let captured = TEST_EVENTS.with(|events| std::mem::take(&mut *events.borrow_mut()));
    (output, captured)
}

/// Records an operation in the process session, if initialized.
#[cfg(not(target_arch = "wasm32"))]
pub fn record(event: Event, success: bool, elapsed: Duration) {
    #[cfg(test)]
    TEST_EVENTS.with(|events| events.borrow_mut().push((event, success)));
    if let Some(telemetry) = GLOBAL.get() {
        telemetry.record(event, success, elapsed);
    }
}

/// No-op telemetry recorder for browser WebAssembly builds without native transport.
#[cfg(target_arch = "wasm32")]
pub const fn record(_event: Event, _success: bool, _elapsed: std::time::Duration) {}

/// Flushes queued events with a bounded wait before process exit.
#[cfg(not(target_arch = "wasm32"))]
pub fn shutdown() {
    if let Some(telemetry) = GLOBAL.get() {
        if let Some(hub) = &telemetry.hub {
            hub.end_session();
        }
        let _ = telemetry.flush(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    use super::{Config, record_sentry};
    #[cfg(not(target_arch = "wasm32"))]
    use std::time::Duration;

    #[cfg(not(target_arch = "wasm32"))]
    fn transaction_statuses(envelopes: &[sentry::Envelope]) -> Vec<(String, String)> {
        envelopes
            .iter()
            .flat_map(sentry::Envelope::items)
            .filter_map(|item| match item {
                sentry::protocol::EnvelopeItem::Transaction(transaction) => {
                    let json = serde_json::to_value(transaction).expect("transaction JSON");
                    assert!(json["extra"].is_null(), "unexpected extra: {json}");
                    assert!(json["tags"].is_null(), "unexpected tags: {json}");
                    assert!(json["user"].is_null(), "unexpected user: {json}");
                    assert!(
                        json["contexts"]["trace"]["data"].is_null(),
                        "unexpected trace data: {json}"
                    );
                    Some((
                        json["transaction"].as_str().expect("name").to_owned(),
                        json["contexts"]["trace"]["status"]
                            .as_str()
                            .expect("status")
                            .to_owned(),
                    ))
                }
                _ => None,
            })
            .collect()
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn preference_consent_defaults_off_and_honors_env_overrides() {
        let dsn = "https://public@sentry.invalid/1";
        // Preference off, no env -> disabled.
        let default_off = Config::from_lookup_with_preference(
            |key| (key == "CRUST_SENTRY_DSN").then(|| dsn.to_owned()),
            false,
        );
        assert!(!default_off.enabled());
        assert!(default_off.sentry_options().is_none());

        // Preference on, no env -> enabled with valid DSN.
        let pref_on = Config::from_lookup_with_preference(
            |key| (key == "CRUST_SENTRY_DSN").then(|| dsn.to_owned()),
            true,
        );
        assert!(pref_on.enabled());
        assert!(pref_on.sentry_options().is_some());

        // Explicit CRUST_TELEMETRY=0 overrides persisted opt-in to disabled.
        let env_off = Config::from_lookup_with_preference(
            |key| match key {
                "CRUST_TELEMETRY" => Some("0".to_owned()),
                "CRUST_SENTRY_DSN" => Some(dsn.to_owned()),
                _ => None,
            },
            true,
        );
        assert!(!env_off.enabled());
        assert!(env_off.sentry_options().is_none());

        // Explicit CRUST_TELEMETRY=1 overrides persisted opt-out to enabled.
        let env_on = Config::from_lookup_with_preference(
            |key| match key {
                "CRUST_TELEMETRY" => Some("1".to_owned()),
                "CRUST_SENTRY_DSN" => Some(dsn.to_owned()),
                _ => None,
            },
            false,
        );
        assert!(env_on.enabled());
        assert!(env_on.sentry_options().is_some());

        assert_eq!(Config::env_consent_override_os(|_| None), None);
        assert_eq!(
            Config::env_consent_override_os(|k| {
                (k == "CRUST_TELEMETRY").then(|| std::ffi::OsString::from("0"))
            }),
            Some(false)
        );
        assert_eq!(
            Config::env_consent_override_os(|k| {
                (k == "CRUST_TELEMETRY").then(|| std::ffi::OsString::from("1"))
            }),
            Some(true)
        );

        #[cfg(unix)]
        {
            use std::ffi::OsString;
            use std::os::unix::ffi::OsStringExt;
            let invalid_os = OsString::from_vec(vec![0xff, 0xfe]);
            assert_eq!(
                Config::env_consent_override_os(|k| {
                    (k == "CRUST_TELEMETRY").then(|| invalid_os.clone())
                }),
                Some(false)
            );
            let cfg = Config::from_os_lookup_with_preference(
                |k| match k {
                    "CRUST_TELEMETRY" => Some(invalid_os.clone()),
                    "CRUST_SENTRY_DSN" => Some(OsString::from(dsn)),
                    _ => None,
                },
                true,
            );
            assert!(!cfg.enabled());
            assert!(cfg.sentry_options().is_none());
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn operation_transactions_carry_success_status() {
        let config = Config::from_lookup(|key| match key {
            "CRUST_TELEMETRY" => Some("1".to_owned()),
            "CRUST_SENTRY_DSN" => Some("https://public@sentry.invalid/1".to_owned()),
            _ => None,
        });
        let options = config
            .sentry_options()
            .expect("opted-in Sentry")
            .traces_sample_rate(1.0);
        let envelopes = sentry::test::with_captured_envelopes_options(
            || {
                record_sentry("save", true, Duration::from_millis(5));
                record_sentry("open", false, Duration::from_millis(7));
            },
            options,
        );
        assert_eq!(
            transaction_statuses(&envelopes),
            vec![
                ("save".to_owned(), "ok".to_owned()),
                ("open".to_owned(), "internal_error".to_owned()),
            ]
        );
    }
}
