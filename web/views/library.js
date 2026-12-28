// Library grid view — rendered client-side from GET /api/web/library.
// Watch pages, readers, overviews, and detail views 404 on this endpoint and
// render through their own view modules.
// Sorting lives in the top navbar (@rules.harbinger.library_sort_topbar).
import {
  renderItems,
  bindCardActions,
  syncMediaCardLayout,
  observeMediaCardLayout,
  cleanupMediaCardLayout,
} from "./cards.js";

// ---------------------------------------------------------------------------
// Grid scroll memory
// ---------------------------------------------------------------------------
// Opening an item from a grid (photo view, watch page, overview) and coming
// back must land where the user was scrolling, not at the top of a freshly
// rebuilt grid. The scroll depth is remembered per grid identity (library +
// folder + sort — offset excluded, it is derived from the saved depth) and,
// on return, the lazy pages are re-chained down to that depth first.
const gridPosKey = (url) => {
  const params = new URLSearchParams(url.search);
  params.delete("offset");
  params.delete("view");
  params.delete("focus");
  return `hb-grid-pos:${url.pathname}|${params.toString()}`;
};
const readGridPos = (url) => {
  try {
    const pos = JSON.parse(sessionStorage.getItem(gridPosKey(url)) || "null");
    return Number.isFinite(pos?.y) && pos.y >= 0 ? pos : null;
  } catch (_) {
    return null;
  }
};
window.__hbGridPosRead = (href) => {
  try {
    return readGridPos(new URL(href, location.href));
  } catch (_) {
    return null;
  }
};

// Session-lifetime memory of rendered grids, keyed by grid identity. Returning
// to a grid (item → back, back/forward) re-attaches the exact previous state —
// the already-loaded cards plus the scroll depth — instead of re-fetching,
// re-chaining pages, and yanking the scroll into place. Back means previous
// browser state; the fetch-and-restore dance is only the cold path (first
// visit, or after a reload).
const gridCache = new Map();
window.__mplexInvalidateLibraryCache = () => gridCache.clear();

// A catalog-backed grid (audiobooks) answers `preparing` while the server
// builds that catalog in the background, so navigation never waits on the
// build (@rules.harbinger.interactive_priority). Retry the grid on a bounded
// timer; once the catalog is ready the same request renders the cards.
const PREPARING_RETRY_LIMIT = 20;
const PREPARING_RETRY_MS = 3000;
const preparingAttempts = new Map();

// Shared scroll-depth saver for the fresh and cached grid paths: writes the
// depth to sessionStorage (survives reloads) and, when the grid is cached,
// keeps the entry's depth live so a re-attach lands precisely.
const makeScrollSaver = (url, entry) => {
  let timer = null;
  let dirty = false;
  const save = () => {
    if (timer !== null) {
      clearTimeout(timer);
      timer = null;
    }
    if (!entry) return;
    // Zero is a valid position: returning to the top must not fall back to a
    // previously saved nonzero depth.
    const y = Math.max(0, Math.round(window.scrollY));
    entry.scrollY = y;
    dirty = false;
    try {
      sessionStorage.setItem(gridPosKey(url), JSON.stringify({ y }));
    } catch (_) {}
  };
  const onScroll = () => {
    dirty = true;
    if (timer !== null) return;
    timer = setTimeout(save, 250);
  };
  window.addEventListener("scroll", onScroll, { passive: true });
  return () => {
    window.removeEventListener("scroll", onScroll);
    // Navigation cleanup can happen before the debounce fires. Flush a new
    // scroll position, but never overwrite an unrestored saved position.
    if (dirty) save();
  };
};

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

function attachInfiniteScroll(root, gridParams, nextOffset, restoreY, focusId = null) {
  const grid = root.querySelector(".library");
  let sentinel = null;
  let loading = null;
  let alive = true;
  const observer = new IntersectionObserver(
    (entries) => {
      if (alive && entries.some((entry) => entry.isIntersecting)) void loadMore();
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
  const loadMore = () => {
    if (!alive || loading || !sentinel?.dataset.nextOffset) return loading || Promise.resolve();
    loading = (async () => {
      try {
        // The grid's identity (library + folder + sort) was captured when this
        // view attached. Rebuilding it from location.href is wrong: by the time
        // a paged fetch fires the user may have navigated (photo view, back,
        // home) and a context-less `?offset=N` falls back to the default
        // library — appending another grid's items into this one.
        const search = new URLSearchParams(gridParams);
        search.set("offset", sentinel.dataset.nextOffset);
        const response = await fetch("/api/web/library?" + search.toString(), {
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
        loading = null;
      }
    })();
    return loading;
  };
  setSentinel(nextOffset);
  window.__mplexLibraryInfiniteLoadMore = loadMore;
  // Returning to a grid with a remembered scroll depth: chain-load the lazy
  // pages until that depth exists, then land exactly where the user left off.
  // The grid stays hidden while the pages load so the top of the grid never
  // flashes before the jump to the saved depth.
  const focusCard = () => {
    if (!focusId) return null;
    return [...(grid?.querySelectorAll("[data-media-id]") || [])].find(
      (card) => card.dataset.mediaId === focusId,
    ) || null;
  };
  let focusRestore = null;
  if (focusId) {
    focusRestore = (async () => {
      grid.style.visibility = "hidden";
      let guard = 0;
      while (alive && guard++ < 200 && !focusCard() && sentinel?.dataset.nextOffset != null) {
        const before = sentinel.dataset.nextOffset;
        await loadMore();
        if (!sentinel?.dataset.nextOffset || sentinel.dataset.nextOffset === before) break;
      }
      if (!alive) return 0;
      grid.style.visibility = "";
      // Returning from photo mode expands the sidebar and changes the grid's
      // auto-fill column count. Wait for that transition before measuring the
      // target, otherwise the final scroll lands on the old layout.
      await new Promise((resolve) => setTimeout(resolve, 250));
      if (!alive) return 0;
      const card = focusCard();
      if (!card) {
        window.scrollTo(0, 0);
        return 0;
      }
      const targetScroll = Math.max(
        0,
        Math.round(
          card.getBoundingClientRect().top +
            window.scrollY +
            card.offsetHeight / 2 -
            window.innerHeight / 2,
        ),
      );
      card.scrollIntoView({ block: "center", inline: "nearest" });
      return targetScroll;
    })();
  } else if (restoreY) {
    grid.style.visibility = "hidden";
    (async () => {
      let guard = 0;
      while (alive && guard++ < 200 && sentinel?.dataset.nextOffset != null) {
        if (document.documentElement.scrollHeight >= restoreY + window.innerHeight) break;
        const before = sentinel.dataset.nextOffset;
        await loadMore();
        if (!sentinel?.dataset.nextOffset || sentinel.dataset.nextOffset === before) break;
      }
      if (!alive) return;
      grid.style.visibility = "";
      requestAnimationFrame(() => requestAnimationFrame(() => window.scrollTo(0, restoreY)));
    })();
  }
  // The next in-page navigation calls `cleanup`: cancel pending loads so a
  // stale restore loop can't keep firing fetches (or appends) after the grid
  // is gone. `reattach` revives a cached grid (back navigation): its DOM and
  // sentinel come back with it, and the observer re-evaluates.
  return {
    restore: focusRestore,
    cleanup: () => {
      alive = false;
      observer.disconnect();
    },
    reattach: () => {
      alive = true;
      if (sentinel?.isConnected) {
        observer.unobserve(sentinel);
        observer.observe(sentinel);
      }
    },
  };
}

// Image grids sorted by taken date get a Google Photos-style year rail on
// the right edge (the server only answers `timeline` for that combination):
// a thin, full-height line mapping the entire photo history, newest on top.
// The rail is hidden at rest and fades in while the page scrolls (hovering
// or focusing the right-edge column reveals it too); while shown it carries
// a year label plus a rail-side dot per year at content-proportional
// positions, and the month the grid is currently displaying as a bold white
// label with a blue underline running to the rail. A date bubble slides with
// the pointer; click, drag, or the arrow keys jump the grid to that month.
// (Ref: Google Photos year navigation on photos.google.com, verified
// against a live screenshot — the rail appears on scroll, years are marked
// with labels and dots, and the current position shows "Jun 2021" in bold
// with a blue underline.)
function attachImageTimeline(timeline, gridParams) {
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
  const currentTop =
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
    const labelTop = spans[index].top * 100;
    // The bold current-month marker sits in this spot instead of the plain
    // year label (Google shows "Jun 2021", not both "2021" and "Jun 2021").
    if (Math.abs(labelTop - currentTop) < 2) return;
    const label = document.createElement("span");
    label.className = "image-timeline-year";
    label.id = `image-timeline-year-${index}`;
    label.style.top = `${labelTop}%`;
    label.textContent = String(month.year);
    labels.append(label);
  });

  // The month the grid is currently displaying: a bold white label with a
  // blue underline running to the rail, at the scrolled fraction inside that
  // month's slice — Google shows e.g. "Jun 2021" exactly this way.
  const current = document.createElement("div");
  current.className = "image-timeline-current";
  current.id = "image-timeline-current";
  current.setAttribute("aria-hidden", "true");
  current.style.top = `${currentTop}%`;
  const currentLabel = document.createElement("span");
  currentLabel.className = "image-timeline-current-label";
  currentLabel.id = "image-timeline-current-label";
  currentLabel.textContent = timeline[currentIndex].label;
  const currentLine = document.createElement("span");
  currentLine.className = "image-timeline-current-line";
  currentLine.id = "image-timeline-current-line";
  current.append(currentLabel, currentLine);

  const bubble = document.createElement("div");
  bubble.className = "image-timeline-bubble";
  bubble.id = "image-timeline-bubble";
  bubble.setAttribute("aria-hidden", "true");
  bubble.hidden = true;

  track.append(line, labels, current);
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
    // Jump within THIS grid: rebuild from its captured identity (library +
    // folder) so the month offset lands on the right grid, not the default
    // library.
    const search = new URLSearchParams(gridParams);
    search.set("sort", "published");
    search.set("offset", String(point.offset));
    window.__mplexNavigate?.("/?" + search.toString());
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

  // Google reveals the rail while the timeline scrolls and lets it fade when
  // idle; hovering or focusing the right-edge column also keeps it up.
  let hideTimer = null;
  const showRail = () => {
    rail.classList.add("is-shown");
    if (hideTimer) clearTimeout(hideTimer);
    hideTimer = setTimeout(() => {
      if (!rail.matches(":hover") && !rail.matches(":focus-within")) {
        rail.classList.remove("is-shown");
      }
    }, 2500);
  };
  window.addEventListener("wheel", showRail, { passive: true });
  window.addEventListener("touchmove", showRail, { passive: true });
  window.addEventListener("scroll", showRail, { passive: true });

  // The rail lives outside <main>; the renderer hands this cleanup to the
  // navigation core so the next in-page navigation removes it.
  return () => {
    if (hideTimer) clearTimeout(hideTimer);
    window.removeEventListener("wheel", showRail);
    window.removeEventListener("touchmove", showRail);
    window.removeEventListener("scroll", showRail);
    rail.remove();
  };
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
    search.delete("focus");
    // An explicit `offset` in the URL is an intentional position (timeline
    // month jump, deep link) and is always honored. A bare grid URL is the
    // back-navigation case: it rebuilds from the top so the renderer can
    // chain-load down to the user's saved scroll depth.
    return "/api/web/library?" + search.toString();
  },
  async (json, url, root) => {
    const preparingKey = url.pathname + url.search;
    let preparingAttempt = 0;
    if (json.preparing) {
      preparingAttempt = (preparingAttempts.get(preparingKey) || 0) + 1;
      preparingAttempts.set(preparingKey, preparingAttempt);
    } else {
      preparingAttempts.delete(preparingKey);
    }
    const preparingExhausted =
      Boolean(json.preparing) && preparingAttempt > PREPARING_RETRY_LIMIT;
    const explicitOffset = url.searchParams.has("offset");
    const focusId = url.searchParams.get("focus");
    const explicitPosition = explicitOffset || Boolean(focusId);
    const identity = gridPosKey(url);
    // Previous-state fast path: returning to a bare grid we already rendered
    // re-attaches that exact DOM and scroll depth — no fetch, no page
    // chaining, no scroll yank. (An explicit `offset` is an intentional new
    // position and never hits the cache.)
    const hit = explicitPosition ? null : gridCache.get(identity);
    if (hit) {
      root.replaceChildren();
      bindCardActions();
      root.append(hit.layout);
      const grid = hit.layout.querySelector(".library");
      syncMediaCardLayout(grid);
      observeMediaCardLayout(grid);
      document.title = hit.title;
      hit.infinite?.reattach();
      const stopSaving = makeScrollSaver(url, hit);
      let railCleanup = null;
      if (hit.timeline?.length > 1) {
        railCleanup = attachImageTimeline(hit.timeline, hit.params);
      }
      // The cached grid itself outlives navigation; only its document-level
      // listeners (scroll saver, rail) are released on the next view.
      window.__harbingerViewCleanup = () => {
        stopSaving();
        cleanupMediaCardLayout(grid);
        railCleanup?.();
      };
      // Hand the scroll position to the navigation core (it runs after this
      // renderer, so its own post-render scrollTo would otherwise win with 0).
      window.__mplexViewScroll = hit.scrollY || 0;
      requestAnimationFrame(() => requestAnimationFrame(() => window.scrollTo(0, hit.scrollY || 0)));
      return;
    }
    // A month jump renders a different vantage point: the cached state for
    // this grid is stale from now on.
    if (explicitPosition) gridCache.delete(identity);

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
      empty.id = "library-empty-note";
      let emptyMessage = "No supported media or subfolders here.";
      if (json.preparing) {
        emptyMessage = preparingExhausted
          ? "This library's catalog is still being prepared. Reload the page to check again."
          : "Preparing this library's catalog. This page will refresh automatically.";
      }
      empty.textContent = emptyMessage;
      grid.append(empty);
    } else {
      renderItems(grid, json.items);
    }
    layout.append(grid);
    root.append(layout);
    syncMediaCardLayout(grid);
    observeMediaCardLayout(grid);
    document.title = `${json.library.name} · harbinger`;
    // The grid's fetch identity: exactly the query the user had (library +
    // folder + sort). Every paged fetch and timeline jump on this view
    // rebuilds from this — never from a later location.href.
    const gridParams = new URLSearchParams(url.search);
    gridParams.delete("view");
    gridParams.delete("offset");
    gridParams.delete("focus");
    // Scroll restore only applies to a bare grid URL (back navigation). An
    // explicit `offset` — a timeline month jump or deep link — wins over the
    // remembered depth, or clicking a month would just re-apply the old
    // scroll position.
    const savedPos = explicitPosition ? null : readGridPos(url);
    // The previous-state cache entry (bare grid URLs only): the rendered
    // layout, timeline, fetch identity, and — kept live by the scroll saver —
    // the depth the user last stood at.
    let entry = null;
    if (!explicitPosition && json.items?.length) {
      entry = {
        layout,
        title: document.title,
        timeline: Array.isArray(json.timeline) ? json.timeline : null,
        params: gridParams,
        infinite: null,
        scrollY: savedPos?.y || 0,
      };
      if (gridCache.size >= 3) gridCache.delete(gridCache.keys().next().value);
      gridCache.set(identity, entry);
    }
    const stopSaving = makeScrollSaver(url, entry);
    let infinite = null;
    if (json.nextOffset != null || focusId) {
      infinite = attachInfiniteScroll(root, gridParams, json.nextOffset, savedPos?.y ?? null, focusId);
      if (entry) entry.infinite = infinite;
      if (focusId) window.__mplexViewScroll = infinite.restore;
    } else if (savedPos) {
      window.__mplexViewScroll = savedPos.y;
      requestAnimationFrame(() => requestAnimationFrame(() => window.scrollTo(0, savedPos.y)));
    }
    // Re-check a warming catalog in place (no history entry) until it is
    // ready or the bounded attempts run out; navigation clears the timer.
    const preparingTimer =
      json.preparing && !preparingExhausted
        ? setTimeout(() => window.__mplexRefresh?.(), PREPARING_RETRY_MS)
        : null;
    // The library view owns no document-level state by default; the timeline
    // rail (images sorted by taken date) registers its removal on attach.
    const baseCleanup = () => {
      stopSaving();
      infinite?.cleanup();
      cleanupMediaCardLayout(grid);
      if (preparingTimer) clearTimeout(preparingTimer);
    };
    window.__harbingerViewCleanup = baseCleanup;
    if (Array.isArray(json.timeline) && json.timeline.length > 1) {
      const railCleanup = attachImageTimeline(json.timeline, gridParams);
      window.__harbingerViewCleanup = () => {
        baseCleanup();
        railCleanup();
      };
    }
  },
);
