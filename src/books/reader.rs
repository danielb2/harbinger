use super::catalog::Book;
// One pure-Rust engine handles every supported ebook format. This keeps the
// catalog, reader, metadata, and asset paths identical across EPUB, PDF,
// MOBI/AZW/AZW3, CBZ, and FB2.
use ebook_rs::Book as EbookBook;
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use std::sync::{Arc, Mutex, OnceLock};

const DOCUMENT_CACHE_SIZE: usize = 4;

static DOCUMENT_CACHE: OnceLock<Mutex<Vec<(String, Arc<EbookBook>)>>> = OnceLock::new();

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

pub(crate) fn render_chapter(
    book: &Book,
    chapter: usize,
    asset_base: &str,
) -> Result<(String, usize), String> {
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

fn rewrite_src_attributes(html: &str, asset_base: &str) -> String {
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
        let value = &after[..end];
        let value = if value.is_empty()
            || value.starts_with("data:")
            || value.starts_with("http:")
            || value.starts_with("https:")
            || value.starts_with("//")
            || value.starts_with(asset_base)
        {
            value.to_owned()
        } else {
            format!("{asset_base}/{}", value.trim_start_matches('/'))
        };
        output.push_str(&value);
        output.push(quote);
        index += prefix_len + end + 1;
    }
    output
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
    let mut output = String::with_capacity(content.len());
    let mut index = 0;
    while index < content.len() {
        let rest = &content[index..];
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
        let value = &after[..end];
        let resolved = mobi_image_key(&keys, value).unwrap_or_else(|| value.to_owned());
        output.push_str(&resolved);
        output.push(quote);
        index += prefix_len + end + 1;
    }
    output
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
