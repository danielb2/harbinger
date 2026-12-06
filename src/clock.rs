//! "What time is it now" — one source of the current Unix time for every
//! listener, so timestamp semantics (seconds vs millis, pre-epoch fallback)
//! are decided once instead of per call site.

use std::time::{SystemTime, UNIX_EPOCH};

/// Unix seconds since the epoch; zero when the system clock is before the
/// epoch.
pub(crate) fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

/// Unix milliseconds since the epoch; zero when the system clock is before
/// the epoch.
pub(crate) fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}
