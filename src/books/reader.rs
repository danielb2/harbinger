use super::catalog::Book;
use quick_xml::events::Event;
use quick_xml::Reader as XmlReader;
use rbook::epub::rewrite::{EpubRewriteOptions, PathRewrite};
use rbook::epub::Epub;
use std::sync::{Arc, Mutex, OnceLock};

const EPUB_CACHE_SIZE: usize = 8;

static EPUB_CACHE: OnceLock<Mutex<Vec<(String, Arc<Epub>)>>> = OnceLock::new();

fn epub_for(book: &Book) -> Result<Arc<Epub>, String> {
    let cache = EPUB_CACHE.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(cache) = cache.lock() {
        if let Some((_, epub)) = cache.iter().find(|(id, _)| id == &book.id) {
            return Ok(epub.clone());
        }
    }
    let epub = Arc::new(Epub::open(&book.path).map_err(|error| error.to_string())?);
    if let Ok(mut cache) = cache.lock() {
        cache.retain(|(id, _)| id != &book.id);
        cache.push((book.id.clone(), epub.clone()));
        if cache.len() > EPUB_CACHE_SIZE {
            cache.remove(0);
        }
    }
    Ok(epub)
}

pub(crate) fn render_chapter(
    book: &Book,
    chapter: usize,
    asset_base: &str,
) -> Result<(String, usize), String> {
    let epub = epub_for(book)?;
    let spine = epub.spine();
    let count = spine.len();
    if count == 0 {
        return Err("This EPUB has no readable chapters.".to_owned());
    }
    let chapter = chapter.min(count - 1);
    let entry = spine
        .get(chapter)
        .ok_or_else(|| "Chapter is unavailable.".to_owned())?;
    let href = entry
        .manifest_entry()
        .ok_or_else(|| "Chapter is missing from the EPUB manifest.".to_owned())?
        .href()
        .path()
        .to_string();
    let rewrite = EpubRewriteOptions::default().rewrite_paths(PathRewrite::root_relative());
    let content = epub
        .read_resource_str_with(&href, &rewrite)
        .or_else(|_| epub.read_resource_str(&href))
        .map_err(|error| error.to_string())?;
    Ok((sanitize_chapter(&content, asset_base), count))
}

fn sanitize_chapter(content: &str, asset_base: &str) -> String {
    let body = body_fragment(content);
    let mut body = body
        .replace("src=\"/", &format!("src=\"{asset_base}/"))
        .replace("src='/", &format!("src='{asset_base}/"));
    // Chapter-internal links cannot be resolved by the reader yet; keep the
    // text but do not send the browser to a dead route.
    body = body
        .replace("href=\"", "data-href=\"")
        .replace("href='", "data-href='");
    let mut builder = ammonia::Builder::default();
    builder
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

pub(crate) fn epub_series(epub: &Epub) -> Option<String> {
    let location = epub.package().location().to_string();
    let xml = epub.read_resource_str(&location).ok()?;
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
    let epub = epub_for(book).ok()?;
    epub.manifest().cover_image()?.read_bytes().ok()
}

pub(crate) fn read_asset(book: &Book, asset: &str) -> Option<(Vec<u8>, &'static str)> {
    let asset = asset.trim_start_matches('/');
    if asset.is_empty()
        || asset.split('/').any(|part| part == ".." || part == ".")
        || asset.contains('\\')
    {
        return None;
    }
    let epub = epub_for(book).ok()?;
    let absolute = format!("/{asset}");
    let bytes = epub.read_resource_bytes(&absolute).ok()?;
    let content_type = match asset
        .rsplit('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "css" => "text/css; charset=utf-8",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    };
    Some((bytes, content_type))
}
