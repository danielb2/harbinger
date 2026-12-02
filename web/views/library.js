// Library grid view — rendered client-side from GET /api/web/library.
// Watch pages, readers, overviews, and detail views 404 on this endpoint and
// fall back to the in-page HTML path (registered with fallbackHtml below).
import { renderItems, bindCardActions, esc } from "./cards.js";

const SORT_LABELS = {
  title: "Title",
  author: "Author",
  added: "Added",
  published: "Published",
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

function sortToolbar(library, sort, topLevel) {
  if (!topLevel || !sort) return null;
  const bar = document.createElement("div");
  bar.className = "library-sort-bar";
  bar.id = "library-sort-bar";
  const label = document.createElement("label");
  label.setAttribute("for", "library-sort");
  label.textContent = "Sort";
  const select = document.createElement("select");
  select.id = "library-sort";
  for (const option of sort.options || []) {
    const element = document.createElement("option");
    element.value = option;
    element.textContent =
      option === "status"
        ? library.kind === "movie" || library.kind === "tv"
          ? "Watched / unwatched"
          : "Read / unread"
        : SORT_LABELS[option] || option;
    if (option === sort.current) element.selected = true;
    select.append(element);
  }
  select.addEventListener("change", () => {
    const url = new URL(location.href);
    url.searchParams.set("sort", select.value);
    url.searchParams.delete("offset");
    window.__mplexNavigate?.(url.pathname + url.search);
  });
  bar.append(label, select);
  return bar;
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
    const hasMedia = url.searchParams.has("library") || url.searchParams.has("path") || url.searchParams.has("id");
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
    if (!topLevel) layout.append(breadcrumbNav(json.breadcrumbs));
    layout.append(sortToolbar(json.library, json.sort, topLevel));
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
