//! Outbound provider HTTP endpoints.
//!
//! Every provider fetch (metadata providers, TMDB) goes through
//! [`endpoint`], the single redirect seam for the test suite: in `cfg(test)`
//! builds the test suite can point provider URLs at a local mock server, so
//! tests never depend on the network. Production builds fetch the URL
//! unchanged; the override machinery is not compiled into them at all.

/// The URL to actually fetch. In `cfg(test)` builds the provider endpoints
/// can be redirected to a local mock server (`set_test_url_override`); in
/// production builds this always returns `url`.
pub(crate) fn endpoint(url: &str) -> String {
    #[cfg(test)]
    {
        let overrides =
            TEST_URL_OVERRIDES.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some((prefix, replacement)) = overrides
            .iter()
            .find(|(prefix, _)| url.starts_with(prefix.as_str()))
        {
            return format!("{}{}", replacement, &url[prefix.len()..]);
        }
    }
    url.to_owned()
}

/// Provider URL redirects for the test suite; not compiled into production.
#[cfg(test)]
static TEST_URL_OVERRIDES: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Redirect every provider URL starting with `prefix` to `replacement`
/// (test builds only).
#[cfg(test)]
pub(crate) fn set_test_url_override(prefix: &str, replacement: &str) {
    TEST_URL_OVERRIDES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .push((prefix.to_owned(), replacement.to_owned()));
}

/// Remove all provider URL overrides (test builds only).
#[cfg(test)]
pub(crate) fn clear_test_url_overrides() {
    TEST_URL_OVERRIDES
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clear();
}
