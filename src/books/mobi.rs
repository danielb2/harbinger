//! MOBI/AZW helpers.
//!
//! `ebook-rs` reads PalmDOC-compressed MOBI, but not the HUFF/CDIC variant
//! used by many Kindle books. This module normalizes HUFF/CDIC text records to
//! uncompressed MOBI records in memory before handing the file to `ebook-rs`.
//! The decompressor lives in `super::huffcdic` (vendored from kindling-mobi so
//! the rest of that crate's build/EPUB dependency tree is not linked).
//! EXTH metadata and cover extraction use the `mobi` crate because
//! `ebook-rs` only exposes a small subset of MOBI metadata.

use ebook_rs::Book as EbookBook;
use std::path::Path;

const HUFFDIC_COMPRESSION: u16 = 17480;
const MAX_DECOMPRESSED_TEXT: usize = 512 * 1024 * 1024;

pub(crate) struct MobiInfo {
    pub(crate) title: Option<String>,
    pub(crate) author: Option<String>,
    pub(crate) publisher: Option<String>,
    pub(crate) description: Option<String>,
    pub(crate) isbn: Option<String>,
    pub(crate) published_year: Option<String>,
    pub(crate) cover: Option<Vec<u8>>,
}

pub(crate) fn is_mobi_family(format: &str) -> bool {
    ["MOBI", "AZW", "AZW3"]
        .iter()
        .any(|candidate| format.eq_ignore_ascii_case(candidate))
}

pub(crate) fn open_book(path: &Path, format: &str) -> Result<EbookBook, String> {
    if !is_mobi_family(format) {
        return EbookBook::from_file(path).map_err(|error| error.to_string());
    }
    let fallback = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("ebook");
    let bytes = std::fs::read(path).map_err(|error| error.to_string())?;
    if let Some(normalized) = normalize_huffcdic(&bytes)? {
        return EbookBook::from_bytes_with_title(&normalized, fallback)
            .map_err(|error| error.to_string());
    }
    EbookBook::from_bytes_with_title(&bytes, fallback).map_err(|error| error.to_string())
}

pub(crate) fn read_info(path: &Path) -> Option<MobiInfo> {
    let path = path.to_path_buf();
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let book = mobi::Mobi::from_path(&path).ok()?;
        Some(MobiInfo {
            title: non_empty(book.title()),
            author: non_empty_option(book.author()),
            publisher: non_empty_option(book.publisher()),
            description: non_empty_option(book.description()),
            isbn: non_empty_option(book.isbn()),
            published_year: book.publish_date().as_deref().and_then(year_from_date),
            cover: cover_bytes(&book),
        })
    }))
    .ok()
    .flatten()
}

fn non_empty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then_some(value)
}

fn non_empty_option(value: Option<String>) -> Option<String> {
    value.filter(|value| !value.trim().is_empty())
}

fn year_from_date(value: &str) -> Option<String> {
    let year = value.get(..4)?;
    year.chars()
        .all(|character| character.is_ascii_digit())
        .then(|| year.to_owned())
}

fn cover_bytes(book: &mobi::Mobi) -> Option<Vec<u8>> {
    let images = book.image_records();
    let offset = book
        .metadata
        .exth
        .records
        .get(&mobi::headers::ExthRecord::CoverOffset)
        .and_then(|values| values.first())
        .and_then(|value| value.get(..4))
        .map(|value| u32::from_be_bytes([value[0], value[1], value[2], value[3]]) as usize);
    let record = offset
        .and_then(|offset| images.get(offset))
        .or_else(|| images.first())?;
    crate::audiobookshelf::scanner::image_extension(record.content).map(|_| record.content.to_vec())
}

fn read_u16(bytes: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes([
        *bytes.get(offset)?,
        *bytes.get(offset + 1)?,
    ]))
}

fn read_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *bytes.get(offset)?,
        *bytes.get(offset + 1)?,
        *bytes.get(offset + 2)?,
        *bytes.get(offset + 3)?,
    ]))
}

/// Rewrites HUFF/CDIC MOBI text records to uncompressed records. Returns
/// `None` when the file is not HUFF/CDIC-compressed.
fn normalize_huffcdic(bytes: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let num_records = read_u16(bytes, 76).unwrap_or_default() as usize;
    if num_records == 0 || bytes.len() < 78 + num_records * 8 {
        return Ok(None);
    }
    let mut offsets = Vec::with_capacity(num_records);
    for index in 0..num_records {
        offsets.push(read_u32(bytes, 78 + index * 8).unwrap_or_default() as usize);
    }
    if offsets.windows(2).any(|window| window[0] > window[1])
        || offsets.last().copied().unwrap_or_default() > bytes.len()
    {
        return Err("Invalid MOBI record offsets.".to_owned());
    }
    let record = |index: usize| -> &[u8] {
        let start = offsets[index];
        let end = offsets.get(index + 1).copied().unwrap_or(bytes.len());
        &bytes[start..end]
    };
    let record0 = record(0);
    if record0.len() < 16 {
        return Ok(None);
    }
    let compression = u16::from_be_bytes([record0[0], record0[1]]);
    if compression != HUFFDIC_COMPRESSION {
        return Ok(None);
    }
    let encryption = u16::from_be_bytes([record0[12], record0[13]]);
    if encryption != 0 {
        return Err("This MOBI is DRM-protected.".to_owned());
    }
    let text_count = u16::from_be_bytes([record0[8], record0[9]]) as usize;
    if text_count == 0 || text_count + 1 > num_records {
        return Err("Invalid MOBI text record count.".to_owned());
    }
    let extra_flags = if record0.len() >= 244 {
        read_u32(record0, 240).unwrap_or_default()
    } else {
        0
    };
    let records: Vec<&[u8]> = (0..num_records).map(record).collect();
    let model = super::huffcdic::Huffdic::load(&records, 0)
        .map_err(|error| format!("MOBI HUFF/CDIC model could not be read: {error}"))?
        .ok_or_else(|| "MOBI HUFF/CDIC records are missing.".to_owned())?;
    let mut text = Vec::new();
    for index in 1..=text_count {
        let body = super::huffcdic::text_body(records[index], extra_flags);
        let decompressed = model
            .decompress(body)
            .map_err(|error| format!("MOBI HUFF/CDIC text could not be decompressed: {error}"))?;
        if text.len() + decompressed.len() > MAX_DECOMPRESSED_TEXT {
            return Err("MOBI text is too large to read.".to_owned());
        }
        text.extend_from_slice(&decompressed);
    }
    if text.is_empty() {
        return Err("MOBI has no decompressed text.".to_owned());
    }
    let chunk_size = text.len().div_ceil(text_count).max(1);
    let mut normalized_record0 = record0.to_vec();
    normalized_record0[0..2].copy_from_slice(&1u16.to_be_bytes());
    normalized_record0[4..8].copy_from_slice(&(text.len() as u32).to_be_bytes());
    normalized_record0[10..12]
        .copy_from_slice(&(chunk_size.min(u16::MAX as usize) as u16).to_be_bytes());
    if normalized_record0.len() >= 244 {
        normalized_record0[240..244].copy_from_slice(&0u32.to_be_bytes());
    }
    let mut normalized_records = Vec::with_capacity(num_records);
    normalized_records.push(normalized_record0);
    for index in 0..text_count {
        let start = index * chunk_size;
        let end = (start + chunk_size).min(text.len());
        normalized_records.push(if start < end {
            text[start..end].to_vec()
        } else {
            Vec::new()
        });
    }
    for index in text_count + 1..num_records {
        normalized_records.push(records[index].to_vec());
    }
    let header_len = 78 + num_records * 8;
    let mut total = header_len;
    for record in &normalized_records {
        total = total
            .checked_add(record.len())
            .ok_or_else(|| "MOBI is too large.".to_owned())?;
    }
    if total > u32::MAX as usize {
        return Err("MOBI is too large.".to_owned());
    }
    let mut output = Vec::with_capacity(total);
    output.extend_from_slice(&bytes[..78]);
    let mut offset = header_len;
    for (index, record) in normalized_records.iter().enumerate() {
        output.extend_from_slice(&(offset as u32).to_be_bytes());
        let attributes = 78 + index * 8 + 4;
        output.extend_from_slice(&bytes[attributes..attributes + 4]);
        offset += record.len();
    }
    for record in normalized_records {
        output.extend_from_slice(&record);
    }
    Ok(Some(output))
}
