use super::catalog::Book;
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
