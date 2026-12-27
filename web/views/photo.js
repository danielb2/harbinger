// Photo viewer — rendered client-side from GET /api/web/photo?id=<mid>.
//
// The full-size image, EXIF summary, filmstrip, and prev/next navigation follow
// the library's active sort order. Navigation chrome (sidebar and browser back)
// belongs to the page shell: the view carries no back link of its own. The
// server answers this endpoint only for image items; every other `?id=` target
// (watch page, reader, audiobook) 404s and falls back to the in-page HTML path
// until those views migrate.
import { createBlurUpImage, infoIconSvg, showShortcutsDialog } from "./cards.js";

// The reference viewer keeps its information rail open while the user moves
// through a library. Persist that choice so SPA navigation and a reload do not
// silently dismiss it. localStorage is optional; the module value still keeps
// the rail open for the current session when storage is unavailable.
const PHOTO_INFO_STORAGE_KEY = "hb-photo-info-open";
let photoInfoOpen = false;
try {
  photoInfoOpen = localStorage.getItem(PHOTO_INFO_STORAGE_KEY) === "true";
} catch (_) {}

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
  { id: "photo-view-shortcut-navigation", label: "Previous / next", value: "← / →" },
  { id: "photo-view-shortcut-info", label: "Information", value: "I" },
  { id: "photo-view-shortcut-filmstrip", label: "Filmstrip", value: "S" },
  { id: "photo-view-shortcut-fullscreen", label: "Fullscreen", value: "F" },
  { id: "photo-view-shortcut-back", label: "Back to library", value: "Esc" },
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
    const thumb = document.createElement("img");
    thumb.id = `photo-view-thumb-image-${itemId}`;
    thumb.src = item.thumbUrl || "";
    thumb.alt = "";
    thumb.loading = "lazy";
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

let adjacentPhotoPreloads = [];

export function preloadAdjacentPhotos(filmstripItems, currentId, nextHref, prevHref) {
  adjacentPhotoPreloads = [];
  const currentIndex = filmstripItems.findIndex(
    (item) => (item.id || item.mediaId) === currentId || item.active,
  );
  const previousItem = currentIndex > 0
    ? filmstripItems[currentIndex - 1]
    : filmstripItems.find((item) => item.href === prevHref);
  const nextItem = currentIndex >= 0
    ? filmstripItems[currentIndex + 1]
    : filmstripItems.find((item) => item.href === nextHref);
  const seen = new Set();
  for (const item of [previousItem, nextItem]) {
    const id = item?.id || item?.mediaId;
    if (!id || seen.has(id)) continue;
    seen.add(id);
    const preload = new Image();
    preload.decoding = "async";
    preload.src = item.video
      ? `/api/artwork/media/${encodeURIComponent(id)}/cover?full=1`
      : `/api/artwork/media/${encodeURIComponent(id)}/photo`;
    adjacentPhotoPreloads.push(preload);
  }
  return adjacentPhotoPreloads;
}

export function setPhotoControlsVisible(view, visible) {
  view.classList.toggle("controls-hidden", !visible);
  document.body.classList.toggle("photo-controls-visible", visible);
}

// Pointerenter can be synthesized when scrolling moves content beneath a
// stationary cursor. Track actual coordinates instead, and hide on scroll so
// the viewer chrome only appears for deliberate mouse movement.
export function bindPhotoControlEvents(surface, show, hide) {
  if (!surface) return () => {};
  let lastPointer = null;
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
    show();
  };
  const onPointerLeave = (event) => {
    if (event.pointerType !== "touch") hide();
  };
  const onFocusOut = () => {
    if (surface.contains(document.activeElement)) return;
    hide();
  };
  const onScroll = () => hide();
  surface.addEventListener("pointerenter", onPointerEnter);
  surface.addEventListener("pointermove", onPointerMove);
  surface.addEventListener("pointerdown", show);
  surface.addEventListener("pointerleave", onPointerLeave);
  surface.addEventListener("touchstart", show, { passive: true });
  surface.addEventListener("focusin", show);
  surface.addEventListener("focusout", onFocusOut);
  window.addEventListener("scroll", onScroll, { passive: true });
  return () => {
    surface.removeEventListener("pointerenter", onPointerEnter);
    surface.removeEventListener("pointermove", onPointerMove);
    surface.removeEventListener("pointerdown", show);
    surface.removeEventListener("pointerleave", onPointerLeave);
    surface.removeEventListener("touchstart", show);
    surface.removeEventListener("focusin", show);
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
    adjacentPhotoPreloads = null;
  };
}

// Item view: the router resolves a bare `/?id=` URL through /api/web/item,
// which redirects here for image items; the redirect target picks this
// renderer. No probe, and no 404 when the item is another kind.
window.__harbingerRegisterItemView(
  "/api/web/photo",
  async (json, url, root) => {
    root.replaceChildren();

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
    // Use the shared standard info glyph and compact chrome button. This button
    // toggles the persistent rail rather than opening the old modal dialog.
    const infoButton = document.createElement("button");
    infoButton.type = "button";
    infoButton.id = "photo-view-info";
    infoButton.className = "icon-btn photo-view-info-button";
    infoButton.setAttribute("aria-label", "Show photo information");
    infoButton.setAttribute("aria-controls", "photo-view-details");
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
      id: "photo-view-photo",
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
    const stageBadge = document.createElement("div");
    stageBadge.className = "photo-view-stage-badge";
    stageBadge.id = "photo-view-stage-badge";
    const badgeText = (photo.chips || [])
      .filter((chip) =>
        ["photo-chip-dimensions", "photo-chip-file-size"].includes(chip.id),
      )
      .map((chip) => chip.text || "")
      .filter(Boolean)
      .join(" · ");
    stageBadge.textContent = badgeText;
    stageBadge.hidden = !badgeText;
    stage.append(stageBadge);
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

    const details = document.createElement("aside");
    details.className = "photo-view-details";
    details.id = "photo-view-details";
    details.setAttribute("aria-label", "Photo information");
    details.hidden = !photoInfoOpen;

    const detailsHeader = document.createElement("div");
    detailsHeader.className = "photo-view-info-header";
    detailsHeader.id = "photo-view-info-header";
    const detailsTitle = document.createElement("h2");
    detailsTitle.id = "photo-view-info-heading";
    detailsTitle.textContent = "Information";
    const closeButton = document.createElement("button");
    closeButton.type = "button";
    closeButton.id = "photo-view-info-close";
    closeButton.className = "icon-btn";
    closeButton.setAttribute("aria-label", "Close photo information");
    closeButton.title = "Close photo information";
    closeButton.textContent = "×";
    detailsHeader.append(detailsTitle, closeButton);
    details.append(detailsHeader);

    const fileSection = document.createElement("section");
    fileSection.className = "photo-view-info-section";
    fileSection.id = "photo-view-info-file";
    const fileTitle = document.createElement("h2");
    fileTitle.id = "photo-view-info-file-heading";
    fileTitle.textContent = "File";
    const chipsRow = document.createElement("div");
    chipsRow.className = "photo-view-info-chips";
    chipsRow.id = "photo-view-info-chips";
    // Chips (summary facts + the ID chip) are built by the server; the
    // renderer is pure markup.
    for (const chip of photo.chips || []) {
      const chipElement = document.createElement("span");
      chipElement.id = chip.id;
      chipElement.className = "meta-chip tabular-nums";
      chipElement.textContent = chip.text || "";
      chipsRow.append(chipElement);
    }
    fileSection.append(fileTitle, chipsRow);
    details.append(fileSection);

    const detailsSection = document.createElement("section");
    detailsSection.className = "photo-view-info-section";
    detailsSection.id = "photo-view-info-details";
    const detailsHeading = document.createElement("h2");
    detailsHeading.id = "photo-view-info-details-heading";
    detailsHeading.textContent = "Details";
    const exif = document.createElement("dl");
    exif.className = "photo-exif";
    exif.id = "photo-exif";
    for (const [index, row] of (photo.exif || []).entries()) {
      const rowElement = document.createElement("div");
      rowElement.className = "photo-exif-row";
      rowElement.id = row.id || `photo-exif-row-${index}`;
      const term = document.createElement("dt");
      term.textContent = row.label || "";
      const description = document.createElement("dd");
      description.textContent = row.value || "";
      rowElement.append(term, description);
      exif.append(rowElement);
    }
    detailsSection.append(detailsHeading, exif);
    details.append(detailsSection);

    // Embedded Google map when the photo's EXIF carries a GPS position.
    const map = photo.map;
    if (map) {
      const mapElement = document.createElement("div");
      mapElement.className = "photo-map";
      mapElement.id = "photo-view-map";
      const mapTitle = document.createElement("div");
      mapTitle.className = "photo-map-title";
      mapTitle.id = "photo-view-map-title";
      mapTitle.textContent = "Taken here";
      const frame = document.createElement("iframe");
      frame.id = "photo-view-map-frame";
      frame.title = "Photo location";
      frame.loading = "lazy";
      frame.referrerPolicy = "no-referrer-when-downgrade";
      frame.src = `https://www.google.com/maps?q=${map.latitude},${map.longitude}&z=15&output=embed`;
      mapElement.append(mapTitle, frame);
      details.append(mapElement);
    }

    layout.append(details);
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

    const syncInfo = () => {
      view.classList.toggle("is-info-open", photoInfoOpen);
      details.hidden = !photoInfoOpen;
      infoButton.setAttribute("aria-pressed", String(photoInfoOpen));
      infoButton.setAttribute(
        "aria-label",
        photoInfoOpen ? "Hide photo information" : "Show photo information",
      );
    };
    const toggleInfo = () => {
      photoInfoOpen = !photoInfoOpen;
      try {
        localStorage.setItem(PHOTO_INFO_STORAGE_KEY, String(photoInfoOpen));
      } catch (_) {}
      syncInfo();
    };
    infoButton.addEventListener("click", toggleInfo);
    closeButton.addEventListener("click", toggleInfo);
    syncInfo();

    let stripVisible = getPhotoFilmstripVisible();
    const syncStrip = () => {
      const visible = stripVisible && filmstripItems.length > 0;
      filmstrip.hidden = !visible;
      view.classList.toggle("is-filmstrip-visible", visible);
      stripButton.setAttribute("aria-pressed", String(visible));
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
    const goto = (link) => link?.click();
    const toggleFullscreen = async () => {
      try {
        if (document.fullscreenElement) await document.exitFullscreen?.();
        else await stage.requestFullscreen?.();
      } catch (_) {}
    };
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
      if (event.key === "?") {
        event.preventDefault();
        showShortcutsDialog(PHOTO_SHORTCUTS);
      } else if (event.key === "ArrowLeft" || event.key === "<") {
        event.preventDefault();
        goto(prevLink);
      } else if (event.key === "ArrowRight" || event.key === ">") {
        event.preventDefault();
        goto(nextLink);
      } else if (key === "i") {
        event.preventDefault();
        toggleInfo();
      } else if (key === "s") {
        event.preventDefault();
        toggleStrip();
      } else if (key === "f") {
        event.preventDefault();
        toggleFullscreen();
      } else if (key === "escape" && photoInfoOpen) {
        event.preventDefault();
        toggleInfo();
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
