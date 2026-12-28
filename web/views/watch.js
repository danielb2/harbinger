// Watch page / video player — rendered client-side from GET /api/web/watch.
//
// The detail strip, breadcrumb trail, secondary rail (poster summary + up next
// / related movies), cross-reference links, and the whole player script are a
// 1:1 port of the retired server page: video element, controls, seek, volume/
// mute, theater/fullscreen, skip intro/credits, audio and subtitle selection
// (synced with Plex clients through the socket), subtitle search/download,
// bilingual translation, progress save, pagehide flush, and keyboard
// shortcuts. Videos in an images library instead use the shared photo browse
// navigation and omit the movie info strip. Everything the view binds is released through
// window.__harbingerViewCleanup on the next navigation (@rules.harbinger.spa).
import { bindCardActions, esc, hydrateBlurUpImages, infoIconSvg, mountBanner, showShortcutsDialog, toggleMediaInfoDialog } from "./cards.js";
import {
  getPhotoFilmstripVisible,
  bindPhotoControlEvents,
  bindPhotoViewTransitions,
  photoBackLink,
  photoDownloadLink,
  photoNavArrow,
  photoToolbarButton,
  preloadAdjacentPhotos,
  renderPhotoFilmstrip,
  setPhotoControlsVisible,
  setPhotoFilmstripVisible,
  syncPhotoFilmstrip,
  togglePhotoFullscreen,
} from "./photo.js";

const THEATER_SVG =
  '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="2" y="6" width="20" height="12" rx="2"/></svg>';
const PLAY_SVG =
  '<svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor" aria-hidden="true"><path d="M7 4.5v15a1 1 0 0 0 1.5.86l12-7.5a1 1 0 0 0 0-1.72l-12-7.5A1 1 0 0 0 7 4.5z"/></svg>';
// An equilateral triangle with a shaded lower facet gives the play control
// an isometric finish while keeping its geometric center at (12, 12).
const IMAGE_LIBRARY_PLAY_SVG =
  '<svg viewBox="0 0 24 24" width="40" height="40" fill="none" aria-hidden="true"><path d="M6 1.6077v20.7846L24 12Z" fill="currentColor"/><path d="M6 22.3923L24 12 12 12Z" fill="rgba(15, 23, 42, .22)"/></svg>';
const IMAGE_LIBRARY_SHORTCUTS = [
  { id: "image-video-shortcut-navigation", label: "Previous / next", value: "← / → · J / K" },
  { id: "image-video-shortcut-play", label: "Play / pause", value: "Space" },
  { id: "image-video-shortcut-info", label: "Information", value: "I" },
  { id: "image-video-shortcut-filmstrip", label: "Filmstrip", value: "S" },
  { id: "image-video-shortcut-fullscreen", label: "Fullscreen", value: "F" },
  { id: "image-video-shortcut-back", label: "Back to library", value: "Esc" },
  { id: "image-video-shortcut-help", label: "Keyboard shortcuts", value: "?" },
];

const PAUSE_SVG =
  '<svg viewBox="0 0 24 24" width="18" height="18" fill="currentColor" aria-hidden="true"><rect x="6" y="5" width="4" height="14" rx="1"/><rect x="14" y="5" width="4" height="14" rx="1"/></svg>';
const SETTINGS_SVG =
  '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>';
const CHECK_SVG =
  '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="20 6 9 17 4 12"></polyline></svg>';
const HEART_SVG =
  '<svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z"></path></svg>';

function el(tag, className, id) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (id) element.id = id;
  return element;
}

function languageOptions(languages, selected) {
  return (languages || [])
    .map(
      ({ code, name }) =>
        `<option value="${esc(code)}"${code === selected ? " selected" : ""}>${esc(name)}</option>`,
    )
    .join("");
}

function loadHlsJs() {
  return new Promise((resolve, reject) => {
    const existing = document.querySelector('script[data-hls-player="true"]');
    if (existing) {
      existing.addEventListener("load", () =>
        window.Hls ? resolve(window.Hls) : reject(new Error("Could not load the HLS player")),
      );
      existing.addEventListener("error", () =>
        reject(new Error("Could not load the HLS player")),
      );
      if (window.Hls) resolve(window.Hls);
      return;
    }
    const script = document.createElement("script");
    script.src = "/web/hls.min.js";
    script.async = true;
    script.dataset.hlsPlayer = "true";
    script.addEventListener("load", () =>
      window.Hls ? resolve(window.Hls) : reject(new Error("Could not load the HLS player")),
    );
    script.addEventListener("error", () =>
      reject(new Error("Could not load the HLS player")),
    );
    document.head.append(script);
  });
}

function renderPlayer(player, markersJson, mid) {
  const audioTracks = Array.isArray(player.audioTracks) ? player.audioTracks : [];
  const subtitleTracks = Array.isArray(player.subtitleTracks)
    ? player.subtitleTracks
    : [];
  const languages = Array.isArray(player.languages) ? player.languages : [];
  const selectedAudio = Number(player.selectedAudioStreamId || 0);
  const selectedSubtitle = Number(player.selectedSubtitleStreamId || 0);
  const streamUrl = player.streamUrl || "";

  const audioOptions = audioTracks
    .map(
      (track) =>
        `<option value="${track.index}" data-stream-id="${track.streamId}" data-track-index="${track.index}" data-language="${esc(track.language || "")}"${track.streamId === selectedAudio ? " selected" : ""}>${esc(track.label || "")}</option>`,
    )
    .join("");
  const audioSection =
    audioTracks.length === 0
      ? '<span class="audio-note" id="audio-track-note">No embedded audio tracks detected.</span>'
      : `<label class="audio-picker">Voice <select id="audio-switcher" class="compact-select audio-select" data-selected-stream-id="${selectedAudio}" aria-label="Voice track"><option value="-1" data-stream-id="0" data-track-index="-1"${selectedAudio === 0 ? " selected" : ""}>Default</option>${audioOptions}</select></label><span class="audio-note" id="audio-track-note" role="status" aria-live="polite"></span>`;

  const subtitleOptions = subtitleTracks
    .map(
      (track, index) =>
        `<option value="${index}" data-language="${esc(track.language || "und")}" data-generating-bilingual="${Boolean(track.generating)}" data-stream-id="${track.streamId}" data-bilingual="${Boolean(track.bilingual)}"${track.streamId === selectedSubtitle ? " selected" : ""} data-pending-bilingual="${Boolean(track.pendingBilingual)}">${esc(track.label || "")}</option>`,
    )
    .join("");
  const subtitlePicker =
    subtitleTracks.length === 0
      ? '<span class="subtitle-note">No external or embedded subtitles detected.</span>'
      : `<label class="subtitle-picker">Subtitles <select id="subtitle-switcher" class="compact-select subtitle-select" data-selected-stream-id="${selectedSubtitle}" data-bilingual-stream-id="${Number(player.bilingualStreamId || 0)}" aria-label="Subtitle track switcher"><option value="-1" data-stream-id="0"${selectedSubtitle === 0 ? " selected" : ""}>Off</option>${subtitleOptions}</select></label><span class="subtitle-note sr-only" role="status" aria-live="polite">External subtitle selection syncs with Plex clients.</span>`;

  const tracksMarkup = subtitleTracks
    .map(
      (track) =>
        `<track kind="subtitles" label="${esc(track.label || "")}" src="${esc(track.url || "")}" />`,
    )
    .join("");

  const translationControls = player.bilingualEnabled
    ? `<div class="subtitle-translation" id="subtitle-translation"><label>From <select id="translate-lang-from" class="translation-first">${languageOptions(languages, player.languagePrimary)}</select></label><label>To <select id="translate-lang-select" class="translation-second">${languageOptions(languages, player.languageSecondary)}</select></label><button type="button" id="translate-prepare-button" class="translate-prepare ctrl-btn" aria-label="Generate bilingual subtitle" title="Generate bilingual subtitle">Translate</button><span class="translation-source-label sr-only" id="translation-source-label" role="status" aria-live="polite"></span><div class="translation-strip" id="translation-strip" role="status" aria-live="polite"><span>Translating…</span><div class="progress-mini-track"><div class="progress-mini-fill" data-translation-fill></div></div><span class="translation-progress-label">0%</span></div><progress class="translation-progress sr-only" id="translation-progress" max="100" value="0" hidden aria-label="Bilingual subtitle generation progress"></progress><span class="translation-status" id="translation-status" role="status" aria-live="polite"></span></div>`
    : "";

  const subtitleSearchDialog = `<dialog class="subtitle-search-dialog" id="subtitle-search-dialog" aria-labelledby="subtitle-search-dialog-heading"><button class="subtitle-search-dialog-close" id="subtitle-search-dialog-close" type="button" aria-label="Close subtitle search" title="Close">×</button><h2 id="subtitle-search-dialog-heading">Search subtitles</h2><div class="subtitle-search-row"><label>Language <select class="subtitle-search-language-select" aria-label="Subtitle search language">${languageOptions(languages, player.languagePrimary)}</select></label><button type="button" class="ctrl-btn subtitle-search-go">Search</button></div><p class="subtitle-search-status" role="status" aria-live="polite"></p><div class="subtitle-search-results"></div></dialog>`;

  const poster = player.artwork
    ? ` poster="${esc(player.artwork)}"`
    : "";
  const needsTranscode = player.webTranscode === true;
  const videoSource = needsTranscode
    ? ""
    : ` src="${esc(streamUrl)}"`;
  return `<article class="theatre-card" id="watch-theatre-card">
  <section class="player-card" id="player-card" aria-label="Video player">
    <div class="player-stage controls-hidden" id="player-stage">
      <video preload="auto" playsinline data-item-id="${esc(mid)}" data-skip-markers="${esc(markersJson)}" data-skip-intro-mode="${esc(player.skipIntroMode || "manual")}" data-skip-credits-mode="${esc(player.skipCreditsMode || "manual")}"${poster}${videoSource} type="${esc(player.mime || "")}">
      ${tracksMarkup}
      Your browser does not support HTML video. <a href="${esc(streamUrl)}">Open the stream</a>.
      </video>
      <div class="transcode-status" id="transcode-status" role="status" aria-live="polite"${needsTranscode ? "" : " hidden"}>Loading stream…</div>
      <div class="skip-controls" role="group" aria-label="Skip controls"><button type="button" class="skip-intro-button" data-skip-kind="intro" title="Skip to two seconds before the intro ends" aria-label="Skip intro" hidden>Skip Intro</button><button type="button" class="skip-credits-button" data-skip-kind="credits" title="Skip to two seconds before the credits end" aria-label="Skip credits" hidden>Skip Credits</button></div>
      <div class="player-controls" id="player-controls">
        <div class="seek-row"><input type="range" id="seek-bar" class="seek-slider" min="0" max="1000" value="0" aria-label="Seek timeline"></div>
        <div class="controls-bar">
          <div class="controls-left">
            <button type="button" id="btn-play-pause" class="ctrl-btn player-play-toggle" data-player-control="play-pause" aria-pressed="false" aria-label="Play" title="Play / Pause"><span id="play-btn-icon" class="player-play-icon" aria-hidden="true">${PLAY_SVG}</span></button>
            <button type="button" class="ctrl-btn" data-player-control="back-10" title="Back 10 seconds">-10s</button>
            <button type="button" class="ctrl-btn" data-player-control="forward-10" title="Forward 10 seconds">+10s</button>
            <div class="volume-group"><button type="button" id="btn-mute" class="ctrl-btn" data-player-control="mute" aria-pressed="false" aria-label="Mute or unmute" title="Mute / Unmute">🔊</button><input type="range" id="volume-slider" class="volume-slider" min="0" max="100" value="100" aria-label="Volume"></div>
            <span id="time-readout" class="time-readout tabular-nums">00:00 / 00:00</span>
          </div>
          <div class="controls-right">
            <button type="button" id="btn-player-cc" class="ctrl-btn player-panel-toggle" aria-haspopup="dialog" aria-controls="player-cc-dialog" aria-expanded="false" aria-label="Subtitles and captions" title="Subtitles and captions">CC</button>
            <button type="button" id="btn-player-settings" class="ctrl-btn player-panel-toggle" aria-haspopup="dialog" aria-controls="player-settings-dialog" aria-expanded="false" aria-label="Player settings" title="Player settings">${SETTINGS_SVG}</button>
            <button type="button" id="btn-player-theater" class="ctrl-btn" data-theater-toggle="true" aria-pressed="false" title="Theatrical view (T)" aria-label="Theatrical view (T)">${THEATER_SVG}</button>
            <button type="button" id="btn-fullscreen" class="ctrl-btn" data-fullscreen="true" aria-label="Toggle fullscreen" title="Fullscreen">⛶</button>
          </div>
        </div>
      </div>
    </div>
    <dialog class="player-panel-dialog" id="player-cc-dialog" aria-labelledby="player-cc-heading">
      <button class="player-panel-close" id="player-cc-dialog-close" type="button" aria-label="Close subtitle settings" title="Close">×</button>
      <h2 id="player-cc-heading">Subtitles &amp; captions</h2>
      <div class="player-panel-body">
        ${subtitlePicker}
        ${translationControls}
        <div class="player-panel-actions">
          <button type="button" class="ctrl-btn subtitle-search-button" id="subtitle-search-button" aria-label="Search subtitles online" title="Search subtitles online">Search subtitles online</button>
        </div>
      </div>
    </dialog>
    <dialog class="player-panel-dialog" id="player-settings-dialog" aria-labelledby="player-settings-heading">
      <button class="player-panel-close" id="player-settings-dialog-close" type="button" aria-label="Close player settings" title="Close">×</button>
      <h2 id="player-settings-heading">Player settings</h2>
      <div class="player-panel-body">
        ${audioSection}
      </div>
    </dialog>
    ${subtitleSearchDialog}
  </section>
  <a class="sr-only" href="${esc(streamUrl)}">Open stream</a>
</article>`;
}

function renderInfoStrip(watch, markersJson, mid) {
  const fixMatch = watch.fixMatch || {};
  const ratingChip = watch.rating
    ? `<span id="meta-rating" class="meta-chip tabular-nums" title="Rating">★ ${esc(watch.rating)}</span>`
    : "";
  const episodeChip = watch.episode
    ? `<span id="meta-episode" class="meta-chip tabular-nums">${esc(watch.episode)}</span>`
    : "";
  const watched = watch.watched === true;
  return `<section class="movie-info-strip" id="movie-info-strip" aria-label="Movie details and actions">
  <div class="info-header-row">
    <div>
      <h1 id="movie-title" class="movie-title">${esc(watch.title || "")}</h1>
      <div class="meta-badges-row">
        <span id="meta-year" class="meta-chip tabular-nums">${esc(watch.year || "—")}</span>
        ${ratingChip}
        <span id="meta-runtime" class="meta-chip tabular-nums">${esc(watch.runtime || "—")}</span>
        <span id="meta-res" class="meta-chip accent tabular-nums">${esc(watch.resolution || "—")}</span>
        <span id="meta-codec" class="meta-chip">${esc(watch.codec || "—")}</span>
        ${episodeChip}
        <span id="meta-id" class="meta-chip tabular-nums">ID: ${esc(mid)}</span>
      </div>
    </div>
    <div class="quick-actions-row">
      <button type="button" id="btn-watched" class="action-chip-btn" aria-pressed="${watched}">${CHECK_SVG}<span id="label-watched">${watched ? "Watched ✓" : "Watched"}</span></button>
      <button type="button" id="btn-favorite" class="action-chip-btn" aria-pressed="false">${HEART_SVG}<span id="label-favorite">Favorite</span></button>
      <button type="button" id="btn-fix-match" class="action-chip-btn" data-fix-match data-item-id="${esc(fixMatch.itemId || mid)}" data-library="${esc(String(fixMatch.library ?? ""))}" data-folder="${esc(String(fixMatch.folder ?? ""))}" data-path="${esc(fixMatch.path || "")}"><span>Match Metadata</span></button>
      <button type="button" id="btn-open-info" class="action-chip-btn icon-only" data-media-info data-info-url="${esc(watch.infoUrl || "")}" data-skip-markers="${esc(markersJson)}" aria-label="Stream info (I)" aria-controls="media-info-panel" aria-pressed="false" title="Stream info (I)">${infoIconSvg(16)}</button>
    </div>
  </div>
  <p id="movie-synopsis" class="compact-synopsis" data-expandable>${esc(watch.synopsis || "")}</p>
  <p id="watch-action-status" class="status-note" role="status" aria-live="polite"></p>
</section>`;
}

function renderRail(rail, watch) {
  const poster = rail.poster || {};
  const items = Array.isArray(rail.items) ? rail.items : [];
  const posterMarkup = poster.artwork
    ? `<img id="watch-poster-artwork" data-blur-up data-aspect-ratio="2 / 3" src="${esc(poster.artwork)}" alt="${esc(watch.title || "")} poster" loading="lazy">`
    : `<div class="poster-thumb-placeholder" aria-hidden="true">${esc(poster.initial || "")}</div>`;
  const itemsMarkup = items.length
    ? items
        .map(
          (item) =>
            `<a id="up-next-item-${esc(item.id)}" class="up-next-item" role="listitem" data-spa-link href="${esc(item.href)}"><span class="up-next-thumb"><img id="up-next-cover-${esc(item.id)}" data-blur-up data-aspect-ratio="16 / 9" src="${esc(item.cover)}" alt="" loading="lazy"></span><span class="up-next-info"><span id="up-next-title-${esc(item.id)}" class="up-next-title">${esc(item.title || "")}</span><span id="up-next-sub-${esc(item.id)}" class="up-next-sub tabular-nums">${esc(item.sub || "")}</span></span></a>`,
        )
        .join("")
    : `<p class="note">${esc(rail.empty || "")}</p>`;
  return `<aside id="secondary-rail" class="secondary-rail" aria-label="Poster summary and related library items"><section id="rail-poster-summary" class="rail-card"><div class="poster-summary-box"><div class="poster-thumb-wrap">${posterMarkup}</div><div class="poster-meta-list"><div id="poster-meta-title-display" class="poster-meta-title">${esc(watch.title || "")}</div><div class="poster-meta-row"><span class="poster-meta-key">Year:</span><span id="poster-meta-year" class="poster-meta-val tabular-nums">${esc(watch.year || "—")}</span></div><div class="poster-meta-row"><span class="poster-meta-key">Genres:</span><span id="poster-meta-genres" class="poster-meta-val">${esc(watch.genres || "—")}</span></div><div class="poster-meta-row"><span class="poster-meta-key">Audio:</span><span id="poster-meta-audio" class="poster-meta-val" title="${esc(watch.audio || "")}">${esc(watch.audio || "—")}</span></div><div class="poster-meta-row"><span class="poster-meta-key">Subs:</span><span id="poster-meta-subs" class="poster-meta-val" title="${esc(watch.subtitlesFull || "")}">${esc(watch.subtitles || "—")}</span></div></div></div></section><section id="rail-up-next" class="rail-card"><h2 id="rail-up-next-title" class="rail-section-title"><span>${esc(rail.heading || "")}</span><span id="up-next-count" class="tabular-nums" style="font-size:11px;color:var(--hb-text-muted);">${Number(rail.count || items.length)} items</span></h2><div id="up-next-list" class="up-next-list" role="list">${itemsMarkup}</div></section></aside>`;
}

const KIND_LABELS = { movie: "Movie", tv: "TV", book: "Book", audiobook: "Audiobook" };

function renderRelated(related) {
  if (!related.length) return "";
  const links = related
    .slice(0, 8)
    .map((link) => {
      const cover = link.cover
        ? `<img class="related-cover" data-blur-up data-aspect-ratio="2 / 3" src="${esc(link.cover)}" alt="" loading="lazy">`
        : "";
      const kind = KIND_LABELS[link.kind] || link.kind || "";
      return `<a class="related-link" data-spa-link href="${esc(link.href || "")}" title="${esc(link.title || "")} in ${esc(link.library || "")}">${cover}${esc(kind)} · ${esc(link.library || "")}</a>`;
    })
    .join("");
  return `<section class="related-section" id="watch-related-section"><h2 id="watch-related-heading">Also available as</h2><div class="related-links" id="watch-related-links">${links}</div></section>`;
}

// Videos inside an images library use the photo viewer's full-screen shell,
// but keep the real player and its playback controls. The ordinary watch
// layout (including its secondary rail) is only for non-image libraries.
function renderImageLibraryVideo(json, root, navigation, mid, markersJson) {
  const view = el("section", "photo-view controls-hidden image-library-video-view", "photo-view");
  view.dataset.mediaId = mid;
  view.setAttribute("aria-label", "Video viewer");
  const layout = el("div", "photo-view-layout", "photo-view-layout");
  const primary = el("div", "photo-view-primary", "photo-view-primary");
  const stageRow = el("div", "photo-view-stage-row", "photo-view-stage-row");
  const playerHost = el("div", "watch-player", "watch-player");
  playerHost.innerHTML = renderPlayer(json.player || {}, markersJson, mid);
  playerHost.querySelector("#btn-player-theater")?.remove();
  playerHost.querySelector("#btn-fullscreen")?.remove();

  const playerCard = playerHost.querySelector("#player-card");
  playerCard?.classList.add("photo-view-player-card");
  const playerArticle = playerHost.querySelector("article.theatre-card");
  playerArticle?.classList.add("photo-view-player-article");
  const stage = playerHost.querySelector("#player-stage");
  stage?.classList.add("photo-view-stage");

  const header = el("header", "photo-view-header", "photo-view-header");
  const actions = el("div", "photo-view-actions", "photo-view-actions");
  const searchButton = el("button", "icon-btn", "photo-view-search");
  searchButton.type = "button";
  searchButton.setAttribute("aria-label", "Search all media");
  searchButton.title = "Search all media";
  searchButton.innerHTML =
    '<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>';
  searchButton.addEventListener("click", () => {
    document.body.classList.add("photo-search-open");
    document.getElementById("global-media-search")?.focus();
  });
  const stripButton = photoToolbarButton(
    "photo-view-filmstrip-toggle",
    "Filmstrip",
    "S",
    true,
  );
  const fullscreenButton = el("button", "icon-btn", "photo-view-fullscreen");
  fullscreenButton.type = "button";
  fullscreenButton.setAttribute("aria-label", "Fullscreen (F)");
  fullscreenButton.title = "Fullscreen (F)";
  fullscreenButton.innerHTML =
    '<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H3v5"/><path d="M16 3h5v5"/><path d="M21 16v5h-5"/><path d="M3 16v5h5"/></svg>';
  fullscreenButton.addEventListener("click", togglePhotoFullscreen);
  const downloadLink = photoDownloadLink(
    json.player?.streamUrl,
    json.player?.title || json.watch?.title,
    "video",
  );
  const infoButton = el("button", "icon-btn photo-view-info-button", "photo-view-info");
  infoButton.type = "button";
  infoButton.dataset.mediaInfo = "";
  infoButton.dataset.mediaInfoRail = "";
  infoButton.dataset.infoUrl = json.watch?.infoUrl || `/web/info?id=${encodeURIComponent(mid)}`;
  infoButton.dataset.itemId = mid;
  if (json.watch?.map) infoButton.dataset.map = JSON.stringify(json.watch.map);
  infoButton.dataset.skipMarkers = markersJson;
  infoButton.setAttribute("aria-label", "Video information (I)");
  infoButton.setAttribute("aria-controls", "media-info-panel");
  infoButton.setAttribute("aria-pressed", "false");
  infoButton.title = "Video information (I)";
  infoButton.innerHTML = infoIconSvg(17);
  actions.append(searchButton, stripButton, fullscreenButton, downloadLink, infoButton);
  header.append(photoBackLink(json.library?.id, mid), actions);
  stage?.append(header);

  // A visible play affordance distinguishes a video from a still photo. The
  // existing player controls remain available on hover; this button simply
  // invokes the same play/pause path as the bottom control.
  const playButton = el("button", "image-library-video-play", "image-library-video-play");
  playButton.type = "button";
  playButton.setAttribute("aria-label", "Play video");
  playButton.title = "Play video";
  playButton.innerHTML = IMAGE_LIBRARY_PLAY_SVG;
  stage?.append(playButton);

  const prevLink = photoNavArrow("prev", navigation.prev);
  const nextLink = photoNavArrow("next", navigation.next);
  if (prevLink) stageRow.append(prevLink);
  stageRow.append(playerHost);
  if (nextLink) stageRow.append(nextLink);
  primary.append(stageRow);
  const filmstripItems = Array.isArray(json.filmstrip) ? json.filmstrip : [];
  const filmstrip = renderPhotoFilmstrip(filmstripItems);
  primary.append(filmstrip);
  stripButton.hidden = filmstripItems.length === 0;
  let stripVisible = getPhotoFilmstripVisible();
  const syncStrip = () => {
    const visible = stripVisible && filmstripItems.length > 0;
    syncPhotoFilmstrip(view, filmstrip, stripButton, visible);
  };
  const toggleStrip = () => {
    if (!filmstripItems.length) return;
    stripVisible = !stripVisible;
    setPhotoFilmstripVisible(stripVisible);
    syncStrip();
  };
  stripButton.addEventListener("click", toggleStrip);
  syncStrip();
  preloadAdjacentPhotos(filmstripItems, mid, navigation.next, navigation.prev);
  layout.append(primary);
  view.append(layout);
  root.append(view);
  return bindPhotoViewTransitions(view);
}

function renderWatch(json, url, root) {
  root.replaceChildren();
  // Dialogs and card actions are shared across every surface (@rules.dry).
  bindCardActions();

  const watch = json.watch || {};
  const player = json.player || {};
  const rail = json.rail || {};
  const related = Array.isArray(json.related) ? json.related : [];
  const breadcrumbs = Array.isArray(json.breadcrumbs) ? json.breadcrumbs : [];
  const navigation =
    json.navigation && typeof json.navigation === "object" ? json.navigation : null;
  const mid = watch.mediaId || (json.item && json.item.mediaId) || "";
  const markersJson = JSON.stringify(Array.isArray(player.markers) ? player.markers : []);

  const imageLibraryVideo =
    Boolean(navigation) &&
    (json.library?.kind === "images" || json.watch?.kind === "images");
  if (imageLibraryVideo) {
    const cleanupView = renderImageLibraryVideo(json, root, navigation, mid, markersJson);
    document.title = `${watch.title || "Watch"} · harbinger`;
    wireWatchPlayer(json, root, cleanupView);
    return;
  }

  const layout = el("div", "watch-grid", "watch-grid");
  const primary = el("div", "primary-column", "watch-primary-column");

  if (breadcrumbs.length) {
    const nav = el("nav", "breadcrumb", "watch-breadcrumb");
    nav.setAttribute("aria-label", "Breadcrumb");
    breadcrumbs.forEach((crumb, index) => {
      if (index > 0) {
        const separator = el("span", "breadcrumb-separator");
        separator.textContent = "/";
        nav.append(separator);
      }
      const link = el("a");
      link.href = crumb.href || "/";
      link.setAttribute("data-spa-link", "");
      link.textContent = crumb.label || "";
      nav.append(link);
    });
    primary.append(nav);
  }

  const playerHost = el("div", "watch-player");
  playerHost.id = "watch-player";
  playerHost.innerHTML = renderPlayer(player, markersJson, mid);
  if (!navigation) {
    const infoHost = el("div", "watch-info");
    infoHost.id = "watch-info";
    infoHost.innerHTML = renderInfoStrip(watch, markersJson, mid);
    primary.append(playerHost, infoHost);
  } else {
    // Image-library videos stay in the photo browsing flow: the player and
    // navigation are the focus, without the movie detail strip.
    primary.append(playerHost);
  }
  const relatedMarkup = renderRelated(related);
  if (relatedMarkup) {
    const relatedHost = el("div", "watch-related");
    relatedHost.id = "watch-related";
    relatedHost.innerHTML = relatedMarkup;
    primary.append(relatedHost);
  }

  const railHost = el("div", "watch-rail");
  railHost.id = "watch-rail";
  railHost.innerHTML = renderRail(rail, watch);

  layout.append(primary, railHost);
  root.append(layout);
  mountBanner(root, watch.banner, layout);
  hydrateBlurUpImages(root);
  document.title = `${watch.title || "Watch"} · harbinger`;

  // Watched/favorite chips (the favorite toggle is local UI state, matching
  // the audiobook detail; watched persists through /web/watch-action).
  const statusLine = root.querySelector("#watch-action-status");
  const watchedButton = root.querySelector("#btn-watched");
  watchedButton?.addEventListener("click", async () => {
    const next = watchedButton.getAttribute("aria-pressed") !== "true";
    watchedButton.disabled = true;
    if (statusLine) statusLine.textContent = "";
    try {
      const response = await fetch("/web/watch-action", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ action: next ? "watched" : "unwatched", id: mid }),
      });
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      watchedButton.setAttribute("aria-pressed", String(next));
      const label = root.querySelector("#label-watched");
      if (label) label.textContent = next ? "Watched ✓" : "Watched";
    } catch (error) {
      if (statusLine) {
        statusLine.textContent =
          error instanceof TypeError
            ? "Lost connection to Harbinger. Watch status was not saved."
            : "Could not update watch status. Try again.";
      }
    } finally {
      watchedButton.disabled = false;
    }
  });
  const favoriteButton = root.querySelector("#btn-favorite");
  favoriteButton?.addEventListener("click", () => {
    const next = favoriteButton.getAttribute("aria-pressed") !== "true";
    favoriteButton.setAttribute("aria-pressed", String(next));
    const label = root.querySelector("#label-favorite");
    if (label) label.textContent = next ? "Favorited" : "Favorite";
  });

  wireWatchPlayer(json, root);
}

function wireWatchPlayer(json, root, cleanupView = null) {
  const player = json.player || {};
  const itemId = (json.watch && json.watch.mediaId) || "";
  const navigation =
    json.navigation && typeof json.navigation === "object" ? json.navigation : null;
  const cleanupTasks = cleanupView ? [cleanupView] : [];
  let tearingDown = false;

  // Player overlays: the control bar sits on the video; detailed audio,
  // subtitle, and generation controls live behind CC and Settings dialogs so
  // they do not occupy player space until requested.
  const articleHost = root.querySelector(".theatre-card");
  const ccDialog = articleHost?.querySelector("#player-cc-dialog");
  const settingsDialog = articleHost?.querySelector("#player-settings-dialog");
  const wirePlayerDialog = (dialog, triggerId, closeId, otherDialog) => {
    if (!dialog) return;
    const trigger = articleHost?.querySelector(`#${triggerId}`);
    const closeButton = dialog.querySelector(`#${closeId}`);
    const closeDialog = () => {
      if (dialog.open) dialog.close();
    };
    trigger?.addEventListener("click", () => {
      if (dialog.open) {
        closeDialog();
        return;
      }
      if (otherDialog?.open) otherDialog.close();
      dialog.showModal();
      trigger.setAttribute("aria-expanded", "true");
    });
    dialog.addEventListener("close", () => {
      trigger?.setAttribute("aria-expanded", "false");
    });
    closeButton?.addEventListener("click", closeDialog);
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) closeDialog();
    });
    dialog.addEventListener("keydown", (event) => {
      if (event.key === "Escape") {
        event.preventDefault();
        closeDialog();
      }
    });
  };
  wirePlayerDialog(ccDialog, "btn-player-cc", "player-cc-dialog-close", settingsDialog);
  wirePlayerDialog(settingsDialog, "btn-player-settings", "player-settings-dialog-close", ccDialog);

  const video = root.querySelector("video");
  if (video) {
    // Containers browsers cannot demux (AVI/FLV/WMV) stream as on-the-fly
    // HLS: each 4-second segment is transcoded by the server as playback
    // reaches it, so playback starts immediately and seeking is per segment.
    if (player.webTranscode === true && !video.getAttribute("src")) {
      const status = articleHost?.querySelector("#transcode-status");
      const hlsUrl = player.hlsUrl || "";
      let hlsInstance = null;
      let cancelled = false;
      cleanupTasks.push(() => {
        cancelled = true;
        if (hlsInstance) {
          try {
            hlsInstance.destroy();
          } catch (_) {}
          hlsInstance = null;
        }
      });
      const fail = (message) => {
        if (cancelled || !status) return;
        status.hidden = false;
        status.textContent = `Could not play this video: ${message}`;
      };
      (async () => {
        try {
          if (!hlsUrl) throw new Error("playback stream unavailable");
          let Hls = window.Hls;
          if (!Hls) {
            try {
              Hls = await loadHlsJs();
            } catch (_) {
              Hls = null;
            }
          }
          if (cancelled) return;
          if (Hls && typeof Hls.isSupported === "function" && Hls.isSupported()) {
            hlsInstance = new Hls({
              enableWorker: true,
              // Keep only a short look-ahead so playback streams on the fly
              // instead of transcoding the whole file up front.
              maxBufferLength: 12,
              maxMaxBufferLength: 16,
              maxBufferSize: 16 * 1024 * 1024,
              backBufferLength: 30,
            });
            hlsInstance.on(Hls.Events.ERROR, (_event, data) => {
              if (data?.fatal) fail(data.details || "stream error");
            });
            hlsInstance.loadSource(hlsUrl);
            hlsInstance.attachMedia(video);
          } else if (video.canPlayType("application/vnd.apple.mpegurl")) {
            video.src = hlsUrl;
            video.load();
          } else {
            throw new Error("HLS playback is not supported in this browser");
          }
          if (status) status.hidden = false;
          video.addEventListener(
            "loadedmetadata",
            () => {
              if (status) status.hidden = true;
            },
            { once: true },
          );
        } catch (error) {
          fail(error.message || "stream error");
        }
      })();
    }
    // Hide the video overlays immediately when the pointer is not over the
    // stage; hovering (or focusing the controls / tapping on touch) brings
    // them back. No idle timer.
    const playerStage = articleHost?.querySelector("#player-stage");
    const imageVideoView = playerStage?.closest(".image-library-video-view");
    // Image-library videos share the photo viewer's primary surface so the
    // sibling navigation arrows cannot cause a pointerleave flicker.
    const playerControlsSurface =
      imageVideoView?.querySelector(".photo-view-primary") || playerStage;
    const setPlayerControlsHidden = (hidden) => {
      if (!playerStage) return;
      playerStage.classList.toggle("controls-hidden", hidden);
      if (imageVideoView) setPhotoControlsVisible(imageVideoView, !hidden);
    };
    const showPlayerControls = () => setPlayerControlsHidden(false);
    const hidePlayerControls = () => setPlayerControlsHidden(true);
    if (imageVideoView) {
      cleanupTasks.push(
        bindPhotoControlEvents(
          playerControlsSurface,
          showPlayerControls,
          hidePlayerControls,
        ),
      );
    } else {
      // Ordinary movie/TV playback keeps its existing player hover contract.
      playerControlsSurface?.addEventListener("pointerenter", showPlayerControls);
      playerControlsSurface?.addEventListener("pointermove", showPlayerControls);
      playerControlsSurface?.addEventListener("pointerdown", showPlayerControls);
      playerControlsSurface?.addEventListener("pointerleave", (event) => {
        if (event.pointerType === "touch") return;
        // Hide as soon as the pointer leaves, even if a clicked control kept
        // focus — otherwise toggling theater mode leaves the bar stuck open.
        hidePlayerControls();
      });
      playerControlsSurface?.addEventListener("touchstart", showPlayerControls, { passive: true });
      playerControlsSurface?.addEventListener("focusin", showPlayerControls);
      playerControlsSurface?.addEventListener("focusout", () => {
        if (playerControlsSurface?.contains(document.activeElement)) return;
        hidePlayerControls();
      });
    }
    setPlayerControlsHidden(true);

    let skipMarkers = [];
    try {
      skipMarkers = JSON.parse(video.dataset.skipMarkers || "[]");
    } catch (_) {
      skipMarkers = [];
    }
    if (!Array.isArray(skipMarkers)) skipMarkers = [];
    const skipModes = {
      intro: video.dataset.skipIntroMode || "manual",
      credits: video.dataset.skipCreditsMode || "manual",
    };
    const skipHandled = new Set();
    const skipButtons = [
      ...(video.closest("article")?.querySelectorAll(".skip-controls button") || []),
    ];
    const markerKind = (marker) =>
      marker && (marker.type === "credits" || marker.type === "credit")
        ? "credits"
        : "intro";
    const markerTarget = (marker) =>
      Math.max(0, Number(marker.endTimeOffset) / 1000 - 2);
    const setSkipButton = (kind, visible) => {
      const button = skipButtons.find((candidate) => candidate.dataset.skipKind === kind);
      if (button) button.hidden = !visible;
    };
    const syncSkipMarkers = (allowAutomatic = !video.paused) => {
      const current = Number.isFinite(video.currentTime) ? video.currentTime : 0;
      let visibleIntro = false;
      let visibleCredits = false;
      skipMarkers.forEach((marker, index) => {
        const kind = markerKind(marker);
        const start = Number(marker.startTimeOffset) / 1000;
        const end = Number(marker.endTimeOffset) / 1000;
        if (!Number.isFinite(start) || !Number.isFinite(end) || end <= start) return;
        const key = String(marker.id ?? index);
        const inside = current >= start && current < end;
        const mode = skipModes[kind];
        if (inside && mode === "automatic" && allowAutomatic && !skipHandled.has(key)) {
          skipHandled.add(key);
          const target = Math.max(start, markerTarget(marker));
          if (Math.abs(video.currentTime - target) > 0.1) video.currentTime = target;
          return;
        }
        if (inside && mode === "manual" && !skipHandled.has(key)) {
          if (kind === "intro") visibleIntro = true;
          else visibleCredits = true;
        }
      });
      setSkipButton("intro", visibleIntro);
      setSkipButton("credits", visibleCredits);
    };
    skipButtons.forEach((button) =>
      button.addEventListener("click", () => {
        const kind = button.dataset.skipKind;
        const marker = skipMarkers.find(
          (candidate) =>
            markerKind(candidate) === kind &&
            Number(candidate.startTimeOffset) / 1000 <= video.currentTime &&
            Number(candidate.endTimeOffset) / 1000 >= video.currentTime,
        );
        if (!marker) return;
        skipHandled.add(String(marker.id ?? skipMarkers.indexOf(marker)));
        video.currentTime = Math.max(
          Number(marker.startTimeOffset) / 1000,
          markerTarget(marker),
        );
        button.hidden = true;
      }),
    );
    video.addEventListener("loadedmetadata", () => syncSkipMarkers(false));
    video.addEventListener("play", () => syncSkipMarkers(true));

    // ---- audio track switching -------------------------------------------
    const audioSelect = video.closest("article")?.querySelector(".audio-select");
    const audioNote = video.closest("article")?.querySelector(".audio-note");
    const applyAudioTrack = (trackIndex) => {
      if (!video.audioTracks) {
        if (audioNote) audioNote.textContent = "This browser cannot switch embedded voice tracks.";
        return;
      }
      [...video.audioTracks].forEach((track, index) => {
        track.enabled = index === trackIndex;
      });
      if (audioNote) audioNote.textContent = "";
    };
    if (audioSelect) {
      const applyServerAudio = (streamId) => {
        const option = [...audioSelect.options].find(
          (candidate) => Number(candidate.dataset.streamId || 0) === streamId,
        );
        if (!option) return;
        audioSelect.value = option.value;
        audioSelect.dataset.selectedStreamId = String(streamId);
        applyAudioTrack(Number(option.dataset.trackIndex ?? -1));
      };
      applyServerAudio(Number(audioSelect.dataset.selectedStreamId || 0));
      audioSelect.addEventListener("change", (event) => {
        const select = event.currentTarget;
        const option = select.selectedOptions[0];
        const streamId = Number(option?.dataset.streamId || 0);
        select.dataset.selectedStreamId = String(streamId);
        applyAudioTrack(Number(option?.dataset.trackIndex ?? -1));
        fetch("/web/audio-selection", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ id: itemId, stream_id: streamId }),
        }).catch(() => {
          if (audioNote) audioNote.textContent = "Could not save the voice selection.";
        });
      });
      video.addEventListener(
        "loadedmetadata",
        () =>
          applyAudioTrack(
            Number(audioSelect.selectedOptions[0]?.dataset.trackIndex ?? -1),
          ),
        { once: true },
      );
    }

    // ---- subtitles: selection, socket sync, browser tracks ----------------
    const subtitleSelect = video.closest("article")?.querySelector(".subtitle-select");
    let pendingBilingualNoticeVisible = false;
    let lastSubtitleValue = subtitleSelect?.value ?? "-1";
    let startPendingBilingual = null;
    let activeStreamingSourceKey = null;
    let activeStreamingSourceName = null;
    let updateTranslationSourceLabel = () => {};
    const applySubtitle = (selected) => {
      [...video.textTracks].forEach((track, index) => {
        track.mode = index === selected ? "showing" : "disabled";
      });
      if (subtitleSelect) subtitleSelect.value = String(selected);
    };
    const subtitleOptionForStream = (streamId) =>
      [...(subtitleSelect?.options || [])].find(
        (option) => Number(option.dataset.streamId || 0) === streamId,
      );
    const applyServerSubtitle = (streamId) => {
      const option = subtitleOptionForStream(streamId);
      if (!option) {
        applySubtitle(-1);
        subtitleSelect.dataset.selectedStreamId = String(streamId);
        return;
      }
      applySubtitle(Number(option.value));
      subtitleSelect.dataset.selectedStreamId = String(streamId);
    };
    if (subtitleSelect) {
      applyServerSubtitle(Number(subtitleSelect.dataset.selectedStreamId || 0));
      lastSubtitleValue = subtitleSelect.value;
      const subtitleQuery = new URLSearchParams({ id: itemId });
      subtitleSelect.addEventListener("change", (event) => {
        const select = event.currentTarget;
        const option = select.selectedOptions[0];
        if (option?.dataset.pendingBilingual === "true") {
          if (startPendingBilingual) startPendingBilingual(select, option);
          return;
        }
        lastSubtitleValue = String(select.value);
        const streamId = Number(option?.dataset.streamId || 0);
        applySubtitle(Number(select.value));
        select.dataset.selectedStreamId = String(streamId);
        fetch("/web/subtitle-selection", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ id: itemId, stream_id: streamId }),
        }).catch(() => {});
      });
      const subtitleSocketUrl = new URL(
        "/web/subtitle-selection/socket",
        window.location.href,
      );
      subtitleSocketUrl.protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
      subtitleSocketUrl.search = subtitleQuery.toString();
      let subtitleSelectionSocket = null;
      let subtitleSelectionReconnectTimer = null;
      let subtitleSelectionSocketActive = true;
      const connectSubtitleSelectionSocket = () => {
        if (!subtitleSelectionSocketActive || !subtitleSelect.isConnected) return;
        const socket = new WebSocket(subtitleSocketUrl);
        subtitleSelectionSocket = socket;
        socket.addEventListener("message", (event) => {
          try {
            const selection = JSON.parse(event.data);
            const streamId = Number(selection.streamId || 0);
            if (streamId !== Number(subtitleSelect.dataset.selectedStreamId || 0)) {
              applyServerSubtitle(streamId);
            }
          } catch (_) {}
        });
        socket.addEventListener("close", () => {
          if (
            !subtitleSelectionSocketActive ||
            subtitleSelectionSocket !== socket ||
            !subtitleSelect.isConnected
          ) {
            return;
          }
          subtitleSelectionReconnectTimer = window.setTimeout(
            connectSubtitleSelectionSocket,
            3000,
          );
        });
      };
      const subtitleSelectionObserver = new MutationObserver(() => {
        if (!subtitleSelect.isConnected) stopSubtitleSelectionSocket();
      });
      const stopSubtitleSelectionSocket = () => {
        subtitleSelectionSocketActive = false;
        if (subtitleSelectionReconnectTimer) clearTimeout(subtitleSelectionReconnectTimer);
        subtitleSelectionSocket?.close();
        subtitleSelectionObserver.disconnect();
      };
      subtitleSelectionObserver.observe(document.body, { childList: true, subtree: true });
      connectSubtitleSelectionSocket();
      window.addEventListener("pagehide", stopSubtitleSelectionSocket);
      cleanupTasks.push(() => {
        stopSubtitleSelectionSocket();
        window.removeEventListener("pagehide", stopSubtitleSelectionSocket);
      });
      const addBrowserEmbeddedTracks = () => {
        const servedTracks = new Set(
          [...video.querySelectorAll("track")].map((element) => element.track).filter(Boolean),
        );
        [...video.textTracks].forEach((track, index) => {
          if (servedTracks.has(track) || !["subtitles", "captions"].includes(track.kind)) return;
          if (subtitleSelect.querySelector(`option[data-browser-track="${index}"]`)) return;
          const option = document.createElement("option");
          option.value = String(index);
          option.dataset.streamId = "0";
          option.dataset.browserTrack = String(index);
          option.textContent = `Embedded: ${track.label || track.language || `Track ${index + 1}`}`;
          subtitleSelect.append(option);
        });
      };
      video.addEventListener("loadedmetadata", addBrowserEmbeddedTracks, { once: true });
      const embeddedTimer = setTimeout(addBrowserEmbeddedTracks, 0);
      cleanupTasks.push(() => clearTimeout(embeddedTimer));
    }

    // ---- subtitle search (@rules.subtitles.search_sources) ----------------
    const subtitleSearchDialog = video
      .closest("article")
      ?.querySelector(".subtitle-search-dialog");
    const subtitleSearchButton = video
      .closest("article")
      ?.querySelector(".subtitle-search-button");
    if (subtitleSearchDialog && subtitleSearchButton) {
      const searchLanguageSelect = subtitleSearchDialog.querySelector(
        ".subtitle-search-language-select",
      );
      const searchGoButton = subtitleSearchDialog.querySelector(".subtitle-search-go");
      const searchStatus = subtitleSearchDialog.querySelector(".subtitle-search-status");
      const searchResults = subtitleSearchDialog.querySelector(".subtitle-search-results");
      // The download poll must not outlive the view: in-page navigation has
      // no page unload, so an abandoned download would otherwise keep polling
      // (and writing to detached DOM) for its full retry window.
      let subtitleDownloadPollTimer = null;
      let subtitleDownloadPollActive = true;
      cleanupTasks.push(() => {
        subtitleDownloadPollActive = false;
        if (subtitleDownloadPollTimer) clearTimeout(subtitleDownloadPollTimer);
        subtitleDownloadPollTimer = null;
      });
      subtitleSearchDialog
        .querySelector(".subtitle-search-dialog-close")
        ?.addEventListener("click", () => subtitleSearchDialog.close());
      subtitleSearchButton.addEventListener("click", () => {
        if (ccDialog?.open) ccDialog.close();
        subtitleSearchDialog.showModal();
        searchLanguageSelect?.focus();
      });
      const addDownloadedTrack = (trackInfo) => {
        if (
          !subtitleSelect ||
          subtitleSelect.querySelector(`option[data-stream-id="${trackInfo.streamId}"]`)
        ) {
          return;
        }
        const track = document.createElement("track");
        track.kind = "subtitles";
        track.label = trackInfo.label;
        track.src = trackInfo.url;
        video.append(track);
        const option = document.createElement("option");
        option.value = String(Math.max(0, video.textTracks.length - 1));
        option.dataset.streamId = String(trackInfo.streamId);
        option.textContent = trackInfo.label;
        subtitleSelect.append(option);
        subtitleSelect.value = option.value;
        subtitleSelect.dataset.selectedStreamId = String(trackInfo.streamId);
        lastSubtitleValue = option.value;
        fetch("/web/subtitle-selection", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ id: itemId, stream_id: trackInfo.streamId }),
        }).catch(() => {});
      };
      const runSubtitleSearch = async () => {
        if (!searchGoButton || !searchLanguageSelect || !searchStatus || !searchResults) return;
        searchStatus.textContent = "Searching…";
        searchResults.replaceChildren();
        searchGoButton.disabled = true;
        try {
          const params = new URLSearchParams({
            id: itemId,
            language: searchLanguageSelect.value,
          });
          const response = await fetch(`/web/subtitle-search?${params}`, { cache: "no-store" });
          const data = await response.json();
          if (!response.ok || !data.available) {
            searchStatus.textContent = data.message || `Search failed (${response.status}).`;
            return;
          }
          searchStatus.textContent = data.results.length
            ? ""
            : "No subtitles found for this item.";
          if (Array.isArray(data.warnings) && data.warnings.length) {
            searchStatus.textContent = `${searchStatus.textContent} ${data.warnings.join(" ")}`;
          }
          for (const result of data.results) {
            const row = document.createElement("div");
            row.className = "subtitle-search-result";
            const copy = document.createElement("div");
            copy.className = "subtitle-search-result-copy";
            const title = document.createElement("strong");
            title.textContent = result.release || result.label;
            const meta = document.createElement("span");
            const badges = [];
            if (result.perfectMatch) badges.push("hash match");
            if (result.hearingImpaired) badges.push("HI");
            if (typeof result.score === "number") badges.push(`${result.score}%`);
            meta.textContent = badges.join(" · ");
            copy.append(title, meta);
            const button = document.createElement("button");
            button.type = "button";
            button.className = "ctrl-btn subtitle-search-download";
            button.textContent = "Download";
            button.addEventListener("click", () => {
              searchStatus.textContent = "Downloading…";
              fetch("/web/subtitle-download", {
                method: "POST",
                headers: { "content-type": "application/json" },
                body: JSON.stringify({ id: itemId, token: result.token }),
              })
                .then(async (response) => {
                  if (!response.ok) throw new Error("download failed");
                  const started = await response.json();
                  let attempts = 0;
                  const poll = async () => {
                    if (!subtitleDownloadPollActive) return;
                    attempts += 1;
                    if (attempts > 80) {
                      searchStatus.textContent = "Download is taking longer than expected.";
                      return;
                    }
                    try {
                      const statusParams = new URLSearchParams({
                        id: itemId,
                        stream: started.streamId,
                      });
                      const statusResponse = await fetch(
                        `/web/subtitle-download-status?${statusParams}`,
                        { cache: "no-store" },
                      );
                      const statusData = await statusResponse.json();
                      if (statusData.done && statusData.track) {
                        addDownloadedTrack(statusData.track);
                        searchStatus.textContent = "Subtitle added.";
                        return;
                      }
                    } catch (_) {}
                    subtitleDownloadPollTimer = window.setTimeout(poll, 1500);
                  };
                  poll();
                })
                .catch(() => {
                  searchStatus.textContent = "Download failed.";
                });
            });
            row.append(copy, button);
            searchResults.append(row);
          }
        } catch (_) {
          searchStatus.textContent = "Search failed.";
        } finally {
          searchGoButton.disabled = false;
        }
      };
      searchGoButton?.addEventListener("click", runSubtitleSearch);
      searchLanguageSelect?.addEventListener("keydown", (event) => {
        if (event.key === "Enter") {
          event.preventDefault();
          runSubtitleSearch();
        }
      });
    }

    // ---- bilingual translation --------------------------------------------
    const translationControls = video
      .closest("article")
      ?.querySelector(".subtitle-translation");
    if (translationControls) {
      let translatedTrackUrl = null;
      let translatedTrack = null;
      let translatedOption = null;
      let translatedCueKeys = new Set();
      let translationPollTimer = null;
      let generationProgressTimer = null;
      let generationProgressPending = false;
      let latestTranslationRequest = null;
      const sourceLabel = translationControls.querySelector(".translation-source-label");
      const status = translationControls.querySelector(".translation-status");
      const clearPendingBilingualNotice = () => {
        if (!pendingBilingualNoticeVisible || !status) return;
        pendingBilingualNoticeVisible = false;
        status.textContent = "";
        status.removeAttribute("role");
        status.setAttribute("aria-live", "polite");
      };
      updateTranslationSourceLabel = () => {
        const option = subtitleSelect?.selectedOptions[0];
        const selectedName = option?.textContent.trim() || "No subtitle selected";
        const selectedKey =
          option?.dataset.browserTrack !== undefined
            ? `embedded:${option.dataset.browserTrack}`
            : `stream:${Number(option?.dataset.streamId || 0)}`;
        if (activeStreamingSourceKey && activeStreamingSourceKey !== selectedKey) {
          sourceLabel.textContent = `Selected: ${selectedName} · current translation still uses ${activeStreamingSourceName}`;
        } else if (activeStreamingSourceKey) {
          sourceLabel.textContent = `Live translation source: ${activeStreamingSourceName}`;
        } else {
          sourceLabel.textContent = `Selected translation source: ${selectedName}`;
        }
      };
      subtitleSelect?.addEventListener("change", clearPendingBilingualNotice);
      subtitleSelect?.addEventListener("change", updateTranslationSourceLabel);
      updateTranslationSourceLabel();
      cleanupTasks.push(() => {
        if (translationPollTimer) clearInterval(translationPollTimer);
        if (generationProgressTimer) clearInterval(generationProgressTimer);
        if (translatedTrackUrl) URL.revokeObjectURL(translatedTrackUrl);
      });
      const addTranslatedCues = (contents, track) => {
        if (!track?.track) return;
        for (const block of contents.split(/\n\s*\n/)) {
          const lines = block
            .split("\n")
            .map((line) => line.trim())
            .filter(Boolean);
          const timingIndex = lines.findIndex((line) => line.includes("-->"));
          if (timingIndex < 0) continue;
          const [startText, endText] = lines[timingIndex]
            .split("-->")
            .map((value) => value.trim().split(/\s+/)[0]);
          const toSeconds = (value) => {
            const parts = value.replace(",", ".").split(":");
            const seconds = Number(parts.pop());
            const minutes = Number(parts.pop() || 0);
            const hours = Number(parts.pop() || 0);
            return hours * 3600 + minutes * 60 + seconds;
          };
          const text = lines.slice(timingIndex + 1).join("\n");
          const key = `${startText}|${endText}|${text}`;
          if (!text || translatedCueKeys.has(key)) continue;
          try {
            track.track.addCue(new VTTCue(toSeconds(startText), toSeconds(endText), text));
            translatedCueKeys.add(key);
          } catch (_) {}
        }
      };
      let pendingResumeStarted = false;
      const translate = async (
        prepared,
        sourceOptionOverride = null,
        waitingForBilingual = false,
        pendingOption = null,
        silentConflict = false,
      ) => {
        const pendingOriginalText = pendingOption?.textContent;
        let ready = false;
        const statusLine = translationControls.querySelector(".translation-status");
        const showTranslationError = (message) => {
          statusLine.setAttribute("role", "alert");
          statusLine.setAttribute("aria-live", "assertive");
          statusLine.textContent = message;
        };
        if (waitingForBilingual) pendingBilingualNoticeVisible = true;
        statusLine.setAttribute("role", "status");
        statusLine.setAttribute("aria-live", "polite");
        const generationProgress = translationControls.querySelector(".translation-progress");
        const generationProgressLabel = translationControls.querySelector(
          ".translation-progress-label",
        );
        const selectedOption = sourceOptionOverride || subtitleSelect?.selectedOptions[0];
        if (selectedOption?.dataset.bilingual === "true") {
          showTranslationError("This subtitle is already bilingual.");
          return;
        }
        const sourceId = Number(selectedOption?.dataset.streamId || 0);
        const browserTrackIndex = selectedOption?.dataset.browserTrack;
        const sourceKey =
          browserTrackIndex !== undefined
            ? `embedded:${browserTrackIndex}`
            : `stream:${sourceId}`;
        const selectedSourceName = selectedOption?.textContent.trim() || "selected subtitle";
        let browserCues = [];
        let sourceLanguage = selectedOption?.dataset.language || "und";
        if (browserTrackIndex !== undefined) {
          const embeddedTrack = video.textTracks[Number(browserTrackIndex)];
          if (!embeddedTrack?.cues || embeddedTrack.cues.length === 0) {
            showTranslationError(
              "This browser has not loaded subtitle cues yet. Start playback or choose a listed server subtitle track, then try again.",
            );
            return;
          }
          sourceLanguage = embeddedTrack.language || sourceLanguage;
          browserCues = [...embeddedTrack.cues].map((cue) => ({
            start_ms: cue.startTime * 1000,
            end_ms: cue.endTime * 1000,
            text: cue.text,
          }));
        } else if (!sourceId) {
          showTranslationError("Select a text subtitle track first.");
          return;
        }
        if (
          activeStreamingSourceKey &&
          (prepared || activeStreamingSourceKey !== sourceKey)
        ) {
          await fetch("/web/translation-stop", {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify({ id: itemId }),
          }).catch(() => {});
          activeStreamingSourceKey = null;
          activeStreamingSourceName = null;
        }
        if (!prepared) {
          activeStreamingSourceKey = sourceKey;
          activeStreamingSourceName = selectedSourceName;
        } else if (subtitleSelect) {
          subtitleSelect.disabled = true;
        }
        updateTranslationSourceLabel();
        statusLine.textContent = waitingForBilingual
          ? `Generating bilingual subtitles… showing ${selectedSourceName} until ready. Reload the bilingual subtitles if generation was interrupted.`
          : prepared
            ? `Generating from ${selectedSourceName}…`
            : `Translating from ${selectedSourceName}…`;
        translationControls.querySelectorAll("button").forEach((button) => (button.disabled = true));
        try {
          latestTranslationRequest = {
            id: itemId,
            stream_id: sourceId,
            first_language: translationControls.querySelector(".translation-first").value,
            second_language: translationControls.querySelector(".translation-second").value,
            source_language: sourceLanguage,
            source_cues: browserCues,
            source_key: sourceKey,
            prepared,
          };
          if (prepared) {
            if (generationProgressTimer) clearInterval(generationProgressTimer);
            generationProgressTimer = null;
            generationProgress.hidden = false;
            generationProgress.value = 0;
            generationProgressLabel.textContent = "Starting bilingual subtitle generation…";
            const progressRequest = {
              id: itemId,
              stream_id: sourceId,
              first_language: latestTranslationRequest.first_language,
              second_language: latestTranslationRequest.second_language,
              source_key: sourceKey,
              total_cues: browserCues.length || null,
            };
            const refreshProgress = async () => {
              if (generationProgressPending) return;
              generationProgressPending = true;
              try {
                const progressResponse = await fetch("/web/translation-progress", {
                  method: "POST",
                  headers: { "content-type": "application/json" },
                  body: JSON.stringify(progressRequest),
                  cache: "no-store",
                });
                if (!progressResponse.ok) return;
                const progress = await progressResponse.json();
                generationProgress.value = progress.percent;
                generationProgressLabel.textContent = `${progress.completed} / ${progress.total} cues (${progress.percent}%)`;
              } catch (_) {
              } finally {
                generationProgressPending = false;
              }
            };
            refreshProgress();
            generationProgressTimer = setInterval(refreshProgress, 750);
          }
          const response = await fetch("/web/translated-subtitle", {
            method: "POST",
            headers: { "content-type": "application/json" },
            body: JSON.stringify(latestTranslationRequest),
          });
          if (!response.ok) {
            const message = await response.text();
            const error = new Error(message || `Request failed with HTTP ${response.status}`);
            error.status = response.status;
            throw error;
          }
          const initialContents = await response.text();
          if (translatedOption) translatedOption.remove();
          if (translatedTrack) translatedTrack.remove();
          if (translatedTrackUrl) URL.revokeObjectURL(translatedTrackUrl);
          translatedCueKeys = new Set();
          translatedTrackUrl = URL.createObjectURL(
            new Blob([prepared ? initialContents : "WEBVTT\n\n"], { type: "text/vtt" }),
          );
          const track = document.createElement("track");
          track.kind = "subtitles";
          track.label = `${translationControls.querySelector(".translation-first").selectedOptions[0].text} + ${translationControls.querySelector(".translation-second").selectedOptions[0].text}`;
          track.src = translatedTrackUrl;
          track.default = true;
          video.append(track);
          translatedTrack = track;
          if (subtitleSelect) {
            translatedOption = document.createElement("option");
            translatedOption.value = String(video.textTracks.length - 1);
            translatedOption.dataset.streamId = String(
              Number(subtitleSelect?.dataset.bilingualStreamId || 0),
            );
            translatedOption.dataset.bilingual = "true";
            translatedOption.textContent = `${track.label} (Translated)`;
            // Bilingual entries lead the subtitle list — the shared order the
            // server applies to both the web track list and the Plex stream
            // list — so the live translation joins them at the front instead
            // of being appended last. The <track> element stays appended: its
            // position defines the textTracks index the option value points
            // at.
            const firstSingleLanguage = Array.from(subtitleSelect.options).find(
              (option) =>
                option.value !== "-1" &&
                option.dataset.bilingual !== "true" &&
                option.dataset.pendingBilingual !== "true" &&
                option.dataset.generatingBilingual !== "true",
            );
            subtitleSelect.insertBefore(translatedOption, firstSingleLanguage ?? null);
            subtitleSelect.value = translatedOption.value;
            subtitleSelect.dataset.selectedStreamId = translatedOption.dataset.streamId;
            lastSubtitleValue = translatedOption.value;
            if (waitingForBilingual) {
              fetch("/web/subtitle-selection", {
                method: "POST",
                headers: { "content-type": "application/json" },
                body: JSON.stringify({
                  id: itemId,
                  stream_id: Number(translatedOption.dataset.streamId),
                }),
              }).catch(() => {});
            }
          }
          track.addEventListener(
            "load",
            () => {
              const wasPlaying = !video.paused && !video.ended;
              const resumeAt = video.currentTime;
              track.track.mode = "showing";
              if (!prepared) {
                addTranslatedCues(initialContents, track);
                if (translationPollTimer) clearInterval(translationPollTimer);
                translationPollTimer = setInterval(async () => {
                  if (video.paused || video.ended || !latestTranslationRequest) return;
                  try {
                    const update = await fetch("/web/translated-subtitle", {
                      method: "POST",
                      headers: { "content-type": "application/json" },
                      body: JSON.stringify(latestTranslationRequest),
                    });
                    if (update.ok) addTranslatedCues(await update.text(), track);
                  } catch (_) {}
                }, 2500);
              }
              if (prepared) {
                video.pause();
                video.currentTime = resumeAt;
                if (wasPlaying) video.play().catch(() => {});
              }
            },
            { once: true },
          );
          ready = true;
          statusLine.textContent = waitingForBilingual
            ? "Bilingual subtitle ready and selected."
            : prepared
              ? "Bilingual subtitle generated and saved as SRT."
              : "Bilingual subtitles ready.";
          if (prepared) {
            generationProgress.value = 100;
            generationProgressLabel.textContent = "Complete · saved as .srt";
          }
        } catch (error) {
          if (error.status === 429)
            showTranslationError("Google Translate rate limit reached. Wait a while and try again.");
          else if (!(silentConflict && error.status === 409)) {
            showTranslationError(`Translation unavailable: ${error.message || "request failed"}`);
          }
          if (prepared)
            generationProgressLabel.textContent =
              "Generation stopped; completed cues remain staged for resume. Reload the bilingual subtitles to try again.";
        } finally {
          if (generationProgressTimer) clearInterval(generationProgressTimer);
          generationProgressTimer = null;
          generationProgressPending = false;
          if (pendingOption && pendingOriginalText) {
            pendingOption.textContent = pendingOriginalText;
          }
          if (!ready) pendingResumeStarted = false;
          if (ready) pendingBilingualNoticeVisible = false;
          if (prepared && subtitleSelect) subtitleSelect.disabled = false;
          translationControls.querySelectorAll("button").forEach((button) => (button.disabled = false));
        }
      };
      const resumePartialTranslation = async () => {
        if (!subtitleSelect || pendingResumeStarted) return;
        const pendingOption = [...subtitleSelect.options].find(
          (option) => option.dataset.pendingBilingual === "true",
        );
        const sourceOption = subtitleSelect.selectedOptions[0];
        if (!pendingOption || !sourceOption || sourceOption === pendingOption) return;
        if (
          sourceOption.dataset.bilingual === "true" ||
          Number(sourceOption.dataset.streamId || 0) === 0
        ) {
          return;
        }
        const sourceId = Number(sourceOption.dataset.streamId || 0);
        const sourceKey =
          sourceOption.dataset.browserTrack !== undefined
            ? `embedded:${sourceOption.dataset.browserTrack}`
            : `stream:${sourceId}`;
        const firstLanguage = translationControls.querySelector(".translation-first").value;
        const secondLanguage = translationControls.querySelector(".translation-second").value;
        const progressResponse = await fetch("/web/translation-progress", {
          method: "POST",
          headers: { "content-type": "application/json" },
          cache: "no-store",
          body: JSON.stringify({
            id: itemId,
            stream_id: sourceId,
            first_language: firstLanguage,
            second_language: secondLanguage,
            source_key: sourceKey,
          }),
        }).catch(() => null);
        if (!progressResponse?.ok) return;
        const progress = await progressResponse.json().catch(() => null);
        if (
          !progress ||
          progress.complete ||
          progress.completed === 0 ||
          progress.completed >= progress.total
        ) {
          return;
        }
        pendingResumeStarted = true;
        await translate(true, sourceOption, true, pendingOption, true);
      };
      const showGeneratingProgress = async () => {
        if (!subtitleSelect) return;
        const option = [...subtitleSelect.options].find(
          (candidate) => candidate.dataset.generatingBilingual === "true",
        );
        if (!option) return;
        const generationProgress = translationControls.querySelector(".translation-progress");
        const generationProgressLabel = translationControls.querySelector(
          ".translation-progress-label",
        );
        if (!generationProgress || !generationProgressLabel) return;
        const streamId = Number(option.dataset.streamId || 0);
        const firstLanguage = translationControls.querySelector(".translation-first").value;
        const secondLanguage = translationControls.querySelector(".translation-second").value;
        if (generationProgressTimer) clearInterval(generationProgressTimer);
        generationProgress.hidden = false;
        const refresh = async () => {
          if (generationProgressPending) return;
          generationProgressPending = true;
          try {
            const response = await fetch("/web/translation-progress", {
              method: "POST",
              headers: { "content-type": "application/json" },
              cache: "no-store",
              body: JSON.stringify({
                id: itemId,
                stream_id: streamId,
                first_language: firstLanguage,
                second_language: secondLanguage,
              }),
            });
            if (!response.ok) return;
            const progress = await response.json();
            generationProgress.value = progress.percent;
            generationProgressLabel.textContent = `${progress.completed} / ${progress.total} cues (${progress.percent}%)`;
            if (progress.complete && generationProgressTimer) {
              clearInterval(generationProgressTimer);
              generationProgressTimer = null;
            }
          } catch (_) {
          } finally {
            generationProgressPending = false;
          }
        };
        await refresh();
        if (!generationProgressTimer) generationProgressTimer = setInterval(refresh, 750);
      };
      video.addEventListener("play", showGeneratingProgress);
      video.addEventListener("play", resumePartialTranslation);
      subtitleSelect?.addEventListener("change", () => {
        if (subtitleSelect.selectedOptions[0]?.dataset.generatingBilingual === "true") {
          showGeneratingProgress();
        }
      });
      showGeneratingProgress();
      startPendingBilingual = (select, pendingOption) => {
        const statusEl = translationControls.querySelector(".translation-status");
        const sourceOption = (() => {
          const previousIndex = Number(lastSubtitleValue);
          const previous = previousIndex >= 0 ? select.options[previousIndex] : null;
          if (previous && previous !== pendingOption && previous.dataset.pendingBilingual !== "true") {
            return previous;
          }
          return [...select.options].find(
            (option) =>
              option !== pendingOption &&
              option.dataset.pendingBilingual !== "true" &&
              option.dataset.bilingual !== "true" &&
              Number(option.dataset.streamId || 0) !== 0,
          );
        })();
        if (!sourceOption) {
          statusEl.setAttribute("role", "alert");
          statusEl.textContent =
            "Select a single-language subtitle first, then choose the bilingual option.";
          select.value = lastSubtitleValue;
          return;
        }
        if (!pendingOption.dataset.originalLabel)
          pendingOption.dataset.originalLabel = pendingOption.textContent;
        pendingOption.textContent =
          pendingOption.dataset.originalLabel.replace(/\s*\(generate\)\s*$/, "") +
          " (generating…)";
        select.value = String(pendingOption.value);
        applySubtitle(Number(pendingOption.value));
        const bilingualTrack = video.querySelector(`track[src*="bilingual="]`);
        if (bilingualTrack) {
          const src = new URL(bilingualTrack.getAttribute("src"), window.location.href);
          src.searchParams.set("_ts", Date.now().toString());
          bilingualTrack.src = src.pathname + src.search;
          bilingualTrack.track.mode = "showing";
        }
        select.dataset.selectedStreamId = pendingOption.dataset.streamId || "0";
        lastSubtitleValue = String(pendingOption.value);
        fetch("/web/subtitle-selection", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({
            id: itemId,
            stream_id: Number(pendingOption.dataset.streamId || 0),
          }),
        }).catch(() => {});
        statusEl.setAttribute("role", "status");
        statusEl.setAttribute("aria-live", "polite");
        statusEl.textContent = "Generating bilingual subtitles… Reload subtitles for updates.";
        const sourceId = Number(sourceOption.dataset.streamId || 0);
        const browserTrackIndex = sourceOption.dataset.browserTrack;
        const sourceKey =
          browserTrackIndex !== undefined
            ? `embedded:${browserTrackIndex}`
            : `stream:${sourceId}`;
        let browserCues = [];
        let sourceLanguage = sourceOption?.dataset.language || "und";
        if (browserTrackIndex !== undefined) {
          const embeddedTrack = video.textTracks[Number(browserTrackIndex)];
          sourceLanguage = embeddedTrack?.language || sourceLanguage;
          browserCues = embeddedTrack?.cues
            ? [...embeddedTrack.cues].map((cue) => ({
                start_ms: cue.startTime * 1000,
                end_ms: cue.endTime * 1000,
                text: cue.text,
              }))
            : [];
        }
        const showTranslationError = (message) => {
          statusEl.setAttribute("role", "alert");
          statusEl.setAttribute("aria-live", "assertive");
          statusEl.textContent = message;
        };
        fetch("/web/translated-subtitle", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({
            id: itemId,
            stream_id: sourceId,
            first_language: translationControls.querySelector(".translation-first").value,
            second_language: translationControls.querySelector(".translation-second").value,
            source_language: sourceLanguage,
            source_cues: browserCues,
            source_key: sourceKey,
            prepared: true,
          }),
        })
          .then(async (response) => {
            if (response.ok) {
              statusEl.textContent = "Generating bilingual subtitles…";
              return;
            }
            const message = await response.text();
            if (response.status === 429)
              showTranslationError("Google Translate rate limit reached. Wait a while and try again.");
            else showTranslationError(message || "Translation unavailable.");
          })
          .catch(() => showTranslationError("Translation unavailable."));
      };
      translationControls
        .querySelector(".translate-prepare")
        .addEventListener("click", () => translate(true));
    }

    // ---- playback controls and progress ----------------------------------
    if (itemId) {
      const article = video.closest("article");
      const seekBar = article?.querySelector("#seek-bar");
      const playPauseButton = article?.querySelector("[data-player-control='play-pause']");
      const playButtonIcon = article?.querySelector("#play-btn-icon");
      const centralPlayButton = article?.querySelector("#image-library-video-play");
      const muteButton = article?.querySelector("[data-player-control='mute']");
      const volumeSlider = article?.querySelector("#volume-slider");
      const timeReadout = article?.querySelector("#time-readout");
      const formatTime = (seconds) => {
        const total = Math.max(0, Math.floor(Number.isFinite(seconds) ? seconds : 0));
        const hours = Math.floor(total / 3600);
        const minutes = Math.floor((total % 3600) / 60);
        const secs = total % 60;
        const pad = (value) => String(value).padStart(2, "0");
        return hours > 0
          ? `${pad(hours)}:${pad(minutes)}:${pad(secs)}`
          : `${pad(minutes)}:${pad(secs)}`;
      };
      const syncPlaybackControls = () => {
        const duration = Number.isFinite(video.duration) ? video.duration : 0;
        const current = Number.isFinite(video.currentTime) ? video.currentTime : 0;
        const percent = duration > 0 ? Math.min(100, Math.max(0, (current / duration) * 100)) : 0;
        if (seekBar) {
          seekBar.max = "1000";
          seekBar.value = String(Math.round(percent * 10));
          seekBar.style.setProperty("--seek-pct", `${percent.toFixed(2)}%`);
        }
        if (timeReadout)
          timeReadout.textContent = `${formatTime(current)} / ${formatTime(duration)}`;
        const playing = !video.paused && !video.ended;
        playPauseButton?.setAttribute("aria-pressed", String(playing));
        playPauseButton?.setAttribute("aria-label", playing ? "Pause" : "Play");
        playPauseButton?.setAttribute("title", playing ? "Pause" : "Play");
        if (playButtonIcon) playButtonIcon.innerHTML = playing ? PAUSE_SVG : PLAY_SVG;
        if (centralPlayButton) centralPlayButton.hidden = playing;
        if (muteButton) {
          muteButton.setAttribute("aria-pressed", String(video.muted));
          muteButton.textContent = video.muted ? "🔇" : "🔊";
        }
        if (volumeSlider) volumeSlider.value = String(Math.round((video.muted ? 0 : video.volume) * 100));
      };
      [
        "loadedmetadata",
        "timeupdate",
        "play",
        "pause",
        "ended",
        "volumechange",
      ].forEach((type) => video.addEventListener(type, syncPlaybackControls));
      syncPlaybackControls();
      seekBar?.addEventListener("input", (event) => {
        if (!Number.isFinite(video.duration) || video.duration <= 0) return;
        video.currentTime = (Number(event.currentTarget.value) / 1000) * video.duration;
      });
      playPauseButton?.addEventListener("click", () => {
        if (video.paused || video.ended) video.play().catch(() => {});
        else video.pause();
      });
      centralPlayButton?.addEventListener("click", () => playPauseButton?.click());
      article
        ?.querySelector("[data-player-control='back-10']")
        ?.addEventListener("click", () => {
          video.currentTime = Math.max(0, video.currentTime - 10);
        });
      article
        ?.querySelector("[data-player-control='forward-10']")
        ?.addEventListener("click", () => {
          if (Number.isFinite(video.duration))
            video.currentTime = Math.min(video.duration, video.currentTime + 10);
        });
      muteButton?.addEventListener("click", () => {
        video.muted = !video.muted;
      });
      volumeSlider?.addEventListener("input", (event) => {
        video.volume = Number(event.currentTarget.value) / 100;
        video.muted = false;
      });
      const translationProgress = article?.querySelector(".translation-progress");
      const translationStrip = article?.querySelector(".translation-strip");
      if (translationProgress && translationStrip) {
        const syncTranslationStrip = () => {
          const active = !translationProgress.hidden;
          translationStrip.classList.toggle("is-active", active);
          const fill = translationStrip.querySelector("[data-translation-fill]");
          if (fill) fill.style.width = `${Number(translationProgress.value || 0)}%`;
          const label = translationStrip.querySelector(".translation-progress-label");
          if (label) label.textContent = `${Number(translationProgress.value || 0)}%`;
        };
        new MutationObserver(syncTranslationStrip).observe(translationProgress, {
          attributes: true,
          attributeFilter: ["hidden", "value"],
        });
        syncTranslationStrip();
      }
      const progressQuery = new URLSearchParams({ id: itemId });
      fetch(`/web/progress?${progressQuery.toString()}`, { cache: "no-store" })
        .then((response) => (response.ok ? response.json() : null))
        .then((progress) => {
          if (!progress || progress.watched || !Number.isFinite(progress.positionMs) || progress.positionMs <= 2)
            return;
          const position = progress.positionMs / 1000;
          const resume = () => {
            if (position < video.duration - 5) video.currentTime = position;
          };
          if (video.readyState >= 1) resume();
          else video.addEventListener("loadedmetadata", resume, { once: true });
        })
        .catch(() => {});
      let saveTimer = null;
      let lastProgressSave = 0;
      const sendProgress = (watched) => {
        lastProgressSave = Date.now();
        fetch("/web/progress", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({
            id: itemId,
            position_ms: Math.round(video.currentTime * 1000),
            duration_ms: Number.isFinite(video.duration) ? Math.round(video.duration * 1000) : null,
            watched,
          }),
        }).catch(() => {});
      };
      const save = (watched) => {
        if (tearingDown) return;
        if (watched || video.paused) {
          clearTimeout(saveTimer);
          saveTimer = null;
          sendProgress(watched);
          return;
        }
        if (saveTimer !== null) return;
        const delay = Math.max(0, 5000 - (Date.now() - lastProgressSave));
        saveTimer = setTimeout(() => {
          saveTimer = null;
          if (!video.paused) sendProgress(false);
        }, delay);
      };
      video.addEventListener("timeupdate", () => {
        syncSkipMarkers();
        if (!video.paused) save(false);
      });
      video.addEventListener("pause", () => save(false));
      const translationStopRequest = JSON.stringify({ id: itemId });
      const cancelStreamingTranslation = () =>
        fetch("/web/translation-stop", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: translationStopRequest,
        }).catch(() => {});
      const stopActiveTranslation = () => {
        // Only the translation closure owns these timers; reset the shared
        // markers so a later source reads the right live label.
        activeStreamingSourceKey = null;
        activeStreamingSourceName = null;
        updateTranslationSourceLabel();
      };
      video.addEventListener("ended", () => {
        save(true);
        stopActiveTranslation();
        cancelStreamingTranslation();
      });
      const onPageHide = () => {
        activeStreamingSourceKey = null;
        activeStreamingSourceName = null;
        if (video.currentTime > 0 && navigator.sendBeacon) {
          navigator.sendBeacon(
            "/web/translation-stop",
            new Blob([translationStopRequest], { type: "application/json" }),
          );
        }
      };
      window.addEventListener("pagehide", onPageHide);
      cleanupTasks.push(() => {
        window.removeEventListener("pagehide", onPageHide);
        if (saveTimer) clearTimeout(saveTimer);
        saveTimer = null;
      });
    }
  }

  // ---- keyboard shortcuts + progress flush on navigation -----------------
  window.__mplexSelectedVideo = video || null;
  const onPointerOver = (event) => {
    if (event.target instanceof HTMLVideoElement) window.__mplexSelectedVideo = event.target;
  };
  const onFocusIn = (event) => {
    if (event.target instanceof HTMLVideoElement) window.__mplexSelectedVideo = event.target;
  };
  const onHotkeys = (event) => {
    if (event.key === "Escape" && document.querySelector("dialog[open]")) return;
    if (event.key === "Escape" && window.document.fullscreenElement) {
      event.preventDefault();
      window.document.exitFullscreen().catch(() => {});
      return;
    }
    if (event.key === "Escape" && root.querySelector(".image-library-video-view")) {
      event.preventDefault();
      if (document.body.classList.contains("photo-search-open")) {
        document.body.classList.remove("photo-search-open");
        root.querySelector("#photo-view-search")?.focus();
        return;
      }
      if (
        event.target instanceof Element &&
        event.target.closest("input, textarea, select, [contenteditable='true']")
      ) {
        return;
      }
      root.querySelector("#photo-view-back")?.click();
      return;
    }
    if (document.querySelector("dialog[open]")) return;
    if (
      event.target instanceof Element &&
      event.target.closest("input, textarea, select, [contenteditable='true']")
    ) {
      return;
    }
    if (event.key === "?" && root.querySelector(".image-library-video-view")) {
      event.preventDefault();
      showShortcutsDialog(IMAGE_LIBRARY_SHORTCUTS);
      return;
    }
    if (event.key.toLowerCase() === "s" && root.querySelector(".image-library-video-view")) {
      event.preventDefault();
      root.querySelector("#photo-view-filmstrip-toggle")?.click();
      return;
    }
    if (event.key.toLowerCase() === "i" && root.querySelector(".image-library-video-view")) {
      event.preventDefault();
      toggleMediaInfoDialog(root.querySelector("#photo-view-info"));
      return;
    }
    const key = event.key.toLowerCase();
    const fullscreen = key === "f";
    const previous = event.key === "ArrowLeft" || (navigation && key === "k");
    const next = event.key === "ArrowRight" || (navigation && key === "j");
    if (!previous && !next && event.code !== "Space" && !fullscreen) {
      return;
    }
    const activeVideo = window.__mplexSelectedVideo || window.document.querySelector("video");
    if (!activeVideo) return;
    event.preventDefault();
    if (navigation && (previous || next)) {
      root.querySelector("#player-stage")?.classList.add("controls-hidden");
      const imageVideoView = root.querySelector(".image-library-video-view");
      if (imageVideoView) setPhotoControlsVisible(imageVideoView, false);
      const href = previous ? navigation.prev : navigation.next;
      if (href && typeof window.__mplexNavigate === "function") {
        window.__mplexNavigate(href);
      }
      return;
    }
    if (fullscreen) {
      if (root.querySelector(".image-library-video-view")) {
        togglePhotoFullscreen();
      } else if (window.document.fullscreenElement) {
        window.document.exitFullscreen().catch(() => {});
      } else {
        activeVideo.requestFullscreen().catch(() => {});
      }
      return;
    }
    if (event.code === "Space") {
      if (activeVideo.paused) activeVideo.play().catch(() => {});
      else activeVideo.pause();
      return;
    }
    if (!Number.isFinite(activeVideo.duration)) return;
    const offset = previous ? -5 : 5;
    activeVideo.currentTime = Math.max(
      0,
      Math.min(activeVideo.duration, activeVideo.currentTime + offset),
    );
  };
  document.addEventListener("pointerover", onPointerOver);
  document.addEventListener("focusin", onFocusIn);
  document.addEventListener("keydown", onHotkeys);

  // One cleanup slot for everything the view bound (sockets, timers, media
  // listeners, document-level hotkeys, and the progress flush) — the next
  // navigation runs it before swapping the DOM (@rules.harbinger.spa).
  window.__harbingerViewCleanup = () => {
    tearingDown = true;
    cleanupTasks.splice(0).forEach((task) => {
      try {
        task();
      } catch (_) {}
    });
    document.removeEventListener("pointerover", onPointerOver);
    document.removeEventListener("focusin", onFocusIn);
    document.removeEventListener("keydown", onHotkeys);
    if (video) {
      if (
        video.currentTime > 0 &&
        !video.ended &&
        itemId &&
        navigator.sendBeacon
      ) {
        navigator.sendBeacon(
          "/web/progress",
          new Blob(
            [
              JSON.stringify({
                id: itemId,
                position_ms: Math.round(video.currentTime * 1000),
                duration_ms: Number.isFinite(video.duration)
                  ? Math.round(video.duration * 1000)
                  : null,
                watched: false,
              }),
            ],
            { type: "application/json" },
          ),
        );
      }
      if (!video.paused) video.pause();
    }
    if (window.__mplexSelectedVideo === video) window.__mplexSelectedVideo = null;
  };
  void player;
}

// Item view: the router resolves a bare `/?id=` URL through /api/web/item,
// which redirects here for video items; the redirect target picks this
// renderer. No probe, and no 404 when the item is another kind.
window.__harbingerRegisterItemView(
  "/api/web/watch",
  async (json, url, root) => {
    renderWatch(json, url, root);
  },
);
