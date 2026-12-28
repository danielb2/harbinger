// Book overview view — rendered client-side from GET /api/web/books/:library/:item.
// Readers stay on the in-page HTML path (no view=overview in the URL).
import { bindCardActions, createBlurUpImage, esc, infoIconSvg } from "./cards.js";

function splitSeriesLabel(series) {
  const index = series.indexOf("#");
  if (index >= 0) {
    return { name: series.slice(0, index).trim(), sequence: series.slice(index + 1).trim() };
  }
  return { name: series.trim(), sequence: null };
}

window.__harbingerRegisterView(
  (url) => {
    if (url.pathname !== "/") return null;
    const id = url.searchParams.get("id");
    if (!id || url.searchParams.get("view") !== "overview") return null;
    return `/api/web/books/auto/${encodeURIComponent(id)}`;
  },  (json, url, root) => {
    root.replaceChildren();
    bindCardActions();

    const page = document.createElement("div");
    page.className = "books-page overview-page";
    page.id = "book-overview-view";
    page.dataset.library = String(json.library ?? 0);
    page.dataset.path = json.relPath || "";
    page.dataset.author = json.author || "";
    if (json.id) page.dataset.itemId = json.id;

    // ---- Grid: cover + info
    const grid = document.createElement("div");
    grid.className = "overview-grid";
    grid.id = "overview-grid";

    const coverBox = document.createElement("div");
    coverBox.className = "overview-cover";
    coverBox.id = "overview-cover";
    if (json.cover) {
      coverBox.append(
        createBlurUpImage({
          id: "overview-cover-image",
          src: json.cover,
          alt: `Cover for ${json.title}`,
          aspectRatio: "2 / 3",
          lazy: false,
          className: "overview-cover-blur-up",
        }),
      );
    } else {
      const placeholder = document.createElement("span");
      placeholder.className = "overview-cover-placeholder";
      placeholder.setAttribute("role", "img");
      placeholder.setAttribute("aria-label", `Cover unavailable for ${json.title}`);
      placeholder.textContent = "No cover available";
      coverBox.append(placeholder);
    }
    grid.append(coverBox);

    const info = document.createElement("div");
    info.className = "overview-info";
    info.id = "overview-info";
    const heading = document.createElement("h1");
    heading.textContent = json.title;
    heading.id = "overview-title";
    info.append(heading);

    const authorLine = document.createElement("p");
    authorLine.className = "overview-author";
    authorLine.id = "overview-author-line";
    if (json.author) {
      const by = document.createTextNode("by ");
      const link = document.createElement("a");
      link.setAttribute("data-spa-link", "");
      link.href = `/?library=${json.library}&author=${encodeURIComponent(json.author)}`;
      link.textContent = json.author;
      authorLine.append(by, link);
    } else {
      authorLine.textContent = "Unknown author";
    }
    info.append(authorLine);

    if (json.series) {
      const seriesEl = document.createElement("p");
      seriesEl.className = "overview-series";
      seriesEl.id = "overview-series";
      const { name, sequence } = splitSeriesLabel(json.series);
      if (sequence) seriesEl.append(document.createTextNode(`Book ${sequence} in `));
      const seriesLink = document.createElement("a");
      seriesLink.setAttribute("data-spa-link", "");
      const base = name.replace(/#\d+$/, "").trim();
      seriesLink.href = `/?library=${json.library}&series=${encodeURIComponent(base)}`;
      seriesLink.textContent = name;
      seriesEl.append(seriesLink);
      info.append(seriesEl);
    }

    if (json.rating != null) {
      const rating = document.createElement("p");
      rating.className = "overview-rating";
      rating.id = "overview-rating";
      const count = json.ratingsCount != null ? ` · ${json.ratingsCount} ratings` : "";
      const provider = json.matched?.providerLabel ? ` · ${json.matched.providerLabel}` : "";
      rating.textContent = `★ ${Number(json.rating).toFixed(1)}${count}${provider}`;
      info.append(rating);
    }

    if (json.matched) {
      const matched = document.createElement("details");
      matched.className = "book-matched";
      matched.id = "overview-matched";
      const summary = document.createElement("summary");
      summary.innerHTML =
        `<span class="book-matched-check" aria-hidden="true">✓</span><span>Matched from ${esc(json.matched.providerLabel || "metadata")}</span>`;
      const detail = document.createElement("div");
      detail.className = "book-match-detail";
      const dl = document.createElement("dl");
      const entryUrl = json.matched.entryUrl || "";
      const entryLink = entryUrl
        ? `<a class="book-matched-entry" href="${esc(entryUrl)}" target="_blank" rel="noopener" title="Open this book's entry on ${esc(json.matched.providerLabel || "the provider")}">Open on ${esc(json.matched.providerLabel || "provider")} ↗</a>`
        : "";
      const rows = [
        ["Provider", esc(json.matched.providerLabel || "")],
        ["Provider ID", esc(json.matched.providerId || "")],
        ["Entry", entryLink],
        ["Matched title", esc(json.matched.title || "")],
        ["Match", json.matched.manual ? "Manual match" : "Automatic match"],
        ["Cover", json.matched.coverKept ? "Kept current cover" : "Replaced with matched cover"],
      ]
        .filter(([, value]) => value)
        .map(([key, value]) => `<div><dt>${esc(key)}</dt><dd>${value}</dd></div>`);
      dl.innerHTML = rows.join("");
      detail.append(dl);
      matched.append(summary, detail);
      info.append(matched);
    }

    const metaParts = [
      json.publishedYear || null,
      json.publisher || null,
      json.isbn ? `ISBN ${json.isbn}` : null,
    ].filter(Boolean);
    if (metaParts.length) {
      const meta = document.createElement("p");
      meta.className = "overview-meta";
      meta.id = "overview-meta";
      meta.textContent = metaParts.join(" · ");
      info.append(meta);
    }

    const tagList = [...(json.genres || [])];
    for (const tag of json.tags || []) {
      if (!tagList.some((existing) => existing.toLowerCase() === tag.toLowerCase())) tagList.push(tag);
    }
    if (tagList.length) {
      const tags = document.createElement("div");
      tags.className = "overview-tags";
      tags.id = "overview-tags";
      tagList.slice(0, 16).forEach((tag) => {
        const chip = document.createElement("a");
        chip.className = "overview-tag";
        chip.setAttribute("data-spa-link", "");
        chip.href = `/?library=${json.library}&genre=${encodeURIComponent(tag)}`;
        chip.textContent = tag;
        tags.append(chip);
      });
      info.append(tags);
    }

    const actions = document.createElement("div");
    actions.className = "overview-actions";
    actions.id = "overview-actions";
    const readLabel = json.progress?.finished
      ? "Read again"
      : json.progress && (json.progress.percent || json.progress.chapter != null || json.progress.charOffset)
        ? "Continue reading"
        : "Read";
    const read = document.createElement("a");
    read.className = "button-link overview-read";
    read.id = "overview-read";
    read.setAttribute("data-spa-link", "");
    read.href = json.href || url.search;
    read.textContent = readLabel;
    actions.append(read);

    const infoButton = document.createElement("button");
    infoButton.type = "button";
    infoButton.className = "button-secondary";
    infoButton.id = "overview-info-button";
    infoButton.setAttribute("data-media-info", "");
    infoButton.dataset.itemId = json.id;
    infoButton.dataset.infoUrl = `/web/info?id=${encodeURIComponent(json.id)}`;
    infoButton.dataset.library = String(json.library ?? 0);
    infoButton.dataset.path = json.relPath || "";
    infoButton.setAttribute("aria-label", "File information (I)");
    infoButton.setAttribute("aria-controls", "media-info-panel");
    infoButton.setAttribute("aria-pressed", "false");
    infoButton.setAttribute("title", "File information (I)");
    infoButton.innerHTML = infoIconSvg(16);
    actions.append(infoButton);

    const coverButton = document.createElement("button");
    coverButton.type = "button";
    coverButton.className = "button-secondary";
    coverButton.id = "overview-set-cover";
    coverButton.setAttribute("data-set-cover", "");
    coverButton.textContent = "Set cover";
    actions.append(coverButton);

    const matchButton = document.createElement("button");
    matchButton.type = "button";
    matchButton.className = "button-secondary";
    matchButton.id = "overview-match-book";
    matchButton.setAttribute("data-ebook-match", "");
    matchButton.dataset.library = String(json.library ?? 0);
    matchButton.dataset.path = json.relPath || "";
    matchButton.textContent = "Match book";
    actions.append(matchButton);
    info.append(actions);
    grid.append(info);
    page.append(grid);

    // ---- About
    const about = document.createElement("section");
    about.className = "overview-section";
    about.id = "overview-about-section";
    const aboutHeading = document.createElement("h2");
    aboutHeading.textContent = "About this book";
    const description = document.createElement("div");
    description.className = "book-description";
    description.id = "overview-description";
    // Long descriptions are truncated with a "More" toggle by the shared
    // expandable-text component (web/app.js); it adds the button itself.
    description.setAttribute("data-expandable", "");
    const rawDescription = json.description || "";
    // Provider descriptions may carry HTML; the server sanitizes it into
    // `descriptionHtml`. Plain text keeps the paragraph-split rendering.
    if (rawDescription.trim() && /<\s*\/?[a-z][\s\S]*?>/i.test(rawDescription)) {
      if (json.descriptionHtml) description.innerHTML = json.descriptionHtml;
      else {
        const paragraph = document.createElement("p");
        paragraph.textContent = rawDescription;
        description.append(paragraph);
      }
    } else if (rawDescription.trim()) {
      rawDescription
        .split(/\n{2,}/)
        .filter((part) => part.trim())
        .forEach((part) => {
          const paragraph = document.createElement("p");
          paragraph.textContent = part;
          description.append(paragraph);
        });
    } else {
      const note = document.createElement("p");
      note.className = "note";
      note.textContent = "No description yet. Use Match book to fetch metadata.";
      description.append(note);
    }
    about.append(aboutHeading, description);
    page.append(about);

    // ---- Formats
    if (Array.isArray(json.editions) && json.editions.length) {
      const formats = document.createElement("section");
      formats.className = "overview-section";
      formats.id = "overview-formats-section";
      const formatsHeading = document.createElement("h2");
      formatsHeading.textContent = "Formats";
      const list = document.createElement("ul");
      list.className = "format-list";
      list.id = "overview-format-list";
      json.editions.forEach((edition, index) => {
        const item = document.createElement("li");
        item.id = `overview-format-${index}`;
        const name = document.createElement("span");
        name.className = "format-name";
        name.textContent = edition.format;
        const detail = document.createElement("span");
        detail.className = "format-detail";
        detail.textContent = `${edition.detail} · ${edition.sizeLabel}`;
        item.append(name, detail);
        if (edition.library !== json.library) {
          const library = document.createElement("span");
          library.className = "format-library";
          library.textContent = edition.libraryName;
          item.append(library);
        }
        const actionsBox = document.createElement("span");
        actionsBox.className = "format-actions";
        if (edition.readable) {
          const read = document.createElement("a");
          read.className = "button-link button-secondary";
          read.setAttribute("data-spa-link", "");
          read.href = edition.href;
          read.textContent = "Read";
          actionsBox.append(read);
        }
        const download = document.createElement("a");
        download.className = "button-link button-secondary";
        download.href = edition.downloadHref;
        download.setAttribute("download", "");
        download.textContent = "Download";
        actionsBox.append(download);
        item.append(actionsBox);
        list.append(item);
      });
      formats.append(formatsHeading, list);
      page.append(formats);
    }

    // ---- Related
    if (Array.isArray(json.related) && json.related.length) {
      const related = document.createElement("section");
      related.className = "overview-section related-section";
      related.id = "overview-related-section";
      const relatedHeading = document.createElement("h2");
      relatedHeading.textContent = "Related";
      const links = document.createElement("div");
      links.className = "related-links";
      links.id = "overview-related-links";
      json.related.forEach((link, index) => {
        const anchor = document.createElement("a");
        anchor.className = "related-link";
        anchor.id = `overview-related-link-${index}`;
        anchor.setAttribute("data-spa-link", "");
        anchor.href = link.href;
        const label = document.createElement("span");
        label.textContent = `${link.kind}: ${link.title} · ${link.library}`;
        anchor.append(label);
        links.append(anchor);
      });
      related.append(relatedHeading, links);
      page.append(related);
    }

    root.append(page);
    document.title = `${json.title} · harbinger`;
  },
);
