// Photo viewer — rendered client-side from GET /api/web/photo?id=<mid>.
//
// The full-size image, an EXIF summary, prev/next navigation following the
// library's active sort order, and — when the photo carries GPS EXIF — an
// embedded map of where it was taken. Navigation chrome (sidebar, browser
// back) belongs to the page shell: the view carries no back link of its own.
// The server answers this endpoint only for image items; every other `?id=`
// target (watch page, reader, audiobook) 404s and falls back to the in-page
// HTML path until those views migrate.
import { bindCardActions, infoIconSvg } from "./cards.js";

// One flanking navigation arrow for the photo view stage. Absent (not just
// disabled) at the ends of the sorted list, so the stage never leaves a dead
// gap. The arrow is an ordinary id-only SPA link, never a bespoke navigation
// path: the shared link handler keeps the library context on the URL
// (@rules.harbinger.library_context_nav), so the sidebar never jumps to Home
// while stepping through photos.
function photoNavArrow(direction, href) {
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

window.__harbingerRegisterView(
  (url) => {
    if (url.pathname !== "/") return null;
    if (!url.searchParams.has("id")) return null;
    // Book overviews and TV show/season views claim their own `?id=` URLs.
    if (url.searchParams.has("view")) return null;
    return "/api/web/photo?" + url.searchParams.toString();
  },
  async (json, url, root) => {
    root.replaceChildren();
    // The info button uses the shared [data-media-info] dialog wiring — one
    // implementation across every surface (@rules.dry).
    bindCardActions();

    const photo = json.photo || {};
    const navigation = json.navigation || {};

    const view = document.createElement("section");
    view.className = "photo-view";
    view.id = "photo-view";
    view.dataset.mediaId = json.item?.mediaId || "";

    const header = document.createElement("header");
    header.className = "photo-view-header";
    header.id = "photo-view-header";
    const heading = document.createElement("div");
    heading.className = "photo-view-heading";
    const title = document.createElement("h1");
    title.id = "photo-view-title";
    title.textContent = photo.title || "";
    const chipsRow = document.createElement("div");
    chipsRow.className = "meta-badges-row";
    // Chips (summary facts + the ID chip) are built by the server; the
    // renderer is pure markup.
    for (const chip of photo.chips || []) {
      const chipElement = document.createElement("span");
      chipElement.id = chip.id;
      chipElement.className = "meta-chip tabular-nums";
      chipElement.textContent = chip.text || "";
      chipsRow.append(chipElement);
    }
    const infoButton = document.createElement("button");
    infoButton.type = "button";
    infoButton.id = "photo-view-info";
    infoButton.className = "photo-info-icon-btn";
    infoButton.setAttribute("data-media-info", "");
    infoButton.setAttribute("data-info-url", photo.infoUrl || "");
    infoButton.setAttribute("aria-label", "File information");
    infoButton.title = "File information";
    infoButton.innerHTML = infoIconSvg(14);
    // Download: the photo artwork route serves the original bytes, and the
    // native `download` attribute saves them under the photo's file name
    // instead of navigating (@rules.harbinger.spa keeps this out of the
    // router — the click handler skips `download` links).
    const downloadLink = document.createElement("a");
    downloadLink.id = "photo-view-download";
    downloadLink.className = "photo-info-icon-btn";
    downloadLink.href = photo.photoUrl || "";
    downloadLink.setAttribute("download", photo.title || "");
    downloadLink.setAttribute("aria-label", "Download photo");
    downloadLink.title = "Download photo";
    downloadLink.innerHTML =
      '<svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M5 21h14"/></svg>';
    chipsRow.append(infoButton, downloadLink);
    heading.append(title, chipsRow);
    header.append(heading);
    view.append(header);

    const stageRow = document.createElement("div");
    stageRow.className = "photo-view-stage-row";
    stageRow.id = "photo-view-stage-row";
    const prevLink = photoNavArrow("prev", navigation.prev);
    const stage = document.createElement("figure");
    stage.className = "photo-view-stage";
    stage.id = "photo-view-stage";
    const image = document.createElement("img");
    image.id = "photo-view-photo";
    image.src = photo.photoUrl || "";
    image.alt = photo.title || "";
    image.decoding = "async";
    stage.append(image);
    const nextLink = photoNavArrow("next", navigation.next);
    if (prevLink) stageRow.append(prevLink);
    stageRow.append(stage);
    if (nextLink) stageRow.append(nextLink);
    view.append(stageRow);

    const details = document.createElement("div");
    details.className = "photo-view-details";
    details.id = "photo-view-details";
    const exif = document.createElement("dl");
    exif.className = "photo-exif";
    exif.id = "photo-exif";
    for (const row of photo.exif || []) {
      const rowElement = document.createElement("div");
      rowElement.className = "photo-exif-row";
      rowElement.id = row.id;
      const term = document.createElement("dt");
      term.textContent = row.label || "";
      const description = document.createElement("dd");
      description.textContent = row.value || "";
      rowElement.append(term, description);
      exif.append(rowElement);
    }
    details.append(exif);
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
    view.append(details);
    root.append(view);

    // Photo view behavior: ‹/› buttons, ←/→ and </> keys move to the
    // neighbors (the grid's sort order), and `f` toggles fullscreen — the
    // same convention as the video player. The cleanup slot keeps one
    // document-level keydown listener at a time across in-page swaps.
    // The arrow keys reuse the links' own click behavior — one navigation
    // implementation.
    const goto = (link) => link?.click();
    const toggleFullscreen = () => {
      if (document.fullscreenElement) document.exitFullscreen?.().catch(() => {});
      else stage.requestFullscreen?.().catch(() => {});
    };
    const onKey = (event) => {
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      const target = event.target;
      if (target instanceof Element && target.closest("input, textarea, select, [contenteditable='true']")) return;
      if (event.key === "ArrowLeft" || event.key === "<") goto(prevLink);
      else if (event.key === "ArrowRight" || event.key === ">") goto(nextLink);
      else if (event.key.toLowerCase() === "f") {
        event.preventDefault();
        toggleFullscreen();
      }
    };
    document.addEventListener("keydown", onKey);
    window.__harbingerViewCleanup = () => {
      document.removeEventListener("keydown", onKey);
    };
  },
  { fallbackHtml: true },
);