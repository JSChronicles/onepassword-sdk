//! Optional process-wide HTTP counters and tracing. No subscriber is installed.
//! Measurements stop at response headers and exclude body reads and decoding.
use std::{
    sync::atomic::{AtomicU64, Ordering::Relaxed},
    time::Duration,
};

static ATTEMPTS: AtomicU64 = AtomicU64::new(0);
static FAILURES: AtomicU64 = AtomicU64::new(0);
static RETRIES: AtomicU64 = AtomicU64::new(0);
static RATE_LIMITS: AtomicU64 = AtomicU64::new(0);
static MICROS: AtomicU64 = AtomicU64::new(0);

/// Cumulative counters shared by SDK clients in the process.
#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    /// Completed HTTP attempts including retries.
    pub attempts: u64,
    /// Transport failures and non-success statuses.
    pub failures: u64,
    /// Completed additional attempts.
    pub retries: u64,
    /// Responses with status 429.
    pub rate_limits: u64,
    /// Total time through response headers, excluding retry delays.
    pub elapsed: Duration,
}

/// Read the counters. Individual values may change during the snapshot.
pub fn snapshot() -> Metrics {
    Metrics {
        attempts: ATTEMPTS.load(Relaxed),
        failures: FAILURES.load(Relaxed),
        retries: RETRIES.load(Relaxed),
        rate_limits: RATE_LIMITS.load(Relaxed),
        elapsed: Duration::from_micros(MICROS.load(Relaxed)),
    }
}

pub(crate) fn record(
    method: &reqwest::Method,
    attempt: u8,
    status: Option<reqwest::StatusCode>,
    elapsed: Duration,
) {
    let code = status.map_or(0, |s| s.as_u16());
    let micros = elapsed.as_micros() as u64;
    ATTEMPTS.fetch_add(1, Relaxed);
    MICROS.fetch_add(micros, Relaxed);
    if attempt > 0 {
        RETRIES.fetch_add(1, Relaxed);
    }
    if !(200..300).contains(&code) {
        FAILURES.fetch_add(1, Relaxed);
    }
    if code == 429 {
        RATE_LIMITS.fetch_add(1, Relaxed);
    }
    tracing::debug!(target:"onepassword_sdk::http",method=method.as_str(),status=code,retry=attempt,elapsed_us=micros,"HTTP attempt completed");
}
