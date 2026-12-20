#[path = "api.rs"]
pub(crate) mod api;
#[path = "catalog.rs"]
pub(crate) mod catalog;
mod huffcdic;
#[path = "matching.rs"]
pub(crate) mod matching;
#[path = "metadata.rs"]
pub(crate) mod metadata;
#[path = "mobi.rs"]
pub(crate) mod mobi;
#[path = "progress.rs"]
pub(crate) mod progress;
#[path = "reader.rs"]
pub(crate) mod reader;

pub(crate) use api::routes;

#[cfg(test)]
#[path = "../../tests/unit/book_tests.rs"]
mod tests;
