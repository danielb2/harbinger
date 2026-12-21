//! Atom/OPDS 1.2 document building.
//!
//! The codebase builds its XML surfaces (Plex) with `format!` plus the shared
//! `xml_escape`; these feeds follow the same convention. Entry ids are stable
//! `urn:uuid` values derived from the item's MID, so a reader keeps its place
//! across restarts without the catalog ever emitting an internal id.

use crate::harbinger::xml_escape;

/// One `<link>` on a feed or entry.
pub(crate) struct OpdsLink {
    pub(crate) rel: &'static str,
    pub(crate) mime: String,
    pub(crate) href: String,
    pub(crate) title: Option<String>,
}

/// One Atom `<category>` taxonomy value on an entry.
pub(crate) struct OpdsCategory {
    pub(crate) term: String,
    pub(crate) label: String,
    pub(crate) scheme: Option<&'static str>,
}

/// One `<entry>` (or navigation `<entry>`) in a feed.
pub(crate) struct OpdsEntry {
    /// Stable key the entry's `urn:uuid` is derived from (usually the MID).
    pub(crate) id_key: String,
    pub(crate) title: String,
    /// Unix seconds of the last change; falls back to now when unknown.
    pub(crate) updated: Option<u64>,
    pub(crate) author: Option<String>,
    pub(crate) content: Option<String>,
    pub(crate) summary: Option<String>,
    pub(crate) categories: Vec<OpdsCategory>,
    pub(crate) language: Option<String>,
    pub(crate) links: Vec<OpdsLink>,
}

pub(crate) const ACQUISITION_REL: &str = "http://opds-spec.org/acquisition";
pub(crate) const IMAGE_REL: &str = "http://opds-spec.org/image";
pub(crate) const IMAGE_THUMBNAIL_REL: &str = "http://opds-spec.org/image/thumbnail";
pub(crate) const SUBSECTION_REL: &str = "subsection";
pub(crate) const NAVIGATION_MIME: &str =
    "application/atom+xml;profile=opds-catalog;kind=navigation";
pub(crate) const ACQUISITION_MIME: &str =
    "application/atom+xml;profile=opds-catalog;kind=acquisition";

/// A stable `urn:uuid` for one catalog object, derived from its key.
pub(crate) fn entry_id(id_key: &str) -> String {
    let uuid = uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_URL,
        format!("harbinger:opds:{id_key}").as_bytes(),
    );
    format!("urn:uuid:{uuid}")
}

fn rfc3339(seconds: Option<u64>) -> String {
    seconds
        .and_then(|seconds| chrono::DateTime::from_timestamp(seconds as i64, 0))
        .map(|moment| moment.to_rfc3339())
        .unwrap_or_else(|| chrono::Utc::now().to_rfc3339())
}

fn render_link(link: &OpdsLink) -> String {
    let mut rendered = format!(
        r#"<link rel="{rel}" type="{mime}" href="{href}""#,
        rel = xml_escape(link.rel),
        mime = xml_escape(&link.mime),
        href = xml_escape(&link.href),
    );
    if let Some(title) = &link.title {
        rendered.push_str(&format!(" title=\"{}\"", xml_escape(title)));
    }
    rendered.push_str("/>");
    rendered
}

fn render_entry(entry: &OpdsEntry) -> String {
    let mut rendered = format!(
        r#"<entry>
    <id>{}</id>
    <title>{}</title>
    <updated>{}</updated>"#,
        entry_id(&entry.id_key),
        xml_escape(&entry.title),
        rfc3339(entry.updated),
    );
    if let Some(author) = &entry.author {
        rendered.push_str(&format!(
            "\n    <author><name>{}</name></author>",
            xml_escape(author)
        ));
    }
    if let Some(language) = &entry.language {
        rendered.push_str(&format!(
            "\n    <dc:language>{}</dc:language>",
            xml_escape(language)
        ));
    }
    if let Some(summary) = &entry.summary {
        let trimmed = summary.trim();
        if !trimmed.is_empty() {
            rendered.push_str(&format!(
                "\n    <summary type=\"text\">{}</summary>",
                xml_escape(trimmed)
            ));
        }
    }
    if let Some(content) = &entry.content {
        let trimmed = content.trim();
        if !trimmed.is_empty() {
            rendered.push_str(&format!(
                "\n    <content type=\"text\">{}</content>",
                xml_escape(trimmed)
            ));
        }
    }
    for category in &entry.categories {
        let mut element = format!(
            "\n    <category term=\"{}\" label=\"{}\"",
            xml_escape(&category.term),
            xml_escape(&category.label),
        );
        if let Some(scheme) = category.scheme {
            element.push_str(&format!(r#" scheme="{}""#, xml_escape(scheme)));
        }
        element.push_str("/>");
        rendered.push_str(&element);
    }
    for link in &entry.links {
        rendered.push_str(&format!("\n    {}", render_link(link)));
    }
    rendered.push_str("\n  </entry>");
    rendered
}

/// Render one OPDS feed. `self_href` and `start_href` are the navigation
/// links; `extra_links` carries feed-level links such as the search template.
pub(crate) fn render_feed(
    title: &str,
    id_key: &str,
    mime: &str,
    self_href: &str,
    start_href: &str,
    extra_links: &[OpdsLink],
    entries: &[OpdsEntry],
) -> String {
    let mut rendered = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:dc="http://purl.org/dc/elements/1.1/" xml:lang="en">
  <id>{}</id>
  <title>{}</title>
  <updated>{}</updated>
  <link rel="self" type="{}" href="{}"/>
  <link rel="start" type="{}" href="{}"/>"#,
        entry_id(id_key),
        xml_escape(title),
        rfc3339(None),
        mime,
        xml_escape(self_href),
        mime,
        xml_escape(start_href),
    );
    for link in extra_links {
        rendered.push_str(&format!("\n  {}", render_link(link)));
    }
    rendered.push_str(
        r#"
  <author><name>harbinger</name></author>"#,
    );
    for entry in entries {
        rendered.push('\n');
        rendered.push_str(&render_entry(entry));
    }
    rendered.push_str("\n</feed>\n");
    rendered
}