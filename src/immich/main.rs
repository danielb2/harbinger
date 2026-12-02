#[path = "api.rs"]
pub(crate) mod api;

pub(crate) use api::router;

#[cfg(test)]
#[path = "../../tests/unit/immich_endpoints.rs"]
mod tests;
