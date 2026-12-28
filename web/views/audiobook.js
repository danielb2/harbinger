// Audiobook detail/player — rendered client-side from GET /api/web/audiobook.
//
// The player, the metadata panel, the chapter/bookmark/facts tabs, the
// cross-reference links, and the "More in Audiobooks" row all live here.
// The player script is a 1:1 port of the retired server inline script:
// audio element, play/pause, ±15/30 s, chapter prev/next, seek bar, speed,
// volume/mute, bookmarks (now persisted through the shared bookmark
// storage), chapter highlighting, progress save, pagehide flush, error
// state. Bookmarks persist across reloads; progress keeps flushing to
// /web/progress exactly as before.
import { bindCardActions, createBlurUpImage, infoIconSvg } from "./cards.js";

// The icon glyphs the player and action buttons use — the same SVG language
// as the server icons they replace (@rules.dry: one glyph per control).
const PLAY_ICON =
  '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><polygon points="6 4 20 12 6 20 6 4"></polygon></svg>';
const PAUSE_ICON =
  '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="4" width="4" height="16"></rect><rect x="14" y="4" width="4" height="16"></rect></svg>';
const PREV_ICON =
  '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M6 6h2v12H6zm3.5 6l8.5 6V6z"></path></svg>';
const NEXT_ICON =
  '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z"></path></svg>';
const BACK_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12.066 11.2a1 1 0 000 1.6l5.334 4A1 1 0 0019 16V8a1 1 0 00-1.6-.8l-5.333 4zM4.066 11.2a1 1 0 000 1.6l5.334 4A1 1 0 0011 16V8a1 1 0 00-1.6-.8l-5.334 4z"></path></svg>';
const FORWARD_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11.933 12.8a1 1 0 000-1.6L6.6 7.2A1 1 0 005 8v8a1 1 0 001.6.8l5.333-4zM19.933 12.8a1 1 0 000-1.6l-5.333-4A1 1 0 0013 8v8a1 1 0 001.6.8l5.333-4z"></path></svg>';
const BOOKMARK_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 5a2 2 0 012-2h10a2 2 0 012 2v16l-7-3.5L5 21V5z"></path></svg>';
const VOLUME_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 010 7.07"></path><path d="M19.07 4.93a10 10 0 010 14.14"></path></svg>';
const SEARCH_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z"></path></svg>';
const IMAGE_ICON =
  '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="2"></rect><circle cx="8.5" cy="8.5" r="1.5"></circle><polyline points="21 15 16 10 5 21"></polyline></svg>';

// "seconds" → "H:MM:SS" / "MM:SS" — the same shape the server clock
// formatter used, so labels never flicker between two formats.
const formatTime = (seconds) => {
  const total = Math.max(0, Math.round(Number(seconds) || 0));
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const remainder = total % 60;
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${String(remainder).padStart(2, "0")}`
    : `${minutes}:${String(remainder).padStart(2, "0")}`;
};

// A cold catalog answers a preparing payload; the note and the bounded retry
// mirror the audiobook grid's warming mechanism.
let preparingAttempts = 0;
let preparingTimer = null;
const PREPARING_RETRY_LIMIT = 20;
const PREPARING_RETRY_MS = 3000;

function el(tag, className, id) {
  const element = document.createElement(tag);
  if (className) element.className = className;
  if (id) element.id = id;
  return element;
}

// One chapter row of the chapters tab. The player script re-states its
// current/complete classes and progress badge as time moves.
function chapterRow(chapter, index, mid) {
  const row = el(
    "button",
    "audiobook-chapter-row",
    `audiobook-chapter-${mid}-${index}`,
  );
  row.type = "button";
  row.dataset.audiobookChapter = String(index);
  row.dataset.start = String(chapter.start);
  row.dataset.end = String(chapter.end);
  row.dataset.number = String(index + 1);
  row.setAttribute("aria-current", "false");
  const status = el("span", "audiobook-chapter-status");
  status.setAttribute("aria-hidden", "true");
  status.textContent = String(index + 1);
  const copy = el("span", "audiobook-chapter-copy");
  const titleRow = el("span", "audiobook-chapter-title-row");
  const title = el("span", "audiobook-chapter-title");
  title.textContent = chapter.title;
  const now = el("span", "audiobook-chapter-now");
  now.textContent = "Now Playing";
  now.hidden = true;
  titleRow.append(title, now);
  const meta = el("span", "audiobook-chapter-meta");
  const number = el("span");
  number.textContent = `Chapter ${index + 1}`;
  const dot = el("span", "audiobook-dot");
  dot.textContent = "•";
  const starts = el("span");
  starts.textContent = `Starts ${formatTime(chapter.start)}`;
  const progress = el("span", "audiobook-chapter-progress");
  meta.append(number, dot, starts, progress);
  copy.append(titleRow, meta);
  const duration = el("span", "audiobook-chapter-duration");
  duration.textContent = formatTime(chapter.end - chapter.start);
  row.append(status, copy, duration);
  return row;
}

function renderAudiobook(json, url, root) {
  const card = json.item || {};
  const book = json.audiobook || {};
  const mid = card.itemId || card.key || "";
  const tracks = Array.isArray(book.tracks) ? book.tracks : [];
  const chapters = Array.isArray(book.chapters) ? book.chapters : [];

  root.replaceChildren();
  // The shared card actions (Fix Match, Set cover, media info dialogs) are
  // one implementation across every surface (@rules.dry); they resolve the
  // item through the root article's data-item-id.
  bindCardActions();

  const article = el("article", "audiobook-detail", "audiobook-detail");
  article.dataset.itemId = mid;
  article.dataset.title = book.title || "";
  article.dataset.author = book.author || "";

  const glow = el("div", "audiobook-glow", "audiobook-glow");
  glow.setAttribute("aria-hidden", "true");
  article.append(glow);
  const stage = el("div", "audiobook-stage", "audiobook-stage");

  // ---- Player shell
  const playerShell = el("section", "audiobook-player-shell", "audiobook-player-shell");
  playerShell.setAttribute("aria-label", "Audiobook player");
  const playerCard = el("div", "audiobook-player-card", "audiobook-player-card");
  const playerTop = el("div", "audiobook-player-top", "audiobook-player-top");
  const coverBox = el("div", "audiobook-player-cover", "audiobook-player-cover");
  if (book.cover) {
    coverBox.append(
      createBlurUpImage({
        id: "audiobook-player-cover-image",
        src: book.cover,
        alt: `Cover for ${book.title || "audiobook"}`,
        aspectRatio: "1 / 1",
        lazy: false,
        className: "audiobook-cover-blur-up",
      }),
    );
  } else {
    const placeholder = el("div", "audiobook-cover-placeholder");
    placeholder.setAttribute("role", "img");
    placeholder.setAttribute("aria-label", `Cover unavailable for ${book.title || "audiobook"}`);
    placeholder.textContent = "No cover available";
    coverBox.append(placeholder);
  }
  const coverBadge = el("div", "audiobook-cover-badge", "audiobook-cover-badge");
  const equalizer = el("span", "audiobook-eq", "audiobook-eq");
  equalizer.setAttribute("aria-hidden", "true");
  equalizer.append(el("i"), el("i"), el("i"));
  const badgeLabel = el(
    "span",
    "audiobook-chapter-badge-label tabular-nums",
    "audiobook-chapter-badge",
  );
  badgeLabel.textContent = chapters.length ? `Ch. 1 of ${chapters.length}` : "Track 1";
  coverBadge.append(equalizer, badgeLabel);
  const coverPlay = el(
    "button",
    "audiobook-toggle-button audiobook-cover-play",
    "audiobook-cover-play",
  );
  coverPlay.type = "button";
  coverPlay.title = "Play or pause";
  coverPlay.setAttribute("aria-label", "Play or pause");
  coverPlay.innerHTML = PLAY_ICON;
  coverBox.append(coverBadge, coverPlay);

  const heading = el("div", "audiobook-player-heading", "audiobook-player-heading");
  const positionLabel = el("div", "audiobook-player-position", "audiobook-player-position");
  positionLabel.textContent = chapters.length ? "Chapter 1" : "Track 1";
  const currentTitle = el(
    "h3",
    "audiobook-current-title",
    "audiobook-current-title",
  );
  currentTitle.textContent = book.title || "Audiobook";
  heading.append(positionLabel, currentTitle);
  if (Array.isArray(book.narrators) && book.narrators.length) {
    const narrator = el(
      "p",
      "audiobook-player-narrator",
      "audiobook-player-narrator",
    );
    narrator.textContent = `Narrated by ${book.narrators.join(", ")}`;
    heading.append(narrator);
  }
  playerTop.append(coverBox, heading);

  const controls = el("div", "audiobook-player-controls", "audiobook-player-controls");
  const seek = el("input", "audiobook-seek", "audiobook-seek");
  seek.type = "range";
  seek.min = "0";
  seek.max = String(book.duration || 0);
  seek.value = "0";
  seek.step = "0.1";
  seek.setAttribute("aria-label", "Seek through audiobook");
  const times = el("div", "audiobook-times", "audiobook-times");
  const currentTime = el("span", "audiobook-current-time tabular-nums", "audiobook-current-time");
  currentTime.textContent = "0:00";
  const remainingTime = el(
    "span",
    "audiobook-remaining-time tabular-nums",
    "audiobook-remaining-time",
  );
  remainingTime.textContent = `-${formatTime(book.duration || 0)}`;
  const totalTime = el("span", "audiobook-total-time tabular-nums", "audiobook-total-time");
  totalTime.textContent = formatTime(book.duration || 0);
  times.append(currentTime, remainingTime, totalTime);

  const transport = el("div", "audiobook-transport", "audiobook-transport");
  const transportButton = (className, id, icon, title, aria, label) => {
    const button = el("button", className, id);
    button.type = "button";
    button.title = title;
    button.setAttribute("aria-label", aria || title);
    if (icon) button.innerHTML = icon;
    if (label) {
      const span = el("span");
      span.textContent = label;
      button.append(span);
    }
    return button;
  };
  const previousChapter = transportButton(
    "audiobook-previous-chapter",
    "audiobook-previous-chapter",
    PREV_ICON,
    "Previous chapter",
  );
  const skipBack = transportButton(
    "audiobook-skip-back",
    "audiobook-skip-back",
    BACK_ICON,
    "Back 15 seconds",
    null,
    "15s",
  );
  const transportPlay = transportButton(
    "audiobook-toggle-button audiobook-transport-play",
    "audiobook-transport-play",
    PLAY_ICON,
    "Play or pause",
  );
  const skipForward = el(
    "button",
    "audiobook-skip-forward",
    "audiobook-skip-forward",
  );
  skipForward.type = "button";
  skipForward.title = "Forward 30 seconds";
  skipForward.setAttribute("aria-label", "Forward 30 seconds");
  const forwardLabel = el("span");
  forwardLabel.textContent = "30s";
  skipForward.append(forwardLabel);
  skipForward.insertAdjacentHTML("beforeend", FORWARD_ICON);
  const nextChapter = transportButton(
    "audiobook-next-chapter",
    "audiobook-next-chapter",
    NEXT_ICON,
    "Next chapter",
  );
  transport.append(previousChapter, skipBack, transportPlay, skipForward, nextChapter);

  const options = el("div", "audiobook-player-options", "audiobook-player-options");
  const speed = el("select", "audiobook-speed audiobook-chip-button", "audiobook-speed");
  speed.setAttribute("aria-label", "Playback speed");
  for (const value of ["0.5", "0.75", "1", "1.1", "1.25", "1.5", "1.75", "2", "2.5", "3"]) {
    const option = el("option");
    option.value = value;
    option.textContent = `${Number(value).toFixed(2)}×`;
    if (value === "1") option.selected = true;
    speed.append(option);
  }
  const bookmarkButton = el(
    "button",
    "audiobook-bookmark-button",
    "audiobook-bookmark-button",
  );
  bookmarkButton.type = "button";
  bookmarkButton.title = "Add bookmark at current timestamp";
  bookmarkButton.innerHTML = `${BOOKMARK_ICON}<span>Bookmark</span>`;
  const volumeGroup = el("div", "audiobook-volume-group", "audiobook-volume-group");
  const muteButton = el("button", "audiobook-mute", "audiobook-mute");
  muteButton.type = "button";
  muteButton.setAttribute("aria-label", "Mute or unmute");
  muteButton.innerHTML = VOLUME_ICON;
  const volume = el("input", "audiobook-volume", "audiobook-volume");
  volume.type = "range";
  volume.min = "0";
  volume.max = "1";
  volume.step = "0.05";
  volume.value = "1";
  volume.setAttribute("aria-label", "Volume");
  volumeGroup.append(muteButton, volume);
  const chapterControl = el(
    "label",
    "audiobook-chapter-control sr-only",
    "audiobook-chapter-control",
  );
  chapterControl.append("Chapter ");
  const chapterSelect = el(
    "select",
    "audiobook-chapter-select",
    "audiobook-chapter-select",
  );
  chapterSelect.setAttribute("aria-label", "Select chapter");
  if (!chapters.length) {
    const option = el("option");
    option.value = "0";
    option.textContent = "No chapters";
    chapterSelect.append(option);
  } else {
    chapters.forEach((chapter, index) => {
      const option = el("option");
      option.value = String(index);
      option.dataset.audiobookSeek = String(chapter.start);
      option.textContent = `${chapter.title} · ${formatTime(chapter.end - chapter.start)}`;
      chapterSelect.append(option);
    });
  }
  chapterControl.append(chapterSelect);
  options.append(speed, bookmarkButton, volumeGroup, chapterControl);

  const statusLine = el("p", "audiobook-status", "audiobook-status");
  statusLine.setAttribute("role", "status");
  statusLine.setAttribute("aria-live", "polite");
  controls.append(seek, times, transport, options, statusLine);
  playerCard.append(playerTop, controls);
  playerShell.append(playerCard);
  stage.append(playerShell);

  // ---- Info panel
  const side = el("div", "audiobook-side", "audiobook-side");
  const info = el("section", "audiobook-info", "audiobook-info");
  info.setAttribute("aria-label", "Audiobook details");
  const chips = el("div", "audiobook-chips", "audiobook-chips");
  if (book.match) {
    const matched = el("details", "audiobook-matched", "audiobook-matched");
    matched.title = `Matched from ${book.match.providerName}`;
    const summary = el("summary");
    const check = el("span", "audiobook-matched-check");
    check.setAttribute("aria-hidden", "true");
    check.textContent = "✓";
    const summaryText = el("span");
    summaryText.textContent = `Matched · ${book.match.providerName}`;
    summary.append(check, summaryText);
    const detail = el("div", "audiobook-match-detail");
    const detailList = el("dl");
    const detailRow = (label, value) => {
      const wrapper = el("div");
      const term = el("dt");
      term.textContent = label;
      const description = el("dd");
      description.textContent = value;
      wrapper.append(term, description);
      return wrapper;
    };
    detailList.append(detailRow("Provider", book.match.providerName));
    if (book.match.providerId) detailList.append(detailRow("Provider ID", book.match.providerId));
    if (book.match.entryUrl) {
      const wrapper = el("div");
      const term = el("dt");
      term.textContent = "Entry";
      const description = el("dd");
      const entryLink = el("a", "audiobook-link");
      entryLink.href = book.match.entryUrl;
      entryLink.target = "_blank";
      entryLink.rel = "noopener";
      entryLink.title = `Open this audiobook's entry on ${book.match.providerName}`;
      entryLink.textContent = `Open on ${book.match.providerName} ↗`;
      description.append(entryLink);
      wrapper.append(term, description);
      detailList.append(wrapper);
    }
    detailList.append(detailRow("Matched title", book.match.matchedTitle));
    detailList.append(detailRow("Match", book.match.mode));
    detailList.append(detailRow("Cover", book.match.cover));
    detail.append(detailList);
    matched.append(summary, detail);
    chips.append(matched);
  }
  const formatChip = el("span", "audiobook-chip", "audiobook-format-chip");
  formatChip.textContent = book.format || "AUDIO";
  const idChip = el(
    "span",
    "audiobook-chip audiobook-chip-muted",
    "audiobook-id-chip",
  );
  idChip.textContent = `ID: ${mid}`;
  const progressPill = el(
    "span",
    "audiobook-progress-pill tabular-nums",
    "audiobook-progress-pill",
  );
  chips.append(formatChip, idChip, progressPill);

  const titleElement = el("h2", "audiobook-title", "audiobook-title");
  titleElement.textContent = book.title || "";
  info.append(chips, titleElement);
  if (book.subtitle) {
    const subtitle = el("p", "audiobook-subtitle");
    subtitle.textContent = book.subtitle;
    info.append(subtitle);
  }

  // The byline: author and series links open the same library filtered by
  // that value (@rules.audiobookshelf.library_taxonomy_links).
  const byline = el("div", "audiobook-byline", "audiobook-byline");
  const bylineParts = [];
  const libraryId = json.library?.id ?? 0;
  if (book.author) {
    const part = el("span", "", "audiobook-byline-author");
    part.append("By ");
    const link = el("a", "audiobook-link");
    link.setAttribute("data-spa-link", "");
    link.href = `/?library=${libraryId}&author=${encodeURIComponent(book.author)}`;
    link.textContent = book.author;
    part.append(link);
    bylineParts.push(part);
  }
  if (Array.isArray(book.narrators) && book.narrators.length) {
    const part = el("span", "", "audiobook-byline-narrator");
    part.append("Narrated by ");
    const names = el("span", "audiobook-link");
    names.textContent = book.narrators.join(", ");
    part.append(names);
    bylineParts.push(part);
  }
  if (book.series) {
    const part = el("span", "", "audiobook-byline-series");
    const link = el("a", "audiobook-link");
    link.setAttribute("data-spa-link", "");
    link.href = `/?library=${libraryId}&series=${encodeURIComponent(book.series)}`;
    link.textContent = book.series;
    part.append(link);
    bylineParts.push(part);
  }
  const durationPart = el(
    "span",
    "audiobook-byline-strong tabular-nums",
    "audiobook-byline-duration",
  );
  durationPart.textContent = formatTime(book.duration || 0);
  bylineParts.push(durationPart);
  if (book.published) {
    const publishedPart = el("span", "tabular-nums", "audiobook-byline-published");
    publishedPart.textContent = book.published;
    bylineParts.push(publishedPart);
  }
  bylineParts.forEach((part, index) => {
    if (index > 0) {
      const dot = el("span", "audiobook-dot");
      dot.textContent = "•";
      byline.append(dot);
    }
    byline.append(part);
  });
  info.append(byline);

  if (Array.isArray(book.genres) && book.genres.length) {
    const genreWrap = el("div", "audiobook-genres", "audiobook-genres");
    book.genres.forEach((genre, index) => {
      const link = el("a", "audiobook-genre", `audiobook-genre-${index}`);
      link.setAttribute("data-spa-link", "");
      link.href = `/?library=${libraryId}&genre=${encodeURIComponent(genre)}`;
      link.textContent = genre;
      genreWrap.append(link);
    });
    info.append(genreWrap);
  }

  const synopsis = el("div", "audiobook-synopsis", "audiobook-synopsis");
  const description = el(
    "div",
    "audiobook-description",
    "audiobook-description",
  );
  description.setAttribute("data-expandable", "");
  // The sanitized rich description is a documented HTML field.
  description.innerHTML = book.descriptionHtml || "";
  synopsis.append(description);
  info.append(synopsis);

  const actions = el("div", "audiobook-actions", "audiobook-actions");
  const actionButton = (id, iconClass, icon, label) => {
    const button = el("button", "audiobook-action", id);
    button.type = "button";
    const iconSpan = el("span", `audiobook-action-icon ${iconClass}`);
    iconSpan.setAttribute("aria-hidden", "true");
    iconSpan.innerHTML = icon;
    button.append(iconSpan);
    const labelSpan = el("span");
    labelSpan.textContent = label;
    button.append(labelSpan);
    return button;
  };
  const finishedButton = actionButton(
    "audiobook-mark-finished",
    "is-emerald",
    "✓",
    book.watched ? "Finished ✓" : "Mark finished",
  );
  finishedButton.setAttribute("aria-pressed", book.watched ? "true" : "false");
  const finishedLabel = finishedButton.querySelector("span:last-child");
  finishedLabel.id = "audiobook-label-finished";
  const favoriteButton = actionButton("audiobook-favorite", "is-rose", "♥", "Favorite");
  favoriteButton.setAttribute("aria-pressed", "false");
  const favoriteLabel = favoriteButton.querySelector("span:last-child");
  favoriteLabel.id = "audiobook-label-favorite";
  const fixMatchButton = el("button", "audiobook-action", "audiobook-fix-match");
  fixMatchButton.type = "button";
  fixMatchButton.setAttribute("data-book-match", "");
  const fixMatchIcon = el("span", "audiobook-action-icon is-blue");
  fixMatchIcon.setAttribute("aria-hidden", "true");
  fixMatchIcon.innerHTML = SEARCH_ICON;
  const fixMatchLabel = el("span");
  fixMatchLabel.textContent = "Fix match";
  fixMatchButton.append(fixMatchIcon, fixMatchLabel);
  const setCoverButton = el("button", "audiobook-action", "audiobook-set-cover");
  setCoverButton.type = "button";
  setCoverButton.setAttribute("data-set-cover", "");
  const setCoverIcon = el("span", "audiobook-action-icon is-blue");
  setCoverIcon.setAttribute("aria-hidden", "true");
  setCoverIcon.innerHTML = IMAGE_ICON;
  const setCoverLabel = el("span");
  setCoverLabel.textContent = "Set cover image";
  setCoverButton.append(setCoverIcon, setCoverLabel);
  const fileInfoButton = el(
    "button",
    "audiobook-action",
    "audiobook-file-info",
  );
  fileInfoButton.type = "button";
  fileInfoButton.setAttribute("data-media-info", "");
  fileInfoButton.setAttribute("data-info-url", book.infoUrl || `/web/info?id=${encodeURIComponent(mid)}`);
  fileInfoButton.dataset.itemId = mid;
  fileInfoButton.setAttribute("aria-label", "Audio & file information (I)");
  fileInfoButton.setAttribute("aria-controls", "media-info-panel");
  fileInfoButton.setAttribute("aria-pressed", "false");
  fileInfoButton.title = "Audio & file information (I)";
  const fileInfoIcon = el("span", "audiobook-action-icon is-sky");
  fileInfoIcon.setAttribute("aria-hidden", "true");
  fileInfoIcon.innerHTML = infoIconSvg(16);
  const fileInfoLabel = el("span");
  fileInfoLabel.textContent = "Audio & file info";
  fileInfoButton.append(fileInfoIcon, fileInfoLabel);
  actions.append(finishedButton, favoriteButton, fixMatchButton, setCoverButton, fileInfoButton);
  info.append(actions);
  side.append(info);

  // ---- Tabs: chapters, bookmarks, tracks & facts
  const tabs = el("section", "audiobook-tabs", "audiobook-tabs");
  tabs.setAttribute("aria-label", "Audiobook sections");
  const tabbar = el("div", "audiobook-tabbar", "audiobook-tabbar");
  const tablist = el("div", "audiobook-tablist", "audiobook-tablist");
  tablist.setAttribute("role", "tablist");
  tablist.setAttribute("aria-label", "Audiobook sections");
  const tabButton = (id, label, count, countClass, active) => {
    const button = el("button", `audiobook-tab${active ? " is-active" : ""}`, id);
    button.type = "button";
    button.setAttribute("role", "tab");
    button.setAttribute("aria-selected", active ? "true" : "false");
    button.setAttribute("aria-controls", `panel-${id.replace("tab-btn-", "")}`);
    button.dataset.audiobookTab = id.replace("tab-btn-", "");
    button.append(label);
    if (count !== null && count !== undefined) {
      const pill = el("span", `audiobook-tab-count${countClass ? ` ${countClass}` : ""}`, count.id);
      pill.textContent = String(count.value);
      button.append(" ", pill);
    }
    return button;
  };
  const chaptersTab = tabButton(
    "tab-btn-chapters",
    "Chapters",
    { id: "chapter-count-pill", value: chapters.length },
    "",
    true,
  );
  const bookmarksTab = tabButton(
    "tab-btn-bookmarks",
    "Bookmarks",
    { id: "bookmark-count-pill", value: 0 },
    "audiobook-tab-count-quiet",
    false,
  );
  const specsTab = tabButton("tab-btn-specs", "Tracks & Facts", null, "", false);
  tablist.append(chaptersTab, bookmarksTab, specsTab);
  tabbar.append(tablist);
  const filterBox = el("div", "audiobook-chapter-filter", "chapter-filter-box");
  const filterInput = el("input", "", "chapter-filter-input");
  filterInput.type = "search";
  filterInput.placeholder = "Filter chapters…";
  filterInput.setAttribute("aria-label", "Filter chapters");
  filterBox.append(filterInput);
  tabbar.append(filterBox);
  tabs.append(tabbar);

  const chapterPanel = el(
    "div",
    "audiobook-panel audiobook-chapter-list",
    "panel-chapters",
  );
  chapterPanel.setAttribute("role", "tabpanel");
  chapterPanel.setAttribute("aria-labelledby", "tab-btn-chapters");
  const chapterRows = [];
  if (!chapters.length) {
    const empty = el("div", "audiobook-empty", "audiobook-chapters-empty");
    empty.textContent = "No chapter markers were found for this audiobook.";
    chapterPanel.append(empty);
  } else {
    chapters.forEach((chapter, index) => {
      const row = chapterRow(chapter, index, mid);
      chapterRows.push(row);
      chapterPanel.append(row);
    });
  }
  const filterEmpty = el(
    "div",
    "audiobook-empty audiobook-filter-empty",
    "audiobook-filter-empty",
  );
  filterEmpty.textContent = "No chapters match that filter.";
  filterEmpty.hidden = true;
  chapterPanel.append(filterEmpty);
  tabs.append(chapterPanel);

  const bookmarkPanel = el("div", "audiobook-panel", "panel-bookmarks");
  bookmarkPanel.setAttribute("role", "tabpanel");
  bookmarkPanel.setAttribute("aria-labelledby", "tab-btn-bookmarks");
  bookmarkPanel.hidden = true;
  const bookmarkList = el("div", "", "audiobook-bookmark-list");
  bookmarkPanel.append(bookmarkList);
  tabs.append(bookmarkPanel);

  const specsPanel = el(
    "div",
    "audiobook-panel audiobook-facts-panel",
    "panel-specs",
  );
  specsPanel.setAttribute("role", "tabpanel");
  specsPanel.setAttribute("aria-labelledby", "tab-btn-specs");
  specsPanel.hidden = true;
  const factsList = el("dl", "audiobook-facts", "audiobook-facts");
  (book.facts || []).forEach((fact, index) => {
    const tile = el("div", "audiobook-fact", `audiobook-fact-${index}`);
    const term = el("dt");
    term.textContent = fact.label;
    const description = el("dd");
    description.textContent = fact.value;
    tile.append(term, description);
    factsList.append(tile);
  });
  specsPanel.append(factsList);
  const sourceTrack = el("div", "audiobook-source-track", "audiobook-source-track");
  const sourceLabel = el(
    "div",
    "audiobook-fact-label",
    "audiobook-source-track-label",
  );
  sourceLabel.textContent = "Source Track";
  const sourceRow = el("div", "audiobook-source-row", "audiobook-source-row");
  const sourcePath = el("span", "audiobook-source-path", "audiobook-source-path");
  sourcePath.textContent = book.sourceTrack || "";
  const sourceDuration = el(
    "span",
    "audiobook-source-duration tabular-nums",
    "audiobook-source-duration",
  );
  sourceDuration.textContent = formatTime(book.duration || 0);
  sourceRow.append(sourcePath, sourceDuration);
  sourceTrack.append(sourceLabel, sourceRow);
  specsPanel.append(sourceTrack);
  const trackWrap = el("div", "audiobook-tracks", "audiobook-tracks");
  const trackLabel = el("div", "audiobook-fact-label", "audiobook-tracks-label");
  trackLabel.textContent = `Tracks · ${book.trackCount || tracks.length}`;
  const trackList = el("ul", "", "audiobook-track-list");
  tracks.forEach((track, index) => {
    const item = el("li", "", `audiobook-track-${mid}-${index}`);
    const name = el("span", "audiobook-track-name");
    name.textContent = track.name || track.title || "";
    const meta = el("span", "audiobook-track-meta");
    meta.textContent = track.meta || "";
    item.append(name, meta);
    trackList.append(item);
  });
  trackWrap.append(trackLabel, trackList);
  specsPanel.append(trackWrap);
  tabs.append(specsPanel);
  side.append(tabs);

  // ---- Cross-reference links + "More in Audiobooks"
  // The library's other items live inside the article's side column (as the
  // detail page showed them); the cross-reference links sit beside the
  // article, in the same wrapper the page used.
  const more = Array.isArray(json.moreInLibrary) ? json.moreInLibrary : [];
  if (more.length) {
    const moreSection = el("section", "audiobook-related", "audiobook-related");
    moreSection.setAttribute("aria-label", "More in Audiobooks");
    const moreHeading = el("div", "audiobook-related-heading", "audiobook-related-heading");
    const moreTitle = el("h2", "", "audiobook-related-title");
    moreTitle.textContent = "More in Audiobooks";
    const moreLibrary = el(
      "span",
      "audiobook-related-library",
      "audiobook-related-library",
    );
    moreLibrary.textContent = `Library #${libraryId}`;
    moreHeading.append(moreTitle, moreLibrary);
    const moreGrid = el("div", "audiobook-related-grid", "audiobook-related-grid");
    more.forEach((other) => {
      const anchor = el(
        "a",
        "audiobook-related-card",
        `audiobook-related-${other.key}`,
      );
      anchor.setAttribute("data-spa-link", "");
      anchor.href = other.href;
      const cover = createBlurUpImage({
        id: `audiobook-related-cover-${other.key}`,
        src: other.cover,
        alt: "",
        aspectRatio: "1 / 1",
        lazy: true,
        className: "audiobook-related-cover",
      });
      const copy = el("span", "audiobook-related-copy");
      const title = el("span", "audiobook-related-title");
      title.textContent = other.title;
      const author = el("span", "audiobook-related-author");
      author.textContent = other.author;
      const meta = el("span", "audiobook-related-meta tabular-nums");
      meta.textContent = other.durationLabel;
      copy.append(title, author, meta);
      anchor.append(cover, copy);
      moreGrid.append(anchor);
    });
    moreSection.append(moreHeading, moreGrid);
    side.append(moreSection);
  }

  stage.append(side);
  article.append(stage);

  // The audio element: the player script owns it from here.
  const audio = el("audio", "audiobook-audio", "audiobook-audio");
  audio.preload = "metadata";
  audio.src = tracks.length ? tracks[0].url : "";
  audio.append("Your browser does not support HTML audio.");
  article.append(audio);

  // The page heading and the article wrapper mirror the page layout the
  // server assembled: an "Author - Title" heading above the detail article,
  // with the cross-reference links beside it.
  const pageHeading = el("h1", "page-title", "page-title");
  pageHeading.textContent = book.author
    ? `${book.author} - ${book.title || ""}`
    : book.title || "";
  const librarySection = el("section", "library");
  librarySection.append(article);
  const related = Array.isArray(card.related) ? card.related : [];
  if (related.length) {
    const relatedSection = el("section", "related-section", "audiobook-related-section");
    const relatedHeading = el("h2");
    relatedHeading.textContent = "Also available as";
    const relatedLinks = el("div", "related-links", "audiobook-related-links");
    related.forEach((link, index) => {
      const anchor = el("a", "related-link", `audiobook-related-link-${index}`);
      anchor.setAttribute("data-spa-link", "");
      anchor.href = link.href;
      anchor.title = `${link.title} in ${link.library}`;
      if (link.cover) {
        const cover = createBlurUpImage({
          id: `audiobook-related-link-cover-${index}`,
          src: link.cover,
          alt: "",
          aspectRatio: "2 / 3",
          lazy: true,
          className: "related-cover",
        });
        anchor.append(cover);
      }
      const label = el("span");
      label.textContent = `${link.kind}: ${link.title}`;
      anchor.append(label);
      relatedLinks.append(anchor);
    });
    relatedSection.append(relatedHeading, relatedLinks);
    librarySection.append(relatedSection);
  }
  root.append(pageHeading, librarySection);

  // ---- Player behavior (1:1 port of the retired server inline script)
  const toggleButtons = [coverPlay, transportPlay];
  let bookmarks = Array.isArray(book.bookmarks) ? [...book.bookmarks] : [];
  const durations = tracks.map((track) => Math.max(0, Number(track.duration) || 0));
  let duration = Math.max(0, Number(book.duration) || 0);
  if (duration <= 0) duration = durations.reduce((sum, value) => sum + value, 0);
  let trackIndex = 0;
  let pendingSeek = null;
  let resumed = false;
  let hasStarted = false;
  let pageClosing = false;
  let saveTimer = null;
  let lastSave = 0;
  let lastPaused = null;
  const trackStart = (index) => durations.slice(0, index).reduce((sum, value) => sum + value, 0);
  const absoluteTime = () =>
    trackStart(trackIndex) + (Number.isFinite(audio.currentTime) ? audio.currentTime : 0);
  const chapterAt = (time) =>
    chapters.find(
      (chapter) => time >= Number(chapter.start) && time < Number(chapter.end),
    );
  const syncPlayIcons = () => {
    const paused = audio.paused;
    article.classList.toggle("is-playing", !paused);
    if (paused === lastPaused) return;
    lastPaused = paused;
    toggleButtons.forEach((button) => {
      button.innerHTML = paused ? PLAY_ICON : PAUSE_ICON;
      button.setAttribute("aria-label", paused ? "Play" : "Pause");
      button.setAttribute("title", paused ? "Play" : "Pause");
    });
  };
  const updateChapterRows = (time, chapterIndex) => {
    chapterRows.forEach((row, index) => {
      const start = Number(row.dataset.start || 0);
      const end = Number(row.dataset.end || 0);
      const current = index === chapterIndex;
      const complete = !current && time >= end - 0.25;
      row.classList.toggle("is-current", current);
      row.classList.toggle("is-complete", complete);
      row.setAttribute("aria-current", current ? "true" : "false");
      const statusBadge = row.querySelector(".audiobook-chapter-status");
      if (statusBadge) {
        statusBadge.classList.toggle("is-current", current);
        statusBadge.classList.toggle("is-complete", complete);
        statusBadge.textContent = current
          ? audio.paused
            ? String(index + 1)
            : "❚❚"
          : complete
            ? "✓"
            : String(index + 1);
      }
      const nowBadge = row.querySelector(".audiobook-chapter-now");
      if (nowBadge) nowBadge.hidden = !current;
      const progress = row.querySelector(".audiobook-chapter-progress");
      if (progress) {
        const percent =
          current && end > start
            ? Math.max(
                0,
                Math.min(100, Math.round(((time - start) / (end - start)) * 100)),
              )
            : 0;
        progress.textContent = percent > 0 && percent < 100 ? `• ${percent}%` : "";
      }
    });
  };
  const update = () => {
    const time = absoluteTime();
    if (duration <= 0 && Number.isFinite(audio.duration) && audio.duration > 0) {
      duration = trackStart(trackIndex) + audio.duration;
    }
    const maximum = Math.max(0, duration);
    seek.max = String(maximum);
    seek.value = String(Math.max(0, Math.min(time, maximum)));
    const filling =
      maximum > 0 ? ((Math.min(time, maximum) / maximum) * 100).toFixed(2) : "0";
    seek.style.setProperty("--fill-pct", `${filling}%`);
    currentTime.textContent = formatTime(time);
    totalTime.textContent = formatTime(duration);
    remainingTime.textContent = `-${formatTime(Math.max(0, duration - time))}`;
    const chapter = chapterAt(time);
    const chapterIndex = chapter
      ? chapters.indexOf(chapter)
      : chapters.length && time >= duration
        ? chapters.length - 1
        : 0;
    currentTitle.textContent = chapter
      ? chapter.title
      : (tracks[trackIndex] && tracks[trackIndex].title) || book.title || "Audiobook";
    positionLabel.textContent = chapters.length
      ? `Chapter ${chapterIndex + 1}`
      : `Track ${trackIndex + 1} of ${tracks.length}`;
    badgeLabel.textContent = chapters.length
      ? `Ch. ${chapterIndex + 1} of ${chapters.length}`
      : `Track ${trackIndex + 1} of ${tracks.length}`;
    if (chapterSelect) chapterSelect.value = String(chapter ? chapterIndex : 0);
    previousChapter.disabled =
      !chapters.length || (chapter && chapterIndex === 0 && time < chapter.start + 3);
    nextChapter.disabled = !chapters.length || !chapter || chapterIndex === chapters.length - 1;
    if (progressPill && duration > 0) {
      const percent = Math.min(99, Math.round((time / duration) * 100));
      const left = Math.max(0, duration - time);
      progressPill.textContent = `${percent}% · ${Math.floor(left / 3600)}h ${Math.floor(
        (left % 3600) / 60,
      )}m left`;
    }
    updateChapterRows(time, chapterIndex);
    syncPlayIcons();
  };
  const setTrack = (index, autoplay) => {
    trackIndex = Math.max(0, Math.min(index, tracks.length - 1));
    audio.src = tracks[trackIndex].url;
    audio.load();
    if (autoplay)
      audio.play().catch((error) => {
        statusLine.textContent =
          error && error.message ? error.message : "Playback could not start.";
      });
    update();
  };
  const seekTo = (target) => {
    const wanted = Math.max(0, Math.min(duration || Number(seek.max) || 0, Number(target) || 0));
    let remaining = wanted;
    for (let index = 0; index < tracks.length; index += 1) {
      const trackDuration = durations[index];
      if (remaining < trackDuration || index === tracks.length - 1 || trackDuration <= 0) {
        if (index !== trackIndex) setTrack(index, false);
        pendingSeek = remaining;
        if (audio.readyState >= 1) {
          audio.currentTime = Math.min(remaining, audio.duration || remaining);
          pendingSeek = null;
        } else {
          audio.addEventListener(
            "loadedmetadata",
            () => {
              if (pendingSeek !== null) {
                audio.currentTime = Math.min(pendingSeek, audio.duration || pendingSeek);
                pendingSeek = null;
              }
            },
            { once: true },
          );
        }
        update();
        return;
      }
      remaining -= trackDuration;
    }
  };
  const sendProgress = (watched) => {
    const positionMs = Math.round(Math.min(absoluteTime(), duration || absoluteTime()) * 1000);
    fetch("/web/progress", {
      method: "POST",
      headers: { "content-type": "application/json" },
      keepalive: true,
      body: JSON.stringify({
        id: mid,
        position_ms: watched ? 0 : positionMs,
        duration_ms: duration > 0 ? Math.round(duration * 1000) : null,
        watched,
      }),
    }).catch(() => {});
    lastSave = Date.now();
  };
  const save = (watched) => {
    if (watched || audio.paused) {
      clearTimeout(saveTimer);
      saveTimer = null;
      sendProgress(watched);
      return;
    }
    if (saveTimer !== null) return;
    const delay = Math.max(0, 5000 - (Date.now() - lastSave));
    saveTimer = setTimeout(() => {
      saveTimer = null;
      if (!audio.paused) sendProgress(false);
    }, delay);
  };
  const flushProgress = () => {
    if (pageClosing || !hasStarted) return;
    pageClosing = true;
    sendProgress(false);
  };
  const onPageHide = () => flushProgress();
  const onVisibilityChange = () => {
    if (document.visibilityState === "hidden") flushProgress();
    else pageClosing = false;
  };
  window.addEventListener("pagehide", onPageHide);
  document.addEventListener("visibilitychange", onVisibilityChange);
  const togglePlayback = () => {
    if (!audio.paused) {
      audio.pause();
      return;
    }
    statusLine.textContent = "";
    audio.play().catch((error) => {
      statusLine.textContent =
        error && error.message ? error.message : "Playback could not start.";
    });
  };
  const moveChapter = (step) => {
    const time = absoluteTime();
    const index = chapters.findIndex(
      (chapter) => time >= chapter.start && time < chapter.end,
    );
    if (chapters.length === 0) return;
    const target =
      chapters[Math.max(0, Math.min(chapters.length - 1, (index < 0 ? 0 : index) + step))];
    if (target) seekTo(Number(target.start));
  };
  const syncVolume = () => {
    const value = audio.muted ? 0 : audio.volume;
    volume.value = String(value);
    volume.style.setProperty("--vol-pct", `${value * 100}%`);
  };
  const renderBookmarks = () => {
    const countPill = document.getElementById("bookmark-count-pill");
    if (countPill) countPill.textContent = String(bookmarks.length);
    bookmarkList.replaceChildren();
    if (!bookmarks.length) {
      const empty = el(
        "div",
        "audiobook-empty",
        "audiobook-bookmark-empty",
      );
      empty.textContent =
        'No bookmarks yet. Click "Bookmark" in the player to save a timestamp.';
      bookmarkList.append(empty);
      return;
    }
    bookmarks.forEach((bookmark, index) => {
      const row = el("div", "audiobook-bookmark-row", `audiobook-bookmark-${mid}-${index}`);
      const jump = el(
        "button",
        "audiobook-bookmark-main",
        `audiobook-bookmark-jump-${mid}-${index}`,
      );
      jump.type = "button";
      const timeBadge = el("span", "audiobook-bookmark-time tabular-nums");
      timeBadge.textContent = formatTime(bookmark.time);
      const note = el("span", "audiobook-bookmark-note");
      note.textContent = bookmark.title || "";
      jump.append(timeBadge, note);
      jump.addEventListener("click", () => {
        seekTo(Number(bookmark.time));
        togglePlayback();
      });
      const remove = el(
        "button",
        "audiobook-bookmark-remove",
        `audiobook-bookmark-remove-${mid}-${index}`,
      );
      remove.type = "button";
      remove.setAttribute("aria-label", "Remove bookmark");
      remove.textContent = "Remove";
      remove.addEventListener("click", async () => {
        try {
          const response = await fetch("/api/web/audiobook-bookmark/delete", {
            method: "POST",
            headers: { "content-type": "application/json" },
            cache: "no-store",
            body: JSON.stringify({ id: mid, time: bookmark.time, title: bookmark.title || "" }),
          });
          if (!response.ok && response.status !== 404) {
            throw new Error(`HTTP ${response.status}`);
          }
          bookmarks.splice(index, 1);
          renderBookmarks();
        } catch (_) {
          statusLine.textContent = "Could not remove that bookmark. Try again.";
        }
      });
      row.append(jump, remove);
      bookmarkList.append(row);
    });
  };
  const switchTab = (tab) => {
    tabs.querySelectorAll("[data-audiobook-tab]").forEach((button) => {
      const active = button.dataset.audiobookTab === tab;
      button.classList.toggle("is-active", active);
      button.setAttribute("aria-selected", active ? "true" : "false");
      const panel = tabs.querySelector(`#panel-${button.dataset.audiobookTab}`);
      if (panel) panel.hidden = !active;
    });
    filterBox.hidden = tab !== "chapters";
    if (tab === "chapters") applyChapterFilter(filterInput.value || "");
  };
  const applyChapterFilter = (value) => {
    const query = String(value || "").trim().toLowerCase();
    let visible = 0;
    chapterRows.forEach((row) => {
      const matches = !query || (row.textContent || "").toLowerCase().includes(query);
      row.hidden = !matches;
      if (matches) visible += 1;
    });
    filterEmpty.hidden = visible !== 0;
  };

  seek.addEventListener("input", () => seekTo(seek.value));
  toggleButtons.forEach((button) => button.addEventListener("click", togglePlayback));
  skipBack.addEventListener("click", () => seekTo(absoluteTime() - 15));
  skipForward.addEventListener("click", () => seekTo(absoluteTime() + 30));
  previousChapter.addEventListener("click", () => moveChapter(-1));
  nextChapter.addEventListener("click", () => moveChapter(1));
  chapterRows.forEach((row) =>
    row.addEventListener("click", () => seekTo(Number(row.dataset.start || 0))),
  );
  chapterSelect.addEventListener("change", (event) => {
    const option = event.target.selectedOptions[0];
    if (option) seekTo(Number(option.dataset.audiobookSeek || 0));
  });
  speed.addEventListener("change", (event) => {
    audio.playbackRate = Number(event.target.value) || 1;
  });
  volume.addEventListener("input", (event) => {
    audio.volume = Math.max(0, Math.min(1, Number(event.target.value)));
    audio.muted = audio.volume === 0;
    event.target.style.setProperty("--vol-pct", `${audio.volume * 100}%`);
  });
  muteButton.addEventListener("click", () => {
    audio.muted = !audio.muted;
    syncVolume();
  });
  bookmarkButton.addEventListener("click", async () => {
    const chapter = chapterAt(absoluteTime());
    const title =
      chapter?.title || tracks[trackIndex]?.title || book.title || "Audiobook";
    const time = absoluteTime();
    try {
      const response = await fetch("/api/web/audiobook-bookmark", {
        method: "POST",
        headers: { "content-type": "application/json" },
        cache: "no-store",
        body: JSON.stringify({ id: mid, time, title }),
      });
      if (!response.ok) throw new Error(`HTTP ${response.status}`);
      const bookmark = await response.json();
      // The server upserts by timestamp: replace an existing bookmark at the
      // same time, otherwise prepend the new one (newest first).
      const existing = bookmarks.findIndex((entry) => entry.time === bookmark.time);
      if (existing >= 0) bookmarks[existing] = bookmark;
      else bookmarks.unshift(bookmark);
      renderBookmarks();
      statusLine.textContent = "";
    } catch (_) {
      statusLine.textContent = "Could not save that bookmark. Try again.";
    }
  });
  tabs.querySelectorAll("[data-audiobook-tab]").forEach((button) =>
    button.addEventListener("click", () => switchTab(button.dataset.audiobookTab)),
  );
  filterInput.addEventListener("input", (event) => applyChapterFilter(event.target.value));
  finishedButton.addEventListener("click", () => {
    const next = finishedButton.getAttribute("aria-pressed") !== "true";
    finishedButton.setAttribute("aria-pressed", next ? "true" : "false");
    const label = finishedButton.querySelector("#audiobook-label-finished");
    if (label) label.textContent = next ? "Finished ✓" : "Mark finished";
    if (next && progressPill) progressPill.textContent = "100% finished";
    sendProgress(next);
    if (!next) update();
  });
  favoriteButton.addEventListener("click", () => {
    const next = favoriteButton.getAttribute("aria-pressed") !== "true";
    favoriteButton.setAttribute("aria-pressed", next ? "true" : "false");
    const label = favoriteButton.querySelector("#audiobook-label-favorite");
    if (label) label.textContent = next ? "Favorited" : "Favorite";
  });
  audio.addEventListener("loadedmetadata", () => {
    if (pendingSeek !== null) {
      audio.currentTime = Math.min(pendingSeek, audio.duration || pendingSeek);
      pendingSeek = null;
    }
    if (!resumed && Number(book.position || 0) > 2) {
      resumed = true;
      seekTo(Number(book.position));
    }
    update();
  });
  audio.addEventListener("timeupdate", () => {
    update();
    if (!audio.paused) save(false);
  });
  audio.addEventListener("play", () => {
    hasStarted = true;
    update();
  });
  audio.addEventListener("pause", () => {
    update();
    if (hasStarted && !pageClosing) save(false);
  });
  audio.addEventListener("error", () => {
    statusLine.textContent =
      "This audio file could not be played. Try another track or check the server log.";
  });
  audio.addEventListener("ended", () => {
    if (trackIndex + 1 < tracks.length) {
      setTrack(trackIndex + 1, true);
      return;
    }
    save(true);
    update();
  });
  syncVolume();
  renderBookmarks();
  update();

  // The cleanup slot releases the document-level listeners and the progress
  // timer on the next navigation (@rules.harbinger.spa).
  window.__harbingerViewCleanup = () => {
    window.removeEventListener("pagehide", onPageHide);
    document.removeEventListener("visibilitychange", onVisibilityChange);
    if (saveTimer) clearTimeout(saveTimer);
    saveTimer = null;
  };
}

// Item view: the router resolves a bare `/?id=` URL through /api/web/item,
// which redirects here for audiobook items; the redirect target picks this
// renderer. No probe, and no 404 when the item is another kind.
window.__harbingerRegisterItemView(
  "/api/web/audiobook",
  async (json, url, root) => {
    if (json.preparing) {
      preparingAttempts += 1;
      root.replaceChildren();
      const layout = el("div", "standard-layout", "audiobook-preparing");
      const note = el("p", "note", "audiobook-preparing-note");
      note.textContent =
        preparingAttempts > PREPARING_RETRY_LIMIT
          ? "This library's catalog is still being prepared. Reload the page to check again."
          : "Preparing this library's catalog. This page will refresh automatically.";
      layout.append(note);
      root.append(layout);
      if (preparingAttempts <= PREPARING_RETRY_LIMIT) {
        preparingTimer = setTimeout(() => window.__mplexRefresh?.(), PREPARING_RETRY_MS);
      }
      window.__harbingerViewCleanup = () => {
        if (preparingTimer) clearTimeout(preparingTimer);
        preparingTimer = null;
      };
      return;
    }
    preparingAttempts = 0;
    renderAudiobook(json, url, root);
  },
);