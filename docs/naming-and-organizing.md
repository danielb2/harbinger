# Naming and organizing your media files

Harbinger scans the folders you add to each library and builds library entries
from the files it finds. Good names make matching reliable and keep series and
episode order predictable. This guide covers the naming and folder conventions
Harbinger understands for each library kind.

You do not have to rename an existing library to use Harbinger. Start with the
recommended layout below, and use **Match** / **Fix Match** for anything the
automatic matching does not resolve.

## Movies

Harbinger accepts `mp4`, `m4v`, `mkv`, `webm`, `avi`, `flv`, and `wmv`
video files. AVI, FLV, and WMV stream in the built-in web player as
on-the-fly HLS: 4-second segments are transcoded to H.264/AAC as playback
reaches them (cached under the config directory's `transcode-cache`), so
playback starts as soon as the first segment is ready and seeking transcodes
only the segment jumped to. Plex clients with their own decoder can
direct-play the originals. Server-side remux/transcoding for Plex is limited
to MP4/MKV and HEVC video conversion; convert other files to `mkv` or `mp4`
if a Plex client needs server-side playback.

- A video at the library root is one movie.
- All videos inside one subfolder are treated as one movie (for example a
  folder with a poster or multiple parts).
- Metadata is matched from The Movie Database (TMDB).

Recommended layout — a folder per movie, or a single file at the root:

```
Movies/
  The Movie (2020)/
    The Movie (2020).mkv
  Another Movie (2019).mp4
```

Put the release year in parentheses. For matching, Harbinger strips
separators (`-`, `.`, `_`), brackets, and release tags such as `1080p`,
`BluRay`, `WEB-DL`, `x264`, and `HEVC`, and uses a 4-digit year when present:

```
Movies/The.Movie.2020.1080p.BluRay.x264.mkv
         -> matched as "The Movie" (2020)
```

## TV shows

Harbinger accepts `mp4`, `m4v`, `mkv`, `webm`, `avi`, `flv`, and `wmv`
video files. AVI, FLV, and WMV stream in the built-in web player as
on-the-fly HLS: 4-second segments are transcoded to H.264/AAC as playback
reaches them (cached under the config directory's `transcode-cache`), so
playback starts as soon as the first segment is ready and seeking transcodes
only the segment jumped to. Plex clients with their own decoder can
direct-play the originals. Server-side remux/transcoding for Plex is limited
to MP4/MKV and HEVC video conversion; convert other files to `mkv` or `mp4`
if a Plex client needs server-side playback. Folder and file
names drive show grouping and episode numbers, so follow these patterns.

Recommended layout:

```
TV Shows/
  Example Show/
    Season 01/
      Example.Show.S01E01.Pilot.mkv
      Example.Show.S01E02.Next.mkv
    Season 02/
      Example.Show.S02E01.Premiere.mkv
    Specials/
      Example.Show.S00E01.Special.mkv
```

### Show and season folders

- The first folder under the library folder is the show title. A year in the
  folder name is optional and is ignored when matching, so
  `Example Show` and `Example Show (2020)` both search for "Example Show".
- Season folders can be named `Season 1`, `Season 01`, or with dots, dashes,
  or underscores (`Season.01`, `Season-1`, `Season_01`). `Specials` is
  season 0.
- Episodes placed directly in the show folder belong to season 1 unless the
  filename carries a season marker. A season folder takes precedence over a
  filename season number.
- Episodes placed directly in the library root are grouped by the show name
  before the `SxxEyy` marker in the filename.

### Episode files

Put the episode marker in the filename, followed by the episode title if you
want one displayed:

```
Example.Show.S01E01.Pilot.mkv
Example Show - S01E01 - Pilot.mkv
```

Supported episode markers:

| Pattern | Example | Result |
| --- | --- | --- |
| `SxxEyy` (case-insensitive) | `Example.Show.S01E02.Next.mkv` | Season 1, episode 2, title "Next" |
| Multi-episode range | `Example.Show.S01E01-E02.Two-Parter.mkv` | Season 1, episodes 1–2 |
| Spelled-out episode | `Example Show - Episode 5 - Title.mkv` | Episode 5 (season 1 or folder season) |
| Trailing episode number | `Show 05.mkv` / `Show - 05.mkv` | Episode 5 (1–3 digits after a separator) |

Anything after the episode marker is used as the episode title.

## Books (ebooks)

Harbinger accepts `EPUB`, `PDF`, `MOBI`, `AZW`, `AZW3`, `CBZ`, and `FB2`
books. `CBR` and `CB7` files are recognized in the catalog but are not readable
yet.

Unlike audiobooks, book file and folder names do not need to follow a fixed
pattern: Harbinger reads metadata from inside each file and groups multiple
editions of the same title/author into one library work. Recommended layout:

```
Books/
  Author Name/
    Title.epub
  Author Name/
    Series Name/
      Title.epub
```

### What is read from the file

Metadata is extracted once per file when it is first indexed and stored in
the book's sidecar:

- Title, authors, description, publisher, ISBN, and year
- Series and sequence (EPUB collection metadata, including
  `belongs-to-collection` + `group-position` and Calibre `calibre:series`)
- Embedded subjects as genres (BISAC trade codes such as `FIC009000` are
  skipped)
- Table of contents / chapters and the embedded cover

If the file later gains or changes metadata, use the card's **⋮ → Refresh
metadata** action to re-read the file. Embedded values refresh the record
unless the book was manually matched, in which case the manual match wins.

### Series fallbacks from file and folder names

When a file has no embedded series metadata, Harbinger tries a few filename
and folder forms:

| Example | Series |
| --- | --- |
| `[Discworld 30 - Tiffany Aching 01] The Wee Free Men.epub` | `Discworld #30` |
| `Discworld [04] Mort.epub` | `Discworld #4` |
| `Mort - Discworld 04.epub` | `Discworld #4` |
| `Discworld #4/Mort.epub` (series folder) | `Discworld #4` |
| `Discworld Book 4/Mort.epub` (series folder) | `Discworld #4` |

For reliable series names, embed the series in the book file's metadata
rather than relying on the filename.

## Audiobooks

Harbinger accepts `m4b`, `mp3`, `m4a`, `flac`, `opus`, `ogg` (`oga`), `mp4`,
`aac`, `wma`, `aiff` (`aif`), `wav`, `webm` (`webma`), `mka`, `awb`, `caf`,
`mpg`, and `mpeg` audio files.

### Recommended layouts

These follow the Audiobookshelf book-library structure, plus a flat
`Author - Title` folder at the library root:

```
Audiobooks/
  Benjamin Hoff - The Tao of Pooh/
    The Tao of Pooh - 01 - Track 1.m4a

  Steven Levy/
    Hackers - Heroes of the Computer Revolution {Mike Chamberlain}/
      Audio File.m4a

  Terry Goodkind/
    Sword of Truth/
      Vol 1 - 1994 - Wizards First Rule {Sam Tsoutsouvas}/
        Audio Track 1.mp3
        Audio Track 2.mp3

  Ender's Game.m4b
```

Supported layouts:

- `Author - Title/` — a book folder at the library root. The author is taken
  from before ` - `.
- `Title/` — a book folder at the library root with no author folder.
- `Author/Title/` — one author folder with one or more book folders.
- `Author/Series/Title/` — the folder between the author and the book is the
  series name.
- A single audio file at the library root — one file is one audiobook.

Book files that are not audio (cover images, `desc.txt`, `reader.txt`) are
grouped with their book folder.

### Author folders

Author names can be written `First Last` or `Last, First`. Multiple authors
are separated by `,`, `;`, `&`, or `and`:

```
Ichiro Kishimi
Kishimi, Ichiro
Ichiro Kishimi, Fumitake Koga
Ichiro Kishimi & Fumitake Koga
Terry Goodkind, Ichiro Kishimi and Fumitake Koga
```

For flat `Author - Title` folders, the `Author` part is only split off when it
looks like a person's name (2–4 words, no digits, not starting with "The",
"A", or "An"). Put author and title in separate folders if they are ambiguous.

### Book folder metadata

A book folder name can carry metadata in addition to its title:

| Feature | Format | Example |
| --- | --- | --- |
| Series sequence | `Vol 1`, `Vol. 1`, `Volume 1`, `Book 1`, or `1 -` / `1.` at the start; decimals supported | `Vol 1 - 1994 - Wizards First Rule` |
| Series name with number | `Series #N - Title`, or `Author - Series - 01 - Title` | `Diskworld #4 - Mort`; `Piers Anthony - Xanth - 01 - A Spell for Chameleon` |
| Publish year | At the start (`1994 - Title`, `(1994) - Title`) or after the sequence | `1994 - Wizards First Rule` |
| Narrator | Curly braces at the end | `Wizards First Rule {Sam Tsoutsouvas}` |
| Audible ASIN | 10 uppercase letters/digits in square brackets | `Wizards First Rule [B002V0QK4C]` |

When an author folder is present, a title containing ` - ` is kept as the
title (for example `Author/Hackers - Heroes of the Computer Revolution`). At
the library root, `Author - Title` is split into author and title, and a
leading year marks the folder as `Year - Title...` rather than
`Author - Title`.

### Disc folders and track order

Disc subfolders inside a book folder are grouped into that audiobook. Names
are case-insensitive and accept an optional space before the number:

```
The Way of Kings/
  Disc 1/
    01 - Track.mp3
    02 - Track.mp3
  Disc 2/
    01 - Track.mp3
    02 - Track.mp3
```

Recognized prefixes: `Disc`, `Disk`, and `CD` followed by a number (up to 3
digits). Tracks are ordered by disc number, then by the track number found in
the filename (ignoring parsed title, author, series, year, and disc text).
Zero-pad track numbers (`01`, `02`, ... `10`) so ordering is unambiguous.

### Extra metadata files and covers

Place these next to the audio files in the book folder:

- `desc.txt` — description
- `reader.txt` — narrator
- `cover.jpg` (or `cover.png` / `cover.webp`) — cover image; a stored cover
  or matched cover takes precedence

Harbinger matches unmatched audiobooks against Audible/Audnexus first, then
iTunes, and stores matched metadata in the book's sidecar. Use the match
dialog or **Re-match with…** in Settings to change the provider.

## Photos and videos in an `images` library

Photo libraries accept image files (`jpg`/`jpeg`, `png`, `webp`, `gif`, `bmp`,
`tif`/`tiff`, `heic`/`heif`/`hif`, `avif`) and the same video containers as
movie libraries. Files are browsed in place; no naming convention is
required. Photo details and sorting use EXIF taken dates when available.

## Related conventions

Harbinger follows and extends these conventions:

- Audiobookshelf book library structure:
  <https://audiobookshelf.org/docs/documentation/libraries/book-library/directory-structure>
- BookOrbit library file structure:
  <https://bookorbit.app/library-file-structure/>
- Plex TV show naming:
  <https://support.plex.tv/articles/naming-and-organizing-your-tv-show-files/>
