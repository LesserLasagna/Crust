//! Bounded background delivery with a fail-open analytics circuit.

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

enum Message {
    Event(String),
    Flush(mpsc::SyncSender<()>),
}

#[expect(
    clippy::redundant_pub_crate,
    reason = "worker is private to the application crate"
)]
pub(super) struct Worker {
    sender: Option<mpsc::SyncSender<Message>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    pub(super) fn new(host: String) -> std::io::Result<Self> {
        let (sender, receiver) = mpsc::sync_channel(32);
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("crust-analytics".to_owned())
            .spawn(move || {
                let agent = ureq::Agent::config_builder()
                    .timeout_global(Some(Duration::from_secs(2)))
                    .max_redirects(0)
                    .build()
                    .new_agent();
                let mut failures = 0_u32;
                let mut retry_at = Instant::now();
                while let Ok(message) = receiver.recv() {
                    if stopped.load(Ordering::Relaxed) {
                        break;
                    }
                    match message {
                        Message::Flush(reply) => {
                            let _ = reply.try_send(());
                        }
                        Message::Event(body) => {
                            if failures >= 3 && Instant::now() < retry_at {
                                continue;
                            }
                            if agent
                                .post(format!("{}/capture/", host.trim_end_matches('/')))
                                .header("Content-Type", "application/json")
                                .send(body.as_bytes())
                                .is_ok()
                            {
                                failures = 0;
                            } else {
                                failures = failures.saturating_add(1);
                                let backoff = 60_u64
                                    .saturating_mul(1_u64 << failures.saturating_sub(3).min(3))
                                    .min(300);
                                retry_at = Instant::now() + Duration::from_secs(backoff);
                                tracing::warn!(failures, "analytics delivery failed");
                            }
                        }
                    }
                }
            })?;
        Ok(Self {
            sender: Some(sender),
            stop,
            thread: Some(thread),
        })
    }

    pub(super) fn record(&self, body: String) {
        if let Some(sender) = &self.sender {
            let _ = sender.try_send(Message::Event(body));
        }
    }

    pub(super) fn flush(&self, timeout: Duration) -> bool {
        let (sender, receiver) = mpsc::sync_channel(1);
        self.sender.as_ref().is_some_and(|queue| {
            queue.try_send(Message::Flush(sender)).is_ok() && receiver.recv_timeout(timeout).is_ok()
        })
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        self.sender.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
