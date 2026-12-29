// Home view — rendered client-side from GET /api/web/home.
import {
  renderItems,
  bindCardActions,
  createBlurUpImage,
  syncMediaCardLayout,
  CONTINUE_EMPTY_MESSAGE,
} from "./cards.js";

function libraryCard(library) {
  const card = document.createElement("a");
  card.className = "library-card";
  card.id = `home-library-card-${library.id}`;
  card.setAttribute("data-spa-link", "");
  card.href = library.href;
  const art = document.createElement("span");
  art.className = "library-art";
  art.id = `home-library-art-${library.id}`;
  const label = document.createElement("span");
  label.className = "library-card-info";
  label.id = `home-library-info-${library.id}`;
  const title = document.createElement("strong");
  title.textContent = library.name;
  const note = document.createElement("span");
  note.className = "note";
  note.textContent = `${library.label} · ${library.folders} folder${library.folders === 1 ? "" : "s"}`;
  label.append(title, note);
  const covers = (library.artwork && library.artwork.covers) || [];
  const cacheKeys = (library.artwork && library.artwork.cacheKeys) || [];
  if (covers.length) {
    // Up to three thumbnails layered like a hand of cards (the middle/front
    // cover on top), fixed size so every library card tiles uniformly.
    art.className += " library-art-fan";
    art.dataset.fan = String(covers.length);
    covers.forEach((src, index) => {
      art.append(
        createBlurUpImage({
          id: `home-library-art-${library.id}-${index}`,
          src,
          cacheKey: cacheKeys[index],
          alt: index === 0 ? `Cover art for ${library.name}` : "",
          lazy: true,
          className: "library-fan-img",
        }),
      );
    });
  } else {
    art.className += " library-art-fallback";
    art.textContent = library.emoji;
  }
  card.append(art, label);
  return card;
}

// @rules.harbinger.home_shelf_limits — a horizontal sliding carousel: one row
// of cards (as many as fit the shelf width, no wrapping). When items overflow
// that width, the < > buttons slide the row one visible window at a time with a
// smooth animation. The visible window is measured, so it adapts to the screen
// width instead of a fixed item count.
function shelf(title, sectionId, items, emptyMessage) {
  const section = document.createElement("section");
  section.className = "section shelf";
  section.id = sectionId;
  const headingRow = document.createElement("div");
  headingRow.className = "shelf-heading";
  headingRow.id = `${sectionId}-heading-row`;
  const heading = document.createElement("h2");
  heading.textContent = title;
  heading.id = `${sectionId}-heading`;
  const prev = document.createElement("button");
  prev.type = "button";
  prev.className = "shelf-nav";
  prev.id = `${sectionId}-prev`;
  prev.setAttribute("aria-label", `Previous in ${title}`);
  prev.title = "Previous";
  prev.textContent = "‹";
  const next = document.createElement("button");
  next.type = "button";
  next.className = "shelf-nav";
  next.id = `${sectionId}-next`;
  next.setAttribute("aria-label", `Next in ${title}`);
  next.title = "Next";
  next.textContent = "›";
  headingRow.append(heading, prev, next);
  section.append(headingRow);

  if (!items.length) {
    const empty = document.createElement("p");
    empty.className = "note empty-state";
    empty.id = `${sectionId}-empty`;
    empty.textContent = emptyMessage;
    section.append(empty);
    return section;
  }

  const track = document.createElement("div");
  track.className = "shelf-track";
  track.id = `${sectionId}-grid`;
  renderItems(track, items);
  section.append(track);

  const state = { page: 0, visible: 1, step: 0 };
  const pageCount = () => Math.max(1, Math.ceil(items.length / state.visible));
  const maxOffset = () => Math.max(0, (items.length - state.visible) * state.step);
  const syncArrows = () => {
    const pages = pageCount();
    prev.hidden = next.hidden = pages <= 1;
    if (pages > 1) {
      prev.disabled = state.page === 0;
      next.disabled = state.page >= pages - 1;
    }
  };
  const apply = (animate) => {
    if (!state.step) return;
    if (!animate) track.style.transition = "none";
    const offset = Math.min(state.page * state.visible * state.step, maxOffset());
    track.style.transform = `translateX(${-offset}px)`;
    if (!animate) {
      void track.offsetWidth; // flush so the next user-driven move transitions
      track.style.transition = "";
    }
    syncArrows();
  };
  const measure = () => {
    const layout = syncMediaCardLayout(track);
    if (!layout?.cardWidth) return;
    state.step = layout.cardWidth + layout.gap;
    state.visible = layout.columns;
    state.page = Math.min(state.page, pageCount() - 1);
    apply(false);
  };
  prev.addEventListener("click", () => {
    if (state.page > 0) {
      state.page -= 1;
      apply(true);
    }
  });
  next.addEventListener("click", () => {
    if (state.page < pageCount() - 1) {
      state.page += 1;
      apply(true);
    }
  });
  // The section is appended to the document after this returns, so measure on
  // the next frame once layout is available; re-measure on resize.
  requestAnimationFrame(measure);
  window.addEventListener("resize", () => measure());
  return section;
}

window.__harbingerRegisterView(
  (url) => {
    if (url.pathname !== "/") return null;
    const mediaParams = [
      "library",
      "path",
      "id",
      "play",
      "episode",
      "folder",
      "season",
      "view",
      "chapter",
      "at",
      "char",
      "last",
      "offset",
      "sort",
      "author",
      "series",
      "genre",
      "kind",
      "stream",
    ];
    if (mediaParams.some((param) => url.searchParams.has(param))) return null;
    return "/api/web/home?search=" + encodeURIComponent(url.searchParams.get("search") || "");
  },
  (json, url, root) => {
    root.replaceChildren();
    bindCardActions();
    const main = document.createElement("div");
    main.id = "home-view";

    if (json.search) {
      const section = document.createElement("section");
      section.className = "section";
      section.id = "home-search-section";
      section.innerHTML = `<h2 id="home-search-heading">Search results</h2>`;
      const grid = document.createElement("div");
      grid.className = "global-search-results-list";
      grid.id = "home-search-results";
      grid.style.cssText = "display:grid;grid-template-columns:repeat(auto-fill,minmax(8rem,1fr));gap:.5rem";
      if (json.search.results.length) {
        renderItems(grid, json.search.results);
      } else {
        const empty = document.createElement("p");
        empty.className = "note empty-state";
        empty.setAttribute("role", "status");
        empty.textContent = `No matching media found for “${json.search.query}”.`;
        grid.append(empty);
      }
      section.append(grid);
      main.append(section);
    }

    const continueSeries = json.continueSeries || [];
    main.append(
      shelf("Continue watching", "home-continue-section", json.continueWatching || [],
        CONTINUE_EMPTY_MESSAGE),
      shelf("Continue listening", "home-listening-section", json.continueListening || [],
        "Nothing to resume yet. Start listening to an audiobook and it will appear here."),
      ...(continueSeries.length
        ? [
            shelf("Continue series", "home-series-section", continueSeries,
              "Finish an audiobook in a series and the next book will appear here."),
          ]
        : []),
      shelf("Continue reading", "home-reading-section", json.continueReading || [],
        "Nothing to resume yet. Start a book and it will appear here."),
      shelf("Recently added", "home-recent-section", json.recentlyAdded || [],
        "No recently added media yet."),
    );
    const librariesSection = document.createElement("section");
    librariesSection.className = "section";
    librariesSection.id = "home-libraries-section";
    const librariesHeading = document.createElement("h2");
    librariesHeading.textContent = "Your libraries";
    const libraryGrid = document.createElement("div");
    libraryGrid.className = "library-grid";
    libraryGrid.id = "home-library-grid";
    (json.libraries || []).forEach((library) => libraryGrid.append(libraryCard(library)));
    librariesSection.append(librariesHeading, libraryGrid);
    main.append(librariesSection);

    root.append(main);
    document.title = (url.searchParams.get("search") ? `${url.searchParams.get("search")} · ` : "") + "harbinger";
  },
);
