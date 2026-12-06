/// The PMS version Harbinger impersonates toward Plex clients: the
/// `X-Plex-Version` header, `PlexMediaServer/...` user agents, discovery
/// announcements, and the version fields in Plex JSON/XML responses.
pub(crate) const PMS_VERSION: &str = "1.43.4.10903-e5521bd8c";

#[path = "api.rs"]
pub(crate) mod api;
#[path = "plex_remux.rs"]
pub(crate) mod plex_remux;
#[path = "plex_tls.rs"]
pub(crate) mod plex_tls;
