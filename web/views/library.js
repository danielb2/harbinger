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
      observer.observe(sentinel);
    }
    sentinel.dataset.nextOffset = String(offset);
    grid?.append(sentinel);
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
  },
  { fallbackHtml: true },
);
