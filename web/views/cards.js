// Shared card rendering + card actions for client-side views.
//
// Ported from the server-side card builders (media_card_with_options) and the
// card action script (media_card_action_script) so every client-rendered view
// (home, library grid, books) shares one implementation of cards, the Fix
// Match / cover picker / media info dialogs, and their behaviors.

// The one escape for every client-rendered value. The DOM round-trip escapes
// `&`, `<`, `>`; the replaceAll calls add the quotes the serializer leaves
// raw, because esc() output is interpolated into double- (and sometimes
// single-) quoted HTML attributes (alt=, title=, data-path=, href=) where a
// bare quote would break out of the attribute and inject markup. Entities
// decode back to the literal character in text positions, so text rendering
// is unchanged.
export const esc = (value) => {
  const div = document.createElement("div");
  div.textContent = value ?? "";
  return div.innerHTML.replaceAll('"', "&quot;").replaceAll("'", "&#39;");
};

// The single "file information" icon shared by every info button — the
// client-side counterpart of the server's `info_button_icon`, so cards,
// book overviews, and server-rendered pages all show the same glyph.
export const infoIconSvg = (size) =>
  `<svg viewBox="0 0 24 24" width="${size}" height="${size}" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="4"/><path d="M12 8h.01"/><path d="M12 12v4"/></svg>`;

// Derive the placeholder request from any canonical artwork URL. Keeping the
// original query flags preserves cover versions, TV group selection, and the
// full-size source used by detail views.
export function artworkPlaceholderUrl(src) {
  if (!src) return "";
  try {
    const url = new URL(src, "http://harbinger.local");
    url.searchParams.set("placeholder", "1");
    return `${url.pathname}${url.search}`;
  } catch (_) {
    return "";
  }
}

// Artwork already revealed during this SPA session must not replay its
// placeholder animation on every back/forward render. A full document reload
// resets this set, so blur-up still runs on the initial load.
const loadedArtwork = new Set();
const LOADED_ARTWORK_LIMIT = 4096;

export function markArtworkLoaded(src) {
  if (!src) return;
  // Set insertion order doubles as an LRU: recently revealed artwork is retained
  // for SPA replays. The bound is large enough for full catalog sessions while
  // keeping long image-library sessions bounded.
  loadedArtwork.delete(src);
  loadedArtwork.add(src);
  if (loadedArtwork.size > LOADED_ARTWORK_LIMIT) {
    loadedArtwork.delete(loadedArtwork.values().next().value);
  }
}

// Shared blur-up renderer for every card thumbnail and detail cover. When a
// caller does not supply a placeholder explicitly, the canonical artwork URL
// derives one. The placeholder is inserted only when the full image is not
// already available from the SPA or browser cache; the full image retains its
// existing id so viewer/WebGL integrations keep working.
export function createBlurUpImage({
  id,
  src,
  cacheKey = src,
  placeholderUrl: requestedPlaceholderUrl,
  alt = "",
  width = 0,
  height = 0,
  aspectRatio = "",
  lazy = true,
  fit = "cover",
  className = "",
}) {
  const placeholderUrl = requestedPlaceholderUrl ?? artworkPlaceholderUrl(src);
  const alreadyLoaded = loadedArtwork.has(cacheKey);
  const frame = document.createElement("span");
  frame.id = `${id}-frame`;
  frame.className = `blur-up-image blur-up-fit-${fit} ${className}`.trim();
  if (aspectRatio) frame.style.aspectRatio = aspectRatio;
  else if (width > 0 && height > 0) frame.style.aspectRatio = `${width} / ${height}`;

  const placeholder = document.createElement("img");
  placeholder.id = `${id}-placeholder`;
  placeholder.className = "blur-up-image-placeholder";
  placeholder.alt = "";
  placeholder.setAttribute("aria-hidden", "true");
  placeholder.decoding = "async";
  placeholder.loading = "eager";
  // Placeholder insertion is deferred until the full image has had a chance
  // to report a browser-cached load.

  const image = document.createElement("img");
  image.id = id;
  image.className = "blur-up-image-full";
  image.alt = alt;
  image.loading = lazy ? "lazy" : "eager";
  if (alreadyLoaded) image.loading = "eager";
  image.decoding = "async";

  const error = document.createElement("span");
  error.id = `${id}-error`;
  error.className = "blur-up-image-error";
  error.textContent = "Image unavailable";
  error.hidden = true;

  let revealed = false;
  let placeholderFailed = false;
  let removeTimer = null;
  const removePlaceholder = () => {
    if (removeTimer !== null) {
      clearTimeout(removeTimer);
      removeTimer = null;
    }
    placeholder.remove();
  };
  const reveal = () => {
    if (revealed || !image.complete || image.naturalWidth === 0) return;
    revealed = true;
    markArtworkLoaded(cacheKey);
    frame.classList.add("is-loaded");
    frame.classList.remove("is-error");
    image.hidden = false;
    error.hidden = true;
    if (placeholder.parentNode === frame) {
      // The frame may still be detached when a cached image reveals. Schedule
      // removal now; it will run after the caller inserts the frame.
      placeholder.addEventListener("transitionend", removePlaceholder, { once: true });
      removeTimer = setTimeout(removePlaceholder, 350);
    }
  };
  const fail = () => {
    frame.classList.add("is-error");
    image.hidden = true;
    if (!placeholderUrl || placeholderFailed || !placeholder.isConnected) {
      placeholder.hidden = true;
    } else {
      // Keep the tiny placeholder visible behind the explicit error message.
      placeholder.hidden = false;
    }
    error.hidden = false;
  };

  image.addEventListener("load", reveal);
  image.addEventListener("error", fail);
  placeholder.addEventListener("error", () => {
    placeholderFailed = true;
    placeholder.hidden = true;
    if (frame.classList.contains("is-error")) error.hidden = false;
  });
  if (src) image.src = src;
  const cachedInBrowser = image.complete && image.naturalWidth > 0;
  if (cachedInBrowser) image.loading = "eager";
  if (placeholderUrl && !alreadyLoaded && !cachedInBrowser) {
    placeholder.src = placeholderUrl;
    frame.append(placeholder);
  } else {
    frame.classList.add("no-placeholder");
  }
  frame.append(image, error);
  if (!src) fail();
  // `complete` is true for cached loads as well as failures. Checking it here
  // makes already-cached images reveal without waiting for another event.
  if (image.complete) {
    if (image.naturalWidth > 0) reveal();
    else fail();
  }
  return frame;
}

export function mountBanner(host, url, view = host) {
  if (!host || !url) return;
  const banner = new Image();
  banner.id = `${host.id}-banner`;
  banner.alt = "";
  banner.className = "detail-banner";
  banner.onload = () => {
    // The SPA reuses #app, but its watch view may already have been replaced.
    if (!host.contains(view)) return;
    host.classList.add("has-banner");
    host.prepend(banner);
  };
  banner.src = url;
}

// Template-rendered views mark artwork with data-blur-up. Replace those images
// with the same renderer used by DOM-created cards and detail covers. Existing
// ids stay on the full image; generated ids include the item key and position
// so repeated related artwork remains uniquely addressable.
export function hydrateBlurUpImages(root = document) {
  const images = [...root.querySelectorAll("img[data-blur-up]")];
  images.forEach((image, index) => {
    if (image.closest(".blur-up-image")) return;
    const anchor = image.closest("a");
    let hrefId = "";
    if (anchor?.href) {
      try {
        hrefId = new URL(anchor.href, "http://harbinger.local").searchParams.get("id") || "";
      } catch (_) {}
    }
    const itemKey =
      image.dataset.blurUpId ||
      image.dataset.mediaId ||
      image.closest("[data-item-id]")?.dataset.itemId ||
      image.closest("[data-episode-id]")?.dataset.episodeId ||
      hrefId ||
      anchor?.id ||
      "artwork";
    const id = image.id || `blur-up-${String(itemKey).replace(/[^a-zA-Z0-9_-]/g, "-")}-${index}`;
    const frame = createBlurUpImage({
      id,
      src: image.getAttribute("src") || "",
      placeholderUrl: image.dataset.placeholderUrl || undefined,
      alt: image.alt,
      width: Number(image.dataset.width) || 0,
      height: Number(image.dataset.height) || 0,
      aspectRatio: image.dataset.aspectRatio || "",
      lazy: image.loading !== "eager",
      fit: image.dataset.fit || "cover",
      className: image.className,
    });
    image.replaceWith(frame);
  });
}

// The empty-state copy for the continue-watching shelf, shared by the Home
// shelf and the card actions that empty the grid after the last card leaves.
export const CONTINUE_EMPTY_MESSAGE =
  "Nothing to resume yet. Start watching something and it will appear here.";

// Each continue shelf says what belongs there, including after the last card
// is removed in-page.
const SHELF_EMPTY_MESSAGES = {
  "home-continue-section": CONTINUE_EMPTY_MESSAGE,
  "home-listening-section":
    "Nothing to resume yet. Start listening to an audiobook and it will appear here.",
  "home-reading-section":
    "Nothing to resume yet. Start a book and it will appear here.",
};

// "Remove from Continue Watching" is wrong on a book shelf: audiobooks use
// Continue Listening and ebooks use Continue Reading.
function removeFromContinueLabel(scope) {
  if (scope === "audiobook") return "Remove from Continue Listening";
  if (scope === "book" || scope === "ebook") return "Remove from Continue Reading";
  return "Remove from Continue Watching";
}

// Keep a card menu dropdown inside the viewport: right-align it to the
// trigger, flip it below when there is no room above (so it never tucks under
// the top bar), and clamp it to the screen edges. It stays positioned relative
// to its own card, so it tracks the card through carousel animation and scroll.
function positionCardMenu(menu) {
  const items = menu.querySelector(".media-card-menu-items");
  if (!items || !menu.hasAttribute("open")) return;
  const menuRect = menu.getBoundingClientRect();
  const vw = window.innerWidth;
  const vh = window.innerHeight;
  const gap = 8;
  // Clip horizontally to the enclosing shelf (it has overflow-x: clip), else to
  // the viewport, so the dropdown is never cut off at the screen edge.
  const section = menu.closest(".section.shelf");
  const sec = section ? section.getBoundingClientRect() : null;
  const boundsLeft = sec ? Math.max(gap, sec.left) : gap;
  const boundsRight = sec ? Math.min(vw - gap, sec.right) : vw - gap;
  items.style.left = "";
  items.style.right = "";
  items.style.top = "";
  items.style.bottom = "";
  const width = items.offsetWidth;
  const height = items.offsetHeight;
  let left = menuRect.right - width; // right-align the dropdown to the trigger
  left = Math.max(boundsLeft, Math.min(left, boundsRight - width));
  let top = menuRect.top - height - gap; // prefer opening above the trigger
  if (top < gap) top = menuRect.bottom + gap; // no room above: open below
  top = Math.max(gap, Math.min(top, vh - gap - height));
  items.style.left = `${left - menuRect.left}px`;
  items.style.top = `${top - menuRect.top}px`;
  items.style.right = "auto";
  items.style.bottom = "auto";
}

// Lazily create the error-status span inside a card menu and set its
// message. Shared by every card-menu action that can fail.
function menuStatus(anchor, message) {
  const items = anchor.closest(".media-card-menu-items");
  let status = items?.querySelector(".media-card-menu-status");
  if (!status) {
    status = document.createElement("span");
    status.className = "media-card-menu-status";
    status.setAttribute("role", "status");
    status.style.cssText = "padding:.45rem .65rem;color:#fca5a5;font-size:.72rem";
    items?.append(status);
  }
  status.textContent = message;
}

// ---------------------------------------------------------------------------
// Shared dialogs and media-info panel — injected once.
// ---------------------------------------------------------------------------

function ensureSharedDialogs() {
  if (document.getElementById("tv-fix-match-dialog")) return;
  const fixMatch = document.createElement("dialog");
  fixMatch.id = "tv-fix-match-dialog";
  fixMatch.setAttribute("aria-labelledby", "tv-fix-match-heading");
  fixMatch.innerHTML = `
    <button class="fix-match-close" type="button" aria-label="Close Fix Match dialog" title="Close">×</button>
    <h2 id="tv-fix-match-heading">Fix TV Show Match</h2>
    <p id="tv-fix-match-show" class="note"></p>
    <div class="fix-match-search-row">
      <select id="tv-fix-match-provider" class="fix-match-provider" aria-label="Metadata provider" hidden>
        <option value="audible">Audible</option>
        <option value="itunes">iTunes</option>
        <option value="google">Google Books</option>
        <option value="openlibrary">OpenLibrary</option>
        <option value="fantlab">FantLab</option>
      </select>
      <input id="tv-fix-match-query" type="search" aria-label="Search TV shows" autocomplete="off">
      <input id="tv-fix-match-author" type="search" aria-label="Author (optional)" placeholder="Author (optional)" autocomplete="off" hidden>
      <button id="tv-fix-match-search" type="button">Search</button>
      <label id="tv-fix-match-keep-cover-wrap" class="fix-match-keep-cover" hidden>
        <input id="tv-fix-match-keep-cover" type="checkbox"> Keep current cover
      </label>
    </div>
    <p id="tv-fix-match-status" class="fix-match-status" role="status" aria-live="polite"></p>
    <div id="tv-fix-match-results" class="fix-match-results"></div>`;
  document.body.append(fixMatch);

  const bookCover = document.createElement("dialog");
  bookCover.id = "book-cover-dialog";
  bookCover.setAttribute("aria-labelledby", "book-cover-heading");
  bookCover.innerHTML = `
    <button class="book-cover-close" type="button" aria-label="Close cover dialog" title="Close">×</button>
    <h2 id="book-cover-heading">Choose cover</h2>
    <p id="book-cover-status" class="book-cover-status" role="status" aria-live="polite"></p>
    <h3>Stored in .hbgr</h3>
    <div id="book-cover-stored" class="book-cover-grid"></div>
    <h3>Embedded cover</h3>
    <div id="book-cover-embedded" class="book-cover-grid"></div>
    <h3>Images in book folder</h3>
    <div id="book-cover-folder" class="book-cover-grid"></div>
    <div class="book-cover-url-row">
      <input id="book-cover-url" type="url" placeholder="https://example.com/cover.jpg" aria-label="Cover image URL">
      <button id="book-cover-url-use" type="button">Use URL</button>
      <button id="book-cover-upload" type="button">Upload image</button>
    </div>
    <input id="book-cover-upload-input" type="file" accept="image/png,image/jpeg,image/webp" hidden>`;
  document.body.append(bookCover);

  ensureMediaInfoPanel();
}

// Shared keyboard-shortcut dialog for every Harbinger web surface. The dialog
// is created once and reused; each view supplies only its own rows.
export function showShortcutsDialog(rows) {
  let dialog = document.getElementById("photo-shortcuts-dialog");
  if (!dialog) {
    dialog = document.createElement("dialog");
    dialog.id = "photo-shortcuts-dialog";
    dialog.className = "player-panel-dialog photo-shortcuts-dialog";
    dialog.setAttribute("aria-labelledby", "photo-shortcuts-title");
    dialog.innerHTML = `
      <button type="button" class="player-panel-close" id="photo-shortcuts-close" aria-label="Close shortcuts" title="Close shortcuts">×</button>
      <h2 id="photo-shortcuts-title">Keyboard shortcuts</h2>
      <dl class="photo-exif" id="photo-shortcuts-list"></dl>`;
    document.body.append(dialog);
    dialog.querySelector("#photo-shortcuts-close").addEventListener("click", () => dialog.close());
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) dialog.close();
    });
  }
  const list = dialog.querySelector("#photo-shortcuts-list");
  list.replaceChildren();
  for (const row of rows) {
    const rowElement = document.createElement("div");
    rowElement.className = "photo-exif-row";
    rowElement.id = row.id;
    const term = document.createElement("dt");
    term.textContent = row.label;
    const description = document.createElement("dd");
    description.textContent = row.value;
    rowElement.append(term, description);
    list.append(rowElement);
  }
  if (!dialog.open) dialog.showModal();
}

// ---------------------------------------------------------------------------
// Card markup
// ---------------------------------------------------------------------------

function progressMarkup(progress) {
  const percent = Math.round((Math.min(1, Math.max(0, Number(progress) || 0)) * 100).toFixed(0));
  const fill = Math.min(1, Math.max(0, Number(progress) || 0)) * 100;
  return `
    <div class="media-card-progress-row" style="display:flex;align-items:center;gap:.45rem;grid-row:4;height:1rem">
      <div class="media-card-progress" role="progressbar" aria-label="Playback progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="${percent}" style="flex:1;height:5px;margin:0"><span style="width:${fill.toFixed(2)}%"></span></div>
      <span class="media-card-percent" style="flex:0 0 auto;color:#9ca3af;font-size:.68rem;line-height:1">${percent}%</span>
    </div>`;
}

// TV grid cards and Home episode cards can address different episodes while
// `group=1` serves the same show poster. The server supplies the stable show
// identity as artworkCacheKey; artwork URLs themselves stay unchanged.
function cardArtworkCacheKey(card) {
  return card.artworkCacheKey || card.cover || "";
}

function cardClass(card) {
  switch (card.kind) {
    case "tv":
      return "media-card media-card-tv";
    case "episode":
      return "media-card media-card-tv media-card-episode";
    case "show":
      return "media-card media-card-tv";
    case "season":
      return "media-card media-card-tv";
    case "book":
      return "media-card media-card-book media-card-ebook";
    case "audiobook":
      return "media-card media-card-book";
    case "image":
      return "media-card media-card-image";
    default:
      return "media-card";
  }
}

function cardElement(card) {
  const wrapper = document.createElement("div");
  wrapper.className = cardClass(card);
  // A video living in an images library shares the photo's card geometry
  // (square thumbnail, photo-sized info block). Its playback progress is
  // overlaid on the thumbnail bottom instead of a separate progress row, so
  // it never changes the card's size.
  if (card.videoBadge) wrapper.classList.add("media-card-image");
  wrapper.style.cssText = "align-self:start;background:rgba(31,41,55,.3);padding:.7rem";
  wrapper.id = `media-card-${card.key}`;
  wrapper.dataset.mediaId = card.mediaId || "";
  // One item address for every card action and every stream/info request:
  // the same 7-char id used by `/?id=` and `/web/stream?id=`.
  wrapper.dataset.itemId = card.key || card.itemId || card.mediaId || "";
  wrapper.dataset.mediaPath = card.path || "";
  wrapper.dataset.library = String(card.library ?? 0);
  wrapper.dataset.folder = String(card.folder ?? 0);
  wrapper.dataset.watchScope = card.watchScope || "item";
  wrapper.dataset.watchKey = card.watchKey || card.path || "";
  // While the library's artwork work runs, cover-less cards say "refreshing"
  // instead of "unavailable" (same text as the server-rendered surfaces).
  wrapper.dataset.coverRefreshing = card.backgroundWork ? "1" : "";

  const cover = document.createElement("a");
  cover.className = "media-card-cover";
  cover.setAttribute("data-spa-link", "");
  cover.href = card.href || "#";
  cover.id = `media-card-cover-${card.key}`;
  if (card.cover) {
    const isSquare = card.kind === "image" || card.videoBadge;
    cover.append(
      createBlurUpImage({
        id: card.kind === "image" ? `media-card-image-${card.key}` : `media-card-artwork-${card.key}`,
        src: card.cover,
        cacheKey: cardArtworkCacheKey(card),
        placeholderUrl: card.placeholderUrl,
        alt: `Cover for ${card.title || "media"}`,
        width: card.imageWidth,
        height: card.imageHeight,
        aspectRatio: isSquare ? "1 / 1" : "",
        lazy: true,
        fit: "cover",
        className: "media-card-blur-up",
      }),
    );
  } else {
    const refreshing = card.backgroundWork === true;
    const aria = refreshing
      ? `No cover for ${esc(card.title)}, fetching metadata`
      : `Cover unavailable for ${esc(card.title)}`;
    cover.innerHTML = `<div class="media-cover-placeholder" role="img" aria-label="${aria}">${refreshing ? "No cover, fetching metadata" : "No cover available"}</div>`;
  }
  if (card.unwatched != null) {
    const badge = document.createElement("span");
    badge.className = "media-card-unwatched";
    badge.id = `media-card-badge-${card.key}`;
    const label = card.unwatched === 0 ? "✓" : String(card.unwatched);
    const aria =
      card.unwatched === 0
        ? card.kind === "book" || card.kind === "audiobook"
          ? "Read"
          : "No unwatched episodes"
        : `${card.unwatched} unwatched episode${card.unwatched === 1 ? "" : "s"}`;
    badge.setAttribute("aria-label", aria);
    badge.textContent = label;
    cover.append(badge);
  }

  const artwork = document.createElement("div");
  artwork.className = "media-card-artwork";
  artwork.append(cover);
  if (card.videoBadge) {
    // Videos living in an images library: a small play button over the
    // thumbnail marks the item as video, not photo.
    const playBadge = document.createElement("span");
    playBadge.className = "media-card-play-badge";
    playBadge.id = `media-card-play-badge-${card.key}`;
    playBadge.setAttribute("aria-hidden", "true");
    const playIcon = document.createElement("span");
    playIcon.className = "media-card-play-icon";
    playBadge.append(playIcon);
    artwork.append(playBadge);
  }
  if (card.videoBadge) {
    // Overlay the playback progress on the thumbnail bottom (the card keeps
    // the photo's layout). Hidden until there is real progress, so an
    // unplayed video looks exactly like a photo.
    const videoProgress = Math.min(1, Math.max(0, Number(card.progress) || 0));
    if (videoProgress > 0) {
      const bar = document.createElement("div");
      bar.className = "media-card-thumb-progress";
      bar.id = `media-card-thumb-progress-${card.key}`;
      bar.setAttribute("role", "progressbar");
      bar.setAttribute("aria-label", "Playback progress");
      bar.setAttribute("aria-valuemin", "0");
      bar.setAttribute("aria-valuemax", "100");
      bar.setAttribute("aria-valuenow", String(Math.round(videoProgress * 100)));
      const fill = document.createElement("span");
      fill.style.width = `${(videoProgress * 100).toFixed(2)}%`;
      bar.append(fill);
      artwork.append(bar);
    }
  }

  const actions = card.actions || {};
  const isBook = card.watchScope === "audiobook" || card.watchScope === "book" || card.watchScope === "ebook";
  const watchedLabel = isBook ? "Mark as read" : "Mark as watched";
  const unwatchedLabel = isBook ? "Mark as unread" : "Mark as unwatched";
  const menuItems = [];
  menuItems.push(
    `<button type="button" data-media-info data-item-id="${esc(card.key || card.itemId || card.mediaId || "")}" id="media-card-info-${card.key}" aria-label="File information" title="File information">${infoIconSvg(14)}<span aria-hidden="true">Info</span></button>`,
  );
  if (actions.watched) {
    menuItems.push(
      `<button type="button" data-watch-action="watched" data-item-id="${esc(card.key || card.itemId || card.mediaId || "")}" data-watch-scope="${esc(card.watchScope || "item")}" data-watch-key="${esc(card.watchKey || "")}">${watchedLabel}</button>`,
    );
    menuItems.push(
      `<button type="button" data-watch-action="unwatched" data-item-id="${esc(card.key || card.itemId || card.mediaId || "")}" data-watch-scope="${esc(card.watchScope || "item")}" data-watch-key="${esc(card.watchKey || "")}">${unwatchedLabel}</button>`,
    );
  }
  if (actions.setCover) menuItems.push(`<button type="button" data-set-cover>Set cover image</button>`);
  if (actions.match === "audiobook") menuItems.push(`<button type="button" data-book-match>Match audiobook</button>`);
  if (actions.match === "book") menuItems.push(`<button type="button" data-ebook-match>Match book</button>`);
  if (actions.removeFromContinue) {
    menuItems.push(
      `<button type="button" data-watch-action="remove_from_continue" data-path="${esc(card.path || "")}" data-library="${card.library ?? 0}" data-watch-scope="${esc(card.watchScope || "item")}" data-watch-key="${esc(card.watchKey || "")}">${removeFromContinueLabel(card.watchScope)}</button>`,
    );
  }
  if (actions.metadata) {
    menuItems.push(
      `<button type="button" data-refresh-metadata data-library="${actions.metadata.library}" data-path="${esc(actions.metadata.path || "")}">Refresh metadata</button>`,
    );
    if (card.kind !== "book" && card.kind !== "audiobook") {
      menuItems.push(
        `<button type="button" data-fix-match data-library="${card.library ?? 0}" data-folder="${card.folder ?? 0}" data-path="${esc(actions.metadata.path || "")}">Fix Match</button>`,
      );
    }
  }
  const menu = document.createElement("details");
  menu.className = "media-card-menu";
  menu.id = `media-card-menu-${card.key}`;
  menu.innerHTML = `<summary aria-label="More options" title="More options">⋮</summary><div class="media-card-menu-items">${menuItems.join("")}</div>`;
  artwork.append(menu);

  const info = document.createElement("a");
  info.className = "media-card-info";
  info.setAttribute("data-spa-link", "");
  info.href = card.href || "#";
  // Photos — and videos living in an images library — tile like photos:
  // title + date only, no progress row (a video's progress overlays its
  // thumbnail instead).
  const isImage = card.kind === "image" || Boolean(card.videoBadge);
  info.style.cssText = isImage
    ? "box-sizing:border-box;height:2rem;padding:0;gap:0;grid-template-rows:1rem 1rem"
    : "box-sizing:border-box;height:4rem;padding:0;gap:0;grid-template-rows:1rem 1rem 1rem 1rem";
  let infoHtml = `<span class="media-card-title" title="${esc(card.title)}" style="height:auto;margin:0;white-space:nowrap;text-overflow:ellipsis" id="media-card-title-${card.key}">${esc(card.title)}</span>`;
  if (card.subtitle) infoHtml += `<span class="media-card-subtitle">${esc(card.subtitle)}</span>`;
  if (card.details) infoHtml += `<span class="media-card-details" title="${esc(card.details)}">${esc(card.details)}</span>`;
  if (!isImage) infoHtml += progressMarkup(card.progress ?? 0);
  info.innerHTML = infoHtml;

  wrapper.append(artwork, info);

  if (Array.isArray(card.related) && card.related.length) {
    const related = document.createElement("div");
    related.className = "media-card-related";
    related.id = `media-card-related-${card.key}`;
    card.related.forEach((link, index) => {
      const anchor = document.createElement("a");
      anchor.className = "media-card-related-link";
      anchor.id = `media-card-related-${card.key}-${index}`;
      anchor.href = link.href;
      anchor.setAttribute("data-spa-link", "");
      anchor.title = `${link.title} · ${link.library}`;
      anchor.innerHTML = `<span class="related-kind">${esc(link.kind)}:</span> ${esc(link.title)}`;
      related.append(anchor);
    });
    wrapper.append(related);
  }
  return wrapper;
}

function folderElement(folder) {
  const link = document.createElement("a");
  link.className = "folder-card";
  link.setAttribute("data-spa-link", "");
  link.href = folder.href;
  let previewHtml = "";
  if (folder.cover) {
    previewHtml += `<img class="folder-cover" src="${esc(folder.cover)}" alt="Cover for ${esc(folder.name)}">`;
  } else if (folder.preview) {
    // The still comes from the server-side cover URL (poster or generated
    // frame grab) in folder.previewCover; the video never seeks to fabricate
    // its own poster.
    const posterAttr = folder.previewCover ? ` poster="${esc(folder.previewCover)}"` : "";
    previewHtml += `<video class="folder-preview-video" muted playsinline preload="auto" src="${esc(folder.preview)}"${posterAttr} aria-label="Preview of ${esc(folder.name)}"></video>`;
  } else {
    previewHtml += `<span class="folder-preview-icon" aria-hidden="true">📁</span>`;
  }
  link.innerHTML = `
    <div class="folder-preview" style="position:relative;display:grid;place-items:center;overflow:hidden;aspect-ratio:2/3;background:linear-gradient(135deg,#1e3a8a,#312e81 55%,#111827)">${previewHtml}</div>
    <div class="folder-info" data-media-count="${folder.mediaCount ?? 0}"><h2>${esc(folder.name)}</h2></div>`;
  const folderCover = link.querySelector(".folder-cover");
  if (folderCover) {
    const mediaId = folder.cover?.match(/\/media\/([^/]+)/)?.[1] || "folder";
    folderCover.replaceWith(
      createBlurUpImage({
        id: `folder-cover-${mediaId}`,
        src: folder.cover,
        alt: `Cover for ${folder.name}`,
        aspectRatio: "2 / 3",
        lazy: true,
        className: "folder-cover",
      }),
    );
  }
  return link;
}

const mediaCardLayoutObservers = new WeakMap();
const mediaCardLayoutStyles = new WeakMap();
const mediaCardLayoutFrames = new WeakMap();

// Home shelves and library grids share one card geometry. The grid's auto-fill
// calculation is mirrored here so a horizontal shelf uses exactly the same
// card width instead of maintaining a second fixed-size layout.
export function syncMediaCardLayout(container) {
  if (!container?.matches(".library, .shelf-track")) return null;
  const isShelf = container.classList.contains("shelf-track");
  const availableWidth = isShelf
    ? container.parentElement?.clientWidth || container.clientWidth
    : container.clientWidth;
  if (!availableWidth) return null;
  const styles = getComputedStyle(container);
  const minWidth = Number.parseFloat(styles.getPropertyValue("--media-card-min-width")) || 140;
  const gap = Number.parseFloat(styles.columnGap) || 0;
  const columns = Math.max(1, Math.floor((availableWidth + gap) / (minWidth + gap)));
  const cardWidth = Math.max(minWidth, (availableWidth - (columns - 1) * gap) / columns);
  const previous = mediaCardLayoutStyles.get(container);
  if (
    previous?.columns !== columns ||
    previous.gap !== gap ||
    previous.cardWidth !== cardWidth ||
    previous.minWidth !== minWidth
  ) {
    container.style.setProperty("--media-card-width", `${cardWidth}px`);
    if (!isShelf) {
      container.style.gridTemplateColumns = `repeat(${columns}, ${cardWidth}px)`;
    }
    mediaCardLayoutStyles.set(container, { columns, gap, cardWidth, minWidth });
  }
  return { columns, gap, cardWidth };
}

export function observeMediaCardLayout(container) {
  if (!container?.classList.contains("library") || mediaCardLayoutObservers.has(container)) return;
  if (typeof ResizeObserver === "undefined") return;
  const observer = new ResizeObserver(() => {
    const pending = mediaCardLayoutFrames.get(container);
    if (pending !== undefined) cancelAnimationFrame(pending);
    mediaCardLayoutFrames.set(
      container,
      requestAnimationFrame(() => {
        mediaCardLayoutFrames.delete(container);
        syncMediaCardLayout(container);
      }),
    );
  });
  observer.observe(container);
  mediaCardLayoutObservers.set(container, observer);
}

export function cleanupMediaCardLayout(container) {
  mediaCardLayoutObservers.get(container)?.disconnect();
  mediaCardLayoutObservers.delete(container);
  const pending = mediaCardLayoutFrames.get(container);
  if (pending !== undefined) cancelAnimationFrame(pending);
  mediaCardLayoutFrames.delete(container);
}

// Renders a mixed list of cards/folders from the /api/web/* item arrays.
export function renderItems(container, items) {
  for (const item of items || []) {
    if (item.kind === "folder") container.append(folderElement(item));
    else container.append(cardElement(item));
  }
  syncMediaCardLayout(container);
  observeMediaCardLayout(container);
}

// ---------------------------------------------------------------------------
// Card actions — ported from media_card_action_script.
// ---------------------------------------------------------------------------

let actionsBound = false;
let mediaInfoPanelLoader = null;
let mediaInfoPanelTimer = null;
const mediaInfoLoadSequences = new WeakMap();
let mediaInfoPanelButton = null;

const MEDIA_INFO_VIEW_SELECTOR = [
  "#photo-view-info",
  "#btn-open-info",
  "#audiobook-file-info",
  "#overview-info-button",
  "#reader-info-button",
  "#show-info-button",
].join(", ");

// Item pages expose one current info control. Library grids instead use the
// focused card's control, so `i` never opens an arbitrary first card's info.
export function currentMediaInfoButton(root = document) {
  const app = root?.querySelector?.("#app") || root;
  const button = app?.querySelector?.(MEDIA_INFO_VIEW_SELECTOR);
  if (button) return button;
  const active = document.activeElement;
  if (!(active instanceof Element) || !active.isConnected) return null;
  const infoButton = active.closest("[data-media-info]");
  if (infoButton) return infoButton;
  return active.closest(".media-card")?.querySelector("[data-media-info]") || null;
}

function setMediaInfoButtonState(button, pressed) {
  button?.setAttribute("aria-pressed", String(pressed));
}

function ensureMediaInfoPanel() {
  if (document.getElementById("media-info-panel")) return;
  const panel = document.createElement("aside");
  panel.id = "media-info-panel";
  panel.className = "media-info-panel";
  panel.setAttribute("aria-labelledby", "media-info-panel-heading");
  panel.hidden = true;
  panel.innerHTML = `
    <div class="media-info-panel-header">
      <h2 id="media-info-panel-heading">Media information</h2>
      <button type="button" id="media-info-panel-close" aria-label="Close media information" title="Close">×</button>
    </div>
    <div id="media-info-panel-content">Loading…</div>`;
  document.body.append(panel);
}

function openMediaInfoPanel(button) {
  const panel = document.getElementById("media-info-panel");
  const content = document.getElementById("media-info-panel-content");
  if (!panel || !content || !button) return;
  if (mediaInfoPanelTimer !== null) {
    clearTimeout(mediaInfoPanelTimer);
    mediaInfoPanelTimer = null;
  }
  if (mediaInfoPanelButton && mediaInfoPanelButton !== button) {
    setMediaInfoButtonState(mediaInfoPanelButton, false);
  }
  mediaInfoPanelButton = button;
  setMediaInfoButtonState(button, true);
  panel.hidden = false;
  panel.classList.remove("is-closing");
  panel.classList.add("is-open");
  mediaInfoPanelLoader?.(button, content);
}

export function refreshMediaInfoPanel(button) {
  const panel = document.getElementById("media-info-panel");
  const content = document.getElementById("media-info-panel-content");
  if (!panel || !content || panel.hidden || panel.classList.contains("is-closing")) return;
  const currentButton = button || currentMediaInfoButton();
  if (!currentButton) {
    closeMediaInfoPanel();
    return;
  }
  openMediaInfoPanel(currentButton);
}

function closeMediaInfoPanel() {
  const panel = document.getElementById("media-info-panel");
  if (!panel) return;
  setMediaInfoButtonState(mediaInfoPanelButton, false);
  mediaInfoPanelButton = null;
  if (panel.hidden) return;
  panel.classList.remove("is-open");
  panel.classList.add("is-closing");
  mediaInfoPanelTimer = setTimeout(() => {
    panel.hidden = true;
    panel.classList.remove("is-closing");
    mediaInfoPanelTimer = null;
  }, 250);
}

export function toggleMediaInfoDialog(button) {
  // Every item type uses the image viewer's right-side rail. Keep the
  // historical function name for the shared card-action API, but make the
  // toggle consistent instead of opening a second per-type modal.
  ensureMediaInfoPanel();
  if (!mediaInfoPanelLoader) bindCardActions();
  const panel = document.getElementById("media-info-panel");
  if (!panel) return;
  if (!button) {
    closeMediaInfoPanel();
    return;
  }
  if (!panel.hidden && !panel.classList.contains("is-closing")) closeMediaInfoPanel();
  else openMediaInfoPanel(button);
}

export function bindCardActions() {
  ensureSharedDialogs();
  hydrateBlurUpImages(document);
  if (actionsBound) return;
  actionsBound = true;

  // Position each card menu dropdown the moment it opens, and reposition any
  // open ones when the viewport changes so they never escape the screen.
  document.addEventListener("toggle", (event) => {
    const menu = event.target;
    if (menu && menu.classList && menu.classList.contains("media-card-menu")) positionCardMenu(menu);
  });
  window.addEventListener("resize", () => {
    document.querySelectorAll(".media-card-menu[open]").forEach((openMenu) => positionCardMenu(openMenu));
  });

  const cardActionListeners = [];
  const bindCardAction = (element, type, handler, options) => {
    if (!element) return;
    element.addEventListener(type, handler, options);
    cardActionListeners.push(() => element.removeEventListener(type, handler, options));
  };
  window.__mplexCardActionsCleanup = () => cardActionListeners.splice(0).forEach((remove) => remove());
  window.__mplexCardActionsCleanup?.();

  const replaceBrokenCoverImage = (image) => {
    if (!(image instanceof HTMLImageElement) || !image.matches(".media-card-cover img")) return;
    // Blur-up images own their placeholder and error fallback.
    if (image.closest(".blur-up-image")) return;
    const placeholder = document.createElement("div");
    const title = image.alt.replace(/^Cover for /, "");
    const card = image.closest(".media-card");
    const refreshing = card?.dataset.coverRefreshing === "1";
    placeholder.className = "media-cover-placeholder";
    placeholder.setAttribute("role", "img");
    placeholder.setAttribute(
      "aria-label",
      refreshing
        ? `No cover for ${title}, fetching metadata`
        : `Cover unavailable for ${title}`
    );
    placeholder.textContent = refreshing
      ? "No cover, fetching metadata"
      : "No cover available";
    image.replaceWith(placeholder);
  };
  bindCardAction(document, "error", (event) => replaceBrokenCoverImage(event.target), true);
  document.querySelectorAll(".media-card-cover img").forEach((image) => {
    if (image.closest(".blur-up-image")) return;
    if (image.complete && image.naturalWidth === 0) replaceBrokenCoverImage(image);
  });

  const fixMatchDialog = document.querySelector("#tv-fix-match-dialog");
  const fixMatchProvider = document.querySelector("#tv-fix-match-provider");
  const fixMatchQuery = document.querySelector("#tv-fix-match-query");
  const fixMatchAuthor = document.querySelector("#tv-fix-match-author");
  const fixMatchKeepCover = document.querySelector("#tv-fix-match-keep-cover");
  const fixMatchKeepCoverWrap = document.querySelector("#tv-fix-match-keep-cover-wrap");
  const keepCoverPreferenceKey = "harbingerKeepCoverOnMatch";
  if (fixMatchKeepCover) {
    try {
      fixMatchKeepCover.checked = localStorage.getItem(keepCoverPreferenceKey) === "true";
    } catch (_) {}
    fixMatchKeepCover.addEventListener("change", () => {
      try {
        localStorage.setItem(keepCoverPreferenceKey, String(fixMatchKeepCover.checked));
      } catch (_) {}
    });
  }
  const bookCoverDialog = document.querySelector("#book-cover-dialog");
  const bookCoverStatus = document.querySelector("#book-cover-status");
  const bookCoverStored = document.querySelector("#book-cover-stored");
  const bookCoverEmbedded = document.querySelector("#book-cover-embedded");
  const bookCoverFolder = document.querySelector("#book-cover-folder");
  const bookCoverUrl = document.querySelector("#book-cover-url");
  const bookCoverUrlUse = document.querySelector("#book-cover-url-use");
  const bookCoverUpload = document.querySelector("#book-cover-upload");
  const bookCoverUploadInput = document.querySelector("#book-cover-upload-input");
  const coverSectionGrids = [bookCoverStored, bookCoverEmbedded, bookCoverFolder];
  const setCoverSectionsVisible = (visible) => {
    coverSectionGrids.forEach((grid) => {
      if (grid) grid.hidden = !visible;
      const heading = grid?.previousElementSibling;
      if (heading?.tagName === "H3") heading.hidden = !visible;
    });
  };
  const refreshPage = () => {
    if (window.__mplexRefresh) window.__mplexRefresh();
  };
  const finishCoverSave = () => {
    const scope = bookCoverDialog?.__coverScope;
    const isBook = bookCoverDialog?.dataset.mode === "book";
    bookCoverDialog?.close();
    if (isBook) {
      refreshPage();
      return;
    }
    const cover = scope?.querySelector(".media-card-cover");
    if (!cover) return;
    const mediaId = scope.dataset.mediaId;
    if (!mediaId) return;
    const replacement = createBlurUpImage({
      id: `media-card-artwork-${mediaId}`,
      src: `/api/artwork/media/${encodeURIComponent(mediaId)}/cover?v=${Date.now()}`,
      alt: `Cover for ${scope.querySelector(".media-card-title")?.textContent || "media"}`,
      lazy: true,
      className: "media-card-blur-up",
    });
    const existingArtwork =
      cover.querySelector(".blur-up-image-full")?.closest(".blur-up-image") ||
      cover.querySelector(".blur-up-image, img");
    if (existingArtwork) {
      existingArtwork.replaceWith(replacement);
      return;
    }
    const placeholder = cover.querySelector(".media-cover-placeholder");
    if (placeholder) placeholder.replaceWith(replacement);
    else cover.append(replacement);
  };

  const fixMatchSearchButton = document.querySelector("#tv-fix-match-search");
  const fixMatchStatus = document.querySelector("#tv-fix-match-status");
  const fixMatchResults = document.querySelector("#tv-fix-match-results");
  let matchSearchPending = false;
  const searchTvMatches = async () => {
    if (matchSearchPending) return;
    fixMatchResults.replaceChildren();
    const query = fixMatchQuery.value.trim();
    const isBook = fixMatchDialog.dataset.kind === "book";
    if (!query) {
      fixMatchStatus.textContent = isBook ? "Enter a book title to search." : "Enter a show title to search.";
      return;
    }
    matchSearchPending = true;
    const providerLabels = {
      audible: "Audible",
      google: "Google Books",
      openlibrary: "Open Library",
      itunes: "iTunes",
      fantlab: "FantLab",
    };
    const selectedProvider = fixMatchProvider?.value || "google";
    fixMatchStatus.textContent = isBook
      ? `Searching ${providerLabels[selectedProvider] || "provider"}…`
      : "Searching TMDB…";
    fixMatchSearchButton.disabled = true;
    try {
      // The item id is the primary address (@rules.harbinger.media_artwork_ids);
      // library/path are legacy context and are only sent when the surface has
      // them — the audiobook/book detail pages carry the id alone, and an
      // empty `library=` would be rejected by the query extractor.
      const params = new URLSearchParams({
        folder: fixMatchDialog.dataset.folder || "0",
        query,
      });
      if (fixMatchDialog.dataset.itemId) params.set("item_id", fixMatchDialog.dataset.itemId);
      if (fixMatchDialog.dataset.library) params.set("library", fixMatchDialog.dataset.library);
      if (fixMatchDialog.dataset.path) params.set("path", fixMatchDialog.dataset.path);
      if (isBook && fixMatchProvider) params.set("provider", fixMatchProvider.value);
      if (isBook && fixMatchAuthor?.value.trim()) params.set("author", fixMatchAuthor.value.trim());
      const endpoint = isBook ? "/web/book-match/search" : "/web/tv-match/search";
      const response = await fetch(`${endpoint}?${params}`, { cache: "no-store" });
      const payload = await response.json().catch(() => ({}));
      if (response.status === 404) {
        throw new Error("The match search endpoint is unavailable (404).");
      }
      if (!response.ok) throw new Error(payload.error || `Match search failed (HTTP ${response.status}).`);
      if (!payload.results.length) {
        fixMatchStatus.textContent = payload.warning || "No matches found. Try another search.";
        return;
      }
      fixMatchStatus.textContent = `${payload.warning ? payload.warning + " " : ""}${payload.results.length} results. Select the correct match.`;
      payload.results.forEach((result) => {
        const item = document.createElement("div");
        item.className = "fix-match-result";
        const cover = document.createElement("img");
        cover.className = "fix-match-cover";
        cover.alt = "";
        cover.loading = "lazy";
        const content = document.createElement("div");
        content.className = "fix-match-result-content";
        const heading = document.createElement("h3");
        const select = document.createElement("button");
        select.type = "button";
        select.textContent = "Use this match";
        if (isBook) {
          if (result.cover_url) cover.src = result.cover_url;
          const year = result.published_year ? ` (${result.published_year})` : "";
          heading.textContent = `${result.title}${year}`;
          const overview = document.createElement("p");
          const details = [];
          if (result.authors?.length) details.push(result.authors.join(", "));
          if (result.narrators?.length) details.push(`Narrated by ${result.narrators.join(", ")}`);
          if (result.duration_minutes)
            details.push(`${Math.round(result.duration_minutes / 60)}h ${result.duration_minutes % 60}m`);
          if (result.series?.length) details.push(`Series: ${result.series.join(", ")}`);
          if (result.genres?.length) details.push(`Genres: ${result.genres.join(", ")}`);
          if (result.tags?.length) details.push(`Tags: ${result.tags.join(", ")}`);
          overview.textContent = details.join(" · ") || "No details available.";
          select.dataset.matchBookId = result.provider_id;
          select.dataset.matchProvider = result.provider || selectedProvider;
          content.append(heading, overview, select);
          if (result.provider_url) {
            const entry = document.createElement("a");
            entry.className = "fix-match-entry";
            entry.href = result.provider_url;
            entry.target = "_blank";
            entry.rel = "noopener";
            entry.title = "Open this match on the provider";
            entry.textContent = "Open entry ↗";
            content.append(entry);
          }
        } else {
          if (result.poster_path) cover.src = `https://image.tmdb.org/t/p/w185${result.poster_path}`;
          const year = result.first_air_date ? ` (${result.first_air_date.slice(0, 4)})` : "";
          heading.textContent = `${result.title}${year}`;
          const overview = document.createElement("p");
          overview.textContent = result.overview || "No summary available.";
          select.dataset.matchId = String(result.id);
          content.append(heading, overview, select);
        }
        item.append(cover, content);
        fixMatchResults.append(item);
      });
    } catch (error) {
      if (error instanceof TypeError) {
        window.__mplexShowConnectionLost?.("Lost connection to Harbinger.");
        fixMatchStatus.textContent = "";
      } else {
        fixMatchStatus.textContent = error.message || "Match search failed.";
      }
    } finally {
      matchSearchPending = false;
      fixMatchSearchButton.disabled = false;
    }
  };
  bindCardAction(fixMatchSearchButton, "click", searchTvMatches);
  bindCardAction(fixMatchQuery, "keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      searchTvMatches();
    }
  });
  bindCardAction(fixMatchResults, "click", async (event) => {
    const isBook = fixMatchDialog.dataset.kind === "book";
    const select = event.target.closest(isBook ? "[data-match-book-id]" : "[data-match-id]");
    if (!select || select.disabled) return;
    select.disabled = true;
    fixMatchStatus.textContent = "Saving match and artwork…";
    try {
      const endpoint = isBook ? "/web/book-match/select" : "/web/tv-match/select";
      const body = isBook
        ? {
            // The id is the primary address; library/path are legacy context
            // and only sent when the surface has them (an empty dataset
            // value would become a bogus `library: 0`).
            library: fixMatchDialog.dataset.library
              ? Number(fixMatchDialog.dataset.library)
              : undefined,
            folder: Number(fixMatchDialog.dataset.folder || 0),
            item_id: fixMatchDialog.dataset.itemId || undefined,
            path: fixMatchDialog.dataset.path || undefined,
            provider: select.dataset.matchProvider || fixMatchProvider?.value || "audible",
            keep_cover: Boolean(fixMatchKeepCover?.checked),
            id: select.dataset.matchBookId,
          }
        : {
            library: Number(fixMatchDialog.dataset.library),
            path: fixMatchDialog.dataset.path,
            tmdb_id: Number(select.dataset.matchId),
          };
      const response = await fetch(endpoint, {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify(body),
      });
      const payload = await response.json().catch(() => ({}));
      if (response.status === 404) {
        throw new Error("The match save endpoint is unavailable (404).");
      }
      if (!response.ok) throw new Error(payload.error || "Could not save this match.");
      fixMatchDialog.close();
      if (window.__mplexRefresh) window.__mplexRefresh();
    } catch (error) {
      select.disabled = false;
      if (error instanceof TypeError) {
        window.__mplexShowConnectionLost?.("Lost connection to Harbinger.");
        fixMatchStatus.textContent = "";
      } else {
        fixMatchStatus.textContent = error.message || "Could not save this match.";
      }
    }
  });
  bindCardAction(document.querySelector(".fix-match-close"), "click", () => fixMatchDialog.close());
  bindCardAction(fixMatchDialog, "click", (event) => {
    if (event.target === fixMatchDialog) fixMatchDialog.close();
  });
  // @rules.harbinger.modal_escape — Escape closes every modal.
  bindCardAction(fixMatchDialog, "keydown", (event) => {
    if (event.key === "Escape") fixMatchDialog.close();
  });

  const chooseBookCover = async (source, file) => {
    const response = await fetch("/web/audiobook-cover/select", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        id: bookCoverDialog.dataset.itemId,
        source,
        file,
      }),
    });
    if (!response.ok) throw new Error("Could not save that cover.");
    bookCoverDialog.close();
    refreshPage();
  };
  const addCoverChoices = (container, choices, source) => {
    choices.forEach((choice) => {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "book-cover-choice";
      const image = document.createElement("img");
      image.alt = "";
      image.loading = "lazy";
      image.src = choice.url;
      const label = document.createElement("span");
      label.textContent = choice.label || choice.file || "Cover";
      button.append(image, label);
      const resolution = choice.resolution || (choice.width && choice.height ? `${choice.width} × ${choice.height}` : "");
      if (resolution) {
        const dimensions = document.createElement("span");
        dimensions.className = "book-cover-resolution";
        dimensions.textContent = resolution;
        button.append(dimensions);
      }
      button.addEventListener("click", async () => {
        button.disabled = true;
        try {
          await chooseBookCover(source, choice.file);
        } catch (error) {
          button.disabled = false;
          bookCoverStatus.textContent = error.message || "Could not save that cover.";
        }
      });
      container.append(button);
    });
  };
  const openBookCoverDialog = async (trigger) => {
    if (!bookCoverDialog) return;
    const scope =
      trigger.closest(".media-card") ||
      trigger.closest(".audiobook-detail") ||
      trigger.closest(".overview-page");
    // The cover flow addresses the item by its id, never by library index
    // and filesystem path (@rules.harbinger.media_artwork_ids).
    const itemId =
      scope?.dataset.itemId || scope?.dataset.mediaId || trigger.dataset.itemId || "";
    if (!itemId) return;
    bookCoverDialog.dataset.itemId = itemId;
    const isBook = Boolean(
      trigger.closest(".media-card-book") ||
        trigger.closest(".audiobook-detail") ||
        trigger.closest(".overview-page") ||
        scope?.dataset.watchScope === "audiobook",
    );
    bookCoverDialog.dataset.mode = isBook ? "book" : "video";
    bookCoverDialog.__coverScope = scope;
    setCoverSectionsVisible(isBook);
    bookCoverStored.replaceChildren();
    bookCoverEmbedded.replaceChildren();
    bookCoverFolder.replaceChildren();
    bookCoverUrl.value = "";
    bookCoverStatus.textContent = "Loading cover choices…";
    bookCoverDialog.showModal();
    try {
      const params = new URLSearchParams({ id: itemId });
      const response = await fetch(`/web/audiobook-cover/options?${params}`, { cache: "no-store" });
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(payload.error || "Could not load cover choices.");
      addCoverChoices(bookCoverStored, payload.stored || [], "stored");
      if (payload.embedded) {
        addCoverChoices(
          bookCoverEmbedded,
          [{ url: payload.embeddedUrl, label: "Embedded cover", resolution: payload.embeddedResolution }],
          "embedded",
        );
      }
      addCoverChoices(bookCoverFolder, payload.folder || [], "folder");
      const hasChoices =
        bookCoverStored.children.length || bookCoverEmbedded.children.length || bookCoverFolder.children.length;
      bookCoverStatus.textContent = hasChoices
        ? "Choose a cover source, load a URL, or upload an image."
        : "No images found. Load a URL or upload an image.";
    } catch (error) {
      bookCoverStatus.textContent = error.message || "Could not load cover choices.";
    }
  };
  const saveBookCoverUrl = async () => {
    const url = bookCoverUrl.value.trim();
    if (!url) {
      bookCoverStatus.textContent = "Enter an image URL.";
      return;
    }
    bookCoverUrlUse.disabled = true;
    bookCoverStatus.textContent = "Downloading cover…";
    try {
      const response = await fetch("/web/audiobook-cover/url", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          id: bookCoverDialog.dataset.itemId,
          url,
        }),
      });
      if (!response.ok) throw new Error("Could not download that cover.");
      finishCoverSave();
    } catch (error) {
      bookCoverStatus.textContent = error.message || "Could not download that cover.";
    } finally {
      bookCoverUrlUse.disabled = false;
    }
  };
  const uploadBookCover = async (file) => {
    if (!file) return;
    bookCoverStatus.textContent = "Saving cover…";
    try {
      const response = await fetch(
        `/web/audiobook-cover?id=${encodeURIComponent(bookCoverDialog.dataset.itemId)}`,
        {
          method: "POST",
          headers: { "content-type": file.type || "application/octet-stream" },
          body: await file.arrayBuffer(),
        },
      );
      if (!response.ok) throw new Error("Could not save that cover.");
      finishCoverSave();
    } catch (error) {
      bookCoverStatus.textContent = error.message || "Could not save that cover.";
    }
  };
  bindCardAction(bookCoverUrlUse, "click", saveBookCoverUrl);
  bindCardAction(bookCoverUrl, "keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      saveBookCoverUrl();
    }
  });
  bindCardAction(bookCoverUpload, "click", () => bookCoverUploadInput?.click());
  bindCardAction(bookCoverUploadInput, "change", () => uploadBookCover(bookCoverUploadInput.files?.[0]));
  bindCardAction(document.querySelector(".book-cover-close"), "click", () => bookCoverDialog.close());
  bindCardAction(bookCoverDialog, "click", (event) => {
    if (event.target === bookCoverDialog) bookCoverDialog.close();
  });
  bindCardAction(bookCoverDialog, "keydown", (event) => {
    if (event.key === "Escape") bookCoverDialog.close();
  });

  bindCardAction(document, "click", async (event) => {
    const menu = event.target.closest(".media-card-menu");
    if (menu && event.target.closest("summary")) {
      document.querySelectorAll(".media-card-menu[open]").forEach((openMenu) => {
        if (openMenu !== menu) openMenu.removeAttribute("open");
      });
    } else if (!menu) {
      document.querySelectorAll(".media-card-menu[open]").forEach((openMenu) => openMenu.removeAttribute("open"));
    }
    const button = event.target.closest("[data-watch-action]");
    const setCoverButton = event.target.closest("[data-set-cover]");
    const bookMatchButton = event.target.closest("[data-book-match]");
    const ebookMatchButton = event.target.closest("[data-ebook-match]");
    const fixMatchButton = event.target.closest("[data-fix-match]");
    const refreshMetadataButton = event.target.closest("[data-refresh-metadata]");
    if (setCoverButton) {
      event.preventDefault();
      document.querySelectorAll(".media-card-menu[open]").forEach((openMenu) => openMenu.removeAttribute("open"));
      openBookCoverDialog(setCoverButton);
      return;
    }
    if (refreshMetadataButton) {
      event.preventDefault();
      const originalLabel = refreshMetadataButton.textContent;
      refreshMetadataButton.disabled = true;
      refreshMetadataButton.textContent = "Refreshing…";
      try {
        const response = await fetch(
          `/settings/libraries/${refreshMetadataButton.dataset.library}/scan?path=${encodeURIComponent(refreshMetadataButton.dataset.path)}&refresh=true`,
          { method: "POST", redirect: "follow" },
        );
        const resultUrl = new URL(response.url);
        const error = resultUrl.searchParams.get("error");
        if (!response.ok || error) throw new Error(error || "Could not refresh metadata.");
        if (window.__mplexRefresh) window.__mplexRefresh();
      } catch (error) {
        refreshMetadataButton.disabled = false;
        refreshMetadataButton.textContent = originalLabel;
        menuStatus(refreshMetadataButton, error.message || "Could not refresh metadata. Try again.");
      }
      return;
    }

    if (bookMatchButton || ebookMatchButton || fixMatchButton) {
      event.preventDefault();
      const fixMatchHeading = document.querySelector("#tv-fix-match-heading");
      const fixMatchDescription = document.querySelector("#tv-fix-match-show");
      if (
        !fixMatchDialog ||
        !fixMatchQuery ||
        !fixMatchSearchButton ||
        !fixMatchStatus ||
        !fixMatchResults ||
        !fixMatchHeading ||
        !fixMatchDescription
      ) {
        return;
      }
      document.querySelectorAll(".media-card-menu[open]").forEach((openMenu) => openMenu.removeAttribute("open"));
      const trigger = bookMatchButton || ebookMatchButton || fixMatchButton;
      if (!trigger) return;
      const card = trigger.closest(".media-card");
      const detail = trigger.closest(".audiobook-detail, .overview-page");
      const scope = card || detail;
      const title =
        card?.querySelector(".media-card-title")?.textContent.trim() ||
        // The audiobook detail page's h1 is an "Author - Title" page heading;
        // the article's data-title is the clean title the match search wants.
        detail?.dataset.title?.trim() ||
        document.querySelector("main h1")?.textContent.trim() ||
        "Media item";
      const isAudiobook = Boolean(bookMatchButton);
      const isEbook = Boolean(ebookMatchButton);
      const isBook = isAudiobook || isEbook;
      fixMatchDialog.dataset.kind = isBook ? "book" : "tv";
      if (fixMatchProvider) {
        fixMatchProvider.hidden = !isBook;
        fixMatchProvider.value = isEbook ? "google" : "audible";
      }
      if (fixMatchAuthor) {
        fixMatchAuthor.hidden = !isBook;
        const cardAuthor = card?.querySelector(".media-card-subtitle")?.textContent.trim() || "";
        const detailAuthor = detail?.dataset.author?.trim() || "";
        const overviewAuthor =
          detail?.querySelector(".overview-author")?.textContent.trim().replace(/^by\s+/i, "") || "";
        const detectedAuthor =
          cardAuthor && cardAuthor.toLowerCase() !== "unknown" ? cardAuthor : detailAuthor || overviewAuthor;
        fixMatchAuthor.value = isBook ? detectedAuthor : "";
      }
      if (fixMatchKeepCoverWrap) fixMatchKeepCoverWrap.hidden = !isBook;
      fixMatchHeading.textContent = isEbook ? "Match Book" : isAudiobook ? "Match Audiobook" : "Fix Match";
      fixMatchQuery.setAttribute(
        "aria-label",
        isEbook ? "Search books" : isAudiobook ? "Search Audible audiobooks" : "Search movies and TV shows",
      );
      fixMatchDialog.dataset.library = scope?.dataset.library || trigger.dataset.library || "";
      fixMatchDialog.dataset.folder = scope?.dataset.folder || "0";
      fixMatchDialog.dataset.itemId = card?.dataset.itemId || detail?.dataset.itemId || trigger.dataset.itemId || "";
      fixMatchDialog.dataset.path = isBook
        ? card?.dataset.mediaPath || detail?.dataset.path || trigger.dataset.path || ""
        : trigger.dataset.path || detail?.dataset.path || card?.dataset.mediaPath || "";
      fixMatchDescription.textContent = isEbook
        ? `Search Google Books for ${title}.`
        : isAudiobook
          ? `Search Audible for ${title}.`
          : `Search for the correct match for ${title}.`;
      fixMatchQuery.value = title;
      fixMatchStatus.textContent = "";
      fixMatchResults.replaceChildren();
      fixMatchDialog.showModal();
      fixMatchStatus.textContent = "Review the title, then click Search to look for a match.";
      return;
    }
    if (!button || button.disabled) return;
    event.preventDefault();
    button.disabled = true;
    const card = button.closest(".media-card");
    const { watchAction: action } = button.dataset;
    const itemId = button.dataset.itemId || card?.dataset.itemId;
    const watchScope = button.dataset.watchScope || card?.dataset.watchScope;
    const watchKey = button.dataset.watchKey || card?.dataset.watchKey;
    const showFailure = () => {
      menuStatus(button, "Could not update watch status. Try again.");
    };
    try {
      const response = await fetch("/web/watch-action", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          action,
          id: itemId,
          scope: watchScope,
        }),
      });
      if (!response.ok) {
        button.disabled = false;
        showFailure();
        return;
      }
      button.closest(".media-card-menu")?.querySelector(".media-card-menu-status")?.remove();
      button.closest("details")?.removeAttribute("open");
      const matchesItem = (item) =>
        watchScope === "show"
          ? item.dataset.watchKey === watchKey
          : item.dataset.itemId === itemId;
      const isBookScope =
        watchScope === "audiobook" || watchScope === "book" || watchScope === "ebook";
      if (action === "unwatched" || action === "watched") {
        const percentValue = action === "watched" ? "100" : "0";
        document.querySelectorAll(".media-card").forEach((item) => {
          if (!matchesItem(item)) return;
          const progress = item.querySelector('[role="progressbar"]');
          const fill = progress?.querySelector("span");
          const percent = item.querySelector(".media-card-percent");
          progress?.setAttribute("aria-valuenow", percentValue);
          if (fill) fill.style.width = `${percentValue}%`;
          if (percent) percent.textContent = `${percentValue}%`;
          const badge = item.querySelector(".media-card-unwatched");
          if (item.classList.contains("media-card-book")) {
            if (action === "watched") {
              if (badge) {
                badge.textContent = "✓";
                badge.setAttribute("aria-label", "Read");
              } else {
                const created = document.createElement("span");
                created.className = "media-card-unwatched";
                created.setAttribute("aria-label", "Read");
                created.style.cssText = "position:absolute;right:0;top:0;z-index:2;min-width:1.5rem;padding:.2rem .4rem;border-radius:0 0 0 .35rem;color:#fff;background:rgba(17,24,39,.8);font-size:.85rem;font-weight:700;line-height:1;text-align:center";
                created.textContent = "✓";
                item.querySelector(".media-card-artwork")?.append(created);
              }
            } else {
              badge?.remove();
            }
          }
          // A finished item leaves every continue shelf; an unread book (or
          // audiobook) leaves Continue Reading/Listening just the same.
          if (item.closest(".shelf") && (action === "watched" || isBookScope)) item.remove();
        });
      } else if (action === "remove_from_continue") {
        document.querySelectorAll(".shelf .media-card").forEach((item) => {
          if (matchesItem(item)) item.remove();
        });
      }
      document.querySelectorAll(".section.shelf").forEach((section) => {
        const track = section.querySelector(".shelf-track");
        if (!track || track.querySelector(".media-card")) return;
        const message = SHELF_EMPTY_MESSAGES[section.id];
        if (!message || section.querySelector(".empty-state")) return;
        const empty = document.createElement("p");
        empty.className = "note empty-state";
        empty.textContent = message;
        section.append(empty);
      });
      if (action === "watched" && window.__mplexRefresh) window.__mplexRefresh();
    } catch (_) {
      button.disabled = false;
      showFailure();
    }
  });

  const addMediaInfoRow = (parent, key, item) => {
    if (item && typeof item === "object" && !Array.isArray(item) && typeof item.Path === "string") {
      const row = document.createElement("div");
      row.className = "info-row";
      const label = document.createElement("span");
      label.className = "info-key";
      label.textContent = (key || "Path").replaceAll("_", " ");
      const value = document.createElement("span");
      value.className = "info-value";
      const full = String(item.Path ?? "");
      const relative = typeof item.Relative === "string" ? item.Relative : "";
      const offset = relative && full.endsWith(relative) ? full.length - relative.length : -1;
      if (offset >= 0) {
        value.append(document.createTextNode(full.slice(0, offset)));
        const highlighted = document.createElement("span");
        highlighted.className = "info-path-relative";
        highlighted.textContent = full.slice(offset);
        value.append(highlighted);
      } else {
        value.textContent = full;
      }
      row.append(label, value);
      parent.append(row);
      Object.entries(item).forEach(([childKey, childValue]) => {
        if (childKey !== "Path" && childKey !== "Relative")
          addMediaInfoRow(parent, key ? `${key} / ${childKey}` : childKey, childValue);
      });
      return;
    }
    if (item && typeof item === "object") {
      if (Array.isArray(item)) item.forEach((entry, index) => addMediaInfoRow(parent, `${key} ${index + 1}`, entry));
      else
        Object.entries(item).forEach(([childKey, childValue]) =>
          addMediaInfoRow(parent, key ? `${key} / ${childKey}` : childKey, childValue),
        );
      return;
    }
    const row = document.createElement("div");
    row.className = "info-row";
    const label = document.createElement("span");
    label.className = "info-key";
    label.textContent = key.replaceAll("_", " ");
    const value = document.createElement("span");
    value.className = "info-value";
    value.textContent = String(item ?? "");
    row.append(label, value);
    parent.append(row);
  };
  const formatMarkerTime = (value) => {
    const seconds = Math.max(0, Math.round(Number(value) / 1000));
    return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
  };
  const renderMediaInfoChapters = (parent, chapters) => {
    const details = document.createElement("details");
    details.className = "info-chapters";
    details.id = "media-info-chapters";
    const summary = document.createElement("summary");
    summary.id = "media-info-chapters-summary";
    summary.textContent = `Chapters (${chapters.length})`;
    details.append(summary);
    chapters.forEach((chapter, index) => {
      const row = document.createElement("div");
      row.className = "info-row";
      row.id = `media-info-chapter-${index}`;
      const label = document.createElement("span");
      label.className = "info-key";
      label.textContent = chapter.Start || "";
      const content = document.createElement("span");
      content.className = "info-value";
      content.textContent = chapter.Title || `Chapter ${index + 1}`;
      row.append(label, content);
      details.append(row);
    });
    parent.append(details);
  };
  const renderMarkerInfo = (parent, button) => {
    let markers = [];
    try {
      markers = JSON.parse(button.dataset.skipMarkers || "[]");
    } catch (_) {
      markers = [];
    }
    if (!Array.isArray(markers) || markers.length === 0) {
      addMediaInfoRow(parent, "Markers", "None detected");
      return;
    }
    markers.forEach((marker) => {
      const kind =
        marker && (marker.type === "credits" || marker.type === "credit")
          ? "Credits"
          : "Introduction";
      const source =
        marker?.source === "introdb"
          ? "Downloaded from TheIntroDB"
          : marker?.source === "user"
            ? "Manual"
            : marker?.source === "detected"
              ? "Generated locally"
              : "";
      const timing = `${formatMarkerTime(marker.startTimeOffset)}–${formatMarkerTime(marker.endTimeOffset)}`;
      addMediaInfoRow(parent, kind, source ? `${timing} · ${source}` : timing);
    });
  };
  // The renderer for every media information payload: nested objects flatten
  // into rows, a `Chapters` array becomes a collapsible section, and video
  // watch pages put their skip markers first (near the top, before the file
  // details) via data-skip-markers. Mirrors the server-side media_card_action_script implementation.
  const renderMediaInfoValue = (parent, value) => {
    if (value && typeof value === "object" && Array.isArray(value.Chapters)) {
      const { Chapters, ...rest } = value;
      addMediaInfoRow(parent, "", rest);
      renderMediaInfoChapters(parent, Chapters);
    } else {
      addMediaInfoRow(parent, "", value);
    }
  };
  const renderMediaInfoMap = (parent, button, photoViewer = false, mapValue = null) => {
    let map = mapValue;
    if (!map) {
      try {
        map = JSON.parse(button.dataset.map || "null");
      } catch (_) {
        return;
      }
    }
    if (!map || map.latitude == null || map.longitude == null) return;
    const latitude = Number(map.latitude);
    const longitude = Number(map.longitude);
    if (!Number.isFinite(latitude) || !Number.isFinite(longitude)) return;
    const element = document.createElement("div");
    element.className = "photo-map";
    element.id = photoViewer ? "photo-view-map" : "media-info-map";
    const title = document.createElement("div");
    title.className = "photo-map-title";
    title.id = photoViewer ? "photo-view-map-title" : "media-info-map-title";
    title.textContent = "Taken here";
    const frame = document.createElement("iframe");
    frame.id = photoViewer ? "photo-view-map-frame" : "media-info-map-frame";
    frame.title = "Photo location";
    frame.loading = "lazy";
    frame.referrerPolicy = "no-referrer-when-downgrade";
    frame.src = `https://www.google.com/maps?q=${latitude},${longitude}&z=15&output=embed`;
    element.append(title, frame);
    if (!photoViewer) {
      parent.append(element);
      return;
    }
    const section = document.createElement("section");
    section.className = "photo-view-info-section photo-map-section";
    section.id = "photo-view-map-section";
    const heading = document.createElement("h2");
    heading.id = "photo-view-map-heading";
    heading.textContent = "Map";
    section.setAttribute("aria-labelledby", heading.id);
    section.append(heading, element);
    parent.append(section);
  };
  const parsePhotoRows = (value) => {
    try {
      const rows = JSON.parse(value || "[]");
      return Array.isArray(rows) ? rows : [];
    } catch (_) {
      return [];
    }
  };
  const appendPhotoExifRows = (parent, rows, id = "", rowIdPrefix = "photo-exif-row") => {
    const exif = document.createElement("dl");
    exif.className = "photo-exif";
    if (id) exif.id = id;
    for (const [index, row] of rows.entries()) {
      const rowElement = document.createElement("div");
      rowElement.className = "photo-exif-row";
      rowElement.id = row.id || `${rowIdPrefix}-${index}`;
      const term = document.createElement("dt");
      term.textContent = row.label || "";
      const description = document.createElement("dd");
      description.textContent = row.value || "";
      rowElement.append(term, description);
      exif.append(rowElement);
    }
    parent.append(exif);
  };
  const appendMediaInfoFiles = (parent, files, idPrefix = "media-info", relativePath = "") => {
    if (!Array.isArray(files) || files.length === 0) return;
    const fileSection = parent.id === "photo-view-info-file"
      ? parent
      : parent.querySelector("#photo-view-info-file");
    if (!fileSection || fileSection.querySelector(".media-info-file-list")) return;
    const list = document.createElement("div");
    list.className = "media-info-file-list";
    list.id = `${idPrefix}-file-list`;
    for (const [index, file] of files.entries()) {
      const row = document.createElement("div");
      row.className = "media-info-file-row";
      row.id = `${idPrefix}-file-${index}`;
      const label = document.createElement("span");
      label.className = "media-info-file-label";
      label.id = `${idPrefix}-file-label-${index}`;
      label.textContent = `File ${index + 1}`;
      const path = document.createElement("code");
      path.className = "media-info-file-path";
      path.id = `${idPrefix}-file-path-${index}`;
      path.textContent = file.Relative || (index === 0 ? relativePath : "") || file.Path || "";
      if (file.Path) path.title = file.Path;
      row.append(label, path);
      list.append(row);
    }
    fileSection.append(list);
  };
  const appendMediaInfoCollapsible = (parent, id, title, className = "") => {
    const section = document.createElement("details");
    section.className = `media-info-collapsible ${className}`.trim();
    section.id = id;
    const summary = document.createElement("summary");
    summary.id = `${id}-summary`;
    summary.textContent = title;
    const content = document.createElement("div");
    content.className = "media-info-collapsible-content";
    content.id = `${id}-content`;
    section.append(summary, content);
    parent.append(section);
    return content;
  };
  const appendMediaInfoTechnical = (parent, technical) => {
    if (!technical || typeof technical !== "object" || !Object.keys(technical).length) return;
    const content = appendMediaInfoCollapsible(
      parent,
      "media-info-technical",
      "Technical details",
      "media-info-technical",
    );
    const general = {};
    const groups = [];
    for (const [key, value] of Object.entries(technical)) {
      if (["Video tracks", "Audio tracks", "Subtitle tracks", "Chapters"].includes(key)) {
        groups.push([key, value]);
      } else {
        general[key] = value;
      }
    }
    const generalRows = [];
    appendMediaInfoObjectRows(generalRows, general);
    if (generalRows.length) {
      appendPhotoExifRows(
        content,
        generalRows,
        "media-info-general-rows",
        "media-info-general-row",
      );
    }
    for (const [label, entries] of groups) {
      const groupId = label.toLowerCase().replace(/[^a-z0-9]+/g, "-");
      if (label === "Chapters") {
        if (Array.isArray(entries) && entries.length) renderMediaInfoChapters(content, entries);
        continue;
      }
      if (!Array.isArray(entries) || entries.length === 0) continue;
      const group = document.createElement("section");
      group.className = "media-info-track-group";
      group.id = `media-info-${groupId}-group`;
      const heading = document.createElement("h3");
      heading.id = `media-info-${groupId}-heading`;
      heading.textContent = label;
      group.append(heading);
      entries.forEach((entry, index) => {
        const track = document.createElement("details");
        track.className = "media-info-track";
        track.id = `media-info-${groupId}-track-${index}`;
        const summary = document.createElement("summary");
        summary.id = `media-info-${groupId}-track-summary-${index}`;
        summary.textContent = `Track ${index + 1}${entry?.Format ? ` · ${entry.Format}` : ""}`;
        const rows = [];
        appendMediaInfoObjectRows(rows, entry);
        track.append(summary);
        if (rows.length) {
          appendPhotoExifRows(
            track,
            rows,
            `media-info-${groupId}-rows-${index}`,
            `media-info-${groupId}-row-${index}`,
          );
        }
        group.append(track);
      });
      content.append(group);
    }
  };
  const renderPhotoViewerRail = (parent, button, data = null) => {
    const chips = data?.chips ?? parsePhotoRows(button.dataset.photoChips);
    const details = data?.details ?? parsePhotoRows(button.dataset.photoExif);
    const fileSection = document.createElement("section");
    fileSection.className = "photo-view-info-section";
    fileSection.id = "photo-view-info-file";
    const fileTitle = document.createElement("h2");
    fileTitle.id = "photo-view-info-file-heading";
    fileTitle.textContent = "File";
    const chipsRow = document.createElement("div");
    chipsRow.className = "photo-view-info-chips";
    chipsRow.id = "photo-view-info-chips";
    for (const chip of chips) {
      const chipElement = document.createElement("span");
      chipElement.id = chip.id;
      chipElement.className = "meta-chip tabular-nums";
      chipElement.textContent = chip.text || "";
      chipsRow.append(chipElement);
    }
    fileSection.append(fileTitle, chipsRow);
    appendMediaInfoFiles(
      fileSection,
      data?.files,
      data ? "media-info" : "photo-view",
      data?.relativePath || "",
    );
    parent.append(fileSection);

    const detailsSection = document.createElement("section");
    detailsSection.className = "photo-view-info-section";
    detailsSection.id = "photo-view-info-details";
    const detailsHeading = document.createElement("h2");
    detailsHeading.id = "photo-view-info-details-heading";
    detailsHeading.textContent = "Details";
    detailsSection.append(detailsHeading);
    appendPhotoExifRows(detailsSection, details, "photo-exif");
    parent.append(detailsSection);

    // The map belongs to the original rail, before any additional EXIF rows.
    renderMediaInfoMap(parent, button, true, data?.map);
  };
  const formatMediaInfoSize = (bytes) => {
    let value = Number(bytes);
    if (!Number.isFinite(value) || value < 0) return "";
    const units = ["B", "KB", "MB", "GB", "TB"];
    let unit = 0;
    while (value >= 1024 && unit < units.length - 1) {
      value /= 1024;
      unit += 1;
    }
    const formatted = unit === 0 || value >= 10 ? Math.round(value) : value.toFixed(1);
    return `${formatted} ${units[unit]}`;
  };
  const appendMediaInfoObjectRows = (rows, value, prefix = "") => {
    if (!value || typeof value !== "object") return;
    for (const [key, item] of Object.entries(value)) {
      const label = prefix ? `${prefix} / ${key}` : key;
      if (Array.isArray(item)) {
        item.forEach((entry, index) => {
          const entryLabel = `${label} ${index + 1}`;
          if (entry && typeof entry === "object") {
            appendMediaInfoObjectRows(rows, entry, entryLabel);
          } else {
            rows.push({ label: entryLabel, value: String(entry ?? "") });
          }
        });
      } else if (item && typeof item === "object") {
        appendMediaInfoObjectRows(rows, item, label);
      } else {
        rows.push({ label, value: String(item ?? "") });
      }
    }
  };
  const mediaInfoMarkerRows = (button) => {
    let markers = [];
    try {
      markers = JSON.parse(button.dataset.skipMarkers || "[]");
    } catch (_) {}
    if (!Array.isArray(markers) || markers.length === 0) {
      return [{ label: "Markers", value: "None detected" }];
    }
    return markers.map((marker) => {
      const kind = marker?.type === "credits" || marker?.type === "credit" ? "Credits" : "Introduction";
      const timing = `${formatMarkerTime(marker?.startTimeOffset)}–${formatMarkerTime(marker?.endTimeOffset)}`;
      const source = marker?.source === "introdb"
        ? "Downloaded from TheIntroDB"
        : marker?.source === "user"
          ? "Manual"
          : marker?.source === "detected"
            ? "Generated locally"
            : "";
      return { label: kind, value: `${timing}${source ? ` · ${source}` : ""}` };
    });
  };
  const mediaInfoRailData = (value, button) => {
    const chips = [];
    const files = Array.isArray(value.Files) ? value.Files : [];
    for (const [index, file] of files.entries()) {
      const format = file.Format || file.Container;
      if (format) {
        chips.push({ id: `media-info-file-format-${index}`, text: String(format).toUpperCase() });
      }
      if (file.Size != null) {
        chips.push({ id: `media-info-file-size-${index}`, text: formatMediaInfoSize(file.Size) });
      }
    }
    const details = [];
    const addDetail = (label, value) => {
      if (value !== null && value !== undefined && String(value) !== "") {
        details.push({ label, value: String(value) });
      }
    };
    for (const key of ["Title", "Author", "Library"]) addDetail(key, value[key]);
    const photo = value.Photo || {};
    for (const key of [
      "Camera",
      "Lens",
      "Taken",
      "Dimensions",
      "Aperture",
      "Shutter",
      "ISO",
      "Focal length",
    ]) {
      addDetail(key, photo[key]);
    }
    const location = value.Location || {};
    for (const key of ["Position", "Altitude"]) addDetail(key, location[key]);
    const technical = value.Technical || {};
    for (const key of [
      "Duration",
      "Resolution",
      "Video codec",
      "Audio codec",
      "Audio bitrate",
      "Container",
      "Size",
      "Frame rate",
      "Channels",
      "Channel layout",
      "Sample rate",
    ]) {
      addDetail(key, technical[key]);
    }
    details.push(...mediaInfoMarkerRows(button));
    return { chips, details, files, relativePath: value.Relative || "", map: value.Map || null };
  };
  const appendAdditionalPhotoInfo = (parent, value, button, existingRows = []) => {
    appendMediaInfoFiles(
      parent,
      value.Files,
      button.dataset.photoExif !== undefined ? "photo-view" : "media-info",
      value.Relative || "",
    );
    const existingLabels = new Set([
      ...parsePhotoRows(button.dataset.photoExif).map((row) => row.label),
      ...existingRows.map((row) => row.label),
    ]);
    const rows = [];
    const appendRow = (row) => {
      if (existingLabels.has(row.label)) return;
      existingLabels.add(row.label);
      rows.push(row);
    };
    for (const [label, item] of Object.entries(value?.Photo || {})) {
      appendRow({ label, value: String(item ?? "") });
    }
    for (const [label, item] of Object.entries(value?.Location || {})) {
      appendRow({ label, value: String(item ?? "") });
    }
    if (rows.length) {
      const content = appendMediaInfoCollapsible(
        parent,
        "media-info-exif",
        "Additional EXIF & location",
        "media-info-additional-exif",
      );
      appendPhotoExifRows(
        content,
        rows,
        "media-info-exif-list",
        "media-info-exif-row",
      );
    }
    appendMediaInfoTechnical(parent, value?.Technical);
  };
  const appendPhotoInfoError = (parent) => {
    const section = document.createElement("section");
    section.className = "photo-view-info-section media-info-additional-exif";
    const heading = document.createElement("h2");
    heading.textContent = "Additional EXIF";
    const row = document.createElement("div");
    row.className = "photo-exif-row";
    const description = document.createElement("dd");
    description.textContent = "Media analysis could not be loaded.";
    row.append(description);
    section.append(heading, row);
    parent.append(section);
  };
  const loadMediaInfo = async (button, mediaInfoContent) => {
    const photoViewer = button.dataset.photoExif !== undefined;
    // Photos keep their immediate EXIF rail; every other item type uses the
    // same rail instead of the old flat, side-by-side info rows.
    const mediaInfoRail = button.dataset.mediaInfoRail !== undefined || !photoViewer;
    const railViewer = photoViewer || mediaInfoRail;
    const loadSequence = (mediaInfoLoadSequences.get(mediaInfoContent) || 0) + 1;
    mediaInfoLoadSequences.set(mediaInfoContent, loadSequence);
    const isCurrent = () => mediaInfoLoadSequences.get(mediaInfoContent) === loadSequence;
    mediaInfoContent.replaceChildren();
    const panelHeading = document.getElementById("media-info-panel-heading");
    if (panelHeading) panelHeading.textContent = railViewer ? "Information" : "Media information";
    let loading = null;
    if (photoViewer) {
      // Render the 224610a rail immediately; the map must not depend on the
      // additional technical-information request succeeding.
      renderPhotoViewerRail(mediaInfoContent, button);
    } else if (mediaInfoRail) {
      renderPhotoViewerRail(mediaInfoContent, button, { chips: [], details: [] });
    } else {
      loading = document.createElement("div");
      loading.className = "info-row";
      loading.innerHTML = '<span class="info-key">File information</span><span class="info-value">Loading…</span>';
      mediaInfoContent.append(loading);
    }
    // Watch and photo pages carry the exact /web/info URL (data-info-url);
    // card buttons address the item through their dataset instead.
    const itemId = button.dataset.itemId || button.closest?.(".media-card")?.dataset.itemId;
    const url = button.dataset.infoUrl || (itemId ? `/web/info?id=${encodeURIComponent(itemId)}` : "");
    if (!url) {
      if (railViewer) appendPhotoInfoError(mediaInfoContent);
      else if (loading) loading.querySelector(".info-value").textContent = "This item has no id yet.";
      return;
    }
    let response;
    try {
      response = await fetch(url, { cache: "no-store" });
      if (!isCurrent()) return;
    } catch (_) {
      if (!isCurrent()) return;
      if (railViewer) appendPhotoInfoError(mediaInfoContent);
      else if (loading) loading.querySelector(".info-value").textContent = "Media analysis could not be loaded.";
      return;
    }
    if (!response.ok) {
      if (railViewer) appendPhotoInfoError(mediaInfoContent);
      else if (loading) {
        loading.querySelector(".info-value").textContent =
          "No cached technical analysis found. Run Scan or Force refresh in Settings.";
      }
      return;
    }
    try {
      const value = await response.json();
      if (!isCurrent()) return;
      if (photoViewer) {
        appendAdditionalPhotoInfo(mediaInfoContent, value, button);
      } else if (mediaInfoRail) {
        mediaInfoContent.replaceChildren();
        const railData = mediaInfoRailData(value, button);
        renderPhotoViewerRail(mediaInfoContent, button, railData);
        appendAdditionalPhotoInfo(mediaInfoContent, value, button, railData.details);
      } else {
        mediaInfoContent.replaceChildren();
        // Marker data is the first thing a TV/movie info dialog shows.
        if (button.hasAttribute?.("data-skip-markers")) renderMarkerInfo(mediaInfoContent, button);
        renderMediaInfoValue(mediaInfoContent, value);
        renderMediaInfoMap(mediaInfoContent, button);
      }
    } catch (_) {
      if (!isCurrent()) return;
      if (railViewer) {
        appendPhotoInfoError(mediaInfoContent);
      } else {
        mediaInfoContent.replaceChildren();
        const row = document.createElement("div");
        row.className = "info-row";
        row.innerHTML = '<span class="info-key">File information</span><span class="info-value">Media analysis could not be loaded.</span>';
        mediaInfoContent.append(row);
      }
    }
  };
  mediaInfoPanelLoader = loadMediaInfo;
  bindCardAction(document.getElementById("media-info-panel-close"), "click", closeMediaInfoPanel);
  bindCardAction(document, "keydown", (event) => {
    if (event.key !== "Escape" || document.querySelector("dialog[open]")) return;
    const panel = document.getElementById("media-info-panel");
    if (!panel || panel.hidden) return;
    event.preventDefault();
    event.stopImmediatePropagation();
    closeMediaInfoPanel();
  });
  bindCardAction(document, "click", (event) => {
    const button = event.target.closest?.("[data-media-info]");
    if (!button) return;
    event.preventDefault();
    toggleMediaInfoDialog(button);
  });
}
