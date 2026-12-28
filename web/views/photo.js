// Photo viewer — rendered client-side from GET /api/web/photo?id=<mid>.
//
// The full-size image, EXIF summary, filmstrip, and prev/next navigation follow
// the library's active sort order. Navigation chrome (sidebar and browser back)
// belongs to the page shell: the view carries no back link of its own. The
// server answers this endpoint only for image items; every other `?id=` target
// (watch page, reader, audiobook) 404s and falls back to the in-page HTML path
// until those views migrate.
import { bindCardActions, createBlurUpImage, infoIconSvg, markArtworkLoaded, showShortcutsDialog, toggleMediaInfoDialog } from "./cards.js";

// Filmstrip visibility is a viewer preference too. Keep the module value as a
// session fallback, and restore the saved choice on the next photo or reload.
const PHOTO_FILMSTRIP_STORAGE_KEY = "hb-photo-filmstrip-visible";
let photoFilmstripVisible = true;
try {
  const saved = localStorage.getItem(PHOTO_FILMSTRIP_STORAGE_KEY);
  if (saved !== null) photoFilmstripVisible = saved === "true";
} catch (_) {}

export function getPhotoFilmstripVisible() {
  return photoFilmstripVisible;
}

export function setPhotoFilmstripVisible(visible) {
  photoFilmstripVisible = visible;
  try {
    localStorage.setItem(PHOTO_FILMSTRIP_STORAGE_KEY, String(visible));
  } catch (_) {}
}

const PHOTO_SHORTCUTS = [
  { id: "photo-view-shortcut-navigation", label: "Previous / next", value: "← / → · J / K" },
  { id: "photo-view-shortcut-info", label: "Information", value: "I" },
  { id: "photo-view-shortcut-filmstrip", label: "Filmstrip", value: "S" },
  { id: "photo-view-shortcut-fullscreen", label: "Fullscreen", value: "F" },
  { id: "photo-view-shortcut-back", label: "Back to library", value: "Esc" },
  { id: "photo-view-shortcut-help", label: "Keyboard shortcuts", value: "?" },
];

// One flanking navigation arrow for the photo view stage. Absent (not just
// disabled) at the ends of the sorted list, so the stage never leaves a dead
// gap. The arrow is an ordinary id-only SPA link, never a bespoke navigation
// path: the shared link handler keeps the library context on the URL
// (@rules.harbinger.library_context_nav), so the sidebar never jumps to Home
// while stepping through photos.
export function photoNavArrow(direction, href) {
  if (!href) return null;
  const previous = direction === "prev";
  const link = document.createElement("a");
  link.className = "photo-view-arrow";
  link.id = previous ? "photo-view-prev" : "photo-view-next";
  link.setAttribute("data-spa-link", "");
  link.href = href;
  const aria = previous ? "Previous in this library" : "Next in this library";
  link.setAttribute("aria-label", aria);
  const keys = previous ? "← / <" : "→ / >";
  link.title = `${aria} (${keys})`;
  link.textContent = previous ? "‹" : "›";
  return link;
}

// The photo viewer's back link returns to the same library context. The
// image-library video view reuses this helper so its full-screen shell keeps
// the same navigation behavior.
export function photoBackLink(libraryId, mediaId) {
  const backLink = document.createElement("a");
  backLink.id = "photo-view-back";
  backLink.className = "icon-btn photo-view-back";
  const libraryHref = libraryId === null || libraryId === undefined ? "/" : `/?library=${encodeURIComponent(libraryId)}`;
  backLink.href = mediaId
    ? `${libraryHref}${libraryHref.includes("?") ? "&" : "?"}focus=${encodeURIComponent(mediaId)}`
    : libraryHref;
  backLink.setAttribute("data-spa-link", "");
  backLink.setAttribute("aria-label", "Back to library");
  backLink.title = "Back to library";
  backLink.innerHTML = '←<span class="kbd-hint" id="photo-view-back-esc" aria-hidden="true">ESC</span>';
  return backLink;
}

export function photoToolbarButton(id, label, shortcut, pressed = false) {
  const button = document.createElement("button");
  button.type = "button";
  button.id = id;
  button.className = "btn-pill";
  button.title = `${label} (${shortcut})`;
  button.setAttribute("aria-label", `${label} (${shortcut})`);
  if (pressed) button.setAttribute("aria-pressed", "false");
  const text = document.createElement("span");
  text.id = `${id}-label`;
  text.textContent = label;
  const key = document.createElement("span");
  key.id = `${id}-shortcut`;
  key.className = "kbd-hint";
  key.setAttribute("aria-hidden", "true");
  key.textContent = shortcut;
  button.append(text, key);
  return button;
}

export function photoDownloadLink(photoUrl, title, kind = "photo") {
  const downloadLink = document.createElement("a");
  downloadLink.id = "photo-view-download";
  downloadLink.className = "icon-btn";
  downloadLink.href = photoUrl || "";
  downloadLink.setAttribute("download", title || "");
  downloadLink.setAttribute("aria-label", `Download ${kind}`);
  downloadLink.title = `Download ${kind}`;
  downloadLink.innerHTML =
    '<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M5 21h14"/></svg>';
  return downloadLink;
}

export function renderPhotoFilmstrip(filmstripItems) {
  const filmstrip = document.createElement("nav");
  filmstrip.className = "photo-view-filmstrip";
  filmstrip.id = "photo-view-filmstrip";
  filmstrip.setAttribute("aria-label", "Photo strip");
  for (const item of filmstripItems) {
    const itemId = item.id || item.mediaId || "";
    const link = document.createElement("a");
    link.className = "photo-view-thumb";
    link.id = `photo-view-thumb-${itemId}`;
    link.href = item.href || `/?id=${encodeURIComponent(itemId)}`;
    link.setAttribute("data-spa-link", "");
    link.title = item.title || "";
    link.setAttribute("aria-label", item.title || `Open ${itemId}`);
    if (item.active) {
      link.classList.add("active");
      link.setAttribute("aria-current", "true");
    }
    const thumb = createBlurUpImage({
      id: `photo-view-thumb-image-${itemId}`,
      src: item.thumbUrl || "",
      alt: "",
      aspectRatio: "1 / 1",
      lazy: true,
      className: "photo-view-thumb-blur-up",
    });
    link.append(thumb);
    if (item.video) {
      const badge = document.createElement("span");
      badge.className = "photo-view-thumb-video";
      badge.id = `photo-view-thumb-video-${itemId}`;
      badge.setAttribute("aria-label", "Video");
      badge.textContent = "▶";
      link.append(badge);
    }
    filmstrip.append(link);
  }
  filmstrip.hidden = filmstripItems.length === 0;
  return filmstrip;
}

const PHOTO_FILMSTRIP_ANIMATION_MS = 250;
const photoFilmstripTimers = new WeakMap();
const photoFilmstripInitialized = new WeakSet();

export function syncPhotoFilmstrip(view, filmstrip, stripButton, visible) {
  const firstSync = !photoFilmstripInitialized.has(filmstrip);
  photoFilmstripInitialized.add(filmstrip);
  const previousTimer = photoFilmstripTimers.get(filmstrip);
  if (previousTimer) clearTimeout(previousTimer);
  filmstrip.classList.remove("is-open", "is-closing");
  stripButton.setAttribute("aria-pressed", String(visible));

  if (visible) {
    view.classList.add("is-filmstrip-visible");
    filmstrip.hidden = false;
    filmstrip.classList.add("is-open");
    return;
  }

  if (firstSync) {
    view.classList.remove("is-filmstrip-visible");
    filmstrip.hidden = true;
    return;
  }

  // Keep the stage compact while the strip slides down, then release it.
  filmstrip.classList.add("is-closing");
  filmstrip.hidden = true;
  const timer = setTimeout(() => {
    view.classList.remove("is-filmstrip-visible");
    filmstrip.classList.remove("is-closing");
    photoFilmstripTimers.delete(filmstrip);
  }, PHOTO_FILMSTRIP_ANIMATION_MS);
  photoFilmstripTimers.set(filmstrip, timer);
}

export function clearPhotoFilmstripAnimation(view) {
  const filmstrip = view.querySelector("#photo-view-filmstrip");
  if (!filmstrip) return;
  const timer = photoFilmstripTimers.get(filmstrip);
  if (timer) clearTimeout(timer);
  photoFilmstripTimers.delete(filmstrip);
  filmstrip.classList.remove("is-open", "is-closing");
}

const PHOTO_PRELOAD_AHEAD = 3;
const PHOTO_PRELOAD_CACHE_LIMIT = 24;
let adjacentPhotoPreloads = [];
const photoPreloadCache = new Map();

export function preloadAdjacentPhotos(filmstripItems, currentId, nextHref, prevHref) {
  adjacentPhotoPreloads = [];
  const currentIndex = filmstripItems.findIndex(
    (item) => (item.id || item.mediaId) === currentId || item.active,
  );
  const previousItem = currentIndex > 0
    ? filmstripItems[currentIndex - 1]
    : filmstripItems.find((item) => item.href === prevHref);
  const nextStart = currentIndex >= 0
    ? currentIndex + 1
    : filmstripItems.findIndex((item) => item.href === nextHref);
  const nextItems = nextStart >= 0
    ? filmstripItems.slice(nextStart, nextStart + PHOTO_PRELOAD_AHEAD)
    : [];
  const seen = new Set(currentId ? [currentId] : []);
  for (const item of [previousItem, ...nextItems]) {
    const id = item?.id || item?.mediaId;
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const url = item.video
      ? `/api/artwork/media/${encodeURIComponent(id)}/cover?full=1`
      : `/api/artwork/media/${encodeURIComponent(id)}/photo`;
    let preload = photoPreloadCache.get(url);
    if (!preload) {
      preload = new Image();
      preload.decoding = "async";
      const markLoaded = () => markArtworkLoaded(url);
      preload.addEventListener("load", markLoaded, { once: true });
      preload.addEventListener("error", () => photoPreloadCache.delete(url), { once: true });
      preload.src = url;
      photoPreloadCache.set(url, preload);
      if (preload.complete && preload.naturalWidth > 0) markLoaded();
      preload.decode?.().then(markLoaded).catch?.(() => {});
    }
    // Refresh insertion order so the bounded cache retains the active window.
    photoPreloadCache.delete(url);
    photoPreloadCache.set(url, preload);
    if (photoPreloadCache.size > PHOTO_PRELOAD_CACHE_LIMIT) {
      photoPreloadCache.delete(photoPreloadCache.keys().next().value);
    }
    adjacentPhotoPreloads.push(preload);
  }
  return adjacentPhotoPreloads;
}

export function setPhotoControlsVisible(view, visible) {
  view.classList.toggle("controls-hidden", !visible);
  document.body.classList.toggle("photo-controls-visible", visible);
}

// Fullscreen the persistent document element rather than the stage. SPA
// navigation replaces the stage, but the document remains fullscreen while
// moving between photos and image-library videos.
export async function togglePhotoFullscreen() {
  try {
    if (document.fullscreenElement) {
      await document.exitFullscreen?.();
      document.body.classList.remove("photo-fullscreen");
      return;
    }
    const root = document.documentElement;
    if (root.requestFullscreen) await root.requestFullscreen();
    else if (document.body.requestFullscreen) await document.body.requestFullscreen();
    else return;
    document.body.classList.add("photo-fullscreen");
  } catch (_) {}
}

if (!window.__mplexPhotoFullscreenBound) {
  window.__mplexPhotoFullscreenBound = true;
  document.addEventListener("fullscreenchange", () => {
    if (!document.fullscreenElement) document.body.classList.remove("photo-fullscreen");
  });
}

// Pointerenter can be synthesized when scrolling moves content beneath a
// stationary cursor. Track actual coordinates instead, and hide on scroll so
// the viewer chrome only appears for deliberate mouse movement.
const PHOTO_CONTROLS_IDLE_MS = 2500;

export function bindPhotoControlEvents(surface, show, hide) {
  if (!surface) return () => {};
  let lastPointer = null;
  let idleTimer = null;
  const clearIdle = () => {
    if (idleTimer !== null) {
      clearTimeout(idleTimer);
      idleTimer = null;
    }
  };
  const hideControls = () => {
    clearIdle();
    hide();
  };
  const armIdle = () => {
    clearIdle();
    idleTimer = setTimeout(hideControls, PHOTO_CONTROLS_IDLE_MS);
  };
  const reveal = () => {
    show();
    armIdle();
  };
  const onPointerEnter = (event) => {
    // Record the position without revealing the controls; scrolling can fire
    // this event even when the physical pointer has not moved.
    lastPointer = { x: event.clientX, y: event.clientY };
  };
  const onPointerMove = (event) => {
    if (event.pointerType === "touch") return;
    const x = event.clientX;
    const y = event.clientY;
    if (lastPointer && lastPointer.x === x && lastPointer.y === y) return;
    lastPointer = { x, y };
    reveal();
  };
  const onPointerLeave = (event) => {
    if (event.pointerType !== "touch") hideControls();
  };
  const onFocusIn = () => {
    clearIdle();
    show();
  };
  const onFocusOut = () => {
    if (surface.contains(document.activeElement)) return;
    hideControls();
  };
  const onScroll = () => hideControls();
  surface.addEventListener("pointerenter", onPointerEnter);
  surface.addEventListener("pointermove", onPointerMove);
  surface.addEventListener("pointerdown", reveal);
  surface.addEventListener("pointerleave", onPointerLeave);
  surface.addEventListener("touchstart", reveal, { passive: true });
  surface.addEventListener("focusin", onFocusIn);
  surface.addEventListener("focusout", onFocusOut);
  window.addEventListener("scroll", onScroll, { passive: true });
  return () => {
    clearIdle();
    surface.removeEventListener("pointerenter", onPointerEnter);
    surface.removeEventListener("pointermove", onPointerMove);
    surface.removeEventListener("pointerdown", reveal);
    surface.removeEventListener("pointerleave", onPointerLeave);
    surface.removeEventListener("touchstart", reveal);
    surface.removeEventListener("focusin", onFocusIn);
    surface.removeEventListener("focusout", onFocusOut);
    window.removeEventListener("scroll", onScroll);
  };
}

export function bindPhotoViewTransitions(view) {
  const onClick = (event) => {
    if (!(event.target instanceof Element)) return;
    if (event.target.closest("button")) return;
    const link = event.target.closest("a[data-spa-link]");
    if (
      !link ||
      link.id === "photo-view-back" ||
      !document.startViewTransition ||
      !window.__mplexNavigate
    ) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    document.startViewTransition(() => window.__mplexNavigate(link.href));
  };
  view.addEventListener("click", onClick);
  return () => {
    view.removeEventListener("click", onClick);
    clearPhotoFilmstripAnimation(view);
    adjacentPhotoPreloads = [];
  };
}

// Item view: the router resolves a bare `/?id=` URL through /api/web/item,
// which redirects here for image items; the redirect target picks this
// renderer. No probe, and no 404 when the item is another kind.
window.__harbingerRegisterItemView(
  "/api/web/photo",
  async (json, url, root) => {
    root.replaceChildren();
    bindCardActions();

    const photo = json.photo || {};
    const navigation = json.navigation || {};
    const filmstripItems = Array.isArray(json.filmstrip) ? json.filmstrip : [];

    const view = document.createElement("section");
    view.className = "photo-view controls-hidden";
    view.id = "photo-view";
    view.dataset.mediaId = json.item?.mediaId || "";

    const header = document.createElement("header");
    header.className = "photo-view-header";
    header.id = "photo-view-header";
    const heading = document.createElement("div");
    heading.className = "photo-view-heading";
    heading.id = "photo-view-heading";
    const title = document.createElement("h1");
    title.id = "photo-view-title";
    title.textContent = photo.title || "";
    heading.append(title);

    const actions = document.createElement("div");
    actions.className = "photo-view-actions";
    actions.id = "photo-view-actions";
    const stripButton = photoToolbarButton(
      "photo-view-filmstrip-toggle",
      "Filmstrip",
      "S",
      true,
    );
    // The global navbar remains the single search surface. Photo mode fades it
    // in with the other hover controls without taking space from the image
    // (@rules.harbinger.search_media).
    const searchButton = document.createElement("button");
    searchButton.type = "button";
    searchButton.id = "photo-view-search";
    searchButton.className = "icon-btn";
    searchButton.setAttribute("aria-label", "Search all media");
    searchButton.title = "Search all media";
    searchButton.innerHTML =
      '<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-3.5-3.5"/></svg>';
    searchButton.addEventListener("click", () => {
      document.body.classList.add("photo-search-open");
      document.getElementById("global-media-search")?.focus();
    });
    const fullscreenButton = document.createElement("button");
    fullscreenButton.type = "button";
    fullscreenButton.id = "photo-view-fullscreen";
    fullscreenButton.className = "icon-btn";
    fullscreenButton.setAttribute("aria-label", "Fullscreen (F)");
    fullscreenButton.title = "Fullscreen (F)";
    fullscreenButton.innerHTML =
      '<svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8 3H3v5"/><path d="M16 3h5v5"/><path d="M21 16v5h-5"/><path d="M3 16v5h5"/></svg>';
    // Download: the photo artwork route serves the original bytes, and the
    // native `download` attribute saves them under the photo's file name
    // instead of navigating (@rules.harbinger.spa keeps this out of the
    // router — the click handler skips `download` links).
    const downloadLink = photoDownloadLink(photo.photoUrl, photo.title);
    // Photos and videos share the right-side media-info panel. The optional map
    // travels with the button so the shared renderer can preserve GPS context.
    const infoButton = document.createElement("button");
    infoButton.type = "button";
    infoButton.id = "photo-view-info";
    infoButton.className = "icon-btn photo-view-info-button";
    infoButton.dataset.mediaInfo = "";
    infoButton.dataset.infoUrl = photo.infoUrl || `/web/info?id=${encodeURIComponent(json.item?.mediaId || "")}`;
    infoButton.dataset.itemId = json.item?.mediaId || "";
    infoButton.dataset.photoExif = JSON.stringify(photo.exif || []);
    infoButton.dataset.photoChips = JSON.stringify(photo.chips || []);
    if (photo.map) infoButton.dataset.map = JSON.stringify(photo.map);
    infoButton.setAttribute("aria-label", "Photo information (I)");
    infoButton.setAttribute("aria-controls", "media-info-panel");
    infoButton.setAttribute("aria-pressed", "false");
    infoButton.title = "Photo information (I)";
    infoButton.innerHTML = infoIconSvg(17);
    actions.append(searchButton, stripButton, fullscreenButton, downloadLink, infoButton);
    const libraryId = json.library?.id ?? url.searchParams.get("library");
    const backLink = photoBackLink(libraryId, json.item?.mediaId);
    header.append(backLink, heading, actions);

    const layout = document.createElement("div");
    layout.className = "photo-view-layout";
    layout.id = "photo-view-layout";
    const primary = document.createElement("div");
    primary.className = "photo-view-primary";
    primary.id = "photo-view-primary";

    const stageRow = document.createElement("div");
    stageRow.className = "photo-view-stage-row";
    stageRow.id = "photo-view-stage-row";
    const prevLink = photoNavArrow("prev", navigation.prev);
    const stage = document.createElement("figure");
    stage.className = "photo-view-stage";
    stage.id = "photo-view-stage";
    const imageFrame = createBlurUpImage({
      id: "photo-view-media",
      src: photo.photoUrl || "",
      placeholderUrl: photo.placeholderUrl || "",
      alt: photo.title || "",
      width: photo.width || 0,
      height: photo.height || 0,
      lazy: false,
      fit: "contain",
      className: "photo-view-blur-up",
    });
    stage.append(imageFrame);
    // The title and controls float over the media instead of consuming a
    // separate header row, leaving the stage as large as possible.
    stage.append(header);
    const nextLink = photoNavArrow("next", navigation.next);
    if (prevLink) stageRow.append(prevLink);
    stageRow.append(stage);
    if (nextLink) stageRow.append(nextLink);
    primary.append(stageRow);

    const filmstrip = renderPhotoFilmstrip(filmstripItems);
    preloadAdjacentPhotos(filmstripItems, json.item?.mediaId, navigation.next, navigation.prev);
    stripButton.hidden = filmstripItems.length === 0;
    primary.append(filmstrip);
    layout.append(primary);

    view.append(layout);
    root.append(view);
    const cleanupTransitions = bindPhotoViewTransitions(view);

    // Match the movie/TV player: overlays start hidden, appear on actual
    // pointer movement, pointer down, touch, or focus, and disappear on pointer
    // leave or scroll. Listen on the shared primary surface so the arrows and
    // filmstrip do not cause hover flicker.
    const showPhotoControls = () => setPhotoControlsVisible(view, true);
    const hidePhotoControls = () => setPhotoControlsVisible(view, false);
    const cleanupPhotoControls = bindPhotoControlEvents(
      primary,
      showPhotoControls,
      hidePhotoControls,
    );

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

    // Photo view behavior: ‹/› buttons, ←/→ and </> keys move to the
    // neighbors (the grid's sort order), and the toolbar shortcuts match the
    // reference viewer. The cleanup slot keeps one document-level keydown
    // listener at a time across in-page swaps.
    const goto = (link) => {
      setPhotoControlsVisible(view, false);
      link?.click();
    };
    const toggleFullscreen = () => togglePhotoFullscreen();
    fullscreenButton.addEventListener("click", toggleFullscreen);
    const onKey = (event) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const target = event.target;
      const key = event.key.toLowerCase();
      if (key === "escape" && document.querySelector("dialog[open]")) return;
      if (key === "escape" && document.body.classList.contains("photo-search-open")) {
        event.preventDefault();
        document.body.classList.remove("photo-search-open");
        searchButton.focus();
        return;
      }
      if (target instanceof Element && target.closest("input, textarea, select, [contenteditable='true']")) return;
      if (document.querySelector("dialog[open]")) return;
      if (event.key === "?") {
        event.preventDefault();
        showShortcutsDialog(PHOTO_SHORTCUTS);
      } else if (event.key === "ArrowLeft" || event.key === "<" || key === "k") {
        event.preventDefault();
        goto(prevLink);
      } else if (event.key === "ArrowRight" || event.key === ">" || key === "j") {
        event.preventDefault();
        goto(nextLink);
      } else if (key === "i") {
        event.preventDefault();
        toggleMediaInfoDialog(infoButton);
      } else if (key === "s") {
        event.preventDefault();
        toggleStrip();
      } else if (key === "f") {
        event.preventDefault();
        toggleFullscreen();
      } else if (key === "escape") {
        event.preventDefault();
        backLink.click();
      }
    };
    document.addEventListener("keydown", onKey);
    window.__harbingerViewCleanup = () => {
      cleanupTransitions();
      document.removeEventListener("keydown", onKey);
      cleanupPhotoControls();
    };
  },
);
