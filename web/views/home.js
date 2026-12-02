// Home view — rendered client-side from GET /api/web/home.
import { renderItems, bindCardActions, esc } from "./cards.js";

function libraryCard(library) {
  const card = document.createElement("a");
  card.className = "library-card";
  card.id = `home-library-card-${library.id}`;
  card.setAttribute("data-spa-link", "");
  card.style.cssText = "overflow:hidden;padding:0";
  card.href = library.href;
  const art = document.createElement("span");
  art.className = "library-art";
  art.id = `home-library-art-${library.id}`;
  const label = document.createElement("span");
  label.className = "library-card-info";
  label.id = `home-library-info-${library.id}`;
  label.style.cssText = "display:flex;flex-direction:column;gap:.25rem;padding:.85rem 1rem 1rem";
  const title = document.createElement("strong");
  title.textContent = library.name;
  const note = document.createElement("span");
  note.className = "note";
  note.textContent = `${library.label} · ${library.folders} folder${library.folders === 1 ? "" : "s"}`;
  label.append(title, note);
  if (library.artwork && (library.artwork.banner || library.artwork.cover)) {
    art.style.cssText =
      "display:grid;place-items:center;min-height:120px;background-size:cover;background-position:center;background-image:linear-gradient(90deg,rgba(17,24,39,.2),rgba(17,24,39,.8)),url('" +
      esc(library.artwork.banner || library.artwork.cover) +
      "')";
    const img = document.createElement("img");
    img.src = library.artwork.cover;
    img.alt = `Cover art for ${library.name}`;
    img.loading = "lazy";
    img.style.cssText = "width:100%;height:100%;object-fit:cover";
    art.append(img);
  } else {
    art.className += " library-art-fallback";
    art.style.cssText =
      "display:grid;place-items:center;min-height:120px;font-size:2.5rem;background:linear-gradient(135deg,#1e3a8a,#312e81)";
    art.textContent = library.emoji;
  }
  card.append(art, label);
  return card;
}

// @rules.harbinger.home_shelf_limits — a paged carousel: one window of
// `pageSize` items per page, with < > buttons to page through overflow.
function shelf(title, sectionId, gridClass, items, emptyMessage, pageSize) {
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
  const grid = document.createElement("div");
  grid.className = gridClass;
  grid.id = `${sectionId}-grid`;
  section.append(grid);
  const state = { page: 0 };
  const pageCount = () => Math.max(1, Math.ceil(items.length / pageSize));
  const render = () => {
    grid.replaceChildren();
    const start = state.page * pageSize;
    const pageItems = items.slice(start, start + pageSize);
    if (pageItems.length) {
      renderItems(grid, pageItems);
    } else {
      const empty = document.createElement("p");
      empty.className = "note empty-state";
      empty.textContent = emptyMessage;
      grid.append(empty);
    }
    syncArrows();
  };
  const syncArrows = () => {
    const pages = pageCount();
    prev.hidden = next.hidden = pages <= 1;
    if (pages > 1) {
      prev.disabled = state.page === 0;
      next.disabled = state.page >= pages - 1;
    }
  };
  prev.addEventListener("click", () => {
    if (state.page > 0) {
      state.page -= 1;
      render();
    }
  });
  next.addEventListener("click", () => {
    if (state.page < pageCount() - 1) {
      state.page += 1;
      render();
    }
  });
  render();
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

    main.append(
      shelf("Continue watching", "home-continue-section", "continue-grid", json.continueWatching || [],
        "Nothing to resume yet. Start watching something and it will appear here.", 8),
      shelf("Recently added", "home-recent-section", "recent-grid", json.recentlyAdded || [],
        "No recently added media yet.", 10),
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
