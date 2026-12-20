#![recursion_limit = "256"]

#[path = "audiobookshelf/main.rs"]
mod audiobookshelf;
#[path = "books/main.rs"]
mod books;
#[path = "catalog_cache.rs"]
pub(crate) mod catalog_cache;
#[path = "clock.rs"]
pub(crate) mod clock;
#[path = "harbinger/main.rs"]
mod harbinger;
#[path = "http.rs"]
pub(crate) mod http;
#[path = "immich/main.rs"]
mod immich;
#[path = "mcp/mod.rs"]
pub(crate) mod mcp;
#[path = "media_store.rs"]
pub(crate) mod media_store;
#[path = "net.rs"]
pub(crate) mod net;
#[path = "opds/mod.rs"]
pub(crate) mod opds;
#[path = "progress.rs"]
pub(crate) mod progress;
#[path = "plex/main.rs"]
mod plex;

#[cfg(test)]
pub(crate) use harbinger::{metadata_scan_assets_only, scan_library_inventory};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    harbinger::run().await
}
