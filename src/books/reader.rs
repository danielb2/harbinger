use super::catalog::Book;
// One pure-Rust engine handles every supported ebook format. This keeps the
// catalog, reader, metadata, and asset paths identical across EPUB, PDF,
// MOBI/AZW/AZW3, CBZ, and FB2.
use ebook_rs::Book as EbookBook;
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

const DOCUMENT_CACHE_SIZE: usize = 4;
/// A Markdown line longer than this comes from an extractor that collapsed a
/// page's wrapped lines into one paragraph, not from normal hard-wrapped text.
const PDF_COLLAPSED_LINE_CHARS: usize = 240;

static DOCUMENT_CACHE: OnceLock<Mutex<Vec<(String, Arc<EbookBook>)>>> = OnceLock::new();
static PDF_DOCUMENT_CACHE: OnceLock<Mutex<Vec<(String, Arc<unpdf::Document>)>>> = OnceLock::new();

fn document_for(book: &Book) -> Result<Arc<EbookBook>, String> {
    let cache = DOCUMENT_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(cache) = cache.lock() {
        if let Some((_, document)) = cache.iter().find(|(id, _)| id == &book.id) {
            return Ok(document.clone());
        }
    }
    let document = Arc::new(super::mobi::open_book(&book.path, &book.format)?);
    if let Ok(mut cache) = cache.lock() {
        cache.retain(|(id, _)| id != &book.id);
        cache.push((book.id.clone(), document.clone()));
        if cache.len() > DOCUMENT_CACHE_SIZE {
            cache.remove(0);
        }
    }
    Ok(document)
}

fn pdf_document_for(book: &Book) -> Result<Arc<unpdf::Document>, String> {
    let cache = PDF_DOCUMENT_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(cache) = cache.lock() {
        if let Some((_, document)) = cache.iter().find(|(id, _)| id == &book.id) {
            return Ok(document.clone());
        }
    }
    let bytes = std::fs::read(&book.path).map_err(|error| error.to_string())?;
    let document = Arc::new(unpdf::parse_bytes(&bytes).map_err(|error| error.to_string())?);
    if let Ok(mut cache) = cache.lock() {
        cache.retain(|(id, _)| id != &book.id);
        cache.push((book.id.clone(), document.clone()));
        if cache.len() > DOCUMENT_CACHE_SIZE {
            cache.remove(0);
        }
    }
    Ok(document)
}

static PDF_BACKEND_CACHE: OnceLock<Mutex<Vec<(String, Arc<unpdf::parser::backend::RawBackend>)>>> =
    OnceLock::new();

fn pdf_backend_for(book: &Book) -> Result<Arc<unpdf::parser::backend::RawBackend>, String> {
    let cache = PDF_BACKEND_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(cache) = cache.lock() {
        if let Some((_, backend)) = cache.iter().find(|(id, _)| id == &book.id) {
            return Ok(backend.clone());
        }
    }
    let bytes = std::fs::read(&book.path).map_err(|error| error.to_string())?;
    let backend = Arc::new(
        unpdf::parser::backend::RawBackend::load_bytes(&bytes)
            .map_err(|error| error.to_string())?,
    );
    if let Ok(mut cache) = cache.lock() {
        cache.retain(|(id, _)| id != &book.id);
        cache.push((book.id.clone(), backend.clone()));
        if cache.len() > DOCUMENT_CACHE_SIZE {
            cache.remove(0);
        }
    }
    Ok(backend)
}

fn pdf_render_options(page_number: u32) -> unpdf::RenderOptions {
    unpdf::RenderOptions::default()
        .with_pages(unpdf::PageSelection::Pages(vec![page_number]))
        // Extracted lines are `LineBreak`s inside a paragraph. Without this,
        // unpdf joins them with spaces and a page of dialogue renders as one
        // run-on blob; with it each line becomes a hard break in the Markdown.
        .with_line_breaks(true)
}

fn escape_pdf_markdown(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' | '`' | '*' | '_' | '[' | ']' | '|' => {
                escaped.push('\\');
                escaped.push(character);
            }
            other => escaped.push(other),
        }
    }
    escaped
}

/// Build Markdown from unpdf's line-level model. Its page renderer joins the
/// lines of one text block with spaces, so a page of dialogue came out as a
/// single glob. Re-read the lines, group them into paragraphs — a first-line
/// indent or the block split the layout already found — and reflow each
/// paragraph's wrapped lines.
fn pdf_blocks_markdown(blocks: &[unpdf::parser::TextBlock]) -> String {
    use unpdf::parser::BlockType;
    let mut markdown = String::new();
    for block in blocks {
        if block.lines.is_empty() {
            continue;
        }
        let margin = block
            .lines
            .iter()
            .map(|line| line.x)
            .fold(f32::MAX, f32::min);
        let mut paragraphs: Vec<String> = Vec::new();
        let mut current = String::new();
        for line in &block.lines {
            let text = line.text();
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            // A first line set in from the block's left margin starts a new
            // paragraph; its wrapped lines return to the margin.
            let indented = (line.x - margin) > line.font_size.max(1.0) * 0.5;
            if !current.is_empty() && indented {
                paragraphs.push(std::mem::take(&mut current));
            }
            if !current.is_empty() && !current.ends_with('-') {
                current.push(' ');
            }
            current.push_str(text);
        }
        if !current.is_empty() {
            paragraphs.push(current);
        }
        for (index, paragraph) in paragraphs.iter().enumerate() {
            if index == 0 && block.block_type == BlockType::Heading {
                let level = block.heading_level.clamp(1, 6);
                markdown.push_str(&"#".repeat(level as usize));
                markdown.push(' ');
            }
            markdown.push_str(&escape_pdf_markdown(paragraph));
            markdown.push_str("\n\n");
        }
    }
    markdown
}

/// Fallback for pages whose Markdown came out as one line: re-read the page's
/// line model and group it back into paragraphs.
fn pdf_line_markdown(book: &Book, page_number: u32) -> Result<String, String> {
    let backend = pdf_backend_for(book)?;
    let mut analyzer = unpdf::parser::LayoutAnalyzer::new(backend.as_ref());
    let blocks = analyzer
        .extract_page_blocks(page_number)
        .map_err(|error| error.to_string())?;
    Ok(pdf_blocks_markdown(&blocks))
}

/// Whether a page's Markdown has a run-on line, even if a heading or another
/// short block keeps it from being a single line.
fn pdf_markdown_is_collapsed(markdown: &str) -> bool {
    markdown
        .lines()
        .any(|line| line.trim().chars().count() > PDF_COLLAPSED_LINE_CHARS)
}

/// PDF extraction yields Markdown per page. Render it as HTML so headings,
/// emphasis, links, lists, and tables read as formatted text instead of
/// literal Markdown syntax (the previous one-line-at-a-time conversion left
/// inline formatting and tables visible as source).
fn pdf_markdown_html(markdown: &str, page_number: u32) -> String {
    use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    // PDF image resources are not exposed as reader assets, so their
    // `![alt](resource)` links would render as broken images. Keep the alt
    // text and drop the image markup.
    let parser = Parser::new_ext(markdown, options).filter_map(|event| match event {
        Event::Start(Tag::Image { .. }) | Event::End(TagEnd::Image) => None,
        other => Some(other),
    });
    let mut html = String::new();
    pulldown_cmark::html::push_html(&mut html, parser);
    format!(r#"<div data-pdf-page="{page_number}">{html}</div>"#)
}

fn render_pdf_chapter(book: &Book, chapter: usize) -> Result<(String, usize), String> {
    let document = pdf_document_for(book)?;
    let count = document.page_count() as usize;
    if count == 0 {
        return Err(format!("This {} has no readable pages.", book.format));
    }
    let chapter = chapter.min(count - 1);
    let page = document
        .pages
        .get(chapter)
        .ok_or_else(|| format!("Page {} is missing from this {}.", chapter + 1, book.format))?;
    let options = pdf_render_options(page.number);
    let markdown = unpdf::render::to_markdown(document.as_ref(), &options)
        .map_err(|error| error.to_string())?;
    let markdown = ebook_rs::pdf::reflow_two_column_markdown(&markdown);
    // Some PDFs collapse a whole page into one text block, which the page
    // renderer writes as one very long Markdown line (a heading can keep the
    // page from being literally one line). Re-read the page's line model so
    // its printed paragraphs survive.
    let markdown = if pdf_markdown_is_collapsed(&markdown) {
        pdf_line_markdown(book, page.number).unwrap_or(markdown)
    } else {
        markdown
    };
    Ok((pdf_markdown_html(&markdown, page.number), count))
}

pub(crate) fn render_chapter(
    book: &Book,
    chapter: usize,
    asset_base: &str,
) -> Result<(String, usize), String> {
    if book.format.eq_ignore_ascii_case("PDF") {
        // Use the Markdown-aware path, but fall back to the shared ebook
        // document (which repairs some indirect page trees) when a PDF cannot
        // be parsed or rendered here.
        if let Ok((html, count)) = render_pdf_chapter(book, chapter) {
            return Ok((sanitize_chapter(&html, asset_base), count));
        }
    }
    let document = document_for(book)?;
    let count = document.sections().len();
    if count == 0 {
        return Err(format!("This {} has no readable pages.", book.format));
    }
    let chapter = chapter.min(count - 1);
    let section = document
        .get_section(chapter)
        .map_err(|error| error.to_string())?;
    let content = if section.processed_html.trim().is_empty() {
        section.raw_html
    } else {
        section.processed_html
    };
    let content = if super::mobi::is_mobi_family(&book.format) {
        normalize_mobi_image_sources(&document, &content)
    } else {
        content
    };
    Ok((sanitize_chapter(&content, asset_base), count))
}

fn sanitize_chapter(content: &str, asset_base: &str) -> String {
    let body = body_fragment(content);
    let mut body = rewrite_src_attributes(body, asset_base);
    // Chapter-internal links cannot be resolved by the reader yet; keep the
    // text but do not send the browser to a dead route.
    body = body
        .replace("href=\"", "data-href=\"")
        .replace("href='", "data-href='");
    let mut builder = ammonia::Builder::default();
    builder
        .add_url_schemes(std::iter::once("data"))
        .add_tags([
            "img",
            "figure",
            "figcaption",
            "section",
            "article",
            "header",
            "footer",
            "aside",
            "table",
            "thead",
            "tbody",
            "tfoot",
            "tr",
            "td",
            "th",
            "caption",
        ])
        .add_tag_attributes("img", &["src", "alt", "title", "width", "height"])
        .add_tag_attributes("td", &["colspan", "rowspan"])
        .add_tag_attributes("th", &["colspan", "rowspan"]);
    builder.clean(&body).to_string()
}

/// Walk an HTML fragment rewriting every `src="…"` / `src='…'` attribute
/// value through `resolve`, leaving everything else byte-for-byte intact.
/// One scanner for both the EPUB asset rewrite and the MOBI image-key
/// normalization so the two surfaces cannot drift on quoting or on
/// unterminated attributes.
fn map_src_attributes(html: &str, resolve: impl Fn(&str) -> String) -> String {
    let mut output = String::with_capacity(html.len());
    let mut index = 0;
    while index < html.len() {
        let rest = &html[index..];
        let (prefix_len, quote) = if rest.starts_with("src=\"") {
            (5, '"')
        } else if rest.starts_with("src='") {
            (5, '\'')
        } else {
            let character = rest.chars().next().unwrap_or(' ');
            output.push(character);
            index += character.len_utf8();
            continue;
        };
        output.push_str(&rest[..prefix_len]);
        let after = &rest[prefix_len..];
        let Some(end) = after.find(quote) else {
            output.push_str(after);
            break;
        };
        output.push_str(&resolve(&after[..end]));
        output.push(quote);
        index += prefix_len + end + 1;
    }
    output
}

fn rewrite_src_attributes(html: &str, asset_base: &str) -> String {
    map_src_attributes(html, |value| {
        if value.is_empty()
            || value.starts_with("data:")
            || value.starts_with("http:")
            || value.starts_with("https:")
            || value.starts_with("//")
            || value.starts_with(asset_base)
        {
            value.to_owned()
        } else {
            format!("{asset_base}/{}", value.trim_start_matches('/'))
        }
    })
}

fn normalize_mobi_image_sources(document: &EbookBook, content: &str) -> String {
    if !content.contains("src=") {
        return content.to_owned();
    }
    let keys = document
        .archive()
        .files()
        .keys()
        .cloned()
        .collect::<Vec<_>>();
    let section_htmls = document.sections().iter().map(|section| {
        if section.processed_html.trim().is_empty() {
            section.raw_html.as_str()
        } else {
            section.processed_html.as_str()
        }
    });
    let assignments = mobi_image_assignments(&keys, section_htmls);
    map_src_attributes(content, |value| {
        mobi_image_key(&keys, value)
            .or_else(|| assignments.get(value).cloned())
            .unwrap_or_else(|| value.to_owned())
    })
}

/// The `src` attribute values of a fragment, in document order. The same
/// scanner contract as `map_src_attributes` so a value collected here is
/// rewritten there.
fn src_attribute_values(html: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut index = 0;
    while index < html.len() {
        let rest = &html[index..];
        let (prefix_len, quote) = if rest.starts_with("src=\"") {
            (5, '"')
        } else if rest.starts_with("src='") {
            (5, '\'')
        } else {
            let character = rest.chars().next().unwrap_or(' ');
            index += character.len_utf8();
            continue;
        };
        let after = &rest[prefix_len..];
        let Some(end) = after.find(quote) else { break };
        values.push(after[..end].to_owned());
        index += prefix_len + end + 1;
    }
    values
}

/// Image record keys of an archive in record order. ebook-rs numbers MOBI
/// image records `img_NNNN.<ext>`; sorting by that number recovers the order
/// the references were numbered in, which the archive key order loses.
fn mobi_image_record_keys(keys: &[String]) -> Vec<String> {
    let mut images: Vec<(u64, String)> = keys
        .iter()
        .filter(|key| {
            key.rsplit_once('.').is_some_and(|(_, extension)| {
                matches!(
                    extension.to_ascii_lowercase().as_str(),
                    "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp"
                )
            })
        })
        .map(|key| {
            let number = key
                .rsplit_once("img_")
                .and_then(|(_, rest)| rest.split('.').next())
                .and_then(|digits| digits.parse::<u64>().ok())
                .unwrap_or(u64::MAX);
            (number, key.clone())
        })
        .collect();
    images.sort_by(|left, right| {
        left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1))
    });
    images.into_iter().map(|(_, key)| key).collect()
}

/// Retail MOBI HTML can reference an image by its original filename, which
/// the archive re-keying (`img_NNNN.<ext>`) loses, so the reference 404s at
/// the asset route. The image records were numbered in reference order, so
/// each reference that no resolvable src claims — in first-appearance order —
/// takes the next unreferenced record. References with no record left stay
/// unresolved (the previous behavior).
fn mobi_image_assignments<'a>(
    keys: &[String],
    section_htmls: impl Iterator<Item = &'a str>,
) -> HashMap<String, String> {
    let mut referenced: HashSet<String> = HashSet::new();
    let mut unresolved: Vec<String> = Vec::new();
    for html in section_htmls {
        for value in src_attribute_values(html) {
            if let Some(key) = mobi_image_key(keys, &value) {
                referenced.insert(key);
            } else if !value.starts_with("kindle:embed:")
                && !value.starts_with("data:")
                && !value.starts_with("http:")
                && !value.starts_with("https:")
                && !unresolved.contains(&value)
            {
                unresolved.push(value);
            }
        }
    }
    let mut pool = mobi_image_record_keys(keys)
        .into_iter()
        .filter(|key| !referenced.contains(key));
    let mut assignments = HashMap::new();
    for value in unresolved {
        if let Some(key) = pool.next() {
            assignments.insert(value, key);
        }
    }
    assignments
}

fn mobi_image_key(keys: &[String], value: &str) -> Option<String> {
    let value = value.split('?').next().unwrap_or(value);
    if value.is_empty()
        || value.starts_with("data:")
        || value.starts_with("http:")
        || value.starts_with("https:")
    {
        return None;
    }
    if let Some(hex) = value.strip_prefix("kindle:embed:") {
        let number = usize::from_str_radix(hex, 16).ok()?;
        let needle = format!("img_{number:04}.");
        return keys.iter().find(|key| key.contains(&needle)).cloned();
    }
    let needle = format!("/{}", value.trim_start_matches('/'));
    keys.iter()
        .find(|key| key.as_str() == value || key.as_str().ends_with(&needle))
        .cloned()
}

fn body_fragment(content: &str) -> &str {
    let lower = content.to_ascii_lowercase();
    let Some(start) = lower.find("<body") else {
        return content;
    };
    let Some(open_end) = lower[start..].find('>') else {
        return content;
    };
    let content_start = start + open_end + 1;
    let Some(end) = lower[content_start..].rfind("</body>") else {
        return content;
    };
    &content[content_start..content_start + end]
}

pub(crate) fn document_series(document: &EbookBook) -> Option<String> {
    let location = document.opf().opf_path.clone();
    let xml = document.archive().read_string(&location).ok()?;
    let mut reader = XmlReader::from_str(&xml);
    reader.config_mut().trim_text(true);
    let mut calibre_series = None;
    let mut calibre_index = None;
    let mut collections: Vec<(String, String)> = Vec::new();
    let mut positions: Vec<(String, String)> = Vec::new();
    let mut collecting: Option<(bool, String, String)> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(event)) => {
                if event.local_name().as_ref() == "meta" {
                    let (name, content, property, refines, id) = meta_attributes(&event);
                    if name.as_deref() == Some("calibre:series") {
                        calibre_series = content.clone();
                    } else if name.as_deref() == Some("calibre:series_index") {
                        calibre_index = content.clone();
                    }
                    if let Some(property) = property {
                        if property == "belongs-to-collection" {
                            if let Some(id) = id {
                                collecting = Some((true, id, String::new()));
                            }
                        } else if property == "group-position" {
                            if let Some(refines) = refines {
                                collecting = Some((false, refines, String::new()));
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(event)) => {
                if event.local_name().as_ref() == "meta" {
                    let (name, content, property, refines, id) = meta_attributes(&event);
                    if name.as_deref() == Some("calibre:series") {
                        calibre_series = content.clone();
                    } else if name.as_deref() == Some("calibre:series_index") {
                        calibre_index = content.clone();
                    }
                    if property.as_deref() == Some("belongs-to-collection") {
                        if let (Some(id), Some(content)) = (id, content) {
                            collections.push((id, content));
                        }
                    } else if property.as_deref() == Some("group-position") {
                        if let (Some(refines), Some(content)) = (refines, content) {
                            positions.push((refines, content));
                        }
                    }
                }
            }
            Ok(Event::Text(text)) => {
                if let Some((_, _, value)) = collecting.as_mut() {
                    value.push_str(&text);
                }
            }
            Ok(Event::End(event)) => {
                if event.local_name().as_ref() == "meta" {
                    if let Some((is_collection, id, value)) = collecting.take() {
                        if !value.trim().is_empty() {
                            if is_collection {
                                collections.push((id, value.trim().to_owned()));
                            } else {
                                positions.push((id, value.trim().to_owned()));
                            }
                        }
                    }
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    if let Some(name) = calibre_series {
        let index = calibre_index
            .filter(|index| !index.trim().is_empty())
            .map(|index| format!("#{}", normalize_series_index(index.trim())));
        return Some(match index {
            Some(index) => format!("{name} {index}"),
            None => name,
        });
    }
    for (id, name) in collections {
        let position = positions
            .iter()
            .find(|(refines, _)| refines.trim_start_matches('#') == id)
            .map(|(_, position)| position.trim())
            .filter(|position| !position.is_empty());
        return Some(match position {
            Some(position) => format!("{name} #{}", normalize_series_index(position)),
            None => name,
        });
    }
    None
}

fn meta_attributes(
    event: &quick_xml::events::BytesStart<'_>,
) -> (
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
    Option<String>,
) {
    let mut name = None;
    let mut content = None;
    let mut property = None;
    let mut refines = None;
    let mut id = None;
    for attribute in event.attributes().flatten() {
        let value = attribute.value.to_string();
        match attribute.key.local_name().as_ref() {
            "name" => name = Some(value),
            "content" => content = Some(value),
            "property" => property = Some(value),
            "refines" => refines = Some(value),
            "id" => id = Some(value),
            _ => {}
        }
    }
    (name, content, property, refines, id)
}

fn normalize_series_index(value: &str) -> String {
    let trimmed = value.trim().trim_start_matches('#');
    if let Ok(number) = trimmed.parse::<f64>() {
        if number.fract() == 0.0 {
            return format!("{}", number as i64);
        }
    }
    trimmed.to_owned()
}

pub(crate) fn embedded_cover(book: &Book) -> Option<Vec<u8>> {
    if let Some(cover) = document_for(book)
        .ok()
        .and_then(|document| document.cover_image())
        .map(|(bytes, _)| bytes)
    {
        return Some(cover);
    }
    if super::mobi::is_mobi_family(&book.format) {
        return super::mobi::read_info(&book.path)?.cover;
    }
    None
}

pub(crate) fn read_asset(book: &Book, asset: &str) -> Option<(Vec<u8>, &'static str)> {
    let asset = asset.trim_start_matches('/');
    if asset.is_empty()
        || asset.split('/').any(|part| part == ".." || part == ".")
        || asset.contains('\\')
    {
        return None;
    }
    let document = document_for(book).ok()?;
    if let Ok(result) = document.get_resource_bytes(asset) {
        return Some(result);
    }
    let needle = format!("/{}", asset.trim_start_matches('/'));
    let key = document
        .archive()
        .files()
        .keys()
        .find(|key| key.as_str() == asset || key.as_str().ends_with(&needle))?;
    document.get_resource_bytes(key).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mobi_bare_image_refs_take_unreferenced_records_in_order() {
        let keys = vec![
            "OEBPS/images/img_0001.jpg".to_owned(),
            "OEBPS/images/img_0002.jpg".to_owned(),
            "OEBPS/images/img_0003.jpg".to_owned(),
        ];
        let sections = [
            r#"<img src="butc_9781440653902_msr_cvi_r1.jpg">"#.to_owned(),
            r#"<img src="kindle:embed:0001?mime=image/jpg">"#.to_owned(),
            // The same bare reference again later: one assignment, first appearance.
            r#"<img src='butc_9781440653902_msr_cvi_r1.jpg'>"#.to_owned(),
        ];
        let assignments = mobi_image_assignments(&keys, sections.iter().map(String::as_str));
        // The kindle reference claims img_0001, so the bare reference takes
        // the next unreferenced record in order.
        assert_eq!(
            assignments
                .get("butc_9781440653902_msr_cvi_r1.jpg")
                .map(String::as_str),
            Some("OEBPS/images/img_0002.jpg")
        );
        assert_eq!(assignments.len(), 1);
    }

    #[test]
    fn mobi_image_assignments_stop_when_records_run_out() {
        let keys = vec!["OEBPS/images/img_0001.jpg".to_owned()];
        let sections = [
            r#"<img src="cover.jpg">"#.to_owned(),
            r#"<img src="author.jpg">"#.to_owned(),
        ];
        let assignments = mobi_image_assignments(&keys, sections.iter().map(String::as_str));
        // Only one record exists: the first bare reference takes it, the
        // second stays unresolved (the previous 404 behavior).
        assert_eq!(
            assignments.get("cover.jpg").map(String::as_str),
            Some("OEBPS/images/img_0001.jpg")
        );
        assert!(assignments.get("author.jpg").is_none());
    }

    #[test]
    fn mobi_images_resolve_to_archive_keys_and_asset_urls() {
        let keys = vec![
            "OEBPS/images/img_0010.jpg".to_owned(),
            "OEBPS/images/img_0002.jpg".to_owned(),
        ];
        assert_eq!(
            mobi_image_key(&keys, "kindle:embed:000A?mime=image/jpg").as_deref(),
            Some("OEBPS/images/img_0010.jpg")
        );
        assert_eq!(
            mobi_image_key(&keys, "images/img_0002.jpg?mime=image/jpg").as_deref(),
            Some("OEBPS/images/img_0002.jpg")
        );
        let html = r#"<img src="OEBPS/images/img_0010.jpg" alt="Image">"#;
        let sanitized = sanitize_chapter(html, "/web/book-asset/id");
        assert!(sanitized.contains("src=\"/web/book-asset/id/OEBPS/images/img_0010.jpg\""));
    }

    #[test]
    fn pdf_markdown_renders_formatting_instead_of_literal_syntax() {
        let html = pdf_markdown_html(
            "# Chapter\n\nSome **bold**, *italic*, and a [link](https://example.com).\n\n1. First\n2. Second\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n",
            3,
        );
        assert!(html.contains("<h1>Chapter</h1>"));
        assert!(html.contains("<strong>bold</strong>"));
        assert!(html.contains("<em>italic</em>"));
        assert!(html.contains(r#"<a href="https://example.com">link</a>"#));
        assert!(html.contains("<ol>"));
        assert!(html.contains("<table>"));
        assert!(html.contains("data-pdf-page=\"3\""));
        assert!(!html.contains("**bold**"));
        assert!(!html.contains("| A | B |"));
    }

    #[test]
    fn pdf_block_markdown_groups_indented_paragraphs() {
        let span = |text: &str, x: f32| {
            vec![unpdf::parser::TextSpan::new(
                text.to_owned(),
                x,
                100.0,
                12.0,
                "Body".to_owned(),
            )]
        };
        let lines = vec![
            unpdf::parser::TextLine::from_spans(span(
                "For the first time in living memory, an",
                72.0,
            )),
            unpdf::parser::TextLine::from_spans(span("earthquake struck the Unaras Spur.", 72.0)),
            unpdf::parser::TextLine::from_spans(span(
                "But in Asgilioch, the southern bulwark fell.",
                84.0,
            )),
            unpdf::parser::TextLine::from_spans(span("The survivors grieved the stone.", 72.0)),
        ];
        let block = unpdf::parser::TextBlock::new(lines, unpdf::parser::BlockType::Paragraph);
        let markdown = pdf_blocks_markdown(&[block]);
        assert!(
            markdown.contains(
                "For the first time in living memory, an earthquake struck the Unaras Spur.\n\n"
            ),
            "{markdown}"
        );
        assert!(
            markdown.contains(
                "But in Asgilioch, the southern bulwark fell. The survivors grieved the stone.\n\n"
            ),
            "{markdown}"
        );
        let html = pdf_markdown_html(&markdown, 1);
        assert!(html.contains("<p>For the first time"), "{html}");
        assert!(html.contains("<p>But in Asgilioch"), "{html}");
        assert_eq!(html.matches("<p>").count(), 2, "{html}");
    }

    #[test]
    fn pdf_markdown_detects_collapsed_prose_even_beneath_a_heading() {
        assert!(!pdf_markdown_is_collapsed(
            "# Heading\n\nA short paragraph.\n"
        ));
        let collapsed = format!("# Heading\n\n{}\n\n", "word ".repeat(100));
        assert!(pdf_markdown_is_collapsed(&collapsed));
    }

    #[test]
    fn pdf_render_options_preserve_line_breaks() {
        assert!(pdf_render_options(1).preserve_line_breaks);
    }

    #[test]
    fn pdf_markdown_drops_image_links_that_have_no_reader_asset() {
        let html = pdf_markdown_html("Before ![diagram](image_1) after", 1);
        assert!(html.contains("<p>Before diagram after</p>"));
        assert!(!html.contains("<img"));
    }

    #[test]
    fn asset_src_rewrites_do_not_double_prefix() {
        let html = r#"<img src="/web/book-asset/id/OEBPS/images/img_0002.jpg">"#;
        let sanitized = sanitize_chapter(html, "/web/book-asset/id");
        assert_eq!(
            sanitized
                .matches("/web/book-asset/id/OEBPS/images/img_0002.jpg")
                .count(),
            1
        );
    }
}
