use reqwest::{Client, ClientBuilder};
use std::sync::Once;

static INSTALL_PROVIDER: Once = Once::new();

/// reqwest's rustls builds read the process-wide rustls CryptoProvider.
/// RCGen requires `aws-lc-rs` for RSA key generation, so install that same
/// provider once before any reqwest client is built.
pub(crate) fn ensure_tls_provider() {
    INSTALL_PROVIDER.call_once(|| {
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    });
}

pub(crate) fn client() -> Client {
    ensure_tls_provider();
    Client::new()
}

pub(crate) fn client_builder() -> ClientBuilder {
    ensure_tls_provider();
    Client::builder()
}
