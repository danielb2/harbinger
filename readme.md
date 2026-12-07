<img src="./assets/logo.avif" width="100" alt="Logo">

Harbinger is a self-hosted media server for organizing and streaming your personal video, audiobook, and ebook library. It scans folders on your computer or NAS, organizes movies, TV shows, audiobooks, and ebooks into libraries, and adds available metadata and artwork. You can browse and play supported media in its built-in web client, read ebooks in the built-in reader, connect [Plezy](https://github.com/edde746/plezy) as your Plex client, or connect Audiobookshelf apps to your audiobook libraries.

Harbinger is an alternative, independent implementation of Plex Media Server. It is not affiliated with Plex, Inc. Harbinger is under active development: its supported media formats and playback options are still limited. [Plezy](https://github.com/edde746/plezy) is the only supported Plex client; other Plex clients are not supported. See [Current limitations](#current-limitations) for details.

## What you can do

- Watch movies and TV with [Plezy](https://github.com/edde746/plezy), the only supported Plex client.
- Read EPUB ebooks in the built-in paginated reader, with chapter navigation, bookmarks, adjustable fonts, and saved reading progress.
- Listen to audiobooks with an Audiobookshelf app or the built-in web player, including chapters, playback speed, and saved progress.
- Create movie, TV, audiobook, ebook, image, and other libraries from folders on your server.
- Browse cover artwork and folders in the built-in web client.
- Sort any library by title, recently added, publication date, or read/watched state.
- Scan libraries manually or on a schedule.
- Match movie and TV titles with TMDB metadata, audiobooks with Audible, iTunes, Google Books, Open Library, and FantLab, and ebooks with Google Books and Open Library.
- Store matched metadata in the server database or beside your media files as portable sidecars.
- Play supported files directly, with seeking and playback progress.
- Use Plezy for playback of supported H.264 Matroska media, including optional AAC audio.
- Configure optional bilingual subtitles for language learning or others.
- See when the same work exists as a book, audiobook, movie, or TV show and jump to the other copy.

## Run Harbinger

Install Rust, then run:

```sh
cargo run
```

Harbinger reads its settings from `./config/config.toml` and creates its state database in the same directory. By default, the Plex API listens on port `32400`, the Harbinger web client listens on port `4826`, and the Audiobookshelf-compatible API listens on port `13378`. At startup, it prints all three addresses.

Open `http://<server>:4826/` in a browser on your network. Use **Settings** to create a library and add a folder on the server. Choose **Audiobooks** or **Books** as the content type for audiobook or ebook libraries. Run **Scan all libraries** to index the files, or leave automatic scanning enabled.

### Standalone binaries

GitHub releases provide standalone archives for `linux-x86_64`, `linux-aarch64`, `linux-x86_64-musl`, `linux-aarch64-musl`, `macos-aarch64`, and `macos-x86_64`. The musl archives are statically linked for glibc-free Linux systems. Each archive contains the `harbinger` binary and this readme. Download the archive for your platform, extract it, and run:

```sh
./harbinger --config /path/to/config --bind 0.0.0.0:32400
```

**FFmpeg and FFprobe are required to run the standalone binaries.** Install both and make sure they are available on `PATH`:

```sh
# Debian/Ubuntu
sudo apt install ffmpeg

# macOS
brew install ffmpeg
```

If the binaries live elsewhere, set `HARBINGER_FFMPEG` and `HARBINGER_FFPROBE` to their full paths.

### Reset the web admin password

Stop Harbinger, then remove the admin account and its login sessions from the SQLite state database:

```sh
sqlite3 config/state.sqlite 'DELETE FROM web_sessions; DELETE FROM web_admin;'
```

Start Harbinger and open its web client to create a new admin password. If you use a custom config directory, run the command against `state.sqlite` beside that directory's `config.toml`. For Docker, run it against the `state.sqlite` file in the host directory mounted at `/config`.

### Docker Compose

The published image supports `linux/amd64` and `linux/arm64`. It runs on Linux hosts and in Docker Desktop's Linux-container mode on macOS and Windows.

Save this as `compose.yaml` and start Harbinger with `docker compose up -d`:

```yaml
services:
  harbinger:
    container_name: harbinger
    image: ghcr.io/danielb2/harbinger:latest
    ports:
      - "32400:32400"
      - "4826:4826"
      - "13378:13378"
    volumes:
      - ./config:/config
      - ./media:/media:ro
    restart: unless-stopped
```

Or run it directly without Compose:

```sh
docker run --name harbinger -p 32400:32400 -p 4826:4826 -p 13378:13378 -v "./config:/config" -v "./media:/media:ro" ghcr.io/danielb2/harbinger:latest
```

Open `http://localhost:4826/`. In **Settings**, add `/media` as a library folder.

The media mount is read-only by default while Harbinger is in alpha. For disposable test media, remove `:ro` (`./media:/media`) to let server actions delete files.

Bilingual subtitle generation writes progress and the finished sidecar beside the video. The read-only `:ro` media mount prevents that; use a writable media mount to generate bilingual sidecars. Playback-driven translation stops when playback stops and resumes from staged progress on a later play. Full-episode preparation can be started from that episode in the built-in web player.

Harbinger currently indexes visible `.mp4`, `.m4v`, `.mkv`, and `.webm` files. The **Files** view also shows other visible files in your library folders.

## Connect Plezy

[Plezy](https://github.com/edde746/plezy) is the only supported Plex client. In Plezy, connect to your server at:

```text
http://<server>:32400
```

Replace `<server>` with the hostname or IP address of the machine running Harbinger. You can link a Plex.tv account from Settings if Plezy needs account discovery. Other Plex clients are not supported.

## Connect an Audiobookshelf app

Harbinger includes an Audiobookshelf-compatible API for audiobook libraries. In an Audiobookshelf app, set the server address to:

```text
http://<server>:13378
```

Sign in with a Harbinger user account. The administrator account created for the web client works, and additional accounts can be added under **Settings → Users**. Audiobook libraries appear in the app as book libraries with covers, chapters, playback progress, and Continue Listening. Progress is shared with the built-in web player. The API also supports collections, playlists, bookmarks, and listening stats.

## Audiobook libraries

Create a library with the **Audiobooks** content type. Harbinger follows the Audiobookshelf book library layout:

- `Author/Series/Book`
- `Author/Book`
- A book folder directly under the library root

Audio files directly under the library root are treated as single-file books. `Disc`, `CD`, and `Disk` subfolders belong to their parent book. Folder names supply the title, author, series and sequence, publication year, narrator, and ASIN when present.

Harbinger indexes MP3, M4A/M4B, AAC, FLAC, Ogg/Opus, WAV, WMA, and AIFF audio. A book's audio files become its chapters, and stored chapter metadata is used when available.

Books without stored metadata are matched automatically during a scan against Audible (through Audnexus), iTunes, Google Books, OpenLibrary, and FantLab, with AudiobookCovers as a cover fallback. Automatic matching never overwrites existing metadata or a chosen cover. Use a book's menu to match it manually or to choose a cover from stored images, the embedded cover, images in the book folder, a URL, or an upload; each image choice shows its pixel resolution. Matched metadata and covers are stored in `.hbgr` folders beside the books, or under the config directory when metadata storage is set to config mode.

## Book libraries

Create a library with the **Books** content type. Harbinger indexes EPUB ebooks and shows other common ebook formats in the library with an unsupported-format notice until a reader is available.

EPUB embedded metadata and cover art take precedence over automatic matches. Unmatched books are matched automatically during scans against Google Books and Open Library, without overwriting stored metadata or a chosen cover. Use **Match book** on a book's overview to match it manually, and **Set cover** to choose the embedded cover, stored images, images in the book folder, a URL, or an upload; each image choice shows its pixel resolution.

Selecting a book opens an overview with its description, series, tags, formats, and per-format downloads. **Read** opens the built-in reader, which paginates reflowable EPUBs into fixed pages with chapter navigation, bookmarks, adjustable font family and size, and per-user reading progress restored across browsers and restarts. Reading progress and bookmarks are stored under the book's content identity, so renaming the file keeps them.

Ebook libraries appear only in the built-in web client. Plezy and Audiobookshelf apps cannot browse them.

## Image libraries

Create a library with the **Images** content type. Harbinger indexes JPEG, PNG, WebP, GIF, BMP, TIFF, HEIC, and AVIF files and shows them as a photo grid in the built-in web client. Photo cards show the image itself with its taken date, and the grid loads as you scroll. Sort a photo library by title, taken date, added date, or file size.

Open a photo to view it at full size. Photos with camera data show their EXIF details (camera, lens, aperture, shutter, ISO, focal length, and dimensions) alongside the image, and photos tagged with a location show an embedded map of where they were taken. The photo's **File information** menu lists the same EXIF and location data.

Image libraries are browse-only for now: the web client and the Plex-compatible API can display and serve photos, but uploading or editing them is not supported yet.

## Metadata and files

TMDB matching is available for movie and TV libraries. Audiobooks and ebooks use the provider matching described above. Other libraries are not matched. To keep metadata with your media when moving it, select sidecar metadata storage; Harbinger stores it in `.harbinger` folders beside media files. Audiobook and ebook metadata and covers use the `.hbgr` folders described above. Back up the `config` directory to keep server settings, identity, and database-backed state.

Items that represent the same work link to each other across libraries and media types. Their cards show related-work links and detail pages show an **Also available as** section; selecting a link opens the other copy in its own library.

Removing a folder from a library only detaches it. It does not delete the media files. Removing media from a folder is detected by a later scan.

## Community

Join the Harbinger Discord for help, feedback, and release news: https://discord.gg/mHaPetPB5

## Current limitations

Harbinger is under active development. [Plezy](https://github.com/edde746/plezy) is the only supported Plex client; Plex Web, Plex Desktop, Plex for Android, and other Plex clients are not supported.

EPUB is the only readable ebook format. Other ebook formats are listed in book libraries but marked unsupported.

The Audiobookshelf-compatible API covers library browsing, item detail, covers, playback, progress, collections, playlists, bookmarks, and listening stats. Audiobookshelf administration, uploads, podcasts, and e-reader features are not implemented.
