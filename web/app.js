// Harbinger true client-side SPA entry.
//
// One static shell (index.html + styles.css) plus this module. The shell's
// chrome (library links, build version) is populated from GET /api/web/shell.
// In-page navigation fetches /api/web/* JSON for the view registered for the
// URL and draws it into <main id="app">. Every app view is a client module
// under web/views/; there is no server-rendered HTML fallback. Navigation,
// forms, and history therefore never trigger a full document load.

if (window.__harbingerSpaBooted) throw new Error("Harbinger app module loaded twice.");
window.__harbingerSpaBooted = true;

import {
  currentMediaInfoButton,
  refreshMediaInfoPanel,
  renderItems,
  showShortcutsDialog,
  toggleMediaInfoDialog,
} from "./views/cards.js";

const isTyping = target =>
  target instanceof Element && !!target.closest("input, textarea, select, [contenteditable='true']");

let _appRootEl = null;
// Hold a stable reference to the shell's content node so a later navigation
// always finds it even while a view temporarily owns the DOM inside it.
const appRoot = () => {
  if (!_appRootEl) _appRootEl = document.getElementById("app");
  return _appRootEl;
};
const shellElement = () => document.querySelector(".app-shell");

// Photo and image-library video views own their complete keyboard maps. Every
// other surface shares these two keys; the rows describe only controls that
// actually exist in the current view.
const mediaShortcutRows = (root, infoButton) => {
  const rows = [];
  if (root?.classList.contains("reader-page")) {
    rows.push({
      id: "reader-shortcut-navigation",
      label: "Previous / next page",
      value: "← / →",
    });
  }
  if (root?.querySelector("video")) {
    rows.push(
      { id: "video-shortcut-theater", label: "Theatrical mode", value: "T" },
      { id: "video-shortcut-navigation", label: "Video navigation / seek", value: "← / →" },
      { id: "video-shortcut-play", label: "Play / pause", value: "Space" },
      { id: "video-shortcut-fullscreen", label: "Fullscreen", value: "F" },
    );
  }
  if (infoButton) {
    rows.push({ id: "media-shortcut-info", label: "Information", value: "I" });
  }
  rows.push({ id: "media-shortcut-help", label: "Keyboard shortcuts", value: "?" });
  return rows;
};

document.addEventListener("keydown", (event) => {
  if (
    event.defaultPrevented ||
    event.metaKey ||
    event.ctrlKey ||
    event.altKey ||
    isTyping(event.target) ||
    document.querySelector("dialog[open]") ||
    appRoot()?.querySelector("#photo-view")
  ) {
    return;
  }
  const key = String(event.key).toLowerCase();
  if (event.key !== "?" && key !== "i") return;
  const root = appRoot();
  const infoButton = currentMediaInfoButton(root);
  if (event.key === "?") {
    event.preventDefault();
    showShortcutsDialog(mediaShortcutRows(root, infoButton));
    return;
  }
  if (!infoButton) return;
  event.preventDefault();
  toggleMediaInfoDialog(infoButton);
});

let navigationSequence = 0;
let activeController = null;
let pendingRetry = null;
let lastScrollSave = 0;
let shellData = null;

// A view fetch must never hang the UI. If the server does not answer within
// this budget the request is aborted and the navigation is retried a bounded
// number of times, so a wedged server request self-heals instead of freezing
// the view on `spa-loading` forever. The client never waits on a stalled
// request either (@rules.harbinger.interactive_priority).
const VIEW_FETCH_TIMEOUT_MS = 12000;
const VIEW_FETCH_MAX_RETRIES = 2;

// JSON view registry. Every view module registers its renderer here:
//   window.__harbingerRegisterView(matcher, renderer)
// matcher:  (url: URL) => string | null  — the /api/web/* JSON URL to fetch
// renderer: async (json, url, root) => void
// There is no server-HTML fallback: every UI URL is answered by a registered
// view module from /api/web/* JSON.
const viewRegistry = new Map();
window.__harbingerRegisterView = (matcher, renderer) =>
  viewRegistry.set(matcher, { renderer });
// Every registered view that claims this URL, in registration order. Item
// URLs (`/?id=`) are not claimed here: the router resolves them through the
// item registry below instead of probing every kind's endpoint.
const viewFor = url => {
  const matches = [];
  for (const [matcher, view] of viewRegistry) {
    const jsonUrl = matcher(url);
    if (jsonUrl) matches.push({ ...view, jsonUrl });
  }
  return matches;
};

// Item views: a bare `/?id=` URL resolves with one request — the server's
// /api/web/item classifies the item and redirects to its kind's endpoint —
// and the redirect target picks the renderer. Item kinds never probe each
// other's endpoints (@rules.harbinger.ui_failure_feedback: no repeated
// requests that only produce 404s).
const itemViews = new Map();
window.__harbingerRegisterItemView = (jsonPath, renderer) =>
  itemViews.set(jsonPath, { renderer });

// Only paths the server actually serves as UI documents: "/" and
// "/settings". The legacy /books/ and /library/ document prefixes are gone
// (MID-only addressing: items live at /?id=<mid>), and the server answers
// them with 404, so the SPA must not intercept them.
const isUiPath = pathname =>
  pathname === "/" ||
  pathname === "/settings" ||
  pathname.startsWith("/settings/");

const isUiUrl = url => {
  if (url.origin !== location.origin) return false;
  const path = url.pathname;
  if (path === "/auth" || path.startsWith("/auth/")) return false;
  if (path === "/web" || path.startsWith("/web/")) return false;
  if (path === "/api" || path.startsWith("/api/")) return false;
  if (path === "/favicon.ico") return false;
  return isUiPath(path);
};

const statusElement = () => {
  let element = document.getElementById("spa-status");
  if (!element) {
    element = document.createElement("div");
    element.id = "spa-status";
    element.className = "spa-status";
    element.setAttribute("role", "status");
    element.setAttribute("aria-live", "polite");
    element.hidden = true;
    document.body.append(element);
  }
  return element;
};

const clearStatus = () => {
  pendingRetry = null;
  const element = document.getElementById("spa-status");
  if (element) {
    element.hidden = true;
    element.replaceChildren();
  }
};

// connection: the banner reports that Harbinger itself is unreachable.
// Request-level failures (an HTTP 500 from a running server) stay request
// banners: they are not dismissed by connection recovery and their message
// must not claim the server is down.
const showStatus = (message, retry, connection = false) => {
  const element = statusElement();
  element.replaceChildren();
  element.classList.toggle("is-connection", connection);
  const text = document.createElement("span");
  text.className = "spa-status-text";
  text.textContent = message;
  element.append(text);
  if (typeof retry === "function") {
    pendingRetry = retry;
    const button = document.createElement("button");
    button.type = "button";
    button.id = "spa-status-retry";
    button.className = "btn-pill";
    button.textContent = "Retry";
    button.addEventListener("click", () => {
      clearStatus();
      retry();
    });
    element.append(button);
  }
  element.hidden = false;
};

const windowOnlineRetry = () => {
  const retry = pendingRetry;
  if (!retry) return;
  pendingRetry = null;
  clearStatus();
  retry();
};
window.addEventListener("online", windowOnlineRetry);

const saveScrollState = () => {
  const state = Object.assign({}, history.state || {}, {
    scrollY: Math.round(window.scrollY),
  });
  try {
    history.replaceState(state, "", location.href);
  } catch (_) {}
};

window.addEventListener(
  "scroll",
  () => {
    const now = Date.now();
    if (now - lastScrollSave < 150) return;
    lastScrollSave = now;
    saveScrollState();
  },
  { passive: true },
);

const activeLibrary = (url) => {
  if (url.pathname !== "/") return null;
  const value = url.searchParams.get("library");
  if (value === null) return null;
  const index = Number(value);
  return Number.isFinite(index) ? index : null;
};

// @rules.harbinger.library_sort_topbar — sort lives in the top navbar and the
// options vary with the active media type.
const SORT_OPTIONS = {
  movie: ["title", "added", "published", "status", "size"],
  tv: ["title", "added", "published", "status", "size"],
  // Photos have no read status; their "published" slot is the EXIF taken date.
  images: ["title", "added", "published", "size"],
  books: ["title", "author", "added", "published", "status", "size"],
  audiobooks: ["title", "author", "added", "published", "status", "size"],
};
const SORT_LABELS = {
  title: "Title A–Z",
  author: "Author A–Z",
  added: "Recently added",
  published: "Publication date",
  status: "Status",
  size: "File size",
};
const sortLabel = (value, kind) => {
  if (kind === "images") {
    if (value === "title") return "Filename A–Z";
    if (value === "published") return "Taken date";
  }
  if (value === "status") {
    return kind === "movie" || kind === "tv" ? "Watched / unwatched" : "Read / unread";
  }
  return SORT_LABELS[value] || value;
};

// Per-library sort memory: a grid opened without an explicit `sort` param
// reuses the sort the user last chose for that library (localStorage — the
// URL is the source of truth once a sort is chosen in a session).
const rememberedSort = (library, kind) => {
  const options = kind && SORT_OPTIONS[kind];
  if (library === null || !options) return null;
  let saved = null;
  try {
    saved = localStorage.getItem(`hb-sort:${library}`);
  } catch (_) {}
  return saved && options.includes(saved) ? saved : null;
};
const applyRememberedSort = (url) => {
  if (url.searchParams.has("sort") || !isTopLevelGrid(url)) return;
  const library = activeLibrary(url);
  if (library === null) return;
  const kind =
    (shellData?.libraries || []).find((item) => item.id === library)?.kind || null;
  const saved = rememberedSort(library, kind);
  if (saved) url.searchParams.set("sort", saved);
};

// A top-level library grid: a bare `/?library=N` selection, no item/path/play
// parameters.
const isTopLevelGrid = (url) => {
  if (url.pathname !== "/" || activeLibrary(url) === null) return false;
  return !["path", "id", "play", "episode", "season", "view", "chapter", "at", "char", "last"].some(
    (param) => url.searchParams.has(param),
  );
};

const updateTopbarSort = (url) => {
  const wrap = document.getElementById("topbar-sort");
  const select = document.getElementById("topbar-library-sort");
  if (!wrap || !select) return;
  const library = activeLibrary(url);
  const kind =
    library !== null
      ? (shellData?.libraries || []).find((item) => item.id === library)?.kind
      : null;
  const options = kind && isTopLevelGrid(url) ? SORT_OPTIONS[kind] : null;
  if (!options) {
    wrap.hidden = true;
    select.dataset.kind = "";
    return;
  }
  if (select.dataset.kind !== kind) {
    select.replaceChildren(
      ...options.map((value) => {
        const option = document.createElement("option");
        option.value = value;
        option.textContent = sortLabel(value, kind);
        return option;
      }),
    );
    select.dataset.kind = kind;
  }
  const current = url.searchParams.get("sort") || "title";
  select.value = options.includes(current) ? current : options[0];
  wrap.hidden = false;
};

const bindTopbarSort = () => {
  const select = document.getElementById("topbar-library-sort");
  if (!select || select.dataset.harbingerBound) return;
  select.dataset.harbingerBound = "1";
  select.addEventListener("change", () => {
    const url = new URL(location.href);
    url.searchParams.set("sort", select.value);
    url.searchParams.delete("offset");
    const library = activeLibrary(new URL(location.href));
    if (library !== null) {
      try {
        localStorage.setItem(`hb-sort:${library}`, select.value);
      } catch (_) {}
    }
    window.__mplexNavigate?.(url.pathname + url.search);
  });
};

const syncPhotoFullscreen = (photoMode) => {
  if (photoMode || !document.body.classList.contains("photo-fullscreen")) return;
  document.body.classList.remove("photo-fullscreen");
  const exit = document.exitFullscreen?.();
  exit?.catch(() => {});
};

const updateChrome = (url) => {
  const library = activeLibrary(url);
  document.querySelectorAll(".sidebar-library").forEach((link) => {
    let linkLibrary = null;
    try {
      linkLibrary = activeLibrary(new URL(link.getAttribute("href"), location.href));
    } catch (_) {}
    link.classList.toggle("active", library !== null && linkLibrary === library);
  });
  const homeLink = document.getElementById("sidebar-home-link");
  if (homeLink) homeLink.classList.toggle("active", url.pathname === "/" && library === null);

  const isSettings = url.pathname === "/settings";
  const tab = url.searchParams.get("tab") || "general";
  document.querySelectorAll(".sidebar-sublink").forEach((link) => {
    let active = false;
    try {
      const linkUrl = new URL(link.getAttribute("href"), location.href);
      active =
        isSettings &&
        linkUrl.pathname === "/settings" &&
        (linkUrl.searchParams.get("tab") || "general") === tab;
    } catch (_) {}
    link.classList.toggle("active", active);
  });
  document.querySelector(".sidebar-settings")?.classList.toggle("active", isSettings);

  updateTopbarSort(url);
  const search = document.getElementById("global-media-search");
  if (search && document.activeElement !== search) {
    search.value =
      url.pathname === "/" ? url.searchParams.get("search") || "" : "";
  }
  document.getElementById("global-search-clear")?.classList.toggle(
    "is-visible",
    Boolean(search && search.value),
  );

  const root = appRoot();
  const photoMode = Boolean(root?.querySelector("#photo-view"));
  document.body.classList.toggle("photo-mode", photoMode);
  syncPhotoFullscreen(photoMode);
  document.body.classList.toggle(
    "photo-controls-visible",
    photoMode && !root?.querySelector("#photo-view.controls-hidden"),
  );
  document.body.classList.remove("photo-search-open");
  const hasPlayer = Boolean(root?.querySelector(".player-card, video, audio"));
  document.body.classList.toggle("has-player", hasPlayer);
  // Theater mode is a video concept: the button stays hidden (and `t` is a
  // no-op) on audiobook pages, which have no video to enlarge.
  const hasVideo = Boolean(root?.querySelector("video"));
  document.body.classList.toggle("has-video", hasVideo);
  const readerMode = Boolean(root?.classList.contains("reader-page"));
  document.body.classList.toggle("reader-mode", readerMode);
  // The reader page arrives as a server document with <body class="reader-body">
  // whose stylesheet sets `overflow: hidden` (paginated reader, no window
  // scroll). The JSON-view path below never replaces body attributes, so the
  // class must be re-synced here too — otherwise leaving the reader through a
  // client-rendered view leaves the whole app unscrollable.
  document.body.classList.toggle("reader-body", readerMode);
  document.querySelector("#mobile-drawer-backdrop")?.classList.remove("is-open");
  shellElement()?.classList.remove("mobile-drawer-open");
  const imageLibraryVideo = Boolean(root?.querySelector(".image-library-video-view"));
  if (!hasPlayer || !hasVideo || imageLibraryVideo) {
    shellElement()?.classList.remove("theater-mode");
    document.body.classList.remove("theatre-mode");
  }
  window.__mplexShellInit?.();
};

const renderNotFound = (url, push) => {
  const target = appRoot();
  if (!target) return;
  syncPhotoFullscreen(false);
  target.className = "spa-view";
  // Leaving a reader page must not keep its locked-scroll body state.
  document.body.classList.remove("reader-mode", "reader-body");
  document.body.classList.remove("photo-mode", "photo-search-open");
  target.innerHTML =
    '<section class="library" id="mplex-not-found"><h1 id="mplex-not-found-title">Not found</h1><p class="note" id="mplex-not-found-message">That media is no longer available. It may have been moved or deleted.</p><p><a class="ctrl-btn" id="mplex-not-found-home" data-spa-link href="/">Back to home</a></p></section>';
  document.title = "Not found · harbinger";
  if (push) history.pushState({ scrollY: 0 }, "", url);
  window.scrollTo(0, 0);
};

// Populates the static shell chrome from /api/web/shell.
const buildShellChrome = async () => {
  const response = await fetch("/api/web/shell", { cache: "no-store" });
  if (!response.ok) throw new Error(`shell ${response.status}`);
  shellData = await response.json();

  const links = document.getElementById("sidebar-library-links");
  if (links) {
    links.replaceChildren();
    for (const library of shellData.libraries || []) {
      const link = document.createElement("a");
      link.className = "sidebar-link sidebar-library";
      link.setAttribute("data-spa-link", "");
      link.href = library.href;
      const icon = document.createElement("span");
      icon.className = "sidebar-icon";
      icon.innerHTML = library.icon || "";
      const label = document.createElement("span");
      label.id = `sidebar-library-${library.id}`;
      label.textContent = library.name;
      link.append(icon, label);
      links.append(link);
    }
  }

  bindTopbarSort();
  const version = document.getElementById("sidebar-version");
  if (version) {
    const name = document.getElementById("sidebar-version-name");
    const commit = document.getElementById("sidebar-version-commit");
    const compact = document.getElementById("sidebar-version-compact");
    // The sidebar identifies the product and build; the configured server
    // name is the Plex identity (shown in Settings), not the sidebar label.
    const display = "Harbinger";
    if (name) name.textContent = display;
    if (commit) {
      commit.textContent = `v${shellData.version} · ${shellData.commit}`;
      commit.title = `${shellData.version} · ${shellData.commit}`;
    }
    if (compact) compact.textContent = `v${shellData.version}`;
    version.title = `${display} v${shellData.version} (${shellData.commit})`;
  }
};

const notFoundError = Object.assign(new Error("not found"), { name: "NotFound" });

const fetchJson = async (url, signal) => {
  const response = await fetch(url, {
    cache: "no-store",
    credentials: "same-origin",
    redirect: "follow",
    signal,
  });
  if (response.status === 401) {
    window.location.assign("/auth");
    throw new Error("authentication required");
  }
  if (response.status === 404) {
    throw notFoundError;
  }
  if (!response.ok) {
    // Carry the status so callers can tell a running server that errored
    // (HTTP 500) from a real network failure.
    const error = new Error(`HTTP ${response.status}`);
    error.status = response.status;
    throw error;
  }
  return response.json();
};

// Resolve one item's view with a single request: /api/web/item classifies
// the item and redirects to its kind's endpoint, and the redirect target
// names the registered item view. A 404 means the item is genuinely gone.
const fetchItemView = async (pageUrl, signal) => {
  const response = await fetch(`/api/web/item?${pageUrl.searchParams.toString()}`, {
    cache: "no-store",
    credentials: "same-origin",
    redirect: "follow",
    signal,
  });
  if (response.status === 401) {
    window.location.assign("/auth");
    throw new Error("authentication required");
  }
  if (response.status === 404) throw notFoundError;
  if (!response.ok) {
    // Carry the status so callers can tell a running server that errored
    // (HTTP 500) from a real network failure.
    const error = new Error(`HTTP ${response.status}`);
    error.status = response.status;
    throw error;
  }
  const json = await response.json();
  const view = itemViews.get(new URL(response.url).pathname);
  if (!view) throw notFoundError;
  return { json, view };
};

const navigate = async (
  url,
  { push = false, restoreScroll = false, scrollY = 0, keepScroll = false, method = "GET", body = null } = {},
  attempt = 0,
) => {
  const sequence = ++navigationSequence;
  activeController?.abort();
  const controller = new AbortController();
  activeController = controller;
  // Abort the fetch if the server stops answering, so a wedged request cannot
  // pin the view. `timedOut` distinguishes this self-inflicted abort from a
  // user navigation aborting this one.
  let timedOut = false;
  const fetchTimeout = setTimeout(() => {
    timedOut = true;
    controller.abort();
  }, VIEW_FETCH_TIMEOUT_MS);
  clearStatus();
  document.documentElement.classList.add("spa-loading");
  try {
    const pageUrl = new URL(url, location.href);
    // @rules.harbinger.library_context_nav — opening an item never moves the
    // navigation chrome: an id-addressed item URL (no library of its own)
    // inherits the library context of the page it was navigated from. From a
    // library grid the item page keeps that library active; from Home it
    // stays on Home. URLs that already carry a library (cross-references,
    // folder views) are left untouched. The inheritance lives here, not in
    // the click handler, so every path — link clicks and a view's internal
    // navigation — inherits alike.
    if (
      pageUrl.pathname === "/" &&
      !pageUrl.searchParams.has("library") &&
      pageUrl.searchParams.has("id")
    ) {
      const current = new URLSearchParams(location.search);
      const currentLibrary = current.get("library");
      if (currentLibrary !== null) {
        pageUrl.searchParams.set("library", currentLibrary);
        // Carry the grid's folder so the item's back link restores where the
        // user was, not the item's own folder. Sort stays out of item URLs:
        // a bare grid re-applies the per-library remembered sort, and the
        // item's prev/next walk its default order.
        const currentPath = current.get("path");
        if (currentPath) pageUrl.searchParams.set("path", currentPath);
      }
    }
    applyRememberedSort(pageUrl);
    if (method !== "GET") {
      // A non-GET form action (the few non-native forms): post it, then
      // render the redirect target through the normal JSON view path.
      const response = await fetch(url, {
        method,
        body,
        credentials: "same-origin",
        redirect: "follow",
        cache: "no-store",
        signal: controller.signal,
      });
      if (sequence !== navigationSequence) return;
      const responseUrl = response.url || String(url);
      let target;
      try {
        target = new URL(responseUrl);
      } catch (_) {
        target = new URL(String(url), location.href);
      }
      if (response.status === 401 || target.pathname.startsWith("/auth")) {
        window.location.assign("/auth");
        return;
      }
      if (!response.ok) {
        showStatus(`Harbinger could not complete that request (${response.status}).`, () =>
          navigate(url, { push, restoreScroll, scrollY, keepScroll, method, body }),
        );
        return;
      }
      return navigate(responseUrl, { push, restoreScroll, scrollY, keepScroll });
    }
    let json = null;
    let renderedView = null;
    let firstError = null;
    if (
      pageUrl.pathname === "/" &&
      pageUrl.searchParams.has("id") &&
      !pageUrl.searchParams.has("view")
    ) {
      // A bare item URL: one resolution request decides the view. The server
      // classifies the item and redirects to its kind's endpoint, so no kind
      // probes another's endpoint and a URL that addresses one kind never
      // emits 404s for the others (@rules.harbinger.ui_failure_feedback).
      try {
        const resolved = await fetchItemView(pageUrl, controller.signal);
        json = resolved.json;
        renderedView = resolved.view;
      } catch (error) {
        // A silent 404: the item is genuinely gone — leave `json` null so the
        // not-found view renders below. Any other error (auth, 5xx, abort)
        // surfaces once resolution is done.
        if (error?.name !== "NotFound") firstError = error;
      }
    } else {
      const views = viewFor(pageUrl);
      const probed = await Promise.allSettled(
        views.map(async (view) => ({
          view,
          json: await fetchJson(view.jsonUrl, controller.signal),
        })),
      );
      for (const result of probed) {
        if (result.status === "fulfilled") {
          if (json === null) {
            json = result.value.json;
            renderedView = result.value.view;
          }
          continue;
        }
        // A silent 404: another claimed view may still answer this URL. Any
        // other error (auth, 5xx, abort) surfaces once probing is done.
        if (result.reason?.name !== "NotFound" && firstError === null) {
          firstError = result.reason;
        }
      }
    }
    if (firstError) throw firstError;
    if (json === null || !renderedView) {
      // No registered view answered: the item or page is genuinely gone.
      renderNotFound(pageUrl.href, push);
      return;
    }
    if (sequence !== navigationSequence) return;
    const target = appRoot();
    if (!target) throw new Error("The app shell is missing.");
    window.__mplexBookGeneration = (Number(window.__mplexBookGeneration) || 0) + 1;
    window.__harbingerViewCleanup?.();
    window.__harbingerDashboardCleanup?.();
    target.id = "app";
    target.className = "spa-view";
    try {
      await renderedView.renderer(json, pageUrl, target);
    } catch (error) {
      console.error(`[harbinger] failed to render view for ${pageUrl}:`, error);
      throw Object.assign(
        new Error("This view could not be rendered. Use Retry to try again."),
        { viewError: true },
      );
    }
    refreshMediaInfoPanel(target.querySelector("#photo-view-info"));
    updateChrome(pageUrl);
    if (push) history.pushState({ scrollY: 0 }, "", pageUrl);
    // A rendered view may own the scroll position (grid previous-state
    // restore); otherwise the navigation options decide.
    const viewScroll = window.__mplexViewScroll;
    delete window.__mplexViewScroll;
    const scrollTop = viewScroll ?? options_scrollTop(restoreScroll, keepScroll, scrollY);
    if (typeof viewScroll?.then === "function") {
      const resolvedScroll = await viewScroll;
      if (sequence !== navigationSequence) return;
      requestAnimationFrame(() => window.scrollTo(0, resolvedScroll));
    } else {
      requestAnimationFrame(() =>
        requestAnimationFrame(() => window.scrollTo(0, scrollTop)),
      );
    }
    return;
  } catch (error) {
    if (timedOut && error?.name === "AbortError") {
      // The server stopped answering mid-navigation. Retry a bounded number
      // of times so a transient stall self-heals; GET only, so a retry can
      // never double-submit a non-idempotent action. If it persists, surface
      // an actionable banner instead of freezing on the spinner.
      const retryOptions = { push, restoreScroll, scrollY, keepScroll, method, body };
      if (method === "GET" && attempt < VIEW_FETCH_MAX_RETRIES && sequence === navigationSequence) {
        return navigate(url, retryOptions, attempt + 1);
      }
      showStatus(
        "Harbinger did not respond in time.",
        () => navigate(url, retryOptions),
        true,
      );
      return;
    }
    if (error?.name === "AbortError" || error?.name === "NotFound") return;
    if (error?.viewError) {
      showStatus(error.message, () =>
        navigate(url, { push, restoreScroll, scrollY, keepScroll, method, body }),
      );
    } else if (typeof error?.status === "number") {
      // The server answered — it is running, this request just failed.
      showStatus(`Harbinger could not complete that request (HTTP ${error.status}).`, () =>
        navigate(url, { push, restoreScroll, scrollY, keepScroll, method, body }),
      );
    } else {
      showStatus(
        "Lost connection to Harbinger. Check that the server is running.",
        () => navigate(url, { push, restoreScroll, scrollY, keepScroll, method, body }),
        true,
      );
    }
  } finally {
    clearTimeout(fetchTimeout);
    if (sequence === navigationSequence) {
      document.documentElement.classList.remove("spa-loading");
    }
  }
};

const options_scrollTop = (restoreScroll, keepScroll, scrollY) =>
  restoreScroll ? Number(scrollY) || 0 : keepScroll ? Number(window.scrollY) || 0 : 0;

window.__mplexNavigate = (url) => navigate(url, { push: true });
window.__mplexRefresh = () => navigate(location.href, { push: false, keepScroll: true });
window.__mplexShowConnectionLost = (message) =>
  showStatus(
    message || "Lost connection to Harbinger.",
    () => navigate(location.href, { push: false, keepScroll: true }),
    true,
  );
// Connection recovery only dismisses a connection-lost banner. A request
// banner (HTTP error, render failure) stays until its Retry succeeds, so a
// healthy data fetch never swallows an actionable failure.
window.__mplexShowConnected = () => {
  const element = document.getElementById("spa-status");
  if (element?.classList.contains("is-connection")) clearStatus();
};

window.addEventListener("click", (event) => {
  if (
    event.defaultPrevented ||
    event.button !== 0 ||
    event.metaKey ||
    event.ctrlKey ||
    event.shiftKey ||
    event.altKey
  ) {
    return;
  }
  const link = event.target.closest("a[href]");
  if (!link) return;
  if (event.target.closest("#photo-view button")) return;
  if (link.target || link.hasAttribute("download") || link.hasAttribute("data-spa-native")) return;
  let targetUrl;
  try {
    targetUrl = new URL(link.href, location.href);
  } catch (_) {
    return;
  }
  if (targetUrl.hash && targetUrl.pathname === location.pathname && targetUrl.search === location.search) return;
  if (!isUiUrl(targetUrl)) return;
  if (link.closest("#global-media-search-results")) {
    const library = link.closest(".media-card")?.dataset.library;
    const currentLibrary = activeLibrary(new URL(location.href));
    if (
      currentLibrary !== null &&
      library !== undefined &&
      !link.closest(".media-card-related") &&
      !targetUrl.searchParams.has("library")
    ) {
      // A library-origin navbar search jumps to the result's library. Home-
      // origin searches and cross-references keep their own context.
      targetUrl.searchParams.set("library", library);
    }
    const input = document.querySelector("#global-media-search");
    if (input) {
      input.value = "";
      input.blur();
    }
    document.querySelector("#global-search-clear")?.classList.remove("is-visible");
    window.__mplexHideGlobalSearchResults?.();
  }
  // The library-context inheritance lives in navigate(), so every navigation
  // path inherits alike (@rules.harbinger.library_context_nav).
  event.preventDefault();
  navigate(targetUrl.href, { push: true });
});

window.addEventListener("submit", (event) => {
  if (event.defaultPrevented) return;
  const form = event.target;
  if (!(form instanceof HTMLFormElement)) return;
  if (form.method === "dialog" || form.target || form.hasAttribute("data-spa-native")) return;
  const submitter = event.submitter;
  const action = new URL(
    submitter?.getAttribute("formaction") || form.getAttribute("action") || location.href,
    location.href,
  );
  if (!isUiUrl(action) || action.pathname === "/settings/plex/start") return;
  event.preventDefault();
  const method = (submitter?.getAttribute("formmethod") || form.method || "get").toUpperCase();
  const data = new FormData(form);
  if (submitter?.name) data.append(submitter.name, submitter.value);
  if (method === "GET") {
    const target = new URL(action);
    target.search = new URLSearchParams(data).toString();
    navigate(target.href, { push: true });
    return;
  }
  const body = (form.enctype || "").includes("multipart")
    ? data
    : new URLSearchParams(data);
  navigate(action.href, { push: true, method: "POST", body });
});

window.addEventListener("popstate", (event) => {
  // Grids remember their own scroll depth (library.js); prefer that over the
  // history entry's state so back/forward land where the user left off.
  const gridPos = window.__hbGridPosRead?.(location.href);
  navigate(location.href, {
    push: false,
    restoreScroll: true,
    scrollY: gridPos?.y ?? (Number(event.state?.scrollY) || 0),
  });
});

window.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && pendingRetry) clearStatus();
});

// Shell behavior: sidebar collapse, mobile drawer, theater mode, fullscreen,
// match drawers, and the omnipresent global media search.
(() => {
  const shellState = { drawer: false };
  const shell = () => document.querySelector(".app-shell");
  const setTheater = (active) => {
    const root = shell();
    // Video only: theater is meaningless on audiobook pages and redundant in
    // the image library's full-screen photo-style viewer.
    if (!root || !root.querySelector("video")) return;
    if (root.querySelector(".image-library-video-view")) {
      root.classList.remove("theater-mode");
      document.body.classList.remove("theatre-mode");
      return;
    }
    root.classList.toggle("theater-mode", active);
    document.body.classList.toggle("theatre-mode", active);
    root.querySelectorAll("article").forEach((article) => {
      article.classList.toggle("theatre-card", active && !!article.querySelector(".player-card"));
    });
    document.querySelectorAll("[data-theater-toggle], .theatre-button").forEach((button) => {
      button.setAttribute("aria-pressed", String(active));
      const label = button.querySelector(".theater-label");
      if (label) label.textContent = active ? "Exit Theater" : button.id === "btn-topbar-theater" ? "Theatrical" : "Theater";
    });
    const badge = document.querySelector("#stage-mode-badge");
    if (badge) badge.textContent = active ? "Theatrical View" : "Standard View";
  };
  const setDrawer = (open) => {
    shellState.drawer = open;
    shell()?.classList.toggle("mobile-drawer-open", open);
    document.querySelector("#mobile-drawer-backdrop")?.classList.toggle("is-open", open);
    document.querySelector("#mobile-menu-btn")?.setAttribute("aria-expanded", String(open));
  };
  const setCollapsed = (collapsed) => {
    const root = shell();
    if (!root) return;
    root.classList.toggle("sidebar-collapsed", collapsed);
    try {
      localStorage.setItem("mplex-sidebar-collapsed", collapsed ? "true" : "false");
    } catch (_) {}
    document.querySelectorAll(".sidebar-toggle, [data-sidebar-collapse]").forEach((button) =>
      button.setAttribute("aria-expanded", String(!collapsed)),
    );
  };
  const initShell = () => {
    const root = shell();
    if (!root) return;
    let collapsed = false;
    try {
      collapsed = localStorage.getItem("mplex-sidebar-collapsed") === "true";
    } catch (_) {}
    root.classList.toggle("sidebar-collapsed", collapsed);
    document.querySelectorAll(".sidebar-toggle, [data-sidebar-collapse]").forEach((button) =>
      button.setAttribute("aria-expanded", String(!collapsed)),
    );
    setDrawer(false);
    const active = root.classList.contains("theater-mode");
    document.querySelectorAll("[data-theater-toggle], .theatre-button").forEach((button) =>
      button.setAttribute("aria-pressed", String(active)),
    );
  };
  window.__mplexShellInit = initShell;
  window.__mplexSetTheater = setTheater;
  window.__mplexToggleTheater = () => setTheater(!shell()?.classList.contains("theater-mode"));
  // Mobile fullscreen: on touch devices the <video> element itself must enter
  // fullscreen so the OS rotates the screen to the video's orientation — a
  // container element cannot. iOS uses webkitEnterFullscreen (native
  // controls); other touch devices use requestFullscreen on the video, with
  // a temporary `controls` attribute so playback controls stay reachable.
  const togglePlayerFullscreen = (card) => {
    const video = card?.querySelector("video");
    if (document.fullscreenElement || video?.webkitDisplayingFullscreen) {
      if (video?.webkitExitFullscreen) video.webkitExitFullscreen();
      else document.exitFullscreen?.();
      return;
    }
    if (video?.webkitEnterFullscreen) {
      video.webkitEnterFullscreen();
      return;
    }
    const coarsePointer = !!(window.matchMedia && window.matchMedia("(pointer: coarse)").matches);
    if (coarsePointer && video?.requestFullscreen) {
      if (!video.hasAttribute("controls")) {
        video.setAttribute("controls", "");
        video.setAttribute("data-hb-controls", "");
      }
      video.requestFullscreen().catch(() => {});
      return;
    }
    card?.requestFullscreen?.().catch(() => video?.requestFullscreen?.());
  };
  // Leaving fullscreen: drop the temporary `controls` we added for Android
  // video-fullscreen so the custom control bar returns.
  document.addEventListener("fullscreenchange", () => {
    document
      .querySelectorAll(".player-card video[data-hb-controls]")
      .forEach((video) => {
        video.removeAttribute("data-hb-controls");
        video.removeAttribute("controls");
      });
  });
  document.addEventListener("click", (event) => {
    if (event.target.closest?.(".sidebar-toggle, [data-sidebar-collapse]")) {
      event.preventDefault();
      setCollapsed(!shell()?.classList.contains("sidebar-collapsed"));
      return;
    }
    if (event.target.closest?.("#mobile-menu-btn")) {
      event.preventDefault();
      setDrawer(!shellState.drawer);
      return;
    }
    if (event.target.closest?.("#mobile-drawer-backdrop")) {
      setDrawer(false);
      return;
    }
    if (event.target.closest?.("[data-theater-toggle]")) {
      event.preventDefault();
      window.__mplexToggleTheater();
      return;
    }
    if (event.target.closest?.("[data-fullscreen]")) {
      event.preventDefault();
      const fullscreenButton = event.target.closest("[data-fullscreen]");
      const imageVideoStage = fullscreenButton
        .closest(".image-library-video-view")
        ?.querySelector("#player-stage");
      const card =
        imageVideoStage ||
        fullscreenButton.closest(".player-card") ||
        document.querySelector(".player-card");
      // A container cannot rotate the screen on mobile — only the <video>
      // element can — so route through the mobile-aware toggle.
      togglePlayerFullscreen(card);
      return;
    }
    if (event.target.closest?.("[data-toggle-match]")) {
      event.preventDefault();
      const button = event.target.closest("[data-toggle-match]");
      const drawer = document.querySelector(button.dataset.toggleMatch);
      if (drawer) {
        const open = drawer.classList.toggle("is-open");
        button.setAttribute("aria-expanded", String(open));
        if (open) drawer.querySelector("input")?.focus();
      }
    }
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape") {
      setDrawer(false);
      return;
    }
    if (isTyping(event.target) || event.metaKey || event.ctrlKey || event.altKey) return;
    if (document.querySelector("dialog[open]")) return;
    if (String(event.key).toLowerCase() === "t" && !document.querySelector(".image-library-video-view")) {
      event.preventDefault();
      window.__mplexToggleTheater();
    }
  });

  // Mobile sidebar drawer (mirrors the legacy SIDEBAR_MOBILE_SCRIPT).
  const mobileToggle = document.querySelector(".sidebar-mobile-toggle");
  const panel = document.querySelector(".sidebar-panel");
  if (mobileToggle && panel) {
    const root = document.documentElement;
    root.classList.add("nav-js");
    const setOpen = (open) => {
      root.classList.toggle("nav-open", open);
      mobileToggle.setAttribute("aria-expanded", String(open));
      mobileToggle.setAttribute("aria-label", open ? "Close navigation" : "Open navigation");
      mobileToggle.title = open ? "Close navigation" : "Open navigation";
    };
    mobileToggle.addEventListener("click", (event) => {
      event.stopPropagation();
      setOpen(!root.classList.contains("nav-open"));
    });
    const closeOnLink = () => setOpen(false);
    panel.querySelectorAll("a").forEach((link) => link.addEventListener("click", closeOnLink));
    const bindPanelLinks = () =>
      panel.querySelectorAll("a:not([data-hb-bound])").forEach((link) => {
        link.setAttribute("data-hb-bound", "1");
        link.addEventListener("click", closeOnLink);
      });
    bindPanelLinks();
    new MutationObserver(bindPanelLinks).observe(panel, { childList: true, subtree: true });
    document.addEventListener("click", (event) => {
      if (!root.classList.contains("nav-open")) return;
      if (panel.contains(event.target) || mobileToggle.contains(event.target)) return;
      setOpen(false);
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape") setOpen(false);
    });
    window.addEventListener("resize", () => {
      if (window.matchMedia("(min-width: 701px)").matches) setOpen(false);
    });
  }

  // Global media search: results appear as the user types.
  if (!window.__mplexGlobalSearchBound) {
    window.__mplexGlobalSearchBound = true;
    let searchTimer;
    let searchRequest = 0;
    const hideResults = () => {
      clearTimeout(searchTimer);
      searchRequest += 1;
      const results = document.querySelector("#global-media-search-results");
      if (!results) return;
      results.hidden = true;
      results.replaceChildren();
      document.querySelector("#global-media-search")?.setAttribute("aria-expanded", "false");
    };
    window.__mplexHideGlobalSearchResults = hideResults;
    document.addEventListener("input", (event) => {
      const input = event.target.closest?.("#global-media-search");
      if (!input) return;
      const results = document.querySelector("#global-media-search-results");
      if (!results) return;
      const query = input.value.trim();
      document.querySelector("#global-search-clear")?.classList.toggle("is-visible", query.length > 0);
      clearTimeout(searchTimer);
      if (!query) {
        hideResults();
        return;
      }
      searchTimer = setTimeout(async () => {
        const request = ++searchRequest;
        results.hidden = false;
        results.textContent = "Searching…";
        input.setAttribute("aria-expanded", "true");
        try {
          const response = await fetch(`/api/web/search?query=${encodeURIComponent(query)}`, {
            cache: "no-store",
          });
          if (!response.ok) throw new Error("Search failed.");
          const payload = await response.json();
          if (request !== searchRequest) return;
          const matches = Array.isArray(payload.results) ? payload.results : [];
          if (matches.length === 0) {
            const empty = document.createElement("p");
            empty.className = "note empty-state";
            empty.id = "global-search-empty";
            empty.setAttribute("role", "status");
            empty.textContent = `No matching media found for “${payload.query || query}”.`;
            results.replaceChildren(empty);
            return;
          }
          const list = document.createElement("div");
          list.className = "global-search-results-list";
          list.id = "global-search-results-list";
          list.style.cssText =
            "display:grid;grid-template-columns:repeat(auto-fill,minmax(8rem,1fr));gap:.5rem";
          renderItems(list, matches);
          results.replaceChildren(list);
        } catch (_) {
          if (request === searchRequest) results.textContent = "Search failed. Try again.";
        }
      }, 180);
    });
    document.addEventListener("click", (event) => {
      if (event.target.closest?.("#global-search-clear")) {
        const input = document.querySelector("#global-media-search");
        if (input) {
          input.value = "";
          input.focus();
        }
        document.querySelector("#global-search-clear")?.classList.remove("is-visible");
        hideResults();
        return;
      }
      if (!event.target.closest?.("#global-media-search-form")) hideResults();
    });
    document.addEventListener("focusout", (event) => {
      if (event.target.closest?.("#global-media-search-form")) return;
      hideResults();
    });
    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape") hideResults();
    });
  }

  initShell();
})();

// Expandable bulk text: any element marked [data-expandable] (a movie
// synopsis, a book description, or any long text) is truncated to a few
// hundred characters with an inline chevron toggle at the end of the line so
// it never takes over the screen. One implementation covers every such
// element; a MutationObserver wires them as SPA views render them.
(() => {
  if (window.__mplexExpandableBound) return;
  window.__mplexExpandableBound = true;
  const LIMIT = 280; // characters before the chevron toggle appears
  const wired = new WeakSet();
  let fallbackId = 0; // @rules.harbinger.visual_element_ids — unique button ids
  const truncate = (text, max) => {
    if (text.length <= max) return text;
    let cut = text.slice(0, max);
    const space = cut.lastIndexOf(" ");
    if (space > max * 0.6) cut = cut.slice(0, space); // break on a word
    return cut.replace(/\s+$/g, "");
  };
  const wire = (el) => {
    if (!el || wired.has(el)) return;
    const text = (el.textContent || "").trim();
    if (text.length <= LIMIT) return; // short enough: leave untouched
    wired.add(el);
    el.dataset.expandFull = el.innerHTML; // original markup (may be HTML)
    el.dataset.expandText = text; // flattened text for the collapsed view
    const button = document.createElement("button");
    button.type = "button";
    // @rules.harbinger.visual_element_ids — stable id from the expandable
    // element it belongs to (its id carries the item context), with a
    // per-page counter fallback when the element is unaddressed.
    button.id = el.id ? `${el.id}-read-more` : `read-more-btn-${++fallbackId}`;
    button.className = "read-more-btn";
    button.setAttribute("aria-expanded", "false");
    // A proper inline chevron icon (same SVG language as the rest of the
    // UI); the button stays text-free and announces state via label/tooltip.
    button.innerHTML =
      '<svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6"/></svg>';
    button.setAttribute("aria-label", "Expand text");
    button.title = "Expand";
    const render = (expanded) => {
      button.setAttribute("aria-label", expanded ? "Collapse text" : "Expand text");
      button.title = expanded ? "Collapse" : "Expand";
      button.setAttribute("aria-expanded", String(expanded));
      el.classList.toggle("is-collapsed", !expanded);
      if (expanded) el.innerHTML = el.dataset.expandFull;
      else el.textContent = truncate(text, LIMIT);
      // The toggle sits at the end of the (truncated or full) text line.
      el.append(button);
    };
    button.addEventListener("click", () => render(el.classList.contains("is-collapsed")));
    render(false); // start collapsed
  };
  const wireAll = (root) => (root || document).querySelectorAll("[data-expandable]").forEach(wire);
  wireAll();
  new MutationObserver((muts) => {
    for (const mut of muts) {
      for (const node of mut.addedNodes) {
        if (node.nodeType !== 1) continue;
        if (node.matches?.("[data-expandable]")) wire(node);
        if (node.querySelector) wireAll(node);
      }
    }
  }).observe(document.documentElement, { childList: true, subtree: true });
  window.__mplexWireExpandable = () => wireAll();
})();

// Views that change the library list (settings add/delete) re-read the shell
// chrome so the sidebar links stay in sync.
window.__mplexShellRefresh = buildShellChrome;

// Background-work indicator: the dashboard owns the progress bars; this
// lightweight poll keeps a topbar pill honest on every page and pops a
// toast when work starts, so a scan/metadata/thumbnail job that begins
// while you browse is never silent and never requires knowing to look at
// the dashboard.
const startBackgroundWorkIndicator = () => {
  const pill = document.getElementById("topbar-work");
  const text = document.getElementById("topbar-work-text");
  if (!pill || !text) return;
  let toast = null;
  let toastTimer = null;
  let catalogRevision = null;
  let catalogRefreshTimer = null;
  let catalogRefreshPending = false;
  const seenKeys = new Set();
  const activeScanKeys = new Set();
  const scheduleCatalogRefresh = () => {
    if (catalogRefreshTimer) clearTimeout(catalogRefreshTimer);
    catalogRefreshTimer = setTimeout(() => {
      catalogRefreshTimer = null;
      window.__mplexInvalidateLibraryCache?.();
      window.__mplexShellRefresh?.();
      if (document.querySelector(".hb-modal.is-open")) {
        catalogRefreshPending = true;
        return;
      }
      catalogRefreshPending = false;
      window.__mplexRefresh?.();
    }, 250);
  };
  const hideToast = () => {
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = null;
    if (toast) {
      toast.remove();
      toast = null;
    }
  };
  const showToast = (work) => {
    hideToast();
    toast = document.createElement("div");
    toast.className = "background-work-toast";
    toast.setAttribute("role", "status");
    toast.innerHTML = `<div class="background-work-toast-head"><span class="topbar-work-dot" aria-hidden="true"></span><strong>Background work started</strong><button type="button" class="background-work-toast-close" aria-label="Dismiss notification" title="Dismiss">×</button></div><div class="background-work-toast-body"></div><a class="background-work-toast-link" data-spa-link href="/settings?tab=dashboard">View progress in the dashboard</a>`;
    const body = toast.querySelector(".background-work-toast-body");
    for (const item of work) {
      const line = document.createElement("p");
      line.textContent = `${item.library || "Library"} — ${item.phase || "working"} (${item.processed || 0}/${item.total || 0})`;
      body.append(line);
    }
    toast.querySelector(".background-work-toast-close").addEventListener("click", hideToast);
    document.addEventListener("keydown", function onEscape(event) {
      if (event.key === "Escape" && toast) {
        hideToast();
        document.removeEventListener("keydown", onEscape);
      }
    });
    document.body.append(toast);
    toastTimer = setTimeout(hideToast, 20000);
  };
  const refresh = async () => {
    try {
      const response = await fetch("/web/background", {
        headers: { accept: "application/json" },
      });
      if (!response.ok) return;
      const payload = await response.json();
      const work = Array.isArray(payload.work) ? payload.work : [];
      const currentScanKeys = new Set(work.map((item) => item.key));
      for (const key of activeScanKeys) {
        if (!currentScanKeys.has(key)) {
          scheduleCatalogRefresh();
          break;
        }
      }
      activeScanKeys.clear();
      for (const key of currentScanKeys) activeScanKeys.add(key);
      if (catalogRevision === null) {
        catalogRevision = payload.catalogRevision;
      } else if (payload.catalogRevision !== catalogRevision) {
        catalogRevision = payload.catalogRevision;
        scheduleCatalogRefresh();
      }
      if (catalogRefreshPending && !document.querySelector(".hb-modal.is-open")) {
        catalogRefreshPending = false;
        window.__mplexRefresh?.();
      }
      if (work.length === 0) {
        pill.hidden = true;
        seenKeys.clear();
        return;
      }
      const first = work[0];
      const remaining = Math.max(0, (first.total || 0) - (first.processed || 0));
      const label = `${first.library || "Library"} — ${first.phase || "working"}`;
      text.textContent =
        work.length > 1
          ? `${label} (+${work.length - 1} more)`
          : `${label} · ${remaining} left`;
      pill.title = work
        .map(
          (item) =>
            `${item.library || "Library"} — ${item.phase || "working"} (${item.processed || 0}/${item.total || 0})`
        )
        .join("\n");
      pill.hidden = false;
      const fresh = work.filter((item) => !seenKeys.has(item.key));
      for (const item of work) seenKeys.add(item.key);
      const live = new Set(work.map((item) => item.key));
      for (const key of [...seenKeys]) {
        if (!live.has(key)) seenKeys.delete(key);
      }
      if (fresh.length > 0) showToast(work);
    } catch (_) {
      // Keep the last state; the next tick retries.
    }
  };
  refresh();
  setInterval(refresh, 2000);
};

// Self-upgrade suggestion. The server checks GitHub on its own schedule and
// reports the cached result here; this pill only suggests the update. Nothing
// downloads until the operator presses Update & restart (the MCP tool uses the
// same approval gate through Settings → Integrations).
const startUpdateIndicator = () => {
  const pill = document.getElementById("topbar-update");
  const pillText = document.getElementById("topbar-update-text");
  if (!pill || !pillText) return;
  const panel = document.createElement("div");
  panel.className = "update-panel";
  panel.id = "update-panel";
  panel.hidden = true;
  panel.setAttribute("role", "dialog");
  panel.setAttribute("aria-labelledby", "update-panel-title");
  panel.innerHTML = `
    <button type="button" class="update-panel-close" id="update-panel-close" aria-label="Close update panel" title="Close">×</button>
    <h2 class="update-panel-title" id="update-panel-title">Harbinger update</h2>
    <p class="update-panel-meta" id="update-panel-meta"></p>
    <pre class="update-panel-notes" id="update-panel-notes" hidden></pre>
    <div class="update-panel-actions" id="update-panel-actions">
      <button type="button" class="btn-pill update-panel-primary" id="update-install" hidden>Update &amp; restart</button>
      <a class="btn-pill" id="update-release-link" href="#" target="_blank" rel="noopener noreferrer" hidden>Release notes</a>
      <button type="button" class="btn-pill" id="update-check">Check now</button>
    </div>
    <p class="update-panel-status" id="update-panel-status" role="status" aria-live="polite"></p>`;
  document.body.append(panel);
  const title = panel.querySelector("#update-panel-title");
  const meta = panel.querySelector("#update-panel-meta");
  const notes = panel.querySelector("#update-panel-notes");
  const installButton = panel.querySelector("#update-install");
  const releaseLink = panel.querySelector("#update-release-link");
  const checkButton = panel.querySelector("#update-check");
  const statusLine = panel.querySelector("#update-panel-status");
  const closeButton = panel.querySelector("#update-panel-close");
  let current = null;
  let refreshTimer = null;
  let installing = false;
  let restartFrom = null;

  const inProgress = () =>
    !!current && ["downloading", "installing", "restarting"].includes(current.install?.state);
  const setStatus = (text, isError = false) => {
    statusLine.textContent = text || "";
    statusLine.classList.toggle("is-error", Boolean(isError));
  };
  const setPill = () => {
    if (!current) {
      pill.hidden = true;
      return;
    }
    const install = current.install || {};
    let label = "";
    if (install.state === "downloading") {
      const total = Number(install.totalBytes) || 0;
      const percent = total
        ? Math.min(100, Math.floor(((Number(install.downloadedBytes) || 0) / total) * 100))
        : null;
      label = percent === null ? "Downloading update…" : `Downloading update ${percent}%`;
    } else if (install.state === "installing") {
      label = "Installing update…";
    } else if (install.state === "restarting") {
      label = "Restarting…";
    } else if (current.available) {
      label = `Update v${current.latestVersion}`;
    } else if (install.state === "failed") {
      label = "Update failed";
    }
    pill.hidden = !label;
    pill.classList.toggle("is-failed", install.state === "failed");
    if (!label) return;
    pillText.textContent = label;
    pill.title = current.available
      ? `Harbinger v${current.latestVersion} is available — open update details`
      : label;
  };
  const render = () => {
    if (!current) return;
    const install = current.install || {};
    const supported = current.canSelfUpgrade !== false;
    if (current.available) {
      title.textContent = `Harbinger v${current.latestVersion} is available`;
      meta.textContent = supported
        ? `You are running v${current.currentVersion}. The server restarts in place; playback and open transfers pause briefly.`
        : `You are running v${current.currentVersion}. ${current.selfUpgradeReason || "This server cannot update itself."}`;
      const text = (current.notes || "").trim();
      notes.textContent = text;
      notes.hidden = !text;
    } else if (inProgress()) {
      title.textContent = `Updating Harbinger to v${current.latestVersion}`;
      meta.textContent = `Running v${current.currentVersion}.`;
      notes.hidden = true;
    } else if (current.error) {
      title.textContent = "Could not check for updates";
      meta.textContent = current.error;
      notes.hidden = true;
    } else {
      title.textContent = "Harbinger is up to date";
      meta.textContent = `Running v${current.currentVersion}.`;
      notes.hidden = true;
    }
    installButton.hidden = !(current.available && supported) || inProgress();
    installButton.disabled = inProgress();
    releaseLink.hidden = !current.releaseUrl;
    if (current.releaseUrl) releaseLink.href = current.releaseUrl;
    checkButton.disabled = inProgress();
    setStatus(install.error || current.error || "", Boolean(install.error));
  };
  const openPanel = () => {
    render();
    panel.hidden = false;
    pill.setAttribute("aria-expanded", "true");
    closeButton.focus();
  };
  const closePanel = (restoreFocus = true) => {
    panel.hidden = true;
    pill.setAttribute("aria-expanded", "false");
    if (restoreFocus) pill.focus();
  };
  const refresh = async () => {
    try {
      const response = await fetch("/api/web/update", {
        cache: "no-store",
        credentials: "same-origin",
      });
      if (!response.ok) return;
      current = await response.json();
      if (restartFrom && current.currentVersion && current.currentVersion !== restartFrom) {
        // The server came back running the new binary. Re-render the current
        // view in place (@rules.harbinger.spa forbids a full-page reload); the
        // already-loaded client modules stay until the browser loads the page
        // again, so the panel says so when it is open.
        const wasOpen = !panel.hidden;
        restartFrom = null;
        installing = false;
        setPill();
        window.__mplexShellRefresh?.();
        navigate(location.href).catch(() => {});
        if (wasOpen) {
          render();
          setStatus(
            `Harbinger v${current.currentVersion} is running. Reload the browser page when convenient to pick up new interface files.`
          );
        }
        return;
      }
      if (current.install?.state === "failed") installing = false;
      setPill();
      if (!panel.hidden) render();
    } catch (_) {
      // Keep the last state; the next tick retries (the server may be
      // restarting into the upgraded binary).
    }
  };
  const schedule = (delay) => {
    if (refreshTimer) clearTimeout(refreshTimer);
    refreshTimer = setTimeout(async () => {
      await refresh();
      schedule(inProgress() ? 1000 : 60000);
    }, delay);
  };
  const install = async () => {
    if (!current || installing) return;
    const version = current.latestVersion || "the new version";
    if (
      !window.confirm(
        `Update Harbinger to v${version} and restart now? Playback and open transfers will be interrupted.`
      )
    ) {
      return;
    }
    installing = true;
    installButton.disabled = true;
    setStatus("Starting update…");
    let payload = null;
    try {
      const response = await fetch("/api/web/update/install", {
        method: "POST",
        credentials: "same-origin",
      });
      payload = await response.json().catch(() => null);
      if (!response.ok) {
        setStatus(payload?.error || `Update failed (${response.status}).`, true);
        installing = false;
        installButton.disabled = false;
        return;
      }
    } catch (_) {
      setStatus("Could not reach the server to start the update.", true);
      installing = false;
      installButton.disabled = false;
      return;
    }
    restartFrom = current.currentVersion;
    setStatus(`Downloading v${version}…`);
    schedule(500);
  };
  const checkNow = async () => {
    checkButton.disabled = true;
    setStatus("Checking GitHub…");
    try {
      const response = await fetch("/api/web/update/check", {
        method: "POST",
        credentials: "same-origin",
      });
      if (response.ok) {
        current = await response.json();
        setPill();
        render();
      } else {
        setStatus(`Could not check for updates (${response.status}).`, true);
      }
    } catch (_) {
      setStatus("Could not reach the server.", true);
    }
    checkButton.disabled = false;
  };

  pill.addEventListener("click", () => {
    if (panel.hidden) openPanel();
    else closePanel();
  });
  closeButton.addEventListener("click", () => closePanel());
  installButton.addEventListener("click", install);
  checkButton.addEventListener("click", checkNow);
  document.addEventListener("click", (event) => {
    if (panel.hidden) return;
    if (panel.contains(event.target) || pill.contains(event.target)) return;
    closePanel(false);
  });
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !panel.hidden) closePanel();
  });

  refresh();
  schedule(60000);
};

const boot = async () => {
  try {
    await buildShellChrome();
  } catch (error) {
    showStatus("Could not load Harbinger's navigation.", () =>
      buildShellChrome().then(() => clearStatus()),
    );
  }
  // Client view modules register themselves on import.
  await Promise.allSettled([
    import("./views/home.js"),
    import("./views/library.js"),
    import("./views/books.js"),
    import("./views/settings.js"),
    import("./views/show.js"),
    import("./views/photo.js"),
    import("./views/audiobook.js"),
    import("./views/reader.js"),
    import("./views/watch.js"),
  ]);
  navigate(location.href);
  startBackgroundWorkIndicator();
  startUpdateIndicator();
};

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", boot, { once: true });
} else {
  boot();
}

// Browser-side error reporting. A debugging client reading Harbinger's MCP
// surface can see what the UI hit, not only what the server logged. Reports
// are capped per page load so a broken page cannot flood the endpoint.
(() => {
  let reports = 0;
  const report = (body) => {
    if (reports >= 20) return;
    reports += 1;
    try {
      fetch("/api/web/ui-errors", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ ...body, route: location.pathname + location.search }),
        keepalive: true,
      }).catch(() => {});
    } catch (_) {}
  };
  window.addEventListener("error", (event) => {
    report({
      message: event.message || "Unknown error",
      source: event.filename || null,
      line: event.lineno || null,
    });
  });
  window.addEventListener("unhandledrejection", (event) => {
    const reason = event.reason;
    report({
      message:
        (reason && (reason.stack || reason.message)) ||
        String(reason) ||
        "Unhandled rejection",
    });
  });
})();
