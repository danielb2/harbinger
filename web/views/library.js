// Library grid view — rendered client-side from GET /api/web/library.
// Watch pages, readers, overviews, and detail views 404 on this endpoint and
// fall back to the in-page HTML path (registered with fallbackHtml below).
// Sorting lives in the top navbar (@rules.harbinger.library_sort_topbar).
import { renderItems, bindCardActions } from "./cards.js";

function breadcrumbNav(crumbs) {
  const nav = document.createElement("nav");
  nav.className = "breadcrumb";
  nav.setAttribute("aria-label", "Breadcrumb");
  nav.id = "library-breadcrumb";
  crumbs.forEach((crumb, index) => {
    if (index > 0) {
      const separator = document.createElement("span");
      separator.className = "breadcrumb-separator";
      separator.textContent = "/";
      nav.append(separator);
    }
    const link = document.createElement("a");
    link.setAttribute("data-spa-link", "");
    link.href = crumb.href;
    link.textContent = crumb.label;
    nav.append(link);
  });
  return nav;
}

function attachInfiniteScroll(root, params, nextOffset) {
  const grid = root.querySelector(".library");
  let sentinel = null;
  let loading = false;
  const observer = new IntersectionObserver(
    (entries) => {
      if (entries.some((entry) => entry.isIntersecting)) void loadMore();
    },
    { rootMargin: "800px 0px" },
  );
  // Re-arm the observer after a page lands. The observer only fires on a
  // change of intersection state: if a loaded page does not push the sentinel
  // out of the pre-fetch margin (short page, tall window, or the grid still
  // shorter than viewport + margin), the "still intersecting" state never
  // changes and the next page would wait for a manual scroll — the classic
  // "stuck" infinite scroll. Unobserve + observe forces a fresh evaluation
  // so loading chains until the margin is filled or pages run out.
  const reobserveSentinel = () => {
    if (!sentinel?.isConnected) return;
    observer.unobserve(sentinel);
    observer.observe(sentinel);
  };
  // Keep a single sentinel pinned to the bottom of the grid, always connected
  // to the DOM and observed. (renderItems appends new cards after it, so we
  // re-append it to the end each time.) When the server reports no more pages
  // the sentinel is removed and the observer disconnected.
  const setSentinel = (offset) => {
    if (offset == null) {
      if (sentinel) {
        sentinel.remove();
        sentinel = null;
      }
      observer.disconnect();
      return;
    }
    if (!sentinel || !sentinel.isConnected) {
      if (sentinel) sentinel.remove();
      sentinel = document.createElement("div");
      sentinel.id = "library-sentinel";
      sentinel.style.cssText = "grid-column:1/-1;height:1px";
    }
    sentinel.dataset.nextOffset = String(offset);
    grid?.append(sentinel);
    reobserveSentinel();
  };
  const loadMore = async () => {
    if (loading || !sentinel?.dataset.nextOffset) return;
    loading = true;
    try {
      // url.searchParams.toString() carries no leading "?", so the fetch URL
      // gets exactly one. (url.search includes "?", which previously produced
      // "/api/web/library??library=N&offset=M"; the server then read the query
      // as "?library=N" — a broken param — fell back to the default library,
      // and returned no items, so infinite scroll appeared dead.)
      const url = new URL(location.href);
      url.searchParams.set("offset", sentinel.dataset.nextOffset);
      const response = await fetch("/api/web/library?" + url.searchParams.toString(), {
        cache: "no-store",
        credentials: "same-origin",
      });
      if (!response.ok) {
        window.__mplexShowConnectionLost?.("Could not load more items.");
        return;
      }
      const payload = await response.json();
      renderItems(grid, payload.items || []);
      setSentinel(payload.nextOffset ?? null);
    } catch (_) {
      window.__mplexShowConnectionLost?.("Could not load more items.");
    } finally {
      loading = false;
    }
  };
  setSentinel(nextOffset);
  window.__mplexLibraryInfiniteLoadMore = loadMore;
  void params;
}

// Image grids sorted by taken date get a Google Photos-style year rail on
// the right edge (the server only answers `timeline` for that combination):
// a thin, full-height line mapping the entire photo history, newest on top.
// Year labels fade in on hover/focus at content-proportional positions, a
// small handle shows the month the grid is currently displaying, and a date
// bubble slides along the line with the pointer — click, drag, or the arrow
// keys jump the grid to that month. (Ref: Google Photos year navigation on
// photos.google.com — a full-height 24px slider column at the right edge whose
// hover-revealed labels sit at content-proportional offsets and whose sliding
// date bubble carries a blue underline.)
function attachImageTimeline(timeline) {
  // timeline: [{year, month, offset, count, label}] newest first.
  const total = timeline.reduce((sum, month) => sum + month.count, 0);
  const currentOffset = Number(new URLSearchParams(location.search).get("offset") || 0);

  // Each month owns a slice of the rail proportional to its photo count, so
  // dense years stretch and sparse ones compress — the same mapping Google
  // Photos uses for its year label positions.
  let acc = 0;
  const spans = timeline.map((month) => {
    const span = { top: acc / total, height: month.count / total };
    acc += month.count;
    return span;
  });
  // The month the grid is currently showing, from ?offset= (the newest month
  // whose first item is at or above the offset), and the handle's position
  // inside that month's slice.
  let currentIndex = 0;
  for (let index = 0; index < timeline.length; index++) {
    const next = timeline[index + 1];
    if (currentOffset >= timeline[index].offset && (!next || currentOffset < next.offset)) {
      currentIndex = index;
    }
  }
  const intoMonth =
    (currentOffset - timeline[currentIndex].offset) / Math.max(1, timeline[currentIndex].count);
  const handleTop =
    (spans[currentIndex].top + Math.min(1, Math.max(0, intoMonth)) * spans[currentIndex].height) * 100;

  const rail = document.createElement("aside");
  rail.className = "image-timeline";
  rail.id = "image-timeline";
  rail.setAttribute("aria-label", "Photo timeline");

  const track = document.createElement("div");
  track.className = "image-timeline-track";
  track.id = "image-timeline-track";
  track.setAttribute("role", "slider");
  track.setAttribute("aria-label", "Jump to a date");
  track.setAttribute("tabindex", "0");
  track.setAttribute("aria-valuemin", "0");
  track.setAttribute("aria-valuemax", String(timeline.length - 1));
  track.setAttribute("aria-valuenow", String(currentIndex));
  track.setAttribute("aria-valuetext", timeline[currentIndex].label);

  const line = document.createElement("div");
  line.className = "image-timeline-line";
  line.id = "image-timeline-line";
  line.setAttribute("aria-hidden", "true");

  const labels = document.createElement("div");
  labels.className = "image-timeline-labels";
  labels.id = "image-timeline-labels";
  labels.setAttribute("aria-hidden", "true");
  let lastYear = null;
  timeline.forEach((month, index) => {
    if (month.year === lastYear) return; // one label per year, at its newest month
    lastYear = month.year;
    const label = document.createElement("span");
    label.className = "image-timeline-year";
    label.id = `image-timeline-year-${index}`;
    label.style.top = `${spans[index].top * 100}%`;
    label.textContent = String(month.year);
    labels.append(label);
  });

  const handle = document.createElement("div");
  handle.className = "image-timeline-handle";
  handle.id = "image-timeline-handle";
  handle.setAttribute("aria-hidden", "true");
  handle.style.top = `${handleTop}%`;

  const bubble = document.createElement("div");
  bubble.className = "image-timeline-bubble";
  bubble.id = "image-timeline-bubble";
  bubble.setAttribute("aria-hidden", "true");
  bubble.hidden = true;

  track.append(line, labels, handle);
  rail.append(track, bubble);
  document.body.append(rail);

  // The month under a point on the rail: the rail's height fraction maps onto
  // the cumulative month counts.
  const monthAtY = (clientY) => {
    const rect = track.getBoundingClientRect();
    const frac = Math.min(1, Math.max(0, (clientY - rect.top) / rect.height));
    const target = frac * total;
    let sum = 0;
    for (let index = 0; index < timeline.length; index++) {
      sum += timeline[index].count;
      if (target < sum) return index;
    }
    return timeline.length - 1;
  };
  const jump = (index) => {
    const point = timeline[Math.min(timeline.length - 1, Math.max(0, index))];
    const url = new URL(location.href);
    url.searchParams.set("sort", "published");
    url.searchParams.set("offset", String(point.offset));
    window.__mplexNavigate?.(url.pathname + url.search);
  };
  const showBubble = (clientY, index) => {
    bubble.textContent = timeline[index].label;
    bubble.style.top = `${clientY - track.getBoundingClientRect().top}px`;
    bubble.hidden = false;
  };
  const hideBubble = () => {
    bubble.hidden = true;
  };

  let dragging = false;
  track.addEventListener("pointermove", (event) => showBubble(event.clientY, monthAtY(event.clientY)));
  track.addEventListener("pointerdown", (event) => {
    dragging = true;
    track.setPointerCapture(event.pointerId);
    showBubble(event.clientY, monthAtY(event.clientY));
    event.preventDefault();
  });
  const endDrag = (event) => {
    if (!dragging) return;
    dragging = false;
    hideBubble();
    jump(monthAtY(event.clientY));
  };
  track.addEventListener("pointerup", endDrag);
  track.addEventListener("pointercancel", endDrag);
  track.addEventListener("pointerleave", () => {
    if (!dragging) hideBubble();
  });
  track.addEventListener("keydown", (event) => {
    let target = null;
    if (event.key === "ArrowUp") target = currentIndex - 1; // newer month
    else if (event.key === "ArrowDown") target = currentIndex + 1; // older month
    else if (event.key === "Home") target = 0;
    else if (event.key === "End") target = timeline.length - 1;
    if (target === null) return;
    event.preventDefault();
    jump(target);
  });

  // The rail lives outside <main>; the renderer hands this cleanup to the
  // navigation core so the next in-page navigation removes it.
  return () => rail.remove();
}

window.__harbingerRegisterView(
  (url) => {
    if (url.pathname !== "/") return null;
    // Item pages address a single item by its `?id=` (watch page, photo view,
    // book overview) and are server-rendered; the library data route 404s for
    // them. Only folder navigation (`?library=` / `?path=`) claims this view,
    // so item pages — even when they carry `?library=` for the page chrome —
    // fall through to the in-page HTML path with no 404 probe.
    if (url.searchParams.has("id")) return null;
    const hasMedia = url.searchParams.has("library") || url.searchParams.has("path");
    if (!hasMedia) return null;
    const search = new URLSearchParams(url.search);
    search.delete("view");
    return "/api/web/library?" + search.toString();
  },
  async (json, url, root) => {
    root.replaceChildren();
    bindCardActions();
    const layout = document.createElement("div");
    layout.className = "standard-layout";
    layout.id = "library-view";
    // Movies render bare: no breadcrumb chain and no replacement folder
    // header — the grid plus the sidebar is the whole navigation.
    const crumbs = json.breadcrumbs || [];
    if (crumbs.length > 0 && json.library?.kind !== "movie") {
      layout.append(breadcrumbNav(crumbs));
    }
    const grid = document.createElement("section");
    grid.className = "library";
    grid.id = "library-grid";
    if (!json.items?.length) {
      const empty = document.createElement("p");
      empty.className = "note";
      empty.textContent = "No supported media or subfolders here.";
      grid.append(empty);
    } else {
      renderItems(grid, json.items);
    }
    layout.append(grid);
    root.append(layout);
    document.title = `${json.library.name} · harbinger`;
    if (json.nextOffset != null) attachInfiniteScroll(root, url, json.nextOffset);
    // The library view owns no document-level state by default; the timeline
    // rail (images sorted by taken date) registers its removal on attach.
    window.__harbingerViewCleanup = () => {};
    if (Array.isArray(json.timeline) && json.timeline.length > 1) {
      window.__harbingerViewCleanup = attachImageTimeline(json.timeline);
    }
  },
  { fallbackHtml: true },
);
