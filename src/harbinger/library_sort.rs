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

/// Sequence number from a stored series label (`"Name #2"`, `"Name, Book 2"`).
pub(crate) fn series_index(value: &str) -> Option<f64> {
    let (_, sequence) = crate::audiobookshelf::scanner::split_series_label(value);
    let sequence = sequence.map(str::to_owned).or_else(|| {
        let lower = value.to_ascii_lowercase();
        lower
            .rfind(" book ")
            .map(|index| value[index + 6..].trim().to_owned())
    })?;
    let sequence = sequence.split([',', ';']).next()?.trim();
    sequence
        .trim_start_matches('#')
        .parse::<f64>()
        .ok()
        .filter(|value| value.is_finite() && *value >= 0.0)
}

/// Display label for a stored series entry: `"#2 · Name"`, or just the name
/// when the label carries no sequence.
pub(crate) fn series_label(value: &str) -> String {
    let (name, sequence) = crate::audiobookshelf::scanner::split_series_label(value);
    match sequence {
        Some(sequence) => format!("#{sequence} · {name}"),
        None => name.to_owned(),
    }
}

/// Normalized base of a stored series label for matching and filtering:
/// no `#sequence` suffix and no trailing `" Book <number>"`.
pub(crate) fn series_base(value: &str) -> String {
    let mut base = value.trim();
    if let Some(index) = base.find('#') {
        base = &base[..index];
    }
    let lower = base.to_lowercase();
    if let Some(index) = lower.find(" book ") {
        let tail = &base[index + 6..];
        if tail
            .chars()
            .next()
            .is_some_and(|character| character.is_ascii_digit())
        {
            base = &base[..index];
        }
    }
    base.trim().to_owned()
}

/// Author filter match shared by the web grids and the OPDS catalog. A blank
/// or absent filter matches everything; otherwise compare through the shared
/// compatible-author key.
pub(crate) fn author_filter_matches(value: Option<&str>, filter: Option<&str>) -> bool {
    let Some(filter) = filter.map(str::trim).filter(|value| !value.is_empty()) else {
        return true;
    };
    crate::books::catalog::authors_compatible(value, Some(filter))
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
        .any(|value| series_base(value).to_lowercase().contains(&needle))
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
