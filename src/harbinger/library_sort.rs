use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum LibrarySort {
    #[default]
    Title,
    Author,
    Added,
    Published,
    Status,
    Size,
}

impl LibrarySort {
    pub(crate) fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or("title") {
            "added" => Self::Added,
            "author" => Self::Author,
            "published" => Self::Published,
            "status" | "read" | "watched" => Self::Status,
            "size" | "filesize" => Self::Size,
            _ => Self::Title,
        }
    }

    pub(crate) fn value(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Author => "author",
            Self::Added => "added",
            Self::Published => "published",
            Self::Status => "status",
            Self::Size => "size",
        }
    }

    /// Sort options offered for a media kind. Author ordering only makes
    /// sense for authored media (books, audiobooks); movies and TV carry a
    /// watched status. Images have no read/watch status — a photo is not
    /// something you "read" — so they sort by filename, EXIF taken date
    /// (the `Published` slot), added date, and file size.
    /// (@rules.harbinger.library_sort_topbar)
    pub(crate) fn options(kind: &str) -> &'static [Self] {
        match kind {
            "books" | "audiobooks" => &[
                Self::Title,
                Self::Author,
                Self::Added,
                Self::Published,
                Self::Status,
                Self::Size,
            ],
            "images" => &[Self::Title, Self::Added, Self::Published, Self::Size],
            _ => &[
                Self::Title,
                Self::Added,
                Self::Published,
                Self::Status,
                Self::Size,
            ],
        }
    }

}

pub(crate) struct LibrarySortKey {
    pub(crate) title: String,
    pub(crate) author: String,
    pub(crate) added: i64,
    pub(crate) published: i64,
    pub(crate) status: u8,
    pub(crate) size: u64,
}

impl LibrarySortKey {
    pub(crate) fn new(
        title: &str,
        author: Option<&str>,
        added: i64,
        published: Option<&str>,
        finished: bool,
    ) -> Self {
        Self {
            title: crate::harbinger::web_title_sort_key(title),
            author: author
                .map(crate::books::catalog::author_key)
                .unwrap_or_default(),
            added,
            published: published_year(published),
            status: u8::from(finished),
            size: 0,
        }
    }

    pub(crate) fn with_size(mut self, size: u64) -> Self {
        self.size = size;
        self
    }

    fn title_author(&self, other: &Self) -> Ordering {
        self.title
            .cmp(&other.title)
            .then_with(|| self.author.cmp(&other.author))
    }
}

pub(crate) fn sort_items<T>(
    items: &mut [T],
    sort: LibrarySort,
    key: impl Fn(&T) -> LibrarySortKey,
) {
    items.sort_by(|left, right| compare(&key(left), &key(right), sort));
}

pub(crate) fn compare(
    left: &LibrarySortKey,
    right: &LibrarySortKey,
    sort: LibrarySort,
) -> Ordering {
    let primary = match sort {
        LibrarySort::Title => Ordering::Equal,
        LibrarySort::Author => left.author.cmp(&right.author),
        LibrarySort::Added => right.added.cmp(&left.added),
        LibrarySort::Published => right.published.cmp(&left.published),
        LibrarySort::Status => left.status.cmp(&right.status),
        // Largest files first; the A–Z tiebreak keeps the order stable.
        LibrarySort::Size => right.size.cmp(&left.size),
    };
    primary.then_with(|| left.title_author(right))
}

fn decode_series_entities(value: &str) -> String {
    if !value.contains('&') {
        return value.to_owned();
    }
    value
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn leading_number(text: &str) -> Option<(f64, usize)> {
    let trimmed = text.trim_start();
    let offset = text.len() - trimmed.len();
    let mut end = 0;
    let mut digits = false;
    let mut dot = false;
    for (index, character) in trimmed.char_indices() {
        if character.is_ascii_digit() {
            digits = true;
            end = index + character.len_utf8();
        } else if character == '.' && digits && !dot {
            dot = true;
            end = index + 1;
        } else {
            break;
        }
    }
    if !digits {
        return None;
    }
    let number = trimmed[..end].trim_end_matches('.').parse::<f64>().ok()?;
    (number.is_finite() && number >= 0.0).then_some((number, offset + end))
}

fn strip_unit_word(text: &str) -> &str {
    let trimmed = text.trim_start();
    let lower = trimmed.to_ascii_lowercase();
    for word in [
        "book", "tome", "band", "part", "volume", "vol", "bk",
    ] {
        if let Some(rest) = lower.strip_prefix(word) {
            let rest = rest.trim_start_matches(['.', ':'].as_slice()).trim_start();
            return &trimmed[trimmed.len() - rest.len()..];
        }
    }
    trimmed
}

fn parse_series_marker(value: &str) -> (String, Option<f64>) {
    let text = decode_series_entities(value.trim());
    if text.is_empty() {
        return (String::new(), None);
    }
    let lower = text.to_lowercase();
    let mut marker: Option<(usize, f64)> = None;
    let mut consider = |base_end: usize, number: f64| {
        if text[..base_end].trim().is_empty() {
            return;
        }
        if marker.is_none_or(|(best, _)| base_end < best) {
            marker = Some((base_end, number));
        }
    };

    // `Name #2`, `Name (#2`.
    for (index, _) in text.match_indices('#') {
        if let Some((number, _)) = leading_number(&text[index + 1..]) {
            consider(index, number);
        }
    }
    // `Name (18`, `Name (#18)`, `Name (#1), Other (#2`.
    for (index, _) in text.match_indices('(') {
        let tail = text[index + 1..].trim_start();
        let tail = tail.strip_prefix('#').unwrap_or(tail).trim_start();
        if let Some((number, consumed)) = leading_number(tail) {
            let rest = tail[consumed..].trim_start();
            if rest.is_empty()
                || rest.starts_with(')')
                || rest.starts_with(',')
                || rest.starts_with(';')
                || rest.starts_with(']')
            {
                consider(index, number);
            }
        }
    }
    // `Name, 28`, `Name, Book 2`, `Name, Tome 3`.
    for (index, _) in text.match_indices(',') {
        let tail = strip_unit_word(&text[index + 1..]);
        if let Some((number, consumed)) = leading_number(tail) {
            let rest = tail[consumed..].trim();
            if rest.is_empty() || rest == ")" || rest == "]" {
                consider(index, number);
            }
        }
    }
    // `Name -- 13`, `Name -- bk. 4`, `Name -- Book 2`.
    for (index, _) in text.match_indices("--") {
        let tail = strip_unit_word(&text[index + 2..]);
        if let Some((number, consumed)) = leading_number(tail) {
            let rest = tail[consumed..].trim();
            if rest.is_empty() || rest == ")" || rest == "]" {
                consider(index, number);
            }
        }
    }
    // `Name Book 2`, `Name Book #2`.
    for (index, _) in lower.match_indices(" book ") {
        let tail = text[index + 6..].trim_start();
        let tail = tail.strip_prefix('#').unwrap_or(tail).trim_start();
        if let Some((number, consumed)) = leading_number(tail) {
            let rest = tail[consumed..].trim();
            if rest.is_empty() || rest.starts_with(" of ") {
                consider(index, number);
            }
        }
    }
    // `Discworld 40.0`, `Discworld 41 - Tiffany Aching`.
    let trimmed = text.trim();
    let bare = if let Some((prefix, suffix)) = trimmed.rsplit_once(" - ") {
        let suffix_ok = !suffix.trim().is_empty();
        prefix.rsplit_once(char::is_whitespace).and_then(|(base, last)| {
            let number = last.trim().parse::<f64>().ok()?;
            (suffix_ok && base.trim().chars().any(|c| c.is_alphabetic()))
                .then_some((base.trim_end(), number))
        })
    } else {
        trimmed.rsplit_once(char::is_whitespace).and_then(|(base, last)| {
            let number = last.trim().parse::<f64>().ok()?;
            (base.trim().chars().any(|c| c.is_alphabetic())
                && !base.trim_end().ends_with([',', ';', '-']))
                .then_some((base.trim_end(), number))
        })
    };
    if let Some((base, number)) = bare {
        if number.is_finite() && number >= 0.0 {
            consider(base.len(), number);
        }
    }

    let (raw_base, index) = match marker {
        Some((end, number)) => (&text[..end], Some(number)),
        None => (text.as_str(), None),
    };
    let had_dash = lower.contains("--");
    let mut base = raw_base
        .trim()
        .trim_end_matches(|character: char| {
            character.is_whitespace()
                || matches!(character, ',' | ';' | ':' | '-' | '–' | '—' | '(' | '[' | '{' | '#')
        })
        .trim()
        .to_owned();
    loop {
        let lower = base.to_lowercase();
        let mut suffixes = vec![" book", ", book", " bk", " bks"];
        let strip_series = lower.ends_with(" series")
            && base.len() > " series".len()
            && (had_dash
                || base.ends_with(" series")
                || base.split_whitespace().count() > 2);
        if strip_series {
            suffixes.push(" series");
        }
        let suffix = suffixes
            .into_iter()
            .find(|suffix| lower.ends_with(suffix) && base.len() > suffix.len());
        let Some(suffix) = suffix else {
            break;
        };
        base = base[..base.len() - suffix.len()]
            .trim_end_matches([',', ';', ':', '-', '–', '—', ' '])
            .trim()
            .to_owned();
    }
    if base.is_empty() {
        base = text.trim().to_owned();
    }
    (base, index)
}

pub(crate) fn format_series_number(number: f64) -> String {
    if number.fract() == 0.0 && number.abs() < 1.0e15 {
        format!("{}", number as i64)
    } else {
        format!("{number}")
    }
}

/// Normalized series name and optional sequence parsed from a stored label:
/// handles `#2`, `(18`, `(#1)`, `-- 13`, `-- bk. 4`, `, 28`, `, Book 2`,
/// `Book #3`, trailing `series`, HTML entities, and numbered subseries.
pub(crate) fn series_parts(value: &str) -> (String, Option<f64>) {
    parse_series_marker(value)
}

/// Sequence number from a stored series label (`"Name #2"`, `"Name, Book 2"`).
pub(crate) fn series_index(value: &str) -> Option<f64> {
    parse_series_marker(value).1
}

/// Display label for a stored series entry: `"#2 · Name"`, or just the name
/// when the label carries no sequence.
pub(crate) fn series_label(value: &str) -> String {
    let (name, sequence) = parse_series_marker(value);
    match sequence {
        Some(sequence) => format!("#{} · {name}", format_series_number(sequence)),
        None => name,
    }
}

/// Acquisition-link title for a series entry: `"Name #2"` or just `"Name"`.
pub(crate) fn series_link_title(value: &str) -> String {
    let (name, sequence) = parse_series_marker(value);
    match sequence {
        Some(sequence) => format!("{name} #{}", format_series_number(sequence)),
        None => name,
    }
}

/// Normalized base of a stored series label for matching and filtering: no
/// sequence suffix, no trailing `"Book"`/`"Series"` marker.
pub(crate) fn series_base(value: &str) -> String {
    parse_series_marker(value).0
}

/// Deduped genre/tag terms shared by the web grids and OPDS taxonomy.
pub(crate) fn genre_terms<'a>(values: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut terms = Vec::new();
    for value in values {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            continue;
        }
        if seen.insert(trimmed.to_lowercase()) {
            terms.push(trimmed.to_owned());
        }
    }
    terms
}

/// Author filter match shared by the web grids and the OPDS catalog. A blank
/// or absent filter matches everything; otherwise compare through the shared
/// compatible-author key.
pub(crate) fn author_filter_matches(value: Option<&str>, filter: Option<&str>) -> bool {
    let Some(filter) = filter.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    let Some(value) = value.map(str::trim).filter(|value| !value.is_empty()) else {
        return false;
    };
    crate::books::catalog::authors_compatible(Some(value), Some(filter))
}

/// Series filter match shared by the web grids and the OPDS catalog: compare
/// normalized series bases so `"Name #2"` and `"Name"` match.
pub(crate) fn series_filter_matches<'a>(
    values: impl IntoIterator<Item = &'a str>,
    filter: Option<&str>,
) -> bool {
    let Some(filter) = filter.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    let needle = series_base(filter).to_lowercase();
    values
        .into_iter()
        .any(|value| series_base(value).to_lowercase() == needle)
}

/// Genre filter match shared by the web grids and the OPDS catalog.
pub(crate) fn genre_filter_matches<'a>(
    values: impl IntoIterator<Item = &'a str>,
    filter: Option<&str>,
) -> bool {
    let Some(filter) = filter.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    let needle = filter.to_lowercase();
    values
        .into_iter()
        .any(|value| value.to_lowercase().contains(&needle))
}

/// Sort a library grid so a series-filtered view shows the books in series
/// order: numbered entries ascending by their position (#1 first), unnumbered
/// last, falling back to the regular sort key for ties. A series view is
/// always in series order — the selected sort only breaks ties — so a
/// re-applied `sort` parameter (per-library sort memory) can never reorder
/// the series. One shared implementation serves the SPA JSON grids and the
/// server-rendered fallback so they can never disagree.
pub(crate) fn sort_series_grid<T>(
    items: &mut [T],
    series: Option<&str>,
    sort: LibrarySort,
    sequence: impl Fn(&T, &str) -> Option<f64>,
    key: impl Fn(&T) -> LibrarySortKey,
) {
    let series = series.map(str::trim).filter(|value| !value.is_empty());
    match series {
        Some(series) => items.sort_by(|left, right| {
            compare_series(sequence(left, series), sequence(right, series))
                .then_with(|| compare(&key(left), &key(right), sort))
        }),
        None => sort_items(items, sort, key),
    }
}

/// Order numbered series entries numerically. Unnumbered entries sort last.
pub(crate) fn compare_series(left: Option<f64>, right: Option<f64>) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => left.partial_cmp(&right).unwrap_or(Ordering::Equal),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

pub(crate) fn published_year(value: Option<&str>) -> i64 {
    value
        .and_then(|value| {
            value
                .split(|character: char| !character.is_ascii_digit())
                .find(|part| part.len() == 4)
                .and_then(|part| part.parse::<i64>().ok())
        })
        .filter(|year| (1000..=3000).contains(year))
        .unwrap_or_default()
}
