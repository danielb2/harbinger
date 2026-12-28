// Unified TV show view — rendered client-side from GET /api/web/show.
//
// One page for the whole series instead of a show page and a separate season
// page per season: the show hero, a season tab bar that switches instantly
// (zero page navigation, zero fetches), and the episode list/carousel stage
// all live together, per the harbinger_tv_show_season_unified_view design.
// A season deep link (`?view=season&season=N`) simply opens the same page
// with that season's tab selected.
//
// Episode rows and cards address episodes by their id (`/?id=<id>`), artwork
// through the id-based episode-artwork route, and watch-state changes go
// through /web/watch-action without ever reloading the document
// (@rules.harbinger.spa, @rules.harbinger.media_artwork_ids).

import { bindCardActions, esc, hydrateBlurUpImages, mountBanner } from "./cards.js";

// The chronologically next episode to watch across the whole series: the
// first unwatched episode of the numbered seasons (ascending), falling back
// to the first episode of the first season when everything is watched.
//
// An episode with progress keeps its "Continue" label, but leftover
// progress on a later episode must not pull the pill away from the first
// unwatched episode: with a resume-first selection the pill jumped to the
// later episode the moment the first unwatched one was marked watched, and
// unwatching it could never pull the pill back (unwatch clears the
// playhead, so the episode drops out of the resume set for good).
function getNextToWatchEpisode(seasons) {
  const numbered = seasons
    .filter((season) => season.number > 0)
    .sort((left, right) => left.number - right.number);
  for (const season of numbered) {
    const unwatched = season.episodes.find((episode) => !episode.watched);
    if (unwatched) return { season, episode: unwatched };
  }
  const fallback = numbered[0] || seasons[0];
  if (!fallback) return null;
  return { season: fallback, episode: fallback.episodes[0] };
}

// "2022-02-18" → "Feb 18, 2022"; an unparseable value passes through raw.
const formatAirDate = (value) => {
  if (!value) return "";
  const parsed = new Date(`${String(value).slice(0, 10)}T00:00:00`);
  if (Number.isNaN(parsed.getTime())) return String(value);
  return parsed.toLocaleDateString("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
  });
};

const formatRuntime = (minutes) =>
  minutes ? `${Math.round(Number(minutes))}m` : "";

const plural = (count, word) => `${count} ${word}${count === 1 ? "" : "s"}`;

const episodeHref = (episode) => `/?id=${encodeURIComponent(episode.id)}`;

const chevronLeftSvg =
  '<svg class="show-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M15 19l-7-7 7-7"/></svg>';
const chevronRightSvg =
  '<svg class="show-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 5l7 7-7 7"/></svg>';
const checkSvg =
  '<svg class="show-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="20 6 9 17 4 12"/></svg>';
const searchSvg =
  '<svg class="show-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></svg>';
const infoSvg =
  '<svg class="show-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="10"/><path d="M12 16v-4"/><path d="M12 8h.01"/></svg>';
const listLayoutSvg =
  '<svg class="show-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="8" y1="6" x2="21" y2="6"/><line x1="8" y1="12" x2="21" y2="12"/><line x1="8" y1="18" x2="21" y2="18"/><line x1="3" y1="6" x2="3.01" y2="6"/><line x1="3" y1="12" x2="3.01" y2="12"/><line x1="3" y1="18" x2="3.01" y2="18"/></svg>';
const carouselLayoutSvg =
  '<svg class="show-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2" y="6" width="6" height="12" rx="1"/><rect x="9" y="6" width="6" height="12" rx="1"/><rect x="16" y="6" width="6" height="12" rx="1"/></svg>';

// The Series files dialog is created once per document (like the shared Fix
// Match dialog) and re-filled every time it opens.
function ensureSeriesFilesDialog() {
  let dialog = document.getElementById("show-series-files-dialog");
  if (dialog) return dialog;
  dialog = document.createElement("dialog");
  dialog.id = "show-series-files-dialog";
  dialog.className = "show-series-dialog";
  dialog.setAttribute("aria-labelledby", "show-series-files-heading");
  dialog.innerHTML = `
    <div class="show-series-header">
      <h2 id="show-series-files-heading">Series &amp; Episode Media Paths</h2>
      <button type="button" id="show-series-files-close" class="show-series-close" aria-label="Close series files dialog" title="Close">×</button>
    </div>
    <div class="show-series-body">
      <div class="show-series-panel">
        <span class="show-series-label">Root Series Folder</span>
        <code id="show-series-files-path"></code>
      </div>
      <div class="show-series-cells">
        <div class="show-series-cell">
          <span class="show-series-label">Harbinger Show ID</span>
          <strong id="show-series-files-id" class="show-series-id"></strong>
        </div>
        <div class="show-series-cell">
          <span class="show-series-label">Intro / Credits Markers</span>
          <strong id="show-series-files-markers" class="show-series-markers"></strong>
        </div>
      </div>
    </div>
    <div class="show-series-footer">
      <button type="button" id="show-series-files-done">Done</button>
    </div>`;
  document.body.append(dialog);
  const close = () => dialog.close();
  dialog
    .querySelector("#show-series-files-close")
    .addEventListener("click", close);
  dialog.querySelector("#show-series-files-done").addEventListener("click", close);
  // @rules.harbinger.modal_escape — Escape closes every modal.
  dialog.addEventListener("keydown", (event) => {
    if (event.key === "Escape") close();
  });
  dialog.addEventListener("click", (event) => {
    if (event.target === dialog) close();
  });
  return dialog;
}

window.__harbingerRegisterView(
  (url) => {
    if (url.pathname !== "/") return null;
    if (!url.searchParams.has("id")) return null;
    const view = url.searchParams.get("view");
    if (view !== "show" && view !== "season") return null;
    return "/api/web/show?" + url.searchParams.toString();
  },
  async (json, url, root) => {
    root.replaceChildren();
    // Wires the shared Fix Match dialog used by the hero's "Fix match"
    // action (one implementation across every surface — @rules.dry).
    bindCardActions();
    // This view owns no document-level state; clear the previous view's
    // cleanup so a later navigation does not re-run a stale teardown.
    window.__harbingerViewCleanup = () => {};

    const show = json.show || {};
    const seasons = Array.isArray(json.seasons) ? json.seasons : [];
    const library = json.library || {};
    const related = Array.isArray(json.related) ? json.related : [];

    const state = {
      // The mock's client state: the active season tab, the unwatched
      // filter, and the episode layout — all switched in-page.
      activeSeason: null,
      unwatchedOnly: false,
      layout: "list",
    };
    // Only an explicit `season` parameter requests a season: Number(null)
    // would be 0 and silently select the Specials season.
    const rawSeason = url.searchParams.get("season");
    const requestedSeason = rawSeason === null ? null : Number(rawSeason);
    const nextToWatch = getNextToWatchEpisode(seasons);
    state.activeSeason =
      seasons.find(
        (season) => requestedSeason !== null && season.number === requestedSeason,
      ) ||
      seasons.find((season) => nextToWatch && season === nextToWatch.season) ||
      seasons[0] ||
      null;

    const activeSeason = () => state.activeSeason;
    const setStatus = (message) => {
      const status = root.querySelector("#show-action-status");
      if (status) status.textContent = message || "";
    };

    // ---------------------------------------------------------------------
    // Static shell: breadcrumb, hero, explorer.
    // ---------------------------------------------------------------------
    const libraryHref = `/?library=${encodeURIComponent(library.id ?? 0)}`;
    const yearsLabel = show.year
      ? show.yearEnd
        ? `${show.year}–${show.yearEnd}`
        : String(show.year)
      : "";
    const totalEpisodes = seasons.reduce(
      (sum, season) => sum + season.episodes.length,
      0,
    );
    const chips = [];
    if (show.tmdbId != null) {
      chips.push(
        `<a class="show-chip show-chip-matched" id="show-chip-matched" href="https://www.themoviedb.org/tv/${encodeURIComponent(show.tmdbId)}" target="_blank" rel="noopener" title="Open this show on TMDB"><span class="show-chip-dot"></span>Matched · TMDB</a>`,
      );
    }
    if (yearsLabel) {
      chips.push(
        `<span class="show-chip show-chip-mono tabular-nums" id="show-chip-years">${esc(yearsLabel)}</span>`,
      );
    }
    chips.push(
      `<span class="show-chip show-chip-mono tabular-nums" id="show-chip-counts">${esc(
        plural(seasons.length, "Season"),
      )} · ${esc(plural(totalEpisodes, "Episode"))}</span>`,
    );
    const genreParts = [];
    if (show.network) genreParts.push(esc(show.network));
    for (const genre of show.genres || []) genreParts.push(esc(genre));
    if (show.id) {
      genreParts.push(`<span class="show-genre-id">ID: ${esc(show.id)}</span>`);
    }

    const layout = document.createElement("div");
    layout.className = "show-view";
    layout.id = "show-view";
    layout.innerHTML = `
      <nav class="show-breadcrumb-row" id="show-breadcrumb" aria-label="Breadcrumb">
        <div class="show-breadcrumb-trail">
          <a class="show-crumb-link" id="show-breadcrumb-library" data-spa-link href="${esc(libraryHref)}">${chevronLeftSvg}<span>${esc(library.name || "TV Shows")}</span></a>
          <span class="show-crumb-separator" id="show-breadcrumb-separator" aria-hidden="true">/</span>
          <span class="show-crumb-current" id="show-breadcrumb-title">${esc(show.title || "")}</span>
        </div>
        <span class="show-progress-badge tabular-nums" id="show-progress-badge" role="status"></span>
      </nav>

      <section class="show-hero" id="show-hero" aria-labelledby="show-hero-title">
        <div class="show-hero-grid">
          <div class="show-hero-poster-wrap" id="show-hero-poster-wrap">
            ${
              show.cover
                ? `<img id="show-hero-poster" data-blur-up data-aspect-ratio="2 / 3" src="${esc(show.cover)}" alt="Poster for ${esc(show.title || "show")}" loading="lazy">`
                : '<div class="show-hero-poster-placeholder" id="show-hero-poster-placeholder" role="img" aria-label="No cover available">No cover available</div>'
            }
          </div>
          <div class="show-hero-main">
            <div class="show-hero-chips" id="show-hero-chips">${chips.join("")}</div>
            <h1 class="show-hero-title" id="show-hero-title">${esc(show.title || "")}</h1>
            ${
              genreParts.length
                ? `<div class="show-hero-genres" id="show-hero-genres">${genreParts.join('<span class="show-genre-separator" aria-hidden="true">•</span>')}</div>`
                : ""
            }
            ${
              show.summary
                ? `<p class="show-hero-synopsis" id="show-hero-synopsis" data-expandable>${esc(show.summary)}</p>`
                : ""
            }
            <div class="show-hero-actions" id="show-hero-actions">
              <button type="button" class="show-action-btn" id="show-mark-season-watched">${checkSvg}<span>Mark season watched</span></button>
              ${
                show.id
                  ? `<button type="button" class="show-action-btn" id="show-fix-match" data-fix-match data-item-id="${esc(show.id)}" data-library="${esc(String(library.id ?? ""))}" data-folder="${esc(String(json.folder ?? 0))}" data-path="${esc(show.path || "")}">${searchSvg}<span>Fix match</span></button>`
                  : ""
              }
              <button type="button" class="show-action-btn" id="show-series-files">${infoSvg}<span>Series files</span></button>
              ${
                show.infoUrl
                  ? `<button type="button" class="show-action-btn" id="show-info-button" data-media-info data-info-url="${esc(show.infoUrl)}" data-item-id="${esc(show.mediaId || "")}" aria-label="Episode information (I)" aria-controls="media-info-panel" aria-pressed="false" title="Episode information (I)">${infoSvg}<span>Episode info</span></button>`
                  : ""
              }
            </div>
            <p class="show-action-status" id="show-action-status" role="status" aria-live="polite"></p>
          </div>
        </div>
      </section>

      ${
        related.length
          ? `<section class="related-section" id="show-related-section"><h2>Also available as</h2><div class="related-links" id="show-related-links">${related
              .map(
                (link) =>
                  `<a class="related-link" data-spa-link href="${esc(link.href)}" title="${esc(link.title)} in ${esc(link.library)}">${
                    link.cover
                      ? `<img class="related-cover" data-blur-up data-aspect-ratio="2 / 3" src="${esc(link.cover)}" alt="" loading="lazy">`
                      : ""
                  }<span>${esc(link.kind)}: ${esc(link.title)}</span></a>`,
              )
              .join("")}</div></section>`
          : ""
      }

      <section class="show-explorer" id="show-explorer" aria-label="Seasons and episodes">
        <div class="show-explorer-bar">
          <div class="show-season-tabs" id="show-season-tabs" role="tablist" aria-label="Seasons"></div>
          <div class="show-explorer-controls">
            <button type="button" class="show-filter-btn" id="show-filter-unwatched" aria-pressed="false">
              <span class="show-filter-dot" id="show-filter-dot" aria-hidden="true"></span>
              <span id="show-filter-label">All episodes</span>
            </button>
            <div class="show-layout-switch" role="group" aria-label="Episode layout">
              <button type="button" class="show-layout-btn" id="show-layout-list" aria-pressed="true" title="List layout">${listLayoutSvg}<span>List</span></button>
              <button type="button" class="show-layout-btn" id="show-layout-carousel" aria-pressed="false" title="Carousel layout">${carouselLayoutSvg}<span>Carousel</span></button>
            </div>
          </div>
        </div>
        <div class="show-season-header" id="show-season-header"></div>
        <div class="show-episodes-stage" id="show-episodes-stage"></div>
      </section>`;
    root.append(layout);
    mountBanner(root.querySelector("#show-hero"), show.banner);
    hydrateBlurUpImages(root);
    document.title = `${show.title || "Show"} · harbinger`;

    // A missing cover still carries its URL so the server can trigger the
    // artwork fetch chain; when the URL answers 404 the hero falls back to
    // the same placeholder the null-cover render uses.
    root.querySelector("#show-hero-poster")?.addEventListener("error", () => {
      const wrap = root.querySelector("#show-hero-poster-wrap");
      if (!wrap) return;
      wrap.innerHTML =
        '<div class="show-hero-poster-placeholder" role="img" aria-label="No cover available">No cover available</div>';
    });

    // ---------------------------------------------------------------------
    // Render pipeline (the mock's renderAll split into its parts).
    // ---------------------------------------------------------------------
    const renderProgressBadge = () => {
      const badge = root.querySelector("#show-progress-badge");
      if (!badge) return;
      const watched = seasons.reduce(
        (sum, season) =>
          sum + season.episodes.filter((episode) => episode.watched).length,
        0,
      );
      badge.textContent = `${watched} / ${totalEpisodes} episodes watched`;
    };

    const renderSeasonTabs = () => {
      const bar = root.querySelector("#show-season-tabs");
      if (!bar) return;
      const next = getNextToWatchEpisode(seasons);
      bar.innerHTML = seasons
        .map((season) => {
          const isActive = season === activeSeason();
          const watchedCount = season.episodes.filter(
            (episode) => episode.watched,
          ).length;
          const totalCount = season.episodes.length;
          const allWatched = totalCount > 0 && watchedCount === totalCount;
          const hasNextUp =
            next && next.season === season && !allWatched && !isActive;
          const status = allWatched
            ? `<span class="show-season-tab-done ${isActive ? "is-active" : ""}" id="show-season-tab-done-${season.number}" title="Season completed" role="img" aria-label="Season completed">✓</span>`
            : `<span class="show-season-tab-count tabular-nums ${isActive ? "is-active" : ""}" id="show-season-tab-count-${season.number}">${watchedCount}/${totalCount}</span>`;
          const nextDot = hasNextUp
            ? `<span class="show-season-tab-next" id="show-season-tab-next-${season.number}" title="Contains next to watch" role="img" aria-label="Contains next to watch"></span>`
            : "";
          return `<button type="button" role="tab" class="show-season-tab ${isActive ? "is-active" : ""}" id="show-season-tab-${season.number}" data-season-tab="${season.number}" aria-selected="${isActive}"><span>${esc(season.title)}</span>${status}${nextDot}</button>`;
        })
        .join("");
    };

    const renderSeasonHeader = () => {
      const box = root.querySelector("#show-season-header");
      const season = activeSeason();
      if (!box || !season) return;
      const watchedCount = season.episodes.filter(
        (episode) => episode.watched,
      ).length;
      const totalCount = season.episodes.length;
      const percent =
        totalCount > 0
          ? Math.round((watchedCount / totalCount) * 100)
          : 0;
      const description = (season.description || "").trim();
      const carouselControls =
        state.layout === "carousel"
          ? `<div class="show-season-header-nav">
              <button type="button" class="show-season-scroll" id="show-carousel-prev" data-carousel-scroll="-1" aria-label="Scroll episodes left">${chevronLeftSvg}</button>
              <button type="button" class="show-season-scroll" id="show-carousel-next" data-carousel-scroll="1" aria-label="Scroll episodes right">${chevronRightSvg}</button>
            </div>`
          : "";
      box.innerHTML = `
        <div class="show-season-header-row">
          <div class="show-season-header-copy">
            <div class="show-season-header-meta">
              <h2 class="show-season-title" id="show-season-title">${esc(season.title)}</h2>
              ${
                season.year
                  ? `<span class="show-season-year tabular-nums" id="show-season-year">${esc(season.year)}</span>`
                  : ""
              }
              <span class="show-genre-separator" aria-hidden="true">•</span>
              <span class="show-season-progress tabular-nums" id="show-season-progress">${watchedCount} of ${totalCount} watched (${percent}%)</span>
            </div>
            ${
              description
                ? `<p class="show-season-description" id="show-season-description">${esc(description)}</p>`
                : ""
            }
          </div>
          ${carouselControls}
        </div>`;
    };

    const episodeThumb = (episode, className) =>
      episode.artwork
        ? `<img class="${className}" data-blur-up data-aspect-ratio="16 / 9" src="${esc(episode.artwork)}" alt="${esc(episode.title || "Episode")}" loading="lazy">`
        : `<div class="show-episode-thumb-placeholder ${className}" role="img" aria-label="No artwork for ${esc(episode.title || "episode")}"></div>`;

    const progressOverlay = (episode, className) =>
      episode.progress > 0
        ? `<div class="${className} tabular-nums" role="progressbar" aria-label="Playback progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${Math.round(episode.progress * 100)}"><span class="${episode.watched ? "is-watched" : ""}" style="width:${Math.min(100, Math.max(0, episode.progress * 100)).toFixed(2)}%"></span></div>`
        : "";

    const renderEpisodeListRow = (episode, isNextToWatch) => {
      const airDate = formatAirDate(episode.airDate);
      const runtime = formatRuntime(episode.runtime);
      const meta = [airDate, runtime].filter(Boolean).join(" · ");
      const href = episodeHref(episode);
      return `
        <div class="show-episode-row ${isNextToWatch ? "is-next" : ""}" id="show-episode-row-${esc(episode.id)}" data-episode-id="${esc(episode.id)}">
          <div class="show-episode-row-main">
            <a class="show-episode-thumb-wrap" id="show-episode-thumb-${esc(episode.id)}" data-spa-link href="${esc(href)}" aria-label="Open ${esc(episode.title || "episode")}">
              ${episodeThumb(episode, "show-episode-thumb")}
              ${progressOverlay(episode, "show-episode-progress")}
            </a>
            <div class="show-episode-copy">
              <div class="show-episode-title-row">
                <span class="show-episode-code tabular-nums">E${String(episode.number ?? 0).padStart(2, "0")}</span>
                <a class="show-episode-title" id="show-episode-title-${esc(episode.id)}" data-spa-link href="${esc(href)}">${esc(episode.title || "")}</a>
                ${
                  isNextToWatch
                    ? `<span class="show-pill show-pill-next" id="show-episode-pill-next-${esc(episode.id)}">Next to Watch</span>`
                    : ""
                }
                ${
                  episode.watched
                    ? `<span class="show-pill show-pill-watched" id="show-episode-pill-watched-${esc(episode.id)}">Watched</span>`
                    : ""
                }
              </div>
              ${
                episode.overview
                  ? `<p class="show-episode-overview">${esc(episode.overview)}</p>`
                  : ""
              }
              ${
                meta
                  ? `<div class="show-episode-meta tabular-nums">${esc(meta)}</div>`
                  : ""
              }
            </div>
          </div>
          <div class="show-episode-row-actions">
            <button type="button" class="show-episode-toggle ${episode.watched ? "is-watched" : ""}" id="show-episode-toggle-${esc(episode.id)}" data-watch-toggle="${esc(episode.id)}" aria-pressed="${episode.watched}" title="${episode.watched ? "Mark as unwatched" : "Mark as watched"}" aria-label="${episode.watched ? "Mark as unwatched" : "Mark as watched"}">
              ${episode.watched ? "✓ Watched" : "Mark watched"}
            </button>
            <a class="show-episode-open" id="show-episode-open-${esc(episode.id)}" data-spa-link href="${esc(href)}" aria-label="Open ${esc(episode.title || "episode")}"><span>Open</span>${chevronRightSvg}</a>
          </div>
        </div>`;
    };

    const renderEpisodeCarouselCard = (episode, isNextToWatch) => {
      const href = episodeHref(episode);
      const runtime = formatRuntime(episode.runtime);
      const airDate = formatAirDate(episode.airDate);
      const statusPill = isNextToWatch
        ? `<span class="show-card-status show-card-status-next" id="show-episode-card-status-${esc(episode.id)}">${episode.progress > 0 ? "Continue" : "Up Next"}</span>`
        : episode.watched
          ? `<span class="show-card-status show-card-status-watched" id="show-episode-card-status-${esc(episode.id)}">Watched</span>`
          : `<span class="show-card-status show-card-status-unwatched" id="show-episode-card-status-${esc(episode.id)}">Unwatched</span>`;
      return `
        <article class="show-episode-card ${isNextToWatch ? "is-next" : ""}" id="show-episode-card-${esc(episode.id)}" data-episode-id="${esc(episode.id)}">
          <div class="show-card-thumb-wrap">
            <a class="show-card-thumb-link" data-spa-link href="${esc(href)}" aria-label="Open ${esc(episode.title || "episode")}">
              ${episodeThumb(episode, `show-card-thumb ${episode.watched ? "is-watched" : ""}`)}
              <span class="show-card-thumb-shade" aria-hidden="true"></span>
            </a>
            <div class="show-card-thumb-badges">
              <span class="show-card-code tabular-nums">E${String(episode.number ?? 0).padStart(2, "0")}</span>
              ${statusPill}
            </div>
            <button type="button" class="show-card-watch-toggle ${episode.watched ? "is-watched" : ""}" id="show-episode-card-toggle-${esc(episode.id)}" data-watch-toggle="${esc(episode.id)}" aria-pressed="${episode.watched}" title="${episode.watched ? "Mark as unwatched" : "Mark as watched"}" aria-label="${episode.watched ? "Mark as unwatched" : "Mark as watched"}">${checkSvg}</button>
            ${
              runtime
                ? `<span class="show-card-runtime tabular-nums">${esc(runtime)}</span>`
                : ""
            }
            ${progressOverlay(episode, "show-card-progress")}
          </div>
          <div class="show-card-body">
            <a class="show-card-title-link" data-spa-link href="${esc(href)}">
              <h3 class="show-card-title" id="show-episode-card-title-${esc(episode.id)}">${episode.number ?? ""}. ${esc(episode.title || "")}</h3>
            </a>
            ${
              episode.overview
                ? `<p class="show-card-overview">${esc(episode.overview)}</p>`
                : ""
            }
            <div class="show-card-footer">
              <span class="show-card-airdate tabular-nums">${esc(airDate)}</span>
              <a class="show-card-select" data-spa-link href="${esc(href)}" aria-label="Select ${esc(episode.title || "episode")}">Select episode →</a>
            </div>
          </div>
        </article>`;
    };

    const renderEpisodesStage = () => {
      const stage = root.querySelector("#show-episodes-stage");
      const season = activeSeason();
      if (!stage || !season) return;
      const next = getNextToWatchEpisode(seasons);
      const episodes = state.unwatchedOnly
        ? season.episodes.filter((episode) => !episode.watched)
        : season.episodes;
      if (episodes.length === 0) {
        stage.innerHTML = `
          <div class="show-stage-empty" id="show-stage-empty">
            <p class="note">All episodes in ${esc(season.title)} are marked watched.</p>
            <button type="button" class="show-action-btn" id="show-stage-show-all">Show all episodes</button>
          </div>`;
        return;
      }
      if (state.layout === "carousel") {
        stage.innerHTML = `
          <div class="show-carousel no-scrollbar" id="episode-carousel-track">
            ${episodes
              .map(
                (episode) =>
                  renderEpisodeCarouselCard(
                    episode,
                    Boolean(next && next.episode.id === episode.id),
                  ),
              )
              .join("")}
          </div>`;
      } else {
        stage.innerHTML = `
          <div class="show-episode-list" id="show-episode-list">
            ${episodes
              .map(
                (episode) =>
                  renderEpisodeListRow(
                    episode,
                    Boolean(next && next.episode.id === episode.id),
                  ),
              )
              .join("")}
          </div>`;
      }
      hydrateBlurUpImages(stage);
    };

    const renderAll = () => {
      renderProgressBadge();
      renderSeasonTabs();
      renderSeasonHeader();
      renderEpisodesStage();
    };

    // ---------------------------------------------------------------------
    // Interactions — every one of these stays in-page (@rules.harbinger.spa).
    // ---------------------------------------------------------------------
    const selectSeason = (number) => {
      const season = seasons.find((item) => item.number === number);
      if (!season || season === activeSeason()) return;
      state.activeSeason = season;
      renderSeasonTabs();
      renderSeasonHeader();
      renderEpisodesStage();
    };

    const setEpisodeLayout = (layout) => {
      if (state.layout === layout) return;
      state.layout = layout;
      root
        .querySelector("#show-layout-list")
        ?.setAttribute("aria-pressed", String(layout === "list"));
      root
        .querySelector("#show-layout-carousel")
        ?.setAttribute("aria-pressed", String(layout === "carousel"));
      renderSeasonHeader();
      renderEpisodesStage();
    };

    const toggleUnwatchedFilter = () => {
      state.unwatchedOnly = !state.unwatchedOnly;
      const button = root.querySelector("#show-filter-unwatched");
      button?.setAttribute("aria-pressed", String(state.unwatchedOnly));
      const label = root.querySelector("#show-filter-label");
      if (label) {
        label.textContent = state.unwatchedOnly
          ? "Unwatched only"
          : "All episodes";
      }
      renderEpisodesStage();
    };

    const postWatchAction = async (body) => {
      const response = await fetch("/web/watch-action", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body),
      });
      if (!response.ok) throw new Error(`watch-action ${response.status}`);
    };

    const toggleEpisodeWatched = async (episodeId) => {
      const episode = seasons
        .flatMap((season) => season.episodes)
        .find((item) => item.id === episodeId);
      if (!episode) return;
      const watched = !episode.watched;
      setStatus("");
      try {
        await postWatchAction({
          action: watched ? "watched" : "unwatched",
          id: episode.id,
        });
      } catch (error) {
        setStatus(
          error instanceof TypeError
            ? "Lost connection to Harbinger. Watch status was not saved."
            : "Could not update watch status. Try again.",
        );
        return;
      }
      episode.watched = watched;
      episode.progress = watched ? 1 : 0;
      renderAll();
    };

    const markActiveSeasonWatched = async () => {
      const season = activeSeason();
      const first = season?.episodes[0];
      if (!season || !first) return;
      setStatus("");
      try {
        // One request marks the whole season — never a per-episode storm
        // (@rules.harbinger.no_request_storms).
        await postWatchAction({
          action: "watched",
          id: first.id,
          scope: "season",
        });
      } catch (error) {
        setStatus(
          error instanceof TypeError
            ? "Lost connection to Harbinger. The season was not marked watched."
            : "Could not mark the season watched. Try again.",
        );
        return;
      }
      for (const episode of season.episodes) {
        episode.watched = true;
        episode.progress = 1;
      }
      renderAll();
    };

    const scrollCarousel = (direction) => {
      const track = root.querySelector("#episode-carousel-track");
      track?.scrollBy({ left: direction * 610, behavior: "smooth" });
    };

    const openSeriesFilesDialog = () => {
      const dialog = ensureSeriesFilesDialog();
      dialog.querySelector("#show-series-files-path").textContent =
        show.rootPath || show.path || "";
      dialog.querySelector("#show-series-files-id").textContent =
        show.id || "";
      dialog.querySelector("#show-series-files-markers").textContent =
        `${json.markersIndexed ?? 0} / ${totalEpisodes} Indexed`;
      dialog.showModal();
    };

    root.addEventListener("click", (event) => {
      const tab = event.target.closest("[data-season-tab]");
      if (tab) {
        selectSeason(Number(tab.dataset.seasonTab));
        return;
      }
      if (event.target.closest("#show-filter-unwatched")) {
        toggleUnwatchedFilter();
        return;
      }
      if (event.target.closest("#show-layout-list")) {
        setEpisodeLayout("list");
        return;
      }
      if (event.target.closest("#show-layout-carousel")) {
        setEpisodeLayout("carousel");
        return;
      }
      if (event.target.closest("#show-stage-show-all")) {
        if (state.unwatchedOnly) toggleUnwatchedFilter();
        return;
      }
      const toggle = event.target.closest("[data-watch-toggle]");
      if (toggle) {
        event.preventDefault();
        toggle.disabled = true;
        toggleEpisodeWatched(toggle.dataset.watchToggle).finally(() => {
          // A re-render replaces the button; re-enable whatever survived.
          const refreshed = root.querySelector(
            `#show-episode-toggle-${toggle.dataset.watchToggle}, #show-episode-card-toggle-${toggle.dataset.watchToggle}`,
          );
          if (refreshed) refreshed.disabled = false;
          else toggle.disabled = false;
        });
        return;
      }
      if (event.target.closest("#show-mark-season-watched")) {
        markActiveSeasonWatched();
        return;
      }
      if (event.target.closest("#show-series-files")) {
        openSeriesFilesDialog();
        return;
      }
      const scroll = event.target.closest("[data-carousel-scroll]");
      if (scroll) {
        scrollCarousel(Number(scroll.dataset.carouselScroll));
      }
    });

    renderAll();
    // Bring the next-to-watch episode into view when the page opens in the
    // carousel layout (the mock's initial scroll).
    if (state.layout === "carousel" && nextToWatch) {
      requestAnimationFrame(() => {
        const card = root.querySelector(
          `[data-episode-id="${nextToWatch.episode.id}"]`,
        );
        card?.scrollIntoView({
          behavior: "smooth",
          block: "nearest",
          inline: "center",
        });
      });
    }
  },
);
