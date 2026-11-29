use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) enum LibrarySort {
    #[default]
    Title,
    Added,
    Published,
    Status,
}

impl LibrarySort {
    pub(crate) fn parse(value: Option<&str>) -> Self {
        match value.unwrap_or("title") {
            "added" => Self::Added,
            "published" => Self::Published,
            "status" | "read" | "watched" => Self::Status,
            _ => Self::Title,
        }
    }

    pub(crate) fn value(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Added => "added",
            Self::Published => "published",
            Self::Status => "status",
        }
    }

    pub(crate) fn status_label(self, kind: &str) -> &'static str {
        if kind == "movie" || kind == "tv" {
            "Watched / unwatched"
        } else {
            "Read / unread"
        }
    }
}

pub(crate) struct LibrarySortKey {
    pub(crate) title: String,
    pub(crate) added: i64,
    pub(crate) published: i64,
    pub(crate) status: u8,
}

impl LibrarySortKey {
    pub(crate) fn new(title: &str, added: i64, published: Option<&str>, finished: bool) -> Self {
        Self {
            title: crate::harbinger::web_title_sort_key(title),
            added,
            published: published_year(published),
            status: u8::from(finished),
        }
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
        LibrarySort::Added => right.added.cmp(&left.added),
        LibrarySort::Published => right.published.cmp(&left.published),
        LibrarySort::Status => left.status.cmp(&right.status),
    };
    primary.then_with(|| left.title.cmp(&right.title))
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
