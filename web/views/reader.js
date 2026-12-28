// Book reader — rendered client-side from GET /api/web/read (metadata) plus
// GET /api/web/read/:library/:item/chapter/:index (one chapter at a time).
//
// The reader is a paginated, full-screen surface: the book's chapters are laid
// out in CSS columns and stepped page-by-page, with the reading position saved
// as a character locator so it survives font/size changes and reloads. This is
// a 1:1 port of the retired server-rendered reader script (src/books/api.rs):
// the CSS-column pagination, the arrow/key page stepping, the chapter picker,
// the font family/size/line/paragraph settings, the bookmark dialog, and the
// progress locator all behave exactly as they did on the server page. The only
// change is the data source — chapter content and state arrive as JSON, not
// embedded in the HTML document (@rules.harbinger.spa).
//
// Chapter content is lazy: the metadata endpoint carries the table of contents
// and the resolved locator, and this view fetches just the requested chapter.
// A cold catalog answers `{"preparing":true}`; the note and the bounded retry
// mirror the audiobook view's warming mechanism
// (@rules.harbinger.interactive_priority).

import { bindCardActions, infoIconSvg } from "./cards.js";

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

// The server's READER_FONTS table, mirrored so the client renders the same font
// grid: [data-font-key, label, css font-family]. The sample line and the
// per-choice preview font come from the same strings the server emitted.
const READER_FONTS = [
  ["bookerly", "Bookerly", "'Bookerly', 'Literata', Georgia, serif"],
  ["literata", "Literata", "'Literata', Georgia, serif"],
  ["georgia", "Georgia", "Georgia, 'Times New Roman', serif"],
  [
    "palatino",
    "Palatino",
    "'Palatino Linotype', 'Book Antiqua', Palatino, 'URW Palladio L', serif",
  ],
  [
    "baskerville",
    "Baskerville",
    "Baskerville, 'Libre Baskerville', Georgia, serif",
  ],
  [
    "iowan",
    "Iowan Old Style",
    "'Iowan Old Style', 'Palatino Linotype', Palatino, Georgia, serif",
  ],
  [
    "charter",
    "Charter",
    "Charter, 'Bitstream Charter', 'Sitka Text', Georgia, serif",
  ],
  ["hoefler", "Hoefler Text", "'Hoefler Text', Baskerville, Georgia, serif"],
  [
    "garamond",
    "Garamond",
    "Garamond, 'EB Garamond', 'Cormorant Garamond', Georgia, serif",
  ],
  ["times", "Times New Roman", "'Times New Roman', Times, serif"],
  [
    "system",
    "System UI",
    "system-ui, -apple-system, 'Segoe UI', Roboto, sans-serif",
  ],
  ["helvetica", "Helvetica", "'Helvetica Neue', Helvetica, Arial, sans-serif"],
  ["arial", "Arial", "Arial, 'Helvetica Neue', Helvetica, sans-serif"],
  ["verdana", "Verdana", "Verdana, Geneva, sans-serif"],
  ["trebuchet", "Trebuchet MS", "'Trebuchet MS', Tahoma, sans-serif"],
  ["segoe", "Segoe UI", "'Segoe UI', Tahoma, Geneva, sans-serif"],
  ["calibri", "Calibri", "Calibri, Candara, 'Segoe UI', sans-serif"],
];

const BOOKMARK_SVG =
  '<svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><path d="M6 3h12v18l-6-4-6 4z"/></svg>';

// The reader's full-screen error state (an unreadable format or a chapter that
// could not be opened). Mirrors the server page's plain-text error body.
function renderReaderMessage(root, message) {
  root.replaceChildren();
  root.classList.remove("reader-page");
  const layout = el("div", "standard-layout", "reader-error");
  const note = el("p", "note", "reader-error-note");
  note.textContent = message;
  layout.append(note);
  root.append(layout);
  window.__harbingerViewCleanup = () => {};
}

function renderReader(json, url, root, chapterJson) {
  const itemId = json.id || "";
  const locator = json.locator || {};
  const chapters = Array.isArray(json.chapters) ? json.chapters : [];
  const chapterCount = Math.max(1, Number(json.chapterCount) || chapters.length || 1);
  // app.js bumps this on every navigation; reading (not incrementing) it lets a
  // stale view's deferred save() or keydown handler bail out once the user has
  // moved on (@rules.harbinger.spa cleanup contract).
  const generation = Number(window.__mplexBookGeneration) || 0;

  root.replaceChildren();
  bindCardActions();
  // The app shell root (#app, a <main>) becomes the reader page itself: the
  // shell chrome hides in reader-mode and this element fills the viewport as a
  // flex column (updateChrome keys body.reader-mode off this class).
  root.classList.add("reader-page");

  // ── Header bar ────────────────────────────────────────────────────────────
  const bar = el("header", "reader-bar");
  const barInfo = el("div", "reader-bar-info");
  const back = el("a", "reader-back");
  back.href = json.overviewHref || "/";
  back.setAttribute("aria-label", "Back to book overview");
  back.title = "Back to book overview";
  back.textContent = "←";
  const heading = el("div", "reader-heading");
  const title = el("strong");
  title.textContent = json.title || "";
  const byline = el("span");
  const author = json.author || "";
  const chapterTitle =
    chapters[locator.chapter]?.title || `Chapter ${Number(locator.chapter || 0) + 1}`;
  const percent = Number(locator.percent) || 0;
  byline.textContent =
    `${author}${author ? " · " : ""}${chapterTitle} · ${Math.round(percent * 100)}%`;
  heading.append(title, byline);
  barInfo.append(back, heading);

  const controls = el("div", "reader-controls");
  const pageLabel = el("span", "reader-page-label");
  pageLabel.setAttribute("data-page-label", "");
  pageLabel.textContent = "1 / 1";
  const chaptersButton = el("button", "reader-icon-button");
  chaptersButton.type = "button";
  chaptersButton.setAttribute("data-reader-chapters", "");
  chaptersButton.setAttribute("aria-label", "Choose chapter");
  chaptersButton.title = "Choose chapter";
  const chaptersGlyph = el("span");
  chaptersGlyph.setAttribute("aria-hidden", "true");
  chaptersGlyph.textContent = "☰";
  chaptersButton.append(chaptersGlyph);
  const fontButton = el("button", "reader-icon-button");
  fontButton.type = "button";
  fontButton.setAttribute("data-reader-font", "");
  fontButton.setAttribute("aria-label", "Reading settings");
  fontButton.title = "Reading settings";
  const fontGlyph = el("span", "reader-aa");
  fontGlyph.setAttribute("aria-hidden", "true");
  fontGlyph.textContent = "Aa";
  fontButton.append(fontGlyph);
  const bookmarksButton = el("button", "reader-icon-button");
  bookmarksButton.type = "button";
  bookmarksButton.setAttribute("data-reader-bookmarks", "");
  bookmarksButton.setAttribute("aria-label", "Bookmarks");
  bookmarksButton.title = "Bookmarks";
  bookmarksButton.innerHTML = BOOKMARK_SVG;
  const infoButton = el("button", "reader-icon-button", "reader-info-button");
  infoButton.type = "button";
  infoButton.dataset.mediaInfo = "";
  infoButton.dataset.itemId = itemId;
  infoButton.dataset.infoUrl = `/web/info?id=${encodeURIComponent(itemId)}`;
  infoButton.setAttribute("aria-label", "Book information (I)");
  infoButton.setAttribute("aria-controls", "media-info-panel");
  infoButton.setAttribute("aria-pressed", "false");
  infoButton.title = "Book information (I)";
  infoButton.innerHTML = infoIconSvg(16);
  const finished = Boolean(locator.finished);
  const readToggle = el("button", "reader-icon-button");
  readToggle.type = "button";
  readToggle.setAttribute("data-book-read-toggle", "");
  const readAction = finished ? "Mark as unread" : "Mark as read";
  readToggle.setAttribute("aria-label", readAction);
  readToggle.title = readAction;
  const readGlyph = el("span");
  readGlyph.setAttribute("aria-hidden", "true");
  readGlyph.textContent = finished ? "↺" : "✓";
  readToggle.append(readGlyph);
  controls.append(pageLabel, chaptersButton, fontButton, bookmarksButton, infoButton, readToggle);
  bar.append(barInfo, controls);

  // ── Progress meter ────────────────────────────────────────────────────────
  const meter = el("div", "reader-meter");
  meter.setAttribute("role", "progressbar");
  meter.setAttribute("aria-label", "Reading progress");
  meter.setAttribute("aria-valuemin", "0");
  meter.setAttribute("aria-valuemax", "100");
  const meterFill = el("span");
  meter.append(meterFill);

  // ── Page arrows ───────────────────────────────────────────────────────────
  const prevChapter = json.prevChapterHref || "";
  const nextChapter = json.nextChapterHref || "";
  const prevArrow = el("button", "reader-arrow reader-arrow-left");
  prevArrow.type = "button";
  prevArrow.setAttribute("data-reader-prev", "");
  prevArrow.setAttribute("aria-label", "Previous page");
  prevArrow.title = "Previous page";
  prevArrow.textContent = "‹";
  const nextArrow = el("button", "reader-arrow reader-arrow-right");
  nextArrow.type = "button";
  nextArrow.setAttribute("data-reader-next", "");
  nextArrow.setAttribute("aria-label", "Next page");
  nextArrow.title = "Next page";
  nextArrow.textContent = "›";

  // ── Reading frame ─────────────────────────────────────────────────────────
  const frame = el("div", "reader-frame");
  const viewport = el("div", "reader-viewport");
  viewport.setAttribute("data-reader-viewport", "");
  const content = el("article", "book-content");
  content.setAttribute("data-reader-content", "");
  // Chapter content is sanitized server-side; it is the one documented HTML
  // field a view injects (@rules.harbinger.spa renderer contract).
  content.innerHTML = chapterJson.html || "";
  viewport.append(content);
  frame.append(viewport);

  root.append(bar, meter, prevArrow, frame, nextArrow);

  // ── Dialogs ───────────────────────────────────────────────────────────────
  const fontDialog = el("dialog", "reader-dialog");
  fontDialog.id = "reader-font-dialog";
  fontDialog.setAttribute("aria-labelledby", "reader-font-heading");
  const fontClose = el("button", "reader-dialog-close");
  fontClose.type = "button";
  fontClose.setAttribute("aria-label", "Close reading settings");
  fontClose.title = "Close";
  fontClose.textContent = "×";
  const fontHeading = el("h2");
  fontHeading.id = "reader-font-heading";
  fontHeading.textContent = "Reading settings";
  const fontLabel = el("p", "reader-dialog-label");
  fontLabel.textContent = "Font";
  const fontGrid = el("div", "font-grid");
  const fontChoices = READER_FONTS.map(([key, label, family]) => {
    const choice = el("button", "font-choice");
    choice.type = "button";
    choice.dataset.fontKey = key;
    choice.dataset.fontCss = family;
    choice.style.fontFamily = family;
    const name = el("span", "font-choice-name");
    name.textContent = label;
    const sample = el("span", "font-choice-sample");
    sample.textContent = "The quick brown fox";
    choice.append(name, sample);
    fontGrid.append(choice);
    return choice;
  });
  const sizeLabel = el("p", "reader-dialog-label");
  sizeLabel.textContent = "Text size";
  const sizeControls = el("div", "reader-size-controls");
  const sizeSmaller = el("button", "reader-icon-button");
  sizeSmaller.type = "button";
  sizeSmaller.setAttribute("data-book-font-smaller", "");
  sizeSmaller.setAttribute("aria-label", "Decrease text size");
  sizeSmaller.title = "Decrease text size";
  sizeSmaller.textContent = "A−";
  const sizeValue = el("span");
  sizeValue.setAttribute("data-font-size-value", "");
  sizeValue.textContent = "18 px";
  const sizeLarger = el("button", "reader-icon-button");
  sizeLarger.type = "button";
  sizeLarger.setAttribute("data-book-font-larger", "");
  sizeLarger.setAttribute("aria-label", "Increase text size");
  sizeLarger.title = "Increase text size";
  sizeLarger.textContent = "A+";
  sizeControls.append(sizeSmaller, sizeValue, sizeLarger);
  const lineLabel = el("p", "reader-dialog-label");
  lineLabel.textContent = "Line spacing";
  const lineControls = el("div", "reader-size-controls");
  lineControls.setAttribute("role", "group");
  lineControls.setAttribute("aria-label", "Line spacing");
  const lineSmaller = el("button", "reader-icon-button");
  lineSmaller.type = "button";
  lineSmaller.setAttribute("data-book-line-height-smaller", "");
  lineSmaller.setAttribute("aria-label", "Decrease line spacing");
  lineSmaller.title = "Decrease line spacing";
  lineSmaller.textContent = "−";
  const lineValue = el("span");
  lineValue.setAttribute("data-line-height-value", "");
  lineValue.setAttribute("aria-live", "polite");
  lineValue.textContent = "1.75";
  const lineLarger = el("button", "reader-icon-button");
  lineLarger.type = "button";
  lineLarger.setAttribute("data-book-line-height-larger", "");
  lineLarger.setAttribute("aria-label", "Increase line spacing");
  lineLarger.title = "Increase line spacing";
  lineLarger.textContent = "+";
  lineControls.append(lineSmaller, lineValue, lineLarger);
  const paraLabel = el("p", "reader-dialog-label");
  paraLabel.textContent = "Paragraph spacing";
  const paraControls = el("div", "reader-size-controls");
  paraControls.setAttribute("role", "group");
  paraControls.setAttribute("aria-label", "Paragraph spacing");
  const paraSmaller = el("button", "reader-icon-button");
  paraSmaller.type = "button";
  paraSmaller.setAttribute("data-book-paragraph-spacing-smaller", "");
  paraSmaller.setAttribute("aria-label", "Decrease paragraph spacing");
  paraSmaller.title = "Decrease paragraph spacing";
  paraSmaller.textContent = "−";
  const paraValue = el("span");
  paraValue.setAttribute("data-paragraph-spacing-value", "");
  paraValue.setAttribute("aria-live", "polite");
  paraValue.textContent = "1.00 em";
  const paraLarger = el("button", "reader-icon-button");
  paraLarger.type = "button";
  paraLarger.setAttribute("data-book-paragraph-spacing-larger", "");
  paraLarger.setAttribute("aria-label", "Increase paragraph spacing");
  paraLarger.title = "Increase paragraph spacing";
  paraLarger.textContent = "+";
  paraControls.append(paraSmaller, paraValue, paraLarger);
  const fontActions = el("form", "reader-dialog-actions");
  fontActions.method = "dialog";
  const fontDone = el("button");
  fontDone.type = "submit";
  fontDone.textContent = "Done";
  fontActions.append(fontDone);
  fontDialog.append(
    fontClose,
    fontHeading,
    fontLabel,
    fontGrid,
    sizeLabel,
    sizeControls,
    lineLabel,
    lineControls,
    paraLabel,
    paraControls,
    fontActions,
  );

  const chapterDialog = el("dialog", "reader-dialog");
  chapterDialog.id = "reader-chapter-dialog";
  chapterDialog.setAttribute("aria-labelledby", "reader-chapter-heading");
  const chapterClose = el("button", "reader-dialog-close");
  chapterClose.type = "button";
  chapterClose.setAttribute("aria-label", "Close chapter list");
  chapterClose.title = "Close";
  chapterClose.textContent = "×";
  const chapterHeading = el("h2");
  chapterHeading.id = "reader-chapter-heading";
  chapterHeading.textContent = "Chapters";
  const chapterList = el("div", "chapter-list");
  chapters.forEach((chapter, index) => {
    const link = el("a", "chapter-link");
    link.href = chapter.href || `/?id=${encodeURIComponent(itemId)}&chapter=${index}`;
    if (index === Number(locator.chapter)) {
      link.classList.add("is-current");
      link.setAttribute("aria-current", "page");
    }
    const number = el("span", "chapter-number");
    number.textContent = String(index + 1);
    const label = el("span");
    label.textContent = chapter.title || "";
    link.append(number, label);
    chapterList.append(link);
  });
  chapterDialog.append(chapterClose, chapterHeading, chapterList);

  const bookmarkDialog = el("dialog", "reader-dialog");
  bookmarkDialog.id = "reader-bookmark-dialog";
  bookmarkDialog.setAttribute("aria-labelledby", "reader-bookmark-heading");
  const bookmarkClose = el("button", "reader-dialog-close");
  bookmarkClose.type = "button";
  bookmarkClose.setAttribute("aria-label", "Close bookmarks");
  bookmarkClose.title = "Close";
  bookmarkClose.textContent = "×";
  const bookmarkHeading = el("h2");
  bookmarkHeading.id = "reader-bookmark-heading";
  const bookmarks = Array.isArray(json.bookmarks) ? json.bookmarks : [];
  bookmarkHeading.textContent = `Bookmarks (${bookmarks.length})`;
  const addBookmarkRow = el("p");
  const addBookmark = el("button", "button-secondary reader-add-bookmark");
  addBookmark.type = "button";
  addBookmark.setAttribute("data-book-bookmark-add", "");
  addBookmark.textContent = "Add bookmark at this page";
  addBookmarkRow.append(addBookmark);
  const bookmarkListHost = el("div");
  const renderBookmarkList = () => {
    bookmarkListHost.replaceChildren();
    if (bookmarks.length === 0) {
      const note = el("p", "note");
      note.textContent = "No bookmarks yet. Use Bookmark to save your place.";
      bookmarkListHost.append(note);
      return;
    }
    const list = el("ul", "bookmark-list");
    bookmarks.forEach((bookmark) => {
      const item = el("li");
      const link = el("a");
      link.href = bookmark.href || "#";
      link.textContent = `${bookmark.label || "Chapter"} · ${Math.round(bookmark.percent || 0)}%`;
      const remove = el("button", "button-quiet");
      remove.type = "button";
      remove.dataset.bookBookmarkDelete = bookmark.id || "";
      remove.setAttribute("aria-label", "Delete bookmark");
      remove.title = "Delete bookmark";
      remove.textContent = "✕";
      item.append(link, document.createTextNode(" "), remove);
      list.append(item);
    });
    bookmarkListHost.append(list);
  };
  renderBookmarkList();
  bookmarkDialog.append(
    bookmarkClose,
    bookmarkHeading,
    addBookmarkRow,
    bookmarkListHost,
  );

  root.append(fontDialog, chapterDialog, bookmarkDialog);

  // ── Pagination + interaction (1:1 port of the retired server script) ──────
  const gap = Math.max(0, parseFloat(getComputedStyle(content).columnGap) || 48);
  let pageStep = 1;
  let pageCount = 1;
  let page = 0;
  const chapter = Number(locator.chapter) || 0;
  const chaptersTotal = chapterCount;

  const navigate = (href) => {
    if (!href) return;
    if (window.__mplexNavigate) window.__mplexNavigate(href);
    else window.location.assign(href);
  };
  const layout = () => {
    viewport.scrollLeft = 0;
    const width = Math.max(1, content.clientWidth);
    content.style.columnWidth = width + "px";
    pageStep = width + gap;
    pageCount = Math.max(1, Math.round((content.scrollWidth + gap) / pageStep));
  };
  const pageRatio = () => (pageCount > 1 ? page / (pageCount - 1) : 1);
  const globalPercent = () =>
    Math.min(1, Math.max(0, (chapter + pageRatio()) / chaptersTotal));
  const updateStatus = () => {
    pageLabel.textContent = page + 1 + " / " + pageCount;
    meter.setAttribute("aria-valuenow", String(Math.round(globalPercent() * 100)));
    meterFill.style.width = (globalPercent() * 100).toFixed(2) + "%";
    prevArrow.disabled = page === 0 && !prevChapter;
    nextArrow.disabled = page === pageCount - 1 && !nextChapter;
  };
  const charOffsetAtPoint = () => {
    const rect = viewport.getBoundingClientRect();
    const x = rect.left + Math.min(rect.width / 2, 80);
    const y = rect.top + Math.min(rect.height / 2, 48);
    let position = null;
    if (document.caretPositionFromPoint) {
      const found = document.caretPositionFromPoint(x, y);
      if (found) position = { node: found.offsetNode, offset: found.offset };
    } else if (document.caretRangeFromPoint) {
      const range = document.caretRangeFromPoint(x, y);
      if (range) position = { node: range.startContainer, offset: range.startOffset };
    }
    if (!position) return 0;
    let node = position.node;
    if (node.nodeType !== Node.TEXT_NODE) {
      const first = document.createTreeWalker(node, NodeFilter.SHOW_TEXT).nextNode();
      if (!first) return 0;
      node = first;
      position.offset = 0;
    }
    if (!content.contains(node)) return 0;
    let total = 0;
    const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const current = walker.currentNode;
      if (current === node)
        return total + Math.min(position.offset, current.nodeValue.length);
      total += current.nodeValue.length;
    }
    return 0;
  };
  const pageForCharOffset = (target) => {
    if (target <= 0) return 0;
    let total = 0;
    const walker = document.createTreeWalker(content, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const node = walker.currentNode;
      const length = node.nodeValue.length;
      if (total + length >= target) {
        const local = Math.max(0, Math.min(length, target - total));
        try {
          const range = document.createRange();
          range.setStart(node, local);
          range.setEnd(node, Math.min(length, local + 1));
          const textRect = range.getBoundingClientRect();
          const contentRect = content.getBoundingClientRect();
          return Math.min(
            pageCount - 1,
            Math.max(0, Math.round((textRect.left - contentRect.left) / pageStep)),
          );
        } catch (_) {
          return 0;
        }
      }
      total += length;
    }
    return pageCount - 1;
  };
  const save = () => {
    if (generation !== (Number(window.__mplexBookGeneration) || 0)) return;
    const body = {
      item_id: itemId,
      chapter,
      char_offset: charOffsetAtPoint(),
      offset: pageRatio(),
      percent: globalPercent(),
    };
    fetch("/web/book-progress", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
      keepalive: true,
    }).catch(() => {});
  };
  const showPage = (target, persist) => {
    page = Math.min(pageCount - 1, Math.max(0, Math.round(target)));
    viewport.scrollLeft = page * pageStep;
    updateStatus();
    if (persist) save();
  };
  const restore = () => {
    const charOffset = Number(locator.charOffset) || 0;
    const ratio = Number(locator.offset) || 0;
    if (locator.openLast) return pageCount - 1;
    if (charOffset > 0) {
      const target = pageForCharOffset(charOffset);
      if (target > 0 || ratio <= 0) return target;
    }
    if (ratio > 0) return Math.round(ratio * (pageCount - 1));
    return 0;
  };
  const repaginate = (charOffset) => {
    layout();
    showPage(charOffset > 0 ? pageForCharOffset(charOffset) : page, false);
    save();
  };
  const nextPage = () => {
    if (page + 1 < pageCount) {
      showPage(page + 1, true);
    } else if (nextChapter) {
      save();
      navigate(nextChapter);
    }
  };
  const prevPage = () => {
    if (page > 0) {
      showPage(page - 1, true);
    } else if (prevChapter) {
      save();
      navigate(prevChapter + (prevChapter.includes("?") ? "&" : "?") + "last=true");
    }
  };

  layout();
  showPage(restore(), false);
  requestAnimationFrame(() => {
    layout();
    showPage(restore(), false);
  });

  // ── Reading settings (font family/size/line/paragraph) ────────────────────
  const fontKey = "harbingerReaderFontSize";
  const familyKey = "harbingerReaderFontFamily";
  const lineHeightKey = "harbingerReaderLineHeight";
  const paragraphSpacingKey = "harbingerReaderParagraphSpacing";
  const storedNumber = (key, fallback) => {
    try {
      const raw = localStorage.getItem(key);
      const value = raw === null ? NaN : Number(raw);
      return Number.isFinite(value) ? value : fallback;
    } catch (_) {
      return fallback;
    }
  };
  const applyFamily = (value) => {
    const chosen = fontChoices.find((choice) => choice.dataset.fontKey === value) || fontChoices[0];
    if (!chosen) return;
    const anchor = charOffsetAtPoint();
    document.documentElement.style.setProperty("--reader-font-family", chosen.dataset.fontCss);
    try {
      localStorage.setItem(familyKey, chosen.dataset.fontKey);
    } catch (_) {}
    fontChoices.forEach((choice) => choice.classList.toggle("is-selected", choice === chosen));
    requestAnimationFrame(() => repaginate(anchor));
  };
  const applyFont = (value) => {
    const anchor = charOffsetAtPoint();
    const size = Math.min(36, Math.max(14, Math.round(value)));
    document.documentElement.style.setProperty("--reader-font-size", size + "px");
    try {
      localStorage.setItem(fontKey, String(size));
    } catch (_) {}
    sizeValue.textContent = size + " px";
    requestAnimationFrame(() => repaginate(anchor));
  };
  const storedFont = () => {
    try {
      return Number(localStorage.getItem(fontKey)) || 18;
    } catch (_) {
      return 18;
    }
  };
  const applyLineHeight = (value) => {
    const anchor = charOffsetAtPoint();
    const lineHeight = Math.min(2.4, Math.max(1.2, Math.round((Number(value) || 1.75) * 10) / 10));
    document.documentElement.style.setProperty("--reader-line-height", String(lineHeight));
    try {
      localStorage.setItem(lineHeightKey, String(lineHeight));
    } catch (_) {}
    lineValue.textContent = lineHeight.toFixed(2).replace(/0$/, "");
    requestAnimationFrame(() => repaginate(anchor));
  };
  const applyParagraphSpacing = (value) => {
    const anchor = charOffsetAtPoint();
    const spacing = Math.min(2, Math.max(0, Math.round((Number(value) || 0) * 4) / 4));
    document.documentElement.style.setProperty(
      "--reader-paragraph-spacing",
      spacing + "em",
    );
    try {
      localStorage.setItem(paragraphSpacingKey, String(spacing));
    } catch (_) {}
    paraValue.textContent = spacing.toFixed(2) + " em";
    requestAnimationFrame(() => repaginate(anchor));
  };
  applyFont(storedFont());
  applyLineHeight(storedNumber(lineHeightKey, 1.75));
  applyParagraphSpacing(storedNumber(paragraphSpacingKey, 1));
  let storedFamily = "bookerly";
  try {
    storedFamily = localStorage.getItem(familyKey) || "bookerly";
  } catch (_) {}
  applyFamily(storedFamily);
  fontChoices.forEach((choice) =>
    choice.addEventListener("click", () => applyFamily(choice.dataset.fontKey)),
  );

  // ── Dialog open/close ─────────────────────────────────────────────────────
  const openDialog = (dialog) => {
    if (!dialog || dialog.open) return;
    dialog.showModal();
  };
  const bindDialog = (dialog) => {
    if (!dialog) return;
    dialog.querySelector(".reader-dialog-close")?.addEventListener("click", () => dialog.close());
    dialog.addEventListener("click", (event) => {
      if (event.target === dialog) dialog.close();
    });
  };
  bindDialog(fontDialog);
  bindDialog(chapterDialog);
  bindDialog(bookmarkDialog);
  fontButton.addEventListener("click", () => openDialog(fontDialog));
  chaptersButton.addEventListener("click", () => openDialog(chapterDialog));
  bookmarksButton.addEventListener("click", () => openDialog(bookmarkDialog));

  // ── Window-level listeners (released on cleanup) ──────────────────────────
  const onResize = () => {
    const anchor = charOffsetAtPoint();
    requestAnimationFrame(() => repaginate(anchor));
  };
  const onPageHide = () => save();
  const onKeyDown = (event) => {
    if (generation !== (Number(window.__mplexBookGeneration) || 0)) return;
    if (event.defaultPrevented || event.altKey || event.ctrlKey || event.metaKey) return;
    const target = event.target;
    if (target && target.closest && target.closest("input,select,textarea")) return;
    if (event.key === "ArrowLeft") {
      event.preventDefault();
      prevPage();
    } else if (event.key === "ArrowRight") {
      event.preventDefault();
      nextPage();
    }
  };
  window.addEventListener("resize", onResize);
  window.addEventListener("pagehide", onPageHide);
  document.addEventListener("keydown", onKeyDown);
  prevArrow.addEventListener("click", prevPage);
  nextArrow.addEventListener("click", nextPage);

  // ── Settings buttons ──────────────────────────────────────────────────────
  sizeSmaller.addEventListener("click", () => applyFont(storedFont() - 2));
  sizeLarger.addEventListener("click", () => applyFont(storedFont() + 2));
  lineSmaller.addEventListener("click", () =>
    applyLineHeight(storedNumber(lineHeightKey, 1.75) - 0.1),
  );
  lineLarger.addEventListener("click", () =>
    applyLineHeight(storedNumber(lineHeightKey, 1.75) + 0.1),
  );
  paraSmaller.addEventListener("click", () =>
    applyParagraphSpacing(storedNumber(paragraphSpacingKey, 1) - 0.25),
  );
  paraLarger.addEventListener("click", () =>
    applyParagraphSpacing(storedNumber(paragraphSpacingKey, 1) + 0.25),
  );

  // ── Read toggle / bookmarks ───────────────────────────────────────────────
  readToggle.addEventListener("click", async () => {
    const nextFinished = !finished;
    await fetch("/web/book-progress", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        item_id: itemId,
        chapter,
        char_offset: charOffsetAtPoint(),
        offset: pageRatio(),
        percent: globalPercent(),
        finished: nextFinished,
      }),
    });
    window.__mplexRefresh();
  });
  addBookmark.addEventListener("click", async () => {
    const charOffset = charOffsetAtPoint();
    const percent = Math.round(globalPercent() * 100);
    const label = `${chapterTitle} · ${percent}%`;
    await fetch("/web/book-bookmarks", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        item_id: itemId,
        chapter,
        char_offset: charOffset,
        offset: pageRatio(),
        label,
      }),
    });
    window.__mplexRefresh();
  });
  // Bookmark delete buttons are re-created whenever the list re-renders; the
  // dialog is open only while the user is interacting, so a delegated listener
  // on the dialog covers every current and future delete button.
  bookmarkDialog.addEventListener("click", async (event) => {
    const button = event.target.closest("[data-book-bookmark-delete]");
    if (!button) return;
    await fetch("/web/book-bookmarks/delete", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        item_id: itemId,
        id: button.dataset.bookBookmarkDelete,
      }),
    });
    window.__mplexRefresh();
  });

  // The cleanup slot releases the document-level listeners on the next
  // navigation (@rules.harbinger.spa).
  window.__harbingerViewCleanup = () => {
    window.removeEventListener("resize", onResize);
    window.removeEventListener("pagehide", onPageHide);
    document.removeEventListener("keydown", onKeyDown);
    if (preparingTimer) {
      clearTimeout(preparingTimer);
      preparingTimer = null;
    }
  };
}

// Item view: the router resolves a bare `/?id=` URL through /api/web/item,
// which redirects here for book items; the redirect target picks this
// renderer. No probe, and no 404 when the item is another kind.
window.__harbingerRegisterItemView(
  "/api/web/read",
  async (json, url, root) => {
    if (json.preparing) {
      preparingAttempts += 1;
      root.replaceChildren();
      root.classList.remove("reader-page");
      const layout = el("div", "standard-layout", "reader-preparing");
      const note = el("p", "note", "reader-preparing-note");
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
    if (json.readable === false) {
      const error = json.error
        ? `This ${json.format || "book"} could not be opened: ${json.error}`
        : `This ${json.format || "book"} is not supported yet. EPUB, PDF, MOBI/AZW/AZW3, CBZ, and FB2 are supported.`;
      renderReaderMessage(root, error);
      return;
    }
    // Lazy chapter load: fetch just the resolved chapter. A cold catalog can
    // answer preparing even though the metadata did not; retry it the same
    // bounded way rather than blocking the render (@rules.harbinger.interactive_priority).
    const chapterUrl = `/api/web/read/auto/${encodeURIComponent(json.id || "")}/chapter/${
      Number(json.locator?.chapter) || 0
    }`;
    let chapterJson = null;
    for (let attempt = 0; attempt <= PREPARING_RETRY_LIMIT; attempt += 1) {
      let response;
      try {
        response = await fetch(chapterUrl, { credentials: "same-origin", cache: "no-store" });
      } catch (_) {
        response = null;
      }
      if (response && response.status === 422) {
        renderReaderMessage(root, (await response.text()) || "This chapter could not be read.");
        return;
      }
      if (response && response.ok) {
        chapterJson = await response.json();
        if (!chapterJson.preparing) break;
      }
      if (attempt === PREPARING_RETRY_LIMIT) break;
      await new Promise((resolve) => setTimeout(resolve, PREPARING_RETRY_MS));
    }
    if (!chapterJson || chapterJson.preparing) {
      renderReaderMessage(root, "This chapter could not be loaded. Try reloading the page.");
      return;
    }
    renderReader(json, url, root, chapterJson);
  },
);