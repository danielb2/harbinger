//! Harbinger's OPDS catalog surface.
//!
//! OPDS is not a compatibility listener: like MCP, it is one route tree on
//! Harbinger's own web surface (`/opds` on the web/admin port), next to the
//! admin API. The Plex, Audiobookshelf, and Immich listeners never serve OPDS
//! routes (`@rules.protocol_isolation`).
//!
//! The catalog exposes the ebook and audiobook libraries to OPDS reader apps
//! as Atom feeds. The first level groups by library: the root navigation
//! document lists the enabled libraries, and each library's landing offers
//! All, Recent, Random, Authors, Series, and Genres scoped to that library.
//! The global catalog, taxonomy, recent, and random feeds remain reachable
//! for existing readers. A search feed and cover/acquisition routes serve the
//! same stored files the web UI serves. Readers authenticate with HTTP Basic
//! using their Harbinger web account.

pub(crate) mod auth;
pub(crate) mod feeds;
pub(crate) mod routes;
pub(crate) mod web;

#[cfg(test)]
#[path = "../../tests/unit/opds_tests.rs"]
mod tests;

use crate::harbinger::AppState;
use axum::{Router, middleware};
use axum::routing::get;

/// Build the OPDS route tree. Mounted on the web listener only.
pub(crate) fn router(state: AppState) -> Router {
    Router::new()
        .route("/opds", get(routes::root_document))
        .route("/opds/catalog", get(routes::catalog_feed))
        .route("/opds/authors", get(routes::authors_feed))
        .route("/opds/series", get(routes::series_feed))
        .route("/opds/genres", get(routes::genres_feed))
        .route("/opds/recent", get(routes::recent_feed))
        .route("/opds/random", get(routes::random_feed))
        .route("/opds/search", get(routes::search_feed))
        .route("/opds/library/:section", get(routes::library_feed))
        .route("/opds/library/:section/all", get(routes::library_catalog_feed))
        .route("/opds/library/:section/recent", get(routes::library_recent_feed))
        .route("/opds/library/:section/random", get(routes::library_random_feed))
        .route("/opds/library/:section/authors", get(routes::library_authors_feed))
        .route("/opds/library/:section/series", get(routes::library_series_feed))
        .route("/opds/library/:section/genres", get(routes::library_genres_feed))
        .route("/opds/cover/:id", get(routes::cover))
        .route("/opds/acquire/:id", get(routes::acquire_book))
        .route("/opds/acquire/:id/:track", get(routes::acquire_track))
        .layer(middleware::from_fn_with_state(state.clone(), auth::require_basic_auth))
        .with_state(state)
}