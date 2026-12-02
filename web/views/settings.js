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

// The folder picker dialog is recreated on every re-render; the postMessage
// listener is registered once and always targets the current picker.
let currentFolderPicker = null;

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

/** POST form data with X-Mplex-Async; resolves { ok, message }. */
async function postAsync(url, params) {
  const response = await fetch(url, {
    method: "POST",
    headers: {
      "content-type": "application/x-www-form-urlencoded;charset=UTF-8",
      "X-Mplex-Async": "1",
    },
    body: new URLSearchParams(params),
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
  return { ok: true, message: "" };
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
async function refreshTab() {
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
        actionStatus(null);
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

function sectionFilter(stack) {
  const tabs = stack.querySelector("#settings-section-tabs");
  tabs?.addEventListener("click", (event) => {
    const tab = event.target.closest("[data-settings-tab]");
    if (!tab) return;
    const section = tab.dataset.settingsTab;
    tabs.querySelectorAll("[data-settings-tab]").forEach((button) => {
      const active = button === tab;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-selected", active ? "true" : "false");
    });
    stack.querySelectorAll("[data-section]").forEach((element) => {
      element.hidden = section !== "all" && element.dataset.section !== section;
    });
  });
}

function plexSection(json) {
  const { plex, server } = json;
  let status;
  if (plex.claimed) {
    status = plex.lastError
      ? `<p class="flash-error" role="status" id="plex-status-error">Signed in, but secure Plex client publication failed: ${esc(plex.lastError)}. HTTP access remains published.</p>`
      : `<p class="status-line" id="plex-status-line"><span class="status-dot" id="plex-status-dot"></span>Connected to Plex.tv and published for Plex clients.</p>`;
  } else if (plex.signedIn) {
    status = `<p class="flash-error" role="status" id="plex-status-error">${plex.lastError ? "harbinger is signed in to Plex.tv, but server claiming or resource publication failed: " + esc(plex.lastError) + "." : "harbinger has an older Plex.tv account token but has not completed server claiming or resource publication."}</p>`;
  } else {
    status = `<p class="note" id="plex-status-note">Connect harbinger to your Plex account so Plex clients can discover and authenticate with this server.</p>`;
  }
  const badgeClass = plex.claimed ? "is-connected" : plex.signedIn ? "is-pending" : "is-offline";
  const badgeText = plex.claimed ? "Connected" : plex.signedIn ? "Needs attention" : "Not connected";
  const actions = [
    `<form method="get" action="/settings/plex/start" id="plex-start-form"><button type="submit" id="plex-start-button">${plex.signedIn ? "Reconnect to Plex.tv" : "Connect to Plex.tv"}</button></form>`,
  ];
  if (plex.signedIn) {
    actions.push(`<button type="button" class="button-secondary" id="plex-disconnect-button">Disconnect and revoke</button>`);
  }
  return `
    <details id="sec-server" data-section="server" class="settings-accordion">
      <summary class="settings-accordion-summary" id="server-summary">
        <span class="settings-accordion-icon settings-accordion-icon-blue" id="server-summary-icon" aria-hidden="true">⚙</span>
        <span class="settings-accordion-copy" id="server-summary-copy"><span class="settings-accordion-title-row" id="server-summary-title-row"><strong id="plex-heading">Plex Account &amp; Server</strong><span class="settings-status-badge ${badgeClass}" id="plex-status-badge"><span class="settings-status-dot" id="plex-badge-dot"></span>${badgeText}</span></span><small id="server-summary-subtitle"></small></span>
        <span class="settings-accordion-chevron" id="server-summary-chevron" aria-hidden="true">⌄</span>
      </summary>
      <div class="settings-accordion-body" id="server-body">
        <p class="settings-note" id="server-description">Connect harbinger to Plex so compatible clients can discover and authenticate with this server.</p>
        <div class="section-content" id="plex-section-content">${status}
          <div class="action-row" id="plex-actions">${actions.join("")}</div>
        </div>
        <form method="post" action="/settings/server-name" class="settings-form server-name-form" id="server-name-form" data-spa-native>
          <label class="field" id="server-name-field"><span id="server-name-label">Server name</span><input id="server-name-input" name="server_name" type="text" value="${esc(server.name)}" maxlength="64" required><small class="note" id="server-name-note">This is the name Plex clients see. It defaults to harbinger.</small></label>
          <div><button class="button-secondary" id="server-name-save" type="submit">Save server name</button></div>
        </form>
      </div>
    </details>`;
}

function metadataSection(json) {
  const current = json.server.metadataStorage;
  const option = (value, title, note) => `
    <label class="metadata-option" id="metadata-option-${value}">
      <input id="metadata-storage-${value}" type="radio" name="metadata_storage" value="${value}" ${current === value ? "checked" : ""}>
      <span class="option-copy" id="metadata-${value}-copy"><strong id="metadata-${value}-title">${title} ${current === value ? "(current)" : ""}</strong><span class="note" id="metadata-${value}-note">${note}</span></span>
    </label>`;
  const tokenStatus = json.tmdbTokenSaved
    ? `<p class="credential-status is-saved" id="tmdb-token-status"><span class="status-dot" id="tmdb-token-dot"></span>TMDB token is saved. Leave the field blank to keep it, or enter a new token to replace it.</p>`
    : `<p class="credential-status" id="tmdb-token-status">No TMDB token is saved. Add one to scan libraries for metadata.</p>`;
  return `
    <details id="sec-metadata" data-section="metadata" class="settings-accordion">
      <summary class="settings-accordion-summary" id="metadata-summary">
        <span class="settings-accordion-icon settings-accordion-icon-sky" id="metadata-summary-icon" aria-hidden="true">▤</span>
        <span class="settings-accordion-copy" id="metadata-summary-copy"><span class="settings-accordion-title-row" id="metadata-summary-title-row"><strong id="metadata-heading">Metadata Storage</strong></span><small id="metadata-summary-subtitle">Choose where .hbgr metadata, artwork, and skip markers are stored.</small></span>
        <span class="settings-accordion-chevron" id="metadata-summary-chevron" aria-hidden="true">⌄</span>
      </summary>
      <div class="settings-accordion-body" id="metadata-body">
        <p class="settings-note" id="metadata-description">Both options use the same .hbgr sidecar format. Reads prefer the selected location and fall back to the other. New metadata, artwork, and skip markers are written only to the selected location. Config mode never writes to media folders.</p>
        <form method="post" action="/settings/preferences" class="settings-form" id="metadata-storage-form" data-spa-native>
          <div class="metadata-options" id="metadata-storage-options">
            ${option("config", "Store metadata in config folder", "Files are stored under the server config folder.")}
            ${option("media", "Store metadata with media", "Files are stored in each media folder’s <code id=\"metadata-media-code\">.hbgr</code> directory.")}
          </div>
          <div class="settings-form-row" id="metadata-token-row"><label class="field" id="metadata-token-field"><span id="metadata-token-label">TMDB bearer token</span><input id="tmdb-token-input" name="tmdb_bearer_token" type="password" autocomplete="new-password" placeholder="Enter a token to save or replace it"></label><button type="submit" class="settings-primary-button" id="metadata-save"><span id="metadata-save-icon" aria-hidden="true">✓</span>Save metadata settings</button></div>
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

function languageSection(json) {
  const options = (base, withOff, selected) =>
    base
      .map((language) => `<option value="${language.value}" ${selected === language.value ? "selected" : ""}>${esc(language.label)}</option>`)
      .join("");
  const voice = (id, name, selected) => `
    <label class="field" id="${id}-field"><span id="${id}-label">${name}</span><select id="${id}" name="${name === "Secondary voice" ? "audio_language_secondary" : "audio_language_primary"}">${options(json.options.languages, true, selected)}</select></label>`;
  return `
    <details class="settings-accordion settings-section" id="language-settings" data-section="playback">
      <summary class="settings-accordion-summary" id="language-settings-summary">
        <span class="settings-accordion-icon settings-accordion-icon-indigo" id="language-settings-summary-icon" aria-hidden="true">文</span>
        <span class="settings-accordion-copy" id="language-settings-summary-copy"><span class="settings-accordion-title-row" id="language-settings-title-row"><strong id="language-settings-title">Playback Languages</strong></span><small id="language-settings-subtitle">Preferred voice and subtitle tracks, including bilingual subtitles.</small></span>
        <span class="settings-accordion-chevron" id="language-settings-chevron" aria-hidden="true">⌄</span>
      </summary>
      <div class="settings-accordion-body" id="language-settings-body">
        <p class="settings-note" id="language-settings-description">Primary and secondary voice languages set the preferred audio tracks shown to Plex clients and the built-in player. Bilingual subtitles combine the selected subtitle languages. No API key is required. Subtitle text is sent to Google for translation. Generated subtitle files use the selected metadata location.</p>
        <form method="post" action="/settings" class="settings-form settings-section-content" id="language-settings-form" data-spa-native>
          <div class="form-grid" id="language-settings-grid">
            <label class="field" id="audio-language-primary-field"><span id="audio-language-primary-label">Primary voice</span><select id="audio-language-primary-select" name="audio_language_primary">${options(json.options.languages, false, json.languages.audioPrimary)}</select></label>
            <label class="field" id="audio-language-secondary-field"><span id="audio-language-secondary-label">Secondary voice</span><select id="audio-language-secondary-select" name="audio_language_secondary"><option value="none" ${json.languages.audioSecondary == null ? "selected" : ""}>None</option>${options(json.options.languages, false, json.languages.audioSecondary || "")}</select></label>
            <label class="field" id="language-primary-field"><span id="language-primary-label">Primary subtitles</span><select id="language-primary-select" name="language_primary"><option value="off" ${json.languages.subtitlePrimary === "off" ? "selected" : ""}>Off</option>${options(json.options.languages, false, json.languages.subtitlePrimary)}</select></label>
            <label class="field" id="language-secondary-field"><span id="language-secondary-label">Secondary subtitles</span><select id="language-secondary-select" name="language_secondary"><option value="off" ${json.languages.subtitleSecondary === "off" ? "selected" : ""}>Off</option>${options(json.options.languages, false, json.languages.subtitleSecondary)}</select></label>
          </div>
          <div class="settings-form-footer" id="language-settings-footer"><label class="settings-switch" id="bilingual-enabled-field"><input class="switch-input" id="bilingual-enabled-input" type="checkbox" name="bilingual_enabled" value="true" ${json.languages.bilingualSubtitles ? "checked" : ""}><span class="switch-track" id="bilingual-enabled-track" aria-hidden="true"></span><span class="switch-label" id="bilingual-enabled-label">Enable bilingual subtitles</span></label><button class="settings-primary-button" id="language-settings-save" type="submit">Save languages</button></div>
        </form>
      </div>
    </details>`;
}

function skipSection(json) {
  const modeOptions = (selected) =>
    json.options.skipModes
      .map((mode) => `<option value="${mode.value}" ${selected === mode.value ? "selected" : ""}>${esc(mode.label)}</option>`)
      .join("");
  return `
    <details class="settings-accordion settings-section" id="skip-settings" data-section="playback">
      <summary class="settings-accordion-summary" id="skip-settings-summary">
        <span class="settings-accordion-icon settings-accordion-icon-amber" id="skip-settings-summary-icon" aria-hidden="true">⏭</span>
        <span class="settings-accordion-copy" id="skip-settings-summary-copy"><span class="settings-accordion-title-row" id="skip-settings-title-row"><strong id="skip-settings-title">Intro &amp; Credits Skipping</strong></span><small id="skip-settings-subtitle">Choose how Harbinger's player reacts to detected markers.</small></span>
        <span class="settings-accordion-chevron" id="skip-settings-chevron" aria-hidden="true">⌄</span>
      </summary>
      <div class="settings-accordion-body" id="skip-settings-body">
        <p class="settings-note" id="skip-settings-description">Automatic seeks to two seconds before a marker ends. Manual shows a Skip Intro or Skip Credits button while playback is inside the marker. Off hides skip controls and disables automatic skipping.</p>
        <form method="post" action="/settings/skipping" class="settings-form settings-section-content" id="skip-settings-form" data-spa-native>
          <div class="form-grid" id="skip-settings-grid"><label class="field" id="skip-intro-mode-field"><span id="skip-intro-mode-label">Intro skipping</span><select id="skip-intro-mode-select" name="skip_intro_mode">${modeOptions(json.skipping.intro)}</select></label><label class="field" id="skip-credits-mode-field"><span id="skip-credits-mode-label">Credits skipping</span><select id="skip-credits-mode-select" name="skip_credits_mode">${modeOptions(json.skipping.credits)}</select></label></div>
          <div class="settings-form-footer" id="skip-settings-footer"><label class="settings-switch" id="marker-detection-disabled-field"><input class="switch-input" id="marker-detection-disabled-input" type="checkbox" name="marker_detection_disabled" value="true" ${json.skipping.markerDetection ? "" : "checked"}><span class="switch-track" id="marker-detection-disabled-track" aria-hidden="true"></span><span class="switch-label" id="marker-detection-disabled-label">Disable automatic intro/credit detection</span></label><button class="settings-primary-button" id="skip-settings-save" type="submit">Save skipping</button></div>
        </form>
        <p class="settings-note" id="skip-settings-note">Automatic detection matches shared episode audio after library scans and uses TheIntroDB for single episodes and movies. Turning it off keeps existing markers and manual detection available.</p>
      </div>
    </details>`;
}

function libraryCard(json, library) {
  const i = library.id;
  const unitOptions = json.options.scanUnits
    .map((unit) => `<option value="${unit.value}" ${unit.value === library.scanIntervalUnit ? "selected" : ""}>${unit.label}</option>`)
    .join("");
  const folderRows = library.folders
    .map((path, index) => `
      <li class="library-folder-row" id="library-folder-row-${i}-${index}">
        <form method="post" action="/settings/folders/edit" class="inline-form library-folder-edit" id="library-folder-edit-form-${i}-${index}" data-spa-native>
          <input type="hidden" name="library_id" value="${i}"><input type="hidden" name="folder_index" value="${index}"><input type="hidden" name="old_path" value="${esc(path)}">
          <label class="sr-only" id="library-folder-path-label-${i}-${index}" for="folder-path-${i}-${index}">Folder path</label>
          <input id="folder-path-${i}-${index}" name="new_path" type="text" value="${esc(path)}" required>
          <button class="button-secondary" id="library-folder-save-${i}-${index}" type="submit">Save path</button>
        </form>
        <form method="post" action="/settings/folders/remove" class="inline-form library-folder-remove" id="library-folder-remove-form-${i}-${index}">
          <input type="hidden" name="library_id" value="${i}"><input type="hidden" name="folder_index" value="${index}"><input type="hidden" name="path" value="${esc(path)}">
          <button class="button-danger-quiet" id="library-folder-remove-${i}-${index}" type="button">Remove folder</button>
        </form>
      </li>`)
    .join("");
  const folderCountLabel = `${library.folders.length} folder${library.folders.length === 1 ? "" : "s"}`;
  return `
    <details class="library-card" id="library-card-${i}" data-library-id="${i}">
      <summary class="library-summary" id="library-summary-${i}">
        <span class="library-summary-main" id="library-summary-main-${i}">
          <span class="library-chevron" id="library-chevron-${i}" aria-hidden="true">›</span>
          <span class="library-status-dot ${library.enabled ? "is-enabled" : "is-disabled"}" id="library-status-${i}" title="${library.enabled ? "Enabled" : "Disabled"}"></span>
          <strong class="library-summary-name" id="library-title-${i}">${esc(library.name)}</strong>
          <span class="type-pill" id="library-kind-${i}">${esc(json.options.libraryKinds.find((k) => k.value === library.kind)?.label || library.kind)}</span>
          <span class="folder-count" id="library-folder-count-${i}">${folderCountLabel}</span>
        </span>
        <span class="library-summary-state" id="library-summary-state-${i}">Automatic scan ${library.scanEnabled ? "on" : "off"}</span>
      </summary>
      <div class="library-content" id="library-content-${i}">
        <form id="library-settings-${i}" class="library-settings-form" data-spa-native aria-label="Library settings"></form>
        <div class="library-settings-grid" id="library-settings-grid-${i}">
          <div class="library-panel" id="library-general-panel-${i}"><span class="library-panel-label" id="library-general-label-${i}">General</span><div class="library-general-row" id="library-general-row-${i}"><label class="field library-name-field" id="library-name-field-${i}"><span id="library-name-label-${i}">Library name</span><input id="library-name-${i}" name="name" type="text" form="library-settings-${i}" value="${esc(library.name)}" maxlength="64" required></label><label class="settings-switch library-enabled" id="library-enabled-${i}" title="Enable or disable this library"><input class="switch-input" id="library-enabled-input-${i}" type="checkbox" name="enabled" value="true" form="library-settings-${i}" ${library.enabled ? "checked" : ""}><span class="switch-track" id="library-enabled-track-${i}" aria-hidden="true"></span><span class="switch-label" id="library-enabled-label-${i}">${library.enabled ? "Enabled" : "Disabled"}</span></label></div></div>
          <div class="library-panel library-scan-settings" id="library-scan-settings-${i}"><div class="library-panel-heading" id="library-scan-heading-row-${i}"><span class="library-panel-label" id="library-scan-label-${i}">Automatic scan</span><label class="settings-switch" id="library-scan-enabled-label-${i}"><input class="switch-input" id="library-scan-enabled-${i}" type="checkbox" name="scan_enabled" value="true" form="library-settings-${i}" ${library.scanEnabled ? "checked" : ""}><span class="switch-track" id="library-scan-track-${i}" aria-hidden="true"></span><span class="switch-label" id="library-scan-enabled-text-${i}">Enabled</span></label></div><div class="library-scan-interval" id="library-scan-interval-${i}"><span id="library-scan-interval-label-${i}">Scan folders every</span><input id="library-scan-interval-input-${i}" type="number" name="scan_interval_value" min="1" value="${library.scanIntervalValue}" required form="library-settings-${i}"><select id="library-scan-unit-${i}" name="scan_interval_unit" form="library-settings-${i}">${unitOptions}</select></div></div>
          <fieldset class="library-panel library-display" id="library-display-${i}"><legend class="library-panel-label" id="library-display-legend-${i}">Home screen visibility</legend><div class="library-display-options" id="library-display-options-${i}"><label class="settings-switch" id="library-recently-added-label-${i}"><input class="switch-input" id="library-recently-added-${i}" type="checkbox" name="show_recently_added" value="true" form="library-settings-${i}" ${library.showRecentlyAdded ? "checked" : ""}><span class="switch-track" id="library-recently-added-track-${i}" aria-hidden="true"></span><span class="switch-label" id="library-recently-added-text-${i}">Show Recently Added</span></label><label class="settings-switch" id="library-continue-watching-label-${i}"><input class="switch-input" id="library-continue-watching-${i}" type="checkbox" name="show_continue_watching" value="true" form="library-settings-${i}" ${library.showContinueWatching ? "checked" : ""}><span class="switch-track" id="library-continue-watching-track-${i}" aria-hidden="true"></span><span class="switch-label" id="library-continue-watching-text-${i}">Show Continue Watching</span></label></div></fieldset>
          <div class="library-panel library-scan-actions" id="library-scan-actions-${i}"><span class="library-panel-label" id="library-scan-actions-label-${i}">Manual scan actions</span><div class="library-scan-action-buttons" id="library-scan-action-buttons-${i}"><button id="library-scan-metadata-${i}" type="button">Scan metadata</button><button id="library-scan-files-${i}" type="button">Scan files</button><button class="button-secondary" id="library-scan-files-force-${i}" type="button">Force scan &amp; detect</button><button class="button-secondary" id="library-scan-metadata-force-${i}" type="button">Force metadata</button></div></div>
        </div>
        <section class="library-folders" id="library-folders-${i}" aria-label="Folders">
          <div class="library-folders-header" id="library-folders-header-${i}"><span class="library-panel-label" id="library-folders-label-${i}">Monitored folders (${folderCountLabel})</span><details class="library-add-folder" id="library-add-folder-${i}"><summary id="library-add-folder-summary-${i}">Add folder</summary><form method="post" action="/settings/folders" class="inline-form" id="library-add-folder-form-${i}" data-spa-native><input type="hidden" name="library_id" value="${i}"><label class="sr-only" id="library-add-folder-label-${i}" for="folder-${i}">Folder path</label><input id="folder-${i}" name="path" type="text" placeholder="/another/folder" required><a id="folder-${i}-browse" class="button-link button-secondary" href="/settings/browse">Browse</a><button type="submit" id="library-add-folder-submit-${i}">Add folder</button><button class="button-secondary" id="library-add-folder-cancel-${i}" type="button">Cancel</button></form></details></div>
          <ul class="library-folder-list" id="library-folder-list-${i}">${folderRows || `<li class="empty-state" id="library-folder-empty-${i}">No folders yet.</li>`}</ul>
        </section>
        <div class="library-footer" id="library-footer-${i}"><form method="post" action="/settings/libraries/${i}/delete" class="library-delete" id="library-delete-form-${i}"><button class="button-danger" id="library-delete-${i}" type="button">Delete library</button></form><button class="settings-primary-button" id="library-save-${i}" type="button">Save changes</button></div>
      </div>
    </details>`;
}

function addLibraryDialog(json, initialFolder) {
  const kindCards = json.options.libraryKinds
    .map((kind, index) => `
      <label class="library-type-card" id="new-library-kind-${kind.value}-card"><input class="library-type-input" id="new-library-kind-${kind.value}" type="radio" name="kind" value="${kind.value}" ${index === 0 ? "checked" : ""}><span class="library-type-copy" id="new-library-kind-${kind.value}-copy"><span class="library-type-emoji" id="new-library-kind-${kind.value}-emoji" aria-hidden="true">${kind.emoji}</span><span id="new-library-kind-${kind.value}-label">${esc(kind.label)}</span></span></label>`)
    .join("");
  return `
    <dialog class="settings-modal" id="add-library-dialog" aria-labelledby="add-library-title" aria-describedby="add-library-subtitle">
      <div class="settings-modal-card" id="add-library-card">
        <header class="settings-modal-header" id="add-library-header">
          <div class="settings-modal-heading" id="add-library-heading"><h3 id="add-library-title">Create New Library</h3><p id="add-library-subtitle">Choose a media type, name your library, and attach one or more folders.</p></div>
          <button type="button" class="settings-modal-close" id="add-library-close" data-close-add-library aria-label="Close Add Library" title="Close Add Library">×</button>
        </header>
        <form method="post" action="/settings/libraries" class="settings-modal-form" id="add-library-form" data-spa-native>
          <fieldset class="library-create-step" id="add-library-type-step"><legend class="library-step-label" id="add-library-type-legend">1. Content type</legend><div class="library-type-cards" id="add-library-type-cards">${kindCards}</div></fieldset>
          <label class="field" id="new-library-name-field"><span id="new-library-name-label">2. Library name</span><input id="new-library-name" name="name" type="text" placeholder="e.g. documentaries" maxlength="64" required></label>
          <div class="library-create-step" id="add-library-folders-step">
            <div class="library-step-heading" id="add-library-folders-heading"><span class="library-step-label" id="add-library-folders-legend">3. Media folders</span><button type="button" class="settings-link-button" id="add-path" aria-label="Add another folder path" title="Add another folder path">+ Add another folder</button></div>
            <p class="settings-field-help" id="add-library-folders-help">Add every folder that holds this library's media. Browse opens a folder picker.</p>
            <div class="path-list" id="new-library-paths"><div class="path-row" id="new-path-row-0"><label class="sr-only" id="new-path-label-0" for="new-path-0">Folder path</label><input id="new-path-0" name="path[]" type="text" placeholder="/path/to/folder" value="${esc(initialFolder || "")}" required><a class="button-link button-secondary" id="new-path-0-browse" href="/settings/browse">Browse</a><button type="button" class="button-quiet remove-path" id="new-path-0-remove" aria-label="Remove folder path 1" title="Remove folder path 1" disabled>−</button></div></div>
          </div>
        </form>
        <div class="settings-modal-footer" id="add-library-footer">
          <button type="button" class="settings-action-button" id="add-library-cancel" data-close-add-library>Cancel</button>
          <button type="submit" form="add-library-form" class="settings-primary-button" id="create-library">Create Library</button>
        </div>
      </div>
    </dialog>`;
}

function folderPickerDialog() {
  return `
    <dialog id="folder-picker" aria-labelledby="folder-picker-title" style="position:relative;width:min(48rem,calc(100vw - 2rem));height:min(38rem,calc(100vh - 2rem));padding:3.5rem 0 0;border:1px solid #394a63;border-radius:1rem;color:#e5eaf4;background:#101a2b">
      <header style="position:absolute;top:.65rem;left:1rem;right:1rem;display:flex;align-items:center;justify-content:space-between"><h2 id="folder-picker-title">Choose a media folder</h2><button id="folder-picker-close" type="button" aria-label="Close folder picker" title="Close folder picker">×</button></header>
      <iframe id="folder-picker-frame" title="Media folder browser" style="width:100%;height:calc(100% - 1rem);border:0;border-radius:0 0 1rem 1rem"></iframe>
    </dialog>`;
}

function generalTab(json, { url }) {
  const count = json.libraries.length;
  const head = `
    <header class="settings-page-header" id="settings-page-header">
      <div class="settings-page-heading" id="settings-page-heading">
        <p class="settings-eyebrow" id="settings-eyebrow">Administration</p>
        <h1 class="settings-page-title" id="settings-page-title">Server Settings</h1>
        <p class="settings-page-subtitle" id="settings-page-subtitle">Manage your media libraries, monitored folders, Plex integration, and playback defaults.</p>
      </div>
      <div class="settings-section-tabs" id="settings-section-tabs" role="tablist" aria-label="Settings sections">
        <button type="button" class="settings-tab is-active" id="settings-tab-all" data-settings-tab="all" role="tab" aria-selected="true">All</button>
        <button type="button" class="settings-tab" id="settings-tab-libraries" data-settings-tab="libraries" role="tab" aria-selected="false">Libraries <span class="settings-tab-count" id="settings-tab-library-count">${count}</span></button>
        <button type="button" class="settings-tab" id="settings-tab-server" data-settings-tab="server" role="tab" aria-selected="false">Server &amp; Plex</button>
        <button type="button" class="settings-tab" id="settings-tab-metadata" data-settings-tab="metadata" role="tab" aria-selected="false">Metadata</button>
        <button type="button" class="settings-tab" id="settings-tab-playback" data-settings-tab="playback" role="tab" aria-selected="false">Playback</button>
      </div>
    </header>
    <section class="settings-libraries-section" id="sec-libraries" data-section="libraries" aria-labelledby="libraries-heading">
      <div class="settings-section-header" id="libraries-section-header">
        <div class="settings-section-heading" id="libraries-section-heading">
          <h2 id="libraries-heading">Libraries &amp; Folders</h2>
          <p class="settings-section-description" id="libraries-section-description">A library groups media of one type from one or more monitored folders. Add a folder to an existing library when the same collection spans multiple locations.</p>
        </div>
        <div class="settings-library-actions" id="settings-library-actions">
          <button type="button" class="settings-action-button" id="toggle-expand-all" aria-pressed="false"><span class="settings-action-icon" id="toggle-expand-all-icon" aria-hidden="true">⌄</span><span class="settings-action-label" id="toggle-expand-all-label">Expand all</span></button>
          <form method="post" action="/settings/scan" class="settings-scan-all-form" id="settings-scan-all-form" data-spa-native>
            <button type="submit" class="settings-action-button" id="scan-all-libraries"><span class="settings-action-icon" id="scan-all-libraries-icon" aria-hidden="true">↻</span>Scan All</button>
            <button type="submit" class="settings-action-button settings-action-subtle" id="force-scan-all-libraries" formaction="/settings/scan?force=true"><span class="settings-action-icon" id="force-scan-all-libraries-icon" aria-hidden="true">⚡</span>Force scan &amp; detect</button>
          </form>
          <button type="button" class="settings-primary-button" id="open-add-library"><span class="settings-action-icon" id="open-add-library-icon" aria-hidden="true">+</span>Add Library</button>
        </div>
      </div>
      <div class="library-list" id="settings-library-list">${
        count
          ? json.libraries.map((library) => libraryCard(json, library)).join("")
          : `<div class="library-empty-state" id="settings-library-empty"><p id="settings-library-empty-title">No libraries yet.</p><p id="settings-library-empty-copy">Add a library to start organizing your media.</p></div>`
      }</div>
    </section>`;
  const stack = document.createElement("div");
  stack.className = "settings-stack";
  stack.id = "settings-stack";
  stack.innerHTML = `${head}${plexSection(json)}${metadataSection(json)}${languageSection(json)}${skipSection(json)}${addLibraryDialog(json, url.searchParams.get("folder"))}${folderPickerDialog()}`;
  wireGeneral(stack, json);
  sectionFilter(stack);
  return stack;
}

function libraryFormFields(stack, i) {
  const value = (name) => stack.querySelector(`[form="library-settings-${i}"][name="${name}"]`)?.value;
  const checked = (name) => stack.querySelector(`[form="library-settings-${i}"][name="${name}"]`)?.checked;
  const fields = {
    name: value("name") || "",
    scan_interval_value: String(value("scan_interval_value") || "0"),
    scan_interval_unit: value("scan_interval_unit") || "minutes",
  };
  if (checked("enabled")) fields.enabled = "true";
  if (checked("scan_enabled")) fields.scan_enabled = "true";
  if (checked("show_recently_added")) fields.show_recently_added = "true";
  if (checked("show_continue_watching")) fields.show_continue_watching = "true";
  return fields;
}

function wireGeneral(stack, json) {
  const refresh = () => run(refreshTab().then(() => ({ ok: true })));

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

  // Metadata storage + TMDB token
  let storageConfirmed = false;
  const storageForm = stack.querySelector("#metadata-storage-form");
  const storageDialog = stack.querySelector("#metadata-storage-dialog");
  storageDialog.style.cssText = "position:fixed;inset:0;width:min(34rem,calc(100vw - 2rem));max-height:calc(100vh - 2rem);margin:auto;padding:1.5rem;color:#f1f5fb;border:1px solid #394a63;border-radius:.85rem;background:#101a2b";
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

  // Libraries
  const cards = () => [...stack.querySelectorAll(".library-list details.library-card")];
  const updateExpandButton = () => {
    const all = cards();
    const expanded = all.length > 0 && all.every((card) => card.open);
    const button = stack.querySelector("#toggle-expand-all");
    button?.classList.toggle("is-expanded", expanded);
    button?.setAttribute("aria-pressed", expanded ? "true" : "false");
    const label = button?.querySelector(".settings-action-label");
    if (label) label.textContent = expanded ? "Collapse all" : "Expand all";
  };
  stack.querySelector("#toggle-expand-all")?.addEventListener("click", () => {
    const all = cards();
    const open = !(all.length > 0 && all.every((card) => card.open));
    all.forEach((card) => (card.open = open));
    updateExpandButton();
  });
  cards().forEach((card) => card.addEventListener("toggle", updateExpandButton));
  updateExpandButton();

  for (const library of json.libraries) {
    const i = library.id;
    const settingsForm = stack.querySelector(`#library-settings-${i}`);
    settingsForm?.addEventListener("submit", (event) => {
      event.preventDefault();
      run(postAsync(`/settings/libraries/${i}/save`, libraryFormFields(stack, i)).then(() => refresh()));
    });
    stack.querySelector(`#library-save-${i}`)?.addEventListener("click", () => settingsForm?.requestSubmit());
    stack.querySelector(`#library-enabled-input-${i}`)?.addEventListener("change", () => {
      const label = stack.querySelector(`#library-enabled-label-${i}`);
      label.textContent = settingsForm.querySelector('input[name="enabled"]').checked ? "Enabled" : "Disabled";
      settingsForm.requestSubmit();
    });
    // Manual scan actions (the scan endpoints read `force` from the query string)
    const scanAction = (id, url) => {
      stack.querySelector(`#${id}`)?.addEventListener("click", (event) => {
        withBusy(event.currentTarget, run(postAsync(url, {}).then(() => refresh())));
      });
    };
    scanAction(`library-scan-metadata-${i}`, `/settings/libraries/${i}/scan`);
    scanAction(`library-scan-files-${i}`, `/settings/libraries/${i}/scan-files`);
    scanAction(`library-scan-files-force-${i}`, `/settings/libraries/${i}/scan-files?force=true`);
    scanAction(`library-scan-metadata-force-${i}`, `/settings/libraries/${i}/scan?force=true`);
    // Folders
    stack.querySelector(`#library-add-folder-form-${i}`)?.addEventListener("submit", (event) => {
      event.preventDefault();
      const form = event.target;
      if (!form.elements.path.value.trim()) return;
      run(postAsync("/settings/folders", { library_id: String(i), path: form.elements.path.value.trim() }).then(() => refresh()));
    });
    stack.querySelector(`#library-add-folder-cancel-${i}`)?.addEventListener("click", () => {
      const details = stack.querySelector(`#library-add-folder-${i}`);
      details.querySelector('input[name="path"]').value = "";
      details.open = false;
    });
    for (let index = 0; index < library.folders.length; index += 1) {
      stack.querySelector(`#library-folder-edit-form-${i}-${index}`)?.addEventListener("submit", (event) => {
        event.preventDefault();
        const form = event.target;
        if (!window.confirm("Update this folder path?")) {
          event.stopPropagation();
          return;
        }
        run(postAsync("/settings/folders/edit", {
          library_id: String(i),
          folder_index: String(index),
          old_path: form.elements.old_path.value,
          new_path: form.elements.new_path.value,
        }).then(() => refresh()));
      });
      stack.querySelector(`#library-folder-remove-${i}-${index}`)?.addEventListener("click", () => {
        if (!window.confirm("Remove this folder from the library? Media files will not be deleted.")) return;
        const hidden = stack.querySelectorAll(`#library-folder-remove-form-${i}-${index} input`);
        const params = {};
        hidden.forEach((input) => (params[input.name] = input.value));
        run(postAsync("/settings/folders/remove", params).then(() => refresh()));
      });
    }
    // Delete
    stack.querySelector(`#library-delete-${i}`)?.addEventListener("click", () => {
      if (!window.confirm(`Delete this library from Harbinger? Media files will not be deleted.`)) return;
      run(postAsync(`/settings/libraries/${i}/delete`, {}).then(() => {
        window.__mplexShellRefresh?.(); // sidebar links track the library list
        return refresh();
      }));
    });
  }

  // Scan all
  const scanAllForm = stack.querySelector("#settings-scan-all-form");
  scanAllForm?.addEventListener("submit", (event) => {
    event.preventDefault();
    const force = event.submitter?.id === "force-scan-all-libraries";
    run(postAsync("/settings/scan" + (force ? "?force=true" : ""), {}).then(() => refresh()));
  });

  // Add-library dialog
  const dialog = stack.querySelector("#add-library-dialog");
  const openDialog = () => {
    if (!dialog?.open) dialog.showModal();
    stack.querySelector("#new-library-name")?.focus();
  };
  stack.querySelector("#open-add-library")?.addEventListener("click", openDialog);
  stack.querySelectorAll("[data-close-add-library]").forEach((button) =>
    button.addEventListener("click", () => dialog?.close()));
  dialog?.addEventListener("click", (event) => {
    if (event.target === dialog) dialog.close();
  });
  if (url_param("add_library") === "true") openDialog();
  const openLibrary = Number(url_param("library_open"));
  if (Number.isInteger(openLibrary) && openLibrary >= 0) {
    cards()[openLibrary]?.setAttribute("open", "");
  }
  const paths = stack.querySelector("#new-library-paths");
  const updatePathButtons = () => {
    const rows = [...paths.querySelectorAll(".path-row")];
    rows.forEach((row, index) => {
      row.querySelector(".remove-path").disabled = rows.length === 1;
    });
  };
  stack.querySelector("#add-path")?.addEventListener("click", () => {
    const index = paths.querySelectorAll(".path-row").length;
    const row = document.createElement("div");
    row.className = "path-row";
    row.id = `new-path-row-${index}`;
    row.innerHTML = `<label class="sr-only" id="new-path-label-${index}" for="new-path-${index}">Folder path</label><input id="new-path-${index}" name="path[]" type="text" placeholder="/path/to/folder" required><a class="button-link button-secondary" id="new-path-${index}-browse" href="/settings/browse">Browse</a><button type="button" class="button-quiet remove-path" id="new-path-${index}-remove" aria-label="Remove folder path ${index + 1}" title="Remove folder path ${index + 1}">−</button>`;
    row.querySelector(".remove-path").addEventListener("click", () => {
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
    const params = {
      kind: form.querySelector('input[name="kind"]:checked')?.value || "movie",
      name: form.elements.name.value.trim(),
    };
    const pathsList = [...form.querySelectorAll('input[name="path[]"]')].map((input) => input.value.trim()).filter(Boolean);
    if (!pathsList.length) {
      actionStatus("Add at least one folder path.", true);
      return;
    }
    const body = new URLSearchParams();
    body.append("kind", params.kind);
    body.append("name", params.name);
    pathsList.forEach((path) => body.append("path[]", path));
    run(postForm("/settings/libraries", body).then(() => {
      dialog?.close();
      window.__mplexShellRefresh?.();
      return refresh();
    }));
  });

  // Folder picker (iframe + postMessage, mirrors the legacy behavior)
  const picker = stack.querySelector("#folder-picker");
  const pickerFrame = stack.querySelector("#folder-picker-frame");
  const openPicker = (input) => {
    picker.dataset.target = input.id;
    const url = new URL("/settings/browse", location.origin);
    if (input.value.trim()) url.searchParams.set("path", input.value.trim());
    pickerFrame.src = url.pathname + url.search;
    picker.showModal();
  };
  stack.querySelectorAll('a[href="/settings/browse"]').forEach((link) => {
    link.addEventListener("click", (event) => {
      event.preventDefault();
      const input = link.closest(".path-row")?.querySelector("input") || link.previousElementSibling;
      if (input) openPicker(input);
    });
  });
  stack.querySelector("#folder-picker-close")?.addEventListener("click", () => picker?.close());
  currentFolderPicker = picker;
  if (currentFolderPicker === stack.querySelector("#folder-picker") && !window.__mplexFolderPickerBound) {
    window.__mplexFolderPickerBound = true;
    window.addEventListener("message", (event) => {
      const dialog = currentFolderPicker;
      if (event.origin !== location.origin || !dialog) return;
      if (event.data?.type === "mplex-folder-picker-close") {
        dialog.close();
        return;
      }
      if (event.data?.type !== "mplex-folder-selected") return;
      const input = document.getElementById(dialog.dataset.target || "");
      if (input) input.value = event.data.path;
      dialog.close();
    });
  }
}

function url_param(name) {
  const href = document.getElementById("app")?.dataset.href || location.href;
  return new URL(href, location.href).searchParams.get(name);
}

// POST with an explicit URLSearchParams body (multi-value keys).
async function postForm(url, body) {
  const response = await fetch(url, {
    method: "POST",
    headers: {
      "content-type": "application/x-www-form-urlencoded;charset=UTF-8",
      "X-Mplex-Async": "1",
    },
    body,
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
  return { ok: true, message: "" };
}

// ---------------------------------------------------------------------------
// Dashboard tab
// ---------------------------------------------------------------------------

function dashboardTab() {
  const section = document.createElement("div");
  section.className = "dashboard-stack";
  section.id = "dashboard-stack";
  section.innerHTML = `
    <section class="settings-card" aria-labelledby="dashboard-heading"><div class="section-heading"><div><h2 id="dashboard-heading">Server dashboard</h2><p class="section-description">Live resource use and background work on this server. Samples are collected once a second and retained for two minutes.</p></div></div><p id="dashboard-status" class="status-line" role="status" aria-live="polite"><span class="status-dot"></span><span id="dashboard-status-text">Connecting to the metrics feed…</span></p></section>
    <div class="chart-grid">
      <section class="settings-card" aria-labelledby="cpu-heading"><div class="section-heading"><div><h2 id="cpu-heading">Processor</h2><p class="section-description">Whole host versus the Harbinger process.</p></div><span id="dashboard-cpu-summary" class="metric-value">—</span></div><canvas id="dashboard-cpu-chart" role="img" aria-label="CPU usage over time"></canvas><div class="legend"><span style="--legend-color:#60a5fa">Host CPU</span><span style="--legend-color:#f472b6">Harbinger CPU</span></div></section>
      <section class="settings-card" aria-labelledby="memory-heading"><div class="section-heading"><div><h2 id="memory-heading">Memory</h2><p class="section-description">Host utilization and resident process memory.</p></div><span id="dashboard-memory-summary" class="metric-value">—</span></div><canvas id="dashboard-memory-chart" role="img" aria-label="Memory usage over time"></canvas><div class="legend"><span style="--legend-color:#60a5fa">Host memory</span><span style="--legend-color:#f472b6">Harbinger memory</span></div></section>
      <section class="settings-card" aria-labelledby="network-heading"><div class="section-heading"><div><h2 id="network-heading">Network traffic</h2><p class="section-description">Aggregate non-loopback receive and transmit rates.</p></div><span id="dashboard-network-summary" class="metric-value">—</span></div><canvas id="dashboard-network-chart" role="img" aria-label="Network traffic over time"></canvas><div class="legend"><span style="--legend-color:#4ade80">Received</span><span style="--legend-color:#fbbf24">Transmitted</span></div></section>
      <section class="settings-card" aria-labelledby="disk-heading"><div class="section-heading"><div><h2 id="disk-heading">Disk activity</h2><p class="section-description">Filesystem reads and writes, plus Harbinger's own disk I/O.</p></div><span id="dashboard-disk-summary" class="metric-value">—</span></div><canvas id="dashboard-disk-chart" role="img" aria-label="Disk activity over time"></canvas><div class="legend"><span style="--legend-color:#4ade80">Read</span><span style="--legend-color:#fbbf24">Write</span><span style="--legend-color:#f472b6">Harbinger read</span></div></section>
    </div>
    <section class="settings-card" aria-labelledby="scan-progress-heading"><div class="section-heading"><div><h2 id="scan-progress-heading">Scan progress</h2><p class="section-description">Processed items for each library currently scanning.</p></div></div><div id="dashboard-scan-progress" class="scan-progress-list"></div><p id="dashboard-scan-empty" class="empty-note">No library scan is currently running.</p></section>
    <div class="dashboard-grid">
      <section class="settings-card" aria-labelledby="activity-heading"><div class="section-heading"><div><h2 id="activity-heading">Active work</h2><p class="section-description">Library scans and intro/credit detection currently running.</p></div></div><table id="dashboard-activities-table"><thead><tr><th>Type</th><th>Item</th><th>Location</th><th>Elapsed</th></tr></thead><tbody id="dashboard-activities-body"></tbody></table><p id="dashboard-activities-empty" class="empty-note">No active scans or detection tasks.</p></section>
      <section class="settings-card" aria-labelledby="library-heading"><div class="section-heading"><div><h2 id="library-heading">Library</h2><p class="section-description">Configured content and stored skip markers.</p></div></div><dl class="stat-list"><div class="stat-row"><dt>Libraries</dt><dd id="dashboard-library-count">—</dd></div><div class="stat-row"><dt>Audiobooks</dt><dd id="dashboard-audiobook-count">—</dd></div><div class="stat-row"><dt>Movies</dt><dd id="dashboard-movie-count">—</dd></div><div class="stat-row"><dt>TV series</dt><dd id="dashboard-series-count">—</dd></div><div class="stat-row"><dt>Media items</dt><dd id="dashboard-media-count">—</dd></div><div class="stat-row"><dt>Stored markers</dt><dd id="dashboard-marker-count">—</dd></div><div class="stat-row"><dt>Markers added in 24h</dt><dd id="dashboard-marker-recent">—</dd></div><div class="stat-row"><dt>Last sample</dt><dd id="dashboard-updated">—</dd></div></dl></section>
    </div>
    <section class="settings-card" aria-labelledby="disks-heading"><div class="section-heading"><div><h2 id="disks-heading">Filesystems</h2><p class="section-description">Capacity of mounted disks visible to Harbinger.</p></div></div><table id="dashboard-disks-table"><thead><tr><th>Disk</th><th>Mount</th><th>Used</th><th>Capacity</th></tr></thead><tbody id="dashboard-disks-body"></tbody></table><p id="dashboard-disks-empty" class="empty-note">No filesystem information is available.</p></section>`;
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
    fillRows(scope.querySelector("#dashboard-activities-body"), scope.querySelector("#dashboard-activities-empty"), (latest.activities || []).map((activity) => [activity.kind, activity.title, activity.detail, `${activity.elapsed_seconds}s`]));
    renderScans();
    fillRows(scope.querySelector("#dashboard-disks-body"), scope.querySelector("#dashboard-disks-empty"), (latest.disks || []).map((disk) => [
      disk.name || "Disk",
      disk.mount_point || "—",
      `${formatPercent(disk.used_percent)} used · ${formatBytes(disk.available_bytes)} free`,
      formatBytes(disk.total_bytes),
    ]));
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
  refresh();
  timer = setInterval(refresh, 2000);
}

// ---------------------------------------------------------------------------
// Users tab
// ---------------------------------------------------------------------------

function usersTab(json) {
  const section = document.createElement("section");
  section.className = "settings-card users-panel";
  section.id = "users-panel";
  section.setAttribute("aria-labelledby", "users-heading");
  const count = json.users.length;
  const userCards = json.users
    .map((user) => {
      const initial = (user.username || "?").charAt(0).toUpperCase();
      const role = user.role === "admin" ? "Administrator" : "Guest";
      const state = user.active ? "Active" : "Disabled";
      return `
        <details class="user-card" id="user-card-${esc(user.id)}" data-user-id="${esc(user.id)}">
          <summary class="user-summary"><span class="user-avatar" aria-hidden="true">${esc(initial)}</span><span class="user-identity"><span class="user-name-line"><strong>${esc(user.username)}</strong><span class="type-pill user-role-${user.role}">${role}</span>${user.active ? "" : '<span class="type-pill user-state-disabled">Disabled</span>'}</span><span class="user-meta">${state.toLowerCase()} user</span></span><span class="user-summary-action">Manage</span></summary>
          <div class="user-editor">
            <form method="post" action="/settings/users/${esc(user.id)}/update" class="settings-form" id="user-update-form-${esc(user.id)}" data-spa-native>
              <h3>Profile and access</h3>
              <div class="form-grid"><label class="field"><span>Username</span><input name="username" type="text" value="${esc(user.username)}" maxlength="64" required autocomplete="username"></label><label class="field"><span>Role</span><select name="user_type"><option value="admin" ${user.role === "admin" ? "selected" : ""}>Administrator</option><option value="guest" ${user.role !== "admin" ? "selected" : ""}>Guest</option></select></label></div>
              <label class="settings-toggle"><input type="checkbox" name="is_active" value="true" ${user.active ? "checked" : ""}> Account is active</label>
              <div class="action-row"><button type="submit">Save changes</button></div>
            </form>
            <form method="post" action="/settings/users/${esc(user.id)}/password" class="settings-form" id="user-password-form-${esc(user.id)}" data-spa-native>
              <h3>Change password</h3>
              <div class="form-grid"><label class="field"><span>New password</span><input name="password" type="password" minlength="8" required autocomplete="new-password"></label><label class="field"><span>Confirm new password</span><input name="confirm_password" type="password" minlength="8" required autocomplete="new-password"></label></div>
              <small class="note">Use at least 8 characters. Changing the administrator password also updates the web sign-in password.</small>
              <div class="action-row"><button type="submit" class="button-secondary">Update password</button></div>
            </form>
          </div>
        </details>`;
    })
    .join("");
  section.innerHTML = `
    <div class="section-heading"><div><h2 id="users-heading">Users</h2><p class="section-description">People who can sign in to Harbinger and compatible apps. Change names, roles, access, and passwords below.</p></div><span class="user-count" id="users-count" aria-label="${count} ${count === 1 ? "user" : "users"}">${count}</span></div>
    ${count ? `<div class="user-list">${userCards}</div>` : `<p class="empty-note" id="users-empty">No users yet. Add the first account below.</p>`}
    <details class="add-library user-create" id="user-create"><summary>Add user</summary>
      <form method="post" action="/settings/users" class="settings-form" id="user-create-form" data-spa-native>
        <div class="form-grid"><label class="field"><span>Username</span><input name="username" type="text" maxlength="64" required autocomplete="off"></label><label class="field"><span>Password</span><input name="password" type="password" minlength="8" required autocomplete="new-password"></label></div>
        <label class="field"><span>Role</span><select name="user_type"><option value="guest">Guest</option><option value="admin">Administrator</option></select></label>
        <small class="note">Guests can use the account in compatible apps. Administrators can also manage Harbinger's settings.</small>
        <div class="action-row"><button type="submit">Create user</button></div>
      </form>
    </details>`;
  section.querySelectorAll("[data-spa-native]").forEach((form) => {
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      const params = {};
      for (const [key, value] of new FormData(form).entries()) params[key] = value;
      run(postAsync(form.action, params).then((result) => {
        if (result.ok) {
          form.reset();
          return refreshTab();
        }
        actionStatus(result.message, true);
        return { ok: false, message: result.message };
      }));
    });
  });
  return section;
}

// ---------------------------------------------------------------------------
// Logs tab
// ---------------------------------------------------------------------------

function logsTab(json) {
  const section = document.createElement("section");
  section.className = "settings-card";
  section.id = "logs-section";
  section.setAttribute("aria-labelledby", "logs-heading");
  const levelOptions = json.options.logLevels
    .map((level) => `<option value="${level.value}" ${level.value === json.logLevel ? "selected" : ""}>${esc(level.label)}</option>`)
    .join("");
  section.innerHTML = `
    <div class="section-heading"><div><h2 id="logs-heading">Logs</h2><p class="section-description">Recent server and request events. The live view keeps up to 1000 entries; downloads include up to 20000.</p></div><span id="settings-logs-live" role="status">Connecting…</span></div>
    <div class="log-filters">
      <label class="log-search-field" for="settings-logs-search">Search log entries <input id="settings-logs-search" type="search" placeholder="Search log entries…" autocomplete="off"></label>
      <label class="log-reverse" title="Reverse filter (show non-matching)"><input id="settings-logs-reverse" type="checkbox"> Reverse</label>
      <div class="log-level-field"><label>Log level <select id="settings-logs-level">${levelOptions}</select></label></div>
      <span id="settings-logs-count" role="status" aria-live="polite"></span>
      <div class="log-actions">
        <button class="button-secondary log-icon-button" id="settings-logs-pause" type="button" aria-label="Pause log updates" title="Pause log updates" aria-pressed="false"><svg class="log-pause-icon" viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M9 5v14"/><path d="M15 5v14"/></svg><svg class="log-play-icon" viewBox="0 0 24 24" width="16" height="16" fill="currentColor" aria-hidden="true"><path d="M8 5v14l11-7z"/></svg></button>
        <button class="button-secondary log-icon-button" id="settings-logs-copy" type="button" aria-label="Copy visible log entries" title="Copy visible log entries"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="9" y="9" width="11" height="11" rx="2"/><path d="M5 15V5a2 2 0 0 1 2-2h10"/></svg></button>
        <a class="button-link button-secondary log-icon-button" id="settings-logs-download" href="/settings/logs/download" download aria-label="Download log history" title="Download log history"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M5 21h14"/></svg></a>
        <button class="button-secondary log-icon-button" id="settings-logs-clear" type="button" aria-label="Clear log" title="Clear log"><svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M4 7h16"/><path d="M9 7V4h6v3"/><path d="M6 7l1 14h10l1-14"/></svg></button>
        <button class="button-secondary log-follow" id="settings-logs-follow" type="button" aria-label="Scroll to latest log entries" title="Scroll to latest log entries" hidden>↓ Latest</button>
      </div>
      <span id="settings-logs-copy-status" role="status" aria-live="polite"></span>
    </div>
    <p id="settings-logs-empty" class="note">No log entries yet.</p>
    <pre class="settings-logs" id="settings-logs-output"></pre>`;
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
  wrapper.append(tab === "dashboard" ? dashboardTab() : tab === "users" ? usersTab(json) : logsTab(json));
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
