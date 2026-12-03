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

// Image grids sorted by taken date get a column of date marks on the right
// edge (the server only answers `timeline` for that combination) — like the
// marks on a wall: every month of material has a visible, labeled, clickable
// mark, newest first, with the month the grid is currently showing highlighted.
// Clicking a mark navigates the grid to the first item of that month.
function attachImageTimeline(timeline) {
  const rail = document.createElement("aside");
  rail.className = "image-timeline";
  rail.id = "image-timeline";
  rail.setAttribute("aria-label", "Photo timeline");

  const list = document.createElement("div");
  list.className = "image-timeline-list";
  list.id = "image-timeline-list";
  // Every label must fit: grow the column with the month count, capped to
  // the viewport, so marks never crowd together.
  list.style.height = `${Math.min(
    Math.max(280, timeline.length * 15),
    Math.floor(window.innerHeight * 0.78),
  )}px`;

  // The month the grid is currently showing, from the ?offset= param: the
  // mark is the newest month whose first item is at or above the offset.
  const currentOffset = Number(
    new URLSearchParams(location.search).get("offset") || 0,
  );
  let activeIndex = 0;
  timeline.forEach((point, index) => {
    const next = timeline[index + 1];
    if (currentOffset >= point.offset && (!next || currentOffset < next.offset)) {
      activeIndex = index;
    }
  });

  const jump = (point) => {
    if (!point) return;
    const url = new URL(location.href);
    url.searchParams.set("sort", "published");
    url.searchParams.set("offset", String(point.offset));
    window.__mplexNavigate?.(url.pathname + url.search);
  };

  timeline.forEach((point, index) => {
    const mark = document.createElement("button");
    mark.type = "button";
    mark.className =
      "image-timeline-mark" +
      (point.major ? " major" : "") +
      (index === activeIndex ? " is-active" : "");
    mark.id = `image-timeline-mark-${index}`;
    mark.title = point.label;
    mark.setAttribute("aria-label", `Jump to ${point.label}`);
    mark.setAttribute("aria-current", index === activeIndex ? "true" : "false");
    const label = document.createElement("span");
    label.className = "image-timeline-label";
    label.id = `image-timeline-label-${index}`;
    label.textContent = point.label;
    const tick = document.createElement("span");
    tick.className = "image-timeline-tick";
    tick.id = `image-timeline-tick-${index}`;
    mark.append(label, tick);
    mark.addEventListener("click", () => jump(point));
    list.append(mark);
  });
  rail.append(list);
  document.body.append(rail);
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
