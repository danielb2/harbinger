// Library grid view — rendered client-side from GET /api/web/library.
// Watch pages, readers, overviews, and detail views 404 on this endpoint and
// fall back to the in-page HTML path (registered with fallbackHtml below).
// Sorting lives in the top navbar (@rules.harbinger.library_sort_topbar).
import { renderItems, bindCardActions } from "./cards.js";

// Movies browse without breadcrumbs: a single up-navigation plus the
// current folder name. `crumbs` is the breadcrumb chain from the server;
// the last crumb is the current folder, the one before it the parent.
function movieFolderHeader(json) {
  const crumbs = json.breadcrumbs || [];
  const header = document.createElement("header");
  header.className = "library-folder-header";
  header.id = "library-folder-header";
  const up = document.createElement("a");
  up.className = "library-folder-up";
  up.id = "library-folder-up";
  up.setAttribute("data-spa-link", "");
  up.href =
    crumbs.length > 1 ? crumbs[crumbs.length - 2].href : `/?library=${json.library.id}`;
  up.setAttribute("aria-label", "Up to parent folder");
  up.title = "Up to parent folder";
  up.textContent = "‹";
  const title = document.createElement("h1");
  title.className = "library-folder-title";
  title.id = "library-folder-title";
  title.textContent = crumbs[crumbs.length - 1]?.label || "";
  header.append(up, title);
  return header;
}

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
  let sentinel = root.querySelector("#library-sentinel");
  const ensureSentinel = () => {
    if (sentinel) return sentinel;
    sentinel = document.createElement("div");
    sentinel.id = "library-sentinel";
    sentinel.style.cssText = "grid-column:1/-1;height:1px";
    root.querySelector(".library")?.append(sentinel);
    return sentinel;
  };
  const syncSentinel = (offset) => {
    if (offset == null) {
      sentinel?.remove();
      sentinel = null;
      observer.disconnect();
      return;
    }
    ensureSentinel().dataset.nextOffset = String(offset);
  };
  let loading = false;
  const loadMore = async () => {
    if (loading || !sentinel?.dataset.nextOffset) return;
    loading = true;
    try {
      const url = new URL(location.href);
      url.searchParams.set("offset", sentinel.dataset.nextOffset);
      const response = await fetch("/api/web/library?" + url.search, {
        cache: "no-store",
        credentials: "same-origin",
      });
      if (!response.ok) {
        window.__mplexShowConnectionLost?.("Could not load more items.");
        return;
      }
      const payload = await response.json();
      const grid = root.querySelector(".library");
      const newSentinel = grid?.querySelector("#library-sentinel");
      renderItems(grid, payload.items || []);
      if (newSentinel) newSentinel.remove();
      syncSentinel(payload.nextOffset ?? null);
    } catch (_) {
      window.__mplexShowConnectionLost?.("Could not load more items.");
    } finally {
      loading = false;
    }
  };
  const observer = new IntersectionObserver(
    (entries) => {
      if (entries.some((entry) => entry.isIntersecting)) loadMore();
    },
    { rootMargin: "800px 0px" },
  );
  syncSentinel(nextOffset);
  if (sentinel) observer.observe(sentinel);
  window.__mplexLibraryInfiniteLoadMore = loadMore;
  void params;
}

window.__harbingerRegisterView(
  (url) => {
    if (url.pathname !== "/") return null;
    // Item pages address a single item by its `?id=` and are server-rendered;
    // the library data route 404s for them, so only folder navigation
    // (`?library=` / `?path=`) claims this view. Bare `?id=` falls through to
    // the in-page HTML path with no 404 probe.
    const hasMedia = url.searchParams.has("library") || url.searchParams.has("path");
    if (!hasMedia) return null;
    // Book overviews are handled by the books view.
    if (url.searchParams.get("view") === "overview" && url.searchParams.has("id")) return null;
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
    const topLevel = (json.breadcrumbs || []).length === 0;
    if (!topLevel) {
      if (json.library?.kind === "movie") layout.append(movieFolderHeader(json));
      else layout.append(breadcrumbNav(json.breadcrumbs));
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
