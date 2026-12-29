// Settings view — rendered client-side from GET /api/web/settings.
//
// All four sidebar tabs (General / Dashboard / Users / Logs) render into
// <main id="app">. Forms and actions POST to the existing /settings/* endpoints
// with the X-Mplex-Async: 1 header — 204 on success, plain-text error body on
// failure — then refresh the JSON state in place. Forms carry data-spa-native
// so the app-level submit handler (full-page HTML swap) leaves them alone;
// this module owns their submission.
import { esc } from "./cards.js";

const SETTINGS_URL = "/api/web/settings";

// Inline icon set matching the redesign's heroicons (24px stroke icons).
const ICONS = {
  bolt: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M13 10V3L4 14h7v7l9-11h-7z"/></svg>',
  database: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M4 7v10c0 2.21 3.582 4 8 4s8-1.79 8-4V7M4 7c0 2.21 3.582 4 8 4s8-1.79 8-4M4 7c0-2.21 3.582-4 8-4s8 1.79 8 4"/></svg>',
  language: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M3 5h12M9 3v2m1.048 9.5A18.022 18.022 0 016.412 9m6.088 9h7M11 21l5-10 5 10M12.751 5C11.783 10.77 8.07 15.61 3 18.129"/></svg>',
  skip: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M5 4l10 8-10 8V4zM19 5v14"/></svg>',
  scan: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M4 4v5h.582m15.356 2A8.001 8.001 0 004.582 9m0 0H9m11 11v-5h-.581m0 0a8.003 8.003 0 01-15.357-2m15.357 2H15"/></svg>',
  plus: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2.4" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M12 4v16m8-8H4"/></svg>',
  chevron: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M9 6l6 6-6 6"/></svg>',
  folder: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M3 7v10a2 2 0 002 2h14a2 2 0 002-2V9a2 2 0 00-2-2h-6l-2-2H5a2 2 0 00-2 2z"/></svg>',
  gear: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M12 6V4m0 2a2 2 0 100 4m0-4a2 2 0 110 4m-6 8a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4m6 6v10m6-2a2 2 0 100-4m0 4a2 2 0 110-4m0 4v2m0-6V4"/></svg>',
  terminal: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M8 9l3 3-3 3m5 0h3M5 20h14a2 2 0 002-2V6a2 2 0 00-2-2H5a2 2 0 00-2 2v12a2 2 0 002 2z"/></svg>',
  key: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M15 7a2 2 0 012 2m4 0a6 6 0 01-7.743 5.743L11 17H9v2H7v2H4a1 1 0 01-1-1v-2.586a1 1 0 01.293-.707l5.964-5.964A6 6 0 1121 9z"/></svg>',
  shield: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M9 12l2 2 4-4m5.618-4.016A11.955 11.955 0 0112 2.944a11.955 11.955 0 01-8.618 3.04A12.02 12.02 0 003 9c0 5.591 3.824 10.29 9 11.622 5.176-1.332 9-6.03 9-11.622 0-1.042-.133-2.052-.382-3.016z"/></svg>',
  book: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M12 6.253v13m0-13C10.832 5.477 9.246 5 7.5 5S4.168 5.477 3 6.253v13C4.168 18.477 5.754 18 7.5 18s3.332.477 4.5 1.253m0-13C13.168 5.477 14.754 5 16.5 5c1.747 0 3.332.477 4.5 1.253v13C19.832 18.477 18.247 18 16.5 18c-1.746 0-3.332.477-4.5 1.253"/></svg>',
  cpu: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M8.25 3v1.5M4.5 8.25H3m18 0h-1.5M4.5 12H3m18 0h-1.5m-15 3.75H3m18 0h-1.5M8.25 19.5V21M12 3v1.5m0 15V21m3.75-18v1.5m0 15V21m-9-1.5h10.5a2.25 2.25 0 002.25-2.25V6.75a2.25 2.25 0 00-2.25-2.25H6.75A2.25 2.25 0 004.5 6.75v10.5a2.25 2.25 0 002.25 2.25zm.75-12h9v9h-9v-9z"/></svg>',
  chart: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M3 13.125C3 12.504 3.504 12 4.125 12h2.25c.621 0 1.125.504 1.125 1.125v6.75C7.5 20.496 6.996 21 6.375 21h-2.25A1.125 1.125 0 013 19.875v-6.75zM9.75 8.625c0-.621.504-1.125 1.125-1.125h2.25c.621 0 1.125.504 1.125 1.125v11.25c0 .621-.504 1.125-1.125 1.125h-2.25a1.125 1.125 0 01-1.125-1.125V8.625zM16.5 4.125c0-.621.504-1.125 1.125-1.125h2.25C20.496 3 21 3.504 21 4.125v15.75c0 .621-.504 1.125-1.125 1.125h-2.25a1.125 1.125 0 01-1.125-1.125V4.125z"/></svg>',
  activity: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M3 12h4l2.5-7 5 14 2.5-7H21"/></svg>',
  disk: '<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><rect x="3" y="4.5" width="18" height="15" rx="2.5"/><path stroke-linecap="round" stroke-linejoin="round" d="M3 13.5h18"/><circle cx="17" cy="16.75" r=".6" fill="currentColor" stroke="none"/></svg>',
};

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/** POST form data (a URLSearchParams body or a plain record) with
 *  X-Mplex-Async; resolves { ok, message }. */
async function postAsync(url, body) {
  const response = await fetch(url, {
    method: "POST",
    headers: {
      "content-type": "application/x-www-form-urlencoded;charset=UTF-8",
      "X-Mplex-Async": "1",
    },
    body: body instanceof URLSearchParams ? body : new URLSearchParams(body),
    cache: "no-store",
    credentials: "same-origin",
  });
  if (response.status === 401) {
    window.location.assign("/auth");
    throw new Error("authentication required");
  }
  if (!response.ok) {
    let message = "";
    try {
      message = (await response.text()).trim();
    } catch (_) {}
    return { ok: false, message: message || `Request failed (${response.status}).` };
  }
  // Success bodies are empty (204) for most actions; scan confirmations
  // arrive as short plain text and are flashed at the top of the page.
  let message = "";
  if ((response.headers.get("content-type") || "").startsWith("text/plain")) {
    try {
      message = (await response.text()).trim();
    } catch (_) {}
  }
  return { ok: true, message };
}

/** Show a transient action result at the top of the settings page. */
function actionStatus(message, isError) {
  let status = document.getElementById("settings-action-status");
  if (!message) {
    status?.remove();
    return;
  }
  if (!status) {
    status = document.createElement("div");
    status.id = "settings-action-status";
    status.setAttribute("role", isError ? "alert" : "status");
    document.getElementById("settings-view")?.prepend(status);
  }
  status.className = isError ? "flash-error" : "flash-notice";
  status.textContent = message;
  clearTimeout(actionStatus._timer);
  if (isError) {
    actionStatus._timer = null; // errors stay until the next successful action
  } else {
    actionStatus._timer = setTimeout(() => status?.remove(), 6000);
  }
}

/** Re-fetch /api/web/settings and rebuild the current tab in place. */
async function refreshTab(after) {
  const root = document.getElementById("app");
  const href = root?.dataset.href || location.href;
  const url = new URL(href, location.href);
  const tab = url.searchParams.get("tab") || "general";
  const scrollTop = window.scrollY;
  const open = new Set(
    [...document.querySelectorAll("#settings-view details[open]")].map((d) => d.id),
  );
  const response = await fetch(SETTINGS_URL, { cache: "no-store", credentials: "same-origin" });
  if (response.status === 401) {
    window.location.assign("/auth");
    return;
  }
  if (!response.ok) {
    window.__mplexShowConnectionLost?.("Could not refresh settings.");
    return;
  }
  const json = await response.json();
  if (tab === "dashboard" || tab === "logs") return; // live tabs don't re-render
  const page = document.getElementById("settings-view");
  const stack = page?.querySelector("#settings-stack");
  if (!stack) return;
  stack.replaceWith(buildTab(json, tab, { url }));
  open.forEach((id) => {
    document.getElementById(id)?.setAttribute("open", "");
  });
  window.scrollTo(0, scrollTop);
  after?.();
}

function run(action) {
  // Return the chain so callers (e.g. withBusy, or actions composed as
  // run(postAsync(...).then(() => refresh()))) receive a real promise and the
  // {ok, message} result, not `undefined`.
  return action
    .then((result) => {
      if (!result.ok) {
        actionStatus(result.message, true);
      } else {
        actionStatus(result.message || null);
      }
      return result;
    })
    .catch(() => window.__mplexShowConnectionLost?.("Could not reach the server."));
}

/** Busy-state helper for action buttons. */
function withBusy(button, promise) {
  const label = button.textContent;
  const icon = button.querySelector(".settings-action-icon")?.textContent || "";
  button.disabled = true;
  button.dataset.busy = "1";
  button.textContent = icon ? `${icon} Working…` : "Working…";
  return promise.finally(() => {
    button.disabled = false;
    delete button.dataset.busy;
    button.textContent = label;
  });
}

// ---------------------------------------------------------------------------
// General tab
// ---------------------------------------------------------------------------

// Client-side selection/filter state for the library master-detail. It is
// module-scoped so an in-place settings save (refreshTab) keeps the same
// library open and the same filter active instead of resetting to the top.
const settingsState = {
  selectedLibrary: 0,
  kindFilter: "all",
  search: "",
  json: null,
  // Inline folder editor state inside the selected library's detail pane:
  // which folder row is being edited ("id:index" or null) and which library
  // is showing its "+ Add folder" input row.
  editingFolderKey: null,
  addingFolderLibId: null,
  // The #settings-stack element. Render helpers query it (not the document),
  // because generalTab builds the stack detached and the caller appends it to
  // the DOM only after the render functions have run.
  root: null,
};

function kindLabel(json, kind) {
  return json.options.libraryKinds.find((k) => k.value === kind)?.label || kind;
}

/** Shared library-type options for both add and edit dialogs. */
function libraryTypeOptions(json, selectedKind, idPrefix) {
  return json.options.libraryKinds
    .map((type) => `<option id="${idPrefix}-${type.value}" value="${type.value}" ${
      type.value === selectedKind ? "selected" : ""
    }>${esc(type.label)}</option>`)
    .join("");
}

/** Case-insensitive text match for a rail filter, shared by the library
 *  rail and the user rail (@rules.harbinger.dry). */
function railTextMatches(query, parts) {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  return parts.join(" ").toLowerCase().includes(q);
}

function filteredLibraries(json) {
  return json.libraries.filter((library) => {
    if (settingsState.kindFilter !== "all" && library.kind !== settingsState.kindFilter) {
      return false;
    }
    return railTextMatches(settingsState.search, [
      library.name,
      kindLabel(json, library.kind),
      ...library.folders,
    ]);
  });
}

/** Content-type filter pills in the library rail (All + kinds in use). */
function renderLibraryPills(root, json) {
  const pills = root.querySelector("#library-kind-pills");
  if (!pills) return;
  const counts = {};
  for (const library of json.libraries) counts[library.kind] = (counts[library.kind] || 0) + 1;
  const inUse = json.options.libraryKinds.filter((kind) => counts[kind.value]);
  const pill = (value, label, count) =>
    `<button type="button" class="library-kind-pill${
      settingsState.kindFilter === value ? " is-active" : ""
    }" data-kind="${esc(value)}" aria-pressed="${settingsState.kindFilter === value}">${esc(
      label,
    )}<span class="library-kind-count">${count}</span></button>`;
  pills.innerHTML =
    pill("all", "All", json.libraries.length) +
    inUse.map((kind) => pill(kind.value, kind.label, counts[kind.value])).join("");
  pills.querySelectorAll(".library-kind-pill").forEach((p) => {
    p.addEventListener("click", () => {
      settingsState.kindFilter = p.dataset.kind;
      renderLibraryRail(root, json);
    });
  });
}

/** Left rail: kind pills, search, and the selectable library list. */
function renderLibraryRail(root, json) {
  renderLibraryPills(root, json);
  const container = root.querySelector("#libraries-list-container");
  if (!container) return;
  const filtered = filteredLibraries(json);
  const badge = root.querySelector("#libraries-total-badge");
  if (badge) {
    const filtering = settingsState.search.trim() || settingsState.kindFilter !== "all";
    const totalFolders = json.libraries.reduce((sum, library) => sum + library.folders.length, 0);
    badge.textContent = filtering
      ? `${filtered.length} of ${json.libraries.length} libraries`
      : `${json.libraries.length} libraries · ${totalFolders} folders`;
  }
  if (!json.libraries[settingsState.selectedLibrary]) settingsState.selectedLibrary = 0;
  container.innerHTML = filtered.length
    ? filtered
        .map((library) => {
          const selected = library.id === settingsState.selectedLibrary;
          return `<button type="button" class="library-rail-item${selected ? " is-selected" : ""}" data-library-id="${library.id}" aria-selected="${selected}" title="${library.enabled ? "Enabled" : "Disabled"}">
            <span class="library-rail-status ${library.enabled ? "is-enabled" : "is-disabled"}"></span>
            <span class="library-rail-name">${esc(library.name)}</span>
            <span class="type-pill library-rail-kind ${kindBadgeClass(library.kind)}">${esc(kindLabel(json, library.kind))}</span>
            <span class="library-rail-count">${library.folders.length}</span>
          </button>`;
        })
        .join("")
    : `<div class="library-empty-state"><p>No matching libraries.</p></div>`;
  container.querySelectorAll(".library-rail-item").forEach((item) => {
    item.addEventListener("click", () => selectLibrary(Number(item.dataset.libraryId)));
  });
}

function selectLibrary(id) {
  settingsState.selectedLibrary = id;
  settingsState.editingFolderKey = null;
  settingsState.addingFolderLibId = null;
  renderLibraryRail(settingsState.root, settingsState.json);
  renderLibraryDetail(settingsState.root, settingsState.json);
}

/**
 * Right inspector pane: the focused detail for the selected library only.
 * Also (re)renders the per-library settings modal for that library so its
 * fields always match the pane it was opened from.
 */
function renderLibraryDetail(root, json) {
  const pane = root.querySelector("#library-detail-pane");
  if (!pane) return;
  const library =
    json.libraries.find((item) => item.id === settingsState.selectedLibrary) || json.libraries[0];
  const modalSlot = root.querySelector("#library-settings-modal-slot");
  if (!library) {
    pane.innerHTML = `<div class="library-empty-state"><p>No library selected.</p></div>`;
    if (modalSlot) modalSlot.innerHTML = "";
    return;
  }
  pane.innerHTML = libraryDetail(json, library);
  wireLibraryDetail(pane, json, library);
  if (modalSlot) {
    modalSlot.innerHTML = librarySettingsModal(json, library);
    wireLibraryModal(root, json, library);
  }
  bindModalEscape();
}

/** Show a fixed-overlay modal (.hb-modal.is-open) and focus its first field. */
function openModal(modal) {
  modal.classList.add("is-open");
  (modal.querySelector("input:not([type=hidden]):not([type=radio]):not([type=checkbox])") || modal)?.focus?.();
}

function closeModal(modal) {
  modal.classList.remove("is-open");
}

// Escape closes the topmost open modal (the folder browser sits above the rest).
// Document-scoped so a modal from any settings tab works — the Users
// add-user dialog lives outside settingsState.root.
let escapeBound = false;
function bindModalEscape() {
  if (escapeBound) return;
  escapeBound = true;
  document.addEventListener("keydown", (event) => {
    if (event.key !== "Escape") return;
    for (const id of [
      "folder-picker",
      "add-library-dialog",
      "library-settings-modal",
      "rematch-dialog",
      "mcp-token-dialog",
      "add-user-dialog",
    ]) {
      const modal = document.getElementById(id);
      if (modal?.classList.contains("is-open")) {
        closeModal(modal);
        return;
      }
    }
  });
}

// Clicks outside a scan segmented control collapse any open scan menu.
let scanMenuOutsideBound = false;
function bindScanMenuOutsideClick() {
  if (scanMenuOutsideBound) return;
  scanMenuOutsideBound = true;
  document.addEventListener("click", (event) => {
    if (event.target.closest?.(".scan-segment") || event.target.closest?.(".scan-menu")) return;
    document.querySelectorAll(".scan-menu.is-open").forEach((menu) => {
      menu.classList.remove("is-open");
      menu.previousElementSibling?.querySelector?.(".scan-toggle")?.setAttribute("aria-expanded", "false");
    });
  });
}

/** Quick-jump pills in the page header scroll to their section. */
function wireJumpPills(stack) {
  const pills = stack.querySelectorAll(".settings-jump-pill");
  pills.forEach((pill) => {
    pill.addEventListener("click", (event) => {
      event.preventDefault();
      pills.forEach((p) => {
        const active = p === pill;
        p.classList.toggle("is-active", active);
        if (active) p.setAttribute("aria-current", "true");
        else p.removeAttribute("aria-current");
      });
      const target = stack.querySelector(`#${pill.dataset.jump}`) || document.getElementById(pill.dataset.jump);
      const accordion = target?.tagName === "DETAILS" ? target : target?.querySelector?.("details.hb-accordion");
      if (accordion) accordion.open = true;
      target?.scrollIntoView({ behavior: "smooth", block: "start" });
    });
  });
}

function plexSection(json) {
  const { plex, server } = json;
  let status;
  if (plex.claimed) {
    status = plex.lastError
      ? `<p class="flash-error" role="status" id="plex-status-error">Signed in, but secure Plex client publication failed: ${esc(plex.lastError)}. HTTP access remains published.</p>`
      : `<p class="status-line" id="plex-status-line"><span class="status-dot" id="plex-status-dot"></span>Signed in and published to Plex.tv.</p>`;
  } else if (plex.signedIn) {
    status = `<p class="flash-error" role="status" id="plex-status-error">${plex.lastError ? "Signed in, but server claiming or resource publication failed: " + esc(plex.lastError) + "." : "Signed in with an older Plex.tv token, but server claiming or resource publication is not complete."}</p>`;
  } else {
    status = `<p class="note" id="plex-status-note">Connect harbinger to your Plex account so Plex clients can discover and authenticate with this server.</p>`;
  }
  const badgeClass = plex.claimed ? "is-connected" : plex.signedIn ? "is-pending" : "is-offline";
  const badgeText = plex.claimed ? "Connected" : plex.signedIn ? "Needs attention" : "Not connected";
  const actions = [
    `<form method="get" action="/settings/plex/start" id="plex-start-form"><button type="submit" id="plex-start-button" class="settings-primary-button">${plex.signedIn ? "Reconnect" : "Connect to Plex.tv"}</button></form>`,
  ];
  if (plex.signedIn) {
    actions.push(`<button type="button" class="button-secondary" id="plex-disconnect-button">Disconnect</button>`);
  }
  return `
    <details id="sec-server" data-section="server" class="hb-accordion">
      <summary class="hb-accordion-summary" id="server-summary">
        <span class="hb-accordion-icon hb-accordion-icon-amber" id="server-summary-icon" aria-hidden="true">${ICONS.bolt}</span>
        <span class="hb-accordion-copy" id="server-summary-copy"><span class="hb-accordion-title-row" id="server-summary-title-row"><span class="hb-accordion-title" id="plex-heading">Plex account &amp; discovery</span><span class="hb-badge hb-badge-status ${badgeClass}" id="plex-status-badge"><span class="hb-badge-dot" id="plex-badge-dot"></span>${badgeText}</span><span class="hb-mono hb-accordion-server-name" id="summary-server-name" title="Server display name">${esc(server.name)}</span></span><small class="hb-accordion-subtitle" id="server-summary-subtitle">Publish this server on Plex.tv so compatible clients can authenticate and stream.</small></span>
        <span class="hb-chevron" id="server-summary-chevron" aria-hidden="true">${ICONS.chevron}</span>
      </summary>
      <div class="hb-accordion-body" id="server-body">
        <div class="plex-status-card" id="plex-section-content">
          <div class="plex-status-copy" id="plex-status-copy">${status}</div>
          <div class="plex-status-actions" id="plex-actions">${actions.join("")}</div>
        </div>
        <form method="post" action="/settings/plex/claim" class="hb-field-row hb-form-divider" id="plex-claim-form" data-spa-native>
          <label class="field" id="plex-claim-field"><span id="plex-claim-label">Claim code${plex.claimed ? ' <span class="hb-badge hb-badge-status is-connected" id="plex-claim-badge">Claimed</span>' : ""}</span><input id="plex-claim-input" name="claim_code" type="text" placeholder="claim-…" autocomplete="off" required${plex.claimed ? " disabled" : ""}></label>
          <button class="button-secondary" id="plex-claim-button" type="submit"${plex.claimed ? " disabled" : ""}>Claim server</button>
          <small class="note hb-field-note" id="plex-claim-note">Get a code at <a href="https://plex.tv/claim" target="_blank" rel="noopener noreferrer" id="plex-claim-link">plex.tv/claim</a> while signed in to the account that should own this server, then paste it here.</small>
        </form>
        <form method="post" action="/settings/server-name" class="hb-field-row hb-form-divider" id="server-name-form" data-spa-native>
          <label class="field" id="server-name-field"><span id="server-name-label">Server display name</span><input id="server-name-input" name="server_name" type="text" value="${esc(server.name)}" maxlength="64" required></label>
          <button class="button-secondary" id="server-name-save" type="submit">Save name</button>
          <small class="note hb-field-note" id="server-name-note">This is the name Plex clients see. It defaults to harbinger.</small>
        </form>
      </div>
    </details>`;
}

function metadataSection(json) {
  const current = json.server.metadataStorage;
  const modeLabel = current === "config" ? "Config folder (.hbgr)" : "With media (.hbgr)";
  const option = (value, title, note) => `
    <label class="metadata-option${current === value ? " is-selected" : ""}" id="metadata-option-${value}">
      <input id="metadata-storage-${value}" type="radio" name="metadata_storage" value="${value}" ${current === value ? "checked" : ""}>
      <span class="metadata-option-copy" id="metadata-${value}-copy"><span class="metadata-option-title" id="metadata-${value}-title">${title}</span><span class="note" id="metadata-${value}-note">${note}</span></span>
    </label>`;
  const tokenStatus = json.tmdbTokenSaved
    ? `<p class="credential-status is-saved" id="tmdb-token-status"><span class="status-dot" id="tmdb-token-dot"></span>TMDB token is saved. Leave the field blank to keep it, or enter a new token to replace it.</p>`
    : `<div class="credential-status" id="tmdb-token-status"><span class="status-dot" id="tmdb-token-setup-dot"></span><div class="tmdb-setup-guide" id="tmdb-setup-guide"><p id="tmdb-setup-intro">No TMDB token is saved. Follow these steps to add one:</p><ol id="tmdb-setup-steps"><li id="tmdb-setup-step-open">Open <a id="tmdb-api-settings-link" href="https://www.themoviedb.org/settings/api" target="_blank" rel="noopener noreferrer">TMDB API settings</a> in a desktop browser.</li><li id="tmdb-setup-step-copy">Copy your API Read Access Token.</li><li id="tmdb-setup-step-paste">Paste it into the TMDB bearer token field above, then choose Save metadata. Harbinger will validate the token before storing it.</li></ol></div></div>`;
  return `
    <details id="sec-metadata" data-section="metadata" class="hb-accordion">
      <summary class="hb-accordion-summary" id="metadata-summary">
        <span class="hb-accordion-icon hb-accordion-icon-sky" id="metadata-summary-icon" aria-hidden="true">${ICONS.database}</span>
        <span class="hb-accordion-copy" id="metadata-summary-copy"><span class="hb-accordion-title-row" id="metadata-summary-title-row"><span class="hb-accordion-title" id="metadata-heading">Metadata storage &amp; TMDB</span><span class="hb-badge hb-badge-mode" id="summary-metadata-mode">${modeLabel}</span>${json.tmdbTokenSaved ? `<span class="hb-token-hint"><span class="hb-badge-dot is-ok" id="metadata-token-hint-dot"></span>Token saved</span>` : ""}</span><small class="hb-accordion-subtitle" id="metadata-summary-subtitle">Choose where .hbgr sidecars, artwork, and skip markers are stored.</small></span>
        <span class="hb-chevron" id="metadata-summary-chevron" aria-hidden="true">${ICONS.chevron}</span>
      </summary>
      <div class="hb-accordion-body" id="metadata-body">
        <form method="post" action="/settings/preferences" class="hb-accordion-form" id="metadata-storage-form" data-spa-native>
          <div class="metadata-options" id="metadata-storage-options">
            ${option("config", "Store metadata in config folder", "Stores all .hbgr sidecars under the server config path; media folders stay untouched.")}
            ${option("media", "Store metadata with media", "Writes a local <code id=\"metadata-media-code\">.hbgr</code> folder inside each library directory.")}
          </div>
          <div class="hb-field-row" id="metadata-token-row"><label class="field" id="metadata-token-field"><span id="metadata-token-label">TMDB bearer token</span><input id="tmdb-token-input" name="tmdb_bearer_token" type="password" autocomplete="new-password" placeholder="Leave the field blank to keep it"></label><button type="submit" class="settings-primary-button" id="metadata-save">Save metadata</button></div>
          ${tokenStatus}
        </form>
        <dialog id="metadata-storage-dialog" aria-labelledby="metadata-storage-dialog-title">
          <form method="dialog"><button id="metadata-storage-dialog-close" type="submit" aria-label="Close storage dialog" title="Close">×</button></form>
          <h2 id="metadata-storage-dialog-title">Change metadata storage?</h2>
          <p id="metadata-storage-dialog-description">Existing metadata and artwork stay in their current location unless you choose to copy them. Copying adds files to the new location and does not delete the originals or overwrite files already there.</p>
          <div class="action-row" id="metadata-storage-dialog-actions"><button type="button" class="button-secondary" id="storage-switch-only">Switch without copying</button><button type="button" id="storage-switch-copy">Switch and copy existing data</button></div>
        </dialog>
      </div>
    </details>`;
}

/** Keeps the selected metadata-option card highlighted as the radio changes. */
function syncMetadataOptionStyles(stack) {
  const selected = stack.querySelector('#metadata-storage-form input[name="metadata_storage"]:checked')?.value;
  stack.querySelectorAll("#metadata-storage-options .metadata-option").forEach((card) => {
    const value = card.querySelector("input")?.value;
    card.classList.toggle("is-selected", value === selected);
  });
}

function languageSection(json) {
  const options = (base, withOff, selected) =>
    base
      .map((language) => `<option value="${language.value}" ${selected === language.value ? "selected" : ""}>${esc(language.label)}</option>`)
      .join("");
  const labelOf = (value) => json.options.languages.find((l) => l.value === value)?.label || value || "—";
  const audioSummary =
    labelOf(json.languages.audioPrimary) +
    (json.languages.audioSecondary ? ` / ${labelOf(json.languages.audioSecondary)}` : "");
  const subsSummary = json.languages.bilingualSubtitles
    ? `${labelOf(json.languages.subtitlePrimary)} + ${labelOf(json.languages.subtitleSecondary)}`
    : labelOf(json.languages.subtitlePrimary);
  return `
    <details class="hb-accordion" id="language-settings" data-section="playback">
      <summary class="hb-accordion-summary" id="language-settings-summary">
        <span class="hb-accordion-icon hb-accordion-icon-indigo" id="language-settings-summary-icon" aria-hidden="true">${ICONS.language}</span>
        <span class="hb-accordion-copy" id="language-settings-summary-copy"><span class="hb-accordion-title-row" id="language-settings-title-row"><span class="hb-accordion-title" id="language-settings-title">Playback &amp; bilingual subtitles</span><span class="hb-mono hb-accordion-summary-value" id="summary-languages">Audio: ${esc(audioSummary)} · Subs: ${esc(subsSummary)}</span></span><small class="hb-accordion-subtitle" id="language-settings-subtitle">Preferred audio tracks and dual-language subtitle pairing.</small></span>
        <span class="hb-chevron" id="language-settings-chevron" aria-hidden="true">${ICONS.chevron}</span>
      </summary>
      <div class="hb-accordion-body" id="language-settings-body">
        <p class="settings-note" id="language-settings-description">Primary and secondary voice languages set the preferred audio tracks shown to Plex clients and the built-in player. Bilingual subtitles combine the selected subtitle languages. No API key is required. Subtitle text is sent to Google for translation. Generated subtitle files use the selected metadata location.</p>
        <form method="post" action="/settings" class="hb-accordion-form" id="language-settings-form" data-spa-native>
          <div class="form-grid form-grid-4" id="language-settings-grid">
            <label class="field" id="audio-language-primary-field"><span id="audio-language-primary-label">Primary voice</span><select id="audio-language-primary-select" name="audio_language_primary">${options(json.options.languages, false, json.languages.audioPrimary)}</select></label>
            <label class="field" id="audio-language-secondary-field"><span id="audio-language-secondary-label">Secondary voice</span><select id="audio-language-secondary-select" name="audio_language_secondary"><option value="none" ${json.languages.audioSecondary == null ? "selected" : ""}>None</option>${options(json.options.languages, false, json.languages.audioSecondary || "")}</select></label>
            <label class="field" id="language-primary-field"><span id="language-primary-label">Primary subtitles</span><select id="language-primary-select" name="language_primary"><option value="off" ${json.languages.subtitlePrimary === "off" ? "selected" : ""}>Off</option>${options(json.options.languages, false, json.languages.subtitlePrimary)}</select></label>
            <label class="field" id="language-secondary-field"><span id="language-secondary-label">Secondary subtitles</span><select id="language-secondary-select" name="language_secondary"><option value="off" ${json.languages.subtitleSecondary === "off" ? "selected" : ""}>Off</option>${options(json.options.languages, false, json.languages.subtitleSecondary)}</select></label>
          </div>
          <div class="hb-accordion-footer" id="language-settings-footer"><label class="hb-checkbox" id="bilingual-enabled-field"><input id="bilingual-enabled-input" type="checkbox" name="bilingual_enabled" value="true" ${json.languages.bilingualSubtitles ? "checked" : ""}><span id="bilingual-enabled-label">Enable bilingual subtitles</span></label><button class="settings-primary-button" id="language-settings-save" type="submit">Save languages</button></div>
        </form>
      </div>
    </details>`;
}

function subtitleSearchSection(json) {
  const search = json.subtitleSearch;
  const summary = `${search.available ? "Search ready" : "Not configured"} · Auto-download: ${search.automaticDownload ? "On" : "Off"} · Min score: ${search.minimumScore}`;
  return `
    <details class="hb-accordion" id="subtitle-search" data-section="playback">
      <summary class="hb-accordion-summary" id="subtitle-search-summary">
        <span class="hb-accordion-icon hb-accordion-icon-indigo" id="subtitle-search-summary-icon" aria-hidden="true">${ICONS.language}</span>
        <span class="hb-accordion-copy" id="subtitle-search-summary-copy"><span class="hb-accordion-title-row" id="subtitle-search-title-row"><span class="hb-accordion-title" id="subtitle-search-title">Subtitle search &amp; download</span><span class="hb-mono hb-accordion-summary-value" id="summary-subtitle-search">${esc(summary)}</span></span><small class="hb-accordion-subtitle" id="subtitle-search-subtitle">Search OpenSubtitles for missing subtitles from the player and Plex clients.</small></span>
        <span class="hb-chevron" id="subtitle-search-chevron" aria-hidden="true">${ICONS.chevron}</span>
      </summary>
      <div class="hb-accordion-body" id="subtitle-search-body">
        <p class="settings-note" id="subtitle-search-description">${search.available ? `Plex's own subtitle provider answers when this server is claimed; the OpenSubtitles fallback uses the bundled key unless you save your own. ${search.storage === "media" ? "Downloaded subtitles are written beside each media file (Demo.mkv → Demo.en.srt), so the media folder must be writable." : "Downloaded subtitles are stored in the config folder, deduplicated by content."}` : "Subtitle search needs a claimed Plex server or an OpenSubtitles API key saved below. The bundled fallback key works without configuration."}</p>
        <form method="post" action="/settings/subtitles" class="hb-accordion-form" id="subtitle-search-form" data-spa-native>
          <div class="form-grid form-grid-2" id="subtitle-search-grid">
            <label class="field" id="subtitle-api-key-field"><span id="subtitle-api-key-label">OpenSubtitles API key</span><input id="subtitle-api-key-input" type="text" name="subtitle_provider_api_key" autocomplete="off" placeholder="${search.keySaved ? "Saved — enter a new key to replace" : "Bundled key in use"}"></label>
            <label class="field" id="subtitle-min-score-field"><span id="subtitle-min-score-label">Minimum automatic score (0–100)</span><input id="subtitle-min-score-input" type="number" name="subtitle_minimum_score" min="0" max="100" value="${search.minimumScore}"></label>
          </div>
          <div class="hb-accordion-footer" id="subtitle-search-footer"><label class="hb-checkbox" id="subtitle-automatic-field"><input id="subtitle-automatic-input" type="checkbox" name="subtitle_automatic_download" value="true" ${search.automaticDownload ? "checked" : ""}><span id="subtitle-automatic-label">Download missing subtitles automatically after library scans</span></label><button class="settings-primary-button" id="subtitle-search-save" type="submit">Save subtitle settings</button></div>
        </form>
        <p class="settings-note" id="subtitle-search-note">Automatic downloads keep only results at or above the minimum score and skip items that already have subtitles. Manual search in the player and Plex clients always stays available.</p>
      </div>
    </details>`;
}

function skipSection(json) {
  const modeOptions = (selected) =>
    json.options.skipModes
      .map((mode) => `<option value="${mode.value}" ${selected === mode.value ? "selected" : ""}>${esc(mode.label)}</option>`)
      .join("");
  const labelOf = (value) => json.options.skipModes.find((m) => m.value === value)?.label || value;
  const summary = `Intro: ${esc(labelOf(json.skipping.intro))} · Credits: ${esc(labelOf(json.skipping.credits))} · Auto-detect: ${json.skipping.markerDetection ? "On" : "Off"}`;
  return `
    <details class="hb-accordion" id="skip-settings" data-section="playback">
      <summary class="hb-accordion-summary" id="skip-settings-summary">
        <span class="hb-accordion-icon hb-accordion-icon-emerald" id="skip-settings-summary-icon" aria-hidden="true">${ICONS.skip}</span>
        <span class="hb-accordion-copy" id="skip-settings-summary-copy"><span class="hb-accordion-title-row" id="skip-settings-title-row"><span class="hb-accordion-title" id="skip-settings-title">Intro &amp; credits skipping</span><span class="hb-mono hb-accordion-summary-value" id="summary-skipping">${summary}</span></span><small class="hb-accordion-subtitle" id="skip-settings-subtitle">Control player skip buttons, automatic jump behavior, and audio fingerprinting.</small></span>
        <span class="hb-chevron" id="skip-settings-chevron" aria-hidden="true">${ICONS.chevron}</span>
      </summary>
      <div class="hb-accordion-body" id="skip-settings-body">
        <p class="settings-note" id="skip-settings-description">Automatic seeks to two seconds before a marker ends. Manual shows a Skip Intro or Skip Credits button while playback is inside the marker. Off hides skip controls and disables automatic skipping.</p>
        <form method="post" action="/settings/skipping" class="hb-accordion-form" id="skip-settings-form" data-spa-native>
          <div class="form-grid form-grid-2" id="skip-settings-grid"><label class="field" id="skip-intro-mode-field"><span id="skip-intro-mode-label">Intro behavior</span><select id="skip-intro-mode-select" name="skip_intro_mode">${modeOptions(json.skipping.intro)}</select></label><label class="field" id="skip-credits-mode-field"><span id="skip-credits-mode-label">Credits behavior</span><select id="skip-credits-mode-select" name="skip_credits_mode">${modeOptions(json.skipping.credits)}</select></label></div>
          <div class="hb-accordion-footer" id="skip-settings-footer"><label class="hb-checkbox" id="marker-detection-disabled-field"><input id="marker-detection-disabled-input" type="checkbox" name="marker_detection_disabled" value="true" ${json.skipping.markerDetection ? "" : "checked"}><span id="marker-detection-disabled-label">Disable background audio &amp; TheIntroDB marker detection</span></label><button class="settings-primary-button" id="skip-settings-save" type="submit">Save skipping</button></div>
        </form>
        <p class="settings-note" id="skip-settings-note">Automatic detection matches shared episode audio after library scans and uses TheIntroDB for single episodes and movies. Turning it off keeps existing markers and manual detection available.</p>
      </div>
    </details>`;
}

/** Color class for a library kind badge (rail, detail pane, and modal pills). */
function kindBadgeClass(kind) {
  switch (kind) {
    case "movie": return "is-blue";
    case "tv": return "is-indigo";
    case "images": return "is-sky";
    case "audiobooks": return "is-amber";
    case "books": return "is-emerald";
    default: return "is-slate";
  }
}

// Right-hand inspector for the selected library: identity header with a scan
// menu, the monitored-folder list (inline edit + add), and a compact status
// footer. Editable settings live in the librarySettingsModal so the pane
// stays uncluttered. All per-library ids are template-generated (${i}) and
// reused by wireLibraryDetail/wireLibraryModal and the contract tests.
function libraryDetail(json, library) {
  const i = library.id;
  const folderCountLabel = `${library.folders.length} ${library.folders.length === 1 ? "folder" : "folders"}`;
  const autoScan = library.scanEnabled
    ? `Event-driven · recovery every ${library.scanIntervalValue} ${library.scanIntervalUnit}`
    : "Filesystem watcher off";
  const shelves =
    [library.showRecentlyAdded && "Recently Added", library.showContinueWatching && "Continue Watching"]
      .filter(Boolean)
      .join(", ") || "Hidden";
  const rows =
    library.folders.length === 0
      ? `<li class="library-folder-empty" id="library-folder-empty-${i}">No monitored folders yet. Click “+ Add folder” above to index media.</li>`
      : library.folders
          .map((path, index) => {
            const editing = settingsState.editingFolderKey === `${i}:${index}`;
            if (editing) {
              return `
      <li class="library-folder-row is-editing" id="library-folder-row-${i}-${index}">
        <form method="post" action="/settings/folders/edit" class="inline-form library-folder-edit" id="library-folder-edit-form-${i}-${index}" data-spa-native>
          <input type="hidden" name="library_id" value="${i}"><input type="hidden" name="folder_index" value="${index}"><input type="hidden" name="old_path" value="${esc(path)}">
          <label class="sr-only" id="library-folder-path-label-${i}-${index}" for="folder-path-${i}-${index}">Folder path</label>
          <input id="folder-path-${i}-${index}" name="new_path" type="text" value="${esc(path)}" required>
          <button type="button" class="library-browse-button" data-browse-target="folder-path-${i}-${index}" data-browse-start="${esc(path)}">Browse</button>
          <button class="button-secondary" id="library-folder-save-${i}-${index}" type="submit">Save</button>
          <button type="button" class="button-quiet" id="library-folder-edit-cancel-${i}-${index}">Cancel</button>
        </form>
      </li>`;
            }
            return `
      <li class="library-folder-row" id="library-folder-row-${i}-${index}">
        <span class="library-folder-icon" aria-hidden="true">${ICONS.folder}</span>
        <code class="library-folder-path" id="library-folder-path-${i}-${index}" title="${esc(path)}">${esc(path)}</code>
        <span class="library-folder-actions">
          <button type="button" class="button-quiet" id="library-folder-edit-${i}-${index}">Edit</button>
          <form method="post" action="/settings/folders/remove" class="inline-form library-folder-remove" id="library-folder-remove-form-${i}-${index}">
            <input type="hidden" name="library_id" value="${i}"><input type="hidden" name="folder_index" value="${index}"><input type="hidden" name="path" value="${esc(path)}">
            <button class="button-danger-quiet" id="library-folder-remove-${i}-${index}" type="button">Remove folder</button>
          </form>
        </span>
      </li>`;
          })
          .join("");
  const adding = settingsState.addingFolderLibId === i;
  const addRow = adding
    ? `
      <form method="post" action="/settings/folders" class="library-folder-add" id="library-add-folder-form-${i}" data-spa-native>
        <input type="hidden" name="library_id" value="${i}">
        <label class="sr-only" id="library-add-folder-label-${i}" for="folder-${i}">Folder path</label>
        <input id="folder-${i}" name="path" type="text" placeholder="/path/to/folder" required>
        <button type="button" class="library-browse-button" id="library-add-folder-browse-${i}" data-browse-target="folder-${i}" data-browse-start="">Browse</button>
        <button type="submit" id="library-add-folder-submit-${i}">Add folder</button>
        <button type="button" class="button-quiet" id="library-add-folder-cancel-${i}">Cancel</button>
      </form>`
    : "";
  return `
    <div class="library-detail" id="library-detail-${i}" data-library-id="${i}">
      <header class="library-detail-header" id="library-detail-header-${i}">
        <div class="library-detail-identity" id="library-detail-identity-${i}">
          <div class="library-detail-title-row">
            <span class="library-status-dot ${library.enabled ? "is-enabled" : "is-disabled"}" id="library-status-${i}" title="${library.enabled ? "Enabled" : "Disabled"}"></span>
            <h3 class="library-detail-name" id="library-title-${i}">${esc(library.name)}</h3>
            <span class="type-pill ${kindBadgeClass(library.kind)}" id="library-kind-${i}">${esc(kindLabel(json, library.kind))}</span>
            ${library.enabled ? "" : '<span class="library-disabled-pill" id="library-disabled-pill-${i}">Disabled</span>'}
          </div>
          <p class="library-detail-meta" id="library-detail-meta-${i}">ID #${i} · ${folderCountLabel} · ${autoScan}</p>
        </div>
        <div class="library-detail-actions" id="library-scan-actions-${i}">
          <div class="scan-segment" id="library-scan-segment-${i}">
            <button type="button" class="scan-primary" id="library-scan-${i}">${ICONS.scan}<span>Scan</span></button>
            <button type="button" class="scan-toggle" id="library-scan-toggle-${i}" aria-label="Scan options" aria-expanded="false" aria-controls="library-scan-menu-${i}">${ICONS.chevron}</button>
          </div>
          <div class="scan-menu" id="library-scan-menu-${i}" role="menu">
            <button type="button" id="library-scan-refresh-metadata-${i}" role="menuitem">Refresh metadata</button>
            <button type="button" id="library-scan-force-${i}" role="menuitem">Force refresh</button>
            ${library.kind === "audiobooks" || library.kind === "books" ? `<button type="button" id="library-scan-rematch-${i}" role="menuitem">Re-match with…</button>` : ""}
          </div>
          <button type="button" class="library-settings-open" id="library-settings-open-${i}">${ICONS.gear}<span>Settings</span></button>
        </div>
      </header>
      <section class="library-folders" id="library-folders-${i}" aria-label="Folders">
        <div class="library-folders-header" id="library-folders-header-${i}">
          <span class="library-folders-label" id="library-folders-label-${i}">Monitored folders (${folderCountLabel})</span>
          ${adding ? "" : `<button type="button" class="library-add-folder-toggle" id="library-add-folder-toggle-${i}">+ Add folder</button>`}
        </div>
        <ul class="library-folder-list" id="library-folder-list-${i}">${rows}</ul>
        ${addRow}
      </section>
      <footer class="library-detail-footer" id="library-footer-${i}">
        <span class="library-footer-shelves">Home shelves: <strong id="library-shelves-${i}">${esc(shelves)}</strong></span>
        <span class="library-footer-status">Status: <strong class="${library.enabled ? "is-active" : "is-inactive"}" id="library-status-text-${i}">${library.enabled ? "Active" : "Disabled"}</strong></span>
      </footer>
      ${library.kind === "audiobooks" || library.kind === "books" ? rematchDialog(library) : ""}
    </div>`;
}

/** Provider picker for the library re-match action (audiobook and book libraries). */
function rematchDialog(library) {
  const options = [
    ["audible", "Audible"],
    ["itunes", "iTunes"],
    ["google", "Google Books"],
    ["openlibrary", "Open Library"],
    ["fantlab", "FantLab"],
  ]
    .map(([value, label]) => `<option value="${value}">${label}</option>`)
    .join("");
  return `
    <div class="hb-modal" id="rematch-dialog" role="dialog" aria-modal="true" aria-labelledby="rematch-title">
      <div class="hb-modal-card">
        <header class="hb-modal-header">
          <div class="hb-modal-heading">
            <h3 id="rematch-title">Re-match ${esc(library.name)}</h3>
            <p class="hb-modal-subtitle">Re-search every item that was not manually matched, using only the provider you pick. Items already matched with that provider are left alone.</p>
          </div>
          <button type="button" class="hb-modal-close" data-close-modal aria-label="Close Re-match dialog" title="Close">×</button>
        </header>
        <div class="hb-modal-form">
          <label class="field"><span>Metadata provider</span><select id="rematch-provider">${options}</select></label>
        </div>
        <footer class="hb-modal-footer">
          <button type="button" class="button-secondary" data-close-modal>Cancel</button>
          <button type="button" class="settings-primary-button" id="rematch-start">Re-match all</button>
        </footer>
      </div>
    </div>`;
}

/** Wires the actions inside the selected library's detail pane. */
function wireLibraryDetail(pane, json, library) {
  const i = library.id;
  const refresh = () => run(refreshTab().then(() => ({ ok: true })));
  const rerender = () => renderLibraryDetail(settingsState.root, settingsState.json);

  // Default scan plus the scan options menu.
  const scan = (id, url) => {
    pane.querySelector(`#${id}`)?.addEventListener("click", (event) => {
      withBusy(event.currentTarget, run(postAsync(url, {}).then(() => refresh())));
    });
  };
  // Scan (primary) runs the full pipeline: file diff → metadata match →
  // marker detection. "Refresh metadata" re-scrapes without a file walk;
  // "Force refresh" re-pulls seasons and re-runs detection from the sources.
  scan(`library-scan-${i}`, `/settings/libraries/${i}/scan-files`);
  scan(`library-scan-refresh-metadata-${i}`, `/settings/libraries/${i}/scan`);
  scan(`library-scan-force-${i}`, `/settings/libraries/${i}/scan-files?force=true`);
  // Re-match with a chosen provider (audiobook libraries): the menu item
  // opens the provider picker; confirming queues the background re-match.
  const rematch = pane.querySelector("#rematch-dialog");
  pane.querySelector(`#library-scan-rematch-${i}`)?.addEventListener("click", () => {
    const menu = pane.querySelector(`#library-scan-menu-${i}`);
    menu?.classList.remove("is-open");
    pane
      .querySelector(`#library-scan-toggle-${i}`)
      ?.setAttribute("aria-expanded", "false");
    if (rematch) openModal(rematch);
  });
  rematch?.querySelectorAll("[data-close-modal]").forEach((button) => {
    button.addEventListener("click", () => closeModal(rematch));
  });
  pane.querySelector("#rematch-start")?.addEventListener("click", (event) => {
    const provider = pane.querySelector("#rematch-provider")?.value || "audible";
    if (rematch) closeModal(rematch);
    withBusy(
      event.currentTarget,
      run(
        postAsync(
          `/settings/libraries/${i}/rematch?provider=${encodeURIComponent(provider)}`,
          {},
        ).then(() => refresh()),
      ),
    );
  });
  pane.querySelector(`#library-scan-toggle-${i}`)?.addEventListener("click", (event) => {
    event.stopPropagation();
    const menu = pane.querySelector(`#library-scan-menu-${i}`);
    const open = menu.classList.toggle("is-open");
    event.currentTarget.setAttribute("aria-expanded", String(open));
  });

  // Open the settings modal for this library.
  pane.querySelector(`#library-settings-open-${i}`)?.addEventListener("click", () => {
    const modal = settingsState.root?.querySelector("#library-settings-modal");
    if (modal) openModal(modal);
  });

  // Folder rows: Edit toggles inline edit mode; Remove confirms and POSTs.
  for (let index = 0; index < library.folders.length; index += 1) {
    pane.querySelector(`#library-folder-edit-${i}-${index}`)?.addEventListener("click", () => {
      settingsState.editingFolderKey = `${i}:${index}`;
      settingsState.addingFolderLibId = null;
      rerender();
      settingsState.root?.querySelector(`#folder-path-${i}-${index}`)?.focus();
    });
    pane.querySelector(`#library-folder-edit-cancel-${i}-${index}`)?.addEventListener("click", () => {
      settingsState.editingFolderKey = null;
      rerender();
    });
    pane.querySelector(`#library-folder-edit-form-${i}-${index}`)?.addEventListener("submit", (event) => {
      event.preventDefault();
      const form = event.target;
      if (!window.confirm("Update this folder path?")) return;
      run(
        postAsync("/settings/folders/edit", {
          library_id: String(i),
          folder_index: String(index),
          old_path: form.elements.old_path.value,
          new_path: form.elements.new_path.value.trim(),
        }).then(() => {
          settingsState.editingFolderKey = null;
          return refresh();
        }),
      );
    });
    pane.querySelector(`#library-folder-remove-${i}-${index}`)?.addEventListener("click", () => {
      if (!window.confirm("Remove this folder from the library? Media files will not be deleted.")) return;
      const hidden = pane.querySelectorAll(`#library-folder-remove-form-${i}-${index} input`);
      const params = {};
      hidden.forEach((input) => (params[input.name] = input.value));
      run(postAsync("/settings/folders/remove", params).then(() => refresh()));
    });
  }

  // "+ Add folder" inline row.
  pane.querySelector(`#library-add-folder-toggle-${i}`)?.addEventListener("click", () => {
    settingsState.addingFolderLibId = i;
    settingsState.editingFolderKey = null;
    rerender();
    settingsState.root?.querySelector(`#folder-${i}`)?.focus();
  });
  pane.querySelector(`#library-add-folder-cancel-${i}`)?.addEventListener("click", () => {
    settingsState.addingFolderLibId = null;
    rerender();
  });
  pane.querySelector(`#library-add-folder-form-${i}`)?.addEventListener("submit", (event) => {
    event.preventDefault();
    const form = event.target;
    const path = form.elements.path.value.trim();
    if (!path) return;
    run(
      postAsync("/settings/folders", { library_id: String(i), path }).then(() => {
        settingsState.addingFolderLibId = null;
        return refresh();
      }),
    );
  });

  bindScanMenuOutsideClick();
}

// Per-library settings modal (design modal 1): the only place the editable
// library fields live. Rendered fresh for the selected library on every
// detail render so its fields always match the pane it was opened from.
function librarySettingsModal(json, library) {
  const i = library.id;
  const unitOptions = json.options.scanUnits
    .map((unit) => `<option value="${unit.value}" ${unit.value === library.scanIntervalUnit ? "selected" : ""}>${unit.label}</option>`)
    .join("");
  const typeOptions = libraryTypeOptions(json, library.kind, `library-type-option-${i}`);
  const folderCountLabel = `${library.folders.length} ${library.folders.length === 1 ? "folder" : "folders"}`;
  return `
    <div class="hb-modal" id="library-settings-modal" role="dialog" aria-modal="true" aria-labelledby="lib-modal-title">
      <div class="hb-modal-card" id="library-settings-card-${i}">
        <header class="hb-modal-header" id="library-settings-header-${i}">
          <div class="hb-modal-heading">
            <div class="hb-modal-title-row"><h3 id="lib-modal-title">${esc(library.name)} Settings</h3><span class="type-pill ${kindBadgeClass(library.kind)}" id="lib-modal-type-pill">${esc(kindLabel(json, library.kind))}</span></div>
            <p class="hb-modal-subtitle" id="lib-modal-subtitle">ID #${i} · ${folderCountLabel}</p>
          </div>
          <button type="button" class="hb-modal-close" data-close-modal aria-label="Close modal" title="Close">×</button>
        </header>
        <form id="library-settings-${i}" class="hb-modal-form" data-spa-native aria-label="Library settings">
          <div class="hb-modal-panel" id="lib-modal-general">
            <div class="hb-modal-panel-label">General</div>
            <div class="hb-modal-general-row">
              <label class="field" id="library-name-field-${i}"><span>Display name</span><input id="library-name-${i}" name="name" type="text" value="${esc(library.name)}" maxlength="64" required></label>
              <label class="field" id="library-type-field-${i}"><span>Type</span><select id="library-type-${i}" name="kind">${typeOptions}</select></label>
              <label class="hb-checkbox" id="library-enabled-${i}"><input id="library-enabled-input-${i}" type="checkbox" name="enabled" value="true" ${library.enabled ? "checked" : ""}><span>Enabled</span></label>
            </div>
          </div>
          <div class="hb-modal-panel" id="lib-modal-scan">
            <div class="hb-modal-panel-heading"><span class="hb-modal-panel-label" id="lib-modal-scan-label-${i}">Event-driven Scan</span><label class="hb-checkbox"><input id="library-scan-enabled-${i}" type="checkbox" name="scan_enabled" value="true" ${library.scanEnabled ? "checked" : ""}><span>Active</span></label></div>
            <div class="hb-modal-scan-row"><span id="lib-modal-scan-interval-label-${i}">Recovery check every</span><input id="library-scan-interval-input-${i}" type="number" name="scan_interval_value" min="1" value="${library.scanIntervalValue}" required><select id="library-scan-unit-${i}" name="scan_interval_unit">${unitOptions}</select></div>
            <p class="settings-note" id="lib-modal-scan-note-${i}">Files are scanned when they change. This interval only retries missed events.</p>
          </div>
          <div class="hb-modal-panel" id="lib-modal-shelves">
            <div class="hb-modal-panel-label">Home Screen Shelves</div>
            <div class="hb-modal-shelves-row">
              <label class="hb-checkbox" id="library-recently-added-${i}"><input id="library-recently-added-input-${i}" type="checkbox" name="show_recently_added" value="true" ${library.showRecentlyAdded ? "checked" : ""}><span>Recently Added</span></label>
              <label class="hb-checkbox" id="library-continue-watching-${i}"><input id="library-continue-watching-input-${i}" type="checkbox" name="show_continue_watching" value="true" ${library.showContinueWatching ? "checked" : ""}><span>Continue Watching</span></label>
            </div>
          </div>
          <div class="hb-modal-panel" id="lib-modal-tasks">
            <div class="hb-modal-panel-label">Manual Scan Tasks</div>
            <div class="hb-modal-scan-tasks">
              <button type="button" id="modal-scan-${i}">Scan</button>
              <button type="button" id="modal-scan-refresh-metadata-${i}">Refresh metadata</button>
              <button type="button" class="is-subtle" id="modal-scan-force-${i}">Force refresh</button>
            </div>
          </div>
          <div class="hb-modal-danger" id="lib-modal-danger">
            <div class="hb-modal-danger-copy"><div class="hb-modal-danger-title">Delete library</div><div class="hb-modal-danger-note">Files on disk remain untouched.</div></div>
            <span class="library-delete" id="library-delete-form-${i}" data-delete-target="/settings/libraries/${i}/delete"><button type="button" class="button-danger" id="library-delete-${i}">Delete</button></span>
          </div>
        </form>
        <footer class="hb-modal-footer" id="library-settings-footer-${i}">
          <button type="button" class="button-secondary" data-close-modal>Cancel</button>
          <button type="submit" form="library-settings-${i}" class="settings-primary-button" id="library-save-${i}">Save changes</button>
        </footer>
      </div>
    </div>`;
}

/** Wires the per-library settings modal (opened from the detail pane). */
function wireLibraryModal(root, json, library) {
  const i = library.id;
  const refresh = () => run(refreshTab().then(() => ({ ok: true })));
  const modal = root.querySelector("#library-settings-modal");
  if (!modal) return;
  const form = root.querySelector(`#library-settings-${i}`);
  modal.querySelectorAll("[data-close-modal]").forEach((button) => {
    button.addEventListener("click", () => closeModal(modal));
  });
  form?.addEventListener("submit", (event) => {
    event.preventDefault();
    run(
      postAsync(`/settings/libraries/${i}/save`, libraryFormFields(form)).then((result) => {
        if (!result.ok) return result;
        window.__mplexShellRefresh?.();
        closeModal(modal);
        return refresh().then(() => result);
      }),
    );
  });
  root.querySelector(`#library-save-${i}`)?.addEventListener("click", () => form?.requestSubmit());
  const scan = (id, url) => {
    root.querySelector(`#${id}`)?.addEventListener("click", (event) => {
      withBusy(event.currentTarget, run(postAsync(url, {}).then(() => refresh())));
    });
  };
  scan(`modal-scan-${i}`, `/settings/libraries/${i}/scan-files`);
  scan(`modal-scan-refresh-metadata-${i}`, `/settings/libraries/${i}/scan`);
  scan(`modal-scan-force-${i}`, `/settings/libraries/${i}/scan-files?force=true`);
  root.querySelector(`#library-delete-${i}`)?.addEventListener("click", () => {
    if (!window.confirm(`Delete this library from Harbinger? Media files will not be deleted.`)) return;
    run(
      postAsync(`/settings/libraries/${i}/delete`, {}).then(() => {
        closeModal(modal);
        window.__mplexShellRefresh?.(); // sidebar links track the library list
        return refresh();
      }),
    );
  });
}

function addLibraryDialog(json, initialFolder) {
  const kindOptions = libraryTypeOptions(json, "", "new-library-kind-option");
  return `
    <div class="hb-modal" id="add-library-dialog" role="dialog" aria-modal="true" aria-labelledby="add-library-title" aria-describedby="add-library-subtitle">
      <div class="hb-modal-card" id="add-library-card">
        <header class="hb-modal-header" id="add-library-header">
          <div class="hb-modal-heading">
            <h3 id="add-library-title">Add Media Library</h3>
            <p class="hb-modal-subtitle" id="add-library-subtitle">Select a content type and one or more folders to index.</p>
          </div>
          <button type="button" class="hb-modal-close" id="add-library-close" data-close-add-library aria-label="Close Add Library" title="Close Add Library">×</button>
        </header>
        <form method="post" action="/settings/libraries" class="hb-modal-form" id="add-library-form" data-spa-native>
          <div class="add-library-grid">
            <label class="field" id="new-library-name-field"><span id="new-library-name-label">Library name</span><input id="new-library-name" name="name" type="text" placeholder="e.g. anime" maxlength="64" required></label>
            <label class="field" id="new-library-kind-field"><span>Type</span><select id="new-library-kind" name="kind">${kindOptions}</select></label>
          </div>
          <div class="add-library-folders">
            <div class="add-library-folders-header">
              <span class="add-library-folders-label">Monitored folders</span>
              <button type="button" class="settings-link-button" id="add-path" aria-label="Add another folder path" title="Add another folder path">+ Add folder path</button>
            </div>
            <div class="new-lib-folders-list" id="new-library-paths">
              <div class="path-row" id="new-path-row-0">
                <label class="sr-only" id="new-path-label-0" for="new-path-0">Folder path</label>
                <input id="new-path-0" name="path[]" type="text" placeholder="/path/to/media/folder" value="${esc(initialFolder || "")}" required>
                <button type="button" class="library-browse-button" data-browse-target="new-path-0" data-browse-start="${esc(initialFolder || "")}">Browse</button>
                <button type="button" class="path-remove" id="new-path-0-remove" aria-label="Remove folder path 1" title="Remove folder path 1" disabled>−</button>
              </div>
            </div>
          </div>
        </form>
        <footer class="hb-modal-footer" id="add-library-footer">
          <button type="button" class="button-secondary" id="add-library-cancel" data-close-add-library>Cancel</button>
          <button type="submit" form="add-library-form" class="settings-primary-button" id="create-library">Create library</button>
        </footer>
      </div>
    </div>`;
}

// Native folder browser (design modal 3), backed by GET /api/web/browse.
// Replaces the legacy /settings/browse iframe: the same picker, driven by a
// directory-listing JSON endpoint so it navigates inside the modal.
function folderPickerDialog() {
  return `
    <div class="hb-modal" id="folder-picker" role="dialog" aria-modal="true" aria-labelledby="folder-picker-title">
      <div class="hb-modal-card hb-modal-card-narrow" id="folder-picker-card">
        <header class="hb-modal-header">
          <div class="hb-modal-heading">
            <h3 id="folder-picker-title">Browse Server Folders</h3>
            <p class="hb-modal-path" id="browser-current-path">/</p>
          </div>
          <button type="button" class="hb-modal-close" id="folder-picker-close" data-close-picker aria-label="Close folder browser" title="Close">×</button>
        </header>
        <div class="hb-browser-toolbar" id="hb-browser-toolbar">
          <button type="button" class="button-secondary" id="browser-up-btn">↑ Parent folder</button>
          <span class="hb-browser-hint">Click a folder to enter</span>
        </div>
        <div class="hb-browser-list" id="browser-dir-list" role="listbox" aria-label="Folders"></div>
        <footer class="hb-modal-footer">
          <button type="button" class="button-secondary" data-close-picker>Cancel</button>
          <button type="button" class="settings-primary-button" id="browser-select-btn">Select folder</button>
        </footer>
      </div>
    </div>`;
}

function generalTab(json, { url }) {
  settingsState.json = json;
  if (!json.libraries[settingsState.selectedLibrary]) settingsState.selectedLibrary = 0;
  // A deep link (?library_open=N) selects that library in the inspector.
  const openLibrary = Number(url.searchParams.get("library_open"));
  if (Number.isInteger(openLibrary) && json.libraries[openLibrary]) {
    settingsState.selectedLibrary = openLibrary;
  }
  const head = `
    <header class="settings-page-header" id="settings-page-header">
      <div class="settings-page-heading" id="settings-page-heading">
        <h1 class="settings-page-title" id="settings-page-title">Settings</h1>
        <p class="settings-page-subtitle" id="settings-page-subtitle">Manage media libraries, monitored folders, Plex discovery, metadata storage, and playback defaults.</p>
      </div>
      <nav class="settings-jump-pills" id="settings-jump-pills" aria-label="Settings sections">
        <a href="#libraries-section" class="settings-jump-pill is-active" data-jump="libraries-section" aria-current="true">Libraries <span class="settings-jump-count" id="settings-tab-library-count">${json.libraries.length}</span></a>
        <a href="#system-section" class="settings-jump-pill" data-jump="system-section">Plex &amp; Metadata</a>
        <a href="#playback-section" class="settings-jump-pill" data-jump="playback-section">Playback</a>
      </nav>
    </header>
    <details class="hb-accordion settings-libraries-section" id="libraries-section" data-section="libraries" aria-labelledby="libraries-heading">
      <summary class="hb-accordion-summary settings-section-header" id="libraries-section-header">
        <div class="settings-section-heading" id="libraries-section-heading">
          <div class="settings-section-title-row">
            <h2 id="libraries-heading">Media Libraries</h2>
            <span class="settings-count-badge" id="libraries-total-badge">${json.libraries.length} libraries</span>
          </div>
          <p class="settings-section-description" id="libraries-total-note">Select a library on the left to inspect folders, scan status, and settings.</p>
        </div>
        <div class="settings-library-actions" id="settings-library-actions">
          <form method="post" action="/settings/scan" class="settings-scan-all-form" id="settings-scan-all-form" data-spa-native>
            <div class="scan-segment" id="scan-all-segment">
              <button type="submit" class="scan-primary" id="scan-all-libraries">${ICONS.scan}<span>Scan all</span></button>
              <button type="button" class="scan-toggle" id="scan-all-toggle" aria-label="Scan all options" aria-expanded="false" aria-controls="scan-all-menu">${ICONS.chevron}</button>
            </div>
            <div class="scan-menu" id="scan-all-menu" role="menu">
              <button type="submit" formaction="/settings/scan?force=true" id="force-scan-all-libraries">Force refresh all</button>
            </div>
          </form>
          <button type="button" class="settings-primary-button" id="open-add-library">${ICONS.plus}<span>Add library</span></button>
        </div>
        <span class="hb-chevron" id="libraries-section-chevron" aria-hidden="true">${ICONS.chevron}</span>
      </summary>
      <div class="library-master-detail" id="library-master-detail">
        <div class="library-rail" id="library-rail">
          <div class="library-rail-filter">
            <input id="library-rail-filter" type="search" placeholder="Find library or path…" aria-label="Find library or path">
            <div id="library-kind-pills" class="library-kind-pills"></div>
          </div>
          <div id="libraries-list-container" class="library-rail-list" role="listbox" aria-label="Libraries"></div>
        </div>
        <div id="library-detail-pane" class="library-detail-pane" aria-live="polite"></div>
      </div>
    </details>
    <div id="system-section" data-section="server">
      <div class="settings-group-label" id="system-section-label">Server &amp; Metadata</div>
      ${plexSection(json)}
      ${metadataSection(json)}
    </div>
    <div id="playback-section" data-section="playback">
      <div class="settings-group-label" id="playback-section-label">Playback &amp; Automation</div>
      ${languageSection(json)}
      ${subtitleSearchSection(json)}
      ${skipSection(json)}
    </div>
    <div id="library-settings-modal-slot"></div>
    ${addLibraryDialog(json, url.searchParams.get("folder"))}${folderPickerDialog()}`;
  const stack = document.createElement("div");
  stack.className = "settings-stack";
  stack.id = "settings-stack";
  stack.innerHTML = head;
  settingsState.root = stack;
  renderLibraryRail(stack, json);
  renderLibraryDetail(stack, json);
  wireGeneral(stack, json);
  wireJumpPills(stack);
  return stack;
}

/** Collect the editable library fields from the settings modal form. */

function libraryFormFields(form) {
  const fields = {
    name: form.elements.name.value || "",
    kind: form.elements.kind.value || "",
    scan_interval_value: String(form.elements.scan_interval_value.value || "0"),
    scan_interval_unit: form.elements.scan_interval_unit.value || "minutes",
  };
  if (form.elements.enabled.checked) fields.enabled = "true";
  if (form.elements.scan_enabled.checked) fields.scan_enabled = "true";
  if (form.elements.show_recently_added.checked) fields.show_recently_added = "true";
  if (form.elements.show_continue_watching.checked) fields.show_continue_watching = "true";
  return fields;
}

function wireGeneral(stack, json) {
  const refresh = () => run(refreshTab().then(() => ({ ok: true })));

  // Library rail search: filters the list in place, keeping the detail stable.
  const railFilter = stack.querySelector("#library-rail-filter");
  railFilter?.addEventListener("input", () => {
    settingsState.search = railFilter.value;
    renderLibraryRail(stack, settingsState.json);
  });

  // Plex
  stack.querySelector("#server-name-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    run(postAsync("/settings/server-name", { server_name: event.target.elements.server_name.value }));
  });
  const disconnect = stack.querySelector("#plex-disconnect-button");
  disconnect?.addEventListener("click", () => {
    if (!window.confirm("Disconnect and revoke harbinger from Plex.tv?")) return;
    run(postAsync("/settings/plex/disconnect", {}).then(() => refresh()));
  });
  stack.querySelector("#plex-claim-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const code = event.target.elements.claim_code.value.trim();
    run(postAsync("/settings/plex/claim", { claim_code: code }).then(() => refresh()));
  });

  // Metadata storage + TMDB token
  let storageConfirmed = false;
  const storageForm = stack.querySelector("#metadata-storage-form");
  const storageDialog = stack.querySelector("#metadata-storage-dialog");
  storageForm?.querySelectorAll('input[name="metadata_storage"]').forEach((radio) => {
    radio.addEventListener("change", () => syncMetadataOptionStyles(stack));
  });
  storageForm?.addEventListener("submit", (event) => {
    const selected = storageForm.querySelector('input[name="metadata_storage"]:checked')?.value;
    const current = json.server.metadataStorage;
    if (!storageConfirmed && selected && selected !== current) {
      event.preventDefault();
      storageDialog?.showModal();
      return;
    }
    event.preventDefault();
    const params = { metadata_storage: selected };
    const token = storageForm.elements.tmdb_bearer_token.value.trim();
    if (token) params.tmdb_bearer_token = token;
    params.copy_existing = storageConfirmed ? storageForm.dataset.copy || "false" : "false";
    storageForm.dataset.copy = params.copy_existing;
    run(postAsync("/settings/preferences", params).then(() => refresh()));
  });
  const confirmStorage = (copy) => {
    storageForm.dataset.copy = copy ? "true" : "false";
    storageConfirmed = true;
    storageDialog?.close();
    storageForm.requestSubmit();
  };
  stack.querySelector("#storage-switch-only")?.addEventListener("click", () => confirmStorage(false));
  stack.querySelector("#storage-switch-copy")?.addEventListener("click", () => confirmStorage(true));

  // Languages
  stack.querySelector("#language-settings-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const form = event.target;
    const params = {
      audio_language_primary: form.elements.audio_language_primary.value,
      language_primary: form.elements.language_primary.value,
      language_secondary: form.elements.language_secondary.value,
    };
    const secondary = form.elements.audio_language_secondary.value;
    if (secondary && secondary !== "none") params.audio_language_secondary = secondary;
    if (form.elements.bilingual_enabled.checked) params.bilingual_enabled = "true";
    run(postAsync("/settings", params).then(() => refresh()));
  });

  // Subtitle search & download
  stack.querySelector("#subtitle-search-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const form = event.target;
    const params = {
      subtitle_minimum_score: form.elements.subtitle_minimum_score.value,
    };
    const apiKey = form.elements.subtitle_provider_api_key.value.trim();
    if (apiKey) params.subtitle_provider_api_key = apiKey;
    if (form.elements.subtitle_automatic_download.checked) params.subtitle_automatic_download = "true";
    run(postAsync("/settings/subtitles", params).then(() => refresh()));
  });

  // Skipping
  stack.querySelector("#skip-settings-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const form = event.target;
    const params = {
      skip_intro_mode: form.elements.skip_intro_mode.value,
      skip_credits_mode: form.elements.skip_credits_mode.value,
    };
    if (form.elements.marker_detection_disabled.checked) params.marker_detection_disabled = "true";
    run(postAsync("/settings/skipping", params).then(() => refresh()));
  });

  // Scan all
  const scanAllForm = stack.querySelector("#settings-scan-all-form");
  scanAllForm?.addEventListener("submit", (event) => {
    event.preventDefault();
    const force = event.submitter?.id === "force-scan-all-libraries";
    run(postAsync("/settings/scan" + (force ? "?force=true" : ""), {}).then(() => refresh()));
  });
  stack.querySelector("#scan-all-toggle")?.addEventListener("click", (event) => {
    event.stopPropagation();
    const menu = stack.querySelector("#scan-all-menu");
    const open = menu.classList.toggle("is-open");
    event.currentTarget.setAttribute("aria-expanded", String(open));
  });
  bindScanMenuOutsideClick();

  // Add-library modal
  const dialog = stack.querySelector("#add-library-dialog");
  const openDialog = () => {
    openModal(dialog);
    stack.querySelector("#new-library-name")?.focus();
  };
  stack.querySelector("#open-add-library")?.addEventListener("click", openDialog);
  stack.querySelectorAll("[data-close-add-library]").forEach((button) =>
    button.addEventListener("click", () => closeModal(dialog)),
  );
  if (url_param("add_library") === "true") openDialog();
  const paths = stack.querySelector("#new-library-paths");
  const updatePathButtons = () => {
    const rows = [...paths.querySelectorAll(".path-row")];
    rows.forEach((row, index) => {
      const remove = row.querySelector(".path-remove");
      remove.disabled = rows.length === 1;
      remove.setAttribute("aria-label", `Remove folder path ${index + 1}`);
      remove.setAttribute("title", `Remove folder path ${index + 1}`);
    });
  };
  stack.querySelector("#add-path")?.addEventListener("click", () => {
    const index = paths.querySelectorAll(".path-row").length;
    const row = document.createElement("div");
    row.className = "path-row";
    row.id = `new-path-row-${index}`;
    row.innerHTML = `<label class="sr-only" id="new-path-label-${index}" for="new-path-${index}">Folder path</label><input id="new-path-${index}" name="path[]" type="text" placeholder="/path/to/media/folder" required><button type="button" class="library-browse-button" data-browse-target="new-path-${index}" data-browse-start="">Browse</button><button type="button" class="path-remove" id="new-path-${index}-remove" aria-label="Remove folder path ${index + 1}" title="Remove folder path ${index + 1}">−</button>`;
    row.querySelector(".path-remove").addEventListener("click", () => {
      row.remove();
      updatePathButtons();
    });
    paths.append(row);
    updatePathButtons();
  });
  updatePathButtons();
  stack.querySelector("#add-library-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const form = event.target;
    const name = form.elements.name.value.trim();
    const kind = form.elements.kind.value;
    const pathsList = [...form.querySelectorAll('input[name="path[]"]')]
      .map((input) => input.value.trim())
      .filter(Boolean);
    if (!pathsList.length) {
      actionStatus("Add at least one folder path.", true);
      return;
    }
    const body = new URLSearchParams();
    body.append("kind", kind);
    body.append("name", name);
    pathsList.forEach((path) => body.append("path[]", path));
    run(
      postAsync("/settings/libraries", body).then(() => {
        closeModal(dialog);
        window.__mplexShellRefresh?.();
        return refresh();
      }),
    );
  });

  // Folder browser modal (GET /api/web/browse).
  const folderBrowser = { path: "/", parent: null, target: null };
  const picker = stack.querySelector("#folder-picker");
  const browseList = stack.querySelector("#browser-dir-list");
  const browsePath = stack.querySelector("#browser-current-path");
  const browseUp = stack.querySelector("#browser-up-btn");
  const loadBrowse = async (path) => {
    let data;
    try {
      const response = await fetch(`/api/web/browse?path=${encodeURIComponent(path)}`, {
        cache: "no-store",
        credentials: "same-origin",
      });
      if (response.status === 401) {
        window.location.assign("/auth");
        return;
      }
      if (!response.ok) {
        window.__mplexShowConnectionLost?.("Could not list folders.");
        return;
      }
      data = await response.json();
    } catch (_) {
      window.__mplexShowConnectionLost?.("Could not list folders.");
      return;
    }
    folderBrowser.path = data.path;
    folderBrowser.parent = data.parent;
    browsePath.textContent = data.path;
    browseUp.disabled = !data.parent;
    browseList.innerHTML = data.folders.length
      ? data.folders
          .map(
            (folder) => `
        <button type="button" class="hb-browser-item" role="option" data-browse-path="${esc(folder.path)}">
          <span class="hb-browser-item-icon" aria-hidden="true">${ICONS.folder}</span>
          <span class="hb-browser-item-name">${esc(folder.name)}</span>
        </button>`,
          )
          .join("")
      : `<div class="hb-browser-empty">No subfolders in ${esc(data.path)}.</div>`;
  };
  const openBrowse = (targetId, startPath) => {
    folderBrowser.target = targetId;
    openModal(picker);
    loadBrowse(startPath?.trim() || "/");
  };
  browseList.addEventListener("click", (event) => {
    const item = event.target.closest("[data-browse-path]");
    if (item) loadBrowse(item.dataset.browsePath);
  });
  browseUp.addEventListener("click", () => {
    if (folderBrowser.parent) loadBrowse(folderBrowser.parent);
  });
  stack.querySelector("#browser-select-btn")?.addEventListener("click", () => {
    const input = stack.querySelector(`#${folderBrowser.target}`);
    if (input) {
      input.value = folderBrowser.path;
      input.focus();
    }
    closeModal(picker);
  });
  stack.querySelectorAll("[data-close-picker]").forEach((button) =>
    button.addEventListener("click", () => closeModal(picker)),
  );
  // Every Browse button in the stack targets the path input next to it
  // (detail-pane folder rows and the add-library path rows, static or dynamic).
  stack.addEventListener("click", (event) => {
    const button = event.target.closest(".library-browse-button[data-browse-target]");
    if (!button) return;
    event.preventDefault();
    openBrowse(button.dataset.browseTarget, button.dataset.browseStart);
  });

  bindModalEscape();
}

function url_param(name) {
  const href = document.getElementById("app")?.dataset.href || location.href;
  return new URL(href, location.href).searchParams.get(name);
}

// ---------------------------------------------------------------------------
// Dashboard tab
// ---------------------------------------------------------------------------

function dashboardTab() {
  const section = document.createElement("div");
  section.className = "dashboard-stack";
  section.id = "dashboard-stack";
  section.innerHTML = `
    <header class="settings-page-header" id="dashboard-page-header">
      <div class="settings-page-heading" id="dashboard-page-heading">
        <h1 class="settings-page-title" id="dashboard-heading">Dashboard</h1>
        <p class="settings-page-subtitle" id="dashboard-subtitle">Live resource use and background work on this server. Samples are collected once a second and retained for two minutes.</p>
      </div>
      <nav class="settings-jump-pills" id="dashboard-jump-pills" aria-label="Dashboard sections">
        <a href="#dashboard-resources-group" class="settings-jump-pill is-active" id="dashboard-jump-resources" data-jump="dashboard-resources-group" aria-current="true">Resources</a>
        <a href="#dashboard-work-group" class="settings-jump-pill" id="dashboard-jump-work" data-jump="dashboard-work-group">Scans &amp; Work</a>
        <a href="#dashboard-library-group" class="settings-jump-pill" id="dashboard-jump-library" data-jump="dashboard-library-group">Library &amp; Disks</a>
      </nav>
    </header>
    <p id="dashboard-status" class="status-line" role="status" aria-live="polite"><span class="status-dot" id="dashboard-status-dot"></span><span id="dashboard-status-text">Connecting to the metrics feed…</span></p>
    <div id="dashboard-resources-group" class="dashboard-group" data-section="resources">
      <div class="settings-group-label" id="dashboard-resources-label">Resources</div>
      <details id="dashboard-cpu-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="dashboard-cpu-summary-bar">
          <span class="hb-accordion-icon hb-accordion-icon-amber" id="dashboard-cpu-summary-icon" aria-hidden="true">${ICONS.cpu}</span>
          <span class="hb-accordion-copy" id="dashboard-cpu-summary-copy"><span class="hb-accordion-title-row" id="dashboard-cpu-title-row"><span class="hb-accordion-title" id="cpu-heading">Processor</span><span class="hb-mono hb-accordion-summary-value" id="dashboard-cpu-summary">—</span></span><small class="hb-accordion-subtitle" id="dashboard-cpu-subtitle">Whole host versus the Harbinger process.</small></span>
          <span class="hb-chevron" id="dashboard-cpu-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="dashboard-cpu-body">
          <canvas id="dashboard-cpu-chart" role="img" aria-label="CPU usage over time"></canvas>
          <div class="legend" id="dashboard-cpu-legend"><span style="--legend-color:#60a5fa">Host CPU</span><span style="--legend-color:#f472b6">Harbinger CPU</span></div>
        </div>
      </details>
      <details id="dashboard-memory-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="dashboard-memory-summary-bar">
          <span class="hb-accordion-icon hb-accordion-icon-sky" id="dashboard-memory-summary-icon" aria-hidden="true">${ICONS.database}</span>
          <span class="hb-accordion-copy" id="dashboard-memory-summary-copy"><span class="hb-accordion-title-row" id="dashboard-memory-title-row"><span class="hb-accordion-title" id="memory-heading">Memory</span><span class="hb-mono hb-accordion-summary-value" id="dashboard-memory-summary">—</span></span><small class="hb-accordion-subtitle" id="dashboard-memory-subtitle">Host utilization and resident process memory.</small></span>
          <span class="hb-chevron" id="dashboard-memory-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="dashboard-memory-body">
          <canvas id="dashboard-memory-chart" role="img" aria-label="Memory usage over time"></canvas>
          <div class="legend" id="dashboard-memory-legend"><span style="--legend-color:#60a5fa">Host memory</span><span style="--legend-color:#f472b6">Harbinger memory</span></div>
        </div>
      </details>
      <details id="dashboard-network-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="dashboard-network-summary-bar">
          <span class="hb-accordion-icon hb-accordion-icon-indigo" id="dashboard-network-summary-icon" aria-hidden="true">${ICONS.chart}</span>
          <span class="hb-accordion-copy" id="dashboard-network-summary-copy"><span class="hb-accordion-title-row" id="dashboard-network-title-row"><span class="hb-accordion-title" id="network-heading">Network traffic</span><span class="hb-mono hb-accordion-summary-value" id="dashboard-network-summary">—</span></span><small class="hb-accordion-subtitle" id="dashboard-network-subtitle">Aggregate non-loopback receive and transmit rates.</small></span>
          <span class="hb-chevron" id="dashboard-network-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="dashboard-network-body">
          <canvas id="dashboard-network-chart" role="img" aria-label="Network traffic over time"></canvas>
          <div class="legend" id="dashboard-network-legend"><span style="--legend-color:#4ade80">Received</span><span style="--legend-color:#fbbf24">Transmitted</span></div>
        </div>
      </details>
      <details id="dashboard-disk-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="dashboard-disk-summary-bar">
          <span class="hb-accordion-icon hb-accordion-icon-emerald" id="dashboard-disk-summary-icon" aria-hidden="true">${ICONS.bolt}</span>
          <span class="hb-accordion-copy" id="dashboard-disk-summary-copy"><span class="hb-accordion-title-row" id="dashboard-disk-title-row"><span class="hb-accordion-title" id="disk-heading">Disk activity</span><span class="hb-mono hb-accordion-summary-value" id="dashboard-disk-summary">—</span></span><small class="hb-accordion-subtitle" id="dashboard-disk-subtitle">Filesystem reads and writes, plus Harbinger's own disk I/O.</small></span>
          <span class="hb-chevron" id="dashboard-disk-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="dashboard-disk-body">
          <canvas id="dashboard-disk-chart" role="img" aria-label="Disk activity over time"></canvas>
          <div class="legend" id="dashboard-disk-legend"><span style="--legend-color:#4ade80">Read</span><span style="--legend-color:#fbbf24">Write</span><span style="--legend-color:#f472b6">Harbinger read</span></div>
        </div>
      </details>
    </div>
    <div id="dashboard-work-group" class="dashboard-group" data-section="work">
      <div class="settings-group-label" id="dashboard-work-label">Scans &amp; Background Work</div>
      <details id="dashboard-scans-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="dashboard-scans-summary-bar">
          <span class="hb-accordion-icon hb-accordion-icon-sky" id="dashboard-scans-summary-icon" aria-hidden="true">${ICONS.scan}</span>
          <span class="hb-accordion-copy" id="dashboard-scans-summary-copy"><span class="hb-accordion-title-row" id="dashboard-scans-title-row"><span class="hb-accordion-title" id="scan-progress-heading">Scan progress</span><span class="hb-mono hb-accordion-summary-value" id="dashboard-scans-summary">Idle</span></span><small class="hb-accordion-subtitle" id="dashboard-scans-subtitle">Processed items for each library currently scanning.</small></span>
          <span class="hb-chevron" id="dashboard-scans-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="dashboard-scans-body">
          <div id="dashboard-scan-progress" class="scan-progress-list"></div>
          <p id="dashboard-scan-empty" class="empty-note">No library scan is currently running.</p>
        </div>
      </details>
      <details id="dashboard-activities-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="dashboard-activities-summary-bar">
          <span class="hb-accordion-icon hb-accordion-icon-indigo" id="dashboard-activities-summary-icon" aria-hidden="true">${ICONS.activity}</span>
          <span class="hb-accordion-copy" id="dashboard-activities-summary-copy"><span class="hb-accordion-title-row" id="dashboard-activities-title-row"><span class="hb-accordion-title" id="activity-heading">Active work</span><span class="hb-mono hb-accordion-summary-value" id="dashboard-activities-summary">Idle</span></span><small class="hb-accordion-subtitle" id="dashboard-activities-subtitle">Library scans and intro/credit detection currently running.</small></span>
          <span class="hb-chevron" id="dashboard-activities-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="dashboard-activities-body-panel">
          <table id="dashboard-activities-table"><thead><tr><th>Type</th><th>Item</th><th>Location</th><th>Elapsed</th></tr></thead><tbody id="dashboard-activities-body"></tbody></table>
          <p id="dashboard-activities-empty" class="empty-note">No active scans or detection tasks.</p>
        </div>
      </details>
    </div>
    <div id="dashboard-library-group" class="dashboard-group" data-section="library">
      <div class="settings-group-label" id="dashboard-library-label">Library &amp; Filesystems</div>
      <details id="dashboard-library-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="dashboard-library-summary-bar">
          <span class="hb-accordion-icon hb-accordion-icon-emerald" id="dashboard-library-summary-icon" aria-hidden="true">${ICONS.folder}</span>
          <span class="hb-accordion-copy" id="dashboard-library-summary-copy"><span class="hb-accordion-title-row" id="dashboard-library-title-row"><span class="hb-accordion-title" id="library-heading">Library</span><span class="hb-mono hb-accordion-summary-value" id="dashboard-library-summary">—</span></span><small class="hb-accordion-subtitle" id="dashboard-library-subtitle">Configured content and stored skip markers.</small></span>
          <span class="hb-chevron" id="dashboard-library-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="dashboard-library-body">
          <dl class="stat-list" id="dashboard-library-stats"><div class="stat-row"><dt>Libraries</dt><dd id="dashboard-library-count">—</dd></div><div class="stat-row"><dt>Audiobooks</dt><dd id="dashboard-audiobook-count">—</dd></div><div class="stat-row"><dt>Movies</dt><dd id="dashboard-movie-count">—</dd></div><div class="stat-row"><dt>TV series</dt><dd id="dashboard-series-count">—</dd></div><div class="stat-row"><dt>Media items</dt><dd id="dashboard-media-count">—</dd></div><div class="stat-row"><dt>Stored markers</dt><dd id="dashboard-marker-count">—</dd></div><div class="stat-row"><dt>Markers added in 24h</dt><dd id="dashboard-marker-recent">—</dd></div><div class="stat-row"><dt>Last sample</dt><dd id="dashboard-updated">—</dd></div></dl>
        </div>
      </details>
      <details id="dashboard-disks-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="dashboard-disks-summary-bar">
          <span class="hb-accordion-icon hb-accordion-icon-sky" id="dashboard-disks-summary-icon" aria-hidden="true">${ICONS.disk}</span>
          <span class="hb-accordion-copy" id="dashboard-disks-summary-copy"><span class="hb-accordion-title-row" id="dashboard-disks-title-row"><span class="hb-accordion-title" id="disks-heading">Filesystems</span><span class="hb-mono hb-accordion-summary-value" id="dashboard-disks-summary">—</span></span><small class="hb-accordion-subtitle" id="dashboard-disks-subtitle">Capacity of mounted disks visible to Harbinger.</small></span>
          <span class="hb-chevron" id="dashboard-disks-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="dashboard-disks-body-panel">
          <table id="dashboard-disks-table"><thead><tr><th>Disk</th><th>Mount</th><th>Used</th><th>Capacity</th></tr></thead><tbody id="dashboard-disks-body"></tbody></table>
          <p id="dashboard-disks-empty" class="empty-note">No filesystem information is available.</p>
        </div>
      </details>
    </div>`;
  wireJumpPills(section);
  startDashboardFeed(section);
  return section;
}

function startDashboardFeed(scope) {
  let timer = null;
  let latest = null;
  const status = scope.querySelector("#dashboard-status");
  const statusText = scope.querySelector("#dashboard-status-text");
  const formatBytes = (value) => {
    const number = Number(value) || 0;
    if (number < 1024) return `${Math.round(number)} B`;
    const units = ["KiB", "MiB", "GiB", "TiB"];
    let scaled = number / 1024;
    let unit = 0;
    while (scaled >= 1024 && unit < units.length - 1) {
      scaled /= 1024;
      unit += 1;
    }
    return `${scaled.toFixed(scaled >= 10 ? 0 : 1)} ${units[unit]}`;
  };
  const formatRate = (value) => `${formatBytes(value)}/s`;
  const formatPercent = (value) => `${(Number(value) || 0).toFixed(1)}%`;
  const setStatus = (text, live) => {
    if (!statusText || !status) return;
    statusText.textContent = text;
    status.classList.toggle("is-error", !live);
  };
  const charts = [
    { id: "dashboard-cpu-chart", max: 100, lines: [{ key: "host_cpu_percent", color: "#60a5fa" }, { key: "process_cpu_percent", color: "#f472b6" }] },
    { id: "dashboard-memory-chart", max: 100, lines: [{ key: "host_memory_percent", color: "#60a5fa" }, { key: "process_memory_bytes", color: "#f472b6", scale: "memory" }] },
    { id: "dashboard-network-chart", max: "auto", lines: [{ key: "network_received_bytes_per_sec", color: "#4ade80" }, { key: "network_transmitted_bytes_per_sec", color: "#fbbf24" }] },
    { id: "dashboard-disk-chart", max: "auto", lines: [{ key: "disk_read_bytes_per_sec", color: "#4ade80" }, { key: "disk_write_bytes_per_sec", color: "#fbbf24" }, { key: "process_disk_read_bytes_per_sec", color: "#f472b6" }] },
  ];
  const valueFor = (sample, line) => {
    const value = Number(sample[line.key]) || 0;
    return line.scale === "memory" && sample.host_memory_total_bytes > 0
      ? (value / sample.host_memory_total_bytes) * 100
      : value;
  };
  function drawCharts() {
    if (!latest) return;
    const series = latest.series || [];
    for (const chart of charts) {
      const canvas = scope.querySelector(`#${chart.id}`);
      if (!canvas) continue;
      const context = canvas.getContext("2d");
      if (!context) continue;
      const ratio = window.devicePixelRatio || 1;
      const width = canvas.clientWidth || 800;
      const height = canvas.clientHeight || 170;
      const pixelWidth = Math.round(width * ratio);
      const pixelHeight = Math.round(height * ratio);
      if (canvas.width !== pixelWidth || canvas.height !== pixelHeight) {
        canvas.width = pixelWidth;
        canvas.height = pixelHeight;
      }
      context.setTransform(ratio, 0, 0, ratio, 0, 0);
      context.clearRect(0, 0, width, height);
      context.strokeStyle = "#243248";
      context.lineWidth = 1;
      for (let index = 0; index <= 4; index += 1) {
        const y = Math.round((height - 1) * index / 4) + 0.5;
        context.beginPath();
        context.moveTo(0, y);
        context.lineTo(width, y);
        context.stroke();
      }
      if (series.length < 2) {
        context.fillStyle = "#8091aa";
        context.font = "13px system-ui, sans-serif";
        context.fillText("Waiting for samples…", 12, height / 2);
        continue;
      }
      let max = chart.max;
      if (max === "auto") {
        max = 1;
        for (const sample of series) for (const line of chart.lines) max = Math.max(max, valueFor(sample, line));
        max *= 1.15;
      }
      chart.lines.forEach((line) => {
        context.beginPath();
        context.strokeStyle = line.color;
        context.lineWidth = 2;
        series.forEach((sample, index) => {
          const x = (index / (series.length - 1)) * (width - 2) + 1;
          const y = height - 1 - Math.min(valueFor(sample, line) / max, 1) * (height - 2);
          if (index === 0) context.moveTo(x, y);
          else context.lineTo(x, y);
        });
        context.stroke();
      });
    }
  }
  function fillRows(tableBody, empty, rows) {
    if (!tableBody || !empty) return;
    tableBody.replaceChildren();
    for (const values of rows) {
      const row = document.createElement("tr");
      for (const value of values) {
        const cell = document.createElement("td");
        cell.textContent = value;
        row.append(cell);
      }
      tableBody.append(row);
    }
    empty.hidden = rows.length > 0;
  }
  function renderScans() {
    const list = scope.querySelector("#dashboard-scan-progress");
    const empty = scope.querySelector("#dashboard-scan-empty");
    if (!list || !empty) return;
    const scans = latest.scans || [];
    list.replaceChildren();
    const makeRow = (label, processed, total, totalRow) => {
      const row = document.createElement("div");
      row.className = totalRow ? "scan-progress-row scan-progress-total" : "scan-progress-row";
      const header = document.createElement("div");
      header.className = "scan-progress-header";
      const name = document.createElement("span");
      name.textContent = label;
      const count = document.createElement("span");
      count.textContent = `${processed} / ${total}`;
      header.append(name, count);
      const bar = document.createElement("div");
      bar.className = "scan-progress-bar";
      bar.setAttribute("role", "progressbar");
      bar.setAttribute("aria-valuemin", "0");
      bar.setAttribute("aria-valuemax", String(total));
      bar.setAttribute("aria-valuenow", String(processed));
      const fill = document.createElement("span");
      fill.style.width = total > 0 ? `${Math.min(100, (processed / total) * 100)}%` : "0%";
      bar.append(fill);
      row.append(header, bar);
      list.append(row);
    };
    let processed = 0;
    let total = 0;
    for (const scan of scans) {
      const scanProcessed = Number(scan.processed) || 0;
      const scanTotal = Number(scan.total) || 0;
      processed += scanProcessed;
      total += scanTotal;
      makeRow(`${scan.library || "Library"} — ${scan.phase || "Scanning"}`, scanProcessed, scanTotal, false);
    }
    if (scans.length > 1) makeRow("All libraries", processed, total, true);
    empty.hidden = scans.length > 0;
    const summary = scope.querySelector("#dashboard-scans-summary");
    if (summary) summary.textContent = scans.length ? `${scans.length} scanning` : "Idle";
  }
  function render() {
    if (!latest) return;
    const current = latest.current || {};
    const library = latest.library || {};
    const setText = (selector, value) => {
      const element = scope.querySelector(selector);
      if (element) element.textContent = value;
    };
    setText("#dashboard-cpu-summary", `Host ${formatPercent(current.host_cpu_percent)} · App ${formatPercent(current.process_cpu_percent)}`);
    setText("#dashboard-memory-summary", `Host ${formatPercent(current.host_memory_percent)} · ${formatBytes(current.process_memory_bytes)}`);
    setText("#dashboard-network-summary", `↓ ${formatRate(current.network_received_bytes_per_sec)} · ↑ ${formatRate(current.network_transmitted_bytes_per_sec)}`);
    setText("#dashboard-disk-summary", `↓ ${formatRate(current.disk_read_bytes_per_sec)} · ↑ ${formatRate(current.disk_write_bytes_per_sec)}`);
    setText("#dashboard-library-count", String(library.libraries ?? 0));
    setText("#dashboard-audiobook-count", String(library.audiobooks ?? 0));
    setText("#dashboard-movie-count", String(library.movies ?? 0));
    setText("#dashboard-series-count", String(library.series ?? 0));
    setText("#dashboard-media-count", String(library.media_items ?? 0));
    setText("#dashboard-marker-count", String(library.markers_total ?? 0));
    setText("#dashboard-marker-recent", String(library.markers_last_24h ?? 0));
    setText("#dashboard-updated", latest.generated_at ? new Date(latest.generated_at * 1000).toLocaleTimeString() : "—");
    const activities = (latest.activities || []).map((activity) => [activity.kind, activity.title, activity.detail, `${activity.elapsed_seconds}s`]);
    setText("#dashboard-activities-summary", activities.length ? `${activities.length} running` : "Idle");
    fillRows(scope.querySelector("#dashboard-activities-body"), scope.querySelector("#dashboard-activities-empty"), activities);
    setText("#dashboard-library-summary", `${library.media_items ?? 0} items`);
    renderScans();
    const disks = (latest.disks || []).map((disk) => [
      disk.name || "Disk",
      disk.mount_point || "—",
      `${formatPercent(disk.used_percent)} used · ${formatBytes(disk.available_bytes)} free`,
      formatBytes(disk.total_bytes),
    ]);
    setText("#dashboard-disks-summary", disks.length ? `${disks.length} mounted` : "None");
    fillRows(scope.querySelector("#dashboard-disks-body"), scope.querySelector("#dashboard-disks-empty"), disks);
    drawCharts();
  }
  async function refresh() {
    try {
      const response = await fetch("/web/dashboard/stats", { cache: "no-store" });
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      latest = await response.json();
      render();
      setStatus(`Live · updated ${new Date().toLocaleTimeString()}`, true);
    } catch (_) {
      setStatus("Connection lost · retrying", false);
    }
  }
  window.__harbingerDashboardCleanup?.();
  window.__harbingerDashboardCleanup = () => {
    if (timer !== null) clearInterval(timer);
    window.removeEventListener("resize", drawCharts);
  };
  window.__harbingerViewCleanup?.();
  window.__harbingerViewCleanup = () => {
    window.__harbingerDashboardCleanup?.();
  };
  window.addEventListener("resize", drawCharts);
  // Charts live inside collapsed accordions: a closed body gives the canvas
  // zero width, so redraw each chart the moment its section opens.
  scope.querySelectorAll("details.hb-accordion").forEach((details) => {
    details.addEventListener("toggle", () => {
      if (details.open) drawCharts();
    });
  });
  refresh();
  timer = setInterval(refresh, 2000);
}

// ---------------------------------------------------------------------------
// Users tab
// ---------------------------------------------------------------------------

// Users tab state: which user the inspector shows. Module-scoped so an
// in-place settings save (refreshTab) keeps the same user open, mirroring
// settingsState.selectedLibrary on the General tab.
const usersState = {
  selectedUser: null,
  search: "",
  json: null,
  root: null,
};

function usersTab(json) {
  usersState.json = json;
  if (!json.users.some((user) => user.id === usersState.selectedUser)) {
    usersState.selectedUser = json.users.length ? json.users[0].id : null;
  }
  const count = json.users.length;
  const countLabel = `${count} ${count === 1 ? "user" : "users"}`;
  const section = document.createElement("div");
  // buildTab wraps the tab in the #settings-stack grid. The section card
  // reuses the Media Libraries chrome (settings-libraries-section): a
  // header toolbar with the count badge and the Add user action, then the
  // rail/inspector master-detail split.
  section.className = "users-panel";
  section.id = "users-panel";
  section.innerHTML = `
    <details class="hb-accordion settings-libraries-section" id="users-section" data-section="users" open aria-labelledby="users-heading">
      <summary class="hb-accordion-summary settings-section-header" id="users-section-header">
        <div class="settings-section-heading" id="users-section-heading">
          <div class="settings-section-title-row" id="users-section-title-row">
            <h2 id="users-heading">Users</h2>
            <span class="settings-count-badge" id="users-count" aria-label="${countLabel}">${countLabel}</span>
          </div>
          <p class="settings-section-description" id="users-section-description">Select a user to inspect and edit their profile, role, access, and password.</p>
        </div>
        <div class="settings-library-actions" id="users-section-actions">
          <button type="button" class="settings-primary-button" id="open-add-user">${ICONS.plus}<span>Add user</span></button>
        </div>
        <span class="hb-chevron" id="users-section-chevron" aria-hidden="true">${ICONS.chevron}</span>
      </summary>
      <div class="library-master-detail" id="users-master-detail">
        <div class="library-rail" id="users-rail">
          <div class="library-rail-filter" id="users-rail-filter">
            <input id="users-rail-search" type="search" placeholder="Find user or role…" aria-label="Find user or role">
          </div>
          <div id="users-list-container" class="library-rail-list" role="listbox" aria-label="Users"></div>
        </div>
        <div id="users-detail-pane" class="library-detail-pane" aria-live="polite"></div>
      </div>
    </details>
    ${addUserDialog()}`;
  usersState.root = section;
  renderUsersRail(section, json);
  renderUsersDetail(section, json);
  wireUsers(section);
  return section;
}

/** Left rail: the selectable user list, styled and filtered like the
 *  library rail (shared search filter and rail-item chrome). */
function renderUsersRail(root, json) {
  const container = root.querySelector("#users-list-container");
  if (!container) return;
  const filtered = json.users.filter((user) =>
    railTextMatches(usersState.search, [
      user.username,
      user.role === "admin" ? "Administrator" : "Guest",
    ]),
  );
  container.innerHTML = filtered.length
    ? filtered
        .map((user) => {
          const selected = user.id === usersState.selectedUser;
          const role = user.role === "admin" ? "Administrator" : "Guest";
          return `<button type="button" class="library-rail-item${selected ? " is-selected" : ""}" data-user-id="${esc(user.id)}" aria-selected="${selected}" title="${user.active ? "Active" : "Disabled"}">
            <span class="library-rail-status ${user.active ? "is-enabled" : "is-disabled"}" id="users-rail-status-${esc(user.id)}"></span>
            <span class="library-rail-name" id="users-rail-name-${esc(user.id)}">${esc(user.username)}</span>
            <span class="type-pill library-rail-kind ${user.role === "admin" ? "user-role-admin" : "user-role-guest"}" id="users-rail-role-${esc(user.id)}">${role}</span>
          </button>`;
        })
        .join("")
    : `<div class="library-empty-state" id="users-rail-empty"><p>${json.users.length ? "No matching users." : "No users yet."}</p>${json.users.length ? "" : "<p>Add the first account with the “Add user” button.</p>"}</div>`;
  container.querySelectorAll(".library-rail-item").forEach((item) => {
    item.addEventListener("click", () => selectUser(item.dataset.userId));
  });
}

function selectUser(id) {
  usersState.selectedUser = id;
  renderUsersRail(usersState.root, usersState.json);
  renderUsersDetail(usersState.root, usersState.json);
}

/** Right inspector pane: the focused detail for the selected user only. */
function renderUsersDetail(root, json) {
  const pane = root.querySelector("#users-detail-pane");
  if (!pane) return;
  const user = json.users.find((item) => item.id === usersState.selectedUser) || json.users[0];
  if (!user) {
    pane.innerHTML = `<div class="library-empty-state" id="users-detail-empty"><p>No user selected.</p><p>Add the first account with the “Add user” button.</p></div>`;
    return;
  }
  pane.innerHTML = userDetail(user);
  wireUsersDetail(pane);
}

/** The selected user's inspector: identity header, profile/access and
 *  password forms, and a compact status footer — the same shape as the
 *  library detail pane. All per-user ids are template-generated. */
function userDetail(user) {
  const id = user.id;
  const role = user.role === "admin" ? "Administrator" : "Guest";
  const state = user.active ? "Active" : "Disabled";
  return `
    <div class="library-detail" id="user-detail-${esc(id)}" data-user-id="${esc(id)}">
      <header class="library-detail-header" id="user-detail-header-${esc(id)}">
        <div class="library-detail-identity" id="user-detail-identity-${esc(id)}">
          <div class="library-detail-title-row" id="user-detail-title-row-${esc(id)}">
            <span class="library-status-dot ${user.active ? "is-enabled" : "is-disabled"}" id="user-detail-status-${esc(id)}" title="${state}"></span>
            <h3 class="library-detail-name" id="user-detail-name-${esc(id)}">${esc(user.username)}</h3>
            <span class="type-pill ${user.role === "admin" ? "user-role-admin" : "user-role-guest"}" id="user-detail-role-${esc(id)}">${role}</span>
            ${user.active ? "" : `<span class="library-disabled-pill" id="user-detail-disabled-${esc(id)}">Disabled</span>`}
          </div>
          <p class="library-detail-meta" id="user-detail-meta-${esc(id)}">ID #${esc(id)} · ${state.toLowerCase()} user</p>
        </div>
      </header>
      <section class="user-detail-body settings-compact" id="user-detail-body-${esc(id)}" aria-label="User settings">
        <form method="post" action="/settings/users/${esc(id)}/update" class="user-detail-row" id="user-update-form-${esc(id)}" aria-label="Profile and access" data-spa-native>
          <label class="field user-detail-field" id="user-username-field-${esc(id)}"><span id="user-username-label-${esc(id)}">Username</span><input id="user-username-${esc(id)}" name="username" type="text" value="${esc(user.username)}" maxlength="64" required autocomplete="username"></label>
          <label class="field user-detail-field" id="user-role-field-${esc(id)}"><span id="user-role-label-${esc(id)}">Role</span><select id="user-role-${esc(id)}" name="user_type"><option value="admin" ${user.role === "admin" ? "selected" : ""}>Administrator</option><option value="guest" ${user.role !== "admin" ? "selected" : ""}>Guest</option></select></label>
          <label class="hb-checkbox" id="user-active-field-${esc(id)}"><input id="user-active-${esc(id)}" type="checkbox" name="is_active" value="true" ${user.active ? "checked" : ""}><span id="user-active-label-${esc(id)}">Account is active</span></label>
          <button type="submit" class="settings-primary-button" id="user-update-save-${esc(id)}">Save changes</button>
        </form>
        <form method="post" action="/settings/users/${esc(id)}/password" class="user-detail-row" id="user-password-form-${esc(id)}" aria-label="Change password" data-spa-native>
          <label class="field user-detail-field" id="user-new-password-field-${esc(id)}"><span id="user-new-password-label-${esc(id)}">New password</span><input id="user-new-password-${esc(id)}" name="password" type="password" minlength="8" required autocomplete="new-password"></label>
          <label class="field user-detail-field" id="user-confirm-password-field-${esc(id)}"><span id="user-confirm-password-label-${esc(id)}">Confirm</span><input id="user-confirm-password-${esc(id)}" name="confirm_password" type="password" minlength="8" required autocomplete="new-password"></label>
          <button type="submit" class="button-secondary" id="user-password-save-${esc(id)}">Update password</button>
        </form>
        <small class="note" id="user-password-note-${esc(id)}">Use at least 8 characters. Changing the administrator password also updates the web sign-in password.</small>
      </section>
      <footer class="library-detail-footer" id="user-detail-footer-${esc(id)}">
        <span class="library-footer-shelves">Role: <strong id="user-footer-role-${esc(id)}">${role}</strong></span>
        <span class="library-footer-status">Status: <strong class="${user.active ? "is-active" : "is-inactive"}" id="user-footer-status-${esc(id)}">${state}</strong></span>
      </footer>
    </div>`;
}

/** Wires the inspector's forms: each POSTs and refreshes the tab in place,
 *  keeping the same user selected (usersState survives the rebuild). */
function wireUsersDetail(pane) {
  const refresh = () => run(refreshTab().then(() => ({ ok: true })));
  pane.querySelectorAll("form[data-spa-native]").forEach((form) => {
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const params = {};
      for (const [key, value] of new FormData(form).entries()) params[key] = value;
      run(postAsync(form.action, params).then(() => refresh()));
    });
  });
}

/** Add-user modal: the same overlay card as the Add Library dialog, opened
 *  from the section header's Add user button. */
function addUserDialog() {
  return `
    <div class="hb-modal" id="add-user-dialog" role="dialog" aria-modal="true" aria-labelledby="add-user-title" aria-describedby="add-user-subtitle">
      <div class="hb-modal-card" id="add-user-card">
        <header class="hb-modal-header" id="add-user-header">
          <div class="hb-modal-heading">
            <h3 id="add-user-title">Add User</h3>
            <p class="hb-modal-subtitle" id="add-user-subtitle">Create a sign-in account for Harbinger and compatible apps.</p>
          </div>
          <button type="button" class="hb-modal-close" id="add-user-close" data-close-add-user aria-label="Close Add User" title="Close Add User">×</button>
        </header>
        <form method="post" action="/settings/users" class="hb-modal-form" id="add-user-form" data-spa-native>
          <label class="field" id="add-user-name-field"><span id="add-user-name-label">Username</span><input id="add-user-name" name="username" type="text" maxlength="64" required autocomplete="off"></label>
          <label class="field" id="add-user-password-field"><span id="add-user-password-label">Password</span><input id="add-user-password" name="password" type="password" minlength="8" required autocomplete="new-password"></label>
          <label class="field" id="add-user-role-field"><span id="add-user-role-label">Role</span><select id="add-user-role" name="user_type"><option value="guest">Guest</option><option value="admin">Administrator</option></select></label>
          <small class="note" id="add-user-note">Guests can use the account in compatible apps. Administrators can also manage Harbinger's settings.</small>
        </form>
        <footer class="hb-modal-footer" id="add-user-footer">
          <button type="button" class="button-secondary" id="add-user-cancel" data-close-add-user>Cancel</button>
          <button type="submit" form="add-user-form" class="settings-primary-button" id="add-user-submit">Create user</button>
        </footer>
      </div>
    </div>`;
}

function wireUsers(section) {
  // Rail search: filters the list in place, keeping the selection stable —
  // the same behavior as the library rail filter.
  const railSearch = section.querySelector("#users-rail-search");
  railSearch?.addEventListener("input", () => {
    usersState.search = railSearch.value;
    renderUsersRail(section, usersState.json);
  });
  const dialog = section.querySelector("#add-user-dialog");
  const openDialog = () => {
    openModal(dialog);
    section.querySelector("#add-user-name")?.focus();
  };
  section.querySelector("#open-add-user")?.addEventListener("click", openDialog);
  section.querySelectorAll("[data-close-add-user]").forEach((button) =>
    button.addEventListener("click", () => closeModal(dialog)),
  );
  section.querySelector("#add-user-form")?.addEventListener("submit", (event) => {
    event.preventDefault();
    const form = event.target;
    const params = {};
    for (const [key, value] of new FormData(form).entries()) params[key] = value;
    run(postAsync(form.action, params).then(() => {
      closeModal(dialog);
      return refreshTab().then(() => ({ ok: true }));
    }));
  });
  bindModalEscape();
}

// ---------------------------------------------------------------------------
// Logs tab
// ---------------------------------------------------------------------------

function logsTab(json) {
  const section = document.createElement("div");
  // buildTab wraps the tab in the #settings-stack grid. The live view is a
  // Media Libraries-style section card: a header toolbar (title + live line
  // count + the pause/copy/download/clear actions) over the filters and the
  // streamed output.
  section.className = "logs-panel";
  section.id = "logs-section";
  const levelOptions = json.options.logLevels
    .map((level) => `<option value="${level.value}" ${level.value === json.logLevel ? "selected" : ""}>${esc(level.label)}</option>`)
    .join("");
  section.innerHTML = `
    <header class="settings-page-header" id="logs-page-header">
      <div class="settings-page-heading" id="logs-page-heading">
        <h1 class="settings-page-title" id="logs-heading">Logs</h1>
        <p class="settings-page-subtitle" id="logs-subtitle">Recent server and request events, streamed live from this server.</p>
      </div>
      <span id="settings-logs-live" role="status">Connecting…</span>
    </header>
    <details class="hb-accordion settings-libraries-section" id="logs-view-section" data-section="logs" open aria-labelledby="logs-view-heading">
      <summary class="hb-accordion-summary settings-section-header" id="logs-view-header">
        <div class="settings-section-heading" id="logs-view-heading-copy">
          <div class="settings-section-title-row" id="logs-view-title-row">
            <h2 id="logs-view-heading">Live view</h2>
            <span class="settings-count-badge" id="settings-logs-count" role="status" aria-live="polite"></span>
          </div>
          <p class="settings-section-description" id="logs-view-description">Search, filter by level, or export. The live view keeps up to 1000 entries; downloads include up to 20000.</p>
        </div>
        <div class="settings-library-actions" id="logs-view-actions">
          <div class="log-actions">
            <button class="button-secondary log-icon-button" id="settings-logs-pause" type="button" aria-label="Pause log updates" title="Pause log updates" aria-pressed="false"><svg class="log-pause-icon" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M9 5v14"/><path d="M15 5v14"/></svg><svg class="log-play-icon" viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z"/></svg></button>
            <button class="button-secondary log-icon-button" id="settings-logs-copy" type="button" aria-label="Copy visible log entries" title="Copy visible log entries"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/></svg></button>
            <a class="button-link button-secondary log-icon-button" id="settings-logs-download" href="/settings/logs/download" download aria-label="Download log history" title="Download log history"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M5 21h14"/></svg></a>
            <button class="button-secondary log-icon-button" id="settings-logs-clear" type="button" aria-label="Clear log" title="Clear log"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="M6 7l1 14h10l1-14"/></svg></button>
            <button class="button-secondary log-follow" id="settings-logs-follow" type="button" aria-label="Scroll to latest log entries" title="Scroll to latest log entries" hidden>↓ Latest</button>
          </div>
        </div>
        <span class="hb-chevron" id="logs-view-chevron" aria-hidden="true">${ICONS.chevron}</span>
      </summary>
      <div class="logs-view-body" id="logs-view-body">
        <div class="log-filters">
          <label class="log-search-field" for="settings-logs-search">Search log entries <input id="settings-logs-search" type="search" placeholder="Search log entries…" autocomplete="off"></label>
          <label class="log-reverse" title="Reverse filter (show non-matching)"><input id="settings-logs-reverse" type="checkbox"> Reverse</label>
          <div class="log-level-field"><label>Log level <select id="settings-logs-level">${levelOptions}</select></label></div>
          <span id="settings-logs-copy-status" role="status" aria-live="polite"></span>
        </div>
        <p id="settings-logs-empty" class="note">No log entries yet.</p>
        <pre class="settings-logs" id="settings-logs-output"></pre>
      </div>
    </details>`;
  wireLogs(section);
  return section;
}

function wireLogs(section) {
  const logOutput = section.querySelector("#settings-logs-output");
  const logSearch = section.querySelector("#settings-logs-search");
  const logReverse = section.querySelector("#settings-logs-reverse");
  const logCount = section.querySelector("#settings-logs-count");
  const logEmpty = section.querySelector("#settings-logs-empty");
  const logFollowButton = section.querySelector("#settings-logs-follow");
  const logCopyButton = section.querySelector("#settings-logs-copy");
  const logCopyStatus = section.querySelector("#settings-logs-copy-status");
  const logLiveStatus = section.querySelector("#settings-logs-live");
  const logLevelSelect = section.querySelector("#settings-logs-level");
  const logPauseButton = section.querySelector("#settings-logs-pause");
  const logClearButton = section.querySelector("#settings-logs-clear");

  let logLines = [];
  let visibleLogLines = [];
  let followLogs = true;
  let logsPaused = false;
  let lastSequence = 0;
  let socket = null;
  let reconnectTimer = null;
  let closed = false;

  const isAtBottom = () => logOutput.scrollHeight - logOutput.scrollTop - logOutput.clientHeight <= 4;
  const scrollToLatest = () => {
    logOutput.scrollTop = logOutput.scrollHeight;
  };
  const updateFollowButton = () => {
    logFollowButton.hidden = isAtBottom();
  };
  const logTimestampPattern = /^(\d\d\d\d-\d\d-\d\d \d\d:\d\d:\d\d)(?:\s+([+-]\d\d:?\d\d))?\s+\[(TRC|DBG|INF|WRN|ERR)\]\s+tag=([^\s]+)(\s*)(.*)$/i;
  const logLevelName = (code) => code.toUpperCase() === "ERR" ? "error" : code.toUpperCase() === "WRN" ? "warn" : code.toUpperCase() === "DBG" ? "debug" : code.toUpperCase() === "TRC" ? "trace" : "info";
  const padLogPart = (value) => String(value).padStart(2, "0");
  const localLogTimestamp = (timestamp, offset) => {
    if (!offset) return timestamp;
    const normalizedOffset = offset.replace(/^([+-]\d\d):?(\d\d)$/, "$1:$2");
    const date = new Date(timestamp.replace(" ", "T") + normalizedOffset);
    if (Number.isNaN(date.getTime())) return timestamp;
    return `${date.getFullYear()}-${padLogPart(date.getMonth() + 1)}-${padLogPart(date.getDate())} ${padLogPart(date.getHours())}:${padLogPart(date.getMinutes())}:${padLogPart(date.getSeconds())}`;
  };
  const localLogLine = (line) => {
    const parts = line.match(logTimestampPattern);
    if (!parts) return line;
    return `${localLogTimestamp(parts[1], parts[2])} [${parts[3].toUpperCase()}] tag=${parts[4]}${parts[5] || " "}${parts[6]}`;
  };
  const levelThreshold = (value) => value === "trace" ? 0 : value === "debug" ? 1 : value === "info" ? 2 : value === "warn" ? 3 : 4;
  const lineLevelRank = (line) => {
    const parts = line.match(logTimestampPattern);
    if (!parts) return null;
    const code = parts[3].toUpperCase();
    return code === "TRC" ? 0 : code === "DBG" ? 1 : code === "INF" ? 2 : code === "WRN" ? 3 : 4;
  };
  const appendLogSpan = (parent, className, text) => {
    const span = document.createElement("span");
    span.className = className;
    span.textContent = text;
    parent.append(span);
  };
  const appendLogMessage = (parent, message) => {
    const keyValuePattern = /(^|\s)([A-Za-z_][A-Za-z0-9_.-]*)=("(?:\\.|[^"])*"|'(?:\\.|[^'])*'|[^\s]+)/g;
    let offset = 0;
    let match;
    while ((match = keyValuePattern.exec(message)) !== null) {
      const keyStart = match.index + match[1].length;
      parent.append(document.createTextNode(message.slice(offset, keyStart)));
      appendLogSpan(parent, "log-key", `${match[2]}=`);
      appendLogSpan(parent, "log-value", match[3]);
      offset = keyValuePattern.lastIndex;
    }
    parent.append(document.createTextNode(message.slice(offset)));
  };
  const renderLogLines = (lines) => {
    logOutput.replaceChildren();
    lines.forEach((line, index) => {
      if (index > 0) logOutput.append(document.createTextNode("\n"));
      const parts = line.match(logTimestampPattern);
      if (!parts) {
        logOutput.append(document.createTextNode(line));
        return;
      }
      const styledLine = document.createElement("span");
      appendLogSpan(styledLine, "log-timestamp", localLogTimestamp(parts[1], parts[2]));
      styledLine.append(document.createTextNode(" "));
      const level = parts[3].toUpperCase();
      appendLogSpan(styledLine, `log-level-${logLevelName(level)}`, `[${level}]`);
      styledLine.append(document.createTextNode(" "));
      appendLogSpan(styledLine, "log-key", "tag=");
      appendLogSpan(styledLine, "log-tag-source", parts[4]);
      if (parts[5]) styledLine.append(document.createTextNode(parts[5]));
      else if (parts[6]) styledLine.append(document.createTextNode(" "));
      appendLogMessage(styledLine, parts[6]);
      logOutput.append(styledLine);
    });
  };
  const filterLogs = () => {
    const query = logSearch.value.trim().toLocaleLowerCase();
    const reverse = logReverse.checked && query !== "";
    const threshold = levelThreshold(logLevelSelect.value);
    visibleLogLines = logLines.filter((line) => {
      const rank = lineLevelRank(line);
      if (rank !== null && rank < threshold) return false;
      if (query === "") return true;
      return line.toLocaleLowerCase().includes(query) !== reverse;
    });
    renderLogLines(visibleLogLines);
    logEmpty.hidden = logLines.length !== 0;
    logCount.textContent = `${visibleLogLines.length} of ${logLines.length} lines`;
    if (followLogs) scrollToLatest();
    updateFollowButton();
  };
  logOutput.addEventListener("scroll", () => {
    followLogs = isAtBottom();
    updateFollowButton();
  });
  logFollowButton.addEventListener("click", () => {
    followLogs = true;
    scrollToLatest();
    updateFollowButton();
  });
  const setLogPaused = (paused) => {
    logsPaused = paused;
    const label = paused ? "Resume log updates" : "Pause log updates";
    logPauseButton.setAttribute("aria-label", label);
    logPauseButton.title = label;
    logPauseButton.classList.toggle("is-paused", paused);
    logPauseButton.setAttribute("aria-pressed", String(paused));
    if (!paused) {
      followLogs = true;
      filterLogs();
      scrollToLatest();
      updateFollowButton();
    }
  };
  logPauseButton.addEventListener("click", () => setLogPaused(!logsPaused));
  logSearch.addEventListener("input", filterLogs);
  logReverse.addEventListener("change", filterLogs);
  logLevelSelect.addEventListener("change", () => {
    filterLogs();
    run(postAsync("/settings/logs/level", { level: logLevelSelect.value }));
  });
  logClearButton.addEventListener("click", () => run(postAsync("/settings/logs/clear", {})));
  const copyLogText = async (text) => {
    if (navigator.clipboard?.writeText) {
      try {
        await navigator.clipboard.writeText(text);
        return;
      } catch (_) {}
    }
    const textarea = document.createElement("textarea");
    textarea.value = text;
    textarea.setAttribute("readonly", "");
    textarea.style.position = "fixed";
    textarea.style.opacity = "0";
    document.body.append(textarea);
    textarea.select();
    let copied = false;
    try {
      copied = document.execCommand("copy");
    } finally {
      textarea.remove();
    }
    if (!copied) throw new Error("Clipboard copy failed");
  };
  logCopyButton.addEventListener("click", async () => {
    const lines = visibleLogLines.map(localLogLine);
    logCopyButton.disabled = true;
    try {
      await copyLogText(lines.join("\n"));
      logCopyStatus.textContent = `Copied ${lines.length} visible log lines.`;
    } catch (_) {
      logCopyStatus.textContent = "Could not copy the visible log lines.";
    } finally {
      logCopyButton.disabled = false;
    }
  });

  const connectLogs = () => {
    if (closed) return;
    const protocol = location.protocol === "https:" ? "wss:" : "ws:";
    socket = new WebSocket(`${protocol}//${location.host}/settings/logs/socket`);
    socket.addEventListener("open", () => {
      logLiveStatus.textContent = "Live";
    });
    socket.addEventListener("message", (event) => {
      let update;
      try {
        update = JSON.parse(event.data);
      } catch (_) {
        return;
      }
      if (update.type === "snapshot" && Array.isArray(update.lines)) {
        logLines = update.lines;
        lastSequence = update.sequence;
      } else if (update.type === "cleared") {
        logLines = [];
        lastSequence = update.sequence;
      } else if (update.type === "entry" && update.sequence > lastSequence) {
        logLines.push(update.line);
        if (logLines.length > 1000) logLines.shift();
        lastSequence = update.sequence;
      } else {
        return;
      }
      if (!logsPaused) filterLogs();
    });
    socket.addEventListener("close", () => {
      if (closed) return;
      logLiveStatus.textContent = "Reconnecting…";
      reconnectTimer = setTimeout(connectLogs, 1500);
    });
    socket.addEventListener("error", () => socket.close());
  };
  filterLogs();
  connectLogs();
  window.__harbingerViewCleanup = () => {
    closed = true;
    clearTimeout(reconnectTimer);
    socket?.close();
  };
}

// ---------------------------------------------------------------------------
// View registration
// ---------------------------------------------------------------------------

function buildTab(json, tab, ctx) {
  if (tab === "general") return generalTab(json, ctx);
  const wrapper = document.createElement("div");
  wrapper.className = "settings-stack";
  wrapper.id = "settings-stack";
  wrapper.append(
    tab === "dashboard"
      ? dashboardTab()
      : tab === "users"
        ? usersTab(json)
        : tab === "integrations"
          ? integrationsTab()
          : logsTab(json),
  );
  return wrapper;
}

window.__harbingerRegisterView(
  (url) => (url.pathname === "/settings" ? SETTINGS_URL : null),
  (json, url, root) => {
    window.__harbingerViewCleanup?.();
    root.dataset.href = url.pathname + url.search;
    const tab = url.searchParams.get("tab") || "general";
    root.replaceChildren();
    const page = document.createElement("div");
    page.className = "settings-page";
    page.id = "settings-view";
    page.append(buildTab(json, tab, { url }));
    root.append(page);
    document.title = "Settings · harbinger";
  },
);

// ---------------------------------------------------------------------------
// Integrations: the Model Context Protocol endpoint and its tokens
// ---------------------------------------------------------------------------

const MCP_STATUS_URL = "/api/web/mcp";

function integrationsTab() {
  const section = document.createElement("div");
  // buildTab already wraps every non-general tab in a #settings-stack grid;
  // this element only carries the panel hook and its own id.
  section.className = "integrations-panel";
  section.id = "integrations-panel";
  section.setAttribute("aria-labelledby", "integrations-heading");
  section.innerHTML = `
    <header class="settings-page-header" id="integrations-page-header">
      <div class="settings-page-heading" id="integrations-page-heading">
        <h1 class="settings-page-title" id="integrations-heading">Integrations</h1>
        <p class="settings-page-subtitle" id="integrations-subtitle">Model Context Protocol access for AI clients and the OPDS book catalog. Tokens are named, scoped, and revocable; every tool call is audited.</p>
      </div>
    </header>
    <p class="empty-note" id="integrations-loading">Loading MCP settings…</p>`;
  wireIntegrationsTab(section);
  return section;
}

async function wireIntegrationsTab(section) {
  const status = section.querySelector("#integrations-loading");
  let json;
  let opdsStatus = null;
  let audit = { actions: [] };
  let pendingConfirmations = [];
  try {
    const [mcpResp, opdsResp, auditResp, confResp] = await Promise.all([
      fetch(MCP_STATUS_URL, { cache: "no-store", credentials: "same-origin" }),
      fetch("/api/web/opds", { cache: "no-store", credentials: "same-origin" }).catch(() => null),
      fetch("/api/web/mcp/audit?limit=20", { cache: "no-store", credentials: "same-origin" }).catch(() => null),
      fetch("/api/web/mcp/confirmations", { cache: "no-store", credentials: "same-origin" }).catch(() => null),
    ]);
    if (mcpResp.status === 401) {
      window.location.assign("/auth");
      return;
    }
    if (!mcpResp.ok) throw new Error(`Request failed (${mcpResp.status}).`);
    json = await mcpResp.json();
    if (opdsResp?.ok) opdsStatus = await opdsResp.json().catch(() => null);
    if (auditResp?.ok) audit = await auditResp.json().catch(() => ({ actions: [] }));
    if (confResp?.ok) pendingConfirmations = ((await confResp.json().catch(() => ({}))).confirmations) || [];
  } catch (error) {
    status.textContent = `Could not load MCP settings: ${error.message}`;
    status.className = "flash-error";
    window.__mplexShowConnectionLost?.("Could not load MCP settings.");
    return;
  }

  const endpoint = `${location.origin}/mcp`;
  const opdsEndpoint = `${location.origin}/opds`;
  const opdsIsEnabled = Boolean(opdsStatus?.enabled);
  const tokens = json.tokens || [];
  const activeTokens = tokens.filter((t) => !t.revoked).length;
  const rows = mcpTokenRows(tokens);
  const auditActions = audit.actions || [];
  const auditSummary = `${pendingConfirmations.length} pending · ${auditActions.length} recent ${auditActions.length === 1 ? "call" : "calls"}`;

  section.innerHTML = `
    <header class="settings-page-header" id="integrations-page-header">
      <div class="settings-page-heading" id="integrations-page-heading">
        <h1 class="settings-page-title" id="integrations-heading">Integrations</h1>
        <p class="settings-page-subtitle" id="integrations-subtitle">Model Context Protocol access for AI clients and the OPDS book catalog. Tokens are named, scoped, and revocable; every tool call is audited.</p>
      </div>
      <nav class="settings-jump-pills" id="integrations-jump-pills" aria-label="Integrations sections">
        <a href="#mcp-group-section" class="settings-jump-pill is-active" id="integrations-jump-mcp" data-jump="mcp-group-section" aria-current="true">Model Context Protocol <span class="settings-jump-count" id="integrations-tab-token-count">${tokens.length}</span></a>
        <a href="#mcp-activity-accordion" class="settings-jump-pill" id="integrations-jump-activity" data-jump="mcp-activity-accordion">Audit &amp; Approvals</a>
        <a href="#opds-group-section" class="settings-jump-pill" id="integrations-jump-opds" data-jump="opds-group-section">OPDS Catalog</a>
      </nav>
    </header>
    <div id="mcp-group-section" data-section="mcp">
      <div class="settings-group-label" id="mcp-group-label">Model Context Protocol (MCP)</div>
      <details id="mcp-endpoint-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="mcp-endpoint-summary">
          <span class="hb-accordion-icon hb-accordion-icon-sky" id="mcp-endpoint-summary-icon" aria-hidden="true">${ICONS.terminal}</span>
          <span class="hb-accordion-copy" id="mcp-endpoint-summary-copy">
            <span class="hb-accordion-title-row" id="mcp-endpoint-title-row">
              <span class="hb-accordion-title" id="mcp-endpoint-heading">MCP Server Endpoint</span>
              <span class="hb-badge hb-badge-status ${json.enabled ? "is-connected" : ""}" id="mcp-enabled-badge"><span class="hb-badge-dot" id="mcp-enabled-badge-dot"></span><span id="mcp-enabled-badge-text">${json.enabled ? "Enabled" : "Disabled"}</span></span>
              <span class="hb-mono hb-accordion-summary-value" id="mcp-endpoint-summary-url">${esc(endpoint)}</span>
            </span>
            <small class="hb-accordion-subtitle" id="mcp-endpoint-subtitle">Streamable HTTP endpoint for AI agents and MCP-compatible tools.</small>
          </span>
          <span class="hb-chevron" id="mcp-endpoint-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="mcp-endpoint-body">
          <div class="hb-field-row" id="mcp-endpoint-row">
            <label class="field" id="mcp-endpoint-field"><span>Endpoint</span><input id="mcp-endpoint" type="text" readonly value="${esc(endpoint)}"></label>
            <label class="hb-checkbox" id="mcp-enabled-field"><input type="checkbox" id="mcp-enabled" ${json.enabled ? "checked" : ""}><span id="mcp-enabled-label">MCP endpoint is enabled</span></label>
          </div>
          <p class="settings-note" id="mcp-endpoint-note">Point an MCP client at this Streamable HTTP endpoint and send the token as <code>Authorization: Bearer</code>. Clients that only speak stdio can bridge it with <code>mcp-remote</code>.</p>
        </div>
      </details>
      <details id="mcp-tokens-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="mcp-tokens-summary">
          <span class="hb-accordion-icon hb-accordion-icon-amber" id="mcp-tokens-summary-icon" aria-hidden="true">${ICONS.key}</span>
          <span class="hb-accordion-copy" id="mcp-tokens-summary-copy">
            <span class="hb-accordion-title-row" id="mcp-tokens-title-row">
              <span class="hb-accordion-title" id="mcp-tokens-heading">Access Tokens</span>
              <span class="settings-count-badge" id="mcp-tokens-count-badge">${activeTokens} active · ${tokens.length} total</span>
            </span>
            <small class="hb-accordion-subtitle" id="mcp-tokens-subtitle">Create, scope, and revoke bearer tokens for individual AI clients.</small>
          </span>
          <span class="hb-chevron" id="mcp-tokens-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="mcp-tokens-body-panel">
          <table id="mcp-tokens-table" aria-labelledby="mcp-tokens-heading">
            <thead><tr><th>Name</th><th>Scope</th><th>State</th><th>Last used</th><th><span class="visually-hidden">Actions</span></th></tr></thead>
            <tbody id="mcp-tokens-body">${rows}</tbody>
          </table>
          <form class="hb-field-row hb-form-divider" id="mcp-token-form" data-spa-native>
            <label class="field" id="mcp-token-name-field"><span>Name</span><input id="mcp-token-name" name="name" type="text" placeholder="e.g. Claude Desktop" maxlength="64" required autocomplete="off"></label>
            <label class="field" id="mcp-token-scope-field"><span>Scope</span><select id="mcp-token-scope" name="scope"><option value="read">read — inspect and diagnose</option><option value="manage">manage — scans, matches, watch state</option><option value="admin">admin — change the server log level</option></select></label>
            <button type="submit" class="settings-primary-button" id="mcp-token-submit">${ICONS.plus}<span>Create token</span></button>
          </form>
          <div class="mcp-token-reveal" id="mcp-token-reveal" role="status" hidden>
            <p class="note" id="mcp-token-reveal-note">This token is shown once and cannot be recovered. Select it and copy it now.</p>
            <input class="mcp-token-value" id="mcp-token-value" type="text" readonly spellcheck="false" aria-label="New MCP token">
            <div class="action-row" id="mcp-token-reveal-actions">
              <button type="button" class="settings-primary-button" id="mcp-token-copy">Copy token</button>
              <button type="button" class="button-secondary" id="mcp-token-done">Done</button>
            </div>
          </div>
        </div>
      </details>
      <details id="mcp-activity-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="mcp-activity-summary">
          <span class="hb-accordion-icon hb-accordion-icon-indigo" id="mcp-activity-summary-icon" aria-hidden="true">${ICONS.shield}</span>
          <span class="hb-accordion-copy" id="mcp-activity-summary-copy">
            <span class="hb-accordion-title-row" id="mcp-activity-title-row">
              <span class="hb-accordion-title" id="mcp-activity-heading">Approvals &amp; Audit Log</span>
              ${pendingConfirmations.length ? `<span class="hb-badge hb-badge-status is-pending" id="mcp-confirmations-badge"><span class="hb-badge-dot" id="mcp-confirmations-badge-dot"></span><span id="mcp-confirmations-badge-text">${pendingConfirmations.length} waiting</span></span>` : ""}
              <span class="hb-mono hb-accordion-summary-value" id="mcp-activity-summary-value">${esc(auditSummary)}</span>
            </span>
            <small class="hb-accordion-subtitle" id="mcp-activity-subtitle">Operator confirmations for destructive tool calls and recent MCP execution history.</small>
          </span>
          <span class="hb-chevron" id="mcp-activity-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="mcp-activity-body">
          <h4 id="mcp-confirmations-heading">Pending confirmations</h4>
          <ul id="mcp-confirmations-list"><li class="mcp-list-empty" id="mcp-confirmations-loading">Loading…</li></ul>
          <div class="hb-form-divider" id="mcp-actions-divider"></div>
          <h4 id="mcp-actions-heading">Recent actions</h4>
          <div class="mcp-audit-scroll" id="mcp-audit-scroll">
            <table id="mcp-audit-table" aria-labelledby="mcp-actions-heading">
              <thead><tr><th>Result</th><th>Tool</th><th>Token</th><th>Time</th></tr></thead>
              <tbody id="mcp-audit-body"></tbody>
            </table>
          </div>
          <p class="note" id="mcp-audit-empty" hidden>No MCP tool calls yet.</p>
        </div>
      </details>
    </div>
    <div id="opds-group-section" data-section="opds">
      <div class="settings-group-label" id="opds-group-label">Catalog Feeds</div>
      <details id="opds-accordion" class="hb-accordion">
        <summary class="hb-accordion-summary" id="opds-summary">
          <span class="hb-accordion-icon hb-accordion-icon-emerald" id="opds-summary-icon" aria-hidden="true">${ICONS.book}</span>
          <span class="hb-accordion-copy" id="opds-summary-copy">
            <span class="hb-accordion-title-row" id="opds-title-row">
              <span class="hb-accordion-title" id="opds-heading">OPDS Catalog</span>
              <span class="hb-badge hb-badge-status ${opdsIsEnabled ? "is-connected" : ""}" id="opds-enabled-badge"><span class="hb-badge-dot" id="opds-enabled-badge-dot"></span><span id="opds-enabled-badge-text">${opdsIsEnabled ? "Enabled" : "Disabled"}</span></span>
              <span class="hb-mono hb-accordion-summary-value" id="opds-summary-url">${esc(opdsEndpoint)}</span>
            </span>
            <small class="hb-accordion-subtitle" id="opds-subtitle">Atom feed for e-book and audiobook reader applications.</small>
          </span>
          <span class="hb-chevron" id="opds-chevron" aria-hidden="true">${ICONS.chevron}</span>
        </summary>
        <div class="hb-accordion-body" id="opds-body">
          <div class="hb-field-row" id="opds-row">
            <label class="field" id="opds-endpoint-field"><span>Catalog URL</span><input id="opds-endpoint" type="text" readonly value="${esc(opdsEndpoint)}"></label>
            <label class="hb-checkbox" id="opds-enabled-field"><input type="checkbox" id="opds-enabled" ${opdsIsEnabled ? "checked" : ""}><span id="opds-enabled-label">OPDS catalog is enabled</span></label>
          </div>
          <p class="settings-note" id="opds-note">Point an OPDS reader app at this catalog URL. Readers sign in with a Harbinger web account from the Users tab; covers and downloads serve the same stored files as the web UI.</p>
        </div>
      </details>
    </div>`;
  wireJumpPills(section);

  const enabled = section.querySelector("#mcp-enabled");
  // The header badge mirrors the checkbox so the panel's state is readable
  // at a glance; a rejected toggle snaps both back together.
  const syncEnabledBadge = () => {
    const badge = section.querySelector("#mcp-enabled-badge");
    badge.classList.toggle("is-connected", enabled.checked);
    section.querySelector("#mcp-enabled-badge-text").textContent = enabled.checked ? "Enabled" : "Disabled";
  };
  enabled.addEventListener("change", async () => {
    const result = await postJson("/api/web/mcp/enabled", { enabled: enabled.checked });
    actionStatus(result.ok ? "MCP endpoint updated." : result.message, !result.ok);
    if (!result.ok) enabled.checked = !enabled.checked;
    syncEnabledBadge();
  });

  const form = section.querySelector("#mcp-token-form");
  form.addEventListener("submit", async (event) => {
    event.preventDefault();
    const submit = section.querySelector("#mcp-token-submit");
    const result = await postJson("/api/web/mcp/tokens", {
      name: section.querySelector("#mcp-token-name").value,
      scope: section.querySelector("#mcp-token-scope").value,
    });
    if (!result.ok) {
      actionStatus(result.message, true);
      return;
    }
    actionStatus(`Token "${result.record.name}" created.`, false);
    // The panel is already on screen when the form submits, so reveal into it
    // directly and refresh only the table. Nothing re-renders over the token.
    revealMcpToken(result.token);
    withBusy(submit, refreshMcpTokenRows(section));
  });

  // Token actions refresh the table in place: a full tab rebuild would wipe a
  // token that is still on screen because it was just created.
  section.querySelector("#mcp-tokens-body")?.addEventListener("click", async (event) => {
    const button = event.target.closest("[data-token-action]");
    if (!button) return;
    const action = button.dataset.tokenAction;
    const id = encodeURIComponent(button.dataset.tokenId);
    const labels = { revoke: "revoked", reinstate: "reinstated", delete: "deleted" };
    const result = await postJson(`/api/web/mcp/tokens/${id}/${action}`, {});
    actionStatus(result.ok ? `Token ${labels[action]}.` : result.message, !result.ok);
    if (result.ok) refreshMcpTokenRows(section);
  });

  // Changing a token's scope edits it in place; the table refreshes either
  // way so a rejected change snaps the selector back to the stored scope.
  section.querySelector("#mcp-tokens-body")?.addEventListener("change", async (event) => {
    const select = event.target.closest("[data-token-scope]");
    if (!select) return;
    const id = encodeURIComponent(select.dataset.tokenScope);
    const result = await postJson(`/api/web/mcp/tokens/${id}/scope`, { scope: select.value });
    actionStatus(result.ok ? `Token scope set to ${select.value}.` : result.message, !result.ok);
    refreshMcpTokenRows(section);
  });

  const auditBody = section.querySelector("#mcp-audit-body");
  const auditEmpty = section.querySelector("#mcp-audit-empty");
  auditEmpty.hidden = auditActions.length > 0;
  auditBody.replaceChildren(
    ...auditActions.map((action) => {
      const row = document.createElement("tr");
      row.id = `mcp-audit-row-${esc(action.tool)}-${esc(String(action.at))}`;
      // Which token acted is the point of the audit: without it a row only
      // says something ran, not who ran it.
      const token = action.tokenName || action.token || "unknown token";
      row.innerHTML = `
        <td><span class="type-pill ${action.ok ? "is-emerald" : "is-rose"}" id="mcp-audit-result-${esc(action.tool)}-${esc(String(action.at))}">${action.ok ? "ok" : "failed"}</span></td>
        <td class="hb-mono">${esc(action.tool)}</td>
        <td>${esc(token)}</td>
        <td class="hb-mono mcp-audit-time">${esc(new Date(action.at * 1000).toLocaleString())}</td>`;
      return row;
    }),
  );
  // After the audit rows land, so the summary line counts them correctly.
  renderMcpConfirmations(section, pendingConfirmations);

  // The OPDS catalog gate mirrors the MCP endpoint toggle: the checkbox is
  // the live switch, and a rejected change snaps it back.
  const opdsEnabled = section.querySelector("#opds-enabled");
  const syncOpdsBadge = () => {
    const badge = section.querySelector("#opds-enabled-badge");
    badge?.classList.toggle("is-connected", opdsEnabled.checked);
    const text = section.querySelector("#opds-enabled-badge-text");
    if (text) text.textContent = opdsEnabled.checked ? "Enabled" : "Disabled";
  };
  if (opdsStatus) {
    opdsEnabled.checked = Boolean(opdsStatus.enabled);
    syncOpdsBadge();
    opdsEnabled.addEventListener("change", async () => {
      const result = await postJson("/api/web/opds/enabled", { enabled: opdsEnabled.checked });
      actionStatus(result.ok ? "OPDS catalog updated." : result.message, !result.ok);
      if (!result.ok) opdsEnabled.checked = !opdsEnabled.checked;
      syncOpdsBadge();
    });
  }
}

/** Refresh just the token table, leaving a freshly revealed token alone. */
async function refreshMcpTokenRows(section) {
  const body = section.querySelector("#mcp-tokens-body");
  if (!body) return;
  const response = await fetch(MCP_STATUS_URL, {
    cache: "no-store",
    credentials: "same-origin",
  });
  if (!response.ok) {
    actionStatus("Could not refresh the token list.", true);
    return;
  }
  const json = await response.json();
  const tokens = json.tokens || [];
  body.innerHTML = mcpTokenRows(tokens);
  const activeTokens = tokens.filter((t) => !t.revoked).length;
  const countBadge = section.querySelector("#mcp-tokens-count-badge");
  if (countBadge) countBadge.textContent = `${activeTokens} active · ${tokens.length} total`;
  const jumpCount = section.querySelector("#integrations-tab-token-count");
  if (jumpCount) jumpCount.textContent = String(tokens.length);
}

function mcpTokenRows(tokens) {
  if (!tokens.length) {
    return `<tr id="mcp-tokens-empty"><td colspan="5">No tokens yet. Create one for the client that needs access.</td></tr>`;
  }
  return tokens
    .map((token) => {
      const state = token.revoked ? "Revoked" : "Active";
      const actions = token.revoked
        ? `<button type="button" class="button-quiet" data-token-action="reinstate" data-token-id="${esc(token.id)}" id="mcp-token-reinstate-${esc(token.id)}" aria-label="Reinstate ${esc(token.name)}" title="Reinstate">Reinstate</button>
           <button type="button" class="button-danger-quiet" data-token-action="delete" data-token-id="${esc(token.id)}" id="mcp-token-delete-${esc(token.id)}" aria-label="Delete ${esc(token.name)}" title="Delete">Delete</button>`
        : `<button type="button" class="button-quiet" data-token-action="revoke" data-token-id="${esc(token.id)}" id="mcp-token-revoke-${esc(token.id)}" aria-label="Revoke ${esc(token.name)}" title="Revoke">Revoke</button>`;
      // An active token's scope is editable in place: the same token keeps
      // working and the new privilege applies from its next call. A revoked
      // token keeps a static pill — revocation is final.
      const scope = token.revoked
        ? `<span class="type-pill">${esc(token.scope)}</span>`
        : `<select data-token-scope="${esc(token.id)}" id="mcp-token-scope-${esc(token.id)}" aria-label="Scope for ${esc(token.name)}" title="Change scope">
             <option value="read"${token.scope === "read" ? " selected" : ""}>read</option>
             <option value="manage"${token.scope === "manage" ? " selected" : ""}>manage</option>
             <option value="admin"${token.scope === "admin" ? " selected" : ""}>admin</option>
           </select>`;
      return `<tr id="mcp-token-row-${esc(token.id)}">
        <td>${esc(token.name)}</td>
        <td>${scope}</td>
        <td>${state}</td>
        <td>${token.last_used_at ? esc(new Date(token.last_used_at * 1000).toLocaleString()) : "never"}</td>
        <td class="mcp-token-actions">${actions}</td>
      </tr>`;
    })
    .join("");
}

/** Show a freshly created token in the reveal block of the current panel. */
function revealMcpToken(token) {
  const reveal = document.getElementById("mcp-token-reveal");
  const value = document.getElementById("mcp-token-value");
  if (!reveal || !value) return;
  value.value = token;
  reveal.hidden = false;
  reveal.scrollIntoView({ block: "nearest" });
  value.focus();
  value.select();
  document.getElementById("mcp-token-copy")?.addEventListener("click", async () => {
    // navigator.clipboard needs a secure context; a LAN address over plain
    // HTTP is not one, so fall back to selecting the value for a manual copy.
    try {
      if (navigator.clipboard?.writeText) {
        await navigator.clipboard.writeText(token);
        actionStatus("Token copied to the clipboard.", false);
        return;
      }
    } catch (_) {}
    value.focus();
    value.select();
    let copied = false;
    try {
      copied = document.execCommand("copy");
    } catch (_) {
      copied = false;
    }
    actionStatus(
      copied ? "Token copied to the clipboard." : "Token selected — press ⌘C / Ctrl+C to copy.",
      false,
    );
  });
  document.getElementById("mcp-token-done")?.addEventListener("click", () => {
    reveal.hidden = true;
    value.value = "";
  });
}

/** Operator approvals for destructive MCP tool calls. */
async function renderMcpConfirmations(section, initialPending) {
  const list = section.querySelector("#mcp-confirmations-list");
  if (!list) return;
  let pending = initialPending;
  if (!Array.isArray(pending)) {
    pending = [];
    try {
      const response = await fetch("/api/web/mcp/confirmations", {
        cache: "no-store",
        credentials: "same-origin",
      });
      if (response.ok) pending = (await response.json()).confirmations || [];
    } catch (_) {
      pending = [];
    }
  }
  const summaryValue = section.querySelector("#mcp-activity-summary-value");
  if (summaryValue) {
    const auditCount = section.querySelectorAll("#mcp-audit-body tr").length;
    summaryValue.textContent = `${pending.length} pending · ${auditCount} recent ${auditCount === 1 ? "call" : "calls"}`;
  }
  const badge = section.querySelector("#mcp-confirmations-badge");
  if (badge) {
    badge.hidden = pending.length === 0;
    const badgeText = section.querySelector("#mcp-confirmations-badge-text");
    if (badgeText) badgeText.textContent = `${pending.length} waiting`;
  }
  if (!pending.length) {
    list.replaceChildren(
      Object.assign(document.createElement("li"), {
        className: "mcp-list-empty",
        id: "mcp-confirmations-empty",
        textContent: "No MCP tool is waiting for approval.",
      }),
    );
    return;
  }
  list.replaceChildren(
    ...pending.map((confirmation) => {
      const item = document.createElement("li");
      item.id = `mcp-confirmation-${esc(confirmation.id)}`;
      item.className = "mcp-confirmation";
      const summary = document.createElement("span");
      summary.textContent = `${confirmation.tool}: ${confirmation.summary} (expires ${new Date(confirmation.expires_at * 1000).toLocaleTimeString()})`;
      const approve = document.createElement("button");
      approve.type = "button";
      approve.className = "settings-primary-button";
      approve.id = `mcp-confirmation-approve-${esc(confirmation.id)}`;
      approve.textContent = "Approve";
      approve.setAttribute("aria-label", `Approve ${confirmation.tool}`);
      approve.addEventListener("click", () => decideConfirmation(section, confirmation.id, true));
      const deny = document.createElement("button");
      deny.type = "button";
      deny.className = "button-quiet";
      deny.id = `mcp-confirmation-deny-${esc(confirmation.id)}`;
      deny.textContent = "Deny";
      deny.setAttribute("aria-label", `Deny ${confirmation.tool}`);
      deny.addEventListener("click", () => decideConfirmation(section, confirmation.id, false));
      item.append(summary, approve, deny);
      return item;
    }),
  );
}

async function decideConfirmation(section, id, approve) {
  const result = await postJson(`/api/web/mcp/confirmations/${encodeURIComponent(id)}/${approve ? "approve" : "deny"}`, {});
  actionStatus(result.ok ? (approve ? "Action approved." : "Action denied.") : result.message, !result.ok);
  if (result.ok) renderMcpConfirmations(section);
}

/** POST a JSON body; the MCP management routes answer with JSON, not forms. */
async function postJson(url, body) {
  const response = await fetch(url, {
    method: "POST",
    headers: { "content-type": "application/json", "X-Mplex-Async": "1" },
    body: JSON.stringify(body),
    cache: "no-store",
    credentials: "same-origin",
  });
  if (response.status === 401) {
    window.location.assign("/auth");
    return { ok: false, message: "Sign in again to manage MCP tokens." };
  }
  if (!response.ok) {
    let message = `Request failed (${response.status}).`;
    try {
      const json = await response.json();
      if (json.error) message = json.error;
    } catch (_) {}
    return { ok: false, message };
  }
  return { ok: true, ...(await response.json()) };
}
