<img src="https://repository-images.githubusercontent.com/1445344455/9d7bd410-fc9f-46b9-b92b-66b792beeaa8" alt="Harbinger: self-hosted media library and discovery">

# Harbinger

A self-hosted server for movies, TV, audiobooks, ebooks, and photos.

Harbinger replaces the usual stack of media servers with one: Plezy and Plex clients for video, OPDS readers and a built-in reader for ebooks, and Audiobookshelf, Storii, and Absorb for audiobooks — one host, one library index, one set of accounts.

Harbinger is an independent implementation of Plex Media Server and is not affiliated with Plex, Inc.

> ⚠️ Harbinger is in alpha. Back up `config` before upgrading.

## Quick start

Pick one:

1. **Run with Docker** (fastest):

   ```sh
   docker run -d --name harbinger --restart unless-stopped \
     -p 32400:32400 -p 4826:4826 -p 13378:13378 -p 2283:2283 \
     -v "$PWD/config:/config" -v "$PWD/media:/media:ro" \
     ghcr.io/danielb2/harbinger:latest
   ```

2. **Run with Compose:** save the [Compose setup](#docker) as `compose.yaml`, then run:

   ```sh
   docker compose up -d
   ```

3. **Run without Docker:** grab a [release binary](#standalone-binaries) and start it.

Then open <http://localhost:4826> and add a library folder under **Settings** (with Docker or Compose, the media mount is `/media`).

## Supported clients

Harbinger is confirmed working with:

- **Movies and TV:** [Plezy](https://plezy.app/) (recommended) and [Plex](https://www.plex.tv/media-server-downloads/?cat=plex+desktop&plat=macos#plex-app) clients
- **Books:** OPDS clients such as [KOReader](https://koreader.rocks/), [Readest](https://readest.com/), and [CrossPoint Reader](https://crosspointreader.com/), plus the built-in web client and reader
- **Audiobooks:** [Audiobookshelf](https://audiobookshelf.org/) apps, [Storii](https://github.com/likhithpraveenk/storii), and [Absorb](https://github.com/pounat/absorb)

## Features

- Movies, TV, audiobooks, ebooks, and photos in one library.
- Metadata and artwork from TMDB, Audible/Audnexus, Google Books, Open Library, and FantLab.
- Playback in [Plezy](https://plezy.app/) (recommended), Plex clients, Audiobookshelf apps (including [Storii](https://github.com/likhithpraveenk/storii) and [Absorb](https://github.com/pounat/absorb)), and the web player, with saved progress. Video that a client cannot play directly is remuxed or transcoded on the fly.
- A built-in reader for EPUB, PDF, MOBI/AZW/AZW3, CBZ, and FB2.
- Photo grid with EXIF details and maps for geotagged photos.
- Manual or scheduled scans, per-user accounts, and links between copies of the same work.
- Optional bilingual subtitles.
- Subtitle search and download from Plex's provider and OpenSubtitles, with automatic timing correction. Downloaded subtitles live in `config`, so media folders can stay read-only.

## Docker

`linux/amd64` and `linux/arm64` images include FFmpeg. Save this as `compose.yaml`:

```yaml
services:
  harbinger:
    container_name: harbinger
    image: ghcr.io/danielb2/harbinger:latest
    ports:
      - "32400:32400"
      - "4826:4826"
      - "13378:13378"
      - "2283:2283"
    volumes:
      - ./config:/config
      - ./media:/media:ro
    restart: unless-stopped
```

Start it with `docker compose up -d`, then add `/media` as a library folder in **Settings**. Or without Compose:

```sh
docker run --name harbinger -p 32400:32400 -p 4826:4826 -p 13378:13378 -p 2283:2283 -v "./config:/config" -v "./media:/media:ro" ghcr.io/danielb2/harbinger:latest
```

The media mount is read-only by default. Remove `:ro` to let server actions delete or rename files, or to write bilingual subtitle sidecars.

Services and ports are configured in `config.toml` inside the config volume — edit it, then restart to apply. See [Configuration](#configuration). Keep the `ports:` mappings above in sync with the ports you set there.

## Standalone binaries

Each [release](https://github.com/danielb2/harbinger/releases) publishes Linux archives (`linux-x86_64`, `linux-aarch64`, and static musl builds), macOS archives (Intel and Apple Silicon), and a `windows-x86_64` archive, each with a `.sha256`. Extract one and run:

```sh
./harbinger --config /path/to/config --bind 0.0.0.0:32400
```

FFmpeg and FFprobe must be on `PATH`; set `HARBINGER_FFMPEG` and `HARBINGER_FFPROBE` to use binaries elsewhere.

## Configuration

`config.toml` and `state.sqlite` live in `./config` (override with `--config`). Ports: Plex `32400`, web `4826`, Audiobookshelf `13378`, Immich `2283`.

The compatibility APIs can be turned off, and their ports changed, in `config.toml`; a toggle set to `false` leaves its port unbound:

```toml
plex_enabled = true          # Plex API; its host and port come from `bind`
audiobookshelf_enabled = true
immich_enabled = true
web_port = 4826
audiobookshelf_port = 13378
immich_port = 2283
mcp_enabled = true           # MCP endpoint on the web port
opds_enabled = true          # OPDS catalog on the web port
```

`--no-api` turns all three compatibility APIs off for one run, and `--port` overrides the web UI port for one run.

## Limitations

- CBR and CB7 files are listed but do not open in the reader yet.
- Immich support and photo libraries are read-only: no uploads, edits, albums, or favorites.
- Audiobookshelf administration, uploads, podcasts, and e-reader features are not implemented.

## Community

https://discord.gg/mHaPetPB5
