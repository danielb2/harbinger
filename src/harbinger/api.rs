use super::*;
use axum::routing::{any, get, post};

const FAVICON: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/favicon.ico"));
const APP_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/app.js"));
const VIEWS_CARDS_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/cards.js"));
const VIEWS_HOME_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/home.js"));
const VIEWS_LIBRARY_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/library.js"));
const VIEWS_BOOKS_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/books.js"));
const VIEWS_SETTINGS_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/settings.js"));
const VIEWS_SHOW_JS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/views/show.js"));
const SHELL_HTML: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/index.html"));
const SHELL_CSS: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/web/styles.css"));
const SIDEBAR_MOBILE_CSS: &str = r#"
.sidebar-mobile-toggle { display: none; }
.sidebar { display: flex; flex-direction: column; font-family: Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; }
.sidebar-panel { display: flex; min-width: 0; min-height: 0; flex: 1 1 auto; flex-direction: column; }
.sidebar-scroll { min-height: 0; flex: 1 1 auto; overflow-y: auto; }
.sidebar-footer { display: grid; gap: .2rem; margin-top: .75rem; padding-top: .75rem; border-top: 1px solid #263449; }
.sidebar-signout { width: 100%; border: 0; background: transparent; text-align: left; cursor: pointer; }
.sidebar-version { padding: .1rem .7rem 0; overflow: hidden; color: #64748b; font: 500 .68rem/1.4 ui-monospace, SFMono-Regular, Menlo, monospace; text-overflow: ellipsis; white-space: nowrap; }
.sidebar-collapsed .sidebar-version { display: none; }
.sidebar-version-commit { color: #94a3b8; }
.sidebar-icon { display: inline-flex; align-items: center; justify-content: center; }
.sidebar-icon svg { display: block; width: 1rem; height: 1rem; }
.sidebar-settings-group > summary::before { content: none; }
.harbinger-build-info { display: none !important; }
.sidebar-chevron { margin-left: auto; color: #7f8ea3; transition: transform .15s ease; }
.sidebar-settings-group[open] > summary .sidebar-chevron { transform: rotate(90deg); }
.sidebar-subnav { display: grid; gap: .15rem; margin: .2rem 0 .35rem 1.15rem; padding-left: .65rem; border-left: 1px solid #263244; }
.sidebar-sublink { display: flex; align-items: center; min-height: 2rem; padding: .4rem .55rem; border-radius: .4rem; color: #94a3b8; text-decoration: none; font-size: .86rem; }
.sidebar-sublink:hover, .sidebar-sublink.active { color: #fff; background: #17243a; }
@media (max-width: 700px) {
  .sidebar-subnav { margin-left: 0; padding-left: 0; border-left: 0; }
  html.nav-js .sidebar { position: sticky; top: 0; z-index: 60; }
  html.nav-js .sidebar-mobile-toggle { display: grid; place-items: center; width: 2.75rem; height: 2.75rem; margin-left: auto; border: 1px solid #263244; border-radius: .6rem; color: #e5e7eb; background: #111c2e; font-size: 0; cursor: pointer; }
  html.nav-js .sidebar-mobile-toggle::before { content: "☰"; font-size: 1.25rem; }
  html.nav-js.nav-open .sidebar-mobile-toggle::before { content: "×"; }
  html.nav-js .sidebar-panel { position: fixed; top: 4.5rem; right: 0; bottom: 0; z-index: 50; width: min(20rem, 85vw); max-height: calc(100vh - 4.5rem); overflow-y: auto; box-sizing: border-box; padding: .85rem; border-top: 1px solid #263244; border-left: 1px solid #263244; background: #0d1421; box-shadow: -18px 0 40px rgba(0,0,0,.45); transform: translateX(102%); transition: transform .2s ease; overscroll-behavior: contain; -webkit-overflow-scrolling: touch; }
  html.nav-js.nav-open .sidebar-panel { transform: translateX(0); }
  html.nav-js.nav-open body { overflow: hidden; }
  html.nav-js.nav-open .app-shell::before { content: ""; position: fixed; inset: 4.5rem 0 0; z-index: 45; background: rgba(2,6,23,.62); }
  html.nav-js .sidebar-label { display: block; }
  html.nav-js .sidebar-nav { display: grid; gap: .25rem; padding-bottom: 0; }
  html.nav-js .sidebar-link { white-space: normal; }
}
"#;
const SIDEBAR_HOME_ICON: &str = r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 9l9-7 9 7v11a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z"/><polyline points="9 22 9 12 15 12 15 22"/></svg>"#;
const SIDEBAR_SETTINGS_ICON: &str = r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 0 1 0 2.83 2 2 0 0 1-2.83 0l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 0 1-2 2 2 2 0 0 1-2-2v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 0 1-2.83 0 2 2 0 0 1 0-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 0 1-2-2 2 2 0 0 1 2-2h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 0 1 0-2.83 2 2 0 0 1 2.83 0l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 0 1 2-2 2 2 0 0 1 2 2v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 0 1 2.83 0 2 2 0 0 1 0 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 0 1 2 2 2 2 0 0 1-2 2h-.09a1.65 1.65 0 0 0-1.51 1z"/></svg>"#;
const SIDEBAR_SIGNOUT_ICON: &str = r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4"/><polyline points="16 17 21 12 16 7"/><line x1="21" y1="12" x2="9" y2="12"/></svg>"#;
/// The community Discord from README.md, linked beside sign out. The glyph is
/// the CC0 simple-icons Discord mark (fill-based, unlike the stroke sidebar
/// icons).
const SIDEBAR_DISCORD_URL: &str = "https://discord.gg/mHaPetPB5";
// One chevron convention for every shell: a right-pointing glyph that rotates
// a quarter turn when its group opens, matching web/styles.css.
const SIDEBAR_CHEVRON_ICON: &str = r#"<svg class="hb-icon" fill="none" stroke="currentColor" stroke-width="2" viewBox="0 0 24 24"><path stroke-linecap="round" stroke-linejoin="round" d="M9 6l6 6-6 6"/></svg>"#;
const SIDEBAR_DISCORD_ICON: &str = r#"<svg class="sidebar-icon-svg" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M20.317 4.3698a19.7913 19.7913 0 00-4.8851-1.5152.0741.0741 0 00-.0785.0371c-.211.3753-.4447.8648-.6083 1.2495-1.8447-.2762-3.68-.2762-5.4868 0-.1636-.3933-.4058-.8742-.6177-1.2495a.077.077 0 00-.0785-.037 19.7363 19.7363 0 00-4.8852 1.515.0699.0699 0 00-.0321.0277C.5334 9.0458-.319 13.5799.0992 18.0578a.0824.0824 0 00.0312.0561c2.0528 1.5076 4.0413 2.4228 5.9929 3.0294a.0777.0777 0 00.0842-.0276c.4616-.6304.8731-1.2952 1.226-1.9942a.076.076 0 00-.0416-.1057c-.6528-.2476-1.2743-.5495-1.8722-.8923a.077.077 0 01-.0076-.1277c.1258-.0943.2517-.1923.3718-.2914a.0743.0743 0 01.0776-.0105c3.9278 1.7933 8.18 1.7933 12.0614 0a.0739.0739 0 01.0785.0095c.1202.099.246.1981.3728.2924a.077.077 0 01-.0066.1276 12.2986 12.2986 0 01-1.873.8914.0766.0766 0 00-.0407.1067c.3604.698.7719 1.3628 1.225 1.9932a.076.076 0 00.0842.0286c1.961-.6067 3.9495-1.5219 6.0023-3.0294a.077.077 0 00.0313-.0552c.5004-5.177-.8382-9.6739-3.5485-13.6604a.061.061 0 00-.0312-.0286zM8.02 15.3312c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9555-2.4189 2.157-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.9555 2.4189-2.1569 2.4189zm7.9748 0c-1.1825 0-2.1569-1.0857-2.1569-2.419 0-1.3332.9554-2.4189 2.1569-2.4189 1.2108 0 2.1757 1.0952 2.1568 2.419 0 1.3332-.946 2.4189-2.1568 2.4189Z"/></svg>"#;
const UNIVERSAL_UI_CSS: &str = r#"
:root {
  color-scheme: dark;
  --hb-bg-canvas: #090b10;
  --hb-bg-surface: #0f131c;
  --hb-bg-elevated: #151b28;
  --hb-bg-hover: #1d2638;
  --hb-bg-glass: rgba(10, 14, 22, .86);
  --hb-border: rgba(148, 163, 184, .14);
  --hb-border-strong: rgba(148, 163, 184, .28);
  --hb-text: #f1f5f9;
  --hb-text-secondary: #94a3b8;
  --hb-text-muted: #64748b;
  --hb-accent: #3b82f6;
  --hb-accent-hover: #60a5fa;
  --hb-accent-active: #1d4ed8;
  --hb-accent-soft: rgba(59, 130, 246, .14);
  --hb-accent-ring: rgba(59, 130, 246, .35);
  --hb-sidebar-width: 224px;
  --hb-sidebar-collapsed-width: 68px;
  --hb-topbar-height: 56px;
  --hb-radius-sm: 8px;
  --hb-radius-md: 12px;
  --hb-font-sans: Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
}
*, *::before, *::after { box-sizing: border-box; }
html { -webkit-text-size-adjust: 100%; text-size-adjust: 100%; scrollbar-gutter: stable; }
body { margin: 0; min-height: 100vh; background: var(--hb-bg-canvas); color: var(--hb-text); font-family: var(--hb-font-sans); font-size: 14px; line-height: 1.5; -webkit-font-smoothing: antialiased; text-rendering: optimizeLegibility; overflow-x: hidden; }
:focus-visible { outline: 2px solid var(--hb-accent); outline-offset: 2px; }
.tabular-nums { font-variant-numeric: tabular-nums; }
.sr-only { position: absolute !important; width: 1px !important; height: 1px !important; padding: 0 !important; margin: -1px !important; overflow: hidden !important; clip: rect(0, 0, 0, 0) !important; white-space: nowrap !important; border: 0 !important; }

.app-shell { display: grid; grid-template-columns: var(--hb-sidebar-width) minmax(0, 1fr); min-height: 100vh; padding-top: var(--hb-topbar-height); background: var(--hb-bg-canvas); }
.app-shell.sidebar-collapsed { grid-template-columns: var(--hb-sidebar-collapsed-width) minmax(0, 1fr); }
.app-shell > main { grid-column: 2; min-width: 0; width: 100%; max-width: none; margin: 0; padding: 1.15rem 1.35rem 3rem; }
.app-shell > main.with-global-topbar { padding-top: 1.15rem !important; }
.app-shell.theater-mode > main { padding-top: .75rem; }

.global-topbar { position: fixed; top: 0; left: 0; right: 0; z-index: 60; display: flex; align-items: center; justify-content: space-between; gap: 12px; height: var(--hb-topbar-height); padding: 0 14px; border-bottom: 1px solid var(--hb-border); background: var(--hb-bg-glass); backdrop-filter: blur(14px); }
.topbar-left, .topbar-right { display: flex; align-items: center; gap: 8px; flex-shrink: 0; }
.icon-btn { display: inline-flex; align-items: center; justify-content: center; width: 34px; height: 34px; padding: 0; border: 1px solid var(--hb-border); border-radius: var(--hb-radius-sm); color: var(--hb-text); background: var(--hb-bg-elevated); cursor: pointer; }
.icon-btn:hover { background: var(--hb-bg-hover); border-color: var(--hb-border-strong); }
.icon-btn svg { display: block; width: 17px; height: 17px; }
.brand-link { display: inline-flex; align-items: center; gap: 8px; padding: 4px 6px; border-radius: var(--hb-radius-sm); color: var(--hb-text); text-decoration: none; font-size: 16px; font-weight: 700; letter-spacing: -.02em; }
.brand-link:hover { background: var(--hb-bg-hover); }
.brand-logo { display: block; width: 24px; height: 24px; border-radius: 6px; object-fit: contain; }
#sidebar-collapse-desktop .collapse-icon { transform: rotate(180deg); }
.sidebar-collapsed #sidebar-collapse-desktop .collapse-icon { transform: rotate(0deg); }

.global-topbar-form { position: relative; flex: 1 1 auto; width: 100%; max-width: 520px; }
.search-input-wrap { position: relative; display: flex; align-items: center; }
.search-icon { position: absolute; left: 12px; width: 15px; height: 15px; color: var(--hb-text-muted); pointer-events: none; }
#global-media-search { box-sizing: border-box; width: 100%; min-height: 36px; padding: 0 32px 0 36px; border: 1px solid var(--hb-border); border-radius: 999px; color: var(--hb-text); background: var(--hb-bg-elevated); font: inherit; font-size: 13px; }
#global-media-search::placeholder { color: var(--hb-text-muted); }
#global-media-search:focus { outline: none; background: var(--hb-bg-hover); border-color: var(--hb-accent); box-shadow: 0 0 0 3px var(--hb-accent-ring); }
.search-clear-btn { position: absolute; right: 8px; display: none; align-items: center; justify-content: center; width: 22px; height: 22px; padding: 0; border: 0; border-radius: 999px; color: var(--hb-text-muted); background: transparent; cursor: pointer; }
.search-clear-btn.is-visible { display: inline-flex; }
.search-clear-btn:hover { color: var(--hb-text); background: rgba(148, 163, 184, .16); }
#global-media-search-results { position: absolute; top: calc(100% + 6px); left: 0; right: 0; z-index: 70; max-height: 320px; padding: 4px; overflow-y: auto; border: 1px solid var(--hb-border-strong); border-radius: var(--hb-radius-md); background: #121722; box-shadow: 0 18px 40px rgba(0, 0, 0, .7); }
#global-media-search-results[hidden] { display: none; }
.search-result-row { display: flex; align-items: center; justify-content: space-between; gap: 10px; width: 100%; padding: 8px 10px; border: 0; border-radius: var(--hb-radius-sm); color: var(--hb-text); background: transparent; text-align: left; cursor: pointer; }
.search-result-row:hover { background: var(--hb-bg-hover); }
.search-result-title { font-size: 13px; font-weight: 600; }
.search-result-meta { color: var(--hb-text-secondary); font-size: 11.5px; }
.search-result-badge { padding: 2px 7px; border-radius: 999px; color: #bfdbfe; background: var(--hb-accent-soft); font-size: 10.5px; font-weight: 600; white-space: nowrap; }
.btn-pill { display: inline-flex; align-items: center; gap: 7px; height: 34px; padding: 0 12px; border: 1px solid var(--hb-border); border-radius: 999px; color: var(--hb-text); background: var(--hb-bg-elevated); font: inherit; font-size: 12.5px; font-weight: 600; white-space: nowrap; cursor: pointer; }
.btn-pill:hover { background: var(--hb-bg-hover); border-color: var(--hb-border-strong); }
.btn-pill[aria-pressed="true"], .action-chip-btn[aria-pressed="true"], .ctrl-btn[aria-pressed="true"] { border-color: rgba(59, 130, 246, .5); color: #bfdbfe; background: var(--hb-accent-soft); }
.kbd-hint { padding: 1px 5px; border-radius: 5px; color: var(--hb-text-secondary); background: rgba(148, 163, 184, .14); font-size: 10.5px; font-weight: 600; }

.mobile-drawer-backdrop { display: none; position: fixed; inset: 0; z-index: 55; background: rgba(2, 6, 15, .72); }
.mobile-drawer-backdrop.is-open { display: block; }
.sidebar { position: fixed; top: var(--hb-topbar-height); left: 0; bottom: 0; z-index: 56; display: flex; flex-direction: column; width: var(--hb-sidebar-width); height: calc(100vh - var(--hb-topbar-height)); padding: 12px 10px; border-right: 1px solid var(--hb-border); background: linear-gradient(180deg, #0c1018, #080b11); transition: width .2s ease, transform .24s ease; }
.sidebar-top { display: none !important; }
.app-shell.sidebar-collapsed .sidebar { width: var(--hb-sidebar-collapsed-width); padding: 12px 8px; }
.sidebar-panel { display: flex; flex: 1 1 auto; min-width: 0; min-height: 0; flex-direction: column; }
.sidebar-scroll { flex: 1 1 auto; min-height: 0; overflow-y: auto; }
.section-label, .sidebar-label { padding: 4px 10px 6px; color: var(--hb-text-muted); font-size: .68rem; font-weight: 700; letter-spacing: .08em; text-transform: uppercase; white-space: nowrap; }
.sidebar-nav { display: grid; gap: 2px; padding: 0; }
.sidebar-link { display: flex; align-items: center; gap: 10px; width: 100%; padding: 8px 10px; border: 1px solid transparent; border-radius: var(--hb-radius-sm); color: var(--hb-text-secondary); background: transparent; font: inherit; font-size: 13px; font-weight: 500; text-align: left; text-decoration: none; cursor: pointer; }
.sidebar-link:hover { color: var(--hb-text); background: var(--hb-bg-hover); }
.sidebar-link.active, .sidebar-sublink.active { color: var(--hb-accent-hover); background: var(--hb-accent-soft); border: 1px solid var(--hb-accent-ring); font-weight: 600; }
.sidebar-library { overflow-wrap: anywhere; }
.sidebar-icon { display: inline-flex; align-items: center; justify-content: center; width: 17px; height: 17px; flex-shrink: 0; font-size: 1.1rem; text-align: center; }
.sidebar-icon svg { display: block; width: 1rem; height: 1rem; }
.sidebar-collapsed .section-label, .sidebar-collapsed .sidebar-label, .sidebar-collapsed .sidebar-link span:not(.sidebar-icon), .sidebar-collapsed .sidebar-chevron, .sidebar-collapsed .sidebar-subnav { display: none; }
.sidebar-collapsed .sidebar-link { justify-content: center; padding: 9px; }
.sidebar-settings-group { margin-top: 4px; }
.sidebar-settings-group > summary { list-style: none; cursor: pointer; }
.sidebar-settings-group > summary::before, .sidebar-settings-group > summary::-webkit-details-marker { content: none; display: none; }
.sidebar-settings-group[open] > summary .sidebar-chevron { transform: rotate(90deg); }
.sidebar-chevron { margin-left: auto; color: #7f8ea3; transition: transform .15s ease; }
.sidebar-chevron .hb-icon { width: .9rem; height: .9rem; }
.sidebar-subnav { display: grid; gap: 2px; margin: .2rem 0 .35rem 1.15rem; padding-left: .65rem; border-left: 1px solid #263244; }
.sidebar-sublink { display: flex; align-items: center; min-height: 2rem; padding: 6px 10px; border-radius: var(--hb-radius-sm); color: var(--hb-text-secondary); font-size: 12.5px; font-weight: 500; text-decoration: none; }
.sidebar-sublink:hover { color: var(--hb-text); background: var(--hb-bg-hover); }
.sidebar-footer { display: grid; flex-shrink: 0; gap: .25rem; margin-top: auto; padding-top: 10px; border-top: 1px solid var(--hb-border); }
.sidebar-signout { width: 100%; border: 0; background: transparent; text-align: left; cursor: pointer; }
.sidebar-footer-row { display: flex; align-items: center; gap: .3rem; }
.sidebar-footer-row > form { flex: 1 1 auto; min-width: 0; }
.sidebar-discord { display: inline-flex; align-items: center; justify-content: center; flex: 0 0 auto; width: 2.25rem; min-height: 2.25rem; border-radius: var(--hb-radius-sm); color: var(--hb-text-secondary); text-decoration: none; }
.sidebar-discord:hover { color: var(--hb-text); background: var(--hb-bg-hover); }
.sidebar-collapsed .sidebar-footer-row { flex-direction: column; gap: .1rem; }
.sidebar-collapsed .sidebar-footer-row > form { width: 100%; }
.sidebar-version { padding: .1rem .7rem 0; overflow: hidden; color: #64748b; font: 500 .68rem/1.4 ui-monospace, SFMono-Regular, Menlo, monospace; text-overflow: ellipsis; white-space: nowrap; }
.sidebar-version-commit { color: #94a3b8; }
.sidebar-version-compact { display: none; }
.app-shell.sidebar-collapsed .sidebar-version { display: block; padding: .1rem 0 0; font-size: 0; text-align: center; }
.app-shell.sidebar-collapsed .sidebar-version-compact { display: inline; font-size: .68rem; }
.harbinger-build-info { display: none !important; }

.watch-grid { display: grid; grid-template-columns: minmax(0, 2.25fr) minmax(300px, 1fr); gap: 20px; max-width: 1440px; margin: 0 auto; align-items: start; }
.primary-column { display: flex; flex-direction: column; gap: 12px; min-width: 0; }
.below-theater-row { min-width: 0; }
.secondary-rail { display: flex; flex-direction: column; gap: 14px; min-width: 0; }
.app-shell.theater-mode .watch-grid { grid-template-columns: minmax(0, 1fr); gap: 16px; }
.app-shell.theater-mode .primary-column { display: contents; }
.app-shell.theater-mode .player-card { order: 1; max-width: 100%; box-shadow: 0 24px 60px rgba(0, 0, 0, .85); }
.app-shell.theater-mode .player-stage { max-height: 76vh; }
.app-shell.theater-mode .below-theater-row { order: 2; display: grid; grid-template-columns: minmax(0, 1.5fr) minmax(300px, 1fr); gap: 18px; align-items: start; }
.app-shell.theater-mode .watch-grid > section.library { order: 3; }
.app-shell.theater-mode .secondary-rail { order: 4; }
.standard-layout { max-width: 1440px; margin: 0 auto; }
.sidebar .sidebar-top { display: none; }
.app-shell.theater-mode article:not(.theatre-card), .app-shell.theater-mode .breadcrumb, .app-shell.theater-mode .folder-card { display: revert; }

.player-card { overflow: hidden; border: 1px solid var(--hb-border); border-radius: var(--hb-radius-md); background: var(--hb-bg-surface); box-shadow: 0 12px 32px rgba(0, 0, 0, .45); }
.player-stage { position: relative; display: flex; align-items: center; justify-content: center; width: 100%; aspect-ratio: 16 / 9; overflow: hidden; background: #06080d; }
.player-stage video { position: relative; z-index: 1; display: block; width: 100%; height: 100%; object-fit: contain; }
.skip-controls { position: absolute; right: 1rem; bottom: 1rem; z-index: 3; display: flex; gap: .5rem; }
/* Desktop: the whole player-card enters Web Fullscreen so the custom control
   bar stays available. Constrain the stage so the controls remain visible. */
.player-card:fullscreen { border: 0; border-radius: 0; box-shadow: none; background: #06080d; }
.player-card:fullscreen .player-stage { max-height: calc(100vh - 72px); }
/* Mobile: only a <video> can enter fullscreen (iOS media-fullscreen / Android
   element-fullscreen), and the OS rotates the screen to the video's aspect.
   Fill the viewport and letterbox. */
video:fullscreen, video:-webkit-full-screen { width: 100vw; height: 100vh; max-width: none; max-height: none; object-fit: contain; background: #000; }
.player-controls { display: flex; flex-direction: column; gap: 8px; padding: 8px 12px 10px; border-top: 1px solid var(--hb-border); background: var(--hb-bg-surface); }
.seek-row, .controls-bar { display: flex; align-items: center; gap: 10px; }
.controls-bar { justify-content: space-between; flex-wrap: wrap; }
.controls-left, .controls-right { display: flex; align-items: center; gap: 6px; flex-wrap: wrap; }
input[type="range"].seek-slider, input[type="range"].volume-slider { -webkit-appearance: none; appearance: none; background: transparent; cursor: pointer; }
input[type="range"].seek-slider { flex: 1; height: 18px; }
input[type="range"].seek-slider::-webkit-slider-runnable-track { height: 4px; border-radius: 999px; background: linear-gradient(90deg, var(--hb-accent) var(--seek-pct, 0%), rgba(148, 163, 184, .24) var(--seek-pct, 0%)); }
input[type="range"].seek-slider::-webkit-slider-thumb { -webkit-appearance: none; appearance: none; width: 12px; height: 12px; margin-top: -4px; border-radius: 999px; background: var(--hb-accent-hover); box-shadow: 0 0 0 2px #090b10; }
input[type="range"].volume-slider { width: 68px; height: 16px; }
input[type="range"].volume-slider::-webkit-slider-runnable-track { height: 4px; border-radius: 999px; background: rgba(148, 163, 184, .28); }
input[type="range"].volume-slider::-webkit-slider-thumb { -webkit-appearance: none; appearance: none; width: 11px; height: 11px; margin-top: -3.5px; border-radius: 999px; background: var(--hb-text); }
.ctrl-btn { display: inline-flex; align-items: center; justify-content: center; gap: 5px; height: 30px; padding: 0 9px; border: 1px solid transparent; border-radius: 6px; color: var(--hb-text); background: transparent; font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
.ctrl-btn:hover { border-color: var(--hb-border); background: var(--hb-bg-hover); }
.ctrl-btn.primary { color: #fff; background: #2563eb; }
.ctrl-btn.primary:hover { background: #3b82f6; }
.volume-group { display: inline-flex; align-items: center; gap: 4px; }
.time-readout { padding: 0 4px; color: var(--hb-text-secondary); font-size: 12px; }
.compact-select { min-width: 0; width: auto; max-width: 100%; min-height: 28px; padding: 4px 24px 4px 8px; border: 1px solid var(--hb-border); border-radius: 6px; color: var(--hb-text); background: var(--hb-bg-elevated); font: inherit; font-size: 12px; cursor: pointer; }
.subtitle-translation { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.subtitle-translation label { display: inline-flex; align-items: center; gap: 4px; color: var(--hb-text-secondary); font-size: 11px; }
.subtitle-translation select { min-width: 0; width: auto; max-width: 100%; min-height: 28px; padding: 4px 24px 4px 8px; border: 1px solid var(--hb-border); border-radius: 6px; color: var(--hb-text); background: var(--hb-bg-elevated); font-size: 12px; }
.subtitle-translation button { min-height: 28px; }
.translation-strip { display: none; align-items: center; gap: 10px; padding: 6px 10px; border: 1px solid var(--hb-border); border-radius: 6px; color: var(--hb-text-secondary); background: rgba(21, 27, 40, .9); font-size: 11.5px; }
.translation-strip.is-active { display: flex; }
.progress-mini-track { flex: 1; max-width: 160px; height: 5px; overflow: hidden; border-radius: 999px; background: rgba(148, 163, 184, .2); }
.progress-mini-fill { width: 0; height: 100%; background: var(--hb-accent); transition: width .22s ease; }

.movie-info-strip, .rail-card { padding: 12px 14px; border: 1px solid var(--hb-border); border-radius: var(--hb-radius-md); background: var(--hb-bg-surface); }
.info-header-row { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; flex-wrap: wrap; }
.movie-title { margin: 0; color: var(--hb-text); font-size: 18px; font-weight: 700; letter-spacing: -.02em; line-height: 1.25; }
.meta-badges-row, .quick-actions-row { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; margin-top: 4px; }
.meta-chip { display: inline-flex; align-items: center; padding: 2px 7px; border: 1px solid var(--hb-border); border-radius: 5px; color: var(--hb-text-secondary); background: var(--hb-bg-elevated); font-size: 11.5px; font-weight: 500; }
.meta-chip.accent { border-color: rgba(59, 130, 246, .4); color: #bfdbfe; background: var(--hb-accent-soft); font-weight: 600; }
.action-chip-btn { display: inline-flex; align-items: center; gap: 5px; height: 30px; padding: 0 10px; border: 1px solid var(--hb-border); border-radius: 999px; color: var(--hb-text); background: var(--hb-bg-elevated); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
.action-chip-btn:hover { border-color: var(--hb-border-strong); background: var(--hb-bg-hover); }
.compact-synopsis { margin: 0; padding: 8px 10px; border: 1px solid rgba(148, 163, 184, .08); border-radius: var(--hb-radius-sm); color: #cbd5e1; background: rgba(15, 20, 31, .7); font-size: 13px; line-height: 1.5; }
/* Bulk text marked [data-expandable] is truncated by web/app.js to a few
   hundred characters; the toggle button it inserts is styled in
   web/styles.css (.read-more-btn) so every surface shares one look. */
.collapsible-drawer { display: none; padding-top: 8px; gap: 12px; flex-wrap: wrap; align-items: flex-end; border-top: 1px solid var(--hb-border); }
.collapsible-drawer.is-open { display: flex; }
.drawer-field { display: flex; flex: 1; flex-direction: column; gap: 4px; min-width: 180px; }
.drawer-field label { color: var(--hb-text-secondary); font-size: 11px; font-weight: 600; }
.compact-input { width: 100%; height: 30px; padding: 0 9px; border: 1px solid var(--hb-border); border-radius: 6px; color: var(--hb-text); background: var(--hb-bg-elevated); font: inherit; font-size: 12px; }
.compact-input:focus { outline: none; border-color: var(--hb-accent); }
.status-note { min-height: 16px; color: #bfdbfe; font-size: 11.5px; }
.post-summary-box, .poster-summary-box { display: grid; grid-template-columns: 78px minmax(0, 1fr); gap: 12px; align-items: start; }
.poster-thumb-wrap { width: 78px; aspect-ratio: 2 / 3; overflow: hidden; border: 1px solid var(--hb-border-strong); border-radius: 6px; background: var(--hb-bg-elevated); }
.poster-thumb-wrap img { display: block; width: 100%; height: 100%; object-fit: cover; }
.poster-meta-list { display: flex; flex-direction: column; gap: 5px; font-size: 12px; }
.poster-meta-title { color: var(--hb-text); font-size: 13px; font-weight: 700; line-height: 1.3; }
.poster-meta-row { display: flex; gap: 5px; line-height: 1.35; }
.poster-meta-key { color: var(--hb-text-muted); flex-shrink: 0; }
.poster-meta-val { color: #cbd5e1; font-weight: 500; }
.rail-section-title { display: flex; align-items: center; justify-content: space-between; margin: 0 0 10px; color: var(--hb-text-secondary); font-size: 12.5px; font-weight: 700; letter-spacing: .05em; text-transform: uppercase; }
.up-next-list { display: flex; flex-direction: column; gap: 8px; }
.up-next-item { display: grid; grid-template-columns: 104px minmax(0, 1fr); gap: 10px; align-items: center; width: 100%; padding: 6px; border: 1px solid transparent; border-radius: var(--hb-radius-sm); color: var(--hb-text); background: rgba(15, 20, 31, .65); text-align: left; cursor: pointer; }
.up-next-item:hover { border-color: var(--hb-border); background: var(--hb-bg-hover); }
.up-next-item.is-selected { border-color: rgba(59, 130, 246, .45); background: var(--hb-accent-soft); }
.up-next-thumb { position: relative; width: 104px; aspect-ratio: 16 / 9; overflow: hidden; border: 1px solid var(--hb-border); border-radius: 5px; background: var(--hb-bg-elevated); }
.up-next-thumb img { display: block; width: 100%; height: 100%; object-fit: cover; }
.up-next-info { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
.up-next-title { display: -webkit-box; overflow: hidden; color: var(--hb-text); font-size: 12.5px; font-weight: 600; line-height: 1.3; -webkit-box-orient: vertical; -webkit-line-clamp: 2; }
.up-next-sub { color: var(--hb-text-secondary); font-size: 11px; }

/* Photo detail view (images library): large image, EXIF facts, location map. */
.photo-view { display: flex; flex-direction: column; gap: 18px; width: 100%; max-width: 1100px; margin: 0 auto; grid-column: 1 / -1; }
/* The header carries only the title and the chips row — no back link, no
   action row: the page shell's sidebar and the browser's own back button
   handle navigation, and the photo starts as high on the page as possible. */
.photo-view-header { min-width: 0; }
.photo-view-heading h1 { margin: 0; color: var(--hb-text); font-size: 20px; font-weight: 700; letter-spacing: -.02em; overflow-wrap: anywhere; }
/* The file-information control lives in the chips row as a bare icon, sized
   to the chips beside it. */
.photo-info-icon-btn { display: inline-flex; align-items: center; justify-content: center; width: 21px; height: 21px; padding: 0; border: 1px solid var(--hb-border); border-radius: 5px; color: var(--hb-text-secondary); background: var(--hb-bg-elevated); cursor: pointer; }
.photo-info-icon-btn:hover { border-color: var(--hb-border-strong); color: var(--hb-text); background: var(--hb-bg-hover); }
.photo-view-stage { display: grid; place-items: center; width: 100%; margin: 0; padding: 12px; border: 1px solid var(--hb-border); border-radius: var(--hb-radius-md); background: radial-gradient(ellipse at 50% 0%, rgba(37, 99, 235, .1), transparent 60%), #0a0d14; }
.photo-view-stage img { display: block; max-width: 100%; max-height: 72vh; object-fit: contain; border-radius: 4px; box-shadow: 0 18px 44px rgba(0, 0, 0, .5); }
/* `f` toggles true fullscreen on the stage: a black edge-to-edge surface with
   the image as large as the viewport allows. */
.photo-view-stage:fullscreen { border: 0; border-radius: 0; padding: 0; background: #000; }
.photo-view-stage:fullscreen img { max-height: 100vh; border-radius: 0; box-shadow: none; }
.photo-view-details { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); gap: 16px; align-items: start; }
.photo-exif { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px 18px; margin: 0; padding: 14px 16px; border: 1px solid var(--hb-border); border-radius: var(--hb-radius-md); background: var(--hb-bg-surface); }
.photo-exif-row { display: grid; gap: 2px; min-width: 0; }
.photo-exif-row dt { color: var(--hb-text-muted); font-size: 10.5px; font-weight: 600; letter-spacing: .05em; text-transform: uppercase; }
.photo-exif-row dd { margin: 0; color: var(--hb-text); font-size: 13px; font-weight: 500; overflow-wrap: anywhere; }
.photo-map { position: relative; border: 1px solid var(--hb-border); border-radius: var(--hb-radius-md); overflow: hidden; background: var(--hb-bg-elevated); }
.photo-map-title { position: absolute; top: 8px; left: 8px; z-index: 1; padding: 3px 9px; border-radius: 999px; color: var(--hb-text); background: rgba(8, 11, 18, .78); font-size: 11px; font-weight: 600; }
.photo-map iframe { display: block; width: 100%; height: 100%; min-height: 240px; border: 0; filter: grayscale(.15) contrast(1.02); }
@media (max-width: 820px) {
  .photo-view-details { grid-template-columns: minmax(0, 1fr); }
  .photo-exif { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .photo-view-stage img { max-height: 52vh; }
}
@media (max-width: 560px) {
  .photo-exif { grid-template-columns: 1fr; }
}

.dialog-header { display: flex; align-items: center; justify-content: space-between; padding: 12px 16px; border-bottom: 1px solid var(--hb-border); }
.dialog-title { margin: 0; font-size: 14px; font-weight: 700; }
.dialog-body { display: flex; flex-direction: column; gap: 10px; padding: 14px 16px; color: #cbd5e1; font-size: 12.5px; }
.dialog-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px; }
.dialog-cell { padding: 8px 10px; border: 1px solid var(--hb-border); border-radius: 6px; background: rgba(15, 20, 31, .85); }
.dialog-cell span { display: block; color: var(--hb-text-muted); font-size: 10.5px; text-transform: uppercase; }
.dialog-cell strong { color: var(--hb-text); font-size: 12.5px; }
.media-card:hover, .media-card:focus-within { z-index: 70; transform: none; }
dialog, #book-cover-dialog, #tv-fix-match-dialog { z-index: 200; }
.dialog-footer { display: flex; justify-content: flex-end; padding: 0 16px 14px; }

@media (max-width: 1024px) {
  .watch-grid, .app-shell.theater-mode .watch-grid, .app-shell.theater-mode .below-theater-row { grid-template-columns: minmax(0, 1fr); }
  .app-shell.theater-mode .primary-column { display: flex; }
}
@media (max-width: 820px) {
  .global-topbar { padding: 0 10px; gap: 8px; }
  #sidebar-collapse-desktop { display: none; }
  .brand-link span:last-child { display: none; }
  .app-shell { display: block; }
  .sidebar, html.nav-js .sidebar { position: fixed; top: var(--hb-topbar-height); left: 0; bottom: 0; width: var(--hb-sidebar-width); height: calc(100vh - var(--hb-topbar-height)); transform: translateX(-100%); z-index: 56; padding: 12px 10px; border-right: 1px solid var(--hb-border); border-bottom: 0; }
  html.nav-js .sidebar-panel { position: static; top: auto; right: auto; bottom: auto; width: auto; max-height: none; padding: 0; border: 0; background: transparent; box-shadow: none; transform: none; }
  .app-shell.mobile-drawer-open .sidebar { transform: translateX(0); }
  .app-shell > main, .app-shell.sidebar-collapsed > main { grid-column: 1; padding: 1rem .9rem max(2rem, calc(1.25rem + env(safe-area-inset-bottom, 0px))); }
  .kbd-hint { display: none; }
  input, select, textarea { font-size: 16px; }
}
@media (min-width: 821px) { #mobile-menu-btn { display: none; } }
@media (max-width: 560px) { .meta-badges-row, .quick-actions-row { align-items: flex-start; } .poster-summary-box { grid-template-columns: 64px minmax(0, 1fr); } .poster-thumb-wrap { width: 64px; } .up-next-item { grid-template-columns: 80px minmax(0, 1fr); } .up-next-thumb { width: 80px; } }
"#;

pub(crate) fn universal_ui_style() -> String {
    // data-shell-style: the SPA already owns these rules in web/styles.css.
    // The SPA imports a legacy view's <main> and styles, so this duplicate
    // shell copy must not be re-injected and override the live shell.
    format!("<style data-shell-style>{UNIVERSAL_UI_CSS}</style>")
}

const SPA_UI_CSS: &str = r#"
#spa-status { position: fixed; left: 50%; bottom: 1.25rem; z-index: 120; display: flex; align-items: center; gap: .75rem; max-width: min(34rem, calc(100vw - 2rem)); padding: .6rem .9rem; border: 1px solid rgba(248, 113, 113, .45); border-radius: 999px; color: #fee2e2; background: rgba(69, 10, 10, .94); box-shadow: 0 12px 30px rgba(0, 0, 0, .55); font-size: .82rem; transform: translateX(-50%); }
#spa-status[hidden] { display: none; }
#spa-status .spa-status-text { min-width: 0; overflow-wrap: anywhere; }
#spa-status #spa-status-retry { flex: 0 0 auto; height: 26px; padding: 0 10px; color: #fff; background: rgba(248, 113, 113, .22); border-color: rgba(248, 113, 113, .55); }
html.spa-loading { cursor: progress; }
body:not(.has-player) #btn-topbar-theater { display: none; }
body.reader-mode .global-topbar,
body.reader-mode .sidebar,
body.reader-mode #mobile-drawer-backdrop { display: none !important; }
body.reader-mode .app-shell { display: block; padding-top: 0; }
body.reader-mode .app-shell > main { height: 100vh; padding: 0; max-width: none; }
.spa-view { min-height: 60vh; }
"#;

async fn web_app_js() -> Response {
    js_module_response(APP_JS).await
}

async fn web_views_cards_js() -> Response {
    js_module_response(VIEWS_CARDS_JS).await
}

async fn web_views_home_js() -> Response {
    js_module_response(VIEWS_HOME_JS).await
}

async fn web_views_library_js() -> Response {
    js_module_response(VIEWS_LIBRARY_JS).await
}

async fn web_views_books_js() -> Response {
    js_module_response(VIEWS_BOOKS_JS).await
}

async fn web_views_settings_js() -> Response {
    js_module_response(VIEWS_SETTINGS_JS).await
}

async fn web_views_show_js() -> Response {
    js_module_response(VIEWS_SHOW_JS).await
}

async fn js_module_response(source: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        source,
    )
        .into_response()
}

fn spa_view_request(headers: &HeaderMap) -> bool {
    headers.contains_key("x-harbinger-view")
}

fn spa_shell_available(headers: &HeaderMap) -> bool {
    !spa_view_request(headers)
        && headers
            .get(header::ACCEPT)
            .and_then(|value| value.to_str().ok())
            .is_none_or(|value| value.contains("text/html") || value.contains("*/*"))
}

/// The one static document every UI route serves. The client app (web/app.js)
/// fills in the shell chrome from /api/web/shell and renders views into
/// <main id="app">, so no per-request HTML is built for the shell itself.
fn spa_shell_response() -> Response {
    let mut response = Html(SHELL_HTML).into_response();
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    response
}

async fn web_styles_css() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        SHELL_CSS,
    )
        .into_response()
}

const SIDEBAR_MOBILE_SCRIPT: &str = r#"<script>
(() => {
  const root = document.documentElement;
  const toggle = document.querySelector(".sidebar-mobile-toggle");
  const panel = document.querySelector(".sidebar-panel");
  if (!toggle || !panel) return;
  root.classList.add("nav-js");
  const setOpen = open => {
    root.classList.toggle("nav-open", open);
    toggle.setAttribute("aria-expanded", String(open));
    toggle.setAttribute("aria-label", open ? "Close navigation" : "Open navigation");
    toggle.title = open ? "Close navigation" : "Open navigation";
  };
  toggle.addEventListener("click", event => {
    event.stopPropagation();
    setOpen(!root.classList.contains("nav-open"));
  });
  panel.querySelectorAll("a").forEach(link => link.addEventListener("click", () => setOpen(false)));
  document.addEventListener("click", event => {
    if (!root.classList.contains("nav-open")) return;
    if (panel.contains(event.target) || toggle.contains(event.target)) return;
    setOpen(false);
  });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape") setOpen(false);
  });
  window.addEventListener("resize", () => {
    if (window.matchMedia("(min-width: 701px)").matches) setOpen(false);
  });
})();
</script>"#;
/// Routes owned by the Harbinger web UI and its 4826 listener surface.
pub(crate) fn web_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(root_handler))
        .route("/favicon.ico", get(favicon_handler))
        .route("/web/app.js", get(web_app_js))
        .route("/web/styles.css", get(web_styles_css))
        .route("/web/views/cards.js", get(web_views_cards_js))
        .route("/web/views/home.js", get(web_views_home_js))
        .route("/web/views/library.js", get(web_views_library_js))
        .route("/web/views/books.js", get(web_views_books_js))
        .route("/web/views/settings.js", get(web_views_settings_js))
        .route("/web/views/show.js", get(web_views_show_js))
        .route("/api/web/home", get(api_web_home))
        .route("/api/web/library", get(api_web_library))
        .route("/api/web/show", get(api_web_show))
        .route("/api/web/books/:library/:item", get(api_web_book))
        .route("/api/web/settings", get(api_web_settings))
        .route("/api/web/browse", get(api_web_browse))
        .merge(crate::mcp::web::routes())
        .merge(crate::opds::web::routes())
        .route("/auth", get(auth_page))
        .route("/auth/setup", post(auth_setup))
        .route("/auth/login", post(auth_login))
        .route("/auth/logout", post(auth_logout))
        .route("/web/dashboard/stats", get(dashboard_stats))
        .route("/web/background", get(background_status))
        .route("/web/search", get(web_search))
        .route("/web/stream", any(web_stream))
        .route("/web/index.html", get(web_index_redirect))
        .route("/web/", get(web_index_redirect))
        .route("/web/progress", get(web_progress).post(update_web_progress))
        .route("/web/translation-stop", post(stop_web_translation))
        .route("/web/watch-action", post(web_watch_action))
        .route(
            "/web/audiobook-cover",
            post(set_audiobook_cover).layer(DefaultBodyLimit::max(10 * 1024 * 1024)),
        )
        .route("/web/audiobook-cover/options", get(audiobook_cover_options))
        .route("/web/audiobook-cover/image", get(audiobook_cover_image))
        .route("/web/audiobook-cover/select", post(select_audiobook_cover))
        .route("/web/audiobook-cover/url", post(set_audiobook_cover_url))
        .route("/web/audio-selection", post(update_web_audio_selection))
        .route(
            "/web/subtitle-selection",
            get(web_subtitle_selection).post(update_web_subtitle_selection),
        )
        .route(
            "/web/subtitle-selection/socket",
            get(web_subtitle_selection_socket),
        )
        .route("/web/subtitle", get(web_subtitle))
        .route("/web/subtitle-search", get(web_subtitle_search))
        .route("/web/subtitle-download", post(web_subtitle_download))
        .route(
            "/web/subtitle-download-status",
            get(web_subtitle_download_status),
        )
        .route("/web/translated-subtitle", post(web_translated_subtitle))
        .route("/web/translation-progress", post(web_translation_progress))
        // Artwork bytes are API responses, not pages: they live under /api and
        // address an item by its 7-char MID, never the internal
        // `<library>-<sequence>` id (@rules.harbinger.media_id_format).
        .route("/api/artwork/media/:id/:kind", get(web_media_artwork))
        .route("/api/artwork/episode/:id", get(web_episode_artwork))
        // Legacy artwork paths redirect so a page emitted before the move
        // keeps working; new markup and JSON never emit them.
        .route(
            "/web/artwork/media/:id/:kind",
            get(legacy_web_artwork_redirect),
        )
        .route(
            "/web/episode-artwork/:id",
            get(legacy_web_episode_artwork_redirect),
        )
        .route("/web/info", get(web_info))
        .route("/web/tv-match/search", get(tv_match_search))
        .route("/web/tv-match/select", post(tv_match_select))
        .route("/web/book-match/search", get(book_match_search))
        .route("/web/book-match/select", post(book_match_select))
        .route(
            "/settings",
            get(settings_page).post(save_translation_settings),
        )
        .route(
            "/settings/translation",
            get(translation_settings_page).post(save_translation_settings),
        )
        .route("/settings/skipping", post(save_skip_settings))
        .route("/settings/subtitles", post(save_subtitle_settings))
        .route("/settings/logs/socket", get(settings_logs_socket))
        .route("/settings/logs/download", get(download_logs))
        .route("/settings/logs/level", post(update_log_level))
        .route("/settings/logs/clear", post(clear_logs))
        .route("/settings/libraries", post(create_library))
        .route("/settings/libraries/:id/rename", post(rename_library))
        .route("/settings/libraries/:id/save", post(save_library_settings))
        .route("/settings/libraries/:id/delete", post(delete_library))
        .route("/settings/folders", post(add_library_folder))
        .route("/settings/folders/remove", post(remove_library_folder))
        .route("/settings/folders/edit", post(edit_library_folder))
        .route("/settings/libraries/display", post(update_library_display))
        .route(
            "/settings/libraries/scan-settings",
            post(update_library_scan_settings),
        )
        .route("/settings/scan", post(scan_all_libraries))
        .route("/settings/libraries/:id/rematch", post(rematch_library_handler))
        .route("/settings/preferences", post(update_preferences))
        .route("/settings/server-name", post(update_server_name))
        .route(
            "/settings/users",
            get(users_settings_page).post(create_user),
        )
        .route("/settings/users/:id/update", post(update_user))
        .route("/settings/users/:id/password", post(update_user_password))
        .route("/settings/plex/start", get(start_plex_auth))
        .route("/settings/plex/status", get(plex_auth_status))
        .route("/settings/plex/callback", get(plex_auth_callback))
        .route("/settings/plex/disconnect", post(disconnect_plex))
        .route("/settings/plex/claim", post(claim_plex_with_code))
        .route("/settings/libraries/:id/scan", post(scan_library_metadata))
        .route(
            "/settings/libraries/:id/scan-files",
            post(scan_library_inventory_handler),
        )
        .route("/settings/media/scan", post(scan_media_metadata))
        .route("/settings/browse", get(settings_browse))
        .merge(crate::books::routes())
        .merge(crate::harbinger::hb_api::router())
}

pub(crate) async fn users_settings_page() -> Response {
    Redirect::to("/settings?tab=users").into_response()
}

fn users_redirect(status: Option<&str>, error: Option<&str>) -> Response {
    let mut url = String::from("/settings?tab=users");
    if let Some(status) = status {
        url.push_str("&user_status=");
        url.push_str(&url_encode(status));
    }
    if let Some(error) = error {
        url.push_str("&user_error=");
        url.push_str(&url_encode(error));
    }
    Redirect::to(&url).into_response()
}

/// Async-aware variant of `users_redirect`: SPA form posts get 204 or a plain
/// error body instead of a redirect.
fn users_response(headers: &HeaderMap, status: Option<&str>, error: Option<&str>) -> Response {
    if is_async_settings_action(headers) {
        if let Some(error) = error {
            return (StatusCode::BAD_REQUEST, error.to_owned()).into_response();
        }
        return StatusCode::NO_CONTENT.into_response();
    }
    users_redirect(status, error)
}

fn normalize_user_type(value: &str) -> Option<&'static str> {
    match value {
        "admin" => Some("admin"),
        "guest" => Some("guest"),
        _ => None,
    }
}

pub(crate) async fn create_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<UserCreateForm>,
) -> Response {
    let username = form.username.trim();
    if username.is_empty() || username.chars().count() > 64 {
        return users_response(&headers, None, Some("Enter a username between 1 and 64 characters."));
    }
    if form.password.len() < 8 {
        return users_response(&headers, None, Some("Password must be at least 8 characters."));
    }
    let Some(user_type) = normalize_user_type(&form.user_type) else {
        return users_response(&headers, None, Some("Choose a valid role."));
    };
    let salt = SaltString::generate(&mut OsRng);
    let Ok(hash) = Argon2::default().hash_password(form.password.as_bytes(), &salt) else {
        return users_response(&headers, None, Some("Could not create the user. Try again."));
    };
    let Ok(db) = state.db.lock() else {
        return users_response(&headers, None, Some("Could not access the user database. Try again."));
    };
    let exists = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE id = ?1 OR username = ?2)",
            params![username, username],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(false);
    if exists {
        return users_response(&headers, None, Some("That username is already taken."));
    }
    if db
        .execute(
            "INSERT INTO users (id, name, username, password_hash, user_type) VALUES (?1, ?2, ?2, ?3, ?4)",
            params![username, username, hash.to_string(), user_type],
        )
        .is_err()
    {
        return users_response(&headers, None, Some("Could not create the user. Try again."));
    }
    users_response(&headers, Some("User created."), None)
}

pub(crate) async fn update_user(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<UserUpdateForm>,
) -> Response {
    let username = form.username.trim();
    if username.is_empty() || username.chars().count() > 64 {
        return users_response(&headers, None, Some("Enter a username between 1 and 64 characters."));
    }
    let Some(user_type) = normalize_user_type(&form.user_type) else {
        return users_response(&headers, None, Some("Choose a valid role."));
    };
    let Ok(db) = state.db.lock() else {
        return users_response(&headers, None, Some("Could not access the user database. Try again."));
    };
    let current = db.query_row(
        "SELECT user_type, is_active FROM users WHERE id = ?1",
        [&id],
        |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
    );
    let Ok((current_type, current_active)) = current else {
        return users_response(&headers, None, Some("That user no longer exists."));
    };
    let taken = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM users WHERE username = ?1 AND id <> ?2)",
            params![username, id],
            |row| row.get::<_, bool>(0),
        )
        .unwrap_or(false);
    if taken {
        return users_response(&headers, None, Some("That username is already taken."));
    }
    let remains_admin = current_type == "admin" && current_active != 0;
    if remains_admin && (user_type != "admin" || !form.is_active) {
        let other_admins = db
            .query_row(
                "SELECT COUNT(*) FROM users WHERE user_type = 'admin' AND is_active = 1 AND id <> ?1",
                [&id],
                |row| row.get::<_, i64>(0),
            )
            .unwrap_or(0);
        if other_admins == 0 {
            return users_response(
                &headers,
                None,
                Some("Keep at least one active administrator before changing this account."),
            );
        }
    }
    if db
        .execute(
            "UPDATE users SET name = ?1, username = ?1, user_type = ?2, is_active = ?3 WHERE id = ?4",
            params![username, user_type, i64::from(form.is_active), id],
        )
        .is_err()
    {
        return users_response(&headers, None, Some("Could not save the user. Try again."));
    }
    users_response(&headers, Some("User updated."), None)
}

pub(crate) async fn update_user_password(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(id): Path<String>,
    Form(form): Form<UserPasswordForm>,
) -> Response {
    if form.password.len() < 8 {
        return users_response(&headers, None, Some("Password must be at least 8 characters."));
    }
    if form.password != form.confirm_password {
        return users_response(&headers, None, Some("The new passwords do not match."));
    }
    let salt = SaltString::generate(&mut OsRng);
    let Ok(hash) = Argon2::default().hash_password(form.password.as_bytes(), &salt) else {
        return users_response(&headers, None, Some("Could not update the password. Try again."));
    };
    let Ok(db) = state.db.lock() else {
        return users_response(&headers, None, Some("Could not access the user database. Try again."));
    };
    match db.execute(
        "UPDATE users SET password_hash = ?1 WHERE id = ?2",
        params![hash.to_string(), id],
    ) {
        Ok(0) => return users_response(&headers, None, Some("That user no longer exists.")),
        Ok(_) => {}
        Err(_) => return users_response(&headers, None, Some("Could not update the password. Try again.")),
    }
    if id == "admin"
        && db
            .execute(
                "INSERT INTO web_admin (id, password_hash) VALUES (1, ?1)
                 ON CONFLICT(id) DO UPDATE SET password_hash = excluded.password_hash",
                [hash.to_string()],
            )
            .is_err()
    {
        return users_response(
            &headers,
            Some("User password updated, but the web sign-in password could not be synchronized."),
            None,
        );
    }
    users_response(&headers, Some("Password updated."), None)
}

#[derive(serde::Deserialize)]
pub(crate) struct UserCreateForm {
    username: String,
    password: String,
    #[serde(default = "default_guest")]
    user_type: String,
}

#[derive(serde::Deserialize)]
pub(crate) struct UserUpdateForm {
    username: String,
    #[serde(default = "default_guest")]
    user_type: String,
    #[serde(default)]
    is_active: bool,
}

#[derive(serde::Deserialize)]
pub(crate) struct UserPasswordForm {
    password: String,
    #[serde(default)]
    confirm_password: String,
}

fn default_guest() -> String {
    "guest".to_owned()
}

pub(crate) async fn favicon_handler() -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/x-icon"),
            (header::CACHE_CONTROL, "public, max-age=86400"),
        ],
        FAVICON,
    )
        .into_response()
}

pub(crate) async fn download_logs() -> Response {
    let mut body = recent_log_history().join("\n");
    if !body.is_empty() {
        body.push('\n');
    }
    let filename = format!(
        "harbinger-logs-{}.log",
        chrono::Local::now().format("%Y%m%d-%H%M%S")
    );
    let disposition = HeaderValue::from_str(&format!("attachment; filename=\"{filename}\""))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"));
    (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static("text/plain; charset=utf-8"),
            ),
            (header::CONTENT_DISPOSITION, disposition),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
        ],
        body,
    )
        .into_response()
}

#[derive(Deserialize)]
pub(crate) struct LogLevelForm {
    pub(crate) level: String,
}

pub(crate) async fn update_log_level(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LogLevelForm>,
) -> Response {
    if let Err(error) = set_log_level(&form.level) {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, &error);
    }
    store_explicit_setting(&state, "log_level", current_log_level());
    settings_action_response(&headers, "/settings?tab=logs")
}

pub(crate) async fn clear_logs(headers: HeaderMap) -> Response {
    clear_log_lines();
    settings_action_response(&headers, "/settings?tab=logs")
}

pub(crate) async fn settings_logs_socket(upgrade: WebSocketUpgrade) -> Response {
    let mut response = upgrade
        .on_upgrade(|mut socket| async move {
            let mut updates = log_broadcast().subscribe();
            let (mut last_sequence, lines) = recent_log_snapshot();
            let snapshot = serde_json::json!({
                "type": "snapshot",
                "sequence": last_sequence,
                "lines": lines,
            });
            if socket.send(Message::Text(snapshot.to_string().into())).await.is_err() {
                return;
            }
            loop {
                tokio::select! {
                    message = socket.recv() => match message {
                        Some(Ok(Message::Ping(payload))) => {
                            if socket.send(Message::Pong(payload)).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                        Some(Ok(Message::Text(_) | Message::Binary(_) | Message::Pong(_))) => {}
                    },
                    update = updates.recv() => match update {
                        Ok(LogEvent::Entry(sequence, line)) if sequence > last_sequence => {
                            let event = serde_json::json!({
                                "type": "entry",
                                "sequence": sequence,
                                "line": line,
                            });
                            if socket.send(Message::Text(event.to_string().into())).await.is_err() {
                                break;
                            }
                            last_sequence = sequence;
                        }
                        Ok(LogEvent::Cleared(sequence)) => {
                            let event = serde_json::json!({
                                "type": "cleared",
                                "sequence": sequence,
                            });
                            if socket.send(Message::Text(event.to_string().into())).await.is_err() {
                                break;
                            }
                            last_sequence = sequence;
                        }
                        Ok(_) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let (sequence, lines) = recent_log_snapshot();
                            let snapshot = serde_json::json!({
                                "type": "snapshot",
                                "sequence": sequence,
                                "lines": lines,
                            });
                            if socket.send(Message::Text(snapshot.to_string().into())).await.is_err() {
                                break;
                            }
                            last_sequence = sequence;
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            }
        })
        .into_response();
    response.extensions_mut().insert(SuppressHttpResponseLog);
    response
}

pub(crate) async fn web_translation_progress(
    State(state): State<AppState>,
    Json(request): Json<WebTranslationProgressRequest>,
) -> Response {
    if !state
        .config
        .lock()
        .is_ok_and(|config| config.bilingual_subtitles_enabled)
    {
        return (
            StatusCode::FORBIDDEN,
            "Bilingual subtitles are disabled in Settings",
        )
            .into_response();
    }
    if request.first_language == request.second_language
        || isolang::Language::from_639_1(&request.first_language).is_none()
        || isolang::Language::from_639_1(&request.second_language).is_none()
    {
        return (
            StatusCode::BAD_REQUEST,
            "Choose two distinct supported languages",
        )
            .into_response();
    }
    let Some(media) = media_for_nav_id(&state, &request.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (final_path, checkpoint_path) = if request.single_language {
        (
            configured_single_subtitle_path(&state, &media, &request.second_language, "srt"),
            single_checkpoint_path(&state, &media, &request.second_language),
        )
    } else {
        (
            configured_bilingual_subtitle_path(
                &state,
                &media,
                &request.first_language,
                &request.second_language,
                "srt",
            ),
            PathBuf::from(format!(
                "{}.part",
                configured_bilingual_subtitle_path(
                    &state,
                    &media,
                    &request.first_language,
                    &request.second_language,
                    "vtt"
                )
                .to_string_lossy()
            )),
        )
    };
    let total = match request.total_cues {
        Some(total) if total <= 20_000 => total,
        Some(_) => {
            return (
                StatusCode::BAD_REQUEST,
                "Subtitle track contains too many cues",
            )
                .into_response()
        }
        None => {
            if let Some(total) =
                crate::harbinger::subtitle_marker_total_cues(&checkpoint_path).await
            {
                total
            } else {
                let (contents, _, format) =
                    match read_subtitle_source(&state, &media, request.stream_id).await {
                        Ok(source) => source,
                        Err(error) => return (StatusCode::BAD_REQUEST, error).into_response(),
                    };
                match subtitles::parse_subtitles(&subtitle_to_vtt(&contents, &format)) {
                    Ok(cues) => cues.len(),
                    Err(error) => return (StatusCode::BAD_REQUEST, error).into_response(),
                }
            }
        }
    };
    let source_key = request.source_key.as_deref();
    let finished =
        if source_key.is_none() || subtitle_marker_source_matches(&final_path, source_key).await {
            tokio::fs::read_to_string(&final_path).await.ok()
        } else {
            None
        };
    let staged = if let Some(contents) = finished.as_ref() {
        contents.clone()
    } else if source_key.is_none()
        || subtitle_marker_source_matches(&checkpoint_path, source_key).await
    {
        tokio::fs::read_to_string(&checkpoint_path)
            .await
            .unwrap_or_default()
    } else {
        String::new()
    };
    let completed = subtitles::parse_subtitles(&staged)
        .map(|cues| cues.len())
        .unwrap_or(0)
        .min(total);
    let percent = if total == 0 {
        0
    } else {
        (completed * 100 / total) as u8
    };
    Json(serde_json::json!({
        "completed": completed,
        "total": total,
        "percent": if finished.is_some() { 100 } else { percent },
        "complete": finished.is_some(),
    }))
    .into_response()
}

pub(crate) async fn web_translated_subtitle(
    State(state): State<AppState>,
    Json(request): Json<WebTranslatedSubtitleRequest>,
) -> Response {
    info!(
        id = %request.id,
        prepared = request.prepared,
        source_stream_id = request.stream_id,
        first_language = %request.first_language,
        second_language = %request.second_language,
        "bilingual subtitle translation request received"
    );

    if !state
        .config
        .lock()
        .is_ok_and(|config| config.bilingual_subtitles_enabled)
    {
        return (
            StatusCode::FORBIDDEN,
            "Bilingual subtitles are disabled in Settings",
        )
            .into_response();
    }
    if !request.prepared {
        return (
            StatusCode::FORBIDDEN,
            "Use the Generate bilingual subtitle button to start generation",
        )
            .into_response();
    }
    if request.first_language == request.second_language
        || isolang::Language::from_639_1(&request.first_language).is_none()
        || isolang::Language::from_639_1(&request.second_language).is_none()
    {
        return (
            StatusCode::BAD_REQUEST,
            "Choose two distinct supported languages",
        )
            .into_response();
    }
    let Some(media) = media_for_nav_id(&state, &request.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (contents, inferred_source_language, format) = if request.source_cues.is_empty() {
        match read_subtitle_source(&state, &media, request.stream_id).await {
            Ok(source) => source,
            Err(error) => {
                warn!(media = %media.title, source_stream_id = request.stream_id, error = %error, "bilingual subtitle generation could not start");
                return (StatusCode::BAD_REQUEST, error).into_response();
            }
        }
    } else {
        match browser_cues_to_srt(&request.source_cues) {
            Ok(contents) => (
                contents,
                request
                    .source_language
                    .as_deref()
                    .unwrap_or("und")
                    .to_owned(),
                "srt".to_owned(),
            ),
            Err(error) => return (StatusCode::BAD_REQUEST, error).into_response(),
        }
    };
    let source_language = request
        .source_language
        .as_deref()
        .map(str::trim)
        .filter(|code| {
            code.len() == 2 && isolang::Language::from_639_1(&code.to_ascii_lowercase()).is_some()
        })
        .map(str::to_ascii_lowercase)
        .unwrap_or(inferred_source_language);
    let (contents, format) = if request.prepared {
        (
            vtt_to_srt(&subtitle_to_vtt(&contents, &format)),
            "srt".to_owned(),
        )
    } else {
        (contents, format)
    };
    if request.single_language && request.second_language == source_language {
        return (
            StatusCode::BAD_REQUEST,
            "Choose a target language different from the subtitle's own language",
        )
            .into_response();
    }
    let generation_started = std::time::Instant::now();
    info!(
        media = %media.title,
        prepared = request.prepared,
        single_language = request.single_language,
        source_stream_id = request.stream_id,
        first_language = %request.first_language,
        second_language = %request.second_language,
        client_source_cues = request.source_cues.len(),
        "subtitle generation started"
    );
    let started = spawn_bilingual_generation(
        &state,
        &media,
        &request.first_language,
        &request.second_language,
        contents,
        source_language,
        format,
        request.single_language,
        true,
    )
    .await;
    let checkpoint = if request.single_language {
        staged_single_vtt(&state, &media, &request.second_language).await
    } else {
        staged_bilingual_vtt(
            &state,
            &media,
            &request.first_language,
            &request.second_language,
        )
        .await
    };
    if let Some(vtt) = checkpoint {
        info!(
            media = %media.title,
            prepared = request.prepared,
            single_language = request.single_language,
            started,
            elapsed_ms = generation_started.elapsed().as_millis(),
            "subtitle generation checkpoint ready"
        );
        return (
            [
                (header::CONTENT_TYPE, "text/vtt; charset=utf-8"),
                (header::CACHE_CONTROL, "no-store"),
            ],
            vtt,
        )
            .into_response();
    }
    warn!(media = %media.title, "subtitle generation could not create a checkpoint");
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        "Subtitle generation could not be started",
    )
        .into_response()
}

pub(crate) async fn web_progress(
    State(state): State<AppState>,
    Query(query): Query<ProgressQuery>,
) -> Response {
    let Some(media_key) = web_progress_key_for_id(&state, &query.id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let progress = connection.query_row(
        "SELECT position_ms, duration_ms, watched FROM watch_progress WHERE user_id = ?1 AND media_key = ?2",
        (USER_ID, media_key.as_str()),
        |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?, row.get::<_, bool>(2)?)),
    );
    match progress {
        Ok((position_ms, duration_ms, watched)) => Json(serde_json::json!({
            "positionMs": position_ms,
            "durationMs": duration_ms,
            "watched": watched
        }))
        .into_response(),
        Err(rusqlite::Error::QueryReturnedNoRows) => {
            Json(serde_json::json!({"positionMs": 0, "durationMs": null, "watched": false}))
                .into_response()
        }
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

pub(crate) async fn stop_web_translation(
    State(state): State<AppState>,
    Json(request): Json<WebTranslationStopRequest>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &request.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    cancel_streaming_translation_jobs(&media.id);
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn update_web_progress(
    State(state): State<AppState>,
    Json(update): Json<ProgressUpdate>,
) -> Response {
    let Some((dir, media_key)) = progress_target(&state, &update.id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let updated_at = crate::clock::now_seconds();
    let existing = {
        let Ok(db) = state.db.lock() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        crate::progress::index_get(&db, USER_ID, &media_key).unwrap_or_default()
    };
    // The shared save writes the sidecar record first (the durable home),
    // then the index row (@rules.harbinger.media_progress_portable).
    let progress = crate::progress::ItemProgress {
        position_ms: update.position_ms.max(0),
        duration_ms: update.duration_ms,
        watched: update.watched,
        finished_at: update.watched.then(|| existing.finished_at.unwrap_or(updated_at)),
        updated_at,
        ..Default::default()
    };
    if crate::progress::save(&state, &dir, USER_ID, &media_key, &progress).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn web_watch_action(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(update): Json<WebWatchActionUpdate>,
) -> Response {
    // Resolve the 7-char item id to its media kind. Video is an in-memory
    // lookup; audiobooks resolve through their catalog; otherwise the id is
    // an ebook.
    let mut audiobook_scope = false;
    // Sidecar-directory context for the shared progress writer: the video
    // branch carries its library root; the audiobook branch resolves the
    // item's sidecar directory immediately.
    let mut video_root: Option<PathBuf> = None;
    let mut audiobook_dir: Option<PathBuf> = None;
    let media_keys = if let Some(address) = video_media_address(&state, &update.id) {
        video_root = Some(address.root.clone());
        let media_key = address.relative.to_string_lossy().into_owned();
        if update.scope.as_deref() == Some("show") {
            let library_config = state
                .config
                .lock()
                .ok()
                .and_then(|config| config.libraries.get(address.library).cloned());
            if let Some(library_config) = library_config.filter(|library| library.kind == "tv") {
                let show_folder = address
                    .relative
                    .components()
                    .next()
                    .map(|component| PathBuf::from(component.as_os_str()));
                show_folder
                    .map(|show_folder| {
                        media_snapshot(&state)
                            .iter()
                            .filter(|item| media_in_library(item, &library_config))
                            .filter_map(|item| {
                                let relative =
                                    item.path.strip_prefix(&address.root).ok()?;
                                relative
                                    .starts_with(&show_folder)
                                    .then(|| relative.to_string_lossy().into_owned())
                            })
                            .collect::<Vec<_>>()
                    })
                    .filter(|keys| !keys.is_empty())
                    .unwrap_or_else(|| vec![media_key.clone()])
            } else {
                vec![media_key]
            }
        } else if update.scope.as_deref() == Some("season") {
            // Every episode of the season the addressed episode belongs to —
            // one request marks the whole season, never a per-episode storm.
            let library_config = state
                .config
                .lock()
                .ok()
                .and_then(|config| config.libraries.get(address.library).cloned());
            let show_folder = address
                .relative
                .components()
                .next()
                .map(|component| PathBuf::from(component.as_os_str()));
            let season = media_for_nav_id(&state, &update.id)
                .and_then(|media| tv_season_number(&address.root, &media.path));
            match (
                library_config.filter(|library| library.kind == "tv"),
                show_folder,
                season,
            ) {
                (Some(library_config), Some(show_folder), Some(season)) => {
                    let keys = media_snapshot(&state)
                        .iter()
                        .filter(|item| media_in_library(item, &library_config))
                        .filter(|item| {
                            item.path
                                .strip_prefix(&address.root)
                                .is_ok_and(|relative| relative.starts_with(&show_folder))
                                && tv_season_number(&address.root, &item.path) == Some(season)
                        })
                        .filter_map(|item| {
                            item.path
                                .strip_prefix(&address.root)
                                .ok()
                                .map(|relative| relative.to_string_lossy().into_owned())
                        })
                        .collect::<Vec<_>>();
                    if keys.is_empty() {
                        vec![media_key.clone()]
                    } else {
                        keys
                    }
                }
                _ => vec![media_key],
            }
        } else {
            vec![media_key]
        }
    } else if let Some((item, ..)) = audiobook_item_for_id(&state, &update.id).await {
        audiobook_scope = true;
        audiobook_dir = Some(crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item));
        vec![item.id]
    } else {
        let catalog = crate::books::catalog::Catalog::load_async(&state).await;
        let Some(book) = catalog.find_id(&update.id).cloned() else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let user_id = crate::books::progress::web_user_id(&state, &headers);
        // A card represents a work, and Continue Reading groups every edition
        // of that work. Apply read/unread/remove to all editions, otherwise a
        // second edition's progress row brings the card straight back after a
        // reload.
        let mut editions: Vec<&crate::books::catalog::Book> = catalog.editions_of(&book);
        if editions.is_empty() {
            editions.push(&book);
        }
        let result = match update.action.as_str() {
            // Marking a book unread is a full reset: the card returns to 0%
            // and the work leaves Continue Reading. Remove from Continue
            // Reading hides it without touching the saved position.
            "watched" => editions.iter().try_for_each(|edition| {
                crate::books::progress::set_finished(&state, edition, &user_id, true)
            }),
            "unwatched" => editions.iter().try_for_each(|edition| {
                crate::books::progress::set_finished(&state, edition, &user_id, false)
            }),
            "remove_from_continue" => editions.iter().try_for_each(|edition| {
                crate::books::progress::set_hidden_from_continue(&state, edition, &user_id, true)
            }),
            _ => return StatusCode::BAD_REQUEST.into_response(),
        };
        return match result {
            Ok(()) => StatusCode::NO_CONTENT.into_response(),
            Err(()) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        };
    };
    let updated_at = crate::clock::now_seconds();
    for media_key in &media_keys {
        let dir = if let Some(root) = &video_root {
            video_progress_dir(&state, &root.join(media_key), media_key)
        } else if let Some(dir) = &audiobook_dir {
            dir.clone()
        } else {
            return StatusCode::BAD_REQUEST.into_response();
        };
        let existing = {
            let Ok(db) = state.db.lock() else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            crate::progress::index_get(&db, USER_ID, media_key).unwrap_or_default()
        };
        // The shared save writes the sidecar record first (the durable home),
        // then the index row (@rules.harbinger.media_progress_portable), with
        // the same semantics the raw upserts had: marking resets the position,
        // the duration keeps its stored value, hiding keeps everything else.
        let progress = match (update.action.as_str(), audiobook_scope) {
            ("watched", _) => crate::progress::ItemProgress {
                watched: true,
                duration_ms: existing.duration_ms,
                finished_at: Some(existing.finished_at.unwrap_or(updated_at)),
                updated_at,
                ..Default::default()
            },
            // An audiobook marked unread returns to 0% and leaves Continue
            // Listening, matching the ABS client's reset-progress action.
            ("unwatched", true) => crate::progress::ItemProgress {
                hidden_from_continue: true,
                duration_ms: existing.duration_ms,
                updated_at,
                ..Default::default()
            },
            ("unwatched", false) => crate::progress::ItemProgress {
                duration_ms: existing.duration_ms,
                updated_at,
                ..Default::default()
            },
            ("remove_from_continue", _) => {
                let mut progress = existing;
                progress.hidden_from_continue = true;
                progress.updated_at = updated_at;
                progress
            }
            _ => return StatusCode::BAD_REQUEST.into_response(),
        };
        if crate::progress::save(&state, &dir, USER_ID, media_key, &progress).is_err() {
            warn!(action = %update.action, "Web watch action progress save failed");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }
    info!(
        action = %update.action,
        scope = ?update.scope,
        id = %update.id,
        media_keys = ?media_keys,
        "Web watch action saved"
    );
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn set_audiobook_cover(
    State(state): State<AppState>,
    Query(query): Query<AudiobookCoverQuery>,
    body: axum::body::Bytes,
) -> Response {
    let Some(id) = query.id.as_deref().map(str::trim).filter(|value| !value.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    if body.is_empty() {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let Some(item) = cover_item_for_id(&state, id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match item {
        CoverItem::Book(book) => {
            if crate::books::metadata::store_cover(&state, &book, &body).is_none() {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            }
            crate::books::catalog::invalidate_cache();
            crate::books::catalog::refresh_in_background(state.clone());
            StatusCode::NO_CONTENT.into_response()
        }
        CoverItem::Media(media) => save_video_cover(&state, &media, &body).await,
        CoverItem::Audiobook(item) => {
            let Some(extension) = crate::audiobookshelf::scanner::image_extension(&body) else {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            };
            let store = crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item);
            let Some(cover) = crate::audiobookshelf::catalog::write_cover_file(&store, &body, extension)
            else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            crate::audiobookshelf::catalog::store_cover_reference(&store, &cover);
            crate::audiobookshelf::catalog::invalidate_cache();
            crate::audiobookshelf::catalog::refresh_catalog_in_background(state.clone());
            info!(id = %item.id, "Audiobook cover image saved");
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

/// The item a cover-flow request addresses. Every cover request carries the
/// item's id, never a library index and filesystem path
/// (@rules.harbinger.media_artwork_ids).
enum CoverItem {
    Book(crate::books::catalog::Book),
    Audiobook(crate::audiobookshelf::catalog::Item),
    Media(Media),
}

/// Resolve a cover-flow id to its item. Cards emit the same id they use for
/// navigation: the media nav/stable id, the book content id, or the
/// audiobook item id (full or 7-char short form).
async fn cover_item_for_id(state: &AppState, id: &str) -> Option<CoverItem> {
    let id = id.trim();
    if id.is_empty() {
        return None;
    }
    if let Some(media) = media_for_nav_id(state, id) {
        return Some(CoverItem::Media(media));
    }
    let catalog = crate::books::catalog::Catalog::load_async(state).await;
    if let Some(book) = catalog.find_id(id).cloned() {
        return Some(CoverItem::Book(book));
    }
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    catalog
        .libraries
        .iter()
        .find_map(|library| {
            library.items.iter().find_map(|item| {
                (item.id == id || crate::media_store::short_id(&item.id) == id)
                    .then(|| item.clone())
            })
        })
        .map(CoverItem::Audiobook)
}

#[derive(Deserialize)]
pub(crate) struct AudiobookCoverQuery {
    pub(crate) id: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct AudiobookCoverSelection {
    pub(crate) id: String,
    pub(crate) source: String,
    pub(crate) file: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct AudiobookCoverUrl {
    pub(crate) id: String,
    pub(crate) url: String,
}

#[derive(Deserialize)]
pub(crate) struct AudiobookCoverImageQuery {
    pub(crate) id: Option<String>,
    pub(crate) source: Option<String>,
    pub(crate) file: Option<String>,
}

pub(crate) async fn audiobook_cover_options(
    State(state): State<AppState>,
    Query(query): Query<AudiobookCoverQuery>,
) -> Response {
    let Some(id) = query.id.as_deref().map(str::trim).filter(|value| !value.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(item) = cover_item_for_id(&state, id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let CoverItem::Book(book) = item {
        let sidecar = crate::books::metadata::sidecar_dir(&state, &book);
        let stored = crate::audiobookshelf::scanner::images_in_dir(&sidecar)
            .into_iter()
            .filter_map(|path| {
                let file = path.file_name()?.to_str()?.to_owned();
                let resolution = crate::audiobookshelf::scanner::image_file_resolution(&path);
                Some(cover_choice_json(
                    id,
                    "stored",
                    Some(&file),
                    format!("Stored: {file}"),
                    resolution,
                ))
            })
            .collect::<Vec<_>>();
        let folder = book
            .path
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."));
        let mut folder_images = crate::audiobookshelf::scanner::images_in_dir(folder)
            .into_iter()
            .filter_map(|path| {
                let file = path.file_name()?.to_str()?.to_owned();
                let resolution = crate::audiobookshelf::scanner::image_file_resolution(&path);
                Some(cover_choice_json(
                    id,
                    "folder",
                    Some(&file),
                    file.clone(),
                    resolution,
                ))
            })
            .collect::<Vec<_>>();
        folder_images.sort_by(|left, right| left["file"].as_str().cmp(&right["file"].as_str()));
        let embedded_book = book.clone();
        let embedded_bytes = tokio::task::spawn_blocking(move || {
            crate::books::reader::embedded_cover(&embedded_book)
        })
        .await
        .ok()
        .flatten();
        let embedded_resolution = embedded_bytes
            .as_deref()
            .and_then(crate::audiobookshelf::scanner::image_resolution);
        let embedded = embedded_bytes.is_some();
        return Json(serde_json::json!({
            "stored": stored,
            "folder": folder_images,
            "embedded": embedded,
            "embeddedUrl": embedded.then(|| audiobook_cover_image_url(id, "embedded", None)),
            "embeddedResolution": embedded_resolution.map(|(width, height)| format!("{width} × {height}"))
        }))
        .into_response();
    }
    // Video and photo covers are chosen by URL or upload; there are no stored
    // or embedded choices to list.
    let CoverItem::Audiobook(item) = item else {
        return Json(serde_json::json!({
            "stored": [],
            "embedded": false,
            "folder": []
        }))
        .into_response();
    };
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item);
    let folder = item
        .path
        .parent()
        .filter(|_| item.is_file)
        .unwrap_or(&item.path);
    let stored = crate::audiobookshelf::scanner::images_in_dir(&sidecar)
        .into_iter()
        .filter_map(|path| {
            let file = path.file_name()?.to_str()?.to_owned();
            let resolution = crate::audiobookshelf::scanner::image_file_resolution(&path);
            Some(cover_choice_json(
                id,
                "stored",
                Some(&file),
                format!("Stored: {file}"),
                resolution,
            ))
        })
        .collect::<Vec<_>>();
    let mut folder_images = crate::audiobookshelf::scanner::images_in_dir(folder)
        .into_iter()
        .filter(|path| {
            !item.is_file
                || path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .is_some_and(|stem| {
                        stem.eq_ignore_ascii_case("cover")
                            || stem.eq_ignore_ascii_case(
                                &crate::audiobookshelf::scanner::file_stem(&item.path),
                            )
                    })
        })
        .filter_map(|path| {
            let file = path.file_name()?.to_str()?.to_owned();
            let resolution = crate::audiobookshelf::scanner::image_file_resolution(&path);
            Some(cover_choice_json(
                id,
                "folder",
                Some(&file),
                file.clone(),
                resolution,
            ))
        })
        .collect::<Vec<_>>();
    folder_images.sort_by(|left, right| left["file"].as_str().cmp(&right["file"].as_str()));
    let embedded_path = item.audio_files.first().map(|file| file.path.clone());
    let embedded_bytes = tokio::task::spawn_blocking(move || {
        embedded_path.and_then(|path| {
            crate::audiobookshelf::scanner::embedded_cover(&path).map(|(bytes, _)| bytes)
        })
    })
    .await
    .ok()
    .flatten();
    let embedded_resolution = embedded_bytes
        .as_deref()
        .and_then(crate::audiobookshelf::scanner::image_resolution);
    let embedded = embedded_bytes.is_some();
    Json(serde_json::json!({
        "stored": stored,
        "folder": folder_images,
        "embedded": embedded,
        "embeddedUrl": embedded.then(|| audiobook_cover_image_url(id, "embedded", None)),
        "embeddedResolution": embedded_resolution.map(|(width, height)| format!("{width} × {height}"))
    }))
    .into_response()
}

/// The cover-choice image URL, addressed by the item id
/// (@rules.harbinger.media_artwork_ids).
fn audiobook_cover_image_url(id: &str, source: &str, file: Option<&str>) -> String {
    let mut url = format!(
        "/web/audiobook-cover/image?id={}&source={source}",
        url_encode(id)
    );
    if let Some(file) = file {
        url.push_str("&file=");
        url.push_str(&url_encode(file));
    }
    url
}

fn cover_choice_json(
    id: &str,
    source: &str,
    file: Option<&str>,
    label: String,
    resolution: Option<(usize, usize)>,
) -> serde_json::Value {
    let (width, height) = resolution
        .map(|(width, height)| (Some(width), Some(height)))
        .unwrap_or((None, None));
    serde_json::json!({
        "file": file,
        "label": label,
        "url": audiobook_cover_image_url(id, source, file),
        "width": width,
        "height": height,
        "resolution": resolution.map(|(width, height)| format!("{width} × {height}"))
    })
}

pub(crate) async fn audiobook_cover_image(
    State(state): State<AppState>,
    Query(query): Query<AudiobookCoverImageQuery>,
) -> Response {
    let Some(id) = query.id.as_deref().map(str::trim).filter(|value| !value.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(item) = cover_item_for_id(&state, id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Video and photo covers are set by upload or URL, never served as a
    // stored choice from this endpoint.
    match item {
        CoverItem::Media(_) => return StatusCode::NOT_FOUND.into_response(),
        CoverItem::Book(book) => {
            let source = query.source.as_deref().unwrap_or_default();
            let bytes = match source {
                "embedded" => {
                    let embedded_book = book.clone();
                    tokio::task::spawn_blocking(move || {
                        crate::books::reader::embedded_cover(&embedded_book)
                    })
                    .await
                    .ok()
                    .flatten()
                }
                "stored" => query.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        std::fs::read(crate::books::metadata::sidecar_dir(&state, &book).join(file))
                            .ok()
                    })
                }),
                "folder" => query.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let directory = book
                            .path
                            .parent()
                            .unwrap_or_else(|| std::path::Path::new("."));
                        std::fs::read(directory.join(file)).ok()
                    })
                }),
                _ => None,
            };
            let Some(bytes) = bytes else {
                return StatusCode::NOT_FOUND.into_response();
            };
            let Some(extension) = crate::audiobookshelf::scanner::image_extension(&bytes) else {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            };
            let content_type = crate::audiobookshelf::catalog::image_content_type(
                std::path::Path::new(&format!("cover.{extension}")),
            );
            image_response(content_type, bytes, 60)
        }
        CoverItem::Audiobook(item) => {
            let source = query.source.as_deref().unwrap_or_default();
            let selected = match source {
                "embedded" => item
                    .audio_files
                    .first()
                    .and_then(|file| crate::audiobookshelf::scanner::embedded_cover(&file.path))
                    .map(|(bytes, extension)| {
                        (
                            bytes,
                            crate::audiobookshelf::catalog::image_content_type(
                                std::path::Path::new(&format!("cover.{extension}")),
                            ),
                        )
                    }),
                "stored" => query.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let path =
                            crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item)
                                .join(file);
                        std::fs::read(&path).ok().map(|bytes| {
                            (
                                bytes,
                                crate::audiobookshelf::catalog::image_content_type(&path),
                            )
                        })
                    })
                }),
                "folder" => query.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let directory = item
                            .path
                            .parent()
                            .filter(|_| item.is_file)
                            .unwrap_or(&item.path);
                        let path = directory.join(file);
                        std::fs::read(&path).ok().map(|bytes| {
                            (
                                bytes,
                                crate::audiobookshelf::catalog::image_content_type(&path),
                            )
                        })
                    })
                }),
                _ => None,
            };
            let Some((bytes, content_type)) = selected else {
                return StatusCode::NOT_FOUND.into_response();
            };
            (
                [
                    (header::CONTENT_TYPE, content_type),
                    (header::CACHE_CONTROL, "no-store"),
                ],
                bytes,
            )
                .into_response()
        }
    }
}

pub(crate) async fn select_audiobook_cover(
    State(state): State<AppState>,
    Json(selection): Json<AudiobookCoverSelection>,
) -> Response {
    let Some(item) = cover_item_for_id(&state, &selection.id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match item {
        // Video and photo covers are set by upload or URL; there is no
        // stored choice to select for them.
        CoverItem::Media(_) => StatusCode::NOT_FOUND.into_response(),
        CoverItem::Book(book) => {
            let bytes = match selection.source.as_str() {
                "embedded" => {
                    let embedded_book = book.clone();
                    tokio::task::spawn_blocking(move || {
                        crate::books::reader::embedded_cover(&embedded_book)
                    })
                    .await
                    .ok()
                    .flatten()
                }
                "stored" => selection.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        std::fs::read(crate::books::metadata::sidecar_dir(&state, &book).join(file))
                            .ok()
                    })
                }),
                "folder" => selection.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let directory = book
                            .path
                            .parent()
                            .unwrap_or_else(|| std::path::Path::new("."));
                        std::fs::read(directory.join(file)).ok()
                    })
                }),
                _ => None,
            };
            let Some(bytes) = bytes else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            if crate::books::metadata::store_cover(&state, &book, &bytes).is_none() {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            }
            crate::books::catalog::invalidate_cache();
            crate::books::catalog::refresh_in_background(state.clone());
            StatusCode::NO_CONTENT.into_response()
        }
        CoverItem::Audiobook(item) => {
            let bytes = match selection.source.as_str() {
                "embedded" => item
                    .audio_files
                    .first()
                    .and_then(|file| crate::audiobookshelf::scanner::embedded_cover(&file.path))
                    .map(|(bytes, _)| bytes),
                "stored" => selection.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let path =
                            crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item)
                                .join(file);
                        std::fs::read(&path).ok()
                    })
                }),
                "folder" => selection.file.as_deref().and_then(|file| {
                    safe_cover_file(file).and_then(|file| {
                        let directory = item
                            .path
                            .parent()
                            .filter(|_| item.is_file)
                            .unwrap_or(&item.path);
                        std::fs::read(directory.join(file)).ok()
                    })
                }),
                _ => None,
            };
            let Some(bytes) = bytes else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            let Some(extension) = crate::audiobookshelf::scanner::image_extension(&bytes) else {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            };
            let store = crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item);
            let Some(cover) = crate::audiobookshelf::catalog::write_cover_file(&store, &bytes, extension)
            else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            crate::audiobookshelf::catalog::store_cover_reference(&store, &cover);
            crate::audiobookshelf::catalog::invalidate_cache();
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

pub(crate) async fn set_audiobook_cover_url(
    State(state): State<AppState>,
    Json(request): Json<AudiobookCoverUrl>,
) -> Response {
    let Some(item) = cover_item_for_id(&state, &request.id).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match item {
        CoverItem::Book(book) => {
            let bytes = match download_cover_image(&request.url).await {
                Ok(bytes) => bytes,
                Err(response) => return response,
            };
            if crate::books::metadata::store_cover(&state, &book, &bytes).is_none() {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            }
            crate::books::catalog::invalidate_cache();
            crate::books::catalog::refresh_in_background(state.clone());
            StatusCode::NO_CONTENT.into_response()
        }
        CoverItem::Media(media) => {
            let bytes = match download_cover_image(&request.url).await {
                Ok(bytes) => bytes,
                Err(response) => return response,
            };
            save_video_cover(&state, &media, &bytes).await
        }
        CoverItem::Audiobook(item) => {
            let bytes = match download_cover_image(&request.url).await {
                Ok(bytes) => bytes,
                Err(response) => return response,
            };
            let Some(extension) = crate::audiobookshelf::scanner::image_extension(&bytes) else {
                return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
            };
            let store = crate::audiobookshelf::catalog::item_sidecar_dir(&state, 0, &item);
            let Some(cover) = crate::audiobookshelf::catalog::write_cover_file(&store, &bytes, extension)
            else {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            };
            crate::audiobookshelf::catalog::store_cover_reference(&store, &cover);
            crate::audiobookshelf::catalog::invalidate_cache();
            StatusCode::NO_CONTENT.into_response()
        }
    }
}

fn safe_cover_file(name: &str) -> Option<&str> {
    let path = std::path::Path::new(name);
    (path.components().count() == 1 && !name.starts_with('.')).then_some(name)
}

async fn download_cover_image(url: &str) -> Result<Vec<u8>, Response> {
    let parsed = match reqwest::Url::parse(url.trim()) {
        Ok(url) if matches!(url.scheme(), "http" | "https") => url,
        _ => return Err(StatusCode::BAD_REQUEST.into_response()),
    };
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(_) => return Err(StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    };
    let response = match client.get(parsed).send().await {
        Ok(response) if response.status().is_success() => response,
        _ => {
            return Err((
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "error": "Could not download that cover image." })),
            )
                .into_response())
        }
    };
    match response.bytes().await {
        Ok(bytes) if !bytes.is_empty() && bytes.len() <= 10 * 1024 * 1024 => Ok(bytes.to_vec()),
        _ => Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "The cover image is empty or too large." })),
        )
            .into_response()),
    }
}

fn video_cover_directory(
    state: &AppState,
    library_index: usize,
    library: &ConfigLibrary,
    media: &Media,
) -> Option<PathBuf> {
    let root = library
        .folders
        .iter()
        .find(|root| media.path.starts_with(root))?;
    let group_path = metadata_group_path(root, &media.path, &library.kind);
    let config_mode = state
        .config
        .lock()
        .ok()
        .is_some_and(|config| config.metadata_storage == "config");
    if config_mode {
        let media_index = media_snapshot(state);
        // Match the TMDB artwork writer's group representative (earliest path)
        // so the user-cover marker lands in the same config object directory.
        let representative = media_index
            .iter()
            .filter(|candidate| {
                media_in_library(candidate, library)
                    && metadata_group_path(root, &candidate.path, &library.kind) == group_path
            })
            .min_by(|left, right| left.path.cmp(&right.path))
            .unwrap_or(media);
        let key = database_media_key(library_index + 1, &representative.id);
        return config_metadata_sidecar_path(state, &key)
            .parent()
            .map(|path| path.to_path_buf());
    }
    let group_directory = if group_path.is_file() {
        group_path.parent()?.to_path_buf()
    } else {
        group_path
    };
    if library.kind == "other" {
        return Some(group_directory.join(".hbgr").join(&media.id));
    }
    Some(group_directory.join(".hbgr"))
}

async fn normalize_video_cover_jpeg(bytes: &[u8]) -> Option<Vec<u8>> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some(bytes.to_vec());
    }
    let ffmpeg = std::env::var("HARBINGER_FFMPEG").unwrap_or_else(|_| "ffmpeg".to_owned());
    let mut child = tokio::process::Command::new(ffmpeg)
        .arg("-nostdin")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-threads")
        .arg("1")
        .arg("-i")
        .arg("pipe:0")
        .arg("-frames:v")
        .arg("1")
        .arg("-f")
        .arg("image2")
        .arg("-c:v")
        .arg("mjpeg")
        .arg("-q:v")
        .arg("2")
        .arg("pipe:1")
        .stdin(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .ok()?;
    {
        use tokio::io::AsyncWriteExt;
        let mut stdin = child.stdin.take()?;
        if stdin.write_all(bytes).await.is_err() {
            return None;
        }
    }
    let output = child.wait_with_output().await.ok()?;
    if !output.status.success() || output.stdout.is_empty() {
        return None;
    }
    Some(output.stdout)
}

/// Save an uploaded/downloaded cover for a video, photo, or other media item.
/// The item is addressed by its own id (resolved before this call), never by
/// library index and filesystem path (@rules.harbinger.media_artwork_ids).
async fn save_video_cover(state: &AppState, media: &Media, bytes: &[u8]) -> Response {
    if crate::audiobookshelf::scanner::image_extension(bytes).is_none() {
        return StatusCode::UNSUPPORTED_MEDIA_TYPE.into_response();
    }
    let Some((library_key, library)) = media_library(state, media) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if crate::harbinger::is_audiobook_library(&library.kind) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(jpeg) = normalize_video_cover_jpeg(bytes).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(directory) = video_cover_directory(state, library_key - 1, &library, media) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if tokio::fs::create_dir_all(&directory).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let target = directory.join("cover.jpg");
    let temporary = directory.join(format!("cover.{}.tmp", std::process::id()));
    if tokio::fs::write(&temporary, &jpeg).await.is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if tokio::fs::rename(&temporary, &target).await.is_err() {
        let _ = tokio::fs::remove_file(&temporary).await;
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    // The uploaded cover replaces whatever was there: the small AVIF beside
    // it must not keep the old image
    // (@rules.harbinger.grid_artwork_small_avif).
    crate::harbinger::cover_thumb::refresh_cover_thumb(target.clone());
    if tokio::fs::write(user_cover_marker(&directory), b"")
        .await
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    info!(
        id = %media.id,
        library = library_key,
        "Video cover image saved"
    );
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn web_subtitle_selection(
    State(state): State<AppState>,
    Query(query): Query<WebSubtitleSelectionQuery>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &query.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let subtitles = subtitle_tracks(&state, &media).await;
    let stream_id = selected_web_subtitle_stream_id(&state, &media, &subtitles);
    Json(serde_json::json!({ "streamId": stream_id })).into_response()
}

pub(crate) async fn web_subtitle_selection_socket(
    State(state): State<AppState>,
    Query(query): Query<WebSubtitleSelectionQuery>,
    upgrade: WebSocketUpgrade,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &query.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let part_id = plex_part_id(&media);
    let mut updates = web_subtitle_selection_broadcast().subscribe();
    let subtitles = subtitle_tracks(&state, &media).await;
    let stream_id = selected_web_subtitle_stream_id(&state, &media, &subtitles);
    upgrade
        .on_upgrade(move |mut socket| async move {
            let snapshot = serde_json::json!({ "streamId": stream_id });
            if socket
                .send(Message::Text(snapshot.to_string().into()))
                .await
                .is_err()
            {
                return;
            }
            let mut heartbeat = tokio::time::interval_at(
                tokio::time::Instant::now() + Duration::from_secs(30),
                Duration::from_secs(30),
            );
            loop {
                tokio::select! {
                    message = socket.recv() => match message {
                        Some(Ok(Message::Ping(payload))) => {
                            if socket.send(Message::Pong(payload)).await.is_err() {
                                break;
                            }
                        }
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                        Some(Ok(Message::Text(_) | Message::Binary(_) | Message::Pong(_))) => {}
                    },
                    update = updates.recv() => match update {
                        Ok((updated_part_id, stream_id)) if updated_part_id == part_id => {
                            let event = serde_json::json!({ "streamId": stream_id });
                            if socket.send(Message::Text(event.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        Ok(_) => {}
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            let stream_id =
                                selected_web_subtitle_stream_id(&state, &media, &subtitles);
                            let snapshot = serde_json::json!({ "streamId": stream_id });
                            if socket.send(Message::Text(snapshot.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    },
                    _ = heartbeat.tick() => {
                        if socket.send(Message::Ping(vec![b'?'].into())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        })
        .into_response()
}

pub(crate) async fn update_web_audio_selection(
    State(state): State<AppState>,
    Json(update): Json<WebAudioSelectionUpdate>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &update.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if update.stream_id != 0
        && !web_audio_tracks(&state, &media)
            .await
            .iter()
            .any(|track| track.stream_id == update.stream_id)
    {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let current = stored_plex_stream_selection(&state, &media).unwrap_or_default();
    save_plex_stream_selection(
        &state,
        &media,
        PlexStreamSelection {
            audio_stream_id: (update.stream_id != 0).then_some(update.stream_id),
            ..current
        },
    );
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn update_web_subtitle_selection(
    State(state): State<AppState>,
    Json(update): Json<WebSubtitleSelectionUpdate>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &update.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let external = external_subtitle_files(&media.path).await;
    let info = ensure_media_info(&state, &media)
        .await
        .unwrap_or_else(|| serde_json::json!({"media": {"track": []}}));
    if update.stream_id != 0 {
        let is_external = external
            .iter()
            .any(|path| plex_external_subtitle_id(&media, path) == update.stream_id);
        let is_translated = state.config.lock().ok().is_some_and(|config| {
            update.stream_id
                == plex_translated_subtitle_id(
                    &media,
                    &config.subtitle_language_primary,
                    &config.subtitle_language_secondary,
                )
        });
        let is_embedded = technical_tracks(&info).iter().any(|track| {
            technical_text(track, "@type") == Some("Text")
                && technical_track_id(track).saturating_add(1) == update.stream_id
        });
        let is_downloaded = state.db.lock().ok().is_some_and(|db| {
            crate::harbinger::subtitle_provider::downloaded_subtitle_for_stream(
                &db,
                update.stream_id,
            )
            .is_some_and(|stored| stored.media_id == media.id)
        });
        if !is_external && !is_embedded && !is_translated && !is_downloaded {
            return StatusCode::BAD_REQUEST.into_response();
        }
    }
    let selection = stored_plex_stream_selection(&state, &media).unwrap_or_default();
    save_plex_stream_selection(
        &state,
        &media,
        PlexStreamSelection {
            subtitle_stream_id: Some(update.stream_id),
            ..selection
        },
    );
    // Selecting another subtitle or off deletes the item's downloaded searched
    // subtitles (@rules.subtitles.delete_on_switch).
    crate::harbinger::subtitle_provider::apply_delete_on_switch(
        &state,
        &media,
        Some(update.stream_id),
    );
    let _ = web_subtitle_selection_broadcast().send((plex_part_id(&media), update.stream_id));
    StatusCode::NO_CONTENT.into_response()
}

pub(crate) async fn web_media_for_relative(
    state: &AppState,
    root: &std::path::Path,
    relative: &std::path::Path,
) -> Option<Media> {
    let path = web_path(state, root, relative).await.ok()?;
    if !path.is_file() {
        return None;
    }
    let media_index = media_snapshot(state);
    for media in media_index.iter() {
        if tokio::fs::canonicalize(&media.path)
            .await
            .is_ok_and(|candidate| candidate == path)
        {
            return Some(media.clone());
        }
    }
    None
}

pub(crate) async fn start_plex_auth(State(state): State<AppState>, headers: HeaderMap) -> Response {
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(client) => client,
        Err(_) => return settings_error("Could not initialize Plex authentication"),
    };
    let configured_server_name = server_name(&state);
    let auth_product = plex_auth_product(&state);
    let auth_client_identifier = plex_auth_client_identifier(&state);
    let Ok((signing_key, kid)) = plex_device_key(&state) else {
        return settings_error("Could not initialize Plex device authentication");
    };
    let response = match client
        .post(crate::net::endpoint("https://clients.plex.tv/api/v2/pins").as_str())
        .json(&serde_json::json!({
            "jwk": plex_device_jwk(&signing_key, &kid),
            "strong": true
        }))
        .header("Accept", "application/json")
        .header("X-Plex-Product", &auth_product)
        .header("X-Plex-Client-Identifier", &auth_client_identifier)
        .send()
        .await
    {
        Ok(response) => match response.error_for_status() {
            Ok(response) => response,
            Err(error) => {
                warn!(%error, "Plex PIN request was rejected");
                return settings_error("Plex.tv could not start sign-in");
            }
        },
        Err(error) => {
            warn!(%error, "Plex PIN request failed");
            return settings_error("Plex.tv could not be reached");
        }
    };
    let Ok(pin) = response.json::<PlexPinResponse>().await else {
        return settings_error("Plex.tv returned an invalid authentication response");
    };
    info!(client_identifier = %auth_client_identifier, product = "harbinger", server_name = %configured_server_name, "Created Plex sign-in PIN");
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let created_at = crate::clock::now_millis();
    if connection
        .execute(
            "DELETE FROM plex_auth WHERE created_at < ?1",
            [created_at.saturating_sub(30 * 60 * 1000)],
        )
        .is_err()
        || connection
            .execute(
                "INSERT OR REPLACE INTO plex_auth (id, code, created_at) VALUES (?1, ?2, ?3)",
                (pin.id, &pin.code, created_at),
            )
            .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let host = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("127.0.0.1:32400");
    let proto = headers
        .get("x-forwarded-proto")
        .and_then(|value| value.to_str().ok())
        .unwrap_or("http");
    let callback = format!("{proto}://{host}/settings/plex/callback?pin_id={}", pin.id);
    let link = plex_auth_url(
        &auth_client_identifier,
        &pin.code,
        &configured_server_name,
        &callback,
    );
    let mut response = Redirect::to(&link).into_response();
    refresh_web_session_cookie(&headers, &mut response);
    response
}

pub(crate) async fn disconnect_plex(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    let credentials = state.db.lock().ok().and_then(|connection| {
        connection
            .query_row(
                "SELECT plex_account_token FROM server_identity WHERE id = 1",
                [],
                |row| row.get::<_, Option<String>>(0),
            )
            .ok()
            .flatten()
            .map(|token| (token, state.machine_identifier.to_string()))
    });
    let Some((token, machine_identifier)) = credentials else {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "harbinger is not connected to Plex.tv",
        );
    };
    let client = reqwest::Client::new();
    let devices = match client
        .get(crate::net::endpoint("https://plex.tv/devices.xml").as_str())
        .header("Accept", "application/xml")
        .header("X-Plex-Product", "harbinger")
        .header("X-Plex-Client-Identifier", &machine_identifier)
        .header("X-Plex-Token", &token)
        .send()
        .await
    {
        Ok(response) => match response.error_for_status() {
            Ok(response) => response.text().await.ok(),
            Err(_) => None,
        },
        Err(_) => None,
    };
    if let Some(body) = devices {
        if let Some(device_id) = find_plex_device_id(&body, &machine_identifier) {
            let result = client
                .delete(
                    crate::net::endpoint(&format!("https://plex.tv/devices/{device_id}.xml"))
                        .as_str(),
                )
                .header("Accept", "application/xml")
                .header("X-Plex-Product", "harbinger")
                .header("X-Plex-Client-Identifier", &machine_identifier)
                .header("X-Plex-Token", &token)
                .send()
                .await;
            if !matches!(
                result.and_then(|response| response.error_for_status()),
                Ok(_)
            ) {
                return settings_action_error(
                    &headers,
                    StatusCode::BAD_REQUEST,
                    "Plex.tv refused to revoke harbinger",
                );
            }
        }
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if connection
        .execute(
            "UPDATE server_identity SET plex_account_token = NULL, claimed = 0, plex_last_error = NULL, plex_owner_name = NULL WHERE id = 1",
            [],
        )
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(
        &headers,
        "/settings?metadata_status=Disconnected%20and%20revoked%20from%20Plex.tv",
    )
}

#[derive(serde::Deserialize)]
pub(crate) struct PlexClaimForm {
    #[serde(default)]
    claim_code: String,
}

/// Claim this server with a claim code the operator pasted from plex.tv/claim.
/// The code is redeemed through the same shared helper a client-supplied
/// `/myplex/claim` code uses: redeeming the account-bound code is what
/// associates the server with the account on plex.tv (a self-issued code
/// exchanges successfully but leaves the server unclaimed — measured).
pub(crate) async fn claim_plex_with_code(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<PlexClaimForm>,
) -> Response {
    let claim_code = form.claim_code.trim();
    if claim_code.is_empty() {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Enter the claim code from plex.tv/claim.",
        );
    }
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(10))
        .build()
    {
        Ok(client) => client,
        Err(_) => {
            return settings_action_error(
                &headers,
                StatusCode::BAD_REQUEST,
                "Could not initialize Plex server claim",
            )
        }
    };
    let (server_token, claimed, claim_error) =
        match redeem_plex_claim_code(&state, &client, claim_code).await {
            Ok(result) => result,
            Err(error) => {
                warn!(error = %error, "Plex rejected the pasted claim code");
                return settings_action_error(
                    &headers,
                    StatusCode::BAD_REQUEST,
                    &format!("Plex rejected the claim code: {error}"),
                );
            }
        };
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if connection
        .execute(
            "UPDATE server_identity SET plex_account_token = ?1, claimed = ?2, plex_last_error = ?3 WHERE id = 1",
            (&server_token, claimed, claim_error.as_deref()),
        )
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    drop(connection);
    if claimed {
        let presence_state = state.clone();
        tokio::spawn(async move {
            let client = reqwest::Client::new();
            run_plex_presence(&client, &presence_state, &server_token).await;
        });
    }
    settings_action_response(&headers, "/settings")
}

pub(crate) async fn translation_settings_page() -> Response {
    Redirect::to("/settings#language-settings").into_response()
}

pub(crate) async fn save_translation_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<TranslationSettingsForm>,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let audio_language_primary = form
        .audio_language_primary
        .unwrap_or_else(|| config.audio_language_primary.clone())
        .trim()
        .to_ascii_lowercase();
    let audio_language_secondary = form
        .audio_language_secondary
        .unwrap_or_else(|| config.audio_language_secondary.clone().unwrap_or_default())
        .trim()
        .to_ascii_lowercase();
    let audio_language_secondary = (!audio_language_secondary.is_empty()
        && audio_language_secondary != "none")
        .then_some(audio_language_secondary);
    let subtitle_primary = form.language_primary.trim().to_ascii_lowercase();
    let subtitle_secondary = form.language_secondary.trim().to_ascii_lowercase();
    let supported = |language: &str| isolang::Language::from_639_1(language).is_some();
    let bilingual_enabled = subtitle_primary != "off" && form.bilingual_enabled;
    if !supported(&audio_language_primary)
        || audio_language_secondary
            .as_deref()
            .is_some_and(|language| !supported(language))
        || audio_language_secondary.as_deref() == Some(audio_language_primary.as_str())
        || (subtitle_primary != "off" && !supported(&subtitle_primary))
        || !supported(&subtitle_secondary)
        || (subtitle_primary != "off" && subtitle_primary == subtitle_secondary)
    {
        return (
            StatusCode::BAD_REQUEST,
            "Choose distinct supported languages for voice and subtitles",
        )
            .into_response();
    }
    config.audio_language_primary = audio_language_primary.clone();
    config.audio_language_secondary = audio_language_secondary;
    config.subtitle_language_primary = subtitle_primary.clone();
    config.subtitle_language_secondary = subtitle_secondary;
    config.bilingual_subtitles_enabled = bilingual_enabled;
    config
        .plex_account_preferences
        .insert("defaultAudioLanguage".to_owned(), audio_language_primary);
    config.plex_account_preferences.insert(
        "defaultSubtitleLanguage".to_owned(),
        subtitle_primary.clone(),
    );
    config
        .plex_account_preferences
        .insert("autoSelectAudio".to_owned(), "1".to_owned());
    config.plex_account_preferences.insert(
        "subtitleMode".to_owned(),
        if subtitle_primary == "off" { "0" } else { "2" }.to_owned(),
    );
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    store_config_settings(&state, &config);
    if !config.bilingual_subtitles_enabled {
        cancel_all_translation_jobs();
    }
    settings_action_response(&headers, "/settings#language-settings")
}

pub(crate) async fn save_skip_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<SkipSettingsForm>,
) -> Response {
    let (Some(skip_intro_mode), Some(skip_credits_mode)) = (
        parse_skip_mode(&form.skip_intro_mode),
        parse_skip_mode(&form.skip_credits_mode),
    ) else {
        return (
            StatusCode::BAD_REQUEST,
            "Choose Automatic, Manual, or Off for both skip settings",
        )
            .into_response();
    };
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    config.skip_intro_mode = skip_intro_mode;
    config.skip_credits_mode = skip_credits_mode;
    config.marker_detection_enabled = !form.marker_detection_disabled;
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(&headers, "/settings#skip-settings")
}

/// Subtitle search & download settings (@rules.subtitles.search_settings_persistence).
pub(crate) async fn save_subtitle_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<SubtitleSettingsForm>,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    // Blank keeps the saved key, like the TMDB token field.
    if let Some(key) = form.subtitle_provider_api_key {
        let key = key.trim().to_owned();
        config.subtitle_provider_api_key = (!key.is_empty()).then_some(key);
    }
    config.subtitle_automatic_download = form.subtitle_automatic_download;
    if let Some(score) = form.subtitle_minimum_score.as_deref() {
        config.subtitle_minimum_score =
            score.trim().parse().unwrap_or(config.subtitle_minimum_score);
    }
    config.subtitle_minimum_score = config.subtitle_minimum_score.clamp(0, 100);
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    store_config_settings(&state, &config);
    settings_action_response(&headers, "/settings#subtitle-search")
}

pub(crate) async fn settings_page() -> Response {
    // Settings renders client-side from /api/web/settings; the SPA shell
    // is all this route serves now (the legacy HTML settings builder was
    // retired in Phase 4).
    spa_shell_response()
}


pub(crate) async fn update_preferences(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<PreferencesForm>,
) -> Response {
    let requested_token = form
        .tmdb_bearer_token
        .as_deref()
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(str::to_owned);
    if let Some(token) = requested_token.as_deref() {
        let Ok(response) = reqwest::Client::new()
            .get(endpoint("https://api.themoviedb.org/3/configuration").as_str())
            .bearer_auth(token)
            .send()
            .await
        else {
            return settings_action_error(
                &headers,
                StatusCode::BAD_REQUEST,
                "TMDB could not be reached; token was not saved",
            );
        };
        if !response.status().is_success() {
            return settings_action_error(
                &headers,
                StatusCode::BAD_REQUEST,
                "TMDB rejected this bearer token; token was not saved",
            );
        }
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let token = requested_token.or_else(|| config.tmdb_bearer_token.clone());
    let previous_storage = config.metadata_storage.clone();
    let requested_storage = match form.metadata_storage.as_deref() {
        Some("media") => Some("media"),
        Some("config") => Some("config"),
        _ => None,
    };
    if let Some(storage) = requested_storage {
        config.metadata_storage = storage.to_owned();
    }
    config.tmdb_bearer_token = token;
    let new_storage = config.metadata_storage.clone();
    let token_saved = config.tmdb_bearer_token.is_some();
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    drop(config);
    let copied = if previous_storage != new_storage && form.copy_existing == Some(true) {
        match copy_metadata_storage(&state, &previous_storage, &new_storage) {
            Ok(count) => Some(count),
            Err(error) => {
                warn!(%error, "metadata storage copy failed");
                return settings_action_error(
                    &headers,
                    StatusCode::CONFLICT,
                    "Storage changed, but some existing metadata could not be copied",
                );
            }
        }
    } else {
        None
    };
    let location = match copied {
        Some(count) => format!("/settings?metadata_status=Copied%20{count}%20metadata%20items"),
        None if new_storage != previous_storage => {
            "/settings?metadata_status=Storage%20location%20changed".to_owned()
        }
        None if token_saved => "/settings?metadata_status=TMDB%20token%20accepted".to_owned(),
        _ => "/settings?metadata_status=TMDB%20token%20cleared".to_owned(),
    };
    settings_action_response(&headers, &location)
}

pub(crate) async fn update_server_name(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<ServerNameForm>,
) -> Response {
    let name = form.server_name.trim();
    if name.is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Server name must be 1–64 characters and contain no control characters",
        );
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if connection
        .execute(
            "UPDATE server_identity SET server_name = ?1 WHERE id = 1",
            [name],
        )
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if let Ok(mut current_name) = state.server_name.write() {
        *current_name = name.to_owned();
    }
    settings_action_response(&headers, "/settings?server_name_saved=true")
}

#[derive(Deserialize)]
pub(crate) struct BookMatchQuery {
    pub(crate) library: Option<usize>,
    pub(crate) folder: Option<usize>,
    pub(crate) item_id: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) query: Option<String>,
    pub(crate) author: Option<String>,
    pub(crate) provider: Option<String>,
}

#[derive(Deserialize)]
pub(crate) struct BookMatchSelection {
    pub(crate) library: Option<usize>,
    pub(crate) folder: Option<usize>,
    pub(crate) item_id: Option<String>,
    pub(crate) path: Option<String>,
    pub(crate) provider: Option<String>,
    pub(crate) id: Option<String>,
    #[serde(default)]
    pub(crate) keep_cover: bool,
}

async fn audiobook_item_for_match(
    state: &AppState,
    library_index: usize,
    folder: Option<usize>,
    relative: &std::path::Path,
) -> Option<crate::audiobookshelf::catalog::Item> {
    let root = selected_library_folder_root(state, Some(library_index), folder);
    let requested = web_path(state, &root, relative).await.ok()?;
    crate::audiobookshelf::catalog::Catalog::load_async(state)
        .await
        .find_item_path(library_index, relative, &root, &requested)
        .cloned()
}

pub(crate) fn manual_search_author(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|author| !author.is_empty())
        .map(str::to_owned)
        .unwrap_or_default()
}

fn book_match_client() -> Option<reqwest::Client> {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
}

pub(crate) async fn book_match_search(
    State(state): State<AppState>,
    Query(query): Query<BookMatchQuery>,
) -> Response {
    let catalog = crate::books::catalog::Catalog::load_async(&state).await;
    let item_id = query
        .item_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let resolved =
        crate::books::api::resolve_book(&catalog, item_id, query.library, query.path.as_deref());
    // The item id is the address of a match request (@rules.harbinger.
    // media_artwork_ids): an audiobook id — nav id or full stable id —
    // resolves on its own, so the detail page, which carries the id alone,
    // can search without a library index or a path.
    if resolved.is_none() {
        if let Some(id) = item_id {
            if let Some((item, ..)) = audiobook_item_for_id(&state, id).await {
                return audiobook_match_search_response(&item, &query).await;
            }
        }
    }
    let Some(library_index) = resolved
        .as_ref()
        .map(|book| book.library_index)
        .or(query.library)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let library_kind = state.config.lock().ok().and_then(|config| {
        config
            .libraries
            .get(library_index)
            .map(|library| library.kind.clone())
    });
    if library_kind
        .as_deref()
        .is_some_and(crate::harbinger::is_book_library)
    {
        let Some(book) = resolved else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let title = query
            .query
            .as_deref()
            .map(str::trim)
            .filter(|title| !title.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| book.title.clone());
        let author = manual_search_author(query.author.as_deref());
        let Some(client) = book_match_client() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut provider = query
            .provider
            .as_deref()
            .and_then(crate::audiobookshelf::providers::Provider::from_key)
            .unwrap_or(crate::audiobookshelf::providers::Provider::GoogleBooks);
        let mut results =
            crate::audiobookshelf::providers::search(provider, &client, &title, &author).await;
        let mut warning = None;
        if results.is_empty() && provider == crate::audiobookshelf::providers::Provider::GoogleBooks
        {
            let fallback = crate::audiobookshelf::providers::search(
                crate::audiobookshelf::providers::Provider::OpenLibrary,
                &client,
                &title,
                &author,
            )
            .await;
            if fallback.is_empty() {
                warning = Some(
                    "Google Books returned no results. It may be rate-limited; try Open Library or another provider.",
                );
            } else {
                provider = crate::audiobookshelf::providers::Provider::OpenLibrary;
                results = fallback;
                warning =
                    Some("Google Books returned no results; showing Open Library results instead.");
            }
        }
        info!(
            provider = provider.key(),
            title = %title,
            author = %author,
            result_count = results.len(),
            "Ebook match search finished"
        );
        return Json(serde_json::json!({
            "results": results,
            "provider": provider.key(),
            "warning": warning
        }))
        .into_response();
    }
    // Legacy fallback: the audiobook addressed by library/folder/path. The id
    // resolution above is the primary address; the path stays readable so
    // pre-id callers keep working.
    let Some(relative) = query.path.as_deref().and_then(clean_relative_path) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(item) = audiobook_item_for_match(&state, library_index, query.folder, &relative).await
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    audiobook_match_search_response(&item, &query).await
}

/// The audiobook side of the match search: title/author overrides and the
/// provider search. Shared by the id-based and the legacy path-based
/// resolution so both addresses behave identically.
async fn audiobook_match_search_response(
    item: &crate::audiobookshelf::catalog::Item,
    query: &BookMatchQuery,
) -> Response {
    let title = query
        .query
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or(item.title.as_str())
        .to_owned();
    let stored_author = item.metadata.authors.join(", ");
    let mut author = query
        .author
        .as_deref()
        .map(str::trim)
        .filter(|author| !author.is_empty() && !author.eq_ignore_ascii_case("unknown"))
        .map(str::to_owned)
        .unwrap_or_else(|| stored_author.clone());
    if title != item.title
        && !stored_author.is_empty()
        && (author == stored_author || author.eq_ignore_ascii_case("unknown"))
    {
        author.clear();
    }
    let Some(client) = book_match_client() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let provider = query
        .provider
        .as_deref()
        .and_then(crate::audiobookshelf::providers::Provider::from_key)
        .unwrap_or(crate::audiobookshelf::providers::Provider::Audible);
    let results =
        crate::audiobookshelf::providers::search(provider, &client, &title, &author).await;
    info!(
        provider = provider.key(),
        title = %title,
        author = %author,
        result_count = results.len(),
        "Book match search finished"
    );
    Json(serde_json::json!({ "results": results })).into_response()
}

pub(crate) async fn book_match_select(
    State(state): State<AppState>,
    Json(selection): Json<BookMatchSelection>,
) -> Response {
    let catalog = crate::books::catalog::Catalog::load_async(&state).await;
    let item_id = selection
        .item_id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty());
    let resolved = crate::books::api::resolve_book(
        &catalog,
        item_id,
        selection.library,
        selection.path.as_deref(),
    );
    // The item id addresses an audiobook on its own, exactly as in the match
    // search (@rules.harbinger.media_artwork_ids): the detail page's select
    // carries the id without a library index or a path.
    let audiobook = if resolved.is_none() {
        if let Some(id) = item_id {
            audiobook_item_for_id(&state, id).await
        } else {
            None
        }
    } else {
        None
    };
    let Some(library_index) = resolved
        .as_ref()
        .map(|book| book.library_index)
        .or(audiobook.as_ref().map(|(_, library, ..)| *library))
        .or(selection.library)
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let provider = selection
        .provider
        .as_deref()
        .and_then(crate::audiobookshelf::providers::Provider::from_key)
        .unwrap_or(crate::audiobookshelf::providers::Provider::Audible);
    let Some(provider_id) = selection
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "A provider result id is required." })),
        )
            .into_response();
    };
    if provider == crate::audiobookshelf::providers::Provider::Audible
        && (provider_id.len() != 10
            || !provider_id
                .chars()
                .all(|character| character.is_ascii_alphanumeric()))
    {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "A valid Audible ASIN is required." })),
        )
            .into_response();
    }
    let library_kind = state.config.lock().ok().and_then(|config| {
        config
            .libraries
            .get(library_index)
            .map(|library| library.kind.clone())
    });
    if library_kind
        .as_deref()
        .is_some_and(crate::harbinger::is_book_library)
    {
        let Some(book) = resolved else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let Some(client) = book_match_client() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let Some(matched) =
            crate::audiobookshelf::providers::lookup(provider, &client, provider_id).await
        else {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "error": "The provider could not load that book." })),
            )
                .into_response();
        };
        if !crate::books::metadata::persist_match(
            &state,
            &book,
            &matched,
            &client,
            !selection.keep_cover,
            true,
            false,
        )
        .await
        {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({ "error": "Could not save the matched metadata." })),
            )
                .into_response();
        }
        crate::books::catalog::invalidate_cache();
        crate::books::catalog::refresh_in_background(state.clone());
        info!(
            library = library_index,
            title = %matched.title,
            provider = provider.key(),
            "Ebook match saved"
        );
        return Json(serde_json::json!({ "ok": true, "title": matched.title })).into_response();
    }
    let item = match audiobook {
        Some((item, ..)) => item,
        None => {
            // Legacy fallback: the audiobook addressed by library/folder/path.
            let Some(relative) = selection.path.as_deref().and_then(clean_relative_path) else {
                return StatusCode::BAD_REQUEST.into_response();
            };
            match audiobook_item_for_match(&state, library_index, selection.folder, &relative).await
            {
                Some(item) => item,
                None => return StatusCode::NOT_FOUND.into_response(),
            }
        }
    };
    let client = match reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(format!("harbinger/{}", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(book) = crate::audiobookshelf::providers::lookup(provider, &client, provider_id).await
    else {
        return (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({ "error": "The provider could not load that book." })),
        )
            .into_response();
    };
    if !crate::audiobookshelf::matching::persist_match(
        &client,
        &state,
        library_index,
        &item,
        &book,
        !selection.keep_cover,
        true,
    )
    .await
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Could not save the matched metadata." })),
        )
            .into_response();
    }
    crate::audiobookshelf::catalog::invalidate_cache();
    info!(
        library = library_index,
        title = %book.title,
        provider = provider.key(),
        provider_id = %book.provider_id,
        "Audiobook match selected"
    );
    Json(serde_json::json!({
        "success": true,
        "title": book.title,
        "provider": provider.key(),
        "id": book.provider_id
    }))
    .into_response()
}

pub(crate) async fn tv_match_search(
    State(state): State<AppState>,
    Query(query): Query<TvMatchSearchQuery>,
) -> Response {
    let (library, _, _, title, _) = match tv_match_target(&state, query.library, &query.path) {
        Ok(target) => target,
        Err(error) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({"error": error})),
            )
                .into_response()
        }
    };
    let search = query.query.trim();
    if search.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Enter a search title"})),
        )
            .into_response();
    }
    let token = state
        .config
        .lock()
        .ok()
        .and_then(|config| config.tmdb_bearer_token.clone())
        .filter(|token| !token.trim().is_empty());
    let Some(token) = token else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Add a TMDB bearer token in Settings first"})),
        )
            .into_response();
    };
    let media_kind = if library.kind == "tv" { "tv" } else { "movie" };
    info!(library = %library.name, title = %title, query = search, "metadata fix-match search started");
    let response = match reqwest::Client::new()
        .get(endpoint(&format!("https://api.themoviedb.org/3/search/{media_kind}")).as_str())
        .bearer_auth(token)
        .query(&[("query", search), ("language", "en-US")])
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => {
            warn!(library = %library.name, show = %title, error = %error, "TV fix-match search request failed");
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB search request failed"})),
            )
                .into_response();
        }
    };
    let status = response.status();
    if !status.is_success() {
        warn!(library = %library.name, show = %title, status = status.as_u16(), "TV fix-match search returned an error status");
        return (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"error": format!("TMDB returned {status}")})),
        )
            .into_response();
    }
    let payload = match response.json::<serde_json::Value>().await {
        Ok(payload) => payload,
        Err(error) => {
            warn!(library = %library.name, show = %title, error = %error, "TV fix-match search response was invalid");
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB search response was invalid"})),
            )
                .into_response();
        }
    };
    let results = payload
        .get("results")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|result| {
            let id = result.get("id")?.as_i64()?;
            Some(serde_json::json!({
                "id": id,
                "title": result.get(if media_kind == "tv" { "name" } else { "title" }).and_then(serde_json::Value::as_str).unwrap_or("Untitled"),
                "first_air_date": result.get(if media_kind == "tv" { "first_air_date" } else { "release_date" }).and_then(serde_json::Value::as_str).unwrap_or(""),
                "overview": result.get("overview").and_then(serde_json::Value::as_str).unwrap_or(""),
                "poster_path": result.get("poster_path").and_then(serde_json::Value::as_str),
            }))
        })
        .take(20)
        .collect::<Vec<_>>();
    info!(library = %library.name, show = %title, result_count = results.len(), "TV fix-match search finished");
    Json(serde_json::json!({"results": results})).into_response()
}

pub(crate) async fn tv_match_select(
    State(state): State<AppState>,
    Json(selection): Json<TvMatchSelection>,
) -> Response {
    let (library, root, media_directory, title, media_items) =
        match tv_match_target(&state, selection.library, &selection.path) {
            Ok(target) => target,
            Err(error) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({"error": error})),
                )
                    .into_response();
            }
        };
    if selection.tmdb_id <= 0 {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Invalid TMDB result"})),
        )
            .into_response();
    }
    let config = match state.config.lock() {
        Ok(config) => config.clone(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(token) = config
        .tmdb_bearer_token
        .filter(|token| !token.trim().is_empty())
    else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"error": "Add a TMDB bearer token in Settings first"})),
        )
            .into_response();
    };
    let media_kind = if library.kind == "tv" { "tv" } else { "movie" };
    info!(library = %library.name, title = %title, tmdb_id = selection.tmdb_id, "metadata fix-match selection started");
    let client = reqwest::Client::new();
    let response = match client
        .get(
            endpoint(&format!(
                "https://api.themoviedb.org/3/{media_kind}/{}",
                selection.tmdb_id
            ))
            .as_str()
        )
        .bearer_auth(&token)
        .query(&[("language", "en-US")])
        .send()
        .await
    {
        Ok(response) => response,
        Err(error) => {
            warn!(library = %library.name, show = %title, error = %error, "TV fix-match details request failed");
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB details request failed"})),
            )
                .into_response();
        }
    };
    let status = response.status();
    if !status.is_success() {
        warn!(library = %library.name, show = %title, status = status.as_u16(), "TV fix-match details returned an error status");
        return (
            StatusCode::BAD_GATEWAY,
            Json(serde_json::json!({"error": format!("TMDB returned {status}")})),
        )
            .into_response();
    }
    let metadata = match response.json::<serde_json::Value>().await {
        Ok(metadata)
            if metadata.get("id").and_then(serde_json::Value::as_i64)
                == Some(selection.tmdb_id) =>
        {
            metadata
        }
        Ok(_) => {
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB returned a different show"})),
            )
                .into_response()
        }
        Err(error) => {
            warn!(library = %library.name, show = %title, error = %error, "TV fix-match details response was invalid");
            return (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({"error": "TMDB details response was invalid"})),
            )
                .into_response();
        }
    };
    if media_kind == "tv" {
        // A TV fix match rewrites the show record — the single source of
        // truth for the series — and refreshes its season/episode facts.
        let section = selection.library + 1;
        let sidecar_mode = config.metadata_storage == "media";
        let Some(show_relative) = media_directory.strip_prefix(&root).ok() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let mut record = crate::harbinger::metadata_records::read_show_record(
            &state,
            section,
            &root,
            &media_directory,
        )
        .unwrap_or_else(|| {
            crate::harbinger::metadata_records::ShowRecord::new(
                crate::harbinger::metadata_records::show_id_for(section, show_relative),
                title.clone(),
            )
        });
        record.apply_tmdb_show(&metadata);
        super::apply_group_episodes(&mut record, &root, &media_items);
        if crate::harbinger::metadata_records::write_show_record(
            &state,
            section,
            &root,
            &media_directory,
            &record,
        )
        .is_err()
        {
            warn!(library = %library.name, title = %title, "Fix-match metadata could not be saved");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
        super::mark_tv_show_matched(&state, section, show_relative, &record.title);
        if let Err(error) = download_tmdb_artwork(
            &client,
            &token,
            &root,
            &media_directory,
            &database_media_key(section, &media_items[0].id),
            &metadata,
            &state,
            true,
        )
        .await
        {
            warn!(library = %library.name, title = %title, error = %error, "Fix-match artwork download failed");
        }
        if let Err(error) = ensure_tv_season_metadata(
            &state,
            &client,
            &token,
            &root,
            &media_directory,
            &media_items,
            section,
            &mut record,
            sidecar_mode,
            true,
            true,
        )
        .await
        {
            warn!(library = %library.name, title = %title, error = %error, "TV season metadata update failed");
        }
        info!(library = %library.name, title = %title, tmdb_id = selection.tmdb_id, "metadata fix-match selection saved");
        return Json(serde_json::json!({"ok": true})).into_response();
    }
    if config.metadata_storage == "media" {
        if let Err(error) =
            store_metadata_sidecar(&root, &media_directory, &title, &media_items[0], &metadata)
                .await
        {
            warn!(library = %library.name, title = %title, error = %error, "Fix-match metadata could not be saved");
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    } else {
        for media in &media_items {
            let media_key = database_media_key(selection.library + 1, &media.id);
            if !write_config_metadata(&state, &media_key, &metadata) {
                warn!(library = %library.name, title = %title, media = %media.path.display(), "Fix-match metadata could not be saved");
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
        }
    }
    if let Err(error) = download_tmdb_artwork(
        &client,
        &token,
        &root,
        &media_directory,
        &database_media_key(selection.library + 1, &media_items[0].id),
        &metadata,
        &state,
        true,
    )
    .await
    {
        warn!(library = %library.name, title = %title, error = %error, "Fix-match artwork download failed");
    }
    info!(library = %library.name, title = %title, tmdb_id = selection.tmdb_id, "metadata fix-match selection saved");
    Json(serde_json::json!({"ok": true})).into_response()
}

pub(crate) async fn scan_media_metadata(
    State(state): State<AppState>,
    Form(form): Form<MediaScanForm>,
) -> Response {
    let library_id = form.library.unwrap_or(0);
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(library_id) else {
        return settings_error("Library does not exist");
    };
    if !is_metadata_library(&library.kind) {
        return settings_error("TMDB matching is not available for this library type");
    }
    let sidecar_mode = config.metadata_storage == "media";
    let Some(token) = config
        .tmdb_bearer_token
        .as_deref()
        .filter(|token| !token.is_empty())
    else {
        return settings_error("Add a TMDB bearer token in Settings before matching media");
    };
    let Some(relative) = clean_relative_path(form.path.as_str()) else {
        return settings_error("Media path is invalid");
    };
    let Some(root) = library.folders.first() else {
        return settings_error("Library has no folders");
    };
    let path = match web_path(&state, root, &relative).await {
        Ok(path)
            if path.is_file()
                && crate::harbinger::images::library_item_type(&library.kind, &path).is_some() =>
        {
            path
        }
        _ => return settings_error("Media file does not exist"),
    };
    let Ok(files) = scan_media(root, &library.kind).await else {
        return settings_error("Library could not be scanned");
    };
    let Some(media) = files.into_iter().find(|media| media.path == path) else {
        return settings_error("Media file is not in the selected library");
    };
    let kind = if library.kind == "tv" { "tv" } else { "movie" };
    let title = metadata_search_title(form.title.trim());
    if title.is_empty() {
        return settings_error("A match title is required");
    }
    let client = reqwest::Client::new();
    let Ok(response) = client
        .get(endpoint(&format!("https://api.themoviedb.org/3/search/{kind}")).as_str())
        .bearer_auth(token)
        .query(&[
            ("query", title.as_str()),
            ("include_adult", "false"),
            ("language", "en-US"),
        ])
        .send()
        .await
    else {
        return settings_error("TMDB could not be reached");
    };
    let Ok(payload) = response.json::<serde_json::Value>().await else {
        return settings_error("TMDB returned an invalid response");
    };
    let Some(result) = payload
        .get("results")
        .and_then(|results| results.as_array())
        .and_then(|results| results.first())
    else {
        return settings_error("No metadata match was found");
    };
    if kind == "tv" {
        // A single-file TV match updates the show record owning the file —
        // episode files never carry echo copies of show metadata.
        let section = library_id + 1;
        let group_path = metadata_group_path(root, &media.path, kind);
        let Some(show_directory) = super::tv_group_show_directory(&group_path) else {
            return settings_error("Could not resolve the TV show folder");
        };
        let Ok(show_relative) = show_directory.strip_prefix(root.as_path()) else {
            return settings_error("Could not resolve the TV show folder");
        };
        let mut record = crate::harbinger::metadata_records::read_show_record(
            &state,
            section,
            root,
            &show_directory,
        )
        .unwrap_or_else(|| {
            crate::harbinger::metadata_records::ShowRecord::new(
                crate::harbinger::metadata_records::show_id_for(section, show_relative),
                title.clone(),
            )
        });
        record.apply_tmdb_show(&result);
        if crate::harbinger::metadata_records::write_show_record(
            &state,
            section,
            root,
            &show_directory,
            &record,
        )
        .is_err()
        {
            return settings_error("Could not write matched metadata");
        }
        super::mark_tv_show_matched(&state, section, show_relative, &record.title);
        let media_key = database_media_key(section, &media.id);
        let _ = download_tmdb_artwork(
            &client,
            token,
            root,
            &show_directory,
            &media_key,
            &result,
            &state,
            true,
        )
        .await;
        let parent = relative.parent().unwrap_or(std::path::Path::new(""));
        return Redirect::to(&format!(
            "/?library={library_id}&path={}",
            url_encode(&parent.to_string_lossy())
        ))
        .into_response();
    }
    let media_key = database_media_key(library_id + 1, &media.id);
    let group_path = metadata_group_path(root, &media.path, kind);
    if !sidecar_mode && !write_config_metadata(&state, &media_key, result) {
        return settings_error("Could not write matched metadata to the config-folder sidecar");
    }
    if sidecar_mode
        && store_metadata_sidecar(root, &group_path, &title, &media, result)
            .await
            .is_err()
    {
        return settings_error("Could not write matched metadata to the media-folder sidecar");
    }
    let _ = download_tmdb_artwork(
        &client,
        token,
        root,
        &group_path,
        &media_key,
        result,
        &state,
        true,
    )
    .await;
    let parent = relative.parent().unwrap_or(std::path::Path::new(""));
    Redirect::to(&format!(
        "/?library={library_id}&path={}",
        url_encode(&parent.to_string_lossy())
    ))
    .into_response()
}

pub(crate) fn settings_error(message: &str) -> Response {
    let location = format!("/settings?error={}", url_encode(message));
    Redirect::to(&location).into_response()
}

pub(crate) fn is_async_settings_action(headers: &HeaderMap) -> bool {
    headers
        .get("X-Mplex-Async")
        .and_then(|value| value.to_str().ok())
        == Some("1")
}

pub(crate) fn settings_action_error(
    headers: &HeaderMap,
    status: StatusCode,
    message: &str,
) -> Response {
    if is_async_settings_action(headers) {
        (status, message.to_owned()).into_response()
    } else {
        settings_error(message)
    }
}

pub(crate) fn settings_action_response(headers: &HeaderMap, redirect: &str) -> Response {
    if is_async_settings_action(headers) {
        StatusCode::NO_CONTENT.into_response()
    } else {
        Redirect::to(redirect).into_response()
    }
}

/// Async settings actions answer with a short plain-text confirmation the
/// settings UI flashes at the top of the page; regular form posts still
/// follow the redirect. Scan actions use this so the user always sees that
/// the command was noticed, even when it finishes in milliseconds.
pub(crate) fn settings_action_message(
    headers: &HeaderMap,
    redirect: &str,
    message: &str,
) -> Response {
    if is_async_settings_action(headers) {
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
            message.to_owned(),
        )
            .into_response()
    } else {
        Redirect::to(redirect).into_response()
    }
}

pub(crate) fn library_form_error(message: &str) -> Response {
    Redirect::to(&format!(
        "/settings?add_library=true&error={}",
        url_encode(message)
    ))
    .into_response()
}

pub(crate) fn library_form_response(headers: &HeaderMap, message: &str) -> Response {
    if is_async_settings_action(headers) {
        (StatusCode::BAD_REQUEST, message.to_owned()).into_response()
    } else {
        library_form_error(message)
    }
}

/// One visible subfolder of a browsed directory.
struct BrowseFolder {
    name: String,
    path: PathBuf,
}

/// Why a browse request could not be listed.
enum BrowseError {
    NotFound,
    NotDirectory,
    Forbidden,
}

fn browse_error_response(error: BrowseError) -> Response {
    match error {
        BrowseError::NotFound => (StatusCode::NOT_FOUND, "Directory does not exist").into_response(),
        BrowseError::NotDirectory => (StatusCode::BAD_REQUEST, "Path is not a directory").into_response(),
        BrowseError::Forbidden => StatusCode::FORBIDDEN.into_response(),
    }
}

/// Resolve a browse path (defaulting to the current directory) and list its
/// visible subfolders, sorted case-insensitively by name. The single listing
/// decision behind both the settings HTML browser and the `/api/web/browse`
/// JSON surface; each surface renders the result in its own shape.
async fn browse_listing(
    path: Option<&str>,
) -> Result<(PathBuf, Vec<BrowseFolder>), BrowseError> {
    let directory = path
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/")));
    let Ok(metadata) = tokio::fs::metadata(&directory).await else {
        return Err(BrowseError::NotFound);
    };
    if !metadata.is_dir() {
        return Err(BrowseError::NotDirectory);
    }
    let mut entries = match tokio::fs::read_dir(&directory).await {
        Ok(entries) => entries,
        Err(_) => return Err(BrowseError::Forbidden),
    };
    let mut folders = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        if entry.file_type().await.is_ok_and(|kind| kind.is_dir()) {
            folders.push(BrowseFolder { name, path });
        }
    }
    folders.sort_by(|left, right| {
        left.name.to_ascii_lowercase().cmp(&right.name.to_ascii_lowercase())
    });
    Ok((directory, folders))
}

pub(crate) async fn settings_browse(Query(query): Query<BrowseQuery>) -> Response {
    let at_root = query.path.is_none();
    let (directory, folders) = match browse_listing(query.path.as_deref()).await {
        Ok(listing) => listing,
        Err(error) => return browse_error_response(error),
    };
    let parent = directory.parent().unwrap_or(&directory);
    let items = folders
        .iter()
        .map(|folder| {
            let encoded = url_encode(&folder.path.to_string_lossy());
            format!(
                "<li class=\"folder\"><span class=\"folder-name\">📁 {}</span><span><a class=\"open\" href=\"/settings/browse?path={}\">Open</a><a class=\"choose\" href=\"/settings?folder={}\">Choose</a></span></li>",
                html(&folder.name), encoded, encoded
            )
        })
        .collect::<String>();
    let shortcuts = if at_root {
        let candidates = [
            std::env::current_dir().ok(),
            Some(PathBuf::from("/Users")),
            Some(PathBuf::from("/Volumes")),
            Some(PathBuf::from("/home")),
            Some(PathBuf::from("/mnt")),
            Some(PathBuf::from("/media")),
        ];
        candidates
            .into_iter()
            .flatten()
            .filter(|path| path.is_dir())
            .map(|path| {
                format!(
                    "<a class=\"shortcut\" href=\"/settings/browse?path={}\">📂 {}</a>",
                    url_encode(&path.to_string_lossy()),
                    html(&path.to_string_lossy())
                )
            })
            .collect::<String>()
    } else {
        String::new()
    };
    let page = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><link rel="icon" href="/favicon.ico" sizes="any"><title>Choose folder · harbinger</title><style>body {{ margin: 0; padding: 2rem; color: #f9fafb; background: #111827; font-family: system-ui, sans-serif; }} main {{ max-width: 820px; margin: auto; }} a {{ color: #93c5fd; }} .toolbar {{ display: flex; flex-wrap: wrap; gap: .6rem; margin: 1.2rem 0; }} .shortcut, .action {{ display: inline-block; padding: .6rem .8rem; border: 1px solid #374151; border-radius: .5rem; text-decoration: none; background: #1f2937; }} .folder-list {{ padding: 0; list-style: none; border: 1px solid #374151; border-radius: .6rem; overflow: hidden; }} .folder {{ display: flex; justify-content: space-between; gap: 1rem; padding: .8rem 1rem; border-bottom: 1px solid #374151; }} .folder:last-child {{ border-bottom: 0; }} .open {{ margin-right: 1rem; }} code, .note {{ color: #9ca3af; overflow-wrap: anywhere; }} </style></head><body><main><p><a href="/settings">← Back to Settings</a></p><h1>Choose a media folder</h1><p class="note">Pick a folder on the harbinger server. You can add more folders to the same library after this.</p><p><strong>Current folder:</strong> <code>{}</code></p><div class="toolbar"><a class="action" href="/settings/browse?path={}">⬆ Parent</a><a class="action" href="/settings?folder={}">Choose this folder</a></div>{}<ul class="folder-list">{}</ul></main></body></html>"#,
        html(&directory.to_string_lossy()),
        url_encode(&parent.to_string_lossy()),
        url_encode(&directory.to_string_lossy()),
        shortcuts,
        items
    );
    let page = page.replace(
        "</body>",
        "<script>document.addEventListener('click',event=>{const link=event.target.closest?.('a.choose, .toolbar a.action[href*=\\\"/settings?folder=\\\"]');if(!link||window.parent===window)return;event.preventDefault();const path=new URL(link.href,location.origin).searchParams.get('folder');window.parent.postMessage({type:'mplex-folder-selected',path},location.origin);});document.addEventListener('keydown',event=>{if(event.key!=='Escape'||window.parent===window)return;event.preventDefault();window.parent.postMessage({type:'mplex-folder-picker-close'},location.origin);});</script></body>",
    );
    Html(add_build_info_footer(page)).into_response()
}

pub(crate) async fn create_library(
    State(state): State<AppState>,
    headers: HeaderMap,
    RawForm(raw): RawForm,
) -> Response {
    let fields = match serde_urlencoded::from_bytes::<Vec<(String, String)>>(&raw) {
        Ok(fields) => fields,
        Err(_) => return library_form_response(&headers, "Invalid library form"),
    };
    let mut name = String::new();
    let mut kind = String::new();
    let mut paths = Vec::new();
    for (key, value) in fields {
        match key.as_str() {
            "name" => name = value,
            "kind" => kind = value,
            "path" | "path[]" => paths.push(value),
            _ => {}
        }
    }
    let kind = match kind.as_str() {
        "movie" | "tv" | "images" | "audiobooks" | "books" | "other" => kind,
        _ => return library_form_response(&headers, "Invalid library type"),
    };
    let name = name.trim();
    if name.is_empty() {
        return library_form_response(&headers, "Library name is required");
    }
    if paths.is_empty() {
        return library_form_response(&headers, "At least one folder is required");
    }
    let mut canonical_paths = Vec::with_capacity(paths.len());
    for value in paths
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
    {
        let Ok(path_metadata) = tokio::fs::metadata(value).await else {
            return library_form_response(
                &headers,
                &format!("Directory does not exist: {}", value),
            );
        };
        if !path_metadata.is_dir() {
            return library_form_response(&headers, &format!("Not a directory: {}", value));
        }
        let Ok(path) = tokio::fs::canonicalize(value).await else {
            return library_form_response(
                &headers,
                &format!("Directory could not be resolved: {}", value),
            );
        };
        if !canonical_paths.contains(&path) {
            canonical_paths.push(path);
        }
    }
    if canonical_paths.is_empty() {
        return library_form_response(&headers, "At least one folder is required");
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if config.libraries.iter().any(|library| library.name == name) {
        return library_form_response(&headers, "A library with that name already exists");
    }
    config.libraries.push(ConfigLibrary {
        name: name.to_owned(),
        kind,
        enabled: true,
        folders: canonical_paths,
        show_recently_added: true,
        show_continue_watching: true,
        scan_enabled: true,
        scan_interval_value: default_scan_interval_value(),
        scan_interval_unit: default_scan_interval_unit(),
        plex_agent: None,
        plex_scanner: None,
        plex_language: None,
        metadata_agent_provider_group_id: None,
        plex_preferences: None,
    });
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if sync_config_libraries(&connection, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(
        &headers,
        &format!(
            "/settings?library_created=true&add_library=true&library_open={}",
            config.libraries.len() - 1
        ),
    )
}

pub(crate) async fn add_library_folder(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LibraryFolderForm>,
) -> Response {
    let requested = PathBuf::from(form.path.trim());
    let Ok(metadata) = tokio::fs::metadata(&requested).await else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Directory does not exist");
    };
    if !metadata.is_dir() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Path is not a directory");
    }
    let Ok(path) = tokio::fs::canonicalize(requested).await else {
        return settings_action_error(
            &headers,
            StatusCode::NOT_FOUND,
            "Directory could not be resolved",
        );
    };
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get_mut(form.library_id as usize) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    if library.folders.iter().any(|folder| folder == &path) {
        return settings_action_response(
            &headers,
            &format!("/settings?library_open={}", form.library_id),
        );
    }
    library.folders.push(path);
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if sync_config_libraries(&connection, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(
        &headers,
        &format!("/settings?library_open={}", form.library_id),
    )
}

pub(crate) async fn remove_library_folder(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<RemoveLibraryFolderForm>,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(form.library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    let Some(folder) = library.folders.get(form.folder_index) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Folder does not exist");
    };
    let path = folder.to_string_lossy().into_owned();
    if path != form.path {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "Folder list changed. Reload and try again",
        );
    }
    let library_name = library.name.clone();
    let mut updated_config = config.clone();
    updated_config.libraries[form.library_id]
        .folders
        .remove(form.folder_index);

    let Ok(mut connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(transaction) = connection.transaction() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if transaction
        .execute(
            "DELETE FROM library_folders WHERE library_id = (SELECT id FROM library_groups WHERE name = ?1) AND path = ?2",
            (&library_name, &path),
        )
        .is_err()
        || transaction
            .execute(
                "UPDATE library_groups SET updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?1",
                [&library_name],
            )
            .is_err()
        || update_library_catalog_timestamp(&transaction).is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if save_config(&state.config_path, &updated_config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if transaction.commit().is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    *config = updated_config;
    settings_action_response(
        &headers,
        &format!("/settings?library_open={}", form.library_id),
    )
}

pub(crate) async fn edit_library_folder(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<EditLibraryFolderForm>,
) -> Response {
    let requested = PathBuf::from(form.new_path.trim());
    if requested.as_os_str().is_empty() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Folder path is required");
    }
    let Ok(metadata) = tokio::fs::metadata(&requested).await else {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Directory does not exist",
        );
    };
    if !metadata.is_dir() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Path is not a directory");
    }
    let Ok(new_path) = tokio::fs::canonicalize(requested).await else {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Directory could not be resolved",
        );
    };

    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(form.library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    let Some(folder) = library.folders.get(form.folder_index) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Folder does not exist");
    };
    let old_path = folder.to_string_lossy().into_owned();
    if old_path != form.old_path {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "Folder list changed. Reload and try again",
        );
    }
    if new_path == PathBuf::from(&old_path) {
        return settings_action_response(
            &headers,
            &format!("/settings?library_open={}", form.library_id),
        );
    }
    if library.folders.iter().any(|folder| folder == &new_path) {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "That folder is already in this library",
        );
    }
    let library_name = library.name.clone();
    let mut updated_config = config.clone();
    updated_config.libraries[form.library_id].folders[form.folder_index] = new_path.clone();

    let Ok(mut connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(transaction) = connection.transaction() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if transaction
        .execute(
            "UPDATE library_folders SET path = ?1 WHERE library_id = (SELECT id FROM library_groups WHERE name = ?2) AND path = ?3",
            (new_path.to_string_lossy().into_owned(), &library_name, &old_path),
        )
        .is_err()
        || transaction
            .execute(
                "UPDATE library_groups SET updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?1",
                [&library_name],
            )
            .is_err()
        || update_library_catalog_timestamp(&transaction).is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if save_config(&state.config_path, &updated_config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if transaction.commit().is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    *config = updated_config;
    settings_action_response(
        &headers,
        &format!("/settings?library_open={}", form.library_id),
    )
}

pub(crate) async fn rename_library(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    RawForm(raw): RawForm,
) -> Response {
    let form = match serde_urlencoded::from_bytes::<RenameLibraryForm>(&raw) {
        Ok(form) => form,
        Err(_) => return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Invalid library name form"),
    };
    let name = form.name.trim();
    if name.is_empty() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Library name is required");
    }
    if name.chars().count() > 64 {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Library names must be 64 characters or fewer",
        );
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if library_id >= config.libraries.len() {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    }
    let old_name = config.libraries[library_id].name.clone();
    if config
        .libraries
        .iter()
        .enumerate()
        .any(|(index, library)| index != library_id && library.name.eq_ignore_ascii_case(name))
    {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "A library with that name already exists",
        );
    }
    config.libraries[library_id].name = name.to_owned();
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    let Ok(connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let updated = connection.execute(
        "UPDATE library_groups SET name = ?1, updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?2",
        (&name, &old_name),
    );
    if updated.is_err() || update_library_catalog_timestamp(&connection).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(&headers, "/settings?library_renamed=true")
}

pub(crate) async fn save_library_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Form(form): Form<LibrarySettingsForm>,
) -> Response {
    let name = form.name.trim();
    if name.is_empty() {
        return settings_action_error(&headers, StatusCode::BAD_REQUEST, "Library name is required");
    }
    if name.chars().count() > 64 {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Library names must be 64 characters or fewer",
        );
    }
    if form.scan_interval_value == 0
        || !matches!(
            form.scan_interval_unit.as_str(),
            "seconds" | "minutes" | "hours"
        )
    {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Scan intervals need a positive integer and a valid time unit",
        );
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if library_id >= config.libraries.len() {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    }
    let old_name = config.libraries[library_id].name.clone();
    if config
        .libraries
        .iter()
        .enumerate()
        .any(|(index, library)| index != library_id && library.name.eq_ignore_ascii_case(name))
    {
        return settings_action_error(
            &headers,
            StatusCode::CONFLICT,
            "A library with that name already exists",
        );
    }
    let library = &mut config.libraries[library_id];
    library.name = name.to_owned();
    library.enabled = form.enabled.is_some();
    library.scan_enabled = form.scan_enabled.is_some();
    library.scan_interval_value = form.scan_interval_value;
    library.scan_interval_unit = form.scan_interval_unit;
    library.show_recently_added = form.show_recently_added.is_some();
    library.show_continue_watching = form.show_continue_watching.is_some();
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if old_name != name {
        let Ok(connection) = state.db.lock() else {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        };
        let updated = connection.execute(
            "UPDATE library_groups SET name = ?1, updated_at = MAX(updated_at + 1, CAST(strftime('%s', 'now') AS INTEGER)) WHERE name = ?2",
            (name, &old_name),
        );
        if updated.is_err() || update_library_catalog_timestamp(&connection).is_err() {
            return StatusCode::INTERNAL_SERVER_ERROR.into_response();
        }
    }
    settings_action_response(&headers, &format!("/settings?library_saved=true&library_open={library_id}"))
}

pub(crate) async fn update_library_display(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LibraryDisplayForm>,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get_mut(form.library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    library.show_recently_added = form.show_recently_added.is_some();
    library.show_continue_watching = form.show_continue_watching.is_some();
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(&headers, "/settings")
}

pub(crate) async fn update_library_scan_settings(
    State(state): State<AppState>,
    headers: HeaderMap,
    Form(form): Form<LibraryScanSettingsForm>,
) -> Response {
    if form.scan_interval_value == 0
        || !matches!(
            form.scan_interval_unit.as_str(),
            "seconds" | "minutes" | "hours"
        )
    {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Scan intervals need a positive integer and a valid time unit",
        );
    }
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get_mut(form.library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    library.scan_enabled = form.scan_enabled.is_some();
    library.scan_interval_value = form.scan_interval_value;
    library.scan_interval_unit = form.scan_interval_unit;
    if save_config(&state.config_path, &config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    settings_action_response(&headers, "/settings")
}

pub(crate) async fn scan_all_libraries(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let force = query_bool(&query, "force");
    let library_count = match state.config.lock() {
        Ok(config) => config.libraries.len(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let mut media_count = 0;
    let mut failed = false;
    for library_id in 0..library_count {
        match scan_library_inventory(&state, library_id, true, force, true).await {
            Ok(count) => media_count += count,
            Err(error) => {
                failed = true;
                warn!(library_id, %error, "manual library scan failed");
            }
        }
    }
    if failed {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "One or more libraries could not be scanned. Check the server log for details.",
        );
    }
    settings_action_message(
        &headers,
        &format!(
            "/settings?inventory_scan={media_count}&inventory_error={failed}&force={force}"
        ),
        &format!("Scan finished — {media_count} items across {library_count} libraries."),
    )
}

/// `POST /settings/libraries/:id/rematch?provider=<key>` — re-match every
/// non-manual item of an audiobook library against one chosen provider in the
/// background, with its own dashboard progress phase. The request answers as
/// soon as the job is queued.
pub(crate) async fn rematch_library_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let Some(provider) = query
        .get("provider")
        .and_then(|provider| crate::audiobookshelf::providers::Provider::from_key(provider))
    else {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Choose a metadata provider to re-match with.",
        );
    };
    let library = match state.config.lock() {
        Ok(config) => config.libraries.get(library_id).cloned(),
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    };
    let Some(library) = library else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    let audiobooks = crate::harbinger::is_audiobook_library(&library.kind);
    let books = crate::harbinger::is_book_library(&library.kind);
    if !audiobooks && !books {
        return settings_action_error(
            &headers,
            StatusCode::BAD_REQUEST,
            "Re-matching with a chosen provider is available for audiobook and book libraries.",
        );
    }
    let library_name = library.name.clone();
    let match_state = state.clone();
    tokio::spawn(async move {
        let _match_guard = crate::harbinger::metadata_match_lock().lock().await;
        let matched = if audiobooks {
            crate::audiobookshelf::matching::rematch_library(&match_state, library_id, &library, provider).await
        } else {
            crate::books::matching::rematch_library(&match_state, library_id, &library, provider).await
        };
        info!(
            tag = "match",
            library = %library.name,
            kind = %library.kind,
            provider = provider.key(),
            matched,
            "provider re-match finished"
        );
    });
    settings_action_message(
        &headers,
        "/settings",
        &format!(
            "{library_name}: re-matching with {} started — progress shows on the dashboard.",
            provider.display_name()
        ),
    )
}

pub(crate) async fn scan_library_inventory_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(library_id): Path<usize>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let force = query_bool(&query, "force");
    match scan_library_inventory(&state, library_id, true, force, true).await {
        Ok(count) => {
            let library_name = state
                .config
                .lock()
                .ok()
                .and_then(|config| {
                    config
                        .libraries
                        .get(library_id)
                        .map(|library| library.name.clone())
                })
                .unwrap_or_else(|| "Library".to_owned());
            settings_action_message(
                &headers,
                &format!("/settings?inventory_scan={count}"),
                &format!(
                    "{library_name}: scan finished — {count} {}.",
                    if count == 1 { "item" } else { "items" }
                ),
            )
        }
        Err(error) => {
            warn!(library_id, %error, "manual library scan failed");
            settings_action_error(
                &headers,
                StatusCode::BAD_REQUEST,
                "The library could not be scanned. Check the server log for details.",
            )
        }
    }
}

pub(crate) async fn delete_library(
    State(state): State<AppState>,
    Path(library_id): Path<usize>,
    headers: HeaderMap,
) -> Response {
    let Ok(mut config) = state.config.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Some(library) = config.libraries.get(library_id) else {
        return settings_action_error(&headers, StatusCode::NOT_FOUND, "Library does not exist");
    };
    let library_name = library.name.clone();
    let mut updated_config = config.clone();
    updated_config.libraries.remove(library_id);

    let Ok(mut connection) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(transaction) = connection.transaction() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if transaction
        .execute(
            "DELETE FROM library_folders WHERE library_id = (SELECT id FROM library_groups WHERE name = ?1)",
            [&library_name],
        )
        .and_then(|_| {
            transaction.execute("DELETE FROM library_groups WHERE name = ?1", [&library_name])
        })
        .is_err()
    {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if update_library_catalog_timestamp(&transaction).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if save_config(&state.config_path, &updated_config).is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    if transaction.commit().is_err() {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    *config = updated_config;
    settings_action_response(&headers, "/settings")
}

pub(crate) fn selected_library_folder_root(
    state: &AppState,
    library: Option<usize>,
    folder: Option<usize>,
) -> PathBuf {
    let Ok(config) = state.config.lock() else {
        return state.root.as_ref().clone();
    };
    library
        .and_then(|index| config.libraries.get(index))
        .and_then(|library| library.folders.get(folder.unwrap_or_default()))
        .cloned()
        .unwrap_or_else(|| state.root.as_ref().clone())
}

/// One entry on a home shelf (continue watching / recently added).
pub(crate) struct HomeShelfItem {
    pub(crate) media: Media,
    pub(crate) library_index: usize,
    pub(crate) root: std::path::PathBuf,
}

/// Shared computation for the home page shelves, used by both the legacy HTML
/// path and the /api/web/home JSON endpoint so the two can never disagree.
async fn home_shelves_data(
    state: &AppState,
    config: &Config,
    media_index: &[Media],
) -> (Vec<HomeShelfItem>, Vec<HomeShelfItem>) {
    let (
        continue_watching,
        watched_paths,
        hidden_paths,
        last_activity,
    ) = state
        .db
        .lock()
        .ok()
        .and_then(|connection| {
            let mut statement = connection
                .prepare("SELECT media_key, watched, hidden_from_continue, updated_at FROM watch_progress WHERE user_id = ?1")
                .ok()?;
            let rows = statement
                .query_map([USER_ID], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, bool>(1)?,
                        row.get::<_, bool>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .ok()?;
            let mut continue_watching = Vec::new();
            let mut watched_paths = std::collections::HashSet::new();
            let mut hidden_paths = std::collections::HashSet::new();
            let mut last_activity = std::collections::HashMap::new();
            for row in rows.filter_map(Result::ok) {
                let (path, watched, hidden, updated_at) = row;
                if watched {
                    watched_paths.insert(path.clone());
                }
                if hidden {
                    hidden_paths.insert(path);
                    continue;
                }
                last_activity.insert(path.clone(), updated_at);
                if !watched {
                    continue_watching.push((path, updated_at));
                }
            }
            Some((
                continue_watching,
                watched_paths,
                hidden_paths,
                last_activity,
            ))
        })
        .unwrap_or_default();
    let mut tv_episode_paths = std::collections::HashSet::new();
    for library in config
        .libraries
        .iter()
        .filter(|library| library.enabled && library.kind == "tv")
    {
        for root in &library.folders {
            for media in media_index.iter() {
                let Ok(relative) = media.path.strip_prefix(root) else {
                    continue;
                };
                if tv_episode_info(root, &media.path).is_some() {
                    tv_episode_paths.insert(relative.to_string_lossy().into_owned());
                }
            }
        }
    }
    let mut continue_candidates = next_tv_episode_paths(
        &config.libraries,
        media_index,
        &watched_paths,
        &hidden_paths,
        &last_activity,
    );
    for (path, updated_at) in continue_watching {
        if !tv_episode_paths.contains(&path) {
            continue_candidates.push((path, updated_at));
        }
    }
    let continue_paths = ordered_continue_paths(continue_candidates);
    let mut continue_items = Vec::new();
    for path in continue_paths {
        let Some((library_index, root, media)) = config
            .libraries
            .iter()
            .enumerate()
            .find_map(|(index, library)| {
                if !library.enabled || !library.show_continue_watching {
                    return None;
                }
                library.folders.iter().find_map(|root| {
                    media_index
                        .iter()
                        .find(|media| {
                            media
                                .path
                                .strip_prefix(root)
                                .ok()
                                .is_some_and(|relative| relative.to_string_lossy() == path)
                        })
                        .map(|media| (index, root.clone(), media.clone()))
                })
            })
        else {
            continue;
        };
        continue_items.push(HomeShelfItem {
            media,
            library_index,
            root,
        });
    }
    let mut recent_items = Vec::new();
    for media in media_index.iter() {
        if recent_items.len() >= crate::harbinger::WEB_HOME_SHELF_LIMIT {
            break;
        }
        let Some((library_index, root)) = config
            .libraries
            .iter()
            .enumerate()
            .find_map(|(index, library)| {
                if !library.enabled || !library.show_recently_added {
                    return None;
                }
                library
                    .folders
                    .iter()
                    .find(|folder| media.path.starts_with(folder))
                    .map(|folder| (index, folder.clone()))
            })
        else {
            continue;
        };
        recent_items.push(HomeShelfItem {
            media: media.clone(),
            library_index,
            root,
        });
    }
    (continue_items, recent_items)
}

pub(crate) async fn home_client(
    State(_state): State<AppState>,
    _search: Option<String>,
) -> Response {
    // Home renders client-side from /api/web/home; the SPA shell is all
    // this route serves now (the legacy HTML home builder was retired in Phase 4).
    spa_shell_response()
}

pub(crate) fn ordered_continue_paths(mut candidates: Vec<(String, i64)>) -> Vec<String> {
    candidates.sort_by(|(left_path, left_time), (right_path, right_time)| {
        right_time
            .cmp(left_time)
            .then_with(|| left_path.cmp(right_path))
    });
    let mut seen = std::collections::HashSet::new();
    candidates
        .into_iter()
        .filter_map(|(path, _)| seen.insert(path.clone()).then_some(path))
        .take(crate::harbinger::WEB_HOME_SHELF_LIMIT)
        .collect()
}

/// Home "Continue listening" (audiobooks) and "Continue reading" (books)
/// shelves. Video continue-watching resolves through the media snapshot in
/// `home_shelves_data`; books and audiobooks live in separate catalogs and
/// tables, but the same rules apply: the viewer's own progress, each
/// library's `show_continue_watching` toggle, most recently active first,
/// and — like the rest of the home data — never block on a cold catalog
/// build (@rules.harbinger.no_request_storms).
fn home_book_continue_shelves(
    state: &AppState,
    config: &Config,
    user_id: &str,
) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let show_continue = |index: usize| {
        config
            .libraries
            .get(index)
            .is_some_and(|library| library.enabled && library.show_continue_watching)
    };

    // Continue listening: ABS progress rows share watch_progress with the
    // video rows; audiobook media keys are stable item ids (`li_...`).
    let mut listening = Vec::new();
    if let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached(state) {
        let mut rows = state
            .db
            .lock()
            .ok()
            .and_then(|db| {
                let mut statement = db
                    .prepare(
                        "SELECT media_key, position_ms, duration_ms, updated_at
                           FROM watch_progress
                          WHERE user_id = ?1
                            AND media_key LIKE 'li_%'
                            AND watched = 0
                            AND hidden_from_continue = 0
                            AND position_ms > 0",
                    )
                    .ok()?;
                let rows = statement
                    .query_map([user_id], |row| {
                        Ok((
                            row.get::<_, String>(0)?,
                            (
                                row.get::<_, i64>(1)?,
                                row.get::<_, Option<i64>>(2)?,
                                row.get::<_, i64>(3)?,
                            ),
                        ))
                    })
                    .ok()?;
                Some(rows.filter_map(Result::ok).collect::<Vec<_>>())
            })
            .unwrap_or_default();
        rows.sort_by(|left, right| {
            right.1
                .2
                .cmp(&left.1.2)
                .then_with(|| left.0.cmp(&right.0))
        });
        for (item_id, (position, duration, _)) in
            rows.into_iter().take(crate::harbinger::WEB_HOME_SHELF_LIMIT)
        {
            let Some(item) = catalog.find_item(&item_id) else {
                continue;
            };
            let Some(source) = catalog.item_library(item) else {
                continue;
            };
            let library_index = source.source_index;
            if !show_continue(library_index) {
                continue;
            }
            let (folder_index, relative) = source
                .folders
                .iter()
                .enumerate()
                .find_map(|(index, folder)| {
                    item.path
                        .strip_prefix(std::path::Path::new(&folder.full_path))
                        .ok()
                        .map(|path| (index, path.to_path_buf()))
                })
                .unwrap_or_else(|| (0, std::path::PathBuf::from(&item.rel_path)));
            listening.push(audiobook_card_json(
                state,
                item,
                &relative,
                library_index,
                (folder_index > 0).then_some(folder_index),
                (position, duration, false),
            ));
            if listening.len() >= crate::harbinger::WEB_HOME_SHELF_LIMIT {
                break;
            }
        }
    }

    // Continue reading: watch_progress is the shared index keyed by item id,
    // and a work can have several editions — group by work and order by the
    // most recent activity across its editions. Rows that are not books fall
    // out at the catalog membership check below.
    let mut reading = Vec::new();
    if let Some(catalog) = crate::books::catalog::Catalog::cached(state) {
        let mut rows = state
            .db
            .lock()
            .ok()
            .and_then(|db| {
                let mut statement = db
                    .prepare(
                        "SELECT media_key, updated_at FROM watch_progress
                          WHERE user_id = ?1 AND watched = 0
                            AND percent > 0 AND hidden_from_continue = 0",
                    )
                    .ok()?;
                let rows = statement
                    .query_map([user_id], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                    })
                    .ok()?;
                Some(rows.filter_map(Result::ok).collect::<Vec<_>>())
            })
            .unwrap_or_default();
        rows.sort_by(|left, right| right.1.cmp(&left.1).then_with(|| left.0.cmp(&right.0)));
        let mut works: Vec<(Vec<&crate::books::catalog::Book>, i64)> = Vec::new();
        let mut seen_works = std::collections::HashSet::new();
        for (book_key, updated_at) in rows {
            let Some(book) = catalog.books.iter().find(|book| book.key == book_key) else {
                continue;
            };
            if !seen_works.insert(book.work_group) {
                continue;
            }
            let editions = catalog.editions_of(book);
            if !editions
                .iter()
                .any(|edition| show_continue(edition.library_index))
            {
                continue;
            }
            works.push((editions, updated_at));
        }
        let progress = crate::books::progress::progress_map(state, user_id);
        for (editions, _) in works
            .into_iter()
            .take(crate::harbinger::WEB_HOME_SHELF_LIMIT)
        {
            let book = crate::books::api::display_edition(&editions);
            let mut card = crate::books::api::work_card_json(state, &progress, &editions);
            // Open the reader at the saved position instead of the overview:
            // the reader auto-resumes without an explicit position, but a
            // direct link keeps "Continue reading" honest on a cold load.
            if let Some(saved) = crate::books::api::work_progress(&progress, &editions) {
                card["href"] = serde_json::json!(book.href_char(
                    Some(saved.chapter),
                    Some(saved.char_offset)
                ));
            }
            reading.push(card);
        }
    }

    (listening, reading)
}

pub(crate) fn web_title_sort_key(title: &str) -> String {
    let title = title.trim();
    let sortable = title
        .get(..4)
        .filter(|prefix| prefix.eq_ignore_ascii_case("the "))
        .map(|_| &title[4..])
        .unwrap_or(title);
    sortable.to_lowercase()
}

pub(crate) async fn web_search(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WebSearchQuery>,
) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let metadata = config
        .libraries
        .iter()
        .enumerate()
        .map(|(index, _)| plex_section_metadata(&state, index + 1))
        .collect::<Vec<_>>();
    let media = media_snapshot(&state);
    let query_text = query.query.as_deref().unwrap_or_default().trim();
    let user_id = crate::books::progress::web_user_id(&state, &headers);
    let book_cards = all_book_search_cards(&state, &user_id, query_text).await;
    Html(web_search_results_markup(
        &state,
        query_text,
        &config.libraries,
        &metadata,
        &media,
        &book_cards,
    ))
    .into_response()
}

async fn all_book_search_cards(state: &AppState, user_id: &str, query: &str) -> String {
    let catalog = crate::books::catalog::Catalog::load_async(state).await;
    let mut cards = crate::books::api::search_cards(state, &catalog, user_id, query);
    cards.push_str(&audiobook_search_cards(state, query).await);
    cards
}

/// One audiobook item matches a lowercase search needle. Shared by the web
/// search and the OPDS search feed.
pub(crate) fn audiobook_item_matches(item: &crate::audiobookshelf::catalog::Item, needle: &str) -> bool {
    let title = item.metadata.title.as_deref().unwrap_or(&item.title);
    let contains = |value: &str| value.to_lowercase().contains(needle);
    contains(title)
        || contains(&item.title)
        || contains(&item.author)
        || contains(&item.rel_path)
        || item.metadata.authors.iter().any(|value| contains(value))
        || item.metadata.narrators.iter().any(|value| contains(value))
        || item.metadata.series.iter().any(|value| contains(value))
}

async fn audiobook_search_cards(state: &AppState, query: &str) -> String {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return String::new();
    }
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    let progress = audiobook_progress_map(state);
    let mut matches = Vec::new();
    for library in &catalog.libraries {
        for item in &library.items {
            if audiobook_item_matches(item, &needle) {
                matches.push((library, item));
            }
        }
    }
    matches.sort_by(|(_, left), (_, right)| {
        let left_title = left.metadata.title.as_deref().unwrap_or(&left.title);
        let right_title = right.metadata.title.as_deref().unwrap_or(&right.title);
        crate::harbinger::web_title_sort_key(left_title)
            .cmp(&crate::harbinger::web_title_sort_key(right_title))
            .then_with(|| left.path.cmp(&right.path))
    });
    let mut cards = String::new();
    let mut seen = std::collections::HashSet::new();
    for (library, item) in matches {
        let canonical = std::fs::canonicalize(&item.path).unwrap_or_else(|_| item.path.clone());
        if !seen.insert(canonical) {
            continue;
        }
        let relative = library
            .folders
            .iter()
            .find_map(|folder| {
                item.path
                    .strip_prefix(std::path::Path::new(&folder.full_path))
                    .ok()
                    .map(std::path::PathBuf::from)
            })
            .unwrap_or_else(|| std::path::PathBuf::from(&item.rel_path));
        let saved_progress = progress.get(&item.id).copied().unwrap_or((0, None, false));
        let related = crate::harbinger::cross_reference::card_links(
            &crate::harbinger::cross_reference::links_for(
                state,
                &crate::harbinger::cross_reference::audiobook_identity(library.source_index, item),
            ),
        );
        cards.push_str(&audiobook_media_card(
            item,
            &relative,
            library.source_index,
            saved_progress,
            &related,
        ));
    }
    cards
}

/// One video media hit of a library search: the item, its owning library
/// index and configuration, the library folder root that contains it, and
/// its section metadata.
struct SearchMatch<'a> {
    media: &'a Media,
    library_index: usize,
    library: &'a ConfigLibrary,
    root: &'a PathBuf,
    metadata: Option<&'a serde_json::Value>,
}

/// The one video search path for both search surfaces: media from every
/// enabled library sorted by title, deduplicated by canonical path, matched
/// on title or original title, and TV episodes collapsed so a double episode
/// never shows twice (@rules.harbinger.search_media,
/// @rules.harbinger.no_doubles). `seen_paths` belongs to the caller so the
/// JSON surface keeps deduplicating its audiobook results against the same
/// canonical paths.
fn search_media_matches<'a>(
    libraries: &'a [ConfigLibrary],
    metadata_by_library: &'a [HashMap<String, serde_json::Value>],
    media_index: &'a [Media],
    needle: &str,
    seen_paths: &mut std::collections::HashSet<std::path::PathBuf>,
) -> Vec<SearchMatch<'a>> {
    let mut matches = Vec::new();
    let mut seen_episodes = std::collections::HashSet::new();
    let mut searchable_media = media_index.iter().collect::<Vec<_>>();
    searchable_media.sort_by_key(|media| web_title_sort_key(&media.title));
    for media in searchable_media {
        let Some((library_index, library, root)) =
            libraries.iter().enumerate().find_map(|(index, library)| {
                if !library.enabled {
                    return None;
                }
                let root = library
                    .folders
                    .iter()
                    .find(|root| media.path.starts_with(*root))?;
                media_in_library(media, library).then_some((index, library, root))
            })
        else {
            continue;
        };
        let canonical_path =
            std::fs::canonicalize(&media.path).unwrap_or_else(|_| media.path.clone());
        if !seen_paths.insert(canonical_path) {
            continue;
        }
        let metadata = metadata_by_library
            .get(library_index)
            .and_then(|items| items.get(&media.id));
        let title = metadata
            .and_then(|item| item.get("title").or_else(|| item.get("name")))
            .and_then(serde_json::Value::as_str)
            .unwrap_or(&media.title);
        let original_title_matches = metadata
            .and_then(|item| item.get("originalTitle"))
            .and_then(serde_json::Value::as_str)
            .is_some_and(|title| title.to_lowercase().contains(needle));
        if !title.to_lowercase().contains(needle) && !original_title_matches {
            continue;
        }
        if library.kind == "tv" {
            if let Some(episode) = tv_episode_info(root, &media.path) {
                let show = media
                    .path
                    .strip_prefix(root)
                    .ok()
                    .and_then(|path| path.components().next())
                    .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !seen_episodes.insert((library_index, show, episode.season, episode.episode)) {
                    continue;
                }
            }
        }
        matches.push(SearchMatch {
            media,
            library_index,
            library,
            root,
            metadata,
        });
    }
    matches
}

fn web_search_results_markup(
    state: &AppState,
    query: &str,
    libraries: &[ConfigLibrary],
    metadata_by_library: &[HashMap<String, serde_json::Value>],
    media_index: &[Media],
    book_cards: &str,
) -> String {
    if query.is_empty() {
        return String::new();
    }
    let needle = query.to_lowercase();
    let mut cards = String::new();
    let mut seen_paths = std::collections::HashSet::new();
    for hit in search_media_matches(
        libraries,
        metadata_by_library,
        media_index,
        &needle,
        &mut seen_paths,
    ) {
        let Some(relative_media) = hit.media.path.strip_prefix(hit.root).ok() else {
            continue;
        };
        let relative_folder = relative_media.parent().unwrap_or(std::path::Path::new(""));
        cards.push_str(&media_card_with_state(
            state,
            hit.media,
            hit.library,
            hit.metadata,
            hit.root,
            relative_folder,
            relative_media,
            hit.library_index,
            false,
        ));
    }
    cards.push_str(book_cards);
    if cards.is_empty() {
        format!(
            "<p class=\"note empty-state\" role=\"status\">No matching media found for “{}”.</p>",
            html(query)
        )
    } else {
        format!("<div class=\"global-search-results-list\" style=\"display:grid;grid-template-columns:repeat(auto-fill,minmax(8rem,1fr));gap:.5rem\">{cards}</div>")
    }
}

/// The number of thumbnails a home library card layers "like a hand of
/// cards". Bounded on purpose: the home page must never fan out per-item
/// work (`@rules.harbinger.no_request_storms`).
pub(crate) const HOME_LIBRARY_COVERS: usize = 3;

pub(crate) async fn library_artwork(
    state: &AppState,
    library: &ConfigLibrary,
    index: usize,
) -> Option<Vec<String>> {
    let media_index = media_snapshot(state);
    let in_library = |media: &Media| media_in_library(media, library);
    // Books and audiobooks live in their own catalogs, not the media
    // snapshot, so their home cards need the catalog covers. Read the
    // cached catalogs only — the home page must never wait for a cold
    // catalog build (@rules.harbinger.no_request_storms).
    if crate::harbinger::is_book_library(&library.kind) {
        let Some(catalog) = crate::books::catalog::Catalog::cached(state) else {
            return None;
        };
        return Some(
            catalog
                .books
                .iter()
                .filter(|book| book.library_index == index && book.cover_path.is_some())
                .take(HOME_LIBRARY_COVERS)
                .filter_map(|book| book.cover_url())
                .collect(),
        );
    }
    if crate::harbinger::is_audiobook_library(&library.kind) {
        let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached(state) else {
            return None;
        };
        return Some(
            catalog
                .libraries
                .iter()
                .find(|source| source.source_index == index)
                .map(|source| {
                    source
                        .items
                        .iter()
                        .filter(|item| item.cover_version.is_some())
                        .take(HOME_LIBRARY_COVERS)
                        .map(|item| {
                            item_artwork_url_with_version(&item.id, "cover", item.cover_version)
                        })
                        .collect()
                })
                .unwrap_or_default(),
        );
    }
    if crate::harbinger::images::is_image_library(&library.kind) || library.kind == "other" {
        // Photos have no sidecar covers: their generated per-item
        // thumbnails (the same route the grid scrolls through) are the
        // library's art. "Other" libraries carry no metadata at all.
        return Some(
            media_index
                .iter()
                .filter(|media| in_library(media))
                .take(HOME_LIBRARY_COVERS)
                .map(|media| media_cover_url(&media.id))
                .collect(),
        );
    }
    let root = library.folders.first()?;
    let config_mode = state
        .config
        .lock()
        .ok()
        .is_some_and(|config| config.metadata_storage == "config");
    let mut covers = Vec::new();
    for media in media_index.iter().filter(|media| in_library(media)) {
        if covers.len() >= HOME_LIBRARY_COVERS {
            break;
        }
        let group_path = metadata_group_path(root, &media.path, &library.kind);
        let parent = if group_path.is_file() {
            group_path.parent().unwrap_or(root)
        } else {
            group_path.as_path()
        };
        let key = database_media_key(index + 1, &media.id);
        let config_dir = config_metadata_sidecar_path(state, &key)
            .parent()
            .map(|path| path.to_path_buf())?;
        let media_dir = parent.join(".hbgr");
        let mut paths = [config_dir.join("cover.jpg"), media_dir.join("cover.jpg")];
        if !config_mode {
            paths.reverse();
        }
        let Some(cover_path) = paths.iter().find(|path| path.is_file()) else {
            continue;
        };
        // The item id resolves the same group sidecar through
        // /api/artwork/media/<mid>/<kind> (@rules.harbinger.media_artwork_ids).
        covers.push(media_cover_url(&media.id));
        let _ = cover_path;
    }
    Some(covers)
}

pub(crate) fn library_page_bounds(total: usize, offset: usize) -> (std::ops::Range<usize>, bool) {
    let start = offset.min(total);
    let end = (start + WEB_LIBRARY_PAGE_SIZE).min(total);
    (start..end, end < total)
}

fn media_for_item_id(state: &AppState, id: &str) -> Option<(usize, usize, PathBuf, Media)> {
    let config = state.config.lock().ok()?.clone();
    let media_index = media_snapshot(state);
    for (library_index, library) in config.libraries.iter().enumerate() {
        let Some(media) = media_index.iter().find(|media| {
            (crate::media_store::short_id(&media.id) == id || media.id == id)
                && media_in_library(media, library)
        }) else {
            continue;
        };
        let folder_index = library
            .folders
            .iter()
            .position(|root| media.path.starts_with(root))?;
        return Some((
            library_index,
            folder_index,
            library.folders[folder_index].clone(),
            media.clone(),
        ));
    }
    None
}

/// Resolve a video/image media item by its 7-char navigation id or full id.
pub(crate) fn media_for_nav_id(state: &AppState, id: &str) -> Option<Media> {
    media_snapshot(state)
        .iter()
        .find(|media| {
            media.id == id || crate::media_store::short_id(&media.id) == id
        })
        .cloned()
}

/// A video/image item resolved together with its library and relative path.
struct WebMediaAddress {
    library: usize,
    root: PathBuf,
    relative: PathBuf,
}

fn video_media_address(state: &AppState, id: &str) -> Option<WebMediaAddress> {
    let media = media_for_nav_id(state, id)?;
    let (library_id, library) = media_library(state, &media)?;
    let folder = library
        .folders
        .iter()
        .position(|folder| media.path.starts_with(folder))?;
    let root = library.folders[folder].clone();
    let relative = media.path.strip_prefix(&root).ok()?.to_path_buf();
    Some(WebMediaAddress {
        library: library_id - 1,
        root,
        relative,
    })
}

/// Resolve a show page id to the show's library and folder. Episode ids (any
/// indexed episode of the show) keep working for old links, and the stable
/// show id emitted by cards and the show page resolves directly
/// (@rules.harbinger.media_artwork_ids).
fn web_tv_show_address(state: &AppState, id: &str) -> Option<WebMediaAddress> {
    if let Some(address) = video_media_address(state, id) {
        let media = media_for_nav_id(state, id)?;
        let show_directory =
            crate::harbinger::metadata_records::show_directory_for_media(&address.root, &media.path)?;
        let relative = show_directory.strip_prefix(&address.root).ok()?.to_path_buf();
        return Some(WebMediaAddress {
            library: address.library,
            root: address.root,
            relative,
        });
    }
    // Show ids are derived from the library section and the show folder.
    let libraries = state.config.lock().ok()?.libraries.clone();
    let media = media_snapshot(state);
    let mut seen = std::collections::HashSet::new();
    for (index, library) in libraries.iter().enumerate() {
        if library.kind != "tv" {
            continue;
        }
        for root in &library.folders {
            for item in media.iter().filter(|media| media.path.starts_with(root)) {
                let Some(show_directory) =
                    crate::harbinger::metadata_records::show_directory_for_media(root, &item.path)
                else {
                    continue;
                };
                if !seen.insert(show_directory.clone()) {
                    continue;
                }
                let Ok(relative) = show_directory.strip_prefix(root) else {
                    continue;
                };
                if crate::harbinger::metadata_records::show_id_for(index + 1, relative) == id {
                    return Some(WebMediaAddress {
                        library: index,
                        root: root.clone(),
                        relative: relative.to_path_buf(),
                    });
                }
            }
        }
    }
    None
}

/// Resolve an audiobook item id (7-char nav id or full stable id) together with
/// its library/folder and library root.
async fn audiobook_item_for_id(
    state: &AppState,
    id: &str,
) -> Option<(
    crate::audiobookshelf::catalog::Item,
    usize,
    usize,
    PathBuf,
)> {
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    let item = catalog.find_item(id)?.clone();
    let library = catalog.item_library(&item)?;
    let folder = library
        .folders
        .iter()
        .position(|folder| item.path.starts_with(std::path::Path::new(&folder.full_path)))
        .unwrap_or(0);
    let root = library
        .folders
        .get(folder)
        .map(|folder| PathBuf::from(&folder.full_path))
        .unwrap_or_default();
    Some((item, library.source_index, folder, root))
}

/// The `watch_progress.media_key` for an item addressed by id: the library
/// relative path for video/images, the item id for audiobooks — the same keys
/// the server already writes.
async fn web_progress_key_for_id(state: &AppState, id: &str) -> Option<String> {
    if let Some(address) = video_media_address(state, id) {
        return Some(address.relative.to_string_lossy().into_owned());
    }
    audiobook_item_for_id(state, id)
        .await
        .map(|(item, ..)| item.id)
}

/// The sidecar directory holding one video item's `progress.json`: the item's
/// object directory in the active storage mode, keyed by the same media_key
/// the progress index uses (`@rules.harbinger.media_progress_portable`).
pub(crate) fn video_progress_dir(
    state: &AppState,
    media_path: &std::path::Path,
    media_key: &str,
) -> PathBuf {
    let config_dir = state
        .config_path
        .parent()
        .unwrap_or_else(|| std::path::Path::new("."));
    let storage = if crate::harbinger::metadata_records::config_mode(state) {
        "config"
    } else {
        "media"
    };
    crate::media_store::object_dir(config_dir, storage, media_path, media_key)
}

/// Resolve a nav id to its progress target: the item's sidecar directory and
/// its index key. Video items resolve through their media address (the key is
/// the library-relative path); audiobooks through their catalog (the key is
/// the item id).
pub(crate) async fn progress_target(state: &AppState, id: &str) -> Option<(PathBuf, String)> {
    if let Some(address) = video_media_address(state, id) {
        let media_key = address.relative.to_string_lossy().into_owned();
        let dir = video_progress_dir(state, &address.root.join(&address.relative), &media_key);
        return Some((dir, media_key));
    }
    if let Some((item, ..)) = audiobook_item_for_id(state, id).await {
        let dir = crate::audiobookshelf::catalog::item_sidecar_dir(state, 0, &item);
        return Some((dir, item.id.clone()));
    }
    None
}

/// Resolve an audiobook item id (7-char nav id or full stable id) to the web
/// path query that renders its detail page.
async fn resolve_audiobook_item(state: &AppState, id: &str) -> Option<WebPath> {
    let (item, library, folder_index, _) = audiobook_item_for_id(state, id).await?;
    Some(WebPath {
        library: Some(library),
        folder: (folder_index > 0).then_some(folder_index),
        path: Some(item.rel_path.clone()),
        ..WebPath::default()
    })
}

/// Schedules the gated library metadata scan when a media item is opened
/// without stored metadata, so a visit alone recovers it (@rules.harbinger
/// .interactive_priority: the visit never waits on the scan).
fn schedule_missing_metadata_scan(
    state: &AppState,
    library_index: usize,
    root: &std::path::Path,
    media: &Media,
) {
    let Ok(config) = state.config.lock() else {
        return;
    };
    let Some(library) = config.libraries.get(library_index) else {
        return;
    };
    if !is_metadata_library(&library.kind) {
        return;
    }
    let kind = library.kind.clone();
    drop(config);
    let root = root.to_path_buf();
    let group_path = metadata_group_path(&root, &media.path, &kind);
    let media_key = database_media_key(library_index + 1, &media.id);
    if read_metadata_sidecar(state, &media_key, &group_path).is_some() {
        return;
    }
    info!(
        library_id = library_index,
        media_id = %media.id,
        "item opened without stored metadata; scheduling a metadata scan"
    );
    crate::plex::api::schedule_artwork_metadata_scan(state, library_index);
}

async fn web_client(
    State(s): State<AppState>,
    Query(mut query): Query<WebPath>,
    headers: HeaderMap,
) -> Response {
    let library_offset = query.offset.unwrap_or(0);
    let sort_mode = crate::harbinger::library_sort::LibrarySort::parse(query.sort.as_deref());
    let mut library_has_more = false;
    let (
        _,
        audio_language_primary,
        audio_language_secondary,
        subtitle_language_primary,
        subtitle_language_secondary,
    ) = effective_plex_language_settings(&s);
    let (bilingual_enabled, language_primary, language_secondary) =
        configured_bilingual_languages(&s);
    let (skip_intro_mode, skip_credits_mode) = s
        .config
        .lock()
        .ok()
        .map(|config| {
            (
                config.skip_intro_mode.as_str().to_owned(),
                config.skip_credits_mode.as_str().to_owned(),
            )
        })
        .unwrap_or((
            default_skip_mode().as_str().to_owned(),
            default_skip_mode().as_str().to_owned(),
        ));
    let mut missing_media_id = false;
    // True when the item selection came from an `?id=` rewrite. Photos are
    // addressed by item id only; a URL `play`/`episode` path that selects an
    // image file directly is a legacy path-based item address and is rejected
    // (@rules.harbinger.media_artwork_ids).
    let mut id_resolved_selection = false;
    if let Some(id) = query.id.clone() {
        if let Some((library_index, folder_index, root, media)) = media_for_item_id(&s, &id) {
            let Ok(relative) = media.path.strip_prefix(&root) else {
                return StatusCode::NOT_FOUND.into_response();
            };
            let is_tv = s.config.lock().is_ok_and(|config| {
                config
                    .libraries
                    .get(library_index)
                    .is_some_and(|library| library.kind == "tv")
            });
            let show_view = is_tv && query.view.as_deref() == Some("show");
            let season_view = is_tv && query.season.is_some();
            // Opening an item that has no stored metadata is the user's
            // explicit signal to fetch it now: schedule the same gated
            // metadata scan an artwork miss schedules. Without this a routine
            // pass is assets-only and would skip the item forever (for
            // example after an accidental metadata wipe).
            schedule_missing_metadata_scan(&s, library_index, &root, &media);
            query.library = Some(library_index);
            query.folder = (folder_index > 0).then_some(folder_index);
            if show_view || season_view {
                let show = relative
                    .components()
                    .next()
                    .map(|component| component.as_os_str().to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                query.path = Some(show);
                query.play = None;
                query.episode = None;
                if show_view {
                    query.season = None;
                }
            } else {
                let play = relative.to_string_lossy().replace('\\', "/");
                let parent = relative
                    .parent()
                    .unwrap_or_else(|| std::path::Path::new(""))
                    .to_string_lossy()
                    .replace('\\', "/");
                query.path = Some(parent);
                query.play = Some(play);
                id_resolved_selection = true;
            }
            query.id = None;
            query.view = None;
        } else {
            let user_id = crate::books::progress::web_user_id(&s, &headers);
            // The `library` parameter is the item's navigation context. Use it
            // to pick the catalog to resolve first: opening an audiobook in an
            // audiobook library must not warm or wait on the ebook catalog
            // (and vice versa). Only one catalog is loaded in the normal case
            // (@rules.harbinger.interactive_priority).
            let audiobook_hint = query.library.is_some_and(|index| {
                s.config.lock().is_ok_and(|config| {
                    config
                        .libraries
                        .get(index)
                        .is_some_and(|library| is_audiobook_library(&library.kind))
                })
            });
            if !audiobook_hint {
                let response = crate::books::api::books_web_client(
                    s.clone(),
                    query.clone(),
                    user_id.clone(),
                )
                .await;
                if response.status() != StatusCode::NOT_FOUND {
                    return response;
                }
            }
            // A book id was not it (or the context was an audiobook library):
            // an audiobook item id addresses its detail page, the same way a
            // book id or media id does (@rules.harbinger.media_artwork_ids).
            let resolved = resolve_audiobook_item(&s, &id).await;
            if let Some(resolved) = resolved {
                query = resolved;
            } else {
                // The hint may be stale (a cross-library deep link, or an id
                // pasted from another library); fall back to the ebook catalog
                // before declaring the id unknown.
                if audiobook_hint {
                    let response = crate::books::api::books_web_client(
                        s.clone(),
                        query.clone(),
                        user_id,
                    )
                    .await;
                    if response.status() != StatusCode::NOT_FOUND {
                        return response;
                    }
                }
                missing_media_id = true;
                query = WebPath {
                    library: query.library,
                    ..WebPath::default()
                };
            }
        }
    }
    if query.library.is_none() {
        query.library = s
            .config
            .lock()
            .ok()
            .and_then(|config| (!config.libraries.is_empty()).then_some(0));
    }
    let media_index = media_snapshot(&s);
    let relative = match clean_relative_path(query.path.as_deref().unwrap_or("")) {
        Some(path) => path,
        None => return StatusCode::BAD_REQUEST.into_response(),
    };
    if contains_hidden_component(&relative) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let library_root = selected_library_folder_root(&s, query.library, query.folder);
    let library_kind = query.library.and_then(|index| {
        s.config.lock().ok().and_then(|config| {
            config
                .libraries
                .get(index)
                .map(|library| library.kind.clone())
        })
    });
    if library_kind
        .as_deref()
        .is_some_and(crate::harbinger::is_book_library)
        && (query.path.is_some() || query.view.is_some())
    {
        let user_id = crate::books::progress::web_user_id(&s, &headers);
        return crate::books::api::books_web_client(s, query, user_id).await;
    }
    let sidecar_mode = s
        .config
        .lock()
        .is_ok_and(|config| config.metadata_storage == "media");
    let library_config = query.library.and_then(|index| {
        s.config
            .lock()
            .ok()
            .and_then(|config| config.libraries.get(index).cloned())
    });
    let library_top_level =
        relative.as_os_str().is_empty() && query.play.is_none() && query.episode.is_none();
    let requested_path = match web_path(&s, &library_root, &relative).await {
        Ok(path) => path,
        Err(status) => return status.into_response(),
    };
    let requested_relative = relative.clone();
    let direct_media_selection = query.play.is_none()
        && query.episode.is_none()
        && library_kind
            .as_deref()
            .is_some_and(|kind| kind == "movie" || kind == "tv")
        && requested_path.is_file()
        && web_media_type(&requested_path).is_some();
    let relative = if direct_media_selection {
        relative
            .parent()
            .unwrap_or(std::path::Path::new(""))
            .to_path_buf()
    } else {
        relative
    };
    let audiobook_request = query.play.is_none()
        && query.episode.is_none()
        && library_kind.as_deref().is_some_and(is_audiobook_library);
    let directory = if requested_path.is_dir() {
        requested_path.clone()
    } else if requested_path.is_file() && (audiobook_request || direct_media_selection) {
        requested_path
            .parent()
            .map(std::path::Path::to_path_buf)
            .unwrap_or_else(|| library_root.clone())
    } else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let audiobook_catalog = if audiobook_request {
        Some(crate::audiobookshelf::catalog::Catalog::load_async(&s).await)
    } else {
        None
    };
    let mut audiobook_detail_item = audiobook_catalog.as_ref().and_then(|catalog| {
        catalog
            .find_item_path(
                query.library.unwrap_or_default(),
                &relative,
                &library_root,
                &requested_path,
            )
            .cloned()
    });
    // Opening an item page re-reads its stored metadata.json so edits show
    // up immediately, without a catalog rebuild or restart.
    if let Some(item) = audiobook_detail_item.as_mut() {
        crate::audiobookshelf::catalog::refresh_item_metadata(
            &s,
            query.library.unwrap_or_default(),
            item,
        );
    }
    let selected_relative = query
        .episode
        .as_deref()
        .or(query.play.as_deref())
        .and_then(clean_relative_path)
        .or_else(|| direct_media_selection.then_some(requested_relative));
    if let Some(selected_relative) = selected_relative.as_deref() {
        match web_path(&s, &library_root, selected_relative).await {
            Ok(path)
                if path.is_file()
                    && (web_media_type(&path).is_some()
                        || (library_kind.as_deref() == Some("images")
                            && crate::harbinger::images::image_media_type(&path).is_some())) =>
            {
                // A photo is addressed by its item id, never by a URL path
                // (@rules.harbinger.media_artwork_ids). Only the `?id=`
                // rewrite may select an image file in an images library.
                if !id_resolved_selection
                    && library_kind.as_deref() == Some("images")
                    && crate::harbinger::images::image_media_type(&path).is_some()
                {
                    return StatusCode::NOT_FOUND.into_response();
                }
            }
            _ => return StatusCode::NOT_FOUND.into_response(),
        }
    }
    let selected_media = selected_relative
        .as_ref()
        .and_then(|selected| {
            let path = library_root.join(selected);
            media_index.iter().find(|media| media.path == path)
        })
        .cloned();
    let selected_is_video = selected_media
        .as_ref()
        .is_some_and(|media| crate::harbinger::media_type(&media.path).is_some());
    // A movie/tv item always gets the watch page; so does a video that happens
    // to live in an `images` library (handled per-item as a video).
    let watch_page = !audiobook_request
        && selected_relative.is_some()
        && (library_kind
            .as_deref()
            .is_some_and(|kind| kind == "movie" || kind == "tv")
            || selected_is_video);
    // Photos get their own detail view (large image, EXIF, map) instead of a
    // watch page or a folder listing. A video in an `images` library is an
    // actual video item, so it takes the watch page, not the photo view.
    let image_photo_item = selected_media
        .filter(|media| crate::harbinger::images::is_image_item(&media.path));
    let mut player_article = String::new();
    let mut watch_audio_summary = TrackSummary::default();
    let mut watch_subtitle_summary = TrackSummary::default();
    let mut watch_marker_json = "[]".to_owned();
    let episode_banner_directory = selected_relative.as_deref().and_then(|selected| {
        let selected_path = library_root.join(selected);
        tv_episode_show_directory(&library_root, &selected_path)
    });
    let banner_directory = episode_banner_directory.unwrap_or_else(|| directory.clone());
    // A banner is a video-library decoration; audiobook, ebook, and photo
    // libraries never have one. Scanning every media file (and canonicalizing
    // each group directory) for them made opening one audiobook page walk the
    // whole audio library (@rules.harbinger.no_request_storms,
    // @rules.harbinger.interactive_priority).
    let banner_library = library_kind
        .as_deref()
        .is_some_and(|kind| kind == "movie" || kind == "tv");
    let banner_media = if banner_library {
        let in_library = |media: &Media| {
            library_config
                .as_ref()
                .is_some_and(|library| media_in_library(media, library))
        };
        let group_directory = |media: &Media| {
            tv_episode_show_directory(&library_root, &media.path).unwrap_or_else(|| {
                let group_path = metadata_group_path(
                    &library_root,
                    &media.path,
                    library_kind.as_deref().unwrap_or("movie"),
                );
                if group_path.is_file() {
                    group_path.parent().unwrap_or(&group_path).to_path_buf()
                } else {
                    group_path
                }
            })
        };
        // The lexical comparison is the common case and needs no filesystem
        // I/O. Canonicalize only when it misses, so a symlinked library still
        // resolves without one canonicalize call per media file.
        media_index
            .iter()
            .filter(|media| in_library(media))
            .find(|media| group_directory(media) == banner_directory)
            .or_else(|| {
                let canonical_banner = std::fs::canonicalize(&banner_directory).ok()?;
                media_index
                    .iter()
                    .filter(|media| in_library(media))
                    .find(|media| {
                        std::fs::canonicalize(group_directory(media))
                            .is_ok_and(|canonical| canonical == canonical_banner)
                    })
            })
    } else {
        None
    };
    // The banner is addressed by a stable media id in the banner group
    // (@rules.harbinger.media_artwork_ids).
    let banner_media_id = banner_media.map(|media| media.id.clone());
    // Match the artwork route, which accepts a banner stored under any media
    // key in the same group (plex_artwork). Restrict the check to the group's
    // own files instead of stat-ing every file in the library.
    let config_banner_exists = banner_media.is_some_and(|media| {
        let library_index = query.library.unwrap_or_default();
        let group_path = metadata_group_path(
            &library_root,
            &media.path,
            library_kind.as_deref().unwrap_or("movie"),
        );
        media_index
            .iter()
            .filter(|candidate| {
                library_config
                    .as_ref()
                    .is_some_and(|library| media_in_library(candidate, library))
                    && metadata_group_path(
                        &library_root,
                        &candidate.path,
                        library_kind.as_deref().unwrap_or("movie"),
                    ) == group_path
            })
            .any(|candidate| {
                let key = database_media_key(library_index + 1, &candidate.id);
                config_metadata_sidecar_path(&s, &key)
                    .parent()
                    .is_some_and(|path| path.join("banner.jpg").is_file())
            })
    });
    let pane_banner = if banner_media_id.is_some()
        && (banner_directory.join(".hbgr/banner.jpg").is_file() || config_banner_exists)
    {
        format!(
            r#" style="background-size:cover;background-position:center;background-attachment:fixed;background-image:linear-gradient(180deg,rgba(17,24,39,.72),rgba(17,24,39,.96)),url('{}')""#,
            item_artwork_url(&banner_media_id.unwrap(), "banner")
        )
    } else {
        String::new()
    };
    let tv_season_view = library_kind.as_deref() == Some("tv")
        && (query.season.is_some()
            || relative
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(parse_tv_season_directory)
                .is_some());
    let tv_show_view = library_kind.as_deref() == Some("tv")
        && relative.components().count() == 1
        && !tv_season_view;

    let info_panel = if audiobook_detail_item.is_some() {
        String::new()
    } else if image_photo_item.is_some() {
        // A photo's own detail view (large image, EXIF, map) is shown in the
        // main view; the metadata info panel (title, release date, runtime,
        // rating) has nothing useful for an image.
        String::new()
    } else if let Some(selected_relative) = selected_relative.as_deref() {
        if tv_episode_info(&library_root, &library_root.join(selected_relative)).is_some() {
            episode_info_panel(&s, &library_root, selected_relative).await
        } else {
            let selected_path = library_root.join(selected_relative);
            let selected_metadata = media_index
                .iter()
                .find(|media| media.path == selected_path)
                .and_then(|media| {
                    let (library_id, library) = media_library(&s, media)?;
                    let root = library
                        .folders
                        .iter()
                        .find(|folder| media.path.starts_with(folder))?;
                    let media_key = database_media_key(library_id, &media.id);
                    let group_path = metadata_group_path(root, &media.path, &library.kind);
                    read_metadata_sidecar(&s, &media_key, &group_path)
                });
            let cover_artwork = media_index
                .iter()
                .find(|media| media.path == selected_path)
                .map(|media| media_cover_url(&media.id));
            media_info_panel(
                selected_path.parent().unwrap_or(&library_root),
                selected_metadata.as_ref(),
                !sidecar_mode,
                false,
                cover_artwork.as_deref(),
            )
            .await
        }
    } else if sidecar_mode || tv_season_view || tv_show_view {
        let show_metadata_directory = library_root.join(&relative);
        let show_metadata = (tv_show_view || query.season.is_some())
            .then(|| matched_tv_show_metadata(&s, &media_index, &show_metadata_directory))
            .flatten();
        let selected_metadata = tv_show_view.then_some(show_metadata.as_ref()).flatten();
        let cover_url = if tv_show_view {
            // The opened show's hero poster is full-size
            // (@rules.harbinger.grid_artwork_small_avif); show cards in grids
            // keep the small thumbnail URL. The URL is emitted unconditionally
            // whenever the show has media: a missing cover must trigger the
            // artwork endpoint's fetch chain (poster -> frame grab ->
            // background generate) instead of silently suppressing the
            // request, so a reload lands on the artwork once it exists.
            representative_media_id(&media_index, &show_metadata_directory)
                .map(|id| item_cover_full_url(&id))
        } else if tv_season_view {
            let season = query
                .season
                .or_else(|| {
                    relative
                        .file_name()
                        .and_then(|name| name.to_str())
                        .and_then(parse_tv_season_directory)
                })
                .unwrap_or(1);
            let directory_is_season = directory
                .file_name()
                .and_then(|name| name.to_str())
                .and_then(parse_tv_season_directory)
                .is_some();
            let season_directory = if directory_is_season {
                directory.clone()
            } else {
                tv_season_directory(&directory, season, &directory)
            };
            let show_relative = relative
                .components()
                .next()
                .map(|component| PathBuf::from(component.as_os_str()))
                .unwrap_or_default();
            let show_directory = library_root.join(&show_relative);
            // Season/show covers are addressed by a media id in the group
            // (@rules.harbinger.media_artwork_ids). The URL is emitted
            // unconditionally (season first, then show): a missing cover
            // triggers the artwork endpoint's fetch chain instead of
            // suppressing the request.
            representative_media_id(&media_index, &season_directory)
                .or_else(|| representative_media_id(&media_index, &show_directory))
                .map(|id| item_artwork_url(&id, "cover"))
        } else {
            media_index
                .iter()
                .filter(|media| {
                    library_config
                        .as_ref()
                        .is_some_and(|library| media_in_library(media, library))
                })
                .find(|media| {
                    let group_path = metadata_group_path(
                        &library_root,
                        &media.path,
                        library_kind.as_deref().unwrap_or("movie"),
                    );
                    let group_directory = if group_path.is_file() {
                        group_path.parent().unwrap_or(&library_root)
                    } else {
                        group_path.as_path()
                    };
                    group_directory == directory
                        || std::fs::canonicalize(group_directory)
                            .is_ok_and(|canonical| canonical == directory)
                })
                .map(|media| media_cover_url(&media.id))
        };
        let panel_directory = query
            .season
            .map(|season| tv_season_directory(&directory, season, &directory))
            .unwrap_or_else(|| directory.clone());
        let mut panel = media_info_panel(
            &panel_directory,
            selected_metadata,
            !sidecar_mode,
            tv_show_view,
            cover_url.as_deref(),
        )
        .await;
        if tv_season_view && !panel.contains("class=\"metadata-description\"") {
            let season = query.season.or_else(|| {
                relative
                    .file_name()
                    .and_then(|name| name.to_str())
                    .and_then(parse_tv_season_directory)
            });
            let show_directory = if query.season.is_some() {
                Some(directory.as_path())
            } else {
                directory.parent()
            };
            if let (Some(season), Some(_show_directory)) = (season, show_directory) {
                let show_metadata_directory = library_root.join(if query.season.is_some() {
                    relative.as_path()
                } else {
                    relative.parent().unwrap_or(std::path::Path::new(""))
                });
                let show_metadata =
                    matched_tv_show_metadata(&s, &media_index, &show_metadata_directory);
                // Season info lives in the show record — one read, no
                // per-season sidecar (@rules.dry).
                let season_metadata = media_index
                    .iter()
                    .filter(|media| {
                        media
                            .path
                            .strip_prefix(&library_root)
                            .is_ok_and(|path| path.starts_with(&relative))
                            && tv_season_number(&library_root, &media.path) == Some(season)
                    })
                    .find_map(|media| {
                        let (library_id, library) = media_library(&s, media)?;
                        let root = library
                            .folders
                            .iter()
                            .find(|folder| media.path.starts_with(folder))?;
                        let record =
                            metadata_records::read_show_record(&s, library_id, root, &show_metadata_directory)?;
                        let season_record = record.season_record(season)?;
                        Some(serde_json::json!({
                            "name": format!("Season {season}"),
                            "overview": season_record.overview,
                        }))
                    })
                    .unwrap_or_else(|| serde_json::json!({"name": format!("Season {season}")}));
                let season_panel = render_season_description_panel(
                    &season_metadata,
                    season,
                    show_metadata.as_ref(),
                );
                panel = if season_panel.is_empty() {
                    metadata_cover_only(cover_url.as_deref())
                } else {
                    metadata_panel_with_cover(season_panel, cover_url.as_deref())
                };
            }
        }
        panel
    } else {
        String::new()
    };
    let mut directories = Vec::new();
    let mut files = Vec::new();
    let virtual_tv_view =
        library_kind.as_deref() == Some("tv") && (tv_show_view || query.season.is_some());
    // Top-level movie/TV library grids and folder browsing now render
    // client-side from /api/web/library (Phase 4d). The in-page HTML grid
    // remains only for the kinds that endpoint answers 404 for (books,
    // audiobooks); watch pages and TV show/season views stay on the HTML path.
    if library_kind
        .as_deref()
        .is_some_and(|kind| kind == "movie" || kind == "tv")
        && !watch_page
        && !tv_show_view
        && !tv_season_view
        && audiobook_detail_item.is_none()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    if audiobook_detail_item.is_none()
        && image_photo_item.is_none()
        && !library_top_level
        && !virtual_tv_view
    {
        let mut entries = match tokio::fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(_) => return StatusCode::NOT_FOUND.into_response(),
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            let Ok(file_type) = entry.file_type().await else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let child_relative = relative.join(&name);
            if file_type.is_dir() {
                directories.push((name, child_relative));
            } else if file_type.is_file()
                && web_media_type(&path).is_some()
                && selected_relative
                    .as_deref()
                    .is_none_or(|selected| selected == child_relative)
            {
                files.push((name, child_relative, path));
            }
        }
    }
    directories.sort_by_key(|(name, _)| name.to_ascii_lowercase());
    files.sort_by_key(|(name, _, _)| name.to_ascii_lowercase());

    let mut items = String::new();
    // The photo view gets no folder breadcrumb: the page shell's sidebar and
    // the browser's own back button navigate, and a path-based `?library=&path=`
    // link above every photo is clutter the photo page never needs.
    let breadcrumb_markup = if audiobook_detail_item.is_none() && image_photo_item.is_none() {
        if library_kind.as_deref() == Some("movie") {
            // Movies have no breadcrumb chain: the page's own title and
            // info strip already carry the context.
            String::new()
        } else {
            breadcrumb_nav(
                &relative,
                &query,
                selected_relative.as_deref(),
                library_kind.as_deref(),
            )
        }
    } else {
        String::new()
    };
    if !watch_page {
        items.push_str(&breadcrumb_markup);
    }
    let sidebar_library = query.library.or_else(|| {
        s.config
            .lock()
            .ok()
            .and_then(|config| (!config.libraries.is_empty()).then_some(0))
    });
    let sidebar = sidebar_nav_for(&s, &relative, sidebar_library);
    let page_heading = audiobook_detail_item
        .as_ref()
        .map(|item| {
            let title = if item.metadata.title.is_some() {
                if item.author.trim().is_empty() {
                    html(&item.title)
                } else {
                    format!("{} - {}", html(&item.author), html(&item.title))
                }
            } else {
                relative
                    .file_name()
                    .and_then(|name| name.to_str())
                    .map(html)
                    .unwrap_or_else(|| html(&item.title))
            };
            format!("<h1 id=\"page-title\" class=\"page-title\">{title}</h1>")
        })
        .unwrap_or_default();
    let mut folder_cards = String::new();
    let mut season_sections = String::new();
    let mut has_content = false;
    if let Some(item) = audiobook_detail_item.as_ref() {
        items.push_str(&audiobook_detail(
            &s,
            item,
            query.library.unwrap_or_default(),
            audiobook_catalog.as_deref(),
        ));
        items.push_str(&crate::harbinger::cross_reference::detail_section(
            &crate::harbinger::cross_reference::links_for(
                &s,
                &crate::harbinger::cross_reference::audiobook_identity(
                    query.library.unwrap_or_default(),
                    item,
                ),
            ),
        ));
        has_content = true;
    }
    if let Some(media) = image_photo_item.as_ref() {
        if selected_relative.is_some() {
            items.push_str(
                &photo_view_page(
                    &s,
                    query.library,
                    media,
                    crate::harbinger::library_sort::LibrarySort::parse(query.sort.as_deref()),
                )
                .await,
            );
            has_content = true;
        }
    }
    let section_metadata = query
        .library
        .map(|index| plex_section_metadata(&s, index + 1))
        .unwrap_or_default();
    let mut virtual_seasons = BTreeMap::<u32, Vec<&Media>>::new();
    if virtual_tv_view {
        let mut seen_episodes = std::collections::HashSet::new();
        for media in media_index.iter() {
            if !media
                .path
                .strip_prefix(&library_root)
                .is_ok_and(|path| path.starts_with(&relative))
            {
                continue;
            }
            if let Some(season) = tv_season_number(&library_root, &media.path) {
                let episode_key = tv_episode_info(&library_root, &media.path)
                    .map(|episode| format!("{season}:{}", episode.episode))
                    .unwrap_or_else(|| format!("{season}:{}", media.id));
                if !seen_episodes.insert(episode_key) {
                    continue;
                }
                virtual_seasons.entry(season).or_default().push(media);
            }
        }
        for episodes in virtual_seasons.values_mut() {
            episodes.sort_by_key(|media| {
                tv_episode_info(&library_root, &media.path)
                    .map(|episode| episode.episode)
                    .unwrap_or(u32::MAX)
            });
        }
    }
    if tv_show_view {
        for (season, episodes) in &virtual_seasons {
            let Some(representative) = episodes.first() else {
                continue;
            };
            let href = format!(
                "/?id={}&view=season&season={season}",
                url_encode(&crate::media_store::short_id(&representative.id))
            );
            let representative_path = representative
                .path
                .strip_prefix(&library_root)
                .unwrap_or(std::path::Path::new(""));
            folder_cards.push_str(&media_cover_card(
                Some(&s),
                Some(&representative.id),
                &href,
                &format!("Season {season:02}"),
                Some(&format!("{} episodes", episodes.len())),
                None,
                average_media_progress(episodes, &section_metadata),
                None,
                representative_path,
                query.library.unwrap_or_default(),
                false,
                false,
                "item",
                false,
                true,
                false,
            ));
        }
        has_content = !folder_cards.is_empty();
    }
    if query.season.is_some() && selected_relative.is_none() {
        for episode in virtual_seasons
            .get(&query.season.unwrap_or_default())
            .into_iter()
            .flatten()
        {
            let Some(episode_path) = episode.path.strip_prefix(&library_root).ok() else {
                continue;
            };
            let item_metadata = section_metadata.get(&episode.id);
            let (episode_title, episode_number) =
                tv_episode_card_labels(&library_root, &episode.path, item_metadata);
            let title = episode_title.unwrap_or_else(|| episode.title.clone());
            let href = format!(
                "/?id={}",
                url_encode(&crate::media_store::short_id(&episode.id))
            );
            items.push_str(&media_cover_card(
                Some(&s),
                Some(&episode.id),
                &href,
                &title,
                episode_number.as_deref(),
                relative.file_name().and_then(|name| name.to_str()),
                item_metadata.map(media_card_progress).unwrap_or_default(),
                None,
                episode_path,
                query.library.unwrap_or_default(),
                true,
                true,
                "item",
                false,
                true,
                true,
            ));
        }
        has_content = virtual_seasons.contains_key(&query.season.unwrap_or_default());
    } else if query.season.is_some() {
        if let Some(selected_relative) = selected_relative.as_ref() {
            if let Some(media) = media_index
                .iter()
                .find(|media| media.path == library_root.join(selected_relative))
            {
                if let (Some(name), Some(path)) = (media.path.file_name(), Some(media.path.clone()))
                {
                    files.push((
                        name.to_string_lossy().into_owned(),
                        selected_relative.clone(),
                        path,
                    ));
                }
            }
        }
    }
    if library_top_level {
        if let (Some(library_index), Some(library)) = (query.library, library_config.as_ref()) {
            let mut media = media_index
                .iter()
                .filter(|item| media_in_library(item, library))
                .collect::<Vec<_>>();
            let mut seen_paths = std::collections::HashSet::new();
            media.retain(|item| seen_paths.insert(item.path.clone()));
            crate::harbinger::library_sort::sort_items(&mut media, sort_mode, |item| {
                media_library_sort_key(item, &section_metadata)
            });
            if is_audiobook_library(&library.kind) {
                // Same non-blocking read as the SPA JSON grid
                // (@rules.harbinger.interactive_priority): the last built
                // catalog answers immediately, or the server-rendered grid
                // shows its preparing note while the build runs.
                let catalog = crate::audiobookshelf::catalog::Catalog::cached_or_refresh(&s).await;
                if let Some(catalog) = catalog {
                    if let Some(abs_library) = catalog
                        .libraries
                        .iter()
                        .find(|entry| entry.source_index == library_index)
                    {
                        let saved_progress = audiobook_progress_map(&s);
                        let mut items = abs_library.items.iter().collect::<Vec<_>>();
                        items.retain(|item| {
                            let author_ok = query.author.as_deref().is_none_or(|author| {
                                author.trim().is_empty()
                                    || crate::books::catalog::authors_compatible(
                                        Some(&item.author),
                                        Some(author),
                                    )
                            });
                            let series_ok = query.series.as_deref().is_none_or(|series| {
                                series.trim().is_empty()
                                    || item.metadata.series.iter().any(|value| {
                                        crate::harbinger::library_sort::series_base(value)
                                            .to_lowercase()
                                            .contains(
                                                &crate::harbinger::library_sort::series_base(series)
                                                    .to_lowercase(),
                                            )
                                    })
                            });
                            let genre_ok = query.genre.as_deref().is_none_or(|genre| {
                                let genre = genre.trim().to_lowercase();
                                genre.is_empty()
                                    || item
                                        .metadata
                                        .genres
                                        .iter()
                                        .chain(item.metadata.tags.iter())
                                        .any(|tag| tag.to_lowercase().contains(&genre))
                            });
                            author_ok && series_ok && genre_ok
                        });
                        crate::harbinger::library_sort::sort_series_grid(
                            &mut items,
                            query.series.as_deref(),
                            sort_mode,
                            |item, series| audiobook_series_sequence(item, series),
                            |item| {
                                crate::harbinger::library_sort::LibrarySortKey::new(
                                    &item.title,
                                    Some(&item.author),
                                    item.added_ms,
                                    Some(item.metadata.published_year.as_str()),
                                    saved_progress
                                        .get(&item.id)
                                        .is_some_and(|progress| progress.2),
                                )
                            },
                        );
                        let (range, more) = library_page_bounds(items.len(), library_offset);
                        library_has_more = more;
                        for item in &items[range] {
                            let Some(item_relative) = abs_library
                                .folders
                                .iter()
                                .find_map(|folder| {
                                    item.path
                                        .strip_prefix(std::path::Path::new(&folder.full_path))
                                        .ok()
                                        .map(std::path::PathBuf::from)
                                })
                            else {
                                continue;
                            };
                            let progress = saved_progress
                                .get(&item.id)
                                .copied()
                                .unwrap_or((0, None, false));
                            let related = crate::harbinger::cross_reference::card_links(
                                &crate::harbinger::cross_reference::links_for(
                                    &s,
                                    &crate::harbinger::cross_reference::audiobook_identity(
                                        library_index,
                                        item,
                                    ),
                                ),
                            );
                            folder_cards.push_str(&audiobook_media_card(
                                item,
                                &item_relative,
                                library_index,
                                progress,
                                &related,
                            ));
                        }
                    }
                } else {
                    folder_cards.push_str(
                        "<p class=\"note\">Preparing the audiobook catalog. This page will refresh automatically.</p>",
                    );
                }
            } else if crate::harbinger::is_book_library(&library.kind) {
                let catalog = crate::books::catalog::Catalog::load_async(&s).await;
                let user_id = crate::books::progress::web_user_id(&s, &headers);
                let (cards, more) = crate::books::api::library_cards(
                    &catalog,
                    &s,
                    &user_id,
                    library_index,
                    library_offset,
                    sort_mode,
                    query.author.as_deref(),
                    query.series.as_deref(),
                    query.genre.as_deref(),
                );
                library_has_more = more;
                folder_cards.push_str(&cards);
            } else if library.kind == "tv" {
                let mut shows =
                    plex_tv_show_groups(library_index + 1, &library.folders, media.iter().copied());
                crate::harbinger::library_sort::sort_items(&mut shows, sort_mode, |show| {
                    show_library_sort_key(show, &library.folders, &section_metadata)
                });
                let (range, more) = library_page_bounds(shows.len(), library_offset);
                library_has_more = more;
                for show in &shows[range] {
                    let Some(representative) = show.episodes.iter().max_by_key(|episode| {
                        section_metadata
                            .get(&episode.id)
                            .and_then(|metadata| metadata.get("mplex_last_viewed_at"))
                            .and_then(serde_json::Value::as_i64)
                            .unwrap_or_default()
                    }) else {
                        continue;
                    };
                    let Some((folder_index, source_root)) = library
                        .folders
                        .iter()
                        .enumerate()
                        .find(|(_, root)| representative.path.starts_with(*root))
                    else {
                        continue;
                    };
                    let show_path = representative
                        .path
                        .strip_prefix(source_root)
                        .ok()
                        .and_then(|path| path.components().next())
                        .map(|component| PathBuf::from(component.as_os_str()));
                    let Some(show_path) = show_path else {
                        continue;
                    };

                    let progress = average_media_progress(&show.episodes, &section_metadata);
                    let unwatched = unwatched_episode_count(
                        &show.episodes,
                        &library.folders,
                        &section_metadata,
                    );
                    let season_count = show
                        .episodes
                        .iter()
                        .filter_map(|episode| {
                            library
                                .folders
                                .iter()
                                .find(|root| episode.path.starts_with(*root))
                                .and_then(|root| tv_season_number(root, &episode.path))
                        })
                        .collect::<BTreeSet<_>>()
                        .len();
                    let season_label = format!(
                        "{season_count} season{}",
                        if season_count == 1 { "" } else { "s" }
                    );

                    let Some(representative_path) =
                        representative.path.strip_prefix(source_root).ok()
                    else {
                        continue;
                    };
                    let folder_query = (folder_index > 0)
                        .then(|| format!("folder={folder_index}&"))
                        .unwrap_or_default();
                    let href = tv_show_href(&folder_query, library_index + 1, source_root, representative);
                    let show_year =
                        identity_year(&section_metadata, &representative.id, &show.title);
                    let related = crate::harbinger::cross_reference::card_links(
                        &crate::harbinger::cross_reference::links_for(
                            &s,
                            &crate::harbinger::cross_reference::tv_identity(
                                library_index,
                                &show_path.to_string_lossy(),
                                &show.title,
                                show_year,
                            ),
                        ),
                    );
                    folder_cards.push_str(&media_cover_card_with_related(
                        Some(&s),
                        Some(&representative.id),
                        &href,
                        &show.title,
                        Some(&season_label),
                        None,
                        progress,
                        Some(unwatched),
                        representative_path,
                        library_index,
                        true,
                        true,
                        "show",
                        false,
                        true,
                        &related,
                        false,
                    ));
                }
            } else {
                let (range, more) = library_page_bounds(media.len(), library_offset);
                library_has_more = more;
                for media_item in &media[range] {
                    let Some(source_root) = library
                        .folders
                        .iter()
                        .find(|root| media_item.path.starts_with(*root))
                    else {
                        continue;
                    };
                    let Some(media_path) = media_item.path.strip_prefix(source_root).ok() else {
                        continue;
                    };
                    let folder = media_path.parent().unwrap_or(std::path::Path::new(""));
                    let item_metadata = section_metadata.get(&media_item.id);
                    folder_cards.push_str(&media_card_with_state(
                        &s,
                        media_item,
                        library,
                        item_metadata,
                        source_root,
                        folder,
                        media_path,
                        library_index,
                        false,
                    ));
                }
            }
            has_content = !folder_cards.is_empty();
        }
    }
    for (name, child_relative) in directories {
        if library_kind.as_deref() == Some("tv") {
            continue;
        }
        has_content = true;
        let directory = directory.join(&name);
        if library_kind.as_deref() == Some("tv") && parse_tv_season_directory(&name).is_some() {
            let season_number = parse_tv_season_directory(&name).unwrap_or_default();
            let mut season_entries = match tokio::fs::read_dir(&directory).await {
                Ok(entries) => entries,
                Err(_) => continue,
            };
            let mut episode_count = 0;
            while let Ok(Some(entry)) = season_entries.next_entry().await {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with('.')
                    || !entry.file_type().await.is_ok_and(|kind| kind.is_file())
                    || media_type(&path).is_none()
                {
                    continue;
                }
                episode_count += 1;
            }
            if episode_count > 0 {
                let season_path = directory.clone();
                let season_media = media_index
                    .iter()
                    .filter(|media| media.path.starts_with(&season_path))
                    .collect::<Vec<_>>();
                let progress = average_media_progress(&season_media, &section_metadata);
                let season_card = season_media
                    .first()
                    .map(|representative| {
                        media_cover_card(
                            Some(&s),
                            Some(&representative.id),
                            &format!(
                                "/?library={}&path={}",
                                query.library.unwrap_or_default(),
                                url_encode(&child_relative.to_string_lossy())
                            ),
                            &format!("Season {season_number:02}"),
                            Some(&format!("{episode_count} episodes")),
                            None,
                            progress,
                            None,
                            representative
                                .path
                                .strip_prefix(&library_root)
                                .unwrap_or(std::path::Path::new("")),
                            query.library.unwrap_or_default(),
                            false,
                            false,
                            "item",
                            false,
                            true,
                            false,
                        )
                    })
                    .unwrap_or_default();
                season_sections.push_str(&format!(
                    r#"<section class="tv-season"><div class="tv-season-card">{season_card}</div></section>"#
                ));
                continue;
            }
        }
        let include_audio = library_kind.as_deref() == Some("audiobooks");
        let media_count = media_file_count(&directory, include_audio, library_kind.as_deref())
            .await;
        if media_count > 0 {
            let preview = first_media_file(&directory, include_audio, library_kind.as_deref())
                .await
                .and_then(|path| path.strip_prefix(&library_root).ok().map(PathBuf::from));
            let preview_id = preview_media_id(&media_index, &library_root, preview.as_deref());
            let cover_id = (sidecar_mode
                && tokio::fs::metadata(directory.join(".hbgr/cover.jpg"))
                    .await
                    .is_ok())
            .then(|| representative_media_id(&media_index, &directory))
            .flatten();
            let banner_id = (sidecar_mode
                && tokio::fs::metadata(directory.join(".hbgr/banner.jpg"))
                    .await
                    .is_ok())
            .then(|| representative_media_id(&media_index, &directory))
            .flatten();
            folder_cards.push_str(&folder_card(
                &name,
                &child_relative,
                query.library,
                query.folder,
                preview_id.as_deref(),
                cover_id.as_deref(),
                banner_id.as_deref(),
                None,
            ));
        }
    }
    for (name, child_relative, path) in files {
        has_content = true;
        if let Some((_, mime)) = web_media_type(&path) {
            let matched_media = web_media_for_relative(&s, &library_root, &child_relative).await;
            if tv_season_view && selected_relative.is_none() {
                let item_metadata = matched_media
                    .as_ref()
                    .and_then(|media| section_metadata.get(&media.id));
                let media_path = library_root.join(&child_relative);
                let (episode_title, episode_number) =
                    tv_episode_card_labels(&library_root, &media_path, item_metadata);
                let title = episode_title.unwrap_or_else(|| tv_episode_display_name(&name));
                let show_title = child_relative
                    .components()
                    .next()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned());
                let folder = child_relative.parent().unwrap_or(std::path::Path::new(""));
                let library = query.library.unwrap_or_default();
                let href = matched_media
                    .as_ref()
                    .map(|media| {
                        format!(
                            "/?id={}",
                            url_encode(&crate::media_store::short_id(&media.id))
                        )
                    })
                    .unwrap_or_else(|| {
                        format!(
                            "/?library={library}&path={}&episode={}",
                            url_encode(&folder.to_string_lossy()),
                            url_encode(&child_relative.to_string_lossy())
                        )
                    });
                let progress = item_metadata.map(media_card_progress).unwrap_or_default();
                items.push_str(&media_cover_card(
                    Some(&s),
                    matched_media.as_ref().map(|media| media.id.as_str()),
                    &href,
                    &title,
                    episode_number.as_deref(),
                    show_title.as_deref(),
                    progress,
                    None,
                    &child_relative,
                    library,
                    true,
                    true,
                    "item",
                    false,
                    true,
                    true,
                ));
                continue;
            }
            // The opened item's own cover is full-size; grids and shelves
            // serve the small AVIF (@rules.harbinger.grid_artwork_small_avif).
            let artwork = matched_media
                .as_ref()
                .map(|media| item_cover_full_url(&media.id));
            let artwork = if artwork.is_some() {
                artwork
            } else if sidecar_mode
                && tokio::fs::metadata(
                    path.parent()
                        .unwrap_or(std::path::Path::new("."))
                        .join(".hbgr/cover.jpg"),
                )
                .await
                .is_ok()
            {
                // The folder cover is addressed by a media id inside the folder
                // (@rules.harbinger.media_artwork_ids).
                path.parent().and_then(|parent| {
                    representative_media_id(&media_index, parent)
                        .map(|id| item_cover_full_url(&id))
                })
            } else {
                None
            };
            let subtitles = if let Some(media) = matched_media.as_ref() {
                subtitle_tracks(&s, media).await
            } else {
                Vec::new()
            };
            let audio_tracks = if let Some(media) = matched_media.as_ref() {
                web_audio_tracks(&s, media).await
            } else {
                Vec::new()
            };
            let stream_selection = matched_media.as_ref().and_then(|media| {
                s.plex_stream_selections
                    .lock()
                    .ok()
                    .and_then(|selections| selections.get(&plex_part_id(media)).copied())
            });
            let selected_audio = stream_selection.and_then(|selection| selection.audio_stream_id);
            let selected_subtitle = matched_media
                .as_ref()
                .map(|media| selected_web_subtitle_stream_id(&s, media, &subtitles));
            let bilingual_stream_id = matched_media
                .as_ref()
                .filter(|_| bilingual_enabled)
                .map(|media| {
                    plex_translated_subtitle_id(media, &language_primary, &language_secondary)
                })
                .unwrap_or_default();
            let player_title = matched_media
                .as_ref()
                .and_then(|media| section_metadata.get(&media.id))
                .and_then(|metadata| metadata.get("mplex_episode_metadata"))
                .and_then(|metadata| metadata.get("name"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or(&name);
            let marker_json = matched_media
                .as_ref()
                .and_then(|media| {
                    s.db.lock()
                        .ok()
                        .and_then(|db| markers::markers_for_media(&db, &media.id).ok())
                })
                .map(|markers| markers::web_markers_json(&markers))
                .unwrap_or_else(|| "[]".to_owned());
            let player_markup = web_client_item(
                player_title,
                matched_media.as_ref().map(|media| media.id.as_str()),
                mime,
                &subtitles,
                &audio_tracks,
                artwork,
                selected_audio,
                selected_subtitle,
                bilingual_enabled,
                bilingual_stream_id,
                &audio_language_primary,
                audio_language_secondary.as_deref(),
                &language_primary,
                &language_secondary,
                &marker_json,
                &skip_intro_mode,
                &skip_credits_mode,
            );
            if watch_page {
                player_article = player_markup;
                watch_marker_json = marker_json;
                watch_audio_summary = audio_track_summary(
                    &audio_tracks,
                    &audio_language_primary,
                    audio_language_secondary.as_deref(),
                );
                watch_subtitle_summary = subtitle_track_summary(
                    &subtitles,
                    &subtitle_language_primary,
                    &subtitle_language_secondary,
                );
            } else {
                items.push_str(&player_markup);
            }
        }
    }
    if tv_show_view {
        if let Some(title) = relative.file_name().and_then(|name| name.to_str()) {
            let show_path = relative.to_string_lossy();
            items.push_str(&crate::harbinger::cross_reference::detail_section(
                &crate::harbinger::cross_reference::links_for(
                    &s,
                    &crate::harbinger::cross_reference::tv_identity(
                        query.library.unwrap_or_default(),
                        &show_path,
                        title,
                        title_year(title),
                    ),
                ),
            ));
        }
    } else if library_kind.as_deref() == Some("movie") {
        let selected_movie = selected_relative
            .as_deref()
            .map(std::path::PathBuf::from)
            .or_else(|| requested_path.is_file().then(|| relative.clone()));
        if let Some(selected) = selected_movie {
            let selected_path = library_root.join(&selected);
            if let Some(media_item) = media_index.iter().find(|item| item.path == selected_path) {
                let metadata = section_metadata.get(&media_item.id);
                let title = metadata
                    .and_then(|metadata| metadata.get("title"))
                    .and_then(serde_json::Value::as_str)
                    .unwrap_or(&media_item.title);
                let year = identity_year(&section_metadata, &media_item.id, title)
                    .or_else(|| title_year(&media_item.title));
                items.push_str(&crate::harbinger::cross_reference::detail_section(
                    &crate::harbinger::cross_reference::links_for(
                        &s,
                        &crate::harbinger::cross_reference::movie_identity(
                            query.library.unwrap_or_default(),
                            &selected.to_string_lossy(),
                            title,
                            year,
                        ),
                    ),
                ));
            }
        }
    }
    items.push_str(&folder_cards);
    if library_has_more {
        items.push_str(&format!(
            "<div id=\"library-sentinel\" data-next-offset=\"{}\" data-page-size=\"{}\" style=\"grid-column:1/-1;height:1px\"></div>",
            library_offset + WEB_LIBRARY_PAGE_SIZE,
            WEB_LIBRARY_PAGE_SIZE
        ));
    }
    items.push_str(&season_sections);
    if !has_content {
        items.push_str(r#"<p class="note">No supported media or subfolders here.</p>"#);
    }
    let watch_media = watch_page
        .then(|| {
            media_index.iter().find(|media| {
                media.path
                    == library_root.join(
                        selected_relative
                            .as_deref()
                            .unwrap_or(std::path::Path::new("")),
                    )
            })
        })
        .flatten();
    let watch_info = match watch_media {
        Some(media) => media_info_for(&s, media).await,
        None => None,
    };
    let watch_detail = watch_media.map(|media| {
        let metadata = section_metadata.get(&media.id);
        let root = library_config
            .as_ref()
            .and_then(|library| {
                library
                    .folders
                    .iter()
                    .find(|root| media.path.starts_with(*root))
            })
            .cloned()
            .unwrap_or_else(|| library_root.clone());
        watch_detail(
            library_kind.as_deref().unwrap_or("movie"),
            &root,
            media,
            metadata,
            watch_info.as_ref(),
            &watch_audio_summary,
            &watch_subtitle_summary,
        )
    });
    let secondary_rail_markup =
        if let (Some(media), Some(detail)) = (watch_media, watch_detail.as_ref()) {
            let artwork = media_cover_url(&media.id);
            watch_rail_markup(
                media_index.as_slice(),
                &section_metadata,
                library_config.as_ref(),
                Some(media),
                Some(&artwork),
                detail,
            )
        } else {
            String::new()
        };
    let movie_info_strip_markup = if watch_page {
        let detail = watch_detail.as_ref();
        let title = detail
            .map(|detail| detail.title.as_str())
            .unwrap_or("Untitled");
        // The chip shows the item's navigation id — the same 7-char id the
        // URLs, artwork, and playback routes use — not the internal
        // section-index key.
        let media_id = watch_media
            .as_ref()
            .map(|m| crate::media_store::short_id(&m.id))
            .unwrap_or_else(|| "—".to_owned());
        let year = detail.map(|detail| detail.year.as_str()).unwrap_or("—");
        let duration = detail.map(|detail| detail.runtime.as_str()).unwrap_or("—");
        let resolution = detail
            .map(|detail| detail.resolution.as_str())
            .unwrap_or("—");
        let codec_label = detail.map(|detail| detail.codec.as_str()).unwrap_or("—");
        let watch_metadata = watch_media.and_then(|media| section_metadata.get(&media.id));
        let episode_overview = if library_kind.as_deref() == Some("tv") {
            match selected_relative.as_deref() {
                Some(relative) => tv_episode_overview(&s, &library_root, relative).await,
                None => None,
            }
        } else {
            None
        };
        let synopsis = if library_kind.as_deref() == Some("tv") {
            episode_overview.or_else(|| {
                metadata_text(
                    watch_metadata.and_then(|metadata| metadata.get("mplex_episode_metadata")),
                    &["overview", "description", "summary"],
                )
            })
        } else {
            metadata_text(
                watch_metadata,
                &["summary", "Summary", "overview", "description"],
            )
        }
        .unwrap_or_else(|| "No synopsis available yet.".to_owned());
        let rel_str = selected_relative
            .as_deref()
            .and_then(|p| p.to_str())
            .unwrap_or("");
        let lib_str = query.library.map(|i| i.to_string()).unwrap_or_default();
        let info_url = selected_relative
            .as_deref()
            .and_then(|relative| preview_media_id(&media_index, &library_root, Some(relative)))
            .map(|id| web_info_url(&id))
            .unwrap_or_default();
        let episode_chip = detail
            .and_then(|detail| detail.episode.as_deref())
            .map(|episode| {
                format!(
                    r#"<span id="meta-episode" class="meta-chip tabular-nums">{}</span>"#,
                    html(episode)
                )
            })
            .unwrap_or_default();
        let rating_chip = detail
            .and_then(|detail| detail.rating.as_deref())
            .map(|rating| {
                format!(
                    r#"<span id="meta-rating" class="meta-chip tabular-nums" title="Rating">★ {}</span>"#,
                    html(rating)
                )
            })
            .unwrap_or_default();
        format!(
            r##"<section class="movie-info-strip" aria-label="Movie details and actions">
  <div class="info-header-row">
    <div>
      <h1 id="movie-title" class="movie-title">{title}</h1>
      <div class="meta-badges-row">
        <span id="meta-year" class="meta-chip tabular-nums">{year}</span>
        {rating_chip}
        <span id="meta-runtime" class="meta-chip tabular-nums">{duration}</span>
        <span id="meta-res" class="meta-chip accent tabular-nums">{resolution}</span>
        <span id="meta-codec" class="meta-chip">{codec_label}</span>
        {episode_chip}
        <span id="meta-id" class="meta-chip tabular-nums">ID: {media_id}</span>
      </div>
    </div>
    <div class="quick-actions-row">
      <button type="button" id="btn-watched" class="action-chip-btn" aria-pressed="false">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polyline points="20 6 9 17 4 12"></polyline></svg>
        <span id="label-watched">Watched</span>
      </button>
      <button type="button" id="btn-favorite" class="action-chip-btn" aria-pressed="false">
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20.84 4.61a5.5 5.5 0 0 0-7.78 0L12 5.67l-1.06-1.06a5.5 5.5 0 0 0-7.78 7.78l1.06 1.06L12 21.23l7.78-7.78 1.06-1.06a5.5 5.5 0 0 0 0-7.78z"></path></svg>
        <span id="label-favorite">Favorite</span>
      </button>
      <button type="button" id="btn-fix-match" class="action-chip-btn" data-fix-match data-library="{lib_str}" data-folder="{folder_str}" data-path="{rel_escaped}"><span>Match Metadata</span></button>
      <button type="button" id="btn-open-info" class="action-chip-btn" data-media-info data-info-url="{info_url}" data-skip-markers="{marker_json}" aria-label="Stream info" title="Stream info"><span>Stream Info</span></button>
    </div>
  </div>
  <p id="movie-synopsis" class="compact-synopsis" data-expandable>{synopsis}</p>
</section>"##,
            title = html(title),
            year = html(&year),
            duration = html(&duration),
            resolution = html(&resolution),
            codec_label = html(&codec_label),
            episode_chip = episode_chip,
            rating_chip = rating_chip,
            media_id = html(&media_id),
            info_url = html(&info_url),
            marker_json = html(&watch_marker_json),
            synopsis = html(&synopsis),
            rel_escaped = html(rel_str),
            lib_str = html(&lib_str),
            folder_str = query
                .folder
                .map(|folder| folder.to_string())
                .unwrap_or_default(),
        )
    } else {
        String::new()
    };
    let content_markup = if missing_media_id {
        r#"<div class="standard-layout"><section class="library" id="mplex-not-found"><h1 id="mplex-not-found-title">Not found</h1><p class="note" id="mplex-not-found-message">That media is no longer available. It may have been moved or deleted.</p><p><a class="ctrl-btn" id="mplex-not-found-home" data-spa-link href="/">Back to home</a></p></section></div>"#.to_owned()
    } else if watch_page {
        format!(
            r#"<div class="watch-grid">
  <div class="primary-column">
    {breadcrumb}
    {player}
    {movie_info_strip}
    <section class="library">{items}</section>
  </div>
  {rail}
</div>"#,
            breadcrumb = breadcrumb_markup,
            player = player_article,
            movie_info_strip = movie_info_strip_markup,
            items = items,
            rail = secondary_rail_markup
        )
    } else {
        format!(
            r#"<div class="standard-layout">
  {heading}{info}
  <section class="library">{items}</section>
</div>"#,
            heading = page_heading,
            info = info_panel,
            items = items
        )
    };
    (
        [(header::CACHE_CONTROL, "no-store")],
        Html(add_build_info_footer(format!(
        r#"<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <link rel="icon" href="/favicon.ico" sizes="any">
  <title>harbinger</title>
  <style>
    {}
    :root {{ color-scheme: dark; font-family: system-ui, sans-serif; }}
    html {{ -webkit-text-size-adjust: 100%; text-size-adjust: 100%; }}
    body {{ margin: 0; background: #111827; color: #f9fafb; }}
    a, button, summary, select {{ touch-action: manipulation; }}
    img, video {{ max-width: 100%; }}
    .app-shell {{ display: grid; grid-template-columns: 240px minmax(0, 1fr); min-height: 100vh; transition: grid-template-columns .2s ease; }}
    .app-shell.sidebar-collapsed {{ grid-template-columns: 68px minmax(0, 1fr); }}
    .sidebar {{ position: sticky; top: 0; height: 100vh; box-sizing: border-box; padding: 1.25rem .9rem; border-right: 1px solid #263244; background: #0d1421; }}
    .sidebar-brand {{ display: block; padding: .5rem .7rem 1.5rem; color: #f9fafb; font-size: 1.25rem; font-weight: 700; text-decoration: none; letter-spacing: .02em; }}
    .sidebar-top {{ display: flex; align-items: center; justify-content: space-between; gap: .4rem; padding-bottom: 1rem; }}
    .sidebar-top .sidebar-brand {{ padding-bottom: 0; }}
    .sidebar-toggle {{ display: grid; place-items: center; width: 2rem; height: 2rem; border: 0; border-radius: .4rem; color: #cbd5e1; background: transparent; cursor: pointer; font-size: 1.15rem; }}
    .sidebar-toggle:hover {{ background: #17243a; color: #fff; }}
    .sidebar-label {{ padding: 0 .7rem .45rem; color: #6b7280; font-size: .7rem; font-weight: 700; letter-spacing: .1em; text-transform: uppercase; }}
    .sidebar-nav {{ display: grid; gap: .25rem; }}
    .sidebar-link {{ display: flex; align-items: center; gap: .7rem; padding: .65rem .7rem; border-radius: .5rem; color: #cbd5e1; text-decoration: none; }}
    .sidebar-link:hover {{ background: #17243a; color: #fff; }}
    .sidebar-link.active {{ background: #1d4ed8; color: #fff; }}
    .sidebar-icon {{ width: 1.3rem; text-align: center; font-size: 1.1rem; }}
    .sidebar-library {{ overflow-wrap: anywhere; }}
    .sidebar-collapsed .sidebar-top {{ justify-content: center; }}
    .sidebar-collapsed .sidebar-brand, .sidebar-collapsed .sidebar-label, .sidebar-collapsed .sidebar-link {{ font-size: 0; }}
    .sidebar-collapsed .sidebar-toggle {{ transform: rotate(180deg); }}
    .sidebar-collapsed .sidebar-link {{ justify-content: center; padding-left: 0; padding-right: 0; }}
    .sidebar-collapsed .sidebar-icon {{ font-size: 1.1rem; }}
    .sidebar-settings-group {{ margin: 0; }}
    .sidebar-settings-group > summary {{ list-style: none; cursor: pointer; }}
    .sidebar-settings-group > summary::-webkit-details-marker {{ display: none; }}
    .sidebar-settings-group > summary::marker {{ content: ""; }}
    .sidebar-collapsed .sidebar-settings-group[open] .sidebar-subnav {{ display: none; }}
    .sidebar-collapsed .sidebar-chevron {{ display: none; }}
    main {{ min-width: 0; max-width: 1100px; width: 100%; box-sizing: border-box; margin: 0 auto; padding: 2rem 1rem; position: relative; z-index: 1; }}
    h1 {{ margin-top: 0; overflow-wrap: anywhere; }}
    .brand {{ color: inherit; text-decoration: none; }}
    .library {{ display: grid; grid-template-columns: repeat(auto-fill, minmax({}px, 1fr)); align-items: start; gap: 1rem; }}
    .library-sort-bar {{ display: flex; align-items: center; gap: .5rem; margin: 0 0 .9rem; color: #9ca3af; }}
    .library-sort-bar select {{ padding: .45rem .65rem; border: 1px solid #374151; border-radius: .4rem; color: #f9fafb; background: #111827; font: inherit; }}
    .library-sort-bar label {{ font-size: .8rem; }}
    .media-card {{ position: relative; min-width: 0; padding: .7rem; border: 1px solid transparent; border-radius: .6rem; background: #1f2937; transition: border-color .15s, transform .15s; }}
    .media-card:hover {{ border-color: #374151; transform: translateY(-2px); }}
    .media-card-artwork {{ position: relative; }}
    .media-card-episode .media-card-cover, .media-card-episode .media-card-cover img {{ aspect-ratio: 16 / 9; }}
        .media-card-info {{ display: grid; gap: .12rem; padding: .55rem 0 0; color: inherit; text-align: center; text-decoration: none; }}
    .media-card-title {{ display: block; height: 2.4em; overflow: hidden; margin: .25rem 0 .15rem; font-size: .8rem; font-weight: 500; line-height: 1.2; }}
    .media-card-tv .media-card-title {{ height: auto; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
    .media-card-subtitle, .media-card-details {{ overflow: hidden; color: #9ca3af; font-size: .75rem; line-height: 1.35; text-overflow: ellipsis; white-space: nowrap; }}
    .media-card-progress-row {{ display: flex; align-items: center; gap: .45rem; margin: .3rem 0 0; }}
    .media-card-progress {{ flex: 1 1 auto; min-width: 0; height: .3rem; border-radius: 999px; background: #374151; overflow: hidden; }}
    .media-card-progress span {{ display: block; height: 100%; border-radius: inherit; background: linear-gradient(90deg, #2563eb, #22c55e); }}
    .media-card-percent {{ flex: 0 0 auto; color: #93c5fd; font-size: .68rem; line-height: 1; }}
    .media-card-menu {{ position: absolute; right: 0; bottom: 0; z-index: 80; }}
    .media-card-menu summary {{ display: grid; min-width: 1.5rem; padding: .2rem .4rem; place-items: center; border: 0; border-radius: .35rem 0 0 0; color: #fff; background: rgba(17,24,39,.8); font-size: .85rem; font-weight: 700; line-height: 1; list-style: none; cursor: pointer; }}
    .media-card-menu summary::-webkit-details-marker {{ display: none; }}
    .media-card-menu-items {{ position: absolute; right: 0; bottom: calc(100% + .35rem); z-index: 81; display: grid; min-width: 12.5rem; gap: .2rem; padding: .35rem; border: 1px solid #374151; border-radius: .5rem; background: #111827; box-shadow: 0 8px 24px #0008; }}
    .media-card-menu-items button {{ padding: .55rem .65rem; border: 0; border-radius: .3rem; color: #e5e7eb; background: transparent; font: inherit; font-size: .78rem; text-align: left; cursor: pointer; }}
    .media-card-menu-items button:hover {{ background: #263244; }}
    .tv-season {{ min-width: 0; }}
    .tv-season h2 {{ margin: .75rem 0 .6rem; }}
    .tv-season-card {{ width: 100%; max-width: 100%; }}
    .breadcrumb {{ grid-column: 1 / -1; }}
    article, .folder-card {{ width: 100%; box-sizing: border-box; }}
    article {{ grid-column: span 4; min-width: 0; }}
    article {{ overflow: hidden; border: 1px solid #374151; border-radius: .75rem; background: #1f2937; }}
    .player-stage {{ position: relative; }}
    video {{ display: block; width: 100%; aspect-ratio: 16 / 9; margin: 0 auto; background: #000; }}
    .skip-controls {{ position: absolute; right: .9rem; bottom: 4.2rem; z-index: 3; display: flex; gap: .5rem; }}
    .skip-controls button[hidden] {{ display: none; }}
    .skip-controls button {{ padding: .55rem .8rem; border: 1px solid rgba(255,255,255,.3); border-radius: .45rem; color: #f9fafb; background: rgba(17,24,39,.88); font: inherit; font-weight: 700; cursor: pointer; }}
    .skip-controls button:hover, .skip-controls button:focus-visible {{ border-color: #93c5fd; background: #1d4ed8; }}
    body.theatre-mode .theatre-card .skip-controls {{ bottom: 5rem; }}
    .details {{ padding: .9rem 1rem 1rem; }}
    h2 {{ font-size: 1rem; margin: 0 0 .4rem; overflow-wrap: anywhere; }}
    .play-actions {{ display: flex; flex-wrap: wrap; align-items: center; gap: .5rem; margin: .7rem 0; }}
    .play-actions button, .subtitle-picker select, .audio-picker select {{ padding: .45rem .65rem; }}
    .match-form {{ display: flex; flex-wrap: wrap; gap: .4rem; margin-top: .6rem; }} .match-form input {{ min-width: 0; flex: 1 1 12rem; padding: .45rem .6rem; border: 1px solid #4b5563; border-radius: .35rem; color: #fff; background: #111827; }} .match-form button {{ padding: .45rem .65rem; }}
    dialog {{ position: relative; max-width: min(760px, calc(100vw - 2rem)); width: 100%; color: #f9fafb; border: 1px solid #4b5563; border-radius: .75rem; background: #111827; }} dialog::backdrop {{ background: rgba(0,0,0,.7); }} dialog form {{ position: absolute; top: .75rem; right: .75rem; margin: 0; }} dialog form button {{ padding: .35rem .6rem; }}
    .theatre-button {{ background: #4b5563; }}
    body.theatre-mode main {{ max-width: none; padding: 0; }}
    body.theatre-mode .library {{ display: block; }}
    body.theatre-mode article:not(.theatre-card), body.theatre-mode .breadcrumb, body.theatre-mode .folder-card {{ display: none; }}
    body.theatre-mode .theatre-card {{ width: 100%; min-height: 100vh; border: 0; border-radius: 0; }}
    body.theatre-mode .theatre-card video {{ width: 100%; max-height: calc(100vh - 8rem); aspect-ratio: 16 / 9; object-fit: contain; }}
    .subtitle-picker, .audio-picker {{ display: inline-flex; align-items: center; gap: .35rem; color: #cbd5e1; font-size: .9rem; }}
    .subtitle-picker select, .audio-picker select {{ border: 1px solid #4b5563; border-radius: .35rem; color: #fff; background: #111827; }}
    .subtitle-note, .audio-note {{ color: #9ca3af; font-size: .8rem; }}
    .subtitle-translation {{ display: flex; flex-wrap: wrap; align-items: end; gap: .45rem; margin-top: .55rem; }}
    .subtitle-translation label {{ display: grid; gap: .2rem; color: #cbd5e1; font-size: .75rem; }}
    .subtitle-translation select, .subtitle-translation button {{ padding: .4rem .55rem; border: 1px solid #4b5563; border-radius: .35rem; color: #fff; background: #111827; }}
    .subtitle-search-dialog {{ position: fixed; max-width: 34rem; width: calc(100% - 3rem); padding: 1.4rem; border: 1px solid #374151; border-radius: .6rem; color: #fff; background: #111827; }}
    .subtitle-search-dialog::backdrop {{ background: rgba(0, 0, 0, .6); }}
    .subtitle-search-dialog-close {{ position: absolute; top: .65rem; right: .65rem; min-width: 2.4rem; padding: .3rem .55rem; }}
    .subtitle-search-row {{ display: flex; flex-wrap: wrap; gap: .5rem; align-items: end; margin: .9rem 0; }}
    .subtitle-search-row select {{ padding: .4rem .55rem; border: 1px solid #4b5563; border-radius: .35rem; color: #fff; background: #0b1220; }}
    .subtitle-search-status {{ min-height: 1.2rem; color: #cbd5e1; font-size: .8rem; }}
    .subtitle-search-results {{ display: grid; gap: .5rem; max-height: 40vh; overflow-y: auto; }}
    .subtitle-search-result {{ display: flex; align-items: center; justify-content: space-between; gap: .9rem; padding: .6rem .75rem; border: 1px solid #374151; border-radius: .5rem; background: #1f2937; }}
    .subtitle-search-result-copy {{ display: grid; gap: .15rem; min-width: 0; }}
    .subtitle-search-result-copy strong {{ overflow-wrap: anywhere; }}
    .subtitle-search-result-copy span {{ color: #9ca3af; font-size: .75rem; }}
    .translation-status {{ flex-basis: 100%; min-height: 1.2rem; color: #9ca3af; font-size: .8rem; }}
    .translation-status[role="alert"] {{ color: #fca5a5; font-weight: 600; }}
    .translation-source-label {{ flex-basis: 100%; color: #9ca3af; font-size: .75rem; }}
    .translation-progress {{ flex-basis: 100%; width: 100%; height: .65rem; accent-color: #22c55e; }}
    .translation-progress-label {{ flex-basis: 100%; color: #9ca3af; font-size: .75rem; }}
    .breadcrumb {{ display: flex; flex-wrap: wrap; align-items: center; gap: .35rem; box-sizing: border-box; color: #9ca3af; }}
    .breadcrumb a {{ padding: .35rem .55rem; border-radius: .35rem; text-decoration: none; }}
    .breadcrumb a:hover {{ background: #24344d; }}
    .breadcrumb-separator {{ color: #6b7280; }}
    .metadata-panel {{ grid-column: 1 / -1; min-width: 0; padding: 1.15rem 1.3rem; border: 1px solid rgba(55,65,81,.9); border-radius: .85rem; background: linear-gradient(145deg, rgba(31,41,55,.92), rgba(17,24,39,.9)); box-shadow: 0 16px 38px rgba(0,0,0,.28); backdrop-filter: blur(10px); }}
    .metadata-panel h2 {{ margin: 0 0 .55rem; font-size: clamp(1.15rem, 2vw, 1.45rem); letter-spacing: -.02em; }}
    .metadata-description {{ max-width: 75ch; color: #d7dde7; line-height: 1.6; }} .metadata-details {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: .7rem 1.2rem; }} .metadata-details:not(:empty) {{ margin-top: .9rem; padding-top: .85rem; border-top: 1px solid rgba(55,65,81,.65); }} .metadata-detail strong {{ display: block; margin-bottom: .15rem; color: #9ca3af; font-size: .72rem; letter-spacing: .04em; text-transform: uppercase; }}
    .metadata-panel-layout {{ grid-column: 1 / -1; display: grid; grid-template-columns: minmax(120px, 170px) minmax(0, 1fr); align-items: start; gap: 1.2rem; }}
    .metadata-panel-layout > .metadata-panel {{ grid-column: 2; }}
    .metadata-panel-layout.metadata-panel-layout-no-cover {{ grid-template-columns: minmax(0, 1fr); }}
    .metadata-panel-layout.metadata-panel-layout-no-cover > .metadata-panel {{ grid-column: 1; }}
    .metadata-panel-cover {{ display: block; width: 100%; aspect-ratio: 2 / 3; object-fit: cover; border: 1px solid rgba(148,163,184,.28); border-radius: .8rem; background: linear-gradient(135deg, #1e3a8a, #312e81); box-shadow: 0 18px 36px rgba(2,6,23,.55); }}
    .audiobook-detail {{ --abp-canvas: #090b10; --abp-surface: #0f131c; --abp-elevated: #151b28; --abp-hover: #1d2638; --abp-input: #0b0f17; --abp-border: rgba(148, 163, 184, .14); --abp-border-strong: rgba(148, 163, 184, .28); --abp-accent: #3b82f6; --abp-text: #f1f5f9; --abp-secondary: #94a3b8; --abp-muted: #64748b; position: relative; grid-column: 1 / -1; width: 100%; max-width: 1380px; margin: 0 auto; overflow: visible; border: 0; background: transparent; box-shadow: none; color: var(--abp-text); font-family: var(--hb-font-sans, Inter, ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif); font-size: 14px; line-height: 1.5; }}
    .audiobook-detail *, .audiobook-detail *::before, .audiobook-detail *::after {{ box-sizing: border-box; }}
    .audiobook-detail svg {{ display: block; }}
    .audiobook-glow {{ position: absolute; top: -8rem; left: 50%; z-index: 0; width: min(920px, 100%); height: 540px; transform: translateX(-50%); border-radius: 9999px; background: radial-gradient(circle, #3b82f6 0%, #1e1b4b 60%, transparent 100%); opacity: .18; filter: blur(130px); pointer-events: none; }}
    .audiobook-stage {{ position: relative; z-index: 1; display: grid; grid-template-columns: minmax(0, 380px) minmax(0, 1fr); align-items: start; gap: 20px; }}
    .audiobook-player-shell {{ min-width: 0; position: sticky; top: 72px; }}
    .audiobook-player-card {{ overflow: hidden; border: 1px solid rgba(148, 163, 184, .18); border-radius: 16px; background: linear-gradient(to bottom, #131a29, #0e121b); box-shadow: 0 25px 50px -12px rgba(0, 0, 0, .6); }}
    .audiobook-player-top {{ padding: 20px 20px 16px; }}
    .audiobook-player-cover {{ position: relative; width: 100%; max-width: 270px; margin: 0 auto; overflow: hidden; aspect-ratio: 1; border: 1px solid rgba(148, 163, 184, .25); border-radius: 12px; background: #0b101d; box-shadow: 0 20px 45px rgba(2, 6, 23, .75); }}
    .audiobook-player-cover img, .audiobook-cover-placeholder {{ display: block; width: 100%; height: 100%; object-fit: cover; }}
    .audiobook-player-cover img {{ transition: transform .5s ease; }}
    .audiobook-player-cover:hover img {{ transform: scale(1.02); }}
    .audiobook-cover-placeholder {{ display: grid; place-items: center; padding: 12px; color: #bfdbfe; font-size: 12px; text-align: center; background: linear-gradient(135deg, #1e3a8a, #312e81); }}
    .audiobook-cover-badge {{ position: absolute; top: 10px; left: 10px; display: inline-flex; align-items: center; gap: 6px; padding: 4px 10px; border: 1px solid rgba(255, 255, 255, .15); border-radius: 9999px; background: rgba(9, 11, 16, .8); color: var(--abp-text); font-size: 11px; font-weight: 600; backdrop-filter: blur(8px); }}
    .audiobook-eq {{ display: inline-flex; height: 12px; align-items: flex-end; gap: 2px; }}
    .audiobook-eq i {{ display: block; width: 2.5px; height: 12px; border-radius: 9999px; background: #60a5fa; transform-origin: bottom; animation: abp-eq .9s ease-in-out infinite; }}
    .audiobook-eq i:nth-child(2) {{ animation-delay: .2s; }}
    .audiobook-eq i:nth-child(3) {{ animation-delay: .4s; }}
    .audiobook-detail:not(.is-playing) .audiobook-eq i {{ animation-play-state: paused; transform: scaleY(.35); }}
    @keyframes abp-eq {{ 0%, 100% {{ transform: scaleY(.35); }} 50% {{ transform: scaleY(1); }} }}
    .audiobook-cover-play {{ position: absolute; top: 50%; left: 50%; display: grid; place-items: center; width: 64px; height: 64px; padding: 0; transform: translate(-50%, -50%); border: 1px solid rgba(255, 255, 255, .3); border-radius: 9999px; background: rgba(37, 99, 235, .95); color: #fff; box-shadow: 0 12px 30px rgba(37, 99, 235, .55); cursor: pointer; backdrop-filter: blur(4px); transition: transform .15s ease, background-color .15s ease; }}
    .audiobook-cover-play:hover {{ background: #3b82f6; transform: translate(-50%, -50%) scale(1.05); }}
    .audiobook-cover-play:active {{ transform: translate(-50%, -50%) scale(.95); }}
    .audiobook-cover-play svg {{ width: 28px; height: 28px; margin-left: 2px; }}
    .audiobook-player-heading {{ margin-top: 16px; text-align: center; }}
    .audiobook-player-position {{ color: #60a5fa; font-size: 11px; font-weight: 700; letter-spacing: .12em; text-transform: uppercase; }}
    .audiobook-current-title {{ margin: 4px 0 0; overflow: hidden; color: var(--abp-text); font-size: 16px; font-weight: 700; line-height: 1.35; text-overflow: ellipsis; white-space: nowrap; }}
    .audiobook-player-narrator {{ margin: 2px 0 0; color: var(--abp-secondary); font-size: 12px; }}
    .audiobook-player-controls {{ border-top: 1px solid rgba(148, 163, 184, .12); background: rgba(11, 15, 23, .8); padding: 16px 20px; }}
    .audiobook-seek {{ --fill-pct: 0%; width: 100%; height: 6px; margin: 0; appearance: none; -webkit-appearance: none; background: transparent; cursor: pointer; }}
    .audiobook-seek::-webkit-slider-runnable-track {{ height: 6px; border-radius: 9999px; background: linear-gradient(90deg, #3b82f6 var(--fill-pct, 0%), rgba(148, 163, 184, .22) var(--fill-pct, 0%)); }}
    .audiobook-seek::-webkit-slider-thumb {{ -webkit-appearance: none; appearance: none; width: 14px; height: 14px; margin-top: -4px; border: 2px solid #090b10; border-radius: 9999px; background: #93c5fd; box-shadow: 0 0 0 2px rgba(59, 130, 246, .35); transition: transform .12s ease, background-color .12s ease; }}
    .audiobook-seek:hover::-webkit-slider-thumb {{ transform: scale(1.15); background: #fff; }}
    .audiobook-seek::-moz-range-track {{ height: 6px; border-radius: 9999px; background: rgba(148, 163, 184, .22); }}
    .audiobook-seek::-moz-range-progress {{ height: 6px; border-radius: 9999px; background: #3b82f6; }}
    .audiobook-seek::-moz-range-thumb {{ width: 12px; height: 12px; border: 2px solid #090b10; border-radius: 9999px; background: #93c5fd; box-shadow: 0 0 0 2px rgba(59, 130, 246, .35); }}
    .audiobook-times {{ display: flex; justify-content: space-between; margin-top: 4px; color: var(--abp-secondary); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; }}
    .audiobook-remaining-time {{ color: var(--abp-muted); }}
    .audiobook-transport {{ display: flex; align-items: center; justify-content: center; gap: 10px; margin-top: 14px; }}
    .audiobook-transport button {{ display: inline-flex; align-items: center; justify-content: center; gap: 2px; padding: 0; border: 1px solid rgba(148, 163, 184, .18); border-radius: 9999px; background: var(--abp-elevated); color: var(--abp-secondary); font: inherit; font-size: 12px; font-weight: 700; cursor: pointer; transition: border-color .15s ease, background-color .15s ease, color .15s ease; }}
    .audiobook-transport button:hover {{ border-color: rgba(148, 163, 184, .35); background: var(--abp-hover); color: var(--abp-text); }}
    .audiobook-transport button:disabled {{ opacity: .4; cursor: default; }}
    .audiobook-previous-chapter, .audiobook-next-chapter {{ width: 36px; height: 36px; }}
    .audiobook-previous-chapter svg, .audiobook-next-chapter svg {{ width: 16px; height: 16px; }}
    .audiobook-skip-back, .audiobook-skip-forward {{ height: 40px; padding: 0 12px; color: var(--abp-text); }}
    .audiobook-skip-back svg, .audiobook-skip-forward svg {{ width: 14px; height: 14px; color: var(--abp-secondary); }}
    .audiobook-transport .audiobook-transport-play {{ width: 48px; height: 48px; border: 0; background: #2563eb; color: #fff; box-shadow: 0 10px 15px -3px rgba(37, 99, 235, .3); }}
    .audiobook-transport .audiobook-transport-play:hover {{ background: #3b82f6; color: #fff; }}
    .audiobook-transport-play svg {{ width: 20px; height: 20px; margin-left: 2px; }}
    .audiobook-player-options {{ display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-top: 16px; padding-top: 12px; border-top: 1px solid rgba(148, 163, 184, .1); }}
    .audiobook-chip-button {{ display: inline-flex; align-items: center; height: 28px; padding: 0 10px; border: 1px solid rgba(148, 163, 184, .18); border-radius: 8px; background: var(--abp-elevated); color: #93c5fd; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; font-weight: 600; line-height: 1; cursor: pointer; appearance: none; -webkit-appearance: none; text-align: center; }}
    select.audiobook-chip-button {{ padding-right: 10px; background-image: none; }}
    .audiobook-chip-button:hover {{ border-color: rgba(59, 130, 246, .4); background: var(--abp-hover); }}
    .audiobook-bookmark-button {{ display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px; border: 1px solid rgba(148, 163, 184, .16); border-radius: 8px; background: var(--abp-elevated); color: var(--abp-secondary); font: inherit; font-size: 12px; font-weight: 500; cursor: pointer; }}
    .audiobook-bookmark-button:hover {{ border-color: rgba(148, 163, 184, .3); background: var(--abp-hover); color: var(--abp-text); }}
    .audiobook-bookmark-button svg {{ width: 14px; height: 14px; color: #fbbf24; }}
    .audiobook-volume-group {{ display: flex; align-items: center; gap: 6px; }}
    .audiobook-mute {{ display: grid; place-items: center; padding: 4px; border: 0; border-radius: 6px; background: transparent; color: var(--abp-secondary); cursor: pointer; }}
    .audiobook-mute:hover {{ background: var(--abp-hover); color: var(--abp-text); }}
    .audiobook-mute svg {{ width: 16px; height: 16px; }}
    .audiobook-volume {{ --vol-pct: 100%; width: 64px; height: 4px; margin: 0; appearance: none; -webkit-appearance: none; background: transparent; cursor: pointer; }}
    .audiobook-volume::-webkit-slider-runnable-track {{ height: 4px; border-radius: 9999px; background: linear-gradient(90deg, #94a3b8 var(--vol-pct, 80%), rgba(148, 163, 184, .22) var(--vol-pct, 80%)); }}
    .audiobook-volume::-webkit-slider-thumb {{ -webkit-appearance: none; appearance: none; width: 11px; height: 11px; margin-top: -3.5px; border: 0; border-radius: 9999px; background: var(--abp-text); }}
    .audiobook-volume::-moz-range-track {{ height: 4px; border-radius: 9999px; background: rgba(148, 163, 184, .22); }}
    .audiobook-volume::-moz-range-progress {{ height: 4px; border-radius: 9999px; background: #94a3b8; }}
    .audiobook-volume::-moz-range-thumb {{ width: 11px; height: 11px; border: 0; border-radius: 9999px; background: var(--abp-text); }}
    .audiobook-status {{ min-height: 16px; margin: 12px 0 0; color: #fca5a5; font-size: 12px; text-align: center; }}
    .audiobook-audio {{ display: none; }}
    .audiobook-side {{ display: grid; min-width: 0; gap: 16px; }}
    .audiobook-info, .audiobook-tabs, .audiobook-related {{ border: 1px solid rgba(148, 163, 184, .16); border-radius: 16px; background: var(--abp-surface); box-shadow: 0 10px 15px -3px rgba(0, 0, 0, .3); }}
    .audiobook-info {{ padding: 20px; }}
    .audiobook-chips {{ display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }}
    .audiobook-chip {{ display: inline-flex; align-items: center; padding: 2px 8px; border: 1px solid rgba(148, 163, 184, .16); border-radius: 6px; background: var(--abp-elevated); color: var(--abp-secondary); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; }}
    .audiobook-chip-muted {{ border-color: rgba(148, 163, 184, .14); color: var(--abp-muted); }}
    .audiobook-progress-pill {{ margin-left: auto; padding: 2px 10px; border: 1px solid rgba(59, 130, 246, .3); border-radius: 9999px; background: rgba(59, 130, 246, .1); color: #93c5fd; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; font-weight: 500; }}
    .audiobook-title {{ margin: 8px 0 0; overflow-wrap: anywhere; color: var(--abp-text); font-size: 26px; font-weight: 800; letter-spacing: -.02em; line-height: 1.2; }}
    .audiobook-subtitle {{ margin: 2px 0 0; color: var(--abp-secondary); font-size: 13px; font-weight: 500; }}
    .audiobook-byline {{ display: flex; flex-wrap: wrap; align-items: center; gap: 4px 12px; margin-top: 6px; color: var(--abp-secondary); font-size: 12px; }}
    .audiobook-link {{ color: #60a5fa; font-weight: 600; text-decoration: none; }}
    .audiobook-link:hover {{ color: #93c5fd; text-decoration: underline; }}
    .audiobook-dot {{ margin: 0 2px; color: var(--abp-muted); }}
    .audiobook-byline-strong {{ color: var(--abp-text); font-weight: 500; }}
    .audiobook-genres {{ display: flex; flex-wrap: wrap; gap: 6px; margin-top: 12px; }}
    .audiobook-genre {{ padding: 2px 10px; border: 1px solid rgba(148, 163, 184, .15); border-radius: 9999px; background: rgba(21, 27, 40, .8); color: var(--abp-secondary); font-size: 11px; font-weight: 500; text-decoration: none; }}
    .audiobook-genre:hover {{ border-color: rgba(59, 130, 246, .4); color: #bfdbfe; }}
    .audiobook-synopsis {{ margin-top: 14px; padding: 14px; border: 1px solid rgba(148, 163, 184, .1); border-radius: 12px; background: rgba(11, 15, 23, .75); }}
    .audiobook-description {{ max-width: none; margin: 0; color: #cbd5e1; font-size: 13px; line-height: 1.625; overflow-wrap: anywhere; white-space: normal; }}
    .audiobook-description p {{ margin: 0 0 .65em; }}
    .audiobook-description p:last-child {{ margin-bottom: 0; }}
    .audiobook-actions {{ display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 16px; }}
    .audiobook-action {{ display: inline-flex; align-items: center; gap: 6px; height: 32px; padding: 0 12px; border: 1px solid rgba(148, 163, 184, .18); border-radius: 8px; background: var(--abp-elevated); color: var(--abp-text); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; transition: border-color .15s ease, background-color .15s ease, color .15s ease; }}
    .audiobook-action:hover {{ border-color: rgba(148, 163, 184, .32); background: var(--abp-hover); }}
    .audiobook-action[aria-pressed="true"] {{ border-color: rgba(16, 185, 129, .45); background: rgba(16, 185, 129, .15); }}
    .audiobook-action-icon {{ display: inline-flex; align-items: center; justify-content: center; width: 14px; height: 14px; }}
    .audiobook-action-icon svg {{ width: 14px; height: 14px; }}
    .audiobook-action-icon.is-emerald {{ color: #34d399; }}
    .audiobook-action-icon.is-rose {{ color: #fb7185; }}
    .audiobook-action-icon.is-blue {{ color: #60a5fa; }}
    .audiobook-action-icon.is-sky {{ color: #38bdf8; }}
    .audiobook-matched {{ margin: 0; min-width: 0; }}
    .audiobook-matched[open] {{ flex-basis: 100%; }}
    .audiobook-matched summary {{ display: inline-flex; align-items: center; gap: 6px; padding: 2px 10px; border: 1px solid rgba(16, 185, 129, .35); border-radius: 9999px; background: rgba(16, 185, 129, .12); color: #6ee7b7; font-size: 11px; font-weight: 600; list-style: none; cursor: pointer; }}
    .audiobook-matched summary::-webkit-details-marker {{ display: none; }}
    .audiobook-matched-check {{ color: #34d399; font-weight: 700; }}
    .audiobook-match-detail {{ margin-top: 8px; padding: 12px 14px; border: 1px solid rgba(16, 185, 129, .3); border-radius: 10px; background: rgba(16, 185, 129, .08); }}
    .audiobook-match-detail dl {{ display: grid; grid-template-columns: repeat(auto-fit, minmax(140px, 1fr)); gap: 8px 14px; margin: 0; }}
    .audiobook-match-detail dt {{ color: var(--abp-muted); font-size: 10.5px; letter-spacing: .06em; text-transform: uppercase; }}
    .audiobook-match-detail dd {{ margin: 2px 0 0; overflow-wrap: anywhere; font-size: 12px; }}
    .audiobook-tabs {{ overflow: hidden; }}
    .audiobook-tabbar {{ display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px; padding: 10px 16px; border-bottom: 1px solid rgba(148, 163, 184, .14); background: #0c1018; }}
    .audiobook-tablist {{ display: flex; align-items: center; gap: 4px; }}
    .audiobook-tab {{ display: inline-flex; align-items: center; gap: 4px; padding: 6px 12px; border: 0; border-radius: 8px; background: transparent; color: var(--abp-secondary); font: inherit; font-size: 12px; font-weight: 500; cursor: pointer; transition: background-color .15s ease, color .15s ease; }}
    .audiobook-tab:hover {{ background: var(--abp-hover); color: var(--abp-text); }}
    .audiobook-tab.is-active {{ background: #2563eb; color: #fff; font-weight: 600; box-shadow: 0 1px 2px rgba(0, 0, 0, .2); }}
    .audiobook-tab-count {{ padding: 0 6px; border-radius: 9999px; background: rgba(59, 130, 246, .5); color: #fff; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 10px; }}
    .audiobook-tab-count-quiet {{ background: rgba(255, 255, 255, .1); }}
    .audiobook-chapter-filter {{ position: relative; width: 208px; }}
    .audiobook-chapter-filter input {{ width: 100%; height: 28px; padding: 0 10px; border: 1px solid rgba(148, 163, 184, .16); border-radius: 8px; background: var(--abp-input); color: var(--abp-text); font: inherit; font-size: 12px; outline: none; }}
    .audiobook-chapter-filter input::placeholder {{ color: var(--abp-muted); }}
    .audiobook-chapter-filter input:focus {{ border-color: #3b82f6; }}
    .audiobook-panel[hidden] {{ display: none; }}
    .audiobook-chapter-row[hidden] {{ display: none; }}
    .audiobook-chapter-list {{ max-height: 430px; overflow-y: auto; border-top: 1px solid rgba(148, 163, 184, .08); }}
    .audiobook-chapter-row {{ display: flex; width: 100%; align-items: center; justify-content: space-between; gap: 12px; padding: 12px 16px; border: 0; border-bottom: 1px solid rgba(148, 163, 184, .08); border-left: 2px solid transparent; background: transparent; color: inherit; font: inherit; text-align: left; cursor: pointer; transition: background-color .15s ease; }}
    .audiobook-chapter-row:hover {{ background: rgba(21, 27, 40, .7); }}
    .audiobook-chapter-row.is-current {{ border-left-color: #3b82f6; background: rgba(59, 130, 246, .12); }}
    .audiobook-chapter-row:last-child {{ border-bottom: 0; }}
    .audiobook-chapter-status {{ display: grid; flex: 0 0 28px; place-items: center; width: 28px; height: 28px; border: 1px solid rgba(148, 163, 184, .14); border-radius: 8px; background: var(--abp-elevated); color: var(--abp-secondary); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; font-weight: 700; }}
    .audiobook-chapter-status.is-current {{ border-color: transparent; background: #2563eb; color: #fff; box-shadow: 0 1px 2px rgba(0, 0, 0, .2); }}
    .audiobook-chapter-status.is-complete {{ border-color: rgba(16, 185, 129, .3); background: rgba(16, 185, 129, .15); color: #34d399; }}
    .audiobook-chapter-copy {{ display: block; min-width: 0; flex: 1 1 auto; }}
    .audiobook-chapter-title-row {{ display: flex; align-items: center; gap: 8px; min-width: 0; }}
    .audiobook-chapter-now {{ flex: 0 0 auto; padding: 2px 6px; border-radius: 4px; background: rgba(59, 130, 246, .2); color: #93c5fd; font-size: 10px; font-weight: 600; }}
    .audiobook-chapter-now[hidden] {{ display: none; }}
    .audiobook-chapter-progress {{ color: #60a5fa; }}
    .audiobook-chapter-progress:empty {{ display: none; }}
    .audiobook-chapter-title {{ display: block; flex: 0 1 auto; min-width: 0; overflow: hidden; color: var(--abp-text); font-size: 13px; font-weight: 500; line-height: 1.35; text-overflow: ellipsis; white-space: nowrap; }}
    .audiobook-chapter-row.is-current .audiobook-chapter-title {{ color: #fff; font-weight: 700; }}
    .audiobook-chapter-meta {{ display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; margin-top: 2px; color: var(--abp-muted); font-size: 11px; }}
    .audiobook-chapter-duration {{ flex: 0 0 auto; color: var(--abp-secondary); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }}
    .audiobook-empty {{ padding: 32px 16px; color: var(--abp-muted); font-size: 12px; text-align: center; }}
    .audiobook-facts-panel {{ display: grid; gap: 16px; max-height: 430px; padding: 16px 20px; overflow-y: auto; }}
    .audiobook-facts {{ display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; margin: 0; }}
    .audiobook-fact {{ padding: 12px; border: 1px solid rgba(148, 163, 184, .12); border-radius: 12px; background: rgba(11, 15, 23, .8); }}
    .audiobook-fact dt, .audiobook-fact-label {{ color: var(--abp-muted); font-size: 10.5px; font-weight: 600; letter-spacing: .06em; text-transform: uppercase; }}
    .audiobook-fact dd {{ margin: 4px 0 0; overflow-wrap: anywhere; color: var(--abp-text); font-size: 12px; font-weight: 600; }}
    .audiobook-source-track, .audiobook-tracks {{ padding: 12px; border: 1px solid rgba(148, 163, 184, .12); border-radius: 12px; background: rgba(11, 15, 23, .8); }}
    .audiobook-source-row {{ display: flex; align-items: center; justify-content: space-between; gap: 8px; margin-top: 6px; color: var(--abp-text); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 12px; }}
    .audiobook-source-path {{ overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }}
    .audiobook-source-duration {{ flex: 0 0 auto; color: var(--abp-secondary); }}
    .audiobook-tracks ul {{ display: grid; gap: 4px; margin: 8px 0 0; padding: 0; list-style: none; }}
    .audiobook-tracks li {{ display: flex; justify-content: space-between; gap: 12px; padding: 6px 8px; border-radius: 6px; background: rgba(15, 23, 42, .55); font-size: 12px; }}
    .audiobook-track-name {{ overflow-wrap: anywhere; }}
    .audiobook-track-meta {{ flex: 0 0 auto; color: var(--abp-secondary); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; white-space: nowrap; }}
    .audiobook-bookmark-row {{ display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 12px 16px; border-bottom: 1px solid rgba(148, 163, 184, .08); }}
    .audiobook-bookmark-main {{ min-width: 0; flex: 1 1 auto; border: 0; background: transparent; color: inherit; font: inherit; text-align: left; cursor: pointer; }}
    .audiobook-bookmark-time {{ display: inline-block; padding: 2px 6px; border-radius: 4px; background: rgba(245, 158, 11, .15); color: #fcd34d; font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; font-weight: 600; }}
    .audiobook-bookmark-note {{ font-size: 12px; font-weight: 600; color: var(--abp-text); }}
    .audiobook-bookmark-chapter {{ display: block; margin-top: 2px; overflow: hidden; color: var(--abp-muted); font-size: 11px; text-overflow: ellipsis; white-space: nowrap; }}
    .audiobook-bookmark-remove {{ padding: 4px 8px; border: 0; border-radius: 6px; background: transparent; color: var(--abp-muted); font: inherit; font-size: 11px; cursor: pointer; }}
    .audiobook-bookmark-remove:hover {{ background: rgba(244, 63, 94, .15); color: #fda4af; }}
    .audiobook-related {{ padding: 16px 20px; }}
    .audiobook-related-heading {{ display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-bottom: 12px; }}
    .audiobook-related-heading h2 {{ margin: 0; color: var(--abp-secondary); font-size: 12px; font-weight: 700; letter-spacing: .08em; text-transform: uppercase; }}
    .audiobook-related-library {{ color: var(--abp-muted); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 11px; }}
    .audiobook-related-grid {{ display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 12px; }}
    .audiobook-related-card {{ display: flex; align-items: center; gap: 12px; padding: 10px; border: 1px solid rgba(148, 163, 184, .12); border-radius: 12px; background: rgba(11, 15, 23, .7); color: inherit; text-decoration: none; transition: border-color .15s ease, background-color .15s ease; }}
    .audiobook-related-card:hover {{ border-color: rgba(59, 130, 246, .4); background: var(--abp-elevated); }}
    .audiobook-related-cover {{ width: 56px; height: 56px; flex: 0 0 56px; border: 1px solid rgba(255, 255, 255, .1); border-radius: 8px; object-fit: cover; }}
    .audiobook-related-copy {{ min-width: 0; }}
    .audiobook-related-title {{ display: block; overflow: hidden; color: var(--abp-text); font-size: 12px; font-weight: 700; text-overflow: ellipsis; white-space: nowrap; }}
    .audiobook-related-card:hover .audiobook-related-title {{ color: #93c5fd; }}
    .audiobook-related-author {{ display: block; overflow: hidden; color: var(--abp-secondary); font-size: 11px; text-overflow: ellipsis; white-space: nowrap; }}
    .audiobook-related-meta {{ display: block; margin-top: 2px; color: var(--abp-muted); font-family: ui-monospace, SFMono-Regular, Menlo, monospace; font-size: 10.5px; }}
    @media (min-width: 1280px) {{ .audiobook-stage {{ grid-template-columns: minmax(0, 410px) minmax(0, 1fr); }} }}
    @media (max-width: 1023px) {{ .audiobook-stage {{ grid-template-columns: minmax(0, 1fr); }} .audiobook-player-shell {{ position: static; }} }}
    @media (max-width: 900px) {{ .audiobook-facts {{ grid-template-columns: repeat(2, minmax(0, 1fr)); }} .audiobook-related-grid {{ grid-template-columns: repeat(2, minmax(0, 1fr)); }} }}
    @media (max-width: 640px) {{
      .audiobook-player-top {{ padding: 16px 16px 12px; }}
      .audiobook-player-controls {{ padding: 14px 16px; }}
      .audiobook-info {{ padding: 16px; }}
      .audiobook-title {{ font-size: 22px; }}
      .audiobook-facts {{ grid-template-columns: minmax(0, 1fr); }}
      .audiobook-related-grid {{ grid-template-columns: minmax(0, 1fr); }}
      .audiobook-related {{ padding: 16px; }}
      .audiobook-tabbar {{ padding: 8px 12px; }}
      .audiobook-chapter-filter {{ width: 100%; }}
      .audiobook-chapter-row {{ padding: 10px 12px; }}
      .audiobook-progress-pill {{ margin-left: 0; }}
      .audiobook-player-options {{ flex-wrap: wrap; gap: 8px; }}
      .audiobook-volume {{ width: 56px; }}
    }}

    .folder-card {{ display: block; width: 100%; overflow: hidden; color: inherit; text-decoration: none; border: 1px solid #374151; border-radius: .75rem; background: #1f2937; transition: border-color .15s, transform .15s; }}
    .folder-card:hover {{ border-color: #60a5fa; transform: translateY(-2px); }}
    .folder-preview {{ position: relative; display: grid; place-items: center; overflow: hidden; aspect-ratio: 2 / 3; color: #bfdbfe; font-size: 3rem; background: linear-gradient(135deg, #1e3a8a, #312e81 55%, #111827); }}
    .folder-preview-video {{ width: 100%; height: 100%; object-fit: cover; opacity: .85; }}
    .folder-preview-icon {{ position: absolute; inset: 0; display: grid; place-items: center; text-shadow: 0 2px 8px #000; pointer-events: none; }}
    .folder-cover {{ position: absolute; inset: 0; z-index: 1; width: 100%; height: 100%; object-fit: cover; }}
    .folder-info {{ padding: .9rem 1rem 1rem; }}
    .folder-info h2 {{ margin: 0 0 .25rem; }}
    a {{ color: #93c5fd; }}
    .note {{ color: #9ca3af; }}
    @media (max-width: 700px) {{
      .app-shell {{ display: block; }}
      .sidebar {{ position: static; height: auto; padding: .7rem; border-right: 0; border-bottom: 1px solid #263244; }}
      .sidebar-top {{ justify-content: flex-start; padding-bottom: .35rem; }}
      .sidebar-brand {{ display: inline-block; padding: .35rem .55rem; }}
      .sidebar-toggle {{ display: none; }}
      .sidebar-label {{ display: none; }}
      .sidebar-collapsed .sidebar-top {{ justify-content: flex-start; }}
      .sidebar-collapsed .sidebar-brand {{ font-size: 1.25rem; }}
      .sidebar-collapsed .sidebar-link {{ justify-content: flex-start; padding-left: .7rem; padding-right: .7rem; font-size: 1rem; }}
      .sidebar-collapsed .sidebar-icon {{ font-size: 1.1rem; }}
      .sidebar-nav {{ display: flex; flex-wrap: wrap; gap: .35rem; padding-bottom: .2rem; }}
      .sidebar-link {{ min-height: 2.75rem; white-space: nowrap; }}
      .sidebar-collapsed .sidebar-settings-group[open] .sidebar-subnav {{ display: grid; }}
      main {{ padding: 1rem .9rem max(2rem, calc(1.25rem + env(safe-area-inset-bottom, 0px))); }}
      h1 {{ font-size: clamp(1.65rem, 7vw, 2rem); line-height: 1.15; }}
      .library {{ gap: .7rem; }}
      .breadcrumb a {{ display: inline-flex; min-height: 2.5rem; align-items: center; padding: .45rem .6rem; }}
      .media-card {{ padding: .55rem; }}
      .media-card-menu summary {{ min-width: 2.5rem; min-height: 2.5rem; padding: .45rem; border-radius: .45rem 0 0 0; }}
      .media-card-menu-items {{ right: 0; min-width: 9rem; max-width: calc(100vw - 2rem); }}
      .media-card-menu-items button {{ min-height: 2.5rem; }}
      dialog {{ max-height: calc(100vh - 2rem); overflow: auto; }}
      dialog form button {{ min-width: 2.75rem; min-height: 2.75rem; }}
      .play-actions button, .subtitle-picker select, .audio-picker select, .match-form button, .skip-controls button {{ min-height: 2.75rem; }}
      input, select, textarea {{ font-size: 16px; }}
      article {{ grid-column: 1 / -1; }}
    }}
  </style>
  <style data-shell-style>{SIDEBAR_MOBILE_CSS}</style>
  {universal_style}
</head>
<body>
  <div class="app-shell">
    {global_topbar}
    {}
    <main{}>
      {content_markup}
    {}
    </main>
  </div>
  {shell_script}
  <script>
    // File/stream information opens the shared #media-info-dialog
    // (media_card_action_script), which handles data-info-url buttons,
    // chapter sections, and skip markers.
    // Videos never seek to fabricate a poster: the player video carries the
    // server-side cover URL (poster or generated frame grab) and folder
    // previews do the same, so opening a movie starts at 0:00 or its saved
    // resume position.
    document.querySelectorAll("video").forEach(video => {{
      const itemId = video.dataset.itemId;
      let skipMarkers = [];
      try {{ skipMarkers = JSON.parse(video.dataset.skipMarkers || "[]"); }} catch (_) {{ skipMarkers = []; }}
      if (!Array.isArray(skipMarkers)) skipMarkers = [];
      const skipModes = {{ intro: video.dataset.skipIntroMode || "manual", credits: video.dataset.skipCreditsMode || "manual" }};
      const skipHandled = new Set();
      const skipButtons = [...(video.closest("article")?.querySelectorAll(".skip-controls button") || [])];
      const markerKind = marker => marker && (marker.type === "credits" || marker.type === "credit") ? "credits" : "intro";
      const markerTarget = marker => Math.max(0, (Number(marker.endTimeOffset) / 1000) - 2);
      const setSkipButton = (kind, visible) => {{
        const button = skipButtons.find(candidate => candidate.dataset.skipKind === kind);
        if (button) button.hidden = !visible;
      }};
      const syncSkipMarkers = (allowAutomatic = !video.paused) => {{
        const current = Number.isFinite(video.currentTime) ? video.currentTime : 0;
        let visibleIntro = false;
        let visibleCredits = false;
        skipMarkers.forEach((marker, index) => {{
          const kind = markerKind(marker);
          const start = Number(marker.startTimeOffset) / 1000;
          const end = Number(marker.endTimeOffset) / 1000;
          if (!Number.isFinite(start) || !Number.isFinite(end) || end <= start) return;
          const key = String(marker.id ?? index);
          const inside = current >= start && current < end;
          const mode = skipModes[kind];
          if (inside && mode === "automatic" && allowAutomatic && !skipHandled.has(key)) {{
            skipHandled.add(key);
            const target = Math.max(start, markerTarget(marker));
            if (Math.abs(video.currentTime - target) > 0.1) video.currentTime = target;
            return;
          }}
          if (inside && mode === "manual" && !skipHandled.has(key)) {{
            if (kind === "intro") visibleIntro = true;
            else visibleCredits = true;
          }}
        }});
        setSkipButton("intro", visibleIntro);
        setSkipButton("credits", visibleCredits);
      }};
      skipButtons.forEach(button => button.addEventListener("click", () => {{
        const kind = button.dataset.skipKind;
        const marker = skipMarkers.find(candidate => markerKind(candidate) === kind
          && Number(candidate.startTimeOffset) / 1000 <= video.currentTime
          && Number(candidate.endTimeOffset) / 1000 >= video.currentTime);
        if (!marker) return;
        skipHandled.add(String(marker.id ?? skipMarkers.indexOf(marker)));
        video.currentTime = Math.max(Number(marker.startTimeOffset) / 1000, markerTarget(marker));
        button.hidden = true;
      }}));
      video.addEventListener("loadedmetadata", () => syncSkipMarkers(false));
      video.addEventListener("play", () => syncSkipMarkers(true));
      const audioSelect = video.closest("article")?.querySelector(".audio-select");
      const audioNote = video.closest("article")?.querySelector(".audio-note");
      const applyAudioTrack = trackIndex => {{
        if (!video.audioTracks) {{
          if (audioNote) audioNote.textContent = "This browser cannot switch embedded voice tracks.";
          return;
        }}
        [...video.audioTracks].forEach((track, index) => {{
          track.enabled = index === trackIndex;
        }});
        if (audioNote) audioNote.textContent = "";
      }};
      if (audioSelect) {{
        const applyServerAudio = streamId => {{
          const option = [...audioSelect.options].find(candidate => Number(candidate.dataset.streamId || 0) === streamId);
          if (!option) return;
          audioSelect.value = option.value;
          audioSelect.dataset.selectedStreamId = String(streamId);
          applyAudioTrack(Number(option.dataset.trackIndex ?? -1));
        }};
        applyServerAudio(Number(audioSelect.dataset.selectedStreamId || 0));
        audioSelect.addEventListener("change", event => {{
          const select = event.currentTarget;
          const option = select.selectedOptions[0];
          const streamId = Number(option?.dataset.streamId || 0);
          select.dataset.selectedStreamId = String(streamId);
          applyAudioTrack(Number(option?.dataset.trackIndex ?? -1));
          fetch("/web/audio-selection", {{
            method: "POST", headers: {{ "content-type": "application/json" }},
            body: JSON.stringify({{ id: itemId, stream_id: streamId }})
          }}).catch(() => {{
            if (audioNote) audioNote.textContent = "Could not save the voice selection.";
          }});
        }});
        video.addEventListener("loadedmetadata", () => applyAudioTrack(Number(audioSelect.selectedOptions[0]?.dataset.trackIndex ?? -1)), {{ once: true }});
      }}
      const subtitleSelect = video.closest("article")?.querySelector(".subtitle-select");
      let pendingBilingualNoticeVisible = false;
      let lastSubtitleValue = subtitleSelect?.value ?? "-1";
      let startPendingBilingual = null;
      let activeStreamingSourceKey = null;
      let activeStreamingSourceName = null;
      let updateTranslationSourceLabel = () => {{}};
      const applySubtitle = selected => {{
        [...video.textTracks].forEach((track, index) => {{
          track.mode = index === selected ? "showing" : "disabled";
        }});
        if (subtitleSelect) subtitleSelect.value = String(selected);
      }};
      const subtitleOptionForStream = streamId => [...(subtitleSelect?.options || [])]
        .find(option => Number(option.dataset.streamId || 0) === streamId);
      const applyServerSubtitle = streamId => {{
        const option = subtitleOptionForStream(streamId);
        if (!option) {{
          applySubtitle(-1);
          subtitleSelect.dataset.selectedStreamId = String(streamId);
          return;
        }}
        applySubtitle(Number(option.value));
        subtitleSelect.dataset.selectedStreamId = String(streamId);
      }};
      if (subtitleSelect) {{
        applyServerSubtitle(Number(subtitleSelect.dataset.selectedStreamId || 0));
        lastSubtitleValue = subtitleSelect.value;
        const subtitleQuery = new URLSearchParams({{ id: itemId }});
        subtitleSelect.addEventListener("change", event => {{
          const select = event.currentTarget;
          const option = select.selectedOptions[0];
          if (option?.dataset.pendingBilingual === "true") {{
            if (startPendingBilingual) startPendingBilingual(select, option);
            return;
          }}
          lastSubtitleValue = String(select.value);
          const streamId = Number(option?.dataset.streamId || 0);
          applySubtitle(Number(select.value));
          select.dataset.selectedStreamId = String(streamId);
          fetch("/web/subtitle-selection", {{
            method: "POST", headers: {{ "content-type": "application/json" }},
            body: JSON.stringify({{ id: itemId, stream_id: streamId }})
          }}).catch(() => {{}});
        }});
        const subtitleSocketUrl = new URL("/web/subtitle-selection/socket", window.location.href);
        subtitleSocketUrl.protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
        subtitleSocketUrl.search = subtitleQuery.toString();
        let subtitleSelectionSocket = null;
        let subtitleSelectionReconnectTimer = null;
        let subtitleSelectionSocketActive = true;
        const connectSubtitleSelectionSocket = () => {{
          if (!subtitleSelectionSocketActive || !subtitleSelect.isConnected) return;
          const socket = new WebSocket(subtitleSocketUrl);
          subtitleSelectionSocket = socket;
          socket.addEventListener("message", event => {{
            try {{
              const selection = JSON.parse(event.data);
              const streamId = Number(selection.streamId || 0);
              if (streamId !== Number(subtitleSelect.dataset.selectedStreamId || 0)) {{
                applyServerSubtitle(streamId);
              }}
            }} catch (_) {{}}
          }});
          socket.addEventListener("close", () => {{
            if (!subtitleSelectionSocketActive || subtitleSelectionSocket !== socket || !subtitleSelect.isConnected) return;
            subtitleSelectionReconnectTimer = window.setTimeout(connectSubtitleSelectionSocket, 3000);
          }});
        }};
        const stopSubtitleSelectionSocket = () => {{
          subtitleSelectionSocketActive = false;
          if (subtitleSelectionReconnectTimer) clearTimeout(subtitleSelectionReconnectTimer);
          subtitleSelectionSocket?.close();
          subtitleSelectionObserver.disconnect();
        }};
        const subtitleSelectionObserver = new MutationObserver(() => {{
          if (!subtitleSelect.isConnected) stopSubtitleSelectionSocket();
        }});
        subtitleSelectionObserver.observe(document.body, {{ childList: true, subtree: true }});
        connectSubtitleSelectionSocket();
        window.addEventListener("pagehide", stopSubtitleSelectionSocket, {{ once: true }});
        const addBrowserEmbeddedTracks = () => {{
          const servedTracks = new Set([...video.querySelectorAll("track")].map(element => element.track).filter(Boolean));
          [...video.textTracks].forEach((track, index) => {{
            if (servedTracks.has(track) || !["subtitles", "captions"].includes(track.kind)) return;
            if (subtitleSelect.querySelector(`option[data-browser-track="${{index}}"]`)) return;
            const option = document.createElement("option");
            option.value = String(index); option.dataset.streamId = "0"; option.dataset.browserTrack = String(index);
            option.textContent = `Embedded: ${{track.label || track.language || `Track ${{index + 1}}`}}`;
            subtitleSelect.append(option);
          }});
        }};
        video.addEventListener("loadedmetadata", addBrowserEmbeddedTracks, {{ once: true }});
        setTimeout(addBrowserEmbeddedTracks, 0);
      }}
      // Subtitle search: the same shared provider service the Plex routes
      // use (@rules.subtitles.search_sources, @rules.harbinger.dry).
      const subtitleSearchDialog = video.closest("article")?.querySelector(".subtitle-search-dialog");
      const subtitleSearchButton = video.closest("article")?.querySelector(".subtitle-search-button");
      if (subtitleSearchDialog && subtitleSearchButton) {{
        const searchLanguageSelect = subtitleSearchDialog.querySelector(".subtitle-search-language-select");
        const searchGoButton = subtitleSearchDialog.querySelector(".subtitle-search-go");
        const searchStatus = subtitleSearchDialog.querySelector(".subtitle-search-status");
        const searchResults = subtitleSearchDialog.querySelector(".subtitle-search-results");
        subtitleSearchDialog.querySelector(".subtitle-search-dialog-close")?.addEventListener("click", () => subtitleSearchDialog.close());
        subtitleSearchButton.addEventListener("click", () => {{
          subtitleSearchDialog.showModal();
          searchLanguageSelect?.focus();
        }});
        const addDownloadedTrack = (trackInfo) => {{
          if (!subtitleSelect || subtitleSelect.querySelector(`option[data-stream-id="${{trackInfo.streamId}}"]`)) return;
          const track = document.createElement("track");
          track.kind = "subtitles";
          track.label = trackInfo.label;
          track.src = trackInfo.url;
          video.append(track);
          const option = document.createElement("option");
          option.value = String(Math.max(0, video.textTracks.length - 1));
          option.dataset.streamId = String(trackInfo.streamId);
          option.textContent = trackInfo.label;
          subtitleSelect.append(option);
          subtitleSelect.value = option.value;
          subtitleSelect.dataset.selectedStreamId = String(trackInfo.streamId);
          lastSubtitleValue = option.value;
          fetch("/web/subtitle-selection", {{
            method: "POST", headers: {{ "content-type": "application/json" }},
            body: JSON.stringify({{ id: itemId, stream_id: trackInfo.streamId }})
          }}).catch(() => {{}});
        }};
        const runSubtitleSearch = async () => {{
          if (!searchGoButton || !searchLanguageSelect || !searchStatus || !searchResults) return;
          searchStatus.textContent = "Searching…";
          searchResults.innerHTML = "";
          searchGoButton.disabled = true;
          try {{
            const params = new URLSearchParams({{ id: itemId, language: searchLanguageSelect.value }});
            const response = await fetch(`/web/subtitle-search?${{params}}`, {{ cache: "no-store" }});
            const data = await response.json();
            if (!response.ok || !data.available) {{
              searchStatus.textContent = data.message || `Search failed (${{response.status}}).`;
              return;
            }}
            searchStatus.textContent = data.results.length ? "" : "No subtitles found for this item.";
            if (Array.isArray(data.warnings) && data.warnings.length) {{
              searchStatus.textContent = `${{searchStatus.textContent}} ${{data.warnings.join(" ")}}`;
            }}
            for (const result of data.results) {{
              const row = document.createElement("div");
              row.className = "subtitle-search-result";
              const copy = document.createElement("div");
              copy.className = "subtitle-search-result-copy";
              const title = document.createElement("strong");
              title.textContent = result.release || result.label;
              const meta = document.createElement("span");
              const badges = [];
              if (result.perfectMatch) badges.push("hash match");
              if (result.hearingImpaired) badges.push("HI");
              if (typeof result.score === "number") badges.push(`${{result.score}}%`);
              meta.textContent = badges.join(" · ");
              copy.append(title, meta);
              const button = document.createElement("button");
              button.type = "button";
              button.className = "ctrl-btn subtitle-search-download";
              button.textContent = "Download";
              button.addEventListener("click", () => {{
                searchStatus.textContent = "Downloading…";
                fetch("/web/subtitle-download", {{
                  method: "POST", headers: {{ "content-type": "application/json" }},
                  body: JSON.stringify({{ id: itemId, token: result.token }})
                }}).then(async (response) => {{
                  if (!response.ok) throw new Error("download failed");
                  const started = await response.json();
                  let attempts = 0;
                  const poll = async () => {{
                    attempts += 1;
                    if (attempts > 80) {{
                      searchStatus.textContent = "Download is taking longer than expected.";
                      return;
                    }}
                    try {{
                      const statusParams = new URLSearchParams({{ id: itemId, stream: started.streamId }});
                      const statusResponse = await fetch(`/web/subtitle-download-status?${{statusParams}}`, {{ cache: "no-store" }});
                      const statusData = await statusResponse.json();
                      if (statusData.done && statusData.track) {{
                        addDownloadedTrack(statusData.track);
                        searchStatus.textContent = "Subtitle added.";
                        return;
                      }}
                    }} catch (_) {{}}
                    window.setTimeout(poll, 1500);
                  }};
                  poll();
                }}).catch(() => {{
                  searchStatus.textContent = "Download failed.";
                }});
              }});
              row.append(copy, button);
              searchResults.append(row);
            }}
          }} catch (_) {{
            searchStatus.textContent = "Search failed.";
          }} finally {{
            searchGoButton.disabled = false;
          }}
        }};
        searchGoButton?.addEventListener("click", runSubtitleSearch);
        searchLanguageSelect?.addEventListener("keydown", (event) => {{
          if (event.key === "Enter") {{
            event.preventDefault();
            runSubtitleSearch();
          }}
        }});
      }}
      const translationControls = video.closest("article")?.querySelector(".subtitle-translation");
      if (translationControls) {{
        let translatedTrackUrl = null;
        let translatedTrack = null;
        let translatedOption = null;
        let translatedCueKeys = new Set();
        let translationPollTimer = null;
        let generationProgressTimer = null;
        let generationProgressPending = false;
        let latestTranslationRequest = null;
        const sourceLabel = translationControls.querySelector(".translation-source-label");
        const status = translationControls.querySelector(".translation-status");
        const clearPendingBilingualNotice = () => {{
          if (!pendingBilingualNoticeVisible || !status) return;
          pendingBilingualNoticeVisible = false;
          status.textContent = "";
          status.removeAttribute("role");
          status.setAttribute("aria-live", "polite");
        }};
        updateTranslationSourceLabel = () => {{
          const option = subtitleSelect?.selectedOptions[0];
          const selectedName = option?.textContent.trim() || "No subtitle selected";
          const selectedKey = option?.dataset.browserTrack !== undefined
            ? `embedded:${{option.dataset.browserTrack}}`
            : `stream:${{Number(option?.dataset.streamId || 0)}}`;
          if (activeStreamingSourceKey && activeStreamingSourceKey !== selectedKey) {{
            sourceLabel.textContent = `Selected: ${{selectedName}} · current translation still uses ${{activeStreamingSourceName}}`;
          }} else if (activeStreamingSourceKey) {{
            sourceLabel.textContent = `Live translation source: ${{activeStreamingSourceName}}`;
          }} else {{
            sourceLabel.textContent = `Selected translation source: ${{selectedName}}`;
          }}
        }};
        subtitleSelect?.addEventListener("change", clearPendingBilingualNotice);
        subtitleSelect?.addEventListener("change", updateTranslationSourceLabel);
        updateTranslationSourceLabel();
        const addTranslatedCues = (contents, track) => {{
          if (!track?.track) return;
          for (const block of contents.split(/\n\s*\n/)) {{
            const lines = block.split("\n").map(line => line.trim()).filter(Boolean);
            const timingIndex = lines.findIndex(line => line.includes("-->"));
            if (timingIndex < 0) continue;
            const [startText, endText] = lines[timingIndex].split("-->").map(value => value.trim().split(/\\s+/)[0]);
            const toSeconds = value => {{
              const parts = value.replace(",", ".").split(":");
              const seconds = Number(parts.pop());
              const minutes = Number(parts.pop() || 0);
              const hours = Number(parts.pop() || 0);
              return hours * 3600 + minutes * 60 + seconds;
            }};
            const text = lines.slice(timingIndex + 1).join("\n");
            const key = `${{startText}}|${{endText}}|${{text}}`;
            if (!text || translatedCueKeys.has(key)) continue;
            try {{
              track.track.addCue(new VTTCue(toSeconds(startText), toSeconds(endText), text));
              translatedCueKeys.add(key);
            }} catch (_) {{}}
          }}
        }};
        let pendingResumeStarted = false;
        const translate = async (prepared, sourceOptionOverride = null, waitingForBilingual = false, pendingOption = null, silentConflict = false) => {{
          const pendingOriginalText = pendingOption?.textContent;
          let ready = false;
          let bilingualReady = false;
          const status = translationControls.querySelector(".translation-status");
          const showTranslationError = message => {{
            status.setAttribute("role", "alert");
            status.setAttribute("aria-live", "assertive");
            status.textContent = message;
          }};
          if (waitingForBilingual) pendingBilingualNoticeVisible = true;
          status.setAttribute("role", "status");
          status.setAttribute("aria-live", "polite");
          const generationProgress = translationControls.querySelector(".translation-progress");
          const generationProgressLabel = translationControls.querySelector(".translation-progress-label");
          const selectedOption = sourceOptionOverride || subtitleSelect?.selectedOptions[0];
          if (selectedOption?.dataset.bilingual === "true") {{
            showTranslationError("This subtitle is already bilingual.");
            return;
          }}
          const sourceId = Number(selectedOption?.dataset.streamId || 0);
          const browserTrackIndex = selectedOption?.dataset.browserTrack;
          const sourceKey = browserTrackIndex !== undefined ? `embedded:${{browserTrackIndex}}` : `stream:${{sourceId}}`;
          const selectedSourceName = selectedOption?.textContent.trim() || "selected subtitle";
          let browserCues = [];
          let sourceLanguage = selectedOption?.dataset.language || "und";
          if (browserTrackIndex !== undefined) {{
            const embeddedTrack = video.textTracks[Number(browserTrackIndex)];
            if (!embeddedTrack?.cues || embeddedTrack.cues.length === 0) {{
              showTranslationError("This browser has not loaded subtitle cues yet. Start playback or choose a listed server subtitle track, then try again.");
              return;
            }}
            sourceLanguage = embeddedTrack.language || sourceLanguage;
            browserCues = [...embeddedTrack.cues].map(cue => ({{ start_ms: cue.startTime * 1000, end_ms: cue.endTime * 1000, text: cue.text }}));
          }} else if (!sourceId) {{ showTranslationError("Select a text subtitle track first."); return; }}
          if (activeStreamingSourceKey && (prepared || activeStreamingSourceKey !== sourceKey)) {{
            await fetch("/web/translation-stop", {{ method: "POST", headers: {{ "content-type": "application/json" }},
              body: JSON.stringify({{ id: itemId }}) }}).catch(() => {{}});
            activeStreamingSourceKey = null;
            activeStreamingSourceName = null;
          }}
          if (!prepared) {{
            activeStreamingSourceKey = sourceKey;
            activeStreamingSourceName = selectedSourceName;
          }} else if (subtitleSelect) {{
            subtitleSelect.disabled = true;
          }}
          updateTranslationSourceLabel();
          status.textContent = waitingForBilingual
            ? `Generating bilingual subtitles… showing ${{selectedSourceName}} until ready. Reload the bilingual subtitles if generation was interrupted.`
            : prepared ? `Generating from ${{selectedSourceName}}…` : `Translating from ${{selectedSourceName}}…`;
          translationControls.querySelectorAll("button").forEach(button => button.disabled = true);
          try {{
            latestTranslationRequest = {{ id: itemId,
                stream_id: sourceId, first_language: translationControls.querySelector(".translation-first").value,
                second_language: translationControls.querySelector(".translation-second").value,
                source_language: sourceLanguage, source_cues: browserCues, source_key: sourceKey, prepared }};
            if (prepared) {{
              if (generationProgressTimer) clearInterval(generationProgressTimer);
              generationProgressTimer = null;
              generationProgress.hidden = false;
              generationProgress.value = 0;
              generationProgressLabel.textContent = "Starting bilingual subtitle generation…";
              const progressRequest = {{ id: itemId, stream_id: sourceId,
                first_language: latestTranslationRequest.first_language, second_language: latestTranslationRequest.second_language,
                source_key: sourceKey, total_cues: browserCues.length || null }};
              const refreshProgress = async () => {{
                if (generationProgressPending) return;
                generationProgressPending = true;
                try {{
                  const progressResponse = await fetch("/web/translation-progress", {{ method: "POST", headers: {{ "content-type": "application/json" }},
                    body: JSON.stringify(progressRequest), cache: "no-store" }});
                  if (!progressResponse.ok) return;
                  const progress = await progressResponse.json();
                  generationProgress.value = progress.percent;
                  generationProgressLabel.textContent = `${{progress.completed}} / ${{progress.total}} cues (${{progress.percent}}%)`;
                }} catch (_) {{}} finally {{ generationProgressPending = false; }}
              }};
              refreshProgress();
              generationProgressTimer = setInterval(refreshProgress, 750);
            }}
            const response = await fetch("/web/translated-subtitle", {{ method: "POST", headers: {{ "content-type": "application/json" }},
              body: JSON.stringify(latestTranslationRequest) }});
            if (!response.ok) {{
              const message = await response.text();
              const error = new Error(message || `Request failed with HTTP ${{response.status}}`);
              error.status = response.status;
              throw error;
            }}
            const initialContents = await response.text();
            if (translatedOption) translatedOption.remove();
            if (translatedTrack) translatedTrack.remove();
            if (translatedTrackUrl) URL.revokeObjectURL(translatedTrackUrl);
            translatedCueKeys = new Set();
            translatedTrackUrl = URL.createObjectURL(new Blob([prepared ? initialContents : "WEBVTT\n\n"], {{ type: "text/vtt" }}));
            const track = document.createElement("track"); track.kind = "subtitles";
            track.label = `${{translationControls.querySelector(".translation-first").selectedOptions[0].text}} + ${{translationControls.querySelector(".translation-second").selectedOptions[0].text}}`;
            track.src = translatedTrackUrl; track.default = true; video.append(track);
            translatedTrack = track;
            if (subtitleSelect) {{
              translatedOption = document.createElement("option");
              translatedOption.value = String(video.textTracks.length - 1);
              translatedOption.dataset.streamId = String(Number(subtitleSelect?.dataset.bilingualStreamId || 0));
              translatedOption.dataset.bilingual = "true";
              translatedOption.textContent = `${{track.label}} (Translated)`;
              subtitleSelect.append(translatedOption);
              subtitleSelect.value = translatedOption.value;
              subtitleSelect.dataset.selectedStreamId = translatedOption.dataset.streamId;
              lastSubtitleValue = translatedOption.value;
              if (waitingForBilingual) {{
                fetch("/web/subtitle-selection", {{
                  method: "POST", headers: {{ "content-type": "application/json" }},
                  body: JSON.stringify({{ id: itemId, stream_id: Number(translatedOption.dataset.streamId) }})
                }}).catch(() => {{}});
              }}
            }}
            track.addEventListener("load", () => {{
              const wasPlaying = !video.paused && !video.ended;
              const resumeAt = video.currentTime;
              track.track.mode = "showing";
              if (!prepared) {{
                addTranslatedCues(initialContents, track);
                if (translationPollTimer) clearInterval(translationPollTimer);
                translationPollTimer = setInterval(async () => {{
                  if (video.paused || video.ended || !latestTranslationRequest) return;
                  try {{
                    const update = await fetch("/web/translated-subtitle", {{ method: "POST", headers: {{ "content-type": "application/json" }}, body: JSON.stringify(latestTranslationRequest) }});
                    if (update.ok) addTranslatedCues(await update.text(), track);
                  }} catch (_) {{}}
                }}, 2500);
              }}
              if (prepared) {{
                video.pause();
                video.currentTime = resumeAt;
                if (wasPlaying) video.play().catch(() => {{}});
              }}
            }}, {{ once: true }});
            ready = true;
            if (waitingForBilingual) bilingualReady = true;
            status.textContent = waitingForBilingual
              ? "Bilingual subtitle ready and selected."
              : prepared ? "Bilingual subtitle generated and saved as SRT." : "Bilingual subtitles ready.";
            if (prepared) {{ generationProgress.value = 100; generationProgressLabel.textContent = "Complete · saved as .srt"; }}
          }} catch (error) {{
            if (error.status === 429) showTranslationError("Google Translate rate limit reached. Wait a while and try again.");
            else if (!(silentConflict && error.status === 409)) {{
              showTranslationError(`Translation unavailable: ${{error.message || "request failed"}}`);
            }}
            if (prepared) generationProgressLabel.textContent = "Generation stopped; completed cues remain staged for resume. Reload the bilingual subtitles to try again.";
          }} finally {{
            if (generationProgressTimer) clearInterval(generationProgressTimer);
            generationProgressTimer = null;
            generationProgressPending = false;
            if (pendingOption && pendingOriginalText) {{
              pendingOption.textContent = pendingOriginalText;
            }}
            if (!ready) pendingResumeStarted = false;
            if (ready) pendingBilingualNoticeVisible = false;
            if (prepared && subtitleSelect) subtitleSelect.disabled = false;
            translationControls.querySelectorAll("button").forEach(button => button.disabled = false);
          }}
        }};
        const resumePartialTranslation = async () => {{
          if (!subtitleSelect || pendingResumeStarted) return;
          const pendingOption = [...subtitleSelect.options].find(option => option.dataset.pendingBilingual === "true");
          const sourceOption = subtitleSelect.selectedOptions[0];
          if (!pendingOption || !sourceOption || sourceOption === pendingOption) return;
          if (sourceOption.dataset.bilingual === "true" || Number(sourceOption.dataset.streamId || 0) === 0) return;
          const sourceId = Number(sourceOption.dataset.streamId || 0);
          const sourceKey = sourceOption.dataset.browserTrack !== undefined
            ? `embedded:${{sourceOption.dataset.browserTrack}}`
            : `stream:${{sourceId}}`;
          const firstLanguage = translationControls.querySelector(".translation-first").value;
          const secondLanguage = translationControls.querySelector(".translation-second").value;
          const progressResponse = await fetch("/web/translation-progress", {{
            method: "POST", headers: {{ "content-type": "application/json" }}, cache: "no-store",
            body: JSON.stringify({{ id: itemId,
              stream_id: sourceId, first_language: firstLanguage, second_language: secondLanguage, source_key: sourceKey }})
          }}).catch(() => null);
          if (!progressResponse?.ok) return;
          const progress = await progressResponse.json().catch(() => null);
          if (!progress || progress.complete || progress.completed === 0 || progress.completed >= progress.total) return;
          pendingResumeStarted = true;
          await translate(true, sourceOption, true, pendingOption, true);
        }};
        const showGeneratingProgress = async () => {{
          if (!subtitleSelect) return;
          const option = [...subtitleSelect.options].find(candidate => candidate.dataset.generatingBilingual === "true");
          if (!option) return;
          const generationProgress = translationControls.querySelector(".translation-progress");
          const generationProgressLabel = translationControls.querySelector(".translation-progress-label");
          if (!generationProgress || !generationProgressLabel) return;
          const streamId = Number(option.dataset.streamId || 0);
          const firstLanguage = translationControls.querySelector(".translation-first").value;
          const secondLanguage = translationControls.querySelector(".translation-second").value;
          if (generationProgressTimer) clearInterval(generationProgressTimer);
          generationProgress.hidden = false;
          const refresh = async () => {{
            if (generationProgressPending) return;
            generationProgressPending = true;
            try {{
              const response = await fetch("/web/translation-progress", {{
                method: "POST", headers: {{ "content-type": "application/json" }}, cache: "no-store",
                body: JSON.stringify({{ id: itemId,
                  stream_id: streamId, first_language: firstLanguage, second_language: secondLanguage }})
              }});
              if (!response.ok) return;
              const progress = await response.json();
              generationProgress.value = progress.percent;
              generationProgressLabel.textContent = `${{progress.completed}} / ${{progress.total}} cues (${{progress.percent}}%)`;
              if (progress.complete && generationProgressTimer) {{
                clearInterval(generationProgressTimer);
                generationProgressTimer = null;
              }}
            }} catch (_) {{}} finally {{ generationProgressPending = false; }}
          }};
          await refresh();
          if (!generationProgressTimer) generationProgressTimer = setInterval(refresh, 750);
        }};
        video.addEventListener("play", showGeneratingProgress);
        video.addEventListener("play", resumePartialTranslation);
        subtitleSelect?.addEventListener("change", () => {{
          if (subtitleSelect.selectedOptions[0]?.dataset.generatingBilingual === "true") showGeneratingProgress();
        }});
        showGeneratingProgress();
        startPendingBilingual = (select, pendingOption) => {{
          const status = translationControls.querySelector(".translation-status");
          const sourceOption = (() => {{
            const previousIndex = Number(lastSubtitleValue);
            const previous = previousIndex >= 0 ? select.options[previousIndex] : null;
            if (previous && previous !== pendingOption && previous.dataset.pendingBilingual !== "true") return previous;
            return [...select.options].find(option =>
              option !== pendingOption &&
              option.dataset.pendingBilingual !== "true" &&
              option.dataset.bilingual !== "true" &&
              Number(option.dataset.streamId || 0) !== 0
            );
          }})();
          if (!sourceOption) {{
            status.setAttribute("role", "alert");
            status.textContent = "Select a single-language subtitle first, then choose the bilingual option.";
            select.value = lastSubtitleValue;
            return;
          }}
          if (!pendingOption.dataset.originalLabel) pendingOption.dataset.originalLabel = pendingOption.textContent;
          pendingOption.textContent = pendingOption.dataset.originalLabel.replace(/\s*\(generate\)\s*$/, "") + " (generating…)";
          select.value = String(pendingOption.value);
          applySubtitle(Number(pendingOption.value));
          const bilingualTrack = video.querySelector(`track[src*="bilingual="]`);
          if (bilingualTrack) {{
            const src = new URL(bilingualTrack.getAttribute("src"), window.location.href);
            src.searchParams.set("_ts", Date.now().toString());
            bilingualTrack.src = src.pathname + src.search;
            bilingualTrack.track.mode = "showing";
          }}
          select.dataset.selectedStreamId = pendingOption.dataset.streamId || "0";
          lastSubtitleValue = String(pendingOption.value);
          fetch("/web/subtitle-selection", {{
            method: "POST", headers: {{ "content-type": "application/json" }},
            body: JSON.stringify({{ id: itemId, stream_id: Number(pendingOption.dataset.streamId || 0) }})
          }}).catch(() => {{}});
          status.setAttribute("role", "status");
          status.setAttribute("aria-live", "polite");
          status.textContent = "Generating bilingual subtitles… Reload subtitles for updates.";
          const sourceId = Number(sourceOption.dataset.streamId || 0);
          const browserTrackIndex = sourceOption.dataset.browserTrack;
          const sourceKey = browserTrackIndex !== undefined ? `embedded:${{browserTrackIndex}}` : `stream:${{sourceId}}`;
          let browserCues = [];
          let sourceLanguage = sourceOption?.dataset.language || "und";
          if (browserTrackIndex !== undefined) {{
            const embeddedTrack = video.textTracks[Number(browserTrackIndex)];
            sourceLanguage = embeddedTrack?.language || sourceLanguage;
            browserCues = embeddedTrack?.cues ? [...embeddedTrack.cues].map(cue => ({{ start_ms: cue.startTime * 1000, end_ms: cue.endTime * 1000, text: cue.text }})) : [];
          }}
          const showTranslationError = message => {{
            status.setAttribute("role", "alert");
            status.setAttribute("aria-live", "assertive");
            status.textContent = message;
          }};
          fetch("/web/translated-subtitle", {{
            method: "POST", headers: {{ "content-type": "application/json" }},
            body: JSON.stringify({{
              id: itemId,
              stream_id: sourceId, first_language: translationControls.querySelector(".translation-first").value,
              second_language: translationControls.querySelector(".translation-second").value,
              source_language: sourceLanguage, source_cues: browserCues, source_key: sourceKey, prepared: true
            }})
          }}).then(async response => {{
            if (response.ok) {{
              status.textContent = "Generating bilingual subtitles…";
              return;
            }}
            const message = await response.text();
            if (response.status === 429) showTranslationError("Google Translate rate limit reached. Wait a while and try again.");
            else showTranslationError(message || "Translation unavailable.");
          }}).catch(() => showTranslationError("Translation unavailable."));
        }};
        translationControls.querySelector(".translate-prepare").addEventListener("click", () => translate(true));
      }}
      if (!itemId) return;
      const article = video.closest("article");
      const resumeButton = article?.querySelector(".resume-button");
      const startButton = article?.querySelector(".start-button");
      const playAt = position => {{
        const start = () => {{
          video.currentTime = position;
          video.play().catch(() => {{}});
        }};
        if (video.readyState >= 1) start();
        else video.addEventListener("loadedmetadata", start, {{ once: true }});
      }};
      startButton?.addEventListener("click", () => playAt(0));
      resumeButton?.addEventListener("click", () => playAt(Number(resumeButton.dataset.position || 0)));
      const seekBar = article?.querySelector('#seek-bar');
      const playPauseButton = article?.querySelector("[data-player-control='play-pause']");
      const playButtonText = article?.querySelector('#play-btn-text');
      const muteButton = article?.querySelector("[data-player-control='mute']");
      const volumeSlider = article?.querySelector('#volume-slider');
      const timeReadout = article?.querySelector('#time-readout');
      const formatTime = seconds => {{
        const total = Math.max(0, Math.floor(Number.isFinite(seconds) ? seconds : 0));
        const hours = Math.floor(total / 3600);
        const minutes = Math.floor((total % 3600) / 60);
        const secs = total % 60;
        const pad = value => String(value).padStart(2, "0");
        return hours > 0 ? `${{pad(hours)}}:${{pad(minutes)}}:${{pad(secs)}}` : `${{pad(minutes)}}:${{pad(secs)}}`;
      }};
      const syncPlaybackControls = () => {{
        const duration = Number.isFinite(video.duration) ? video.duration : 0;
        const current = Number.isFinite(video.currentTime) ? video.currentTime : 0;
        const percent = duration > 0 ? Math.min(100, Math.max(0, (current / duration) * 100)) : 0;
        if (seekBar) {{
          seekBar.max = "1000";
          seekBar.value = String(Math.round(percent * 10));
          seekBar.style.setProperty("--seek-pct", `${{percent.toFixed(2)}}%`);
        }}
        if (timeReadout) timeReadout.textContent = `${{formatTime(current)}} / ${{formatTime(duration)}}`;
        const playing = !video.paused && !video.ended;
        playPauseButton?.setAttribute("aria-pressed", String(playing));
        playPauseButton?.setAttribute("aria-label", playing ? "Pause" : "Play");
        if (playButtonText) playButtonText.textContent = playing ? "Pause" : "Play";
        if (muteButton) {{
          muteButton.setAttribute("aria-pressed", String(video.muted));
          muteButton.textContent = video.muted ? "🔇" : "🔊";
        }}
        if (volumeSlider) volumeSlider.value = String(Math.round((video.muted ? 0 : video.volume) * 100));
      }};
      ["loadedmetadata", "timeupdate", "play", "pause", "ended", "volumechange"].forEach(type => video.addEventListener(type, syncPlaybackControls));
      syncPlaybackControls();
      seekBar?.addEventListener("input", event => {{
        if (!Number.isFinite(video.duration) || video.duration <= 0) return;
        video.currentTime = (Number(event.currentTarget.value) / 1000) * video.duration;
      }});
      playPauseButton?.addEventListener("click", () => {{
        if (video.paused || video.ended) video.play().catch(() => {{}});
        else video.pause();
      }});
      article?.querySelector("[data-player-control='back-10']")?.addEventListener("click", () => {{ video.currentTime = Math.max(0, video.currentTime - 10); }});
      article?.querySelector("[data-player-control='forward-10']")?.addEventListener("click", () => {{ if (Number.isFinite(video.duration)) video.currentTime = Math.min(video.duration, video.currentTime + 10); }});
      muteButton?.addEventListener("click", () => {{ video.muted = !video.muted; }});
      volumeSlider?.addEventListener("input", event => {{ video.volume = Number(event.currentTarget.value) / 100; video.muted = false; }});
      const translationProgress = article?.querySelector(".translation-progress");
      const translationStrip = article?.querySelector(".translation-strip");
      if (translationProgress && translationStrip) {{
        const syncTranslationStrip = () => {{
          const active = !translationProgress.hidden;
          translationStrip.classList.toggle("is-active", active);
          const fill = translationStrip.querySelector("[data-translation-fill]");
          if (fill) fill.style.width = `${{Number(translationProgress.value || 0)}}%`;
          const label = translationStrip.querySelector(".translation-progress-label");
          if (label) label.textContent = `${{Number(translationProgress.value || 0)}}%`;
        }};
        new MutationObserver(syncTranslationStrip).observe(translationProgress, {{ attributes: true, attributeFilter: ["hidden", "value"] }});
        syncTranslationStrip();
      }}
      const progressQuery = new URLSearchParams({{ id: itemId }});
      fetch(`/web/progress?${{progressQuery.toString()}}`, {{ cache: "no-store" }})
        .then(response => response.ok ? response.json() : null)
        .then(progress => {{
          if (!progress || progress.watched || !Number.isFinite(progress.positionMs) || progress.positionMs <= 2) return;
          const position = progress.positionMs / 1000;
          if (resumeButton) {{
            resumeButton.hidden = false;
            resumeButton.dataset.position = String(position);
          }}
          const resume = () => {{ if (position < video.duration - 5) video.currentTime = position; }};
          if (video.readyState >= 1) resume();
          else video.addEventListener("loadedmetadata", resume, {{ once: true }});
        }}).catch(() => {{}});
      let saveTimer = null;
      let lastProgressSave = 0;
      const sendProgress = watched => {{
        lastProgressSave = Date.now();
        fetch("/web/progress", {{
          method: "POST", headers: {{ "content-type": "application/json" }},
          body: JSON.stringify({{ id: itemId, position_ms: Math.round(video.currentTime * 1000), duration_ms: Number.isFinite(video.duration) ? Math.round(video.duration * 1000) : null, watched }})
        }}).catch(() => {{}});
        if (resumeButton && video.currentTime > 2) {{
          resumeButton.hidden = false;
          resumeButton.dataset.position = String(video.currentTime);
        }}
      }};
      const save = watched => {{
        if (watched || video.paused) {{
          clearTimeout(saveTimer);
          saveTimer = null;
          sendProgress(watched);
          return;
        }}
        if (saveTimer !== null) return;
        const delay = Math.max(0, 5000 - (Date.now() - lastProgressSave));
        saveTimer = setTimeout(() => {{
          saveTimer = null;
          if (!video.paused) sendProgress(false);
        }}, delay);
      }};
      video.addEventListener("timeupdate", () => {{ syncSkipMarkers(); if (!video.paused) save(false); }});
      video.addEventListener("pause", () => save(false));
      const translationStopRequest = JSON.stringify({{ id: itemId }});
      const cancelStreamingTranslation = () => fetch("/web/translation-stop", {{
        method: "POST", headers: {{ "content-type": "application/json" }}, body: translationStopRequest
      }}).catch(() => {{}});
      video.addEventListener("ended", () => {{ save(true); if (translationPollTimer) clearInterval(translationPollTimer); activeStreamingSourceKey = null; activeStreamingSourceName = null; updateTranslationSourceLabel(); cancelStreamingTranslation(); }});
      window.addEventListener("pagehide", () => {{
        if (translationPollTimer) clearInterval(translationPollTimer);
        activeStreamingSourceKey = null;
        activeStreamingSourceName = null;
        if (video.currentTime > 0 && navigator.sendBeacon) {{
          navigator.sendBeacon("/web/translation-stop", new Blob([
            translationStopRequest
          ], {{ type: "application/json" }}));
        }}
      }}, {{ once: true }});
    }});
    document.querySelectorAll("[data-audiobook-player]").forEach(player => {{
      const audio = player.querySelector(".audiobook-audio");
      const seek = player.querySelector(".audiobook-seek");
      const status = player.querySelector(".audiobook-status");
      const currentLabel = player.querySelector(".audiobook-current-time");
      const totalLabel = player.querySelector(".audiobook-total-time");
      const remainingLabel = player.querySelector(".audiobook-remaining-time");
      const titleLabel = player.querySelector(".audiobook-current-title");
      const positionLabel = player.querySelector(".audiobook-player-position");
      const badgeLabel = player.querySelector(".audiobook-chapter-badge-label");
      const progressPill = player.querySelector(".audiobook-progress-pill");
      const toggleButtons = [...player.querySelectorAll(".audiobook-toggle-button")];
      const chapterSelect = player.querySelector(".audiobook-chapter-select");
      const chapterRows = [...player.querySelectorAll(".audiobook-chapter-row")];
      const previousChapter = player.querySelector(".audiobook-previous-chapter");
      const nextChapter = player.querySelector(".audiobook-next-chapter");
      const volumeSlider = player.querySelector(".audiobook-volume");
      const muteButton = player.querySelector(".audiobook-mute");
      const bookmarkList = player.querySelector('#audiobook-bookmark-list');
      const bookmarkCount = player.querySelector('#bookmark-count-pill');
      if (!audio || !seek) return;
      let tracks = [];
      let chapters = [];
      try {{ tracks = JSON.parse(player.dataset.tracks || "[]"); }} catch (_) {{ tracks = []; }}
      try {{ chapters = JSON.parse(player.dataset.chapters || "[]"); }} catch (_) {{ chapters = []; }}
      if (!tracks.length) {{
        if (status) status.textContent = "No playable audio files were found for this book.";
        return;
      }}
      const playSvg = '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><polygon points="6 4 20 12 6 20 6 4"></polygon></svg>';
      const pauseSvg = '<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><rect x="6" y="4" width="4" height="16"></rect><rect x="14" y="4" width="4" height="16"></rect></svg>';
      const escapeHtml = value => String(value)
        .replace(/&/g, "&amp;")
        .replace(/</g, "&lt;")
        .replace(/>/g, "&gt;")
        .replace(/"/g, "&quot;");
      const bookmarks = [];
      const durations = tracks.map(track => Math.max(0, Number(track.duration) || 0));
      let duration = Math.max(0, Number(player.dataset.duration) || 0);
      if (duration <= 0) duration = durations.reduce((sum, value) => sum + value, 0);
      let trackIndex = 0;
      let pendingSeek = null;
      let resumed = false;
      let hasStarted = false;
      let pageClosing = false;
      let saveTimer = null;
      let lastSave = 0;
      let lastPaused = null;
      const trackStart = index => durations.slice(0, index).reduce((sum, value) => sum + value, 0);
      const absoluteTime = () => trackStart(trackIndex) + (Number.isFinite(audio.currentTime) ? audio.currentTime : 0);
      const formatTime = seconds => {{
        const total = Math.max(0, Math.round(Number(seconds) || 0));
        const hours = Math.floor(total / 3600);
        const minutes = Math.floor((total % 3600) / 60);
        const remainder = total % 60;
        return hours > 0
          ? `${{hours}}:${{String(minutes).padStart(2, "0")}}:${{String(remainder).padStart(2, "0")}}`
          : `${{minutes}}:${{String(remainder).padStart(2, "0")}}`;
      }};
      const chapterAt = time => chapters.find(chapter => time >= Number(chapter.start) && time < Number(chapter.end));
      const syncPlayIcons = () => {{
        const paused = audio.paused;
        player.classList.toggle("is-playing", !paused);
        if (paused === lastPaused) return;
        lastPaused = paused;
        toggleButtons.forEach(button => {{
          button.innerHTML = paused ? playSvg : pauseSvg;
          button.setAttribute("aria-label", paused ? "Play" : "Pause");
          button.setAttribute("title", paused ? "Play" : "Pause");
        }});
      }};
      const updateChapterRows = (time, chapterIndex) => {{
        chapterRows.forEach((row, index) => {{
          const start = Number(row.dataset.start || 0);
          const end = Number(row.dataset.end || 0);
          const current = index === chapterIndex;
          const complete = !current && time >= end - 0.25;
          row.classList.toggle("is-current", current);
          row.classList.toggle("is-complete", complete);
          row.setAttribute("aria-current", current ? "true" : "false");
          const statusBadge = row.querySelector(".audiobook-chapter-status");
          if (statusBadge) {{
            statusBadge.classList.toggle("is-current", current);
            statusBadge.classList.toggle("is-complete", complete);
            statusBadge.textContent = current
              ? (audio.paused ? String(index + 1) : "❚❚")
              : (complete ? "✓" : String(index + 1));
          }}
          const nowBadge = row.querySelector(".audiobook-chapter-now");
          if (nowBadge) nowBadge.hidden = !current;
          const progress = row.querySelector(".audiobook-chapter-progress");
          if (progress) {{
            const percent = current && end > start
              ? Math.max(0, Math.min(100, Math.round(((time - start) / (end - start)) * 100)))
              : 0;
            progress.textContent = percent > 0 && percent < 100 ? `• ${{percent}}%` : "";
          }}
        }});
      }};
      const update = () => {{
        const time = absoluteTime();
        if (duration <= 0 && Number.isFinite(audio.duration) && audio.duration > 0) {{
          duration = trackStart(trackIndex) + audio.duration;
        }}
        const maximum = Math.max(0, duration);
        seek.max = String(maximum);
        seek.value = String(Math.max(0, Math.min(time, maximum)));
        const filling = maximum > 0 ? ((Math.min(time, maximum) / maximum) * 100).toFixed(2) : "0";
        seek.style.setProperty("--fill-pct", `${{filling}}%`);
        if (currentLabel) currentLabel.textContent = formatTime(time);
        if (totalLabel) totalLabel.textContent = formatTime(duration);
        if (remainingLabel) remainingLabel.textContent = `-${{formatTime(Math.max(0, duration - time))}}`;
        const chapter = chapterAt(time);
        const chapterIndex = chapter
          ? chapters.indexOf(chapter)
          : (chapters.length && time >= duration ? chapters.length - 1 : 0);
        if (titleLabel) titleLabel.textContent = chapter
          ? chapter.title
          : ((tracks[trackIndex] && tracks[trackIndex].title) || player.dataset.title || "Audiobook");
        if (positionLabel) positionLabel.textContent = chapters.length
          ? `Chapter ${{chapterIndex + 1}}`
          : `Track ${{trackIndex + 1}} of ${{tracks.length}}`;
        if (badgeLabel) badgeLabel.textContent = chapters.length
          ? `Ch. ${{chapterIndex + 1}} of ${{chapters.length}}`
          : `Track ${{trackIndex + 1}} of ${{tracks.length}}`;
        if (chapterSelect) chapterSelect.value = String(chapter ? chapterIndex : 0);
        if (previousChapter) previousChapter.disabled = !chapters.length || (chapter && chapterIndex === 0 && time < chapter.start + 3);
        if (nextChapter) nextChapter.disabled = !chapters.length || !chapter || chapterIndex === chapters.length - 1;
        if (progressPill && duration > 0) {{
          const percent = Math.min(99, Math.round((time / duration) * 100));
          const left = Math.max(0, duration - time);
          progressPill.textContent = `${{percent}}% · ${{Math.floor(left / 3600)}}h ${{Math.floor((left % 3600) / 60)}}m left`;
        }}
        updateChapterRows(time, chapterIndex);
        syncPlayIcons();
      }};
      const setTrack = (index, autoplay) => {{
        trackIndex = Math.max(0, Math.min(index, tracks.length - 1));
        audio.src = tracks[trackIndex].url;
        audio.load();
        if (autoplay) audio.play().catch(error => {{
          if (status) status.textContent = error && error.message ? error.message : "Playback could not start.";
        }});
        update();
      }};
      const seekTo = target => {{
        const wanted = Math.max(0, Math.min(duration || Number(seek.max) || 0, Number(target) || 0));
        let remaining = wanted;
        for (let index = 0; index < tracks.length; index += 1) {{
          const trackDuration = durations[index];
          if (remaining < trackDuration || index === tracks.length - 1 || trackDuration <= 0) {{
            if (index !== trackIndex) setTrack(index, false);
            pendingSeek = remaining;
            if (audio.readyState >= 1) {{
              audio.currentTime = Math.min(remaining, audio.duration || remaining);
              pendingSeek = null;
            }} else {{
              audio.addEventListener("loadedmetadata", () => {{
                if (pendingSeek !== null) {{
                  audio.currentTime = Math.min(pendingSeek, audio.duration || pendingSeek);
                  pendingSeek = null;
                }}
              }}, {{ once: true }});
            }}
            update();
            return;
          }}
          remaining -= trackDuration;
        }}
      }};
      const sendProgress = watched => {{
        const positionMs = Math.round(Math.min(absoluteTime(), duration || absoluteTime()) * 1000);
        fetch("/web/progress", {{
          method: "POST", headers: {{ "content-type": "application/json" }}, keepalive: true,
          body: JSON.stringify({{
            id: player.dataset.itemId,
            position_ms: watched ? 0 : positionMs,
            duration_ms: duration > 0 ? Math.round(duration * 1000) : null,
            watched
          }})
        }}).catch(() => {{}});
        lastSave = Date.now();
      }};
      const save = watched => {{
        if (watched || audio.paused) {{
          clearTimeout(saveTimer);
          saveTimer = null;
          sendProgress(watched);
          return;
        }}
        if (saveTimer !== null) return;
        const delay = Math.max(0, 5000 - (Date.now() - lastSave));
        saveTimer = setTimeout(() => {{ saveTimer = null; if (!audio.paused) sendProgress(false); }}, delay);
      }};
      const flushProgress = () => {{
        if (pageClosing || !hasStarted) return;
        pageClosing = true;
        sendProgress(false);
      }};
      window.addEventListener("pagehide", flushProgress);
      document.addEventListener("visibilitychange", () => {{
        if (document.visibilityState === "hidden") flushProgress();
        else pageClosing = false;
      }});
      const togglePlayback = () => {{
        if (!audio.paused) {{ audio.pause(); return; }}
        if (status) status.textContent = "";
        audio.play().catch(error => {{
          if (status) status.textContent = error && error.message ? error.message : "Playback could not start.";
        }});
      }};
      const moveChapter = step => {{
        const time = absoluteTime();
        const index = chapters.findIndex(chapter => time >= chapter.start && time < chapter.end);
        if (chapters.length === 0) return;
        const target = chapters[Math.max(0, Math.min(chapters.length - 1, (index < 0 ? 0 : index) + step))];
        if (target) seekTo(Number(target.start));
      }};
      const syncVolume = () => {{
        if (!volumeSlider) return;
        const value = audio.muted ? 0 : audio.volume;
        volumeSlider.value = String(value);
        volumeSlider.style.setProperty("--vol-pct", `${{value * 100}}%`);
      }};
      const renderBookmarks = () => {{
        const itemKey = player.dataset.itemId || "audiobook";
        if (bookmarkCount) bookmarkCount.textContent = String(bookmarks.length);
        if (!bookmarkList) return;
        if (!bookmarks.length) {{
          bookmarkList.innerHTML = '<div class="audiobook-empty" id="audiobook-bookmark-empty">No bookmarks yet. Click "Bookmark" in the player to save a timestamp.</div>';
          return;
        }}
        bookmarkList.innerHTML = bookmarks.map((bookmark, index) => `
          <div class="audiobook-bookmark-row" id="audiobook-bookmark-${{itemKey}}-${{index}}">
            <button type="button" class="audiobook-bookmark-main" id="audiobook-bookmark-jump-${{itemKey}}-${{index}}" data-bookmark-jump="${{index}}">
              <span class="audiobook-bookmark-time tabular-nums">${{formatTime(bookmark.time)}}</span>
              <span class="audiobook-bookmark-note">${{escapeHtml(bookmark.note)}}</span>
              <span class="audiobook-bookmark-chapter">${{escapeHtml(bookmark.chapter)}}</span>
            </button>
            <button type="button" class="audiobook-bookmark-remove" id="audiobook-bookmark-remove-${{itemKey}}-${{index}}" data-bookmark-remove="${{index}}" aria-label="Remove bookmark">Remove</button>
          </div>
        `).join("");
        bookmarkList.querySelectorAll("[data-bookmark-jump]").forEach(button => button.addEventListener("click", () => {{
          const bookmark = bookmarks[Number(button.dataset.bookmarkJump)];
          if (bookmark) {{ seekTo(bookmark.time); togglePlayback(); }}
        }}));
        bookmarkList.querySelectorAll("[data-bookmark-remove]").forEach(button => button.addEventListener("click", () => {{
          bookmarks.splice(Number(button.dataset.bookmarkRemove), 1);
          renderBookmarks();
        }}));
      }};
      const switchTab = tab => {{
        player.querySelectorAll("[data-audiobook-tab]").forEach(button => {{
          const active = button.dataset.audiobookTab === tab;
          button.classList.toggle("is-active", active);
          button.setAttribute("aria-selected", active ? "true" : "false");
          const panel = player.querySelector(`#panel-${{button.dataset.audiobookTab}}`);
          if (panel) panel.hidden = !active;
        }});
        const filterBox = player.querySelector('#chapter-filter-box');
        if (filterBox) filterBox.hidden = tab !== "chapters";
        if (tab === "chapters") applyChapterFilter(player.querySelector('#chapter-filter-input')?.value || "");
      }};
      const applyChapterFilter = value => {{
        const query = String(value || "").trim().toLowerCase();
        let visible = 0;
        chapterRows.forEach(row => {{
          const matches = !query || (row.textContent || "").toLowerCase().includes(query);
          row.hidden = !matches;
          if (matches) visible += 1;
        }});
        const empty = player.querySelector(".audiobook-filter-empty");
        if (empty) empty.hidden = visible !== 0;
      }};
      seek.addEventListener("input", () => seekTo(seek.value));
      toggleButtons.forEach(button => button.addEventListener("click", togglePlayback));
      player.querySelector(".audiobook-skip-back")?.addEventListener("click", () => seekTo(absoluteTime() - 15));
      player.querySelector(".audiobook-skip-forward")?.addEventListener("click", () => seekTo(absoluteTime() + 30));
      previousChapter?.addEventListener("click", () => moveChapter(-1));
      nextChapter?.addEventListener("click", () => moveChapter(1));
      chapterRows.forEach(row => row.addEventListener("click", () => seekTo(Number(row.dataset.start || 0))));
      chapterSelect?.addEventListener("change", event => {{
        const option = event.target.selectedOptions[0];
        if (option) seekTo(Number(option.dataset.audiobookSeek || 0));
      }});
      player.querySelector(".audiobook-speed")?.addEventListener("change", event => {{
        audio.playbackRate = Number(event.target.value) || 1;
      }});
      volumeSlider?.addEventListener("input", event => {{
        audio.volume = Math.max(0, Math.min(1, Number(event.target.value)));
        audio.muted = audio.volume === 0;
        event.target.style.setProperty("--vol-pct", `${{audio.volume * 100}}%`);
      }});
      muteButton?.addEventListener("click", () => {{
        audio.muted = !audio.muted;
        syncVolume();
      }});
      player.querySelector(".audiobook-bookmark-button")?.addEventListener("click", () => {{
        const chapter = chapterAt(absoluteTime());
        bookmarks.unshift({{
          time: absoluteTime(),
          chapter: chapter ? chapter.title : (player.dataset.title || "Audiobook"),
          note: `Saved position at ${{formatTime(absoluteTime())}}`,
        }});
        renderBookmarks();
      }});
      player.querySelectorAll("[data-audiobook-tab]").forEach(button => button.addEventListener("click", () => switchTab(button.dataset.audiobookTab)));
      player.querySelector('#chapter-filter-input')?.addEventListener("input", event => applyChapterFilter(event.target.value));
      const finishedButton = player.querySelector('#audiobook-mark-finished');
      finishedButton?.addEventListener("click", () => {{
        const next = finishedButton.getAttribute("aria-pressed") !== "true";
        finishedButton.setAttribute("aria-pressed", next ? "true" : "false");
        const label = finishedButton.querySelector('#audiobook-label-finished');
        if (label) label.textContent = next ? "Finished ✓" : "Mark finished";
        if (next && progressPill) progressPill.textContent = "100% finished";
        sendProgress(next);
        if (!next) update();
      }});
      const favoriteButton = player.querySelector('#audiobook-favorite');
      favoriteButton?.addEventListener("click", () => {{
        const next = favoriteButton.getAttribute("aria-pressed") !== "true";
        favoriteButton.setAttribute("aria-pressed", next ? "true" : "false");
        const label = favoriteButton.querySelector('#audiobook-label-favorite');
        if (label) label.textContent = next ? "Favorited" : "Favorite";
      }});
      audio.addEventListener("loadedmetadata", () => {{
        if (pendingSeek !== null) {{
          audio.currentTime = Math.min(pendingSeek, audio.duration || pendingSeek);
          pendingSeek = null;
        }}
        if (!resumed && Number(player.dataset.start || 0) > 2) {{
          resumed = true;
          seekTo(Number(player.dataset.start));
        }}
        update();
      }});
      audio.addEventListener("timeupdate", () => {{ update(); if (!audio.paused) save(false); }});
      audio.addEventListener("play", () => {{ hasStarted = true; update(); }});
      audio.addEventListener("pause", () => {{ update(); if (hasStarted && !pageClosing) save(false); }});
      audio.addEventListener("error", () => {{
        if (status) status.textContent = "This audio file could not be played. Try another track or check the server log.";
      }});
      audio.addEventListener("ended", () => {{
        if (trackIndex + 1 < tracks.length) {{ setTrack(trackIndex + 1, true); return; }}
        save(true);
        update();
      }});
      syncVolume();
      renderBookmarks();
      update();
    }});
    if (!window.__mplexMediaHotkeysBound) {{
      window.__mplexMediaHotkeysBound = true;
      window.__mplexSelectedVideo = null;
      document.addEventListener("pointerover", event => {{
        if (event.target instanceof HTMLVideoElement) window.__mplexSelectedVideo = event.target;
      }});
      document.addEventListener("focusin", event => {{
        if (event.target instanceof HTMLVideoElement) window.__mplexSelectedVideo = event.target;
      }});
      document.addEventListener("keydown", event => {{
      if (event.key === "Escape" && window.document.fullscreenElement) {{
        event.preventDefault();
        window.document.exitFullscreen().catch(() => {{}});
        return;
      }}
      if (event.target instanceof Element && event.target.closest("input, textarea, select, [contenteditable='true']")) return;
      const fullscreen = event.key.toLowerCase() === "f";
      if (event.key !== "ArrowLeft" && event.key !== "ArrowRight" && event.code !== "Space" && !fullscreen) return;
      const video = window.__mplexSelectedVideo || window.document.querySelector("video");
      if (!video) return;
      event.preventDefault();
      if (fullscreen) {{
        if (window.document.fullscreenElement) window.document.exitFullscreen();
        else video.requestFullscreen().catch(() => {{}});
        return;
      }}
      if (event.code === "Space") {{
        if (video.paused) video.play().catch(() => {{}});
        else video.pause();
        return;
      }}
      if (!Number.isFinite(video.duration)) return;
      const offset = event.key === "ArrowLeft" ? -5 : 5;
      video.currentTime = Math.max(0, Math.min(video.duration, video.currentTime + offset));
      }});
    }}
    // No automatic grid refresh here: the SPA owns live grid updates, and a
    // refresh timer started by a swapped-in page (photo view, item pages)
    // outlives that page and re-renders the live grid from server HTML on its
    // next tick — the orphan-timer snap regression.
    const infiniteSentinel = window.document.querySelector('#library-sentinel');
    if (infiniteSentinel) {{
      let infiniteLoading = false;
      const loadMoreLibrary = async () => {{
        if (infiniteLoading) return;
        const nextOffset = infiniteSentinel.dataset.nextOffset;
        if (!nextOffset) return;
        infiniteLoading = true;
        try {{
          const url = new URL(window.location.href);
          url.searchParams.set("offset", nextOffset);
          const response = await fetch(url, {{ cache: "no-store", headers: {{ "X-Harbinger-View": "1" }} }});
          if (!response.ok) {{
            window.__mplexShowConnectionLost?.("Could not load more items.");
            return;
          }}
          const document = new DOMParser().parseFromString(await response.text(), "text/html");
          const nextLibrary = document.querySelector(".library");
          const nextSentinel = document.querySelector('#library-sentinel');
          const currentLibrary = window.document.querySelector(".library");
          if (!nextLibrary || !currentLibrary) return;
          const cards = [...nextLibrary.children].filter(element =>
            element.id !== "library-sentinel" && !element.matches("nav.breadcrumb"));
          cards.forEach(card => currentLibrary.insertBefore(card, infiniteSentinel));
          if (nextSentinel && nextSentinel.dataset.nextOffset) {{
            infiniteSentinel.dataset.nextOffset = nextSentinel.dataset.nextOffset;
            // Re-evaluate the intersection: a page that does not push the
            // sentinel out of the pre-fetch margin leaves the observer in
            // its "still intersecting" state, so it would never fire again
            // until a manual scroll. Unobserve + observe forces a fresh
            // evaluation and keeps the load chain going.
            observer.unobserve(infiniteSentinel);
            observer.observe(infiniteSentinel);
          }} else {{
            infiniteSentinel.remove();
            observer.disconnect();
          }}
        }} catch (_) {{
          window.__mplexShowConnectionLost?.("Could not load more items.");
        }} finally {{
          infiniteLoading = false;
        }}
      }};
      const observer = new IntersectionObserver(entries => {{
        if (entries.some(entry => entry.isIntersecting)) loadMoreLibrary();
      }}, {{ rootMargin: "800px 0px" }});
      observer.observe(infiniteSentinel);
    }}
  </script>
  {}{}
</body>
</html>"#,
        crate::harbinger::cross_reference::style(),
        POSTER_CARD_MIN_WIDTH,
        sidebar,
        pane_banner,
        format!("{}{}", fix_match_dialog_markup(), book_cover_dialog_markup()),
        media_card_action_script(),
        spa_navigation_script(),
        universal_style = universal_ui_style(),
        global_topbar = global_topbar_markup(),
        shell_script = app_shell_script(),
        content_markup = content_markup
        ))),
    )
        .into_response()
}

pub(crate) async fn web_subtitle(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
) -> Response {
    let Some(id) = query
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(media) = media_for_nav_id(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Some(language) = query
        .translated
        .as_deref()
        .map(str::trim)
        .filter(|language| !language.is_empty())
    {
        let language = language.to_ascii_lowercase();
        if language.len() != 2 || isolang::Language::from_639_1(&language).is_none() {
            return StatusCode::BAD_REQUEST.into_response();
        }
        for extension in ["srt", "vtt", "ass"] {
            let path = configured_single_subtitle_path(&s, &media, &language, extension);
            let Ok(contents) = tokio::fs::read_to_string(&path).await else {
                continue;
            };
            let vtt = match extension {
                "vtt" => contents,
                "srt" => srt_to_vtt(&contents),
                "ass" => ass_to_vtt(&contents),
                _ => continue,
            };
            return ([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], vtt).into_response();
        }
        return StatusCode::NOT_FOUND.into_response();
    }
    if query.bilingual.unwrap_or(false) {
        let languages = s.config.lock().ok().and_then(|config| {
            config.bilingual_subtitles_enabled.then(|| {
                (
                    config.subtitle_language_primary.clone(),
                    config.subtitle_language_secondary.clone(),
                )
            })
        });
        let Some((first, second)) = languages else {
            return StatusCode::NOT_FOUND.into_response();
        };
        return translated_subtitle_stream_response(&s, &media, &first, &second, "vtt").await;
    }
    let Some(stream_id) = query.stream.map(|stream| stream as u64) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    // Provider-downloaded subtitles are addressed by their stable stream id
    // like every other source, with their timing correction applied at
    // delivery (@rules.subtitles.sync_correction).
    let downloaded = s
        .db
        .lock()
        .ok()
        .and_then(|db| {
            crate::harbinger::subtitle_provider::downloaded_subtitle_for_stream(&db, stream_id)
        })
        .filter(|stored| stored.media_id == media.id);
    if let Some(stored) = downloaded {
        let config_dir = s
            .config_path
            .parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf();
        let object_path = crate::harbinger::subtitle_provider::subtitle_object_path(
            &config_dir,
            &stored.content_sha256,
        );
        let Ok(bytes) = tokio::fs::read(&object_path).await else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let text = if stored.timing.is_identity() {
            text
        } else {
            crate::harbinger::subtitle_provider::retime_subtitle(
                &text,
                &stored.format,
                &stored.timing,
            )
            .unwrap_or(text)
        };
        let vtt = match stored.format.as_str() {
            "vtt" => text,
            "srt" => srt_to_vtt(&text),
            "ass" | "ssa" => ass_to_vtt(&text),
            _ => return StatusCode::NOT_FOUND.into_response(),
        };
        return ([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], vtt).into_response();
    }
    // External subtitle files are addressed by their stable subtitle stream
    // id, not by a file path (@rules.harbinger.media_artwork_ids).
    for path in external_subtitle_files(&media.path).await {
        if plex_external_subtitle_id(&media, &path) != stream_id {
            continue;
        }
        let Ok(contents) = tokio::fs::read_to_string(&path).await else {
            return StatusCode::NOT_FOUND.into_response();
        };
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        let vtt = match extension.as_str() {
            "vtt" => contents,
            "srt" => srt_to_vtt(&contents),
            "ass" => ass_to_vtt(&contents),
            _ => return StatusCode::NOT_FOUND.into_response(),
        };
        return ([(header::CONTENT_TYPE, "text/vtt; charset=utf-8")], vtt).into_response();
    }
    match embedded_subtitle_source(&s, &media, stream_id).await {
        Ok((srt, _language)) => (
            [(header::CONTENT_TYPE, "text/vtt; charset=utf-8")],
            srt_to_vtt(&srt),
        )
            .into_response(),
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

#[derive(Deserialize)]
pub(crate) struct WebSubtitleDownloadRequest {
    pub(crate) id: String,
    pub(crate) token: String,
}

/// Subtitle search for the web player. The same shared provider service the
/// Plex routes use (@rules.subtitles.search_sources, @rules.harbinger.dry).
pub(crate) async fn web_subtitle_search(
    State(state): State<AppState>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let Some(id) = query
        .get("id")
        .map(String::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(media) = media_for_nav_id(&state, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let settings = crate::harbinger::subtitle_provider::subtitle_provider_settings(&state);
    if !settings.available() {
        // The UI distinguishes "this server cannot search" from "no matches"
        // (@rules.subtitles.provider_status).
        return Json(serde_json::json!({
            "available": false,
            "message": "Subtitle search needs a claimed Plex server or an OpenSubtitles API key saved in Settings."
        }))
        .into_response();
    }
    let Some(mut request) =
        crate::harbinger::subtitle_provider::subtitle_search_context(&state, &media).await
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let language = query
        .get("language")
        .map(|language| language.trim().to_ascii_lowercase())
        .filter(|language| !language.is_empty())
        .or_else(|| {
            state
                .config
                .lock()
                .ok()
                .map(|config| config.subtitle_language_primary.clone())
        })
        .unwrap_or_else(|| "en".to_owned());
    request.languages = vec![language];
    let client = reqwest::Client::new();
    let outcome =
        crate::harbinger::subtitle_provider::search_subtitle_candidates(&client, &settings, &request)
            .await;
    let results = crate::harbinger::subtitle_provider::cache_search_candidates(outcome.candidates)
        .iter()
        .map(|(token, candidate)| {
            let provider_title = if candidate.provider == "plex" {
                "Plex"
            } else {
                "OpenSubtitles"
            };
            serde_json::json!({
                "token": token,
                "streamId": crate::harbinger::subtitle_provider::subtitle_stream_id(
                    &media.id, &candidate.provider, &candidate.id
                ),
                "label": format!(
                    "Downloaded: {} ({provider_title})",
                    plex_language(&candidate.language).1
                ),
                "language": candidate.language,
                "release": candidate.release,
                "score": candidate.score.round() as i64,
                "perfectMatch": candidate.hash_matched,
                "hearingImpaired": candidate.hearing_impaired,
                "format": candidate.format,
            })
        })
        .collect::<Vec<_>>();
    Json(serde_json::json!({
        "available": true,
        "warnings": outcome.warnings,
        "results": results,
    }))
    .into_response()
}

/// Start a subtitle download chosen in the web player. The download runs in
/// the background as it does for Plex clients; the dialog polls the status
/// route until the record lands (@rules.subtitles.download_selection).
pub(crate) async fn web_subtitle_download(
    State(state): State<AppState>,
    Json(request): Json<WebSubtitleDownloadRequest>,
) -> Response {
    let Some(media) = media_for_nav_id(&state, &request.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(candidate) =
        crate::harbinger::subtitle_provider::resolve_cached_candidate(&request.token)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let settings = crate::harbinger::subtitle_provider::subtitle_provider_settings(&state);
    if !settings.available() {
        return StatusCode::SERVICE_UNAVAILABLE.into_response();
    }
    let stream_id = crate::harbinger::subtitle_provider::subtitle_stream_id(
        &media.id,
        &candidate.provider,
        &candidate.id,
    );
    let state = state.clone();
    let media = media.clone();
    tokio::spawn(async move {
        match crate::harbinger::subtitle_provider::download_and_store_subtitle(
            &state, &settings, &candidate, &media, true,
        )
        .await
        {
            Ok(stored) => {
                let selection = stored_plex_stream_selection(&state, &media).unwrap_or_default();
                save_plex_stream_selection(
                    &state,
                    &media,
                    PlexStreamSelection {
                        subtitle_stream_id: Some(stored.stream_id),
                        ..selection
                    },
                );
                crate::harbinger::subtitle_provider::apply_delete_on_switch(
                    &state,
                    &media,
                    Some(stored.stream_id),
                );
                let _ = web_subtitle_selection_broadcast()
                    .send((plex_part_id(&media), stored.stream_id));
            }
            Err(error) => {
                warn!(media_id = %media.id, %error, "web subtitle download failed");
            }
        }
    });
    Json(serde_json::json!({ "started": true, "streamId": stream_id })).into_response()
}

/// The download dialog's polling endpoint: whether the downloaded subtitle
/// record has landed, and the track it becomes.
pub(crate) async fn web_subtitle_download_status(
    State(state): State<AppState>,
    Query(query): Query<BTreeMap<String, String>>,
) -> Response {
    let Some(id) = query
        .get("id")
        .map(String::as_str)
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(stream_id) = query
        .get("stream")
        .and_then(|stream| stream.parse::<u64>().ok())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(media) = media_for_nav_id(&state, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let stored = state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            crate::harbinger::subtitle_provider::downloaded_subtitle_for_stream(&db, stream_id)
        })
        .filter(|stored| stored.media_id == media.id);
    match stored {
        Some(stored) => {
            let provider_title = if stored.provider == "plex" {
                "Plex"
            } else {
                "OpenSubtitles"
            };
            Json(serde_json::json!({
                "done": true,
                "track": {
                    "streamId": stored.stream_id,
                    "label": format!(
                        "Downloaded: {} ({provider_title})",
                        plex_language(&stored.language).1
                    ),
                    "url": web_subtitle_stream_url(&media, stored.stream_id),
                }
            }))
            .into_response()
        }
        None => Json(serde_json::json!({ "done": false })).into_response(),
    }
}

pub(crate) async fn media_info_panel(
    directory: &std::path::Path,
    stored_metadata: Option<&serde_json::Value>,
    prefer_config_metadata: bool,
    hide_episode_fields: bool,
    cover_artwork: Option<&str>,
) -> String {    if prefer_config_metadata {
        if let Some(metadata) = stored_metadata {
            return metadata_panel_with_cover(
                render_metadata_info_panel(metadata, None),
                cover_artwork,
            );
        }
    }
    if let Some(value) = read_sidecar_info(directory).await {
        let title = value
            .get("title")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("Media information");
        let description = value
            .get("description")
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.is_empty())
            .or_else(|| {
                value
                    .get("metadata_json")
                    .and_then(|metadata| metadata.get("overview"))
                    .and_then(serde_json::Value::as_str)
                    .filter(|value| !value.is_empty())
            })
            .map(|value| format!(r#"<p class="metadata-description">{}</p>"#, html(value)))
            .unwrap_or_default();
        let mut details = render_sidecar_details(&value, hide_episode_fields);
        if hide_episode_fields {
            if let Some(metadata) = value.get("metadata_json") {
                details.push_str(&render_tv_show_metadata_details(metadata));
            }
        }
        return metadata_panel_with_cover(
            format!(
                r#"<section id="metadata-panel-info" class="metadata-panel"><h2>{}</h2>{}<div class="metadata-details">{}</div></section>"#,
                html(title),
                description,
                details
            ),
            cover_artwork,
        );
    }
    stored_metadata
        .map(|metadata| {
            metadata_panel_with_cover(render_metadata_info_panel(metadata, None), cover_artwork)
        })
        .unwrap_or_default()
}

pub(crate) fn metadata_panel_with_cover(panel: String, cover_artwork: Option<&str>) -> String {
    let Some(cover_artwork) = cover_artwork.filter(|_| !panel.is_empty()) else {
        return panel;
    };
    format!(
        r#"<div id="metadata-panel-layout" class="metadata-panel-layout"><img id="metadata-panel-cover" class="metadata-panel-cover" src="{}" alt="Cover artwork" onerror="this.parentElement.classList.add('metadata-panel-layout-no-cover');this.remove()">{}</div>"#,
        html(cover_artwork),
        panel
    )
}

pub(crate) fn metadata_cover_only(cover_artwork: Option<&str>) -> String {
    cover_artwork
        .map(|cover_artwork| {
            format!(
                r#"<div id="metadata-panel-layout" class="metadata-panel-layout"><img id="metadata-panel-cover" class="metadata-panel-cover" src="{}" alt="Cover artwork" onerror="this.parentElement.classList.add('metadata-panel-layout-no-cover');this.remove()"></div>"#,
                html(cover_artwork)
            )
        })
        .unwrap_or_default()
}

pub(crate) fn render_tv_show_metadata_details(metadata: &serde_json::Value) -> String {
    let mut details = Vec::new();
    if let Some(genres) = metadata
        .get("genres")
        .and_then(serde_json::Value::as_array)
        .map(|genres| {
            genres
                .iter()
                .filter_map(|genre| {
                    genre
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .or_else(|| genre.as_str())
                })
                .collect::<Vec<_>>()
                .join(", ")
        })
        .filter(|genres| !genres.is_empty())
    {
        details.push(("genres", genres));
    }
    let content_rating = metadata
        .get("content_ratings")
        .and_then(|ratings| ratings.get("results"))
        .and_then(serde_json::Value::as_array)
        .and_then(|ratings| {
            ratings
                .iter()
                .find(|rating| {
                    rating.get("iso_3166_1").and_then(serde_json::Value::as_str) == Some("US")
                })
                .or_else(|| ratings.first())
        })
        .and_then(|rating| rating.get("rating"))
        .and_then(serde_json::Value::as_str)
        .filter(|rating| !rating.is_empty());
    if let Some(rating) = content_rating {
        details.push(("rating", rating.to_owned()));
    }
    details
        .into_iter()
        .map(|(key, value)| {
            format!(
                r#"<div class="metadata-detail"><strong>{}</strong><span>{}</span></div>"#,
                html(key),
                html(&value)
            )
        })
        .collect()
}

pub(crate) fn render_metadata_info_panel(
    metadata: &serde_json::Value,
    episode: Option<&TvEpisodeInfo>,
) -> String {
    let episode_metadata = episode.and_then(|episode| {
        metadata.get("mplex_episode_metadata").or_else(|| {
            metadata
                .get("episodes")
                .and_then(serde_json::Value::as_array)
                .and_then(|episodes| {
                    episodes.iter().find(|item| {
                        item.get("episode_number")
                            .and_then(serde_json::Value::as_u64)
                            == Some(episode.episode as u64)
                    })
                })
        })
    });
    let title = episode_metadata
        .and_then(|value| value.get("name").and_then(serde_json::Value::as_str))
        .or_else(|| {
            episode.and_then(|_| {
                metadata
                    .get("mplex_episode_title")
                    .and_then(serde_json::Value::as_str)
            })
        })
        .or_else(|| metadata.get("title").and_then(serde_json::Value::as_str))
        .or_else(|| metadata.get("name").and_then(serde_json::Value::as_str))
        .unwrap_or("Media information");
    let episode_description = episode_metadata
        .and_then(|value| value.get("overview").and_then(serde_json::Value::as_str))
        .filter(|value| !value.is_empty());
    let season_description = metadata
        .get("mplex_season_description")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty());
    let show_description = metadata
        .get("mplex_show_description")
        .or_else(|| metadata.get("overview"))
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty());
    let description = if episode.is_some() {
        episode_description
            .or(season_description)
            .or(show_description)
    } else {
        show_description
    };
    let description = description
        .map(|value| format!(r#"<p class="metadata-description">{}</p>"#, html(value)))
        .unwrap_or_default();
    let mut details = Vec::new();
    if let Some(episode) = episode {
        details.push(("season", episode.season.to_string()));
        details.push(("episode", episode.episode.to_string()));
        if let Some(end) = episode.episode_end {
            details.push(("episode end", end.to_string()));
        }
    }
    for (key, label) in [
        ("release_date", "release date"),
        ("first_air_date", "first air date"),
        ("air_date", "air date"),
        ("runtime", "runtime"),
        ("vote_average", "rating"),
    ] {
        let value = episode_metadata
            .and_then(|episode| episode.get(key))
            .or_else(|| metadata.get(key));
        if let Some(value) = value {
            let rendered = match value {
                serde_json::Value::String(value) => value.clone(),
                serde_json::Value::Number(value) => value.to_string(),
                _ => String::new(),
            };
            if !rendered.is_empty() {
                details.push((label, rendered));
            }
        }
    }
    let details = details
        .into_iter()
        .map(|(key, value)| {
            format!(
                r#"<div class="metadata-detail"><strong>{}</strong><span>{}</span></div>"#,
                html(key),
                html(&value)
            )
        })
        .collect::<String>();
    format!(
        r#"<section id="metadata-panel-details" class="metadata-panel"><h2>{}</h2>{}<div class="metadata-details">{}</div></section>"#,
        html(title),
        description,
        details
    )
}

pub(crate) fn render_season_description_panel(
    metadata: &serde_json::Value,
    season: u32,
    show_metadata: Option<&serde_json::Value>,
) -> String {
    let season_description = metadata
        .get("overview")
        .and_then(serde_json::Value::as_str)
        .filter(|description| !description.is_empty());
    let show_description = show_metadata
        .and_then(|metadata| metadata.get("overview"))
        .and_then(serde_json::Value::as_str)
        .filter(|description| !description.is_empty());
    let Some(description) = season_description.or(show_description) else {
        return String::new();
    };
    let title = metadata
        .get("name")
        .and_then(serde_json::Value::as_str)
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| format!("Season {season}"));
    let details = format!(
        r#"<div class="metadata-detail"><strong>season</strong><span>{season}</span></div>"#
    );
    format!(
        r#"<section id="metadata-panel-season" class="metadata-panel"><h2>{}</h2><p class="metadata-description">{}</p><div class="metadata-details">{}</div></section>"#,
        html(&title),
        html(description),
        details
    )
}

/// First media id inside a group directory. Show, season, and folder
/// artwork is addressed through this stable id rather than the directory
/// path (@rules.harbinger.media_artwork_ids).
fn representative_media_id(
    media_index: &[Media],
    group_directory: &std::path::Path,
) -> Option<String> {
    media_index
        .iter()
        .find(|media| media.path.starts_with(group_directory))
        .map(|media| media.id.clone())
}

/// The 7-char nav id of a folder's preview media file, when the inventory has
/// indexed it. Folder previews play by item id like every other stream
/// (@rules.harbinger.media_artwork_ids).
fn preview_media_id(
    media_index: &[Media],
    root: &std::path::Path,
    preview: Option<&std::path::Path>,
) -> Option<String> {
    let preview = preview?;
    let target = root.join(preview);
    media_index
        .iter()
        .find(|media| media.path == target)
        .map(|media| crate::media_store::short_id(&media.id))
}


/// The panel inputs for one episode file, derived entirely from the
/// normalized records: the show's TMDB-shaped view, the effective episode
/// facts (canonical fact with the file's user overrides applied), and the
/// season description. One implementation for the overview and the panel
/// (@rules.dry).
struct TvEpisodePanelData {
    show: serde_json::Value,
    episode: Option<serde_json::Value>,
    season_description: Option<String>,
}

fn tv_episode_panel_data(
    state: &AppState,
    path: &std::path::Path,
    episode_info: &TvEpisodeInfo,
) -> Option<TvEpisodePanelData> {
    let media_index = media_snapshot(state);
    let Some(media) = media_index.iter().find(|media| media.path == path) else {
        return None;
    };
    let (section, library) = media_library(state, media)?;
    let library_root = library
        .folders
        .iter()
        .find(|folder| path.starts_with(folder))?;
    let show_directory = metadata_records::show_directory_for_media(library_root, path)?;
    let record =
        metadata_records::read_show_record(state, section, library_root, &show_directory)?;
    let episode_record =
        metadata_records::read_episode_record(state, section, library_root, media);
    let episode = record
        .episode(episode_info.season, episode_info.episode)
        .map(|fact| {
            metadata_records::episode_metadata_json(
                fact,
                episode_record
                    .as_ref()
                    .and_then(|record| record.overrides.as_ref()),
            )
        });
    let season_description = record
        .season_record(episode_info.season)
        .map(|season| season.overview.clone())
        .filter(|overview| !overview.is_empty());
    Some(TvEpisodePanelData {
        show: record.to_metadata_json(),
        episode,
        season_description,
    })
}

async fn tv_episode_overview(
    state: &AppState,
    root: &std::path::Path,
    relative: &std::path::Path,
) -> Option<String> {
    let path = root.join(relative);
    let episode = tv_episode_info(&root.to_path_buf(), &path)?;
    tv_episode_panel_data(state, &path, &episode)
        .and_then(|data| data.episode)
        .and_then(|details| {
            details
                .get("overview")
                .and_then(serde_json::Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_owned)
        })
}

pub(crate) async fn episode_info_panel(
    state: &AppState,
    root: &std::path::Path,
    relative: &std::path::Path,
) -> String {
    let path = root.join(relative);
    let Some(episode_info) = tv_episode_info(&root.to_path_buf(), &path) else {
        return String::new();
    };
    let Some(data) = tv_episode_panel_data(state, &path, &episode_info) else {
        return String::new();
    };
    let mut panel_metadata = data.show;
    if let Some(object) = panel_metadata.as_object_mut() {
        if let Some(description) = &data.season_description {
            object.insert(
                "mplex_season_description".to_owned(),
                serde_json::json!(description),
            );
        }
        if let Some(episode_metadata) = data.episode {
            object.insert("mplex_episode_metadata".to_owned(), episode_metadata);
        }
    }
    render_metadata_info_panel(&panel_metadata, Some(&episode_info))
}

pub(crate) fn render_sidecar_details(
    value: &serde_json::Value,
    hide_episode_fields: bool,
) -> String {
    let mut display_value = value.clone();
    if let Some(object) = display_value.as_object_mut() {
        object.remove("technical");
    }
    toml::Value::try_from(display_value)
        .ok()
        .and_then(|value| {
            value
                .as_table()
                .map(|table| render_toml_details(table, hide_episode_fields))
        })
        .unwrap_or_default()
}

pub(crate) fn render_toml_details(
    table: &toml::map::Map<String, toml::Value>,
    hide_episode_fields: bool,
) -> String {
    table
        .iter()
        .filter(|(key, _)| {
            !matches!(
                key.as_str(),
                "metadata_json" | "description" | "technical" | "path" | "media_path"
            ) && !(hide_episode_fields
                && matches!(
                    key.as_str(),
                    "season" | "episode" | "episode_end" | "episode_title"
                ))
        })
        .map(|(key, value)| {
            let rendered = match value {
                toml::Value::Table(table) => render_toml_details(table, hide_episode_fields),
                toml::Value::Array(values) => values
                    .iter()
                    .map(render_toml_value)
                    .collect::<Vec<_>>()
                    .join(", "),
                _ => render_toml_value(value),
            };
            format!(
                r#"<div class="metadata-detail"><strong>{}</strong><span>{}</span></div>"#,
                html(&key.replace('_', " ")),
                rendered
            )
        })
        .collect()
}

pub(crate) fn render_toml_value(value: &toml::Value) -> String {
    match value {
        toml::Value::String(value) => html(value),
        toml::Value::Integer(value) => value.to_string(),
        toml::Value::Float(value) => value.to_string(),
        toml::Value::Boolean(value) => value.to_string(),
        toml::Value::Datetime(value) => html(&value.to_string()),
        toml::Value::Array(_) | toml::Value::Table(_) => html(&value.to_string()),
    }
}

#[derive(Deserialize)]
pub(crate) struct ArtworkQuery {
    #[serde(alias = "v")]
    version: Option<i64>,
    /// Present on an opened item's own cover: serve the full-size cover
    /// instead of the small grid AVIF
    /// (@rules.harbinger.grid_artwork_small_avif).
    full: Option<String>,
}

/// Old artwork URL → canonical `/api/artwork/...` URL, preserving the query
/// string. A page or bookmark emitted before the route moved keeps working;
/// nothing new emits the `/web` form (`@rules.harbinger.media_id_format`).
async fn legacy_web_artwork_redirect(
    Path((id, kind)): Path<(String, String)>,
    RawQuery(query): RawQuery,
) -> Response {
    redirect_artwork(
        "/api/artwork/media",
        &format!("{}/{}", url_encode(&id), kind),
        query,
    )
}

/// Old episode-artwork URL → `/api/artwork/episode/<mid>`.
async fn legacy_web_episode_artwork_redirect(
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    redirect_artwork("/api/artwork/episode", &url_encode(&id), query)
}

fn redirect_artwork(prefix: &str, path: &str, query: Option<String>) -> Response {
    let suffix = query
        .filter(|query| !query.is_empty())
        .map(|query| format!("?{query}"))
        .unwrap_or_default();
    Redirect::permanent(&format!("{prefix}/{path}{suffix}")).into_response()
}

/// The single artwork route for every media kind (@rules.harbinger.media_artwork_ids).
/// `:id` is the item's 7-char MID (`@rules.harbinger.media_id_format`): a
/// video media id, a book id, or an audiobook item id, all addressed by
/// `short_id`. A full stable id is still resolved so a legacy link works. A
/// `?v=` version marks the URL immutable for long caching.
pub(crate) async fn web_media_artwork(
    State(state): State<AppState>,
    Path((id, kind)): Path<(String, String)>,
    Query(query): Query<ArtworkQuery>,
) -> Response {
    let versioned = query.version.is_some();
    let full = query.full.is_some();
    // The photo kind serves the image itself (original or a large generated
    // JPEG), not stored artwork, so it resolves before the filename switch.
    if kind == "photo" {
        return web_photo_original(&state, &id, versioned).await;
    }
    let filename = match kind.as_str() {
        "cover" => "cover.jpg",
        "banner" => "banner.jpg",
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // Video media ids resolve through the shared Plex artwork source, which
    // also covers show/season group sidecars. For image media this is the
    // `cover.jpg` thumbnail route: one small generated AVIF per photo, which
    // is what the web grid scrolls through. The click-through photo view uses
    // the `photo` kind above and streams the original instead. Resolve the
    // MID here and hand the internal id to the Plex artwork source, which is
    // keyed by it.
    if let Some(media) = media_for_nav_id(&state, &id) {
        // No-cache on the web surface: the frame-cover fallback and the
        // fetched poster share this URL, so a positive cache would keep
        // serving the generated frame grab after metadata lands. Versioned
        // URLs below still get their long cache.
        return crate::plex::api::plex_artwork_with_cache(
            &state,
            &media.id,
            filename,
            0,
            // Web covers are list-surface artwork: prefer the small AVIF
            // (@rules.harbinger.grid_artwork_small_avif). An opened item's
            // own cover asks for the full size (`?full=1`).
            filename == "cover.jpg" && !full,
        )
        .await;
    }
    if kind == "cover" {
        // Resolve against an already-built catalog first so an audiobook
        // cover never warms the (slow) ebook catalog, and vice versa; only a
        // cold pair falls back to the normal loaders
        // (@rules.harbinger.interactive_priority).
        if let Some(book) = crate::books::catalog::Catalog::cached(&state)
            .and_then(|catalog| catalog.find_id(&id).cloned())
        {
            return crate::books::api::book_cover_response(&state, &book, versioned, full).await;
        }
        if let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached(&state) {
            if let Some(item) = catalog.find_item(&id) {
                let source_index = catalog
                    .item_library(item)
                    .map(|library| library.source_index)
                    .unwrap_or_default();
                return audiobook_item_cover(&state, source_index, item, versioned, full).await;
            }
        }
        let book_catalog = crate::books::catalog::Catalog::load_async(&state).await;
        if let Some(book) = book_catalog.find_id(&id).cloned() {
            return crate::books::api::book_cover_response(&state, &book, versioned, full).await;
        }
        let audiobook_catalog = crate::audiobookshelf::catalog::Catalog::load_async(&state).await;
        if let Some(item) = audiobook_catalog.find_item(&id) {
            let source_index = audiobook_catalog
                .item_library(item)
                .map(|library| library.source_index)
                .unwrap_or_default();
            return audiobook_item_cover(&state, source_index, item, versioned, full).await;
        }
    }
    StatusCode::NOT_FOUND.into_response()
}

/// Photo original for the web client. Modern browsers (Chrome, Edge,
/// Safari, Firefox) decode every format an images library indexes natively,
/// so the web client always streams the original file straight from the
/// library folder — never a transcoded copy
/// (`@rules.immich.immich_no_second_copy`). Small generated AVIF
/// thumbnails exist only for grid/cover routes (web grid, Plex `cover.jpg`,
/// Immich thumbnails) — one format, one cache file per photo.
pub(crate) async fn web_photo_original(
    state: &AppState,
    id: &str,
    versioned: bool,
) -> Response {
    // The photo route is addressed by the item's 7-char MID
    // (@rules.harbinger.media_id_format); a legacy full id still resolves.
    let Some(media) = media_for_nav_id(state, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some((_, library)) = media_library(state, &media) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Photo originals only; a video in an `images` library streams through the
    // video route instead.
    if !crate::harbinger::images::is_image_library(&library.kind)
        || !crate::harbinger::images::is_image_item(&media.path)
    {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(bytes) = tokio::fs::read(&media.path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mime = crate::harbinger::images::image_media_type(&media.path)
        .map(|(_, mime)| mime)
        .unwrap_or("image/jpeg");
    image_response(mime, bytes, if versioned { 31_536_000 } else { 300 })
}

/// Render a photo EXIF value the way a caption would: `f/1.8`, `1/60 s`,
/// `35 mm`. Whole numbers drop the decimal; sub-second exposures use the
/// 1/N form.
fn photo_exif_label(value: f64, unit: &str, inverse: bool) -> String {
    if !value.is_finite() || value <= 0.0 {
        return String::new();
    }
    if inverse && value < 1.0 {
        return format!("1/{} {}", (1.0 / value).round(), unit);
    }
    if (value - value.round()).abs() < 0.05 {
        format!("{} {}", value.round(), unit)
    } else {
        format!("{:.1} {}", value, unit)
    }
}

/// Stable element id fragment for a label: "Focal length" → "focal-length".
fn slugify_label(label: &str) -> String {
    label
        .split_whitespace()
        .map(|word| word.to_lowercase())
        .collect::<Vec<_>>()
        .join("-")
}

/// Decimal degrees to a readable position: "13.7276° N, 100.5323° E".
fn photo_exif_coordinates(latitude: f64, longitude: f64) -> String {
    let latitude_hemisphere = if latitude < 0.0 { "S" } else { "N" };
    let longitude_hemisphere = if longitude < 0.0 { "W" } else { "E" };
    format!(
        "{:.4}° {latitude_hemisphere}, {:.4}° {longitude_hemisphere}",
        latitude.abs(),
        longitude.abs()
    )
}

/// The altitude in whole metres — shared by the photo panel and the
/// media-info modal so both surfaces report it the same way.
fn photo_altitude_label(meters: f64) -> String {
    format!("{} m", meters.round() as i64)
}

/// ExifTool's depth-of-field formatting: "0.04 m (0.23 - 0.27 m)", with the
/// width deciding the precision (three decimals below 2 cm) and a far limit
/// at or past infinity printing "inf".
fn photo_depth_of_field_label(near: f64, far: f64) -> String {
    if far.is_infinite() {
        return format!("inf ({near:.2} m - inf)");
    }
    let width = far - near;
    if width > 0.0 && width < 0.02 {
        format!("{width:.3} m ({near:.3} - {far:.3} m)")
    } else {
        format!("{width:.2} m ({near:.2} - {far:.2} m)")
    }
}

/// The single ordering implementation for an images library's items: the
/// same comparator the top-level grid sorts with, over the whole library
/// (path-deduped). Returns the sorted items and the batched EXIF index.
/// The grid, the photo view's prev/next, and the date timeline all share it,
/// so "the next item in the sorted results" can never disagree between them.
fn sort_image_media(
    media: &mut [Media],
    image_infos: &std::collections::HashMap<String, crate::harbinger::images::ImageInfo>,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
) {
    crate::harbinger::library_sort::sort_items(media, sort_mode, |item| {
        let info = image_infos.get(&item.id);
        let mut key = crate::harbinger::library_sort::LibrarySortKey::new(
            &item.title,
            None,
            info.map(|info| info.indexed_at).unwrap_or_default(),
            None,
            false,
        )
        .with_size(item.size);
        // A photo's "publication" is its EXIF taken date (full
        // timestamp, not a coarse year).
        if let Some(taken_at) = info.filter(|info| info.taken_at > 0) {
            key.published = taken_at.taken_at;
        }
        key
    });
}

fn sorted_image_library_media(
    state: &AppState,
    library: &ConfigLibrary,
    media_index: &[Media],
    sort_mode: crate::harbinger::library_sort::LibrarySort,
) -> (
    Vec<Media>,
    std::collections::HashMap<String, crate::harbinger::images::ImageInfo>,
) {
    let mut media: Vec<Media> = media_index
        .iter()
        .filter(|item| media_in_library(item, library))
        .cloned()
        .collect();
    let mut seen_paths = std::collections::HashSet::new();
    media.retain(|item| seen_paths.insert(item.path.clone()));
    let ids: Vec<String> = media.iter().map(|item| item.id.clone()).collect();
    let image_infos = crate::harbinger::images::image_info_batch(state, &ids);
    sort_image_media(&mut media, &image_infos, sort_mode);
    (media, image_infos)
}

/// The photo view's neighbors: the items directly before/after the current
/// one in the library's active grid sort order. Each neighbor's item href
/// (`/?id=…`) — the SPA link handler adds the library context
/// (@rules.harbinger.library_context_nav).
fn photo_view_neighbors(
    state: &AppState,
    library: &ConfigLibrary,
    media_index: &[Media],
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    current_id: &str,
) -> (Option<String>, Option<String>) {
    let (media, _) = sorted_image_library_media(state, library, media_index, sort_mode);
    let href = |item: &Media| {
        format!("/?id={}", crate::media_store::short_id(&item.id))
    };
    let position = media.iter().position(|item| item.id == current_id);
    let prev = position
        .and_then(|index| index.checked_sub(1))
        .and_then(|index| media.get(index))
        .map(&href);
    let next = position
        .and_then(|index| media.get(index + 1))
        .map(&href);
    (prev, next)
}

/// One entry per calendar month of material, newest first (the Published
/// grid order). Each carries the grid offset of the month's first item and
/// the month's item count — the count is what lets the client's scrubber draw
/// the month as a band proportional to how much material it holds (the
/// Immich-style timeline), with label/dot thinning done client-side.
fn image_timeline_points(
    media: &[Media],
    image_infos: &std::collections::HashMap<String, crate::harbinger::images::ImageInfo>,
) -> Option<serde_json::Value> {
    use chrono::Datelike;
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun",
        "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    // (year, month, first item index, count) — the grid is sorted newest-first,
    // so months are first encountered newest-first and counts accumulate in
    // order.
    let mut months: Vec<(i32, u32, usize, usize)> = Vec::new();
    for (index, item) in media.iter().enumerate() {
        let Some(taken_at) = image_infos
            .get(&item.id)
            .filter(|info| info.taken_at > 0)
            .map(|info| info.taken_at)
        else {
            continue;
        };
        let Some(date) = chrono::DateTime::from_timestamp(taken_at, 0) else {
            continue;
        };
        let (year, month) = (date.year(), date.month0());
        if let Some(last) = months.last_mut() {
            if last.0 == year && last.1 == month {
                last.3 += 1;
                continue;
            }
        }
        months.push((year, month, index, 1));
    }
    if months.len() < 2 {
        return None;
    }
    let points: Vec<serde_json::Value> = months
        .iter()
        .map(|(year, month, offset, count)| {
            serde_json::json!({
                "year": year,
                "month": month,
                "offset": offset,
                "count": count,
                "label": format!("{} {}", MONTHS[*month as usize], year),
            })
        })
        .collect();
    Some(serde_json::json!(points))
}

/// Photo detail page for `?id=` on `images` libraries: the full-size image,
/// an EXIF summary, prev/next navigation following the library's current
/// sort order, and — when the photo carries GPS EXIF — an embedded
/// Google map of where it was taken. Navigation chrome (sidebar, browser
/// back) belongs to the page shell: the view carries no back link of its
/// own.
async fn photo_view_page(
    state: &AppState,
    library_index: Option<usize>,
    media: &Media,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
) -> String {
    let info = state
        .db
        .lock()
        .ok()
        .and_then(|db| crate::harbinger::images::image_info_read(&db, media));
    let exif = info.as_ref().map(|info| &info.exif);
    let exif_str = |key: &str| -> Option<String> {
        exif.and_then(|exif| exif.get(key)).and_then(serde_json::Value::as_str).map(str::to_owned)
    };
    let exif_num = |key: &str| -> Option<f64> {
        exif.and_then(|exif| exif.get(key)).and_then(serde_json::Value::as_f64)
    };
    let mut rows: Vec<(&str, String)> = Vec::new();
    if let Some(info) = info.as_ref() {
        if info.taken_at > 0 {
            if let Some(date) = chrono::DateTime::from_timestamp(info.taken_at, 0) {
                rows.push(("Taken", date.format("%Y-%m-%d %H:%M").to_string()));
            }
        }
    }
    if let Some(value) = exif_str("camera") {
        rows.push(("Camera", value));
    }
    if let Some(value) = exif_str("lens") {
        rows.push(("Lens", value));
    }
    if let Some(value) = exif_num("aperture") {
        rows.push(("Aperture", format!("f/{value:.1}")));
    }
    if let Some(value) = exif_num("shutterSeconds") {
        let label = photo_exif_label(value, "s", true);
        if !label.is_empty() {
            rows.push(("Shutter", label));
        }
    }
    if let Some(value) = exif_num("iso") {
        if value > 0.0 {
            rows.push(("ISO", format!("{}", value.round())));
        }
    }
    if let Some(value) = exif_num("focalLengthMm") {
        rows.push(("Focal length", photo_exif_label(value, "mm", false)));
    }
    // The indexer stores the GPS position and altitude; the panel shows the
    // position on the embedded map but carried no numeric facts for it.
    if let (Some(latitude), Some(longitude)) = (exif_num("latitude"), exif_num("longitude")) {
        if latitude.abs() <= 90.0 && longitude.abs() <= 180.0 {
            rows.push(("Position", photo_exif_coordinates(latitude, longitude)));
            if let Some(altitude) = exif_num("altitudeMeters") {
                rows.push(("Altitude", photo_altitude_label(altitude)));
            }
        }
    }
    if let Some(info) = info.as_ref() {
        if info.width > 0 && info.height > 0 {
            rows.push(("Dimensions", format!("{} × {}", info.width, info.height)));
        }
    }
    rows.push(("File size", format_file_size(media.size)));
    if !media.container.is_empty() {
        rows.push(("Format", media.container.to_ascii_uppercase()));
    }

    let exif_rows = rows
        .iter()
        .map(|(label, value)| {
            format!(
                r#"<div class="photo-exif-row" id="photo-exif-{slug}"><dt>{label}</dt><dd>{value}</dd></div>"#,
                slug = slugify_label(label),
                label = html(label),
                value = html(value),
            )
        })
        .collect::<Vec<_>>()
        .join("");

    // Embedded Google map when the photo's EXIF carries a GPS position.
    let map_markup = match (exif_num("latitude"), exif_num("longitude")) {
        (Some(latitude), Some(longitude))
            if latitude.abs() <= 90.0 && longitude.abs() <= 180.0 =>
        {
            format!(
                r#"<div class="photo-map" id="photo-view-map"><div class="photo-map-title" id="photo-view-map-title">Taken here</div><iframe id="photo-view-map-frame" title="Photo location" loading="lazy" referrerpolicy="no-referrer-when-downgrade" src="https://www.google.com/maps?q={},{}&z=15&amp;output=embed"></iframe></div>"#,
                latitude, longitude
            )
        }
        _ => String::new(),
    };

    let mut chips: Vec<String> = rows
        .iter()
        .filter(|(label, _)| matches!(*label, "Taken" | "Dimensions" | "File size"))
        .take(3)
        .map(|(label, value)| {
            format!(
                r#"<span id="photo-chip-{}" class="meta-chip tabular-nums">{}</span>"#,
                slugify_label(label),
                html(value)
            )
        })
        .collect();
    // Every other media page carries an ID chip; on the photo view it ties
    // the item to its id-keyed storage so a file can be located on disk.
    // The chip shows the navigation id — the same 7-char id the URLs and
    // object directories use (the movie watch page's convention).
    chips.push(format!(
        r#"<span id="photo-id-chip" class="meta-chip tabular-nums">ID: {}</span>"#,
        html(&crate::media_store::short_id(&media.id))
    ));
    let chips = chips.join("");

    let info_url = web_info_url(&media.id);
    let photo_url = item_artwork_url(&media.id, "photo");
    let title = media.path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| media.title.clone());
    // Prev/next follow the grid's active sort order — the same items the
    // neighboring cards show (DRY with the grid through
    // sorted_image_library_media). The page URL carries the library
    // (`?library=N`) for the sidebar chrome; when it does not, resolve the
    // library from the item itself.
    let (prev_href, next_href) = match library_index
        .and_then(|index| {
            state
                .config
                .lock()
                .ok()
                .and_then(|config| config.libraries.get(index).cloned())
        })
        .or_else(|| media_library(state, media).map(|(_, library)| library))
    {
        Some(library) => {
            let media_index = media_snapshot(state);
            photo_view_neighbors(state, &library, &media_index, sort_mode, &media.id)
        }
        None => (None, None),
    };
    format!(
        r#"<section class="photo-view" id="photo-view" data-media-id="{media_id}">
  <header class="photo-view-header" id="photo-view-header">
    <div class="photo-view-heading">
      <h1 id="photo-view-title">{title}</h1>
      <div class="meta-badges-row">{chips}<button type="button" id="photo-view-info" class="photo-info-icon-btn" data-media-info data-info-url="{info_url}" aria-label="File information" title="File information">{info_icon}</button></div>
    </div>
  </header>
  <div class="photo-view-stage-row" id="photo-view-stage-row">
    {prev_button}
    <figure class="photo-view-stage" id="photo-view-stage">
      <img id="photo-view-photo" src="{photo_url}" alt="{title}" decoding="async">
    </figure>
    {next_button}
  </div>
  <div class="photo-view-details" id="photo-view-details">
    <dl class="photo-exif" id="photo-exif">{exif_rows}</dl>
    {map_markup}
  </div>
  <script>{photo_view_script}</script>
</section>"#,
        media_id = html(&media.id),
        title = html(&title),
        chips = chips,
        info_url = html(&info_url),
        info_icon = crate::harbinger::info_button_icon(14),
        photo_url = html(&photo_url),
        exif_rows = exif_rows,
        map_markup = map_markup,
        prev_button = photo_nav_button("prev", prev_href.as_deref()),
        next_button = photo_nav_button("next", next_href.as_deref()),
        photo_view_script = PHOTO_VIEW_SCRIPT,
    )
}

/// One flanking navigation arrow for the photo view stage. Absent (not just
/// disabled) at the ends of the sorted list, so the stage never leaves a
/// dead gap. The arrow is an ordinary id-only SPA link, never a bespoke
/// navigation path: the shared link handler keeps the library context on the
/// URL when the item is opened from a library grid
/// (@rules.harbinger.library_context_nav), so the sidebar never jumps to
/// Home while stepping through photos.
fn photo_nav_button(direction: &str, href: Option<&str>) -> String {
    const PREV: (&str, &str, char) = ("photo-view-prev", "Previous in this library", '‹');
    const NEXT: (&str, &str, char) = ("photo-view-next", "Next in this library", '›');
    let (id, aria, glyph) = match direction {
        "prev" => PREV,
        _ => NEXT,
    };
    let keys = if direction == "prev" { "← / &lt;" } else { "→ / &gt;" };
    href.map_or_else(String::new, |href| {
        format!(
            r#"<a class="photo-view-arrow" id="{id}" data-spa-link href="{href}" aria-label="{aria}" title="{aria} ({keys})">{glyph}</a>"#
        )
    })
}

/// Photo view behavior: ‹/› buttons, ←/→ and </> keys move to the
/// neighbors rendered into the page (the grid's sort order), and `f`
/// toggles fullscreen — the same convention as the video player. The
/// cleanup slot keeps one document-level keydown listener at a time
/// across in-page swaps.
const PHOTO_VIEW_SCRIPT: &str = r#"
(() => {
  window.__harbingerViewCleanup?.();
  const view = document.getElementById("photo-view");
  if (!view) {
    window.__harbingerViewCleanup = null;
    return;
  }
  const stage = document.getElementById("photo-view-stage");
  const prevLink = document.getElementById("photo-view-prev");
  const nextLink = document.getElementById("photo-view-next");
  // The arrows are ordinary id-only SPA links: their navigation runs through
  // the shared link handler, which keeps the library context on the URL
  // (@rules.harbinger.library_context_nav) so the nav chrome never jumps.
  // The arrow keys reuse the links' own click behavior — one implementation.
  const goto = (link) => link?.click();
  const toggleFullscreen = () => {
    if (document.fullscreenElement) document.exitFullscreen?.().catch(() => {});
    else stage?.requestFullscreen?.().catch(() => {});
  };
  const onKey = (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const target = event.target;
    if (target instanceof Element && target.closest("input, textarea, select, [contenteditable='true']")) return;
    if (event.key === "ArrowLeft" || event.key === "<") goto(prevLink);
    else if (event.key === "ArrowRight" || event.key === ">") goto(nextLink);
    else if (event.key.toLowerCase() === "f") {
      event.preventDefault();
      toggleFullscreen();
    }
  };
  document.addEventListener("keydown", onKey);
  window.__harbingerViewCleanup = () => {
    document.removeEventListener("keydown", onKey);
  };
})();
"#;

/// Stored cover for an audiobook item: sidecar cover first, then a cover
/// extracted from the embedded audio metadata. Missing covers spawn the
/// background extraction and 404 so the client falls back to a placeholder.
/// Shared by the web artwork route and the OPDS cover route.
pub(crate) async fn audiobook_item_cover(
    state: &AppState,
    library_index: usize,
    item: &crate::audiobookshelf::catalog::Item,
    versioned: bool,
    full: bool,
) -> Response {
    let sidecar = crate::audiobookshelf::catalog::item_sidecar_dir(state, library_index, item);
    let cover = item
        .cover_path
        .clone()
        .filter(|path| path.is_file())
        .or_else(|| crate::audiobookshelf::scanner::stored_cover(&sidecar));
    let Some(cover) = cover else {
        crate::audiobookshelf::catalog::spawn_embedded_cover_extraction(
            state.clone(),
            library_index,
            item.clone(),
        );
        return StatusCode::NOT_FOUND.into_response();
    };
    let cache_seconds = if versioned { 31_536_000 } else { 300 };
    // The thumbnail always lives in the item's managed sidecar directory, even
    // when the cover is a read-only folder cover in a media folder that config
    // mode must never write beside (@rules.harbinger.config_storage_read_only).
    // Generation is scheduled in the background and never blocks the request
    // (@rules.harbinger.grid_artwork_small_avif); an opened item's own cover
    // asks for the full size.
    let thumb_path = sidecar.join("thumbnail").join("cover.avif");
    let mut thumb_pending = false;
    if !full {
        if let Some(bytes) =
            crate::harbinger::cover_thumb::cached_cover_thumb_at(&cover, &thumb_path).await
        {
            return image_response("image/avif", bytes, cache_seconds);
        }
        // The thumbnail is pending at this same URL: the full-cover fallback
        // must not be pinned — a long or immutable cache would keep showing
        // the full cover long after the AVIF lands. Cap the fallback so the
        // next load picks up the thumbnail.
        thumb_pending = true;
    }
    match tokio::fs::read(&cover).await {
        Ok(bytes) => {
            let content_type = crate::audiobookshelf::catalog::image_content_type(&cover);
            let served_cache = if thumb_pending {
                cache_seconds.min(300)
            } else {
                cache_seconds
            };
            image_response(content_type, bytes, served_cache)
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

pub(crate) async fn web_episode_artwork(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Response {
    // Episode artwork is addressed by the item's 7-char MID
    // (@rules.harbinger.media_id_format); resolve it once and use the
    // internal id with the Plex artwork source, which is keyed by it.
    let Some(media) = media_for_nav_id(&state, &id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some((library_key, library)) = media_library(&state, &media) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(root) = library
        .folders
        .iter()
        .find(|folder| media.path.starts_with(folder))
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let sidecar_mode = state
        .config
        .lock()
        .is_ok_and(|config| config.metadata_storage == "media");
    if let Some(path) = tv_episode_artwork_path(&state, library_key, root, &media, sidecar_mode) {
        if let Ok(bytes) = tokio::fs::read(path).await {
            return image_response("image/jpeg", bytes, 300);
        }
    }
    plex_artwork(&state, &media.id, "cover.jpg").await
}

pub(crate) async fn web_info(State(s): State<AppState>, Query(query): Query<WebPath>) -> Response {
    let Some(id) = query
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let book_catalog = crate::books::catalog::Catalog::load_async(&s).await;
    if let Some(book) = book_catalog.find_id(id).cloned() {
        let files = book_catalog
            .editions_of(&book)
            .iter()
            .map(|edition| {
                serde_json::json!({
                    "Format": edition.format,
                    "Path": edition.path.to_string_lossy(),
                    "Relative": edition.rel_path,
                    "Size": edition.size,
                })
            })
            .collect::<Vec<_>>();
        return Json(serde_json::json!({
            "Title": book.title,
            "Author": book.author,
            "Library": book.library_name,
            "Files": files,
        }))
        .into_response();
    }
    if let Some((item, ..)) = audiobook_item_for_id(&s, id).await {
        let mut info = serde_json::json!({
            "Path": item.path.to_string_lossy(),
            "Relative": item.rel_path,
            "Title": item.title,
            "Author": item.author,
        });
        info["Files"] = serde_json::Value::Array(
            item.audio_files
                .iter()
                .map(|file| {
                    serde_json::json!({
                        "Path": file.path.to_string_lossy(),
                        "Relative": file.rel_path,
                        "Title": file.title,
                    })
                })
                .collect(),
        );
        if let Some(first) = item.audio_files.first() {
            if let Some(mut summary) =
                crate::harbinger::audio_technical_summary(&first.path).await
            {
                if let Some(object) = summary.as_object_mut() {
                    object.insert("File".to_owned(), serde_json::json!(first.rel_path));
                }
                info["Technical"] = summary;
            }
        }
        if info.get("Technical").is_none() {
            if let Some(sidecar) = read_sidecar_info(
                item.path
                    .parent()
                    .unwrap_or(std::path::Path::new(".")),
            )
            .await
            {
                if let Some(technical) = sidecar.get("technical") {
                    info["Technical"] = technical_summary(technical);
                }
            }
        }
        return Json(info).into_response();
    }
    let Some(address) = video_media_address(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(media) = media_for_nav_id(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let relative = address.relative;
    let path = media.path.clone();
    let library = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(address.library).cloned());
    let mut info = serde_json::json!({
        "Path": path.to_string_lossy(),
        "Relative": relative.to_string_lossy(),
    });
    if library
        .as_ref()
        .is_some_and(|library| library.kind == "images")
        && crate::harbinger::images::image_media_type(&path).is_some()
    {
        // Photo file info: dimensions, taken date, EXIF camera/exposure
        // data, and the GPS location — no ffprobe involved.
        let media = Some(media.clone());
        info["Title"] = serde_json::json!(path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| relative.to_string_lossy().into_owned()));
        info["Files"] = serde_json::json!([{
            "Path": path.to_string_lossy(),
            "Size": media.as_ref().map(|media| media.size),
            "Format": media.as_ref().map(|media| media.container.clone()),
        }]);
        if let Some(media) = media.as_ref() {
            if let Some(image_info) = s
                .db
                .lock()
                .ok()
                .and_then(|db| crate::harbinger::images::image_info_read(&db, media))
            {
                let exif = &image_info.exif;
                let exif_str = |key: &str| -> Option<String> {
                    exif.get(key).and_then(serde_json::Value::as_str).map(str::to_owned)
                };
                let exif_num = |key: &str| -> Option<f64> {
                    exif.get(key).and_then(serde_json::Value::as_f64)
                };
                let mut photo = serde_json::Map::new();
                if image_info.width > 0 && image_info.height > 0 {
                    photo.insert(
                        "Dimensions".to_owned(),
                        serde_json::json!(format!(
                            "{} × {}",
                            image_info.width, image_info.height
                        )),
                    );
                }
                if image_info.taken_at > 0 {
                    if let Some(taken) =
                        chrono::DateTime::from_timestamp(image_info.taken_at, 0)
                    {
                        photo.insert(
                            "Taken".to_owned(),
                            serde_json::json!(taken.format("%Y-%m-%d %H:%M").to_string()),
                        );
                    }
                }
                if let Some(value) = exif_str("camera") {
                    photo.insert("Camera".to_owned(), serde_json::json!(value));
                }
                if let Some(value) = exif_str("lens") {
                    photo.insert("Lens".to_owned(), serde_json::json!(value));
                }
                if let Some(value) = exif_num("aperture") {
                    photo.insert("Aperture".to_owned(), serde_json::json!(format!("f/{value:.1}")));
                }
                if let Some(value) = exif_num("shutterSeconds") {
                    photo.insert(
                        "Shutter".to_owned(),
                        serde_json::json!(photo_exif_label(value, "s", true)),
                    );
                }
                if let Some(value) = exif_num("iso").filter(|value| *value > 0.0) {
                    photo.insert("ISO".to_owned(), serde_json::json!(value.round()));
                }
                if let Some(value) = exif_num("focalLengthMm") {
                    photo.insert(
                        "Focal length".to_owned(),
                        serde_json::json!(photo_exif_label(value, "mm", false)),
                    );
                }
                // The complete photo record: every fact the indexer captures
                // is reported here, with the same words ExifTool uses.
                let insert_photo_str = |photo: &mut serde_json::Map<String, serde_json::Value>,
                                        label: &str,
                                        key: &str| {
                    if let Some(value) = exif_str(key) {
                        photo.insert(label.to_owned(), serde_json::json!(value));
                    }
                };
                insert_photo_str(&mut photo, "Software", "software");
                insert_photo_str(&mut photo, "Orientation", "orientation");
                insert_photo_str(&mut photo, "Exposure program", "exposureProgram");
                insert_photo_str(&mut photo, "Exposure mode", "exposureMode");
                insert_photo_str(&mut photo, "Metering", "meteringMode");
                insert_photo_str(&mut photo, "White balance", "whiteBalance");
                insert_photo_str(&mut photo, "Flash", "flash");
                insert_photo_str(&mut photo, "Scene type", "sceneType");
                insert_photo_str(&mut photo, "Sensing method", "sensingMethod");
                insert_photo_str(&mut photo, "Custom rendered", "customRendered");
                insert_photo_str(&mut photo, "Contrast", "contrast");
                insert_photo_str(&mut photo, "Saturation", "saturation");
                insert_photo_str(&mut photo, "Sharpness", "sharpness");
                insert_photo_str(&mut photo, "Subject distance range", "subjectDistanceRange");
                insert_photo_str(&mut photo, "Color space", "colorSpace");
                if let Some(value) = exif_num("subjectDistanceMeters") {
                    photo.insert(
                        "Subject distance".to_owned(),
                        serde_json::json!(format!("{value} m")),
                    );
                }
                if let Some(value) = exif_num("digitalZoomRatio") {
                    photo.insert(
                        "Digital zoom".to_owned(),
                        serde_json::json!(format!("{value}")),
                    );
                }
                if let Some(value) = exif_num("exposureBiasEv") {
                    photo.insert(
                        "Exposure compensation".to_owned(),
                        serde_json::json!(format!("{value} EV")),
                    );
                }
                if let Some(value) = exif_num("focalLength35mmMm") {
                    photo.insert(
                        "35mm equivalent".to_owned(),
                        serde_json::json!(photo_exif_label(value, "mm", false)),
                    );
                    if let Some(fov) =
                        crate::harbinger::images::photo_field_of_view_degrees(value)
                    {
                        photo.insert(
                            "Field of view".to_owned(),
                            serde_json::json!(format!("{fov:.1}°")),
                        );
                    }
                }
                // The derived photo facts ExifTool computes, with the same
                // formulas (verified against its output on a Pixel photo):
                // the circle of confusion and hyperfocal distance from the
                // 35mm factor, the depth-of-field limits from the subject
                // distance, and the ISO-100 light value.
                let derived = exif_num("focalLengthMm")
                    .zip(exif_num("focalLength35mmMm"))
                    .and_then(|(focal, focal35)| {
                        crate::harbinger::images::photo_scale_factor_35efl(focal, focal35)
                            .map(|scale| (focal, scale))
                    });
                if let Some((focal, scale)) = derived {
                    let coc = crate::harbinger::images::photo_circle_of_confusion_mm(scale);
                    photo.insert(
                        "Circle of confusion".to_owned(),
                        serde_json::json!(format!("{coc:.3} mm")),
                    );
                    if let Some(aperture) = exif_num("aperture") {
                        let hyperfocal =
                            crate::harbinger::images::photo_hyperfocal_metres(focal, aperture, coc);
                        photo.insert(
                            "Hyperfocal distance".to_owned(),
                            serde_json::json!(format!("{hyperfocal:.2} m")),
                        );
                        if let Some(distance) = exif_num("subjectDistanceMeters") {
                            if let Some((near, far)) = crate::harbinger::images::
                                photo_depth_of_field_metres(focal, aperture, coc, distance)
                            {
                                photo.insert(
                                    "Depth of field".to_owned(),
                                    serde_json::json!(photo_depth_of_field_label(near, far)),
                                );
                            }
                        }
                    }
                }
                if let (Some(aperture), Some(shutter), Some(iso)) = (
                    exif_num("aperture"),
                    exif_num("shutterSeconds"),
                    exif_num("iso"),
                ) {
                    if let Some(light_value) =
                        crate::harbinger::images::photo_light_value(aperture, shutter, iso)
                    {
                        photo.insert(
                            "Light value".to_owned(),
                            serde_json::json!(format!("{light_value:.1}")),
                        );
                    }
                }
                if let Some(direction) = exif_num("gpsImgDirection") {
                    let reference = exif_str("gpsImgDirectionRef")
                        .map(|reference| format!(" ({reference})"))
                        .unwrap_or_default();
                    photo.insert(
                        "GPS direction".to_owned(),
                        serde_json::json!(format!("{direction}°{reference}")),
                    );
                }
                if !photo.is_empty() {
                    info["Photo"] = serde_json::Value::Object(photo);
                }
                let location = match (exif_num("latitude"), exif_num("longitude")) {
                    (Some(latitude), Some(longitude))
                        if latitude.abs() <= 90.0 && longitude.abs() <= 180.0 =>
                    {
                        Some((latitude, longitude))
                    }
                    _ => None,
                };
                if let Some((latitude, longitude)) = location {
                    // The position reads like the photo panel's, not as raw
                    // floats; the stored altitude joins it.
                    let mut place = serde_json::Map::new();
                    place.insert(
                        "Position".to_owned(),
                        serde_json::json!(photo_exif_coordinates(latitude, longitude)),
                    );
                    if let Some(altitude) = exif_num("altitudeMeters") {
                        place.insert(
                            "Altitude".to_owned(),
                            serde_json::json!(photo_altitude_label(altitude)),
                        );
                    }
                    info["Location"] = serde_json::Value::Object(place);
                }
            }
        }
    } else if path.is_file() {
        let media = Some(media.clone());
        info["Files"] = serde_json::json!([{
            "Path": path.to_string_lossy(),
            "Size": media.as_ref().map(|media| media.size),
            "Container": media.as_ref().map(|media| media.container.clone()),
        }]);
        if let Some(media) = media.as_ref() {
            if let Some(technical) = media_info_for(&s, media).await {
                info["Technical"] = technical_summary(&technical);
            }
        }
    } else {
        info["Directory"] = serde_json::json!(path.to_string_lossy());
    }
    let directory = if path.is_dir() {
        path
    } else {
        path.parent()
            .unwrap_or(std::path::Path::new("."))
            .to_path_buf()
    };
    if info.get("Technical").is_none() {
        if let Some(sidecar) = read_sidecar_info(&directory).await {
            if let Some(technical) = sidecar.get("technical") {
                info["Technical"] = technical_summary(technical);
            }
        }
    }
    Json(info).into_response()
}

/// Uniform artwork URL for any media item
/// (`@rules.harbinger.media_artwork_ids`,
/// `@rules.harbinger.media_id_format`): video media ids, book ids, and
/// audiobook item ids all resolve through `/api/artwork/media/<mid>/<kind>`,
/// and every emitted URL carries the item's 7-char MID, never the internal
/// `<library>-<sequence>` id or an `li_…` audiobook id. `short_id` is
/// idempotent, so a book id (already a MID) passes through unchanged.
pub(crate) fn item_artwork_url(id: &str, kind: &str) -> String {
    format!(
        "/api/artwork/media/{}/{}",
        url_encode(&crate::media_store::short_id(id)),
        kind
    )
}

/// Episode thumbnail URL, addressed by the episode's 7-char MID
/// (`@rules.harbinger.media_id_format`).
pub(crate) fn episode_artwork_url(id: &str) -> String {
    format!(
        "/api/artwork/episode/{}",
        url_encode(&crate::media_store::short_id(id))
    )
}

/// The only builder for web playback URLs. A stream addresses its media item
/// by the same 7-char navigation id as `/?id=` and artwork, never by a
/// library/path query (@rules.harbinger.media_artwork_ids).
pub(crate) fn web_stream_url(id: &str) -> String {
    format!(
        "/web/stream?id={}",
        url_encode(&crate::media_store::short_id(id))
    )
}

/// Stream URL for one track of a multi-file item (audiobooks).
pub(crate) fn web_stream_url_for_track(id: &str, track: usize) -> String {
    format!("{}&track={track}", web_stream_url(id))
}

/// Stream-info dialog URL, addressed by the same item id as playback.
pub(crate) fn web_info_url(id: &str) -> String {
    format!(
        "/web/info?id={}",
        url_encode(&crate::media_store::short_id(id))
    )
}

pub(crate) fn item_artwork_url_with_version(id: &str, kind: &str, version: Option<i64>) -> String {
    match version {
        Some(version) => {
            format!(
                "/api/artwork/media/{}/{}?v={version}",
                url_encode(&crate::media_store::short_id(id)),
                kind
            )
        }
        None => item_artwork_url(id, kind),
    }
}

/// Cover URL for an item's own opened surface (item page, show hero, book
/// overview, audiobook detail). These request the full-size cover; the grid,
/// shelf, and search use the plain URL and get the small AVIF thumbnail
/// (`@rules.harbinger.grid_artwork_small_avif`). One opened item loads one
/// full cover, not a grid full of them.
pub(crate) fn item_cover_full_url(id: &str) -> String {
    with_full_query(&item_artwork_url(id, "cover"))
}

pub(crate) fn item_cover_full_url_with_version(id: &str, version: Option<i64>) -> String {
    with_full_query(&item_artwork_url_with_version(id, "cover", version))
}

/// Add `full=1` to an artwork URL, keeping any existing query string.
pub(crate) fn with_full_query(url: &str) -> String {
    if url.contains('?') {
        format!("{url}&full=1")
    } else {
        format!("{url}?full=1")
    }
}

pub(crate) fn web_client_item(
    name: &str,
    stream_id: Option<&str>,
    mime: &str,
    subtitles: &[SubtitleTrack],
    audio_tracks: &[AudioTrack],
    artwork: Option<String>,
    selected_audio_stream_id: Option<u64>,
    selected_subtitle_stream_id: Option<u64>,
    bilingual_enabled: bool,
    bilingual_stream_id: u64,
    audio_language_primary: &str,
    audio_language_secondary: Option<&str>,
    language_primary: &str,
    language_secondary: &str,
    marker_json: &str,
    skip_intro_mode: &str,
    skip_credits_mode: &str,
) -> String {
    // A stream always addresses the media item by id; a file that the
    // inventory has not indexed yet cannot be streamed
    // (@rules.harbinger.media_artwork_ids).
    let Some(stream_id) = stream_id else {
        return format!(
            r#"<article>
  <div class="details">
    <h2>{}</h2>
    <p class="note">This file is still being indexed. Reload in a moment.</p>
  </div>
</article>"#,
            html(name)
        );
    };
    let item_id = crate::media_store::short_id(stream_id);
    let stream_url = web_stream_url(stream_id);
    if mime.starts_with("audio/") {
        return format!(
            r#"<article>
  <div class="player-stage"><audio controls preload="auto" data-item-id="{}" src="{}">Your browser does not support HTML audio. <a href="{}">Open the stream</a>.</audio></div>
  <div class="details">
    <h2>{}</h2>
    <div class="play-actions"><a href="{}">Open stream</a></div>
  </div>
</article>"#,
            html(&item_id),
            html(&stream_url),
            html(&stream_url),
            html(name),
            html(&stream_url),
        );
    }
    let tracks = subtitles
        .iter()
        .map(|track| {
            format!(
                "<track kind=\"subtitles\" label=\"{}\" src=\"{}\" />",
                html(&track.label),
                html(&track.url)
            )
        })
        .collect::<String>();
    let selected_audio_stream_id = selected_audio_stream_id.unwrap_or_default();
    let selected_subtitle_stream_id = selected_subtitle_stream_id.unwrap_or_default();
    let preferred_audio_stream_id = [Some(audio_language_primary), audio_language_secondary]
        .into_iter()
        .flatten()
        .find_map(|language| {
            audio_tracks
                .iter()
                .find(|track| track.language == language)
                .map(|track| track.stream_id)
        });
    let effective_audio_stream_id = if selected_audio_stream_id != 0 {
        selected_audio_stream_id
    } else {
        preferred_audio_stream_id
            .or_else(|| audio_tracks.first().map(|track| track.stream_id))
            .unwrap_or_default()
    };
    let audio_options = audio_tracks
        .iter()
        .map(|track| {
            format!(
                r#"<option value="{}" data-stream-id="{}" data-track-index="{}" data-language="{}"{}>{}</option>"#,
                track.index,
                track.stream_id,
                track.index,
                html(&track.language),
                if track.stream_id == effective_audio_stream_id {
                    " selected"
                } else {
                    ""
                },
                html(&track.label)
            )
        })
        .collect::<String>();
    let audio_selector = if audio_tracks.is_empty() {
        r#"<span class="audio-note">No embedded audio tracks detected.</span>"#.to_owned()
    } else {
        format!(
            r#"<label class="audio-picker">Voice <select id="audio-switcher" class="compact-select audio-select" data-selected-stream-id="{}" aria-label="Voice track"><option value="-1" data-stream-id="0" data-track-index="-1"{}>Default</option>{}</select></label><span class="audio-note" role="status" aria-live="polite"></span>"#,
            effective_audio_stream_id,
            if effective_audio_stream_id == 0 {
                " selected"
            } else {
                ""
            },
            audio_options
        )
    };
    let subtitle_options = subtitles
        .iter()
        .enumerate()
        .map(|(index, track)| {
            format!(
                r#"<option value="{}" data-language="{}" data-generating-bilingual="{}" data-stream-id="{}" data-bilingual="{}"{} data-pending-bilingual="{}">{}</option>"#,
                index,
                html(track.language.as_deref().unwrap_or("und")),
                track.generating,
                track.stream_id,
                track.bilingual,
                if track.stream_id == selected_subtitle_stream_id {
                    " selected"
                } else {
                    ""
                },
                track.pending_bilingual,
                html(&track.label)
            )
        })
        .collect::<String>();
    let subtitle_picker = if subtitles.is_empty() {
        r#"<span class="subtitle-note">No external or embedded subtitles detected.</span>"#
            .to_owned()
    } else {
        format!(
            r#"<label class="subtitle-picker">Subtitles <select id="subtitle-switcher" class="compact-select subtitle-select" data-selected-stream-id="{}" data-bilingual-stream-id="{}" aria-label="Subtitle track switcher"><option value="-1" data-stream-id="0"{}>Off</option>{}</select></label><span class="subtitle-note sr-only" role="status" aria-live="polite">External subtitle selection syncs with Plex clients.</span>"#,
            selected_subtitle_stream_id,
            bilingual_stream_id,
            if selected_subtitle_stream_id == 0 {
                " selected"
            } else {
                ""
            },
            subtitle_options
        )
    };
    let subtitle_search_button =
        r#"<button type="button" class="ctrl-btn subtitle-search-button" id="subtitle-search-button" aria-label="Search subtitles online" title="Search subtitles online">Search</button>"#;
    let track_selectors = format!(
        "{}{}{}",
        audio_selector, subtitle_picker, subtitle_search_button
    );
    let subtitle_search_dialog = format!(
        r#"<dialog class="subtitle-search-dialog" id="subtitle-search-dialog" aria-labelledby="subtitle-search-dialog-heading"><button class="subtitle-search-dialog-close" type="button" aria-label="Close subtitle search" title="Close">×</button><h2 id="subtitle-search-dialog-heading">Search subtitles</h2><div class="subtitle-search-row"><label>Language <select class="subtitle-search-language-select" aria-label="Subtitle search language">{}</select></label><button type="button" class="ctrl-btn subtitle-search-go">Search</button></div><p class="subtitle-search-status" role="status" aria-live="polite"></p><div class="subtitle-search-results"></div></dialog>"#,
        translation_language_options(language_primary)
    );
    let translation_controls = if bilingual_enabled {
        format!(
            r#"<div class="subtitle-translation"><label>From <select class="translation-first">{}</select></label><label>To <select id="translate-lang-select" class="translation-second">{}</select></label><button type="button" class="translate-prepare ctrl-btn" aria-label="Generate bilingual subtitle" title="Generate bilingual subtitle">Translate</button><span class="translation-source-label sr-only" role="status" aria-live="polite"></span><div class="translation-strip" role="status" aria-live="polite"><span>Translating…</span><div class="progress-mini-track"><div class="progress-mini-fill" data-translation-fill></div></div><span class="translation-progress-label">0%</span></div><progress class="translation-progress sr-only" max="100" value="0" hidden aria-label="Bilingual subtitle generation progress"></progress><span class="translation-status" role="status" aria-live="polite"></span></div>"#,
            translation_language_options(language_primary),
            translation_language_options(language_secondary)
        )
    } else {
        String::new()
    };
    let poster = artwork
        .map(|url| format!(r#" poster="{}""#, html(&url)))
        .unwrap_or_default();
    format!(
        r##"<article class="theatre-card">
  <section class="player-card" id="player-card" aria-label="Video player">
    <div class="player-stage" id="player-stage">
      <video preload="auto" playsinline data-item-id="{}" data-skip-markers="{}" data-skip-intro-mode="{}" data-skip-credits-mode="{}"{} src="{}" type="{}">
      {}
      Your browser does not support HTML video. <a href="{}">Open the stream</a>.
      </video>
      <div class="skip-controls" role="group" aria-label="Skip controls"><button type="button" class="skip-intro-button" data-skip-kind="intro" title="Skip to two seconds before the intro ends" aria-label="Skip intro" hidden>Skip Intro</button><button type="button" class="skip-credits-button" data-skip-kind="credits" title="Skip to two seconds before the credits end" aria-label="Skip credits" hidden>Skip Credits</button></div>
    </div>
    <div class="player-controls">
      <div class="seek-row"><input type="range" id="seek-bar" class="seek-slider" min="0" max="1000" value="0" aria-label="Seek timeline"></div>
      <div class="controls-bar">
        <div class="controls-left">
          <button type="button" id="btn-play-pause" class="ctrl-btn primary" data-player-control="play-pause" aria-pressed="false" aria-label="Play" title="Play / Pause"><span id="play-btn-text">Play</span></button>
          <button type="button" class="ctrl-btn" data-player-control="back-10" title="Back 10 seconds">-10s</button>
          <button type="button" class="ctrl-btn" data-player-control="forward-10" title="Forward 10 seconds">+10s</button>
          <div class="volume-group"><button type="button" id="btn-mute" class="ctrl-btn" data-player-control="mute" aria-pressed="false" aria-label="Mute or unmute" title="Mute / Unmute">🔊</button><input type="range" id="volume-slider" class="volume-slider" min="0" max="100" value="100" aria-label="Volume"></div>
          <span id="time-readout" class="time-readout tabular-nums">00:00 / 00:00</span>
        </div>
        <div class="controls-right">
          {}
          <button type="button" id="btn-player-theater" class="ctrl-btn" data-theater-toggle="true" aria-pressed="false" title="Theatrical view (T)" aria-label="Theatrical view (T)"><svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><rect x="2" y="6" width="20" height="12" rx="2"/></svg></button>
          <button type="button" id="btn-fullscreen" class="ctrl-btn" data-fullscreen="true" aria-label="Toggle fullscreen" title="Fullscreen">⛶</button>
        </div>
      </div>
      {}
      {}
    </div>
  </section>
  <a class="sr-only" href="{}">Open stream</a>
</article>"##,
        html(&item_id),
        html(marker_json),
        html(skip_intro_mode),
        html(skip_credits_mode),
        poster,
        html(&stream_url),
        mime,
        tracks,
        html(&stream_url),
        track_selectors,
        translation_controls,
        subtitle_search_dialog,
        html(&stream_url)
    )
}

/// The fixed 639-1 language table shared by the HTML option builders and the
/// settings JSON data layer.
pub(crate) const TRANSLATION_LANGUAGES: &[(&str, &str)] = &[
    ("ar", "Arabic"),
    ("zh", "Chinese"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("nl", "Dutch"),
    ("en", "English"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("de", "German"),
    ("el", "Greek"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("no", "Norwegian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("es", "Spanish"),
    ("sv", "Swedish"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
];

pub(crate) fn translation_language_options(selected: &str) -> String {
    TRANSLATION_LANGUAGES
    .iter()
    .map(|(code, name)| {
        format!(
            "<option value=\"{code}\" {}>{name}</option>",
            if *code == selected { "selected" } else { "" }
        )
    })
    .collect()
}

pub(crate) fn app_shell_style() -> String {
    let mut style = format!(
        r#"<style>:root {{ color-scheme: dark; }}
html {{ -webkit-text-size-adjust: 100%; text-size-adjust: 100%; }}
body {{ margin: 0; background: #111827; color: #f9fafb; }}
a, button, summary, select {{ touch-action: manipulation; }}
img, video {{ max-width: 100%; }}
.app-shell {{ display: grid; grid-template-columns: 240px minmax(0, 1fr); min-height: 100vh; transition: grid-template-columns .2s ease; }}
.app-shell.sidebar-collapsed {{ grid-template-columns: 68px minmax(0, 1fr); }}
.sidebar {{ position: sticky; top: 0; height: 100vh; box-sizing: border-box; padding: 1.25rem .9rem; border-right: 1px solid #263244; background: #0d1421; }}
.sidebar-brand {{ display: block; padding: .5rem .7rem 1.5rem; color: #f9fafb; font-size: 1.25rem; font-weight: 700; text-decoration: none; letter-spacing: .02em; }}
.sidebar-top {{ display: flex; align-items: center; justify-content: space-between; gap: .4rem; padding-bottom: 1rem; }}
.sidebar-top .sidebar-brand {{ padding-bottom: 0; }}
.sidebar-toggle {{ display: grid; place-items: center; width: 2rem; height: 2rem; border: 0; border-radius: .4rem; color: #cbd5e1; background: transparent; cursor: pointer; font-size: 1.15rem; }}
.sidebar-toggle:hover {{ background: #17243a; color: #fff; }}
.sidebar-label {{ padding: 0 .7rem .45rem; color: #6b7280; font-size: .7rem; font-weight: 700; letter-spacing: .1em; text-transform: uppercase; }}
.sidebar-nav {{ display: grid; gap: .25rem; }}
.sidebar-link {{ display: flex; align-items: center; gap: .7rem; padding: .65rem .7rem; border-radius: .5rem; color: #cbd5e1; text-decoration: none; }}
.sidebar-link:hover {{ background: #17243a; color: #fff; }}
.sidebar-link.active {{ background: #1d4ed8; color: #fff; }}
.sidebar-icon {{ width: 1.3rem; text-align: center; font-size: 1.1rem; }}
.sidebar-library {{ overflow-wrap: anywhere; }}
.sidebar-collapsed .sidebar-top {{ justify-content: center; }}
.sidebar-collapsed .sidebar-brand, .sidebar-collapsed .sidebar-label, .sidebar-collapsed .sidebar-link {{ font-size: 0; }}
.sidebar-collapsed .sidebar-toggle {{ transform: rotate(180deg); }}
.sidebar-collapsed .sidebar-link {{ justify-content: center; padding-left: 0; padding-right: 0; }}
.sidebar-collapsed .sidebar-icon {{ font-size: 1.1rem; }}
.sidebar-settings-group {{ margin: 0; }}
.sidebar-settings-group > summary {{ list-style: none; cursor: pointer; }}
.sidebar-settings-group > summary::-webkit-details-marker {{ display: none; }}
.sidebar-settings-group > summary::marker {{ content: ""; }}
.sidebar-collapsed .sidebar-settings-group[open] .sidebar-subnav {{ display: none; }}
.sidebar-collapsed .sidebar-chevron {{ display: none; }}
main {{ min-width: 0; max-width: 1100px; width: 100%; box-sizing: border-box; margin: 0 auto; padding: 2rem 1rem; }}
@media (max-width: 700px) {{ .app-shell {{ display: block; }} .sidebar {{ position: static; height: auto; padding: .7rem; border-right: 0; border-bottom: 1px solid #263244; }} .sidebar-top {{ justify-content: flex-start; padding-bottom: .35rem; }} .sidebar-brand {{ padding: .35rem .55rem; }} .sidebar-toggle {{ display: none; }} .sidebar-label {{ display: none; }} .sidebar-collapsed .sidebar-top {{ justify-content: flex-start; }} .sidebar-collapsed .sidebar-brand {{ font-size: 1.25rem; }} .sidebar-collapsed .sidebar-link {{ justify-content: flex-start; padding-left: .7rem; padding-right: .7rem; font-size: 1rem; }} .sidebar-collapsed .sidebar-icon {{ font-size: 1.1rem; }} .sidebar-nav {{ display: flex; flex-wrap: wrap; gap: .35rem; padding-bottom: .2rem; }} .sidebar-link {{ min-height: 2.75rem; white-space: nowrap; }} main {{ padding: 1rem .9rem max(2rem, calc(1.25rem + env(safe-area-inset-bottom, 0px))); }} }} {}
"#,
        SIDEBAR_MOBILE_CSS
    );
    style.push_str(crate::harbinger::cross_reference::style());
    style.push_str("</style>");
    style.push_str(&universal_ui_style());
    style.push_str(&format!("<style>{SPA_UI_CSS}</style>"));
    style
}

pub(crate) fn app_shell_script() -> &'static str {
    r##"<script>
if (!window.__mplexShellBound) {
  window.__mplexShellBound = true;
  const shellState = { drawer: false };
  const isTyping = target => target instanceof Element && !!target.closest("input, textarea, select, [contenteditable='true']");
  const shell = () => window.document.querySelector(".app-shell");
  const setTheater = active => {
    const root = shell();
    if (!root || !root.querySelector(".player-card, video, audio")) return;
    root.classList.toggle("theater-mode", active);
    window.document.body.classList.toggle("theatre-mode", active);
    window.document.querySelectorAll("article").forEach(article => {
      article.classList.toggle("theatre-card", active && !!article.querySelector(".player-card"));
    });
    window.document.querySelectorAll("[data-theater-toggle], .theatre-button").forEach(button => {
      button.setAttribute("aria-pressed", String(active));
      const label = button.querySelector(".theater-label");
      if (label) label.textContent = active ? "Exit Theater" : button.id === "btn-topbar-theater" ? "Theatrical" : "Theater";
    });
    const badge = window.document.querySelector("#stage-mode-badge");
    if (badge) badge.textContent = active ? "Theatrical View" : "Standard View";
  };
  const setDrawer = open => {
    shellState.drawer = open;
    shell()?.classList.toggle("mobile-drawer-open", open);
    window.document.querySelector("#mobile-drawer-backdrop")?.classList.toggle("is-open", open);
    window.document.querySelector("#mobile-menu-btn")?.setAttribute("aria-expanded", String(open));
  };
  const setCollapsed = collapsed => {
    const root = shell();
    if (!root) return;
    root.classList.toggle("sidebar-collapsed", collapsed);
    try { window.localStorage.setItem("mplex-sidebar-collapsed", collapsed ? "true" : "false"); } catch (_) {}
    window.document.querySelectorAll(".sidebar-toggle, [data-sidebar-collapse]").forEach(button => button.setAttribute("aria-expanded", String(!collapsed)));
  };
  const initShell = () => {
    const root = shell();
    if (!root) return;
    let collapsed = false;
    try { collapsed = window.localStorage.getItem("mplex-sidebar-collapsed") === "true"; } catch (_) {}
    root.classList.toggle("sidebar-collapsed", collapsed);
    window.document.querySelectorAll(".sidebar-toggle, [data-sidebar-collapse]").forEach(button => button.setAttribute("aria-expanded", String(!collapsed)));
    setDrawer(false);
    const active = root.classList.contains("theater-mode");
    window.document.querySelectorAll("[data-theater-toggle], .theatre-button").forEach(button => button.setAttribute("aria-pressed", String(active)));
  };
  window.__mplexShellInit = initShell;
  window.__mplexSetTheater = setTheater;
  window.__mplexToggleTheater = () => setTheater(!shell()?.classList.contains("theater-mode"));
  window.document.addEventListener("click", event => {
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
      const card = event.target.closest("[data-fullscreen]").closest(".player-card") || window.document.querySelector(".player-card");
      // Mobile: the <video> element itself must enter fullscreen so the OS
      // rotates to the video's orientation (a container can't). iOS uses
      // webkitEnterFullscreen; other touch devices use requestFullscreen with
      // a temporary `controls` attribute for playback controls.
      const video = card?.querySelector("video");
      if (window.document.fullscreenElement || video?.webkitDisplayingFullscreen) {
        if (video?.webkitExitFullscreen) video.webkitExitFullscreen();
        else window.document.exitFullscreen?.();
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
      return;
    }
    if (event.target.closest?.("[data-toggle-match]")) {
      event.preventDefault();
      const button = event.target.closest("[data-toggle-match]");
      const drawer = window.document.querySelector(button.dataset.toggleMatch);
      if (drawer) {
        const open = drawer.classList.toggle("is-open");
        button.setAttribute("aria-expanded", String(open));
        if (open) drawer.querySelector("input")?.focus();
      }
    }
  });
  // Leaving fullscreen: drop the temporary `controls` added for Android
  // video-fullscreen so the custom control bar returns.
  window.document.addEventListener("fullscreenchange", () => {
    window.document
      .querySelectorAll(".player-card video[data-hb-controls]")
      .forEach((video) => {
        video.removeAttribute("data-hb-controls");
        video.removeAttribute("controls");
      });
  });
  window.document.addEventListener("keydown", event => {
    if (event.key === "Escape") {
      setDrawer(false);
      return;
    }
    if (isTyping(event.target) || event.metaKey || event.ctrlKey || event.altKey) return;
    if (String(event.key).toLowerCase() === "t") {
      event.preventDefault();
      window.__mplexToggleTheater();
    }
  });
  initShell();
}
</script>"##
}

pub(crate) fn sidebar_nav_for(
    state: &AppState,
    relative: &std::path::Path,
    selected_library: Option<usize>,
) -> String {
    let library_links = sidebar_library_links(state, selected_library);
    sidebar_nav_with_library_links(
        selected_library.is_none() && relative.as_os_str().is_empty(),
        false,
        &library_links,
    )
}

pub(crate) fn sidebar_library_links(state: &AppState, selected_library: Option<usize>) -> String {
    state
        .config
        .lock()
        .ok()
        .map(|config| {
            config
                .libraries
                .iter()
                .enumerate()
                .filter(|(_, library)| library.enabled)
                .map(|(index, library)| {
                    format!(
                        "<a class=\"sidebar-link sidebar-library {}\" data-spa-link href=\"/?library={}\"><span class=\"sidebar-icon\">{}</span><span>{}</span></a>",
                        if selected_library == Some(index) {
                            "active"
                        } else {
                            ""
                        },
                        index,
                        library_kind_glyph(&library.kind),
                        html(&library.name)
                    )
                })
                .collect::<String>()
        })
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) fn sidebar_nav_with_settings(settings_active: bool) -> String {
    sidebar_nav_with_library_links(!settings_active, settings_active, "")
}

pub(crate) fn sidebar_nav_with_library_links(
    home_active: bool,
    settings_active: bool,
    library_links: &str,
) -> String {
    sidebar_nav_markup(home_active, settings_active, library_links, None)
}

fn sidebar_nav_markup(
    home_active: bool,
    settings_active: bool,
    library_links: &str,
    settings_tab: Option<&str>,
) -> String {
    let settings_tab = settings_tab.unwrap_or("general");
    let version = env!("CARGO_PKG_VERSION");
    let commit = env!("HARBINGER_GIT_COMMIT");
    let settings_group = format!(
        r#"<details class="sidebar-settings-group"{}>
  <summary class="sidebar-link sidebar-settings {}" id="sidebar-settings-summary" aria-label="Settings" title="Settings"><span class="sidebar-icon" id="sidebar-settings-icon">{SIDEBAR_SETTINGS_ICON}</span><span class="sidebar-settings-label" id="sidebar-settings-label">Settings</span><span class="sidebar-chevron" id="sidebar-settings-chevron" aria-hidden="true">{SIDEBAR_CHEVRON_ICON}</span></summary>
  <div class="sidebar-subnav">
    <a class="sidebar-sublink{}" href="/settings">General</a>
    <a class="sidebar-sublink{}" href="/settings?tab=dashboard">Dashboard</a>
    <a class="sidebar-sublink{}" href="/settings?tab=users">Users</a>
    <a class="sidebar-sublink{}" href="/settings?tab=integrations">Integrations</a>
    <a class="sidebar-sublink{}" href="/settings?tab=logs">Logs</a>
  </div>
</details>"#,
        if settings_active { " open" } else { "" },
        if settings_active { "active" } else { "" },
        if settings_tab == "general" {
            " active"
        } else {
            ""
        },
        if settings_tab == "dashboard" {
            " active"
        } else {
            ""
        },
        if settings_tab == "users" {
            " active"
        } else {
            ""
        },
        if settings_tab == "integrations" {
            " active"
        } else {
            ""
        },
        if settings_tab == "logs" {
            " active"
        } else {
            ""
        },
    );
    let markup = format!(
        r#"<aside class="sidebar">
  <div class="sidebar-top">
    <a class="sidebar-brand" data-spa-link href="/">harbinger</a>
    <button class="sidebar-mobile-toggle" type="button" aria-label="Open navigation" aria-expanded="false" aria-controls="app-sidebar-panel" title="Open navigation"></button>
    <button class="sidebar-toggle" type="button" aria-label="Collapse sidebar" aria-expanded="true" title="Collapse sidebar">‹</button>
  </div>
  <div class="sidebar-panel" id="app-sidebar-panel">
    <div class="sidebar-scroll" id="sidebar-scroll">
      <div class="sidebar-label" id="sidebar-browse-label">Browse</div>
      <nav class="sidebar-nav" id="sidebar-main-nav" aria-label="Main navigation">
        <a class="sidebar-link {}" id="sidebar-home-link" data-spa-link href="/"><span class="sidebar-icon" id="sidebar-home-icon">{SIDEBAR_HOME_ICON}</span><span>Home</span></a>
        {}
        {}
      </nav>
    </div>
    <div class="sidebar-footer" id="sidebar-footer">
      <div class="sidebar-footer-row">
        <form method="post" action="/auth/logout" id="sidebar-signout-form"><button type="submit" class="sidebar-link sidebar-signout" id="sidebar-signout-button"><span class="sidebar-icon" id="sidebar-signout-icon">{SIDEBAR_SIGNOUT_ICON}</span><span>Sign out</span></button></form>
        <a class="sidebar-discord" id="sidebar-discord-link" href="{SIDEBAR_DISCORD_URL}" target="_blank" rel="noopener noreferrer" aria-label="Join the Harbinger Discord" title="Join the Harbinger Discord"><span class="sidebar-icon" id="sidebar-discord-icon">{SIDEBAR_DISCORD_ICON}</span></a>
      </div>
      <div class="sidebar-version" id="sidebar-version">Harbinger v{version} · <span class="sidebar-version-commit" id="sidebar-version-commit">{commit}</span><span class="sidebar-version-compact" aria-hidden="true">v{version}</span></div>
    </div>
  </div>
</aside>{script}"#,
        if home_active && !settings_active {
            "active"
        } else {
            ""
        },
        library_links,
        settings_group,
        script = SIDEBAR_MOBILE_SCRIPT,
    );
    markup
}

pub(crate) fn global_topbar_markup() -> String {
    global_topbar_for(false)
}

pub(crate) fn global_topbar_for(show_theater: bool) -> String {
    let theater_button = if show_theater {
        r##"<button type="button" id="btn-topbar-theater" class="btn-pill" data-theater-toggle="true" aria-pressed="false" title="Theatrical view (T)"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><rect x="2" y="5" width="20" height="14" rx="2"/><path d="M7 5v14M17 5v14"/></svg><span class="theater-label">Theatrical</span><span class="kbd-hint">T</span></button>"##
    } else {
        ""
    };
    format!(
        r##"<header class="global-topbar" aria-label="Global navigation">
  <div class="topbar-left">
    <button type="button" id="sidebar-collapse-desktop" class="icon-btn sidebar-toggle" aria-label="Collapse sidebar" aria-expanded="true" title="Collapse sidebar"><svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><line x1="3" y1="6" x2="21" y2="6"/><line x1="3" y1="12" x2="21" y2="12"/><line x1="3" y1="18" x2="21" y2="18"/></svg></button>
    <button type="button" id="mobile-menu-btn" class="icon-btn" aria-label="Open navigation" aria-expanded="false" aria-controls="app-sidebar-panel" title="Open navigation"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h16"/></svg></button>
    <a class="brand-link" data-spa-link href="/" aria-label="harbinger home"><img src="/favicon.ico" alt="" class="brand-logo" width="24" height="24"><span>harbinger</span></a>
  </div>
  <form class="global-topbar-form" id="global-media-search-form" role="search" action="/" method="get">
    <div class="search-input-wrap">
      <svg class="search-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><circle cx="11" cy="11" r="7"/><path d="m20 20-4-4"/></svg>
      <input id="global-media-search" name="search" type="search" value="" placeholder="Search movies, shows, books…" aria-label="Search all media" autocomplete="off">
      <button type="button" id="global-search-clear" class="search-clear-btn" aria-label="Clear search" title="Clear search">×</button>
      <div id="global-media-search-results" role="status" aria-live="polite" hidden></div>
    </div>
  </form>
  <div class="topbar-right">{theater_button}</div>
</header><div id="mobile-drawer-backdrop" class="mobile-drawer-backdrop" aria-hidden="true"></div>"##
    ) + r##"<script>
if (!window.__mplexGlobalSearchBound) {
  window.__mplexGlobalSearchBound = true;
  let searchTimer;
  let searchRequest = 0;
  const hideResults = () => {
    const results = document.querySelector("#global-media-search-results");
    if (!results) return;
    results.hidden = true;
    results.replaceChildren();
    document.querySelector("#global-media-search")?.setAttribute("aria-expanded", "false");
  };
  document.addEventListener("input", event => {
    const input = event.target.closest?.("#global-media-search");
    if (!input) return;
    const results = document.querySelector("#global-media-search-results");
    if (!results) return;
    const query = input.value.trim();
    document.querySelector("#global-search-clear")?.classList.toggle("is-visible", query.length > 0);
    clearTimeout(searchTimer);
    if (!query) { hideResults(); return; }
    searchTimer = setTimeout(async () => {
      const request = ++searchRequest;
      results.hidden = false;
      results.textContent = "Searching…";
      input.setAttribute("aria-expanded", "true");
      try {
        const response = await fetch(`/web/search?query=${encodeURIComponent(query)}`, { cache: "no-store" });
        if (!response.ok) throw new Error("Search failed.");
        const markup = await response.text();
        if (request !== searchRequest) return;
        results.innerHTML = markup || '<p class="note">No matching media found.</p>';
      } catch (_) {
        if (request === searchRequest) results.textContent = "Search failed. Try again.";
      }
    }, 180);
  });
  document.addEventListener("click", event => {
    if (event.target.closest?.("#global-search-clear")) {
      const input = document.querySelector("#global-media-search");
      if (input) { input.value = ""; input.focus(); }
      document.querySelector("#global-search-clear")?.classList.remove("is-visible");
      hideResults();
      return;
    }
    if (!event.target.closest?.("#global-media-search-form")) hideResults();
  });
  document.addEventListener("focusout", event => {
    if (event.target.closest?.("#global-media-search-form")) return;
    hideResults();
  });
  document.addEventListener("keydown", event => {
    if (event.key === "Escape") hideResults();
  });
}
</script>"##
}

pub(crate) fn breadcrumb_nav(
    relative: &std::path::Path,
    query: &WebPath,
    selected_relative: Option<&std::path::Path>,
    library_kind: Option<&str>,
) -> String {
    if relative.as_os_str().is_empty() && query.season.is_none() && selected_relative.is_none() {
        return String::new();
    }
    let mut prefix = String::new();
    if let Some(library) = query.library {
        prefix.push_str(&format!("library={library}&"));
    }
    if let Some(folder) = query.folder {
        prefix.push_str(&format!("folder={folder}&"));
    }
    let href = |path: &std::path::Path, extra: &str| {
        format!(
            "/?{}path={}{}",
            prefix,
            url_encode(&path.to_string_lossy()),
            extra
        )
    };
    let mut crumbs = Vec::new();
    let mut current = PathBuf::new();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            continue;
        };
        current.push(name);
        crumbs.push((name.to_string_lossy().into_owned(), href(&current, "")));
    }

    if library_kind == Some("tv") {
        let season_from_episode = selected_relative.and_then(|selected| {
            selected
                .components()
                .filter_map(|component| component.as_os_str().to_str())
                .find_map(parse_tv_season_directory)
                .or_else(|| {
                    selected
                        .file_stem()
                        .and_then(|stem| stem.to_str())
                        .and_then(|stem| tv_episode_marker(stem))
                        .and_then(|(season, _, _)| season)
                })
        });
        let season = query.season.or(season_from_episode);
        let directory_is_season = relative
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(parse_tv_season_directory)
            .is_some();
        if let (Some(season), false) = (season, directory_is_season) {
            crumbs.push((
                format!("Season {season:02}"),
                href(relative, &format!("&season={season}")),
            ));
        }
    }

    let mut nav = String::from(r#"<nav class="breadcrumb" aria-label="Breadcrumb">"#);
    for (index, (label, link)) in crumbs.iter().enumerate() {
        if index > 0 {
            nav.push_str(r#"<span class="breadcrumb-separator">/</span>"#);
        }
        nav.push_str(&format!(
            r#"<a data-spa-link href="{}">{}</a>"#,
            link,
            html(label)
        ));
    }
    nav.push_str("</nav>");
    nav
}

fn metadata_text(metadata: Option<&serde_json::Value>, keys: &[&str]) -> Option<String> {
    for key in keys {
        let Some(value) = metadata.and_then(|item| item.get(*key)) else {
            continue;
        };
        if let Some(text) = value.as_str().filter(|text| !text.trim().is_empty()) {
            return Some(text.to_owned());
        }
        if let Some(values) = value.as_array() {
            let joined = values
                .iter()
                .filter_map(|entry| {
                    entry
                        .as_str()
                        .or_else(|| entry.get("name")?.as_str())
                        .map(str::to_owned)
                })
                .collect::<Vec<_>>()
                .join(", ");
            if !joined.is_empty() {
                return Some(joined);
            }
        }
    }
    None
}

#[derive(Default)]
struct TrackSummary {
    display: String,
    full: String,
    detail: String,
}

struct WatchDetail {
    title: String,
    year: String,
    runtime: String,
    resolution: String,
    codec: String,
    genres: String,
    audio: String,
    subtitles: String,
    subtitles_full: String,
    episode: Option<String>,
    rating: Option<String>,
}

fn metadata_year(metadata: Option<&serde_json::Value>) -> Option<u32> {
    for key in ["year", "release_date", "first_air_date"] {
        let Some(value) = metadata.and_then(|metadata| metadata.get(key)) else {
            continue;
        };
        if let Some(year) = value.as_str().and_then(release_year) {
            return Some(year);
        }
        if let Some(year) = value.as_u64().and_then(|year| u32::try_from(year).ok()) {
            return Some(year);
        }
    }
    None
}

fn metadata_rating(metadata: Option<&serde_json::Value>) -> Option<String> {
    for key in [
        "vote_average",
        "rating",
        "audienceRating",
        "audience_rating",
    ] {
        let Some(value) = metadata.and_then(|metadata| metadata.get(key)) else {
            continue;
        };
        let Some(rating) = value
            .as_f64()
            .or_else(|| value.as_str().and_then(|value| value.parse::<f64>().ok()))
        else {
            continue;
        };
        if rating.is_finite() && rating > 0.0 {
            return Some(format!("{rating:.1}"));
        }
    }
    None
}

fn runtime_minutes_label(minutes: u64) -> String {
    let hours = minutes / 60;
    let minutes = minutes % 60;
    match (hours, minutes) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h {minutes}m"),
    }
}

fn detail_runtime(
    metadata: Option<&serde_json::Value>,
    info: Option<&serde_json::Value>,
) -> String {
    if let Some(duration) = info
        .and_then(technical_duration_ms)
        .filter(|value| *value > 0)
    {
        return runtime_minutes_label((duration / 60_000) as u64);
    }
    if let Some(duration) = metadata
        .and_then(|metadata| metadata.get("mplex_duration"))
        .and_then(serde_json::Value::as_i64)
        .filter(|value| *value > 0)
    {
        return runtime_minutes_label((duration / 60_000) as u64);
    }
    for key in ["runtime", "Runtime"] {
        let Some(value) = metadata.and_then(|metadata| metadata.get(key)) else {
            continue;
        };
        if let Some(minutes) = value.as_i64().filter(|value| *value > 0) {
            return runtime_minutes_label(minutes as u64);
        }
        if let Some(text) = value
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            if let Ok(minutes) = text.parse::<i64>() {
                if minutes > 0 {
                    return runtime_minutes_label(minutes as u64);
                }
            }
            return text.to_owned();
        }
    }
    "—".to_owned()
}

fn video_track(info: Option<&serde_json::Value>) -> Option<&serde_json::Value> {
    info.and_then(|info| {
        technical_tracks(info)
            .iter()
            .find(|track| technical_text(track, "@type") == Some("Video"))
    })
}

fn detail_resolution(
    metadata: Option<&serde_json::Value>,
    info: Option<&serde_json::Value>,
) -> String {
    let Some(track) = video_track(info) else {
        return metadata_text(metadata, &["resolution", "Resolution", "video_resolution"])
            .unwrap_or_else(|| "—".to_owned());
    };
    let height = technical_text(track, "Height")
        .and_then(|value| value.parse::<u64>().ok())
        .unwrap_or_default();
    match height {
        0 => metadata_text(metadata, &["resolution", "Resolution", "video_resolution"])
            .unwrap_or_else(|| "—".to_owned()),
        1..=480 => "480p".to_owned(),
        481..=576 => "576p".to_owned(),
        577..=720 => "720p".to_owned(),
        721..=1080 => "1080p".to_owned(),
        _ => "4K".to_owned(),
    }
}

fn detail_codec(metadata: Option<&serde_json::Value>, info: Option<&serde_json::Value>) -> String {
    let Some(track) = video_track(info) else {
        return metadata_text(metadata, &["video_codec", "VideoCodec", "codec"])
            .unwrap_or_else(|| "—".to_owned());
    };
    let Some(value) = technical_text(track, "Format").or_else(|| technical_text(track, "CodecID"))
    else {
        return metadata_text(metadata, &["video_codec", "VideoCodec", "codec"])
            .unwrap_or_else(|| "—".to_owned());
    };
    match value.to_ascii_lowercase().as_str() {
        "avc" | "h.264" | "h264" => "H.264".to_owned(),
        "hevc" | "h.265" | "h265" => "H.265".to_owned(),
        "av1" => "AV1".to_owned(),
        "vp9" => "VP9".to_owned(),
        "mpeg4" => "MPEG-4".to_owned(),
        "vc-1" => "VC-1".to_owned(),
        _ => value.to_ascii_uppercase(),
    }
}

fn display_language_code(code: &str) -> String {
    let code = code.trim();
    if code.is_empty() || code.eq_ignore_ascii_case("und") {
        return "??".to_owned();
    }
    let code = code.split('-').next().unwrap_or(code);
    // Media UIs commonly label Japanese as JP even though its ISO 639-1 code is ja.
    if code.eq_ignore_ascii_case("ja") {
        "JP".to_owned()
    } else {
        code.to_ascii_uppercase()
    }
}

fn audio_track_detail(track: &AudioTrack) -> String {
    track
        .label
        .rsplit_once(" (")
        .and_then(|(_, detail)| detail.strip_suffix(')'))
        .map(str::trim)
        .filter(|detail| !detail.is_empty())
        .unwrap_or(&track.label)
        .to_owned()
}

fn audio_track_summary(
    tracks: &[AudioTrack],
    primary: &str,
    secondary: Option<&str>,
) -> TrackSummary {
    let primary = display_language_code(primary);
    let secondary = secondary.map(display_language_code);
    let mut ordered = tracks.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|track| {
        let code = display_language_code(&track.language);
        if code == primary {
            0
        } else if secondary.as_deref() == Some(code.as_str()) {
            1
        } else {
            2
        }
    });
    let mut groups = Vec::<(String, Vec<String>)>::new();
    for track in ordered {
        let detail = audio_track_detail(track);
        let code = display_language_code(&track.language);
        if let Some((_, languages)) = groups.iter_mut().find(|(existing, _)| existing == &detail) {
            if !languages.contains(&code) {
                languages.push(code);
            }
        } else {
            groups.push((detail, vec![code]));
        }
    }
    let display = groups
        .iter()
        .map(|(detail, languages)| {
            if detail.is_empty() {
                languages.join("/")
            } else {
                format!("{} {}", languages.join("/"), detail)
            }
        })
        .collect::<Vec<_>>()
        .join(" / ");
    TrackSummary {
        full: display.clone(),
        display,
        detail: groups
            .first()
            .map(|(detail, _)| detail.clone())
            .unwrap_or_default(),
    }
}

fn subtitle_track_summary(
    tracks: &[SubtitleTrack],
    primary: &str,
    secondary: &str,
) -> TrackSummary {
    let primary = display_language_code(primary);
    let secondary = display_language_code(secondary);
    let mut codes = Vec::new();
    for track in tracks {
        let code = if track.bilingual || track.pending_bilingual || track.generating {
            if primary == "??" || secondary == "??" {
                "BIL".to_owned()
            } else {
                format!("{secondary}+{primary}")
            }
        } else {
            display_language_code(track.language.as_deref().unwrap_or("und"))
        };
        if !codes.contains(&code) {
            codes.push(code);
        }
    }
    codes.sort_by_key(|code| {
        if code == &primary {
            0
        } else if code == &secondary {
            1
        } else if code.contains('+') {
            2
        } else {
            3
        }
    });
    let full = codes.join(",");
    let display = if codes.len() > 4 {
        format!("{},...", codes[..4].join(","))
    } else {
        full.clone()
    };
    TrackSummary {
        display,
        full,
        detail: String::new(),
    }
}

fn genres_from_metadata(metadata: Option<&serde_json::Value>) -> std::collections::HashSet<String> {
    metadata_text(metadata, &["genres", "Genre"])
        .map(|value| {
            value
                .split(',')
                .map(|genre| genre.trim().to_ascii_lowercase())
                .filter(|genre| !genre.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

fn tv_next_episode_title(media: &Media, metadata: Option<&serde_json::Value>) -> String {
    metadata
        .and_then(|metadata| metadata.get("mplex_episode_metadata"))
        .and_then(|metadata| metadata.get("name"))
        .and_then(serde_json::Value::as_str)
        .and_then(meaningful_episode_title)
        .or_else(|| {
            metadata_text(metadata, &["mplex_episode_title"])
                .and_then(|title| meaningful_episode_title(&title))
        })
        .or_else(|| {
            metadata_text(metadata, &["title", "name"])
                .and_then(|title| meaningful_episode_title(&title))
        })
        .or_else(|| {
            let display = tv_episode_display_name(&media.title);
            meaningful_episode_title(&display).or_else(|| meaningful_episode_title(&media.title))
        })
        .unwrap_or_else(|| media.title.clone())
}

fn up_next_item(media: &Media, href: &str, title: &str, sub: &str) -> String {
    format!(
        r#"<a id="up-next-item-{}" class="up-next-item" role="listitem" data-spa-link href="{}"><span class="up-next-thumb"><img src="{}" alt="" loading="lazy"></span><span class="up-next-info"><span id="up-next-title-{}" class="up-next-title">{}</span><span id="up-next-sub-{}" class="up-next-sub tabular-nums">{}</span></span></a>"#,
        html(&media.id),
        html(href),
        html(&media_cover_url(&media.id)),
        html(&media.id),
        html(title),
        html(&media.id),
        html(sub)
    )
}

fn meaningful_episode_title(title: &str) -> Option<String> {
    let title = title.trim();
    if title.is_empty() {
        return None;
    }
    let tokens = title
        .to_ascii_lowercase()
        .split(|character: char| !character.is_ascii_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>();
    const PLACEHOLDERS: [&str; 24] = [
        "1080p", "720p", "2160p", "480p", "4k", "x264", "x265", "h264", "h265", "hevc", "avc",
        "web", "webrip", "webdl", "bluray", "brrip", "hdtv", "remux", "aac", "ac3", "eac3", "dts",
        "proper", "repack",
    ];
    if tokens.is_empty()
        || tokens.iter().all(|token| {
            PLACEHOLDERS.contains(&token.as_str())
                || token.chars().all(|character| character.is_ascii_digit())
        })
    {
        return None;
    }
    Some(title.to_owned())
}

fn watch_detail(
    kind: &str,
    root: &std::path::PathBuf,
    media: &Media,
    metadata: Option<&serde_json::Value>,
    info: Option<&serde_json::Value>,
    audio: &TrackSummary,
    subtitles: &TrackSummary,
) -> WatchDetail {
    let (title, episode) = if kind == "tv" {
        let show = tv_show_title(root, &media.path);
        let episode = tv_episode_info(root, &media.path);
        let episode_title = metadata
            .and_then(|metadata| metadata.get("mplex_episode_metadata"))
            .and_then(|metadata| metadata.get("name"))
            .and_then(serde_json::Value::as_str)
            .and_then(meaningful_episode_title)
            .or_else(|| {
                metadata_text(metadata, &["mplex_episode_title"])
                    .and_then(|title| meaningful_episode_title(&title))
            })
            .or_else(|| {
                episode
                    .as_ref()
                    .and_then(|episode| episode.episode_title.as_deref())
                    .and_then(meaningful_episode_title)
            });
        let label = episode.as_ref().map(|episode| {
            match episode.episode_end.filter(|end| *end > episode.episode) {
                Some(end) => format!(
                    "EP: S{:02}E{:02}-E{:02}",
                    episode.season, episode.episode, end
                ),
                None => format!("EP: S{:02}E{:02}", episode.season, episode.episode),
            }
        });
        let title = match (episode_title, episode.as_ref()) {
            (Some(title), _) => title,
            (None, Some(episode)) => {
                format!("{show} S{:02}E{:02}", episode.season, episode.episode)
            }
            (None, None) => show,
        };
        (title, label)
    } else {
        (
            metadata_text(metadata, &["title", "name"]).unwrap_or_else(|| media.title.clone()),
            None,
        )
    };
    let year = metadata_year(metadata)
        .or_else(|| title_year(&title))
        .or_else(|| title_year(&media.title))
        .map(|year| year.to_string())
        .unwrap_or_else(|| "—".to_owned());
    let audio_detail = audio.detail.clone();
    let audio = if audio.display.is_empty() {
        metadata_text(metadata, &["audio", "Audio", "audio_codec"])
            .unwrap_or_else(|| "—".to_owned())
    } else {
        audio.display.clone()
    };
    let video_codec = detail_codec(metadata, info);
    let codec = match (video_codec.as_str(), audio_detail.as_str()) {
        ("—", "") => "—".to_owned(),
        ("—", audio) => audio.to_owned(),
        (video, "") => video.to_owned(),
        (video, audio) => format!("{video} • {audio}"),
    };
    let subtitles_display = if subtitles.display.is_empty() {
        metadata_text(metadata, &["subtitles", "Subtitles"]).unwrap_or_else(|| "—".to_owned())
    } else {
        subtitles.display.clone()
    };
    let subtitles_full = if subtitles.full.is_empty() {
        subtitles_display.clone()
    } else {
        subtitles.full.clone()
    };
    WatchDetail {
        title,
        year,
        runtime: detail_runtime(metadata, info),
        resolution: detail_resolution(metadata, info),
        codec,
        genres: metadata_text(metadata, &["genres", "Genre"])
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "—".to_owned()),
        audio,
        subtitles: subtitles_display,
        subtitles_full,
        episode,
        rating: metadata_rating(metadata),
    }
}

fn watch_rail_markup(
    media_index: &[Media],
    section_metadata: &HashMap<String, serde_json::Value>,
    library_config: Option<&ConfigLibrary>,
    selected: Option<&Media>,
    artwork: Option<&str>,
    detail: &WatchDetail,
) -> String {
    let Some(library) = library_config else {
        return String::new();
    };
    let poster = if let Some(url) = artwork {
        format!(
            r#"<img src="{}" alt="{} poster" loading="lazy">"#,
            html(url),
            html(&detail.title)
        )
    } else {
        format!(
            r#"<div class="poster-thumb-placeholder" aria-hidden="true">{}</div>"#,
            html(&detail.title.chars().next().unwrap_or('H').to_string())
        )
    };
    let selected_root = selected.and_then(|media| {
        library
            .folders
            .iter()
            .find(|root| media.path.starts_with(*root))
    });
    let selected_show = selected_root
        .and_then(|root| selected.and_then(|media| media.path.strip_prefix(root).ok()))
        .and_then(|relative| relative.components().next())
        .and_then(|component| component.as_os_str().to_str())
        .map(str::to_owned);
    let mut up_next = String::new();
    let mut count = 0usize;
    if library.kind == "tv" {
        let current_end = selected_root
            .zip(selected)
            .and_then(|(root, media)| tv_episode_info(root, &media.path))
            .map(|episode| {
                (
                    episode.season,
                    episode.episode_end.unwrap_or(episode.episode),
                )
            });
        let mut seen_episodes = std::collections::HashSet::new();
        let mut candidates = Vec::new();
        for media in media_index {
            if !media_in_library(media, library) {
                continue;
            }
            if selected.is_some_and(|selected| selected.id == media.id) {
                continue;
            }
            let Some(root) = library
                .folders
                .iter()
                .find(|root| media.path.starts_with(*root))
            else {
                continue;
            };
            if selected_root.is_some_and(|selected_root| selected_root != root) {
                continue;
            }
            let Ok(relative) = media.path.strip_prefix(root) else {
                continue;
            };
            let media_show = relative
                .components()
                .next()
                .and_then(|component| component.as_os_str().to_str());
            if let Some(show) = selected_show.as_deref() {
                if media_show != Some(show) {
                    continue;
                }
            }
            let Some(info) = tv_episode_info(root, &media.path) else {
                continue;
            };
            if !seen_episodes.insert((info.season, info.episode)) {
                continue;
            }
            candidates.push((media, info));
        }
        candidates.sort_by_key(|(_, info)| (info.season, info.episode));
        for (media, info) in candidates {
            if let Some((season, episode)) = current_end {
                if (info.season, info.episode) <= (season, episode) {
                    continue;
                }
            }
            let item_metadata = section_metadata.get(&media.id);
            let title = tv_next_episode_title(media, item_metadata);
            let sub = match info.episode_end.filter(|end| *end > info.episode) {
                Some(end) => format!("S{:02}E{:02}-E{:02}", info.season, info.episode, end),
                None => format!("S{:02}E{:02}", info.season, info.episode),
            };
            let href = format!(
                "/?id={}",
                url_encode(&crate::media_store::short_id(&media.id))
            );
            up_next.push_str(&up_next_item(media, &href, &title, &sub));
            count += 1;
            if count == 4 {
                break;
            }
        }
    } else {
        let selected_genres =
            genres_from_metadata(selected.and_then(|media| section_metadata.get(&media.id)));
        let mut candidates = Vec::new();
        let mut seen_titles = std::collections::HashSet::new();
        for media in media_index {
            if !media_in_library(media, library) {
                continue;
            }
            if selected.is_some_and(|selected| selected.id == media.id) {
                continue;
            }
            let item_metadata = section_metadata.get(&media.id);
            let title = metadata_text(item_metadata, &["title", "name"])
                .unwrap_or_else(|| media.title.clone());
            let score = genres_from_metadata(item_metadata)
                .intersection(&selected_genres)
                .count();
            let year = metadata_year(item_metadata)
                .or_else(|| title_year(&title))
                .or_else(|| title_year(&media.title));
            let title_key = format!("{}:{}", title.to_lowercase(), year.unwrap_or_default());
            if !seen_titles.insert(title_key) {
                continue;
            }
            candidates.push((score, title.to_lowercase(), media, title, year));
        }
        candidates.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));
        for (_, _, media, title, year) in candidates {
            let href = format!(
                "/?id={}",
                url_encode(&crate::media_store::short_id(&media.id))
            );
            let sub = year
                .map(|year| year.to_string())
                .unwrap_or_else(|| "Movie".to_owned());
            up_next.push_str(&up_next_item(media, &href, &title, &sub));
            count += 1;
            if count == 4 {
                break;
            }
        }
    }
    if up_next.is_empty() {
        up_next.push_str(if library.kind == "tv" {
            r#"<p class="note">No later episodes in this show yet.</p>"#
        } else {
            r#"<p class="note">No other movies in this library yet.</p>"#
        });
    }
    let rail_title = if library.kind == "tv" {
        "Up Next"
    } else {
        "Related Movies"
    };
    format!(
        r#"<aside id="secondary-rail" class="secondary-rail" aria-label="Poster summary and related library items"><section id="rail-poster-summary" class="rail-card"><div class="poster-summary-box"><div class="poster-thumb-wrap">{poster}</div><div class="poster-meta-list"><div id="poster-meta-title-display" class="poster-meta-title">{title}</div><div class="poster-meta-row"><span class="poster-meta-key">Year:</span><span id="poster-meta-year" class="poster-meta-val tabular-nums">{year}</span></div><div class="poster-meta-row"><span class="poster-meta-key">Genres:</span><span id="poster-meta-genres" class="poster-meta-val">{genres}</span></div><div class="poster-meta-row"><span class="poster-meta-key">Audio:</span><span id="poster-meta-audio" class="poster-meta-val" title="{audio_full}">{audio}</span></div><div class="poster-meta-row"><span class="poster-meta-key">Subs:</span><span id="poster-meta-subs" class="poster-meta-val" title="{subs_full}">{subs}</span></div></div></div></section><section id="rail-up-next" class="rail-card"><h2 id="rail-up-next-title" class="rail-section-title"><span>{rail_title}</span><span id="up-next-count" class="tabular-nums" style="font-size:11px;color:var(--hb-text-muted);">{count} items</span></h2><div id="up-next-list" class="up-next-list" role="list">{items}</div></section></aside>"#,
        poster = poster,
        title = html(&detail.title),
        year = html(&detail.year),
        genres = html(&detail.genres),
        audio = html(&detail.audio),
        audio_full = html(&detail.audio),
        subs = html(&detail.subtitles),
        subs_full = html(&detail.subtitles_full),
        rail_title = rail_title,
        count = count,
        items = up_next
    )
}

pub(crate) fn folder_card(
    name: &str,
    relative: &std::path::Path,
    library: Option<usize>,
    folder: Option<usize>,
    preview_id: Option<&str>,
    cover_id: Option<&str>,
    banner_id: Option<&str>,
    progress: Option<f64>,
) -> String {
    folder_card_with_badge(
        name,
        relative,
        library,
        folder,
        preview_id,
        cover_id,
        banner_id,
        progress,
        None,
        None,
    )
}

pub(crate) fn media_cover_url(media_id: &str) -> String {
    item_artwork_url(media_id, "cover")
}

/// Serve image bytes with a short private cache. Versioned cover URLs may be
/// cached much longer because replacing the file changes the URL.
pub(crate) fn image_response(
    content_type: &'static str,
    bytes: Vec<u8>,
    cache_seconds: u32,
) -> Response {
    let value = if cache_seconds >= 86_400 {
        // Versioned URLs never need revalidation: a changed cover gets a new
        // URL, so the browser can keep this image until its cache evicts it.
        format!("private, max-age={cache_seconds}, immutable")
    } else if cache_seconds == 0 {
        // Zero means "this URL can be replaced by a different image"
        // (a generated fallback becoming a fetched poster): always revalidate
        // so the new image shows on the next load.
        "private, max-age=0, must-revalidate".to_owned()
    } else {
        format!("private, max-age={cache_seconds}")
    };
    let cache = HeaderValue::from_str(&value)
        .unwrap_or_else(|_| HeaderValue::from_static("private, max-age=60"));
    (
        [
            (header::CONTENT_TYPE, HeaderValue::from_static(content_type)),
            (header::CACHE_CONTROL, cache),
        ],
        bytes,
    )
        .into_response()
}

#[cfg(test)]
pub(crate) fn media_card(
    media: &Media,
    library_config: &ConfigLibrary,
    metadata: Option<&serde_json::Value>,
    root: &std::path::Path,
    folder: &std::path::Path,
    media_path: &std::path::Path,
    library: usize,
    show_remove_from_continue: bool,
) -> String {
    media_card_render(
        None,
        media,
        library_config,
        metadata,
        root,
        folder,
        media_path,
        library,
        show_remove_from_continue,
    )
}

pub(crate) fn media_card_with_state(
    state: &AppState,
    media: &Media,
    library_config: &ConfigLibrary,
    metadata: Option<&serde_json::Value>,
    root: &std::path::Path,
    folder: &std::path::Path,
    media_path: &std::path::Path,
    library: usize,
    show_remove_from_continue: bool,
) -> String {
    media_card_render(
        Some(state),
        media,
        library_config,
        metadata,
        root,
        folder,
        media_path,
        library,
        show_remove_from_continue,
    )
}

/// The show page link for one indexed episode: always the stable show id so
/// the card, the page URL, and the page's ID chip agree
/// (@rules.harbinger.media_artwork_ids). The show page still accepts episode
/// ids, which is the fallback when the show folder cannot be derived.
fn tv_show_href(
    folder_query: &str,
    section: usize,
    root: &std::path::Path,
    media: &Media,
) -> String {
    let show_id = crate::harbinger::metadata_records::show_directory_for_media(root, &media.path)
        .and_then(|show_directory| {
            let relative = show_directory.strip_prefix(root).ok()?;
            Some(crate::harbinger::metadata_records::show_id_for(
                section, relative,
            ))
        })
        .unwrap_or_else(|| crate::media_store::short_id(&media.id));
    format!("/?{folder_query}id={}&view=show", url_encode(&show_id))
}

fn media_card_render(
    state: Option<&AppState>,
    media: &Media,
    library_config: &ConfigLibrary,
    metadata: Option<&serde_json::Value>,
    root: &std::path::Path,
    _folder: &std::path::Path,
    media_path: &std::path::Path,
    library: usize,
    show_remove_from_continue: bool,
) -> String {
    let folder_index = library_config
        .folders
        .iter()
        .position(|folder| folder == root)
        .unwrap_or_default();
    let folder_query = (folder_index > 0)
        .then(|| format!("folder={folder_index}&"))
        .unwrap_or_default();
    let href = if library_config.kind == "tv" {
        tv_show_href(&folder_query, library + 1, root, media)
    } else {
        format!(
            "/?{folder_query}id={}",
            url_encode(&crate::media_store::short_id(&media.id))
        )
    };
    let tv = library_config.kind == "tv";
    let title = if tv {
        metadata
            .and_then(|item| item.get("name"))
            .and_then(serde_json::Value::as_str)
            .filter(|title| !title.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                media
                    .path
                    .strip_prefix(root)
                    .ok()?
                    .components()
                    .next()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| media.title.clone())
    } else {
        metadata
            .and_then(|item| item.get("title"))
            .and_then(serde_json::Value::as_str)
            .filter(|title| !title.is_empty())
            .unwrap_or(&media.title)
            .to_owned()
    };
    let year = metadata
        .and_then(|item| item.get("year"))
        .and_then(serde_json::Value::as_str)
        .and_then(release_year)
        .or_else(|| {
            metadata
                .and_then(|item| item.get("release_date"))
                .and_then(serde_json::Value::as_str)
                .and_then(release_year)
        })
        .or_else(|| title_year(&title))
        .or_else(|| title_year(&media.title));
    let (subtitle, details) = if tv {
        tv_episode_card_labels(root, &media.path, metadata)
    } else {
        year.map(|year| year.to_string())
            .map(|year| (Some(year), None))
            .unwrap_or_default()
    };
    let related = state
        .map(|state| {
            let identity = if tv {
                let show_path = media_path
                    .components()
                    .next()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
                    .unwrap_or_default();
                crate::harbinger::cross_reference::tv_identity(library, &show_path, &title, year)
            } else {
                crate::harbinger::cross_reference::movie_identity(
                    library,
                    &media_path.to_string_lossy(),
                    &title,
                    year,
                )
            };
            crate::harbinger::cross_reference::card_links(
                &crate::harbinger::cross_reference::links_for(state, &identity),
            )
        })
        .unwrap_or_default();
    let progress = metadata.map(media_card_progress).unwrap_or_default();
    media_cover_card_with_related(
        state,
        Some(&media.id),
        &href,
        &title,
        subtitle.as_deref(),
        details.as_deref(),
        progress,
        None,
        media_path,
        library,
        tv,
        is_metadata_library(&library_config.kind),
        "item",
        show_remove_from_continue,
        !is_audiobook_library(&library_config.kind),
        &related,
        false,
    )
}

pub(crate) fn tv_episode_card_labels(
    root: &std::path::Path,
    media_path: &std::path::Path,
    metadata: Option<&serde_json::Value>,
) -> (Option<String>, Option<String>) {
    let episode = tv_episode_info(&root.to_path_buf(), media_path);
    let tmdb_title = metadata
        .and_then(|item| item.get("mplex_episode_metadata"))
        .and_then(|details| details.get("name"))
        .and_then(serde_json::Value::as_str)
        .filter(|title| !title.is_empty())
        .map(str::to_owned);
    let episode_title = tmdb_title
        .or_else(|| {
            episode
                .as_ref()
                .and_then(|episode| episode.episode_title.clone())
        })
        .or_else(|| {
            let metadata_matches = episode.as_ref().is_some_and(|episode| {
                metadata.is_some_and(|item| {
                    item.get("mplex_season").and_then(serde_json::Value::as_u64)
                        == Some(episode.season as u64)
                        && item
                            .get("mplex_episode")
                            .and_then(serde_json::Value::as_u64)
                            == Some(episode.episode as u64)
                })
            });
            metadata_matches
                .then(|| {
                    metadata
                        .and_then(|item| item.get("mplex_episode_title"))
                        .and_then(serde_json::Value::as_str)
                        .filter(|title| !title.is_empty())
                        .map(str::to_owned)
                })
                .flatten()
        });
    let episode_number =
        episode.map(|episode| format!("S{} · E{}", episode.season, episode.episode));
    (
        episode_title.and_then(|title| meaningful_episode_title(&title)),
        episode_number,
    )
}

pub(crate) fn release_year(date: &str) -> Option<u32> {
    let year = date.get(..4)?.parse::<u32>().ok()?;
    (1888..=2100).contains(&year).then_some(year)
}

pub(crate) fn media_progress_markup(progress: f64) -> String {
    let progress = progress.clamp(0.0, 1.0);
    let percent = (progress * 100.0).round() as u32;
    format!(
        r#"<div class="media-card-progress-row" style="display:flex;align-items:center;gap:.45rem;grid-row:4;height:1rem"><div class="media-card-progress" role="progressbar" aria-label="Playback progress" aria-valuemin="0" aria-valuemax="100" aria-valuenow="{percent}" style="flex:1;height:5px;margin:0"><span style="width:{:.2}%"></span></div><span class="media-card-percent" style="flex:0 0 auto;color:#9ca3af;font-size:.68rem;line-height:1">{percent}%</span></div>"#,
        progress * 100.0
    )
}

pub(crate) fn media_card_progress(metadata: &serde_json::Value) -> f64 {
    if metadata
        .get("mplex_view_count")
        .and_then(serde_json::Value::as_i64)
        .is_some_and(|count| count > 0)
    {
        return 1.0;
    }
    let offset = metadata
        .get("mplex_view_offset")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or_default();
    let duration = metadata
        .get("mplex_duration")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or_default();
    if duration > 0 {
        (offset as f64 / duration as f64).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

pub(crate) fn fix_match_dialog_markup() -> &'static str {
    r#"<style>
#tv-fix-match-dialog { position: fixed; inset: 0; width: min(760px, calc(100vw - 2rem)); max-height: calc(100vh - 2rem); margin: auto; padding: 1.25rem; overflow: auto; color: #f9fafb; border: 1px solid #4b5563; border-radius: .75rem; background: #111827; }
#tv-fix-match-dialog::backdrop { background: rgba(0,0,0,.7); }
#tv-fix-match-dialog h2 { padding-right: 2.5rem; }
.fix-match-close { position: absolute; top: .65rem; right: .65rem; min-width: 2.4rem; padding: .3rem .55rem; }
.fix-match-search-row { display: flex; flex-wrap: wrap; gap: .5rem; margin: .9rem 0; }
.fix-match-search-row input { flex: 1 1 16rem; min-width: 0; padding: .6rem .7rem; border: 1px solid #4b5563; border-radius: .4rem; color: #fff; background: #0b1220; font: inherit; }
.fix-match-provider { padding: .6rem .7rem; border: 1px solid #4b5563; border-radius: .4rem; color: #fff; background: #0b1220; font: inherit; }
.fix-match-results { display: grid; gap: .65rem; }
.fix-match-result { display: flex; align-items: flex-start; gap: .9rem; padding: .75rem; border: 1px solid #374151; border-radius: .5rem; background: #1f2937; }
.fix-match-cover { flex: 0 0 76px; width: 76px; height: 114px; object-fit: cover; border-radius: .3rem; background: #111827; }
.fix-match-result-content { min-width: 0; }
.fix-match-result h3 { margin: 0; }
.fix-match-result p { margin: .35rem 0 .65rem; color: #cbd5e1; font-size: .85rem; line-height: 1.45; }
.fix-match-status { min-height: 1.5rem; color: #cbd5e1; }
.fix-match-keep-cover { display: flex; align-items: center; gap: .4rem; padding: .6rem .7rem; border: 1px solid #4b5563; border-radius: .4rem; color: #cbd5e1; background: #0b1220; font-size: .85rem; }
.fix-match-keep-cover[hidden] { display: none; }
@media (max-width: 420px) { .fix-match-cover { flex-basis: 60px; width: 60px; height: 90px; } .fix-match-result { gap: .6rem; } }
</style><dialog id="tv-fix-match-dialog" aria-labelledby="tv-fix-match-heading"><button class="fix-match-close" type="button" aria-label="Close Fix Match dialog" title="Close">×</button><h2 id="tv-fix-match-heading">Fix TV Show Match</h2><p id="tv-fix-match-show" class="note"></p><div class="fix-match-search-row"><select id="tv-fix-match-provider" class="fix-match-provider" aria-label="Metadata provider" hidden><option value="audible">Audible</option><option value="itunes">iTunes</option><option value="google">Google Books</option><option value="openlibrary">OpenLibrary</option><option value="fantlab">FantLab</option></select><input id="tv-fix-match-query" type="search" aria-label="Search TV shows" autocomplete="off"><input id="tv-fix-match-author" type="search" aria-label="Author (optional)" placeholder="Author (optional)" autocomplete="off" hidden><button id="tv-fix-match-search" type="button">Search</button><label id="tv-fix-match-keep-cover-wrap" class="fix-match-keep-cover" hidden><input id="tv-fix-match-keep-cover" type="checkbox"> Keep current cover</label></div><p id="tv-fix-match-status" class="fix-match-status" role="status" aria-live="polite"></p><div id="tv-fix-match-results" class="fix-match-results"></div></dialog>"#
}

pub(crate) fn book_cover_dialog_markup() -> &'static str {
    r#"<style>
#book-cover-dialog { position: fixed; inset: 0; width: min(760px, calc(100vw - 2rem)); max-height: calc(100vh - 2rem); margin: auto; padding: 1.25rem; overflow: auto; color: #f9fafb; border: 1px solid #4b5563; border-radius: .75rem; background: #111827; }
#book-cover-dialog::backdrop { background: rgba(0,0,0,.7); }
.book-cover-close { position: absolute; top: .65rem; right: .65rem; min-width: 2.4rem; padding: .3rem .55rem; }
.book-cover-grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(110px, 1fr)); gap: .7rem; margin-bottom: 1rem; }
.book-cover-choice { display: grid; gap: .35rem; padding: .4rem; border: 1px solid #374151; border-radius: .5rem; color: #e5e7eb; background: #1f2937; font: inherit; font-size: .72rem; text-align: left; cursor: pointer; overflow-wrap: anywhere; }
.book-cover-choice:hover { border-color: #60a5fa; }
.book-cover-choice img { display: block; width: 100%; aspect-ratio: 1; object-fit: cover; border-radius: .35rem; background: #0b1220; }
.book-cover-url-row { display: flex; flex-wrap: wrap; gap: .5rem; margin: 1rem 0; }
.book-cover-url-row input { flex: 1 1 18rem; min-width: 0; padding: .6rem .7rem; border: 1px solid #4b5563; border-radius: .4rem; color: #fff; background: #0b1220; font: inherit; }
#book-cover-url-use, #book-cover-upload { padding: .6rem .8rem; }
.book-cover-status { min-height: 1.4rem; color: #cbd5e1; }
.book-cover-resolution { color: #9ca3af; font-size: .68rem; font-variant-numeric: tabular-nums; }
</style><dialog id="book-cover-dialog" aria-labelledby="book-cover-heading"><button class="book-cover-close" type="button" aria-label="Close cover dialog" title="Close">×</button><h2 id="book-cover-heading">Choose cover</h2><p id="book-cover-status" class="book-cover-status" role="status" aria-live="polite"></p><h3>Stored in .hbgr</h3><div id="book-cover-stored" class="book-cover-grid"></div><h3>Embedded cover</h3><div id="book-cover-embedded" class="book-cover-grid"></div><h3>Images in book folder</h3><div id="book-cover-folder" class="book-cover-grid"></div><div class="book-cover-url-row"><input id="book-cover-url" type="url" placeholder="https://example.com/cover.jpg" aria-label="Cover image URL"><button id="book-cover-url-use" type="button">Use URL</button><button id="book-cover-upload" type="button">Upload image</button></div><input id="book-cover-upload-input" type="file" accept="image/png,image/jpeg,image/webp" hidden></dialog>"#
}

pub(crate) fn media_card_action_script() -> &'static str {
    r##"<style>
#media-info-dialog{position:fixed;inset:0;width:min(720px,calc(100vw - 2rem));max-height:calc(100vh - 2rem);margin:auto;padding:1.5rem;overflow:auto;color:#f9fafb;border:1px solid #4b5563;border-radius:.75rem;background:#111827}
#media-info-dialog::backdrop{background:rgba(0,0,0,.72)}
#media-info-dialog form{position:absolute;top:.75rem;right:.75rem;margin:0}
#media-info-dialog form button{display:grid;place-items:center;width:2.3rem;height:2.3rem;border:1px solid #4b5563;border-radius:.4rem;color:#e5e7eb;background:#1f2937;font:inherit;font-size:1.1rem;cursor:pointer}
#media-info-dialog h2{margin:0 2.5rem 1rem 0}
#media-info-content{display:grid;gap:.2rem;padding:.15rem .1rem .35rem}
#media-info-content .info-row{display:grid;grid-template-columns:minmax(8rem,14rem) minmax(0,1fr);gap:.75rem;padding:.42rem .15rem;border-top:1px solid #263244}
#media-info-content .info-key{color:#9ca3af;font-size:.78rem;text-transform:capitalize}
#media-info-content .info-value{min-width:0;overflow-wrap:anywhere;font-size:.82rem}
#media-info-content .info-path-relative{color:#93c5fd}
#media-info-content .info-chapters{margin-top:.8rem;padding-top:.55rem;border-top:1px solid #334155}
#media-info-content .info-chapters summary{cursor:pointer;color:#e5e7eb;font-size:.8rem;font-weight:700;letter-spacing:.04em;text-transform:uppercase}
#media-info-content .info-chapters .info-row{grid-template-columns:5.5rem minmax(0,1fr)}
</style><dialog id="media-info-dialog" aria-labelledby="media-info-heading"><form method="dialog"><button type="submit" aria-label="Close media information" title="Close">×</button></form><h2 id="media-info-heading">Media information</h2><div id="media-info-content">Loading…</div></dialog><script>
window.__mplexCardActionsCleanup?.();
const cardActionListeners = [];
const bindCardAction = (element, type, handler, options) => {
  if (!element) return;
  element.addEventListener(type, handler, options);
  cardActionListeners.push(() => element.removeEventListener(type, handler, options));
};
const replaceBrokenCoverImage = image => {
  if (!(image instanceof HTMLImageElement) || !image.matches(".media-card-cover img")) return;
  const placeholder = document.createElement("div");
  const title = image.alt.replace(/^Cover for /, "");
  const card = image.closest(".media-card");
  const refreshing = card?.dataset.coverRefreshing === "1";
  placeholder.className = "media-cover-placeholder";
  placeholder.setAttribute("role", "img");
  placeholder.setAttribute("aria-label", refreshing ? `No cover for ${title}, fetching metadata` : `Cover unavailable for ${title}`);
  placeholder.textContent = refreshing ? "No cover, fetching metadata" : "No cover available";
  image.replaceWith(placeholder);
};
bindCardAction(document, "error", event => replaceBrokenCoverImage(event.target), true);
document.querySelectorAll(".media-card-cover img").forEach(image => {
  if (image.complete && image.naturalWidth === 0) replaceBrokenCoverImage(image);
});
const fixMatchDialog = document.querySelector("#tv-fix-match-dialog");
const fixMatchProvider = document.querySelector("#tv-fix-match-provider");
const fixMatchQuery = document.querySelector("#tv-fix-match-query");
const fixMatchAuthor = document.querySelector("#tv-fix-match-author");
const fixMatchKeepCover = document.querySelector("#tv-fix-match-keep-cover");
const fixMatchKeepCoverWrap = document.querySelector("#tv-fix-match-keep-cover-wrap");
const keepCoverPreferenceKey = "harbingerKeepCoverOnMatch";
if (fixMatchKeepCover) {
  try { fixMatchKeepCover.checked = localStorage.getItem(keepCoverPreferenceKey) === "true"; } catch (_) {}
  fixMatchKeepCover.addEventListener("change", () => {
    try { localStorage.setItem(keepCoverPreferenceKey, String(fixMatchKeepCover.checked)); } catch (_) {}
  });
}
const bookCoverDialog = document.querySelector("#book-cover-dialog");
const bookCoverStatus = document.querySelector("#book-cover-status");
const bookCoverStored = document.querySelector("#book-cover-stored");
const bookCoverEmbedded = document.querySelector("#book-cover-embedded");
const bookCoverFolder = document.querySelector("#book-cover-folder");
const bookCoverUrl = document.querySelector("#book-cover-url");
const bookCoverUrlUse = document.querySelector("#book-cover-url-use");
const bookCoverUpload = document.querySelector("#book-cover-upload");
const bookCoverUploadInput = document.querySelector("#book-cover-upload-input");
const coverSectionGrids = [bookCoverStored, bookCoverEmbedded, bookCoverFolder];
const setCoverSectionsVisible = visible => {
  coverSectionGrids.forEach(grid => {
    if (grid) grid.hidden = !visible;
    const heading = grid?.previousElementSibling;
    if (heading?.tagName === "H3") heading.hidden = !visible;
  });
};
const finishCoverSave = () => {
  const scope = bookCoverDialog?.__coverScope;
  const isBook = bookCoverDialog?.dataset.mode === "book";
  bookCoverDialog?.close();
  if (isBook) {
    refreshPage();
    return;
  }
  const cover = scope?.querySelector(".media-card-cover");
  if (!cover) return;
  const image = cover.querySelector("img");
  if (image) {
    image.src = `${image.src.split("?")[0]}?v=${Date.now()}`;
    return;
  }
  const mediaId = scope.dataset.mediaId;
  if (!mediaId) return;
  const replacement = document.createElement("img");
  replacement.alt = `Cover for ${scope.querySelector(".media-card-title")?.textContent || "media"}`;
  replacement.loading = "lazy";
  replacement.src = `/api/artwork/media/${encodeURIComponent(mediaId)}/cover?v=${Date.now()}`;
  const placeholder = cover.querySelector(".media-cover-placeholder");
  if (placeholder) placeholder.replaceWith(replacement);
  else cover.append(replacement);
};
const fixMatchSearchButton = document.querySelector("#tv-fix-match-search");
const fixMatchStatus = document.querySelector("#tv-fix-match-status");
const fixMatchResults = document.querySelector("#tv-fix-match-results");
let matchSearchPending = false;
// Connection status is owned by the app shell (web/app.js): one banner with
// a working Retry, Escape to dismiss, and recovery-only clearing. These
// pages no longer install their own copies (which had no Retry and never
// went away) — every view routes through the shell implementation.
const searchTvMatches = async () => {
  if (matchSearchPending) return;
  fixMatchResults.replaceChildren();
  const query = fixMatchQuery.value.trim();
  const isBook = fixMatchDialog.dataset.kind === "book";
  if (!query) {
    fixMatchStatus.textContent = isBook ? "Enter a book title to search." : "Enter a show title to search.";
    return;
  }
  matchSearchPending = true;
  const providerLabels = {
    audible: "Audible",
    google: "Google Books",
    openlibrary: "Open Library",
    itunes: "iTunes",
    fantlab: "FantLab"
  };
  const selectedProvider = fixMatchProvider?.value || "google";
  fixMatchStatus.textContent = isBook
    ? `Searching ${providerLabels[selectedProvider] || "provider"}…`
    : "Searching TMDB…";
  fixMatchSearchButton.disabled = true;
  try {
    // The item id is the primary address (@rules.harbinger.media_artwork_ids);
    // library/path are legacy context and are only sent when the surface has
    // them — the audiobook/book detail pages carry the id alone, and an
    // empty `library=` would be rejected by the query extractor.
    const params = new URLSearchParams({
      folder: fixMatchDialog.dataset.folder || "0",
      query
    });
    if (fixMatchDialog.dataset.itemId) params.set("item_id", fixMatchDialog.dataset.itemId);
    if (fixMatchDialog.dataset.library) params.set("library", fixMatchDialog.dataset.library);
    if (fixMatchDialog.dataset.path) params.set("path", fixMatchDialog.dataset.path);
    if (isBook && fixMatchProvider) params.set("provider", fixMatchProvider.value);
    if (isBook && fixMatchAuthor?.value.trim()) params.set("author", fixMatchAuthor.value.trim());
    const endpoint = isBook ? "/web/book-match/search" : "/web/tv-match/search";
    const response = await fetch(`${endpoint}?${params}`, { cache: "no-store" });
    const payload = await response.json().catch(() => ({}));
    if (response.status === 404) {
      throw new Error("The match search endpoint is unavailable (404).");
    }
    if (!response.ok) throw new Error(payload.error || `Match search failed (HTTP ${response.status}).`);
    if (!payload.results.length) {
      fixMatchStatus.textContent = payload.warning || "No matches found. Try another search.";
      return;
    }
    fixMatchStatus.textContent = `${payload.warning ? payload.warning + " " : ""}${payload.results.length} results. Select the correct match.`;
    payload.results.forEach(result => {
      const item = document.createElement("div");
      item.className = "fix-match-result";
      const cover = document.createElement("img");
      cover.className = "fix-match-cover";
      cover.alt = "";
      cover.loading = "lazy";
      const content = document.createElement("div");
      content.className = "fix-match-result-content";
      const heading = document.createElement("h3");
      const select = document.createElement("button");
      select.type = "button";
      select.textContent = "Use this match";
      if (isBook) {
        if (result.cover_url) cover.src = result.cover_url;
        const year = result.published_year ? ` (${result.published_year})` : "";
        heading.textContent = `${result.title}${year}`;
        const overview = document.createElement("p");
        const details = [];
        if (result.authors?.length) details.push(result.authors.join(", "));
        if (result.narrators?.length) details.push(`Narrated by ${result.narrators.join(", ")}`);
        if (result.duration_minutes) details.push(`${Math.round(result.duration_minutes / 60)}h ${result.duration_minutes % 60}m`);
        if (result.series?.length) details.push(`Series: ${result.series.join(", ")}`);
        if (result.genres?.length) details.push(`Genres: ${result.genres.join(", ")}`);
        if (result.tags?.length) details.push(`Tags: ${result.tags.join(", ")}`);
        overview.textContent = details.join(" · ") || "No details available.";
        select.dataset.matchBookId = result.provider_id;
        select.dataset.matchProvider = result.provider || selectedProvider;
        content.append(heading, overview, select);
      } else {
        if (result.poster_path) cover.src = `https://image.tmdb.org/t/p/w185${result.poster_path}`;
        const year = result.first_air_date ? ` (${result.first_air_date.slice(0, 4)})` : "";
        heading.textContent = `${result.title}${year}`;
        const overview = document.createElement("p");
        overview.textContent = result.overview || "No summary available.";
        select.dataset.matchId = String(result.id);
        content.append(heading, overview, select);
      }
      item.append(cover, content);
      fixMatchResults.append(item);
    });
  } catch (error) {
    if (error instanceof TypeError) {
      window.__mplexShowConnectionLost("Lost connection to Harbinger.");
      fixMatchStatus.textContent = "";
    } else {
      fixMatchStatus.textContent = error.message || "Match search failed.";
    }
  } finally {
    matchSearchPending = false;
    fixMatchSearchButton.disabled = false;
  }
};
bindCardAction(fixMatchSearchButton, "click", searchTvMatches);
bindCardAction(fixMatchQuery, "keydown", event => {
  if (event.key === "Enter") {
    event.preventDefault();
    searchTvMatches();
  }
});
bindCardAction(fixMatchResults, "click", async event => {
  const isBook = fixMatchDialog.dataset.kind === "book";
  const select = event.target.closest(isBook ? "[data-match-book-id]" : "[data-match-id]");
  if (!select || select.disabled) return;
  select.disabled = true;
  fixMatchStatus.textContent = "Saving match and artwork…";
  try {
    const endpoint = isBook ? "/web/book-match/select" : "/web/tv-match/select";
    const body = isBook
      ? {
          // The id is the primary address; library/path are legacy context
          // and only sent when the surface has them (an empty dataset
          // value would become a bogus `library: 0`).
          library: fixMatchDialog.dataset.library
            ? Number(fixMatchDialog.dataset.library)
            : undefined,
          folder: Number(fixMatchDialog.dataset.folder || 0),
          item_id: fixMatchDialog.dataset.itemId || undefined,
          path: fixMatchDialog.dataset.path || undefined,
          provider: select.dataset.matchProvider || fixMatchProvider?.value || "audible",
          keep_cover: Boolean(fixMatchKeepCover?.checked),
          id: select.dataset.matchBookId
        }
      : {
          library: Number(fixMatchDialog.dataset.library),
          path: fixMatchDialog.dataset.path,
          tmdb_id: Number(select.dataset.matchId)
        };
    const response = await fetch(endpoint, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify(body)
    });
    const payload = await response.json().catch(() => ({}));
    if (response.status === 404) {
      throw new Error("The match save endpoint is unavailable (404).");
    }
    if (!response.ok) throw new Error(payload.error || "Could not save this match.");
    fixMatchDialog.close();
    if (window.__mplexRefresh) window.__mplexRefresh();
  } catch (error) {
    select.disabled = false;
    if (error instanceof TypeError) {
      window.__mplexShowConnectionLost("Lost connection to Harbinger.");
      fixMatchStatus.textContent = "";
    } else {
      fixMatchStatus.textContent = error.message || "Could not save this match.";
    }
  }
});
bindCardAction(document.querySelector(".fix-match-close"), "click", () => fixMatchDialog.close());
bindCardAction(fixMatchDialog, "click", event => {
  if (event.target === fixMatchDialog) fixMatchDialog.close();
});
const refreshPage = () => {
  if (window.__mplexRefresh) window.__mplexRefresh();
};
const chooseBookCover = async (source, file) => {
  const response = await fetch("/web/audiobook-cover/select", {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      id: bookCoverDialog.dataset.itemId,
      source,
      file
    })
  });
  if (!response.ok) throw new Error("Could not save that cover.");
  bookCoverDialog.close();
  refreshPage();
};
const addCoverChoices = (container, choices, source) => {
  choices.forEach(choice => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "book-cover-choice";
    const image = document.createElement("img");
    image.alt = "";
    image.loading = "lazy";
    image.src = choice.url;
    const label = document.createElement("span");
    label.textContent = choice.label || choice.file || "Cover";
    button.append(image, label);
    const resolution = choice.resolution || (choice.width && choice.height ? `${choice.width} × ${choice.height}` : "");
    if (resolution) {
      const dimensions = document.createElement("span");
      dimensions.className = "book-cover-resolution";
      dimensions.textContent = resolution;
      button.append(dimensions);
    }
    button.addEventListener("click", async () => {
      button.disabled = true;
      try {
        await chooseBookCover(source, choice.file);
      } catch (error) {
        button.disabled = false;
        bookCoverStatus.textContent = error.message || "Could not save that cover.";
      }
    });
    container.append(button);
  });
};
const openBookCoverDialog = async trigger => {
  if (!bookCoverDialog) return;
  const scope = trigger.closest(".media-card") || trigger.closest(".audiobook-detail") || trigger.closest(".overview-page");
  // The cover flow addresses the item by its id, never by library index and
  // filesystem path (@rules.harbinger.media_artwork_ids).
  const itemId = scope?.dataset.itemId || scope?.dataset.mediaId || trigger.dataset.itemId || "";
  if (!itemId) return;
  bookCoverDialog.dataset.itemId = itemId;
  const isBook = Boolean(
    trigger.closest(".media-card-book")
    || trigger.closest(".audiobook-detail")
    || trigger.closest(".overview-page")
    || scope?.dataset.watchScope === "audiobook"
  );
  bookCoverDialog.dataset.mode = isBook ? "book" : "video";
  bookCoverDialog.__coverScope = scope;
  setCoverSectionsVisible(isBook);
  bookCoverStored.replaceChildren();
  bookCoverEmbedded.replaceChildren();
  bookCoverFolder.replaceChildren();
  bookCoverUrl.value = "";
  bookCoverStatus.textContent = "Loading cover choices…";
  bookCoverDialog.showModal();
  try {
    const params = new URLSearchParams({ id: itemId });
    const response = await fetch(`/web/audiobook-cover/options?${params}`, { cache: "no-store" });
    const payload = await response.json().catch(() => ({}));
    if (!response.ok) throw new Error(payload.error || "Could not load cover choices.");
    addCoverChoices(bookCoverStored, payload.stored || [], "stored");
    if (payload.embedded) {
      addCoverChoices(bookCoverEmbedded, [{ url: payload.embeddedUrl, label: "Embedded cover", resolution: payload.embeddedResolution }], "embedded");
    }
    addCoverChoices(bookCoverFolder, payload.folder || [], "folder");
    const hasChoices = bookCoverStored.children.length
      || bookCoverEmbedded.children.length
      || bookCoverFolder.children.length;
    bookCoverStatus.textContent = hasChoices
      ? "Choose a cover source, load a URL, or upload an image."
      : "No images found. Load a URL or upload an image.";
  } catch (error) {
    bookCoverStatus.textContent = error.message || "Could not load cover choices.";
  }
};
const saveBookCoverUrl = async () => {
  const url = bookCoverUrl.value.trim();
  if (!url) {
    bookCoverStatus.textContent = "Enter an image URL.";
    return;
  }
  bookCoverUrlUse.disabled = true;
  bookCoverStatus.textContent = "Downloading cover…";
  try {
    const response = await fetch("/web/audiobook-cover/url", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        id: bookCoverDialog.dataset.itemId,
        url
      })
    });
    if (!response.ok) throw new Error("Could not download that cover.");
    finishCoverSave();
  } catch (error) {
    bookCoverStatus.textContent = error.message || "Could not download that cover.";
  } finally {
    bookCoverUrlUse.disabled = false;
  }
};
const uploadBookCover = async file => {
  if (!file) return;
  bookCoverStatus.textContent = "Saving cover…";
  try {
    const response = await fetch(
      `/web/audiobook-cover?id=${encodeURIComponent(bookCoverDialog.dataset.itemId)}`,
      { method: "POST", headers: { "content-type": file.type || "application/octet-stream" }, body: await file.arrayBuffer() }
    );
    if (!response.ok) throw new Error("Could not save that cover.");
    finishCoverSave();
  } catch (error) {
    bookCoverStatus.textContent = error.message || "Could not save that cover.";
  }
};
bindCardAction(bookCoverUrlUse, "click", saveBookCoverUrl);
bindCardAction(bookCoverUrl, "keydown", event => {
  if (event.key === "Enter") {
    event.preventDefault();
    saveBookCoverUrl();
  }
});
bindCardAction(bookCoverUpload, "click", () => bookCoverUploadInput?.click());
bindCardAction(bookCoverUploadInput, "change", () => uploadBookCover(bookCoverUploadInput.files?.[0]));
bindCardAction(document.querySelector(".book-cover-close"), "click", () => bookCoverDialog.close());
bindCardAction(bookCoverDialog, "click", event => {
  if (event.target === bookCoverDialog) bookCoverDialog.close();
});

bindCardAction(document, "click", async event => {
  const menu = event.target.closest(".media-card-menu");
  if (menu && event.target.closest("summary")) {
    document.querySelectorAll(".media-card-menu[open]").forEach(openMenu => {
      if (openMenu !== menu) openMenu.removeAttribute("open");
    });
  } else if (!menu) {
    document.querySelectorAll(".media-card-menu[open]").forEach(openMenu => openMenu.removeAttribute("open"));
  }
  const button = event.target.closest("[data-watch-action]");
  const setCoverButton = event.target.closest("[data-set-cover]");
  const bookMatchButton = event.target.closest("[data-book-match]");
  const ebookMatchButton = event.target.closest("[data-ebook-match]");
  const fixMatchButton = event.target.closest("[data-fix-match]");
  const refreshMetadataButton = event.target.closest("[data-refresh-metadata]");
  if (setCoverButton) {
    event.preventDefault();
    document.querySelectorAll(".media-card-menu[open]").forEach(openMenu => openMenu.removeAttribute("open"));
    openBookCoverDialog(setCoverButton);
    return;
  }
  if (refreshMetadataButton) {
    event.preventDefault();
    const originalLabel = refreshMetadataButton.textContent;
    refreshMetadataButton.disabled = true;
    refreshMetadataButton.textContent = "Refreshing…";
    try {
      const response = await fetch(
        `/settings/libraries/${refreshMetadataButton.dataset.library}/scan?path=${encodeURIComponent(refreshMetadataButton.dataset.path)}&refresh=true`,
        { method: "POST", redirect: "follow" }
      );
      const resultUrl = new URL(response.url);
      const error = resultUrl.searchParams.get("error");
      if (!response.ok || error) throw new Error(error || "Could not refresh metadata.");
      if (window.__mplexRefresh) window.__mplexRefresh();
    } catch (error) {
      refreshMetadataButton.disabled = false;
      refreshMetadataButton.textContent = originalLabel;
      let status = refreshMetadataButton.closest(".media-card-menu-items")?.querySelector(".media-card-menu-status");
      if (!status) {
        status = document.createElement("span");
        status.className = "media-card-menu-status";
        status.setAttribute("role", "status");
        status.style.cssText = "padding:.45rem .65rem;color:#fca5a5;font-size:.72rem";
        refreshMetadataButton.closest(".media-card-menu-items")?.append(status);
      }
      status.textContent = error.message || "Could not refresh metadata. Try again.";
    }
    return;
  }

  if (bookMatchButton || ebookMatchButton || fixMatchButton) {
    event.preventDefault();
    const fixMatchHeading = document.querySelector("#tv-fix-match-heading");
    const fixMatchDescription = document.querySelector("#tv-fix-match-show");
    if (!fixMatchDialog || !fixMatchQuery || !fixMatchSearchButton || !fixMatchStatus || !fixMatchResults || !fixMatchHeading || !fixMatchDescription) {
      return;
    }
    document.querySelectorAll(".media-card-menu[open]").forEach(openMenu => openMenu.removeAttribute("open"));
    const trigger = bookMatchButton || ebookMatchButton || fixMatchButton;
    if (!trigger) return;
    const card = trigger.closest(".media-card");
    const detail = trigger.closest(".audiobook-detail, .overview-page");
    const scope = card || detail;
    // The audiobook detail page's h1 is an "Author - Title" page heading;
    // the article's data-title is the clean title the match search wants.
    const title = card?.querySelector(".media-card-title")?.textContent.trim()
      || detail?.dataset.title?.trim()
      || document.querySelector("main h1")?.textContent.trim()
      || "Media item";
    const isAudiobook = Boolean(bookMatchButton);
    const isEbook = Boolean(ebookMatchButton);
    const isBook = isAudiobook || isEbook;
    fixMatchDialog.dataset.kind = isBook ? "book" : "tv";
    if (fixMatchProvider) {
      fixMatchProvider.hidden = !isBook;
      fixMatchProvider.value = isEbook ? "google" : "audible";
    }
    if (fixMatchAuthor) {
      fixMatchAuthor.hidden = !isBook;
      const cardAuthor = card?.querySelector(".media-card-subtitle")?.textContent.trim() || "";
      const detailAuthor = detail?.dataset.author?.trim() || "";
      const overviewAuthor = detail?.querySelector(".overview-author")?.textContent.trim().replace(/^by\s+/i, "") || "";
      const detectedAuthor = cardAuthor && cardAuthor.toLowerCase() !== "unknown"
        ? cardAuthor
        : (detailAuthor || overviewAuthor);
      fixMatchAuthor.value = isBook ? detectedAuthor : "";
    }
    if (fixMatchKeepCoverWrap) fixMatchKeepCoverWrap.hidden = !isBook;
    fixMatchHeading.textContent = isEbook ? "Match Book" : isAudiobook ? "Match Audiobook" : "Fix Match";
    fixMatchQuery.setAttribute("aria-label", isEbook ? "Search books" : isAudiobook ? "Search Audible audiobooks" : "Search movies and TV shows");
    fixMatchDialog.dataset.library = scope?.dataset.library || trigger.dataset.library || "";
    fixMatchDialog.dataset.folder = scope?.dataset.folder || "0";
    fixMatchDialog.dataset.itemId = card?.dataset.itemId || detail?.dataset.itemId || trigger.dataset.itemId || "";
    fixMatchDialog.dataset.path = isBook
      ? (card?.dataset.mediaPath || detail?.dataset.path || trigger.dataset.path || "")
      : (trigger.dataset.path || detail?.dataset.path || card?.dataset.mediaPath || "");
    fixMatchDescription.textContent = isEbook
      ? `Search Google Books for ${title}.`
      : isAudiobook
        ? `Search Audible for ${title}.`
        : `Search for the correct match for ${title}.`;
    fixMatchQuery.value = title;
    fixMatchStatus.textContent = "";
    fixMatchResults.replaceChildren();
    fixMatchDialog.showModal();
    fixMatchStatus.textContent = "Review the title, then click Search to look for a match.";
    return;
  }
  if (!button || button.disabled) return;
  event.preventDefault();
  button.disabled = true;
  const card = button.closest(".media-card");
  const { watchAction: action } = button.dataset;
  const itemId = button.dataset.itemId || card?.dataset.itemId;
  const watchScope = button.dataset.watchScope || card?.dataset.watchScope;
  const watchKey = button.dataset.watchKey || card?.dataset.watchKey;
  const showFailure = () => {
    let status = button.closest(".media-card-menu")?.querySelector(".media-card-menu-status");
    if (!status) {
      status = document.createElement("span");
      status.className = "media-card-menu-status";
      status.setAttribute("role", "status");
      status.style.cssText = "padding:.45rem .65rem;color:#fca5a5;font-size:.72rem";
      button.closest(".media-card-menu-items")?.append(status);
    }
    status.textContent = "Could not update watch status. Try again.";
  };
  try {
    const response = await fetch("/web/watch-action", {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ action, id: itemId, scope: watchScope })
    });
    if (!response.ok) {
      button.disabled = false;
      showFailure();
      return;
    }
    button.closest(".media-card-menu")?.querySelector(".media-card-menu-status")?.remove();
    button.closest("details")?.removeAttribute("open");
    const matchesItem = item => watchScope === "show"
      ? item.dataset.watchKey === watchKey
      : item.dataset.itemId === itemId;
    const isBookScope = watchScope === "audiobook" || watchScope === "book" || watchScope === "ebook";
    if (action === "unwatched" || action === "watched") {
      const percentValue = action === "watched" ? "100" : "0";
      document.querySelectorAll(".media-card").forEach(item => {
        if (!matchesItem(item)) return;
        const progress = item.querySelector('[role="progressbar"]');
        const fill = progress?.querySelector("span");
        const percent = item.querySelector(".media-card-percent");
        progress?.setAttribute("aria-valuenow", percentValue);
        if (fill) fill.style.width = `${percentValue}%`;
        if (percent) percent.textContent = `${percentValue}%`;
        const badge = item.querySelector(".media-card-unwatched");
        if (item.classList.contains("media-card-book")) {
          if (action === "watched") {
            if (badge) {
              badge.textContent = "✓";
              badge.setAttribute("aria-label", "Read");
            } else {
              const created = document.createElement("span");
              created.className = "media-card-unwatched";
              created.setAttribute("aria-label", "Read");
              created.style.cssText = "position:absolute;right:0;top:0;z-index:2;min-width:1.5rem;padding:.2rem .4rem;border-radius:0 0 0 .35rem;color:#fff;background:rgba(17,24,39,.8);font-size:.85rem;font-weight:700;line-height:1;text-align:center";
              created.textContent = "✓";
              item.querySelector(".media-card-artwork")?.append(created);
            }
          } else {
            badge?.remove();
          }
        }
        // A finished item leaves every continue shelf; an unread book (or
        // audiobook) leaves Continue Reading/Listening just the same.
        if (item.closest(".shelf") && (action === "watched" || isBookScope)) item.remove();
      });
    } else if (action === "remove_from_continue") {
      document.querySelectorAll(".shelf .media-card").forEach(item => {
        if (matchesItem(item)) item.remove();
      });
    }
    const shelfEmptyMessages = {
      "home-continue-section": "Nothing to resume yet. Start watching something and it will appear here.",
      "home-listening-section": "Nothing to resume yet. Start listening to an audiobook and it will appear here.",
      "home-reading-section": "Nothing to resume yet. Start a book and it will appear here."
    };
    document.querySelectorAll(".section.shelf").forEach(section => {
      const track = section.querySelector(".shelf-track");
      if (!track || track.querySelector(".media-card")) return;
      const message = shelfEmptyMessages[section.id];
      if (!message || section.querySelector(".empty-state")) return;
      const empty = document.createElement("p");
      empty.className = "note empty-state";
      empty.textContent = message;
      section.append(empty);
    });
    if (action === "watched" && window.__mplexRefresh) window.__mplexRefresh();
  } catch (_) {
    button.disabled = false;
    showFailure();
  }
});
window.__mplexCardActionsCleanup = () => cardActionListeners.splice(0).forEach(remove => remove());
const mediaInfoDialog = document.getElementById("media-info-dialog");
const mediaInfoContent = document.getElementById("media-info-content");
const addMediaInfoRow = (parent, key, item) => {
  if (item && typeof item === "object" && !Array.isArray(item) && typeof item.Path === "string") {
    const row = document.createElement("div");
    row.className = "info-row";
    const label = document.createElement("span");
    label.className = "info-key";
    label.textContent = (key || "Path").replaceAll("_", " ");
    const value = document.createElement("span");
    value.className = "info-value";
    const full = String(item.Path ?? "");
    const relative = typeof item.Relative === "string" ? item.Relative : "";
    const offset = relative && full.endsWith(relative) ? full.length - relative.length : -1;
    if (offset >= 0) {
      value.append(document.createTextNode(full.slice(0, offset)));
      const highlighted = document.createElement("span");
      highlighted.className = "info-path-relative";
      highlighted.textContent = full.slice(offset);
      value.append(highlighted);
    } else {
      value.textContent = full;
    }
    row.append(label, value);
    parent.append(row);
    Object.entries(item).forEach(([childKey, childValue]) => {
      if (childKey !== "Path" && childKey !== "Relative") addMediaInfoRow(parent, key ? `${key} / ${childKey}` : childKey, childValue);
    });
    return;
  }
  if (item && typeof item === "object") {
    if (Array.isArray(item)) item.forEach((entry, index) => addMediaInfoRow(parent, `${key} ${index + 1}`, entry));
    else Object.entries(item).forEach(([childKey, childValue]) => addMediaInfoRow(parent, key ? `${key} / ${childKey}` : childKey, childValue));
    return;
  }
  const row = document.createElement("div");
  row.className = "info-row";
  const label = document.createElement("span");
  label.className = "info-key";
  label.textContent = key.replaceAll("_", " ");
  const value = document.createElement("span");
  value.className = "info-value";
  value.textContent = String(item ?? "");
  row.append(label, value);
  parent.append(row);
};
function formatMarkerTime(value) {
  const seconds = Math.max(0, Math.round(Number(value) / 1000));
  return `${Math.floor(seconds / 60)}:${String(seconds % 60).padStart(2, "0")}`;
}
function renderMediaInfoChapters(parent, chapters) {
  const details = document.createElement("details");
  details.className = "info-chapters";
  details.id = "media-info-chapters";
  const summary = document.createElement("summary");
  summary.id = "media-info-chapters-summary";
  summary.textContent = `Chapters (${chapters.length})`;
  details.append(summary);
  chapters.forEach((chapter, index) => {
    const row = document.createElement("div");
    row.className = "info-row";
    row.id = `media-info-chapter-${index}`;
    const label = document.createElement("span");
    label.className = "info-key";
    label.textContent = chapter.Start || "";
    const content = document.createElement("span");
    content.className = "info-value";
    content.textContent = chapter.Title || `Chapter ${index + 1}`;
    row.append(label, content);
    details.append(row);
  });
  parent.append(details);
}
function renderMarkerInfo(parent, button) {
  let markers = [];
  try { markers = JSON.parse(button.dataset.skipMarkers || "[]"); } catch (_) { markers = []; }
  if (!Array.isArray(markers) || markers.length === 0) {
    addMediaInfoRow(parent, "Markers", "None detected");
    return;
  }
  markers.forEach(marker => {
    const kind = marker && (marker.type === "credits" || marker.type === "credit") ? "Credits" : "Introduction";
    const source = marker?.source === "introdb"
      ? "Downloaded from TheIntroDB"
      : marker?.source === "user"
        ? "Manual"
        : marker?.source === "detected"
          ? "Generated locally"
          : "";
    const timing = `${formatMarkerTime(marker.startTimeOffset)}–${formatMarkerTime(marker.endTimeOffset)}`;
    addMediaInfoRow(parent, kind, source ? `${timing} · ${source}` : timing);
  });
}
// One renderer for every media information payload: nested objects flatten
// into rows, a `Chapters` array becomes a collapsible section, and video
// watch pages add their skip markers (data-skip-markers) below.
function renderMediaInfoValue(parent, value) {
  if (value && typeof value === "object" && Array.isArray(value.Chapters)) {
    const { Chapters, ...rest } = value;
    addMediaInfoRow(parent, "", rest);
    renderMediaInfoChapters(parent, Chapters);
  } else {
    addMediaInfoRow(parent, "", value);
  }
}
const openMediaInfo = async button => {
  if (!mediaInfoDialog || !mediaInfoContent) return;
  mediaInfoContent.replaceChildren();
  const loading = document.createElement("div");
  loading.className = "info-row";
  loading.innerHTML = '<span class="info-key">File information</span><span class="info-value">Loading…</span>';
  mediaInfoContent.append(loading);
  mediaInfoDialog.showModal();
  // Watch and photo pages carry the exact /web/info URL (data-info-url);
  // card buttons address the item by its 7-char id.
  const itemId = button.dataset.itemId || button.closest(".media-card")?.dataset.itemId;
  const url = button.dataset.infoUrl || (itemId ? `/web/info?id=${encodeURIComponent(itemId)}` : "");
  if (!url) {
    loading.querySelector(".info-value").textContent = "This item has no id yet.";
    return;
  }
  let response;
  try {
    response = await fetch(url, { cache: "no-store" });
  } catch (_) {
    loading.querySelector(".info-value").textContent = "Media analysis could not be loaded.";
    return;
  }
  if (!response.ok) {
    loading.querySelector(".info-value").textContent = "No cached technical analysis found. Run Scan or Force refresh in Settings.";
    return;
  }
  try {
    const value = await response.json();
    mediaInfoContent.replaceChildren();
    renderMediaInfoValue(mediaInfoContent, value);
    if (button.hasAttribute("data-skip-markers")) renderMarkerInfo(mediaInfoContent, button);
  } catch (_) {
    mediaInfoContent.replaceChildren();
    const row = document.createElement("div");
    row.className = "info-row";
    row.innerHTML = '<span class="info-key">File information</span><span class="info-value">Media analysis could not be loaded.</span>';
    mediaInfoContent.append(row);
  }
};
bindCardAction(document, "click", event => {
  const button = event.target.closest?.("[data-media-info]");
  if (!button) return;
  event.preventDefault();
  openMediaInfo(button);
});
</script>"##
}

pub(crate) fn spa_navigation_script() -> &'static str {
    r#"<style>body { background: radial-gradient(ellipse at 75% -20%, #1b3151 0, transparent 44rem), #0b1020; }</style><script>
if (!window.__mplexSpaBound) {
window.__mplexSpaBound = true;
history.scrollRestoration = "manual";
let navigationSequence = 0;
function saveHistoryState(includeContent) {
  const state = Object.assign({}, history.state || {});
  state.scrollY = window.scrollY;
  if (includeContent) {
    const content = document.querySelector(".library, .books-grid");
    state.contentSelector = content ? (content.classList.contains("books-grid") ? ".books-grid" : ".library") : null;
    state.contentHtml = content ? content.innerHTML : null;
  }
  try { history.replaceState(state, "", location.href); } catch (_) {}
}
let scrollSaveTimer = 0;
window.addEventListener("scroll", () => {
  window.clearTimeout(scrollSaveTimer);
  scrollSaveTimer = window.setTimeout(() => saveHistoryState(false), 150);
}, { passive: true });
async function navigateMplex(url, addHistory, restoreScroll) {
  if (addHistory) saveHistoryState(true);
  window.__mplexBookGeneration = (Number(window.__mplexBookGeneration) || 0) + 1;
  const sequence = ++navigationSequence;
  const response = await fetch(url, { headers: { "X-Mplex-Web-Navigation": "1" }, cache: "no-store" });
  if (!response.ok) {
    if (response.status === 404) {
      const main = document.querySelector("main");
      if (main) {
        main.innerHTML = `<section class="library" id="mplex-not-found"><h1 id="mplex-not-found-title">Not found</h1><p class="note" id="mplex-not-found-message">That media is no longer available. It may have been moved or deleted.</p><p><a class="ctrl-btn" id="mplex-not-found-home" data-spa-link href="/">Back to home</a></p></section>`;
      }
      if (addHistory) history.pushState({ scrollY: 0 }, "", url);
      return;
    }
    window.location.assign(url);
    return;
  }
  const parsed = new DOMParser().parseFromString(await response.text(), "text/html");
  if (sequence !== navigationSequence) return;
  const scripts = [...parsed.body.querySelectorAll("script")].map(script => script.textContent || "");
  parsed.body.querySelectorAll("script").forEach(script => script.remove());
  document.title = parsed.title;
  document.head.innerHTML = parsed.head.innerHTML;
  document.body.innerHTML = parsed.body.innerHTML;
  window.__mplexShellInit?.();
  if (addHistory) history.pushState({ scrollY: 0 }, "", url);
  const targetState = history.state || {};
  if (restoreScroll && targetState.contentHtml && targetState.contentSelector) {
    const content = document.querySelector(targetState.contentSelector);
    if (content) content.innerHTML = targetState.contentHtml;
  }
  scripts.forEach(source => {
    const script = document.createElement("script");
    script.textContent = `(() => { ${source}\n })()`;
    document.body.append(script);
  });
  const scrollTop = restoreScroll ? (Number(targetState.scrollY) || 0) : 0;
  requestAnimationFrame(() => requestAnimationFrame(() => window.scrollTo(0, scrollTop)));
}
window.__mplexRefresh = () => { saveHistoryState(true); return navigateMplex(location.pathname + location.search + location.hash, false, true); };
window.__mplexNavigate = url => navigateMplex(url, true, false);
document.addEventListener("click", event => {
  const link = event.target.closest("a[data-spa-link]");
  if (!link || event.defaultPrevented || event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
  const url = new URL(link.href);
  if (url.origin !== location.origin || url.pathname !== "/") return;
  event.preventDefault();
  navigateMplex(url.pathname + url.search + url.hash, true, false).catch(() => window.location.assign(url.href));
});
window.addEventListener("popstate", () => navigateMplex(location.pathname + location.search + location.hash, false, true));
}
</script>"#
}

pub(crate) fn average_media_progress(
    media: &[&Media],
    metadata: &HashMap<String, serde_json::Value>,
) -> f64 {
    if media.is_empty() {
        return 0.0;
    }
    media
        .iter()
        .map(|item| {
            metadata
                .get(&item.id)
                .map(media_card_progress)
                .unwrap_or_default()
        })
        .sum::<f64>()
        / media.len() as f64
}

pub(crate) fn unwatched_episode_count(
    episodes: &[&Media],
    roots: &[PathBuf],
    metadata: &HashMap<String, serde_json::Value>,
) -> usize {
    let mut groups = BTreeMap::<(u32, u32, String), bool>::new();
    for media in episodes {
        let key = roots
            .iter()
            .find(|root| media.path.starts_with(*root))
            .and_then(|root| tv_episode_info(root, &media.path))
            .map(|episode| (episode.season, episode.episode, String::new()))
            .unwrap_or_else(|| (1, u32::MAX, media.id.clone()));
        let watched = metadata
            .get(&media.id)
            .and_then(|item| item.get("mplex_view_count"))
            .and_then(serde_json::Value::as_i64)
            .is_some_and(|count| count > 0);
        *groups.entry(key).or_insert(false) |= watched;
    }
    groups.values().filter(|watched| !**watched).count()
}

/// The raw published-year string of a Plex section metadata record: `year`,
/// falling back to `release_date`. One ladder for every sort key and identity
/// year so the server-rendered grid, the SPA JSON grid, and card years can
/// never disagree (@rules.bookorbit.library_ordering).
pub(crate) fn metadata_published(metadata: &serde_json::Value) -> Option<&str> {
    metadata
        .get("year")
        .and_then(serde_json::Value::as_str)
        .or_else(|| metadata.get("release_date").and_then(serde_json::Value::as_str))
}

/// Sort key for one video media item in a library grid: the title falls back
/// from the section metadata `title`/`name`, the published year comes from
/// the metadata ladder, and finished status is the card progress at 100%.
/// Shared by the server-rendered grid and the SPA JSON grid.
pub(crate) fn media_library_sort_key(
    item: &Media,
    section_metadata: &HashMap<String, serde_json::Value>,
) -> crate::harbinger::library_sort::LibrarySortKey {
    let metadata = section_metadata.get(&item.id);
    let title = metadata
        .and_then(|metadata| metadata.get("title").or_else(|| metadata.get("name")))
        .and_then(serde_json::Value::as_str)
        .unwrap_or(&item.title);
    crate::harbinger::library_sort::LibrarySortKey::new(
        title,
        None,
        item.metadata_revision as i64,
        metadata.and_then(metadata_published),
        metadata.map(media_card_progress).unwrap_or_default() >= 0.999,
    )
}

/// Sort key for one TV show group: the newest episode revision, the
/// representative episode's published year, and watched status when no
/// episode is unwatched.
pub(crate) fn show_library_sort_key(
    show: &PlexTvShowGroup<'_>,
    roots: &[PathBuf],
    section_metadata: &HashMap<String, serde_json::Value>,
) -> crate::harbinger::library_sort::LibrarySortKey {
    crate::harbinger::library_sort::LibrarySortKey::new(
        &show.title,
        None,
        show.episodes
            .iter()
            .map(|episode| episode.metadata_revision as i64)
            .max()
            .unwrap_or_default(),
        show.episodes
            .first()
            .and_then(|episode| section_metadata.get(&episode.id))
            .and_then(metadata_published),
        unwatched_episode_count(&show.episodes, roots, section_metadata) == 0,
    )
}

/// The identity year of a work for cross-referencing: its metadata year,
/// then release date, then a year parsed from the title.
pub(crate) fn identity_year(
    section_metadata: &HashMap<String, serde_json::Value>,
    media_id: &str,
    title: &str,
) -> Option<u32> {
    section_metadata
        .get(media_id)
        .and_then(metadata_published)
        .and_then(release_year)
        .or_else(|| title_year(title))
}

pub(crate) fn folder_card_with_badge(
    name: &str,
    relative: &std::path::Path,
    library: Option<usize>,
    folder: Option<usize>,
    preview_id: Option<&str>,
    cover_id: Option<&str>,
    banner_id: Option<&str>,
    progress: Option<f64>,
    badge: Option<&str>,
    subtitle: Option<&str>,
) -> String {
    let location_query = format!(
        "{}{}",
        library
            .map(|index| format!("library={index}&"))
            .unwrap_or_default(),
        folder
            .map(|index| format!("folder={index}&"))
            .unwrap_or_default()
    );
    let preview_markup = if cover_id.is_some() {
        None
    } else {
        preview_id
    }
    .map(|id| {
        // The preview still comes from the server-side cover URL — the
        // fetched poster or the generated frame grab behind it — addressed
        // by the preview's media id (@rules.harbinger.media_artwork_ids).
        // The video element never seeks to fabricate its own poster.
        format!(
            r#"<video class="folder-preview-video" muted playsinline preload="auto" src="{}" poster="{}" aria-label="Preview of {}"></video>"#,
            html(&web_stream_url(id)),
            html(&item_artwork_url(id, "cover")),
            html(name)
        )
    })
    .unwrap_or_default();
    // Folder artwork is addressed by a stable media id in the folder
    // (@rules.harbinger.media_artwork_ids).
    let artwork_markup = cover_id
        .map(|id| {
            format!(
                r#"<img class="folder-cover" src="{}" alt="Cover for {}">"#,
                item_artwork_url(id, "cover"),
                html(name)
            )
        })
        .unwrap_or_default();
    let fallback_icon = if cover_id.is_some() || preview_id.is_some() {
        String::new()
    } else {
        r#"<span class="folder-preview-icon" aria-hidden="true">📁</span>"#.to_owned()
    };
    let banner_style = banner_id
        .map(|id| {
            format!(
                r#" style="background-image: linear-gradient(90deg, rgba(17,24,39,.45), rgba(17,24,39,.8)), url('{}')""#,
                item_artwork_url(id, "banner")
            )
        })
        .unwrap_or_default();
    let progress_markup = progress.map(media_progress_markup).unwrap_or_default();
    let badge_markup = badge
        .filter(|value| !value.is_empty())
        .map(|value| {
            format!(
                r#"<span style="position:absolute;top:.55rem;right:.55rem;z-index:2;min-width:1.7rem;padding:.25rem .45rem;border-radius:.35rem;color:#fff;background:rgba(17,24,39,.9);font-weight:700;text-align:center">{}</span>"#,
                html(value)
            )
        })
        .unwrap_or_default();
    let subtitle_markup = subtitle
        .filter(|value| !value.is_empty())
        .map(|value| {
            format!(
                r#"<p style="margin:.25rem 0 0;color:#9ca3af;font-size:.8rem">{}</p>"#,
                html(value)
            )
        })
        .unwrap_or_default();
    format!(
        r#"<a class="folder-card" data-spa-link style="display:block;overflow:hidden;padding:0;color:inherit;text-decoration:none;border:1px solid #374151;border-radius:.75rem;background:#1f2937" href="/?{}path={}">
  <div class="folder-preview" style="position:relative;display:grid;place-items:center;overflow:hidden;aspect-ratio:2/3;background:linear-gradient(135deg,#1e3a8a,#312e81 55%,#111827)"{}>{}{}{}{}</div>
  <div class="folder-info" style="padding:.9rem 1rem 1rem"><h2 style="font-size:1rem;line-height:1.25;margin:0;overflow-wrap:anywhere">{}</h2>{}{}</div>
</a>"#,
        location_query,
        url_encode(&relative.to_string_lossy()),
        banner_style,
        preview_markup,
        badge_markup,
        fallback_icon,
        artwork_markup,
        html(name),
        subtitle_markup,
        progress_markup,
    )
}

fn audiobook_saved_progress(state: &AppState, item_id: &str) -> (i64, Option<i64>, bool) {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT position_ms, duration_ms, watched FROM watch_progress WHERE user_id = ?1 AND media_key = ?2",
                params![USER_ID, item_id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, Option<i64>>(1)?,
                        row.get::<_, bool>(2)?,
                    ))
                },
            )
            .ok()
        })
        .unwrap_or((0, None, false))
}

/// Load all saved progress for a library page in one query. Rendering a
/// 700-book grid must not issue 700 individual database queries.
fn audiobook_progress_map(state: &AppState) -> HashMap<String, (i64, Option<i64>, bool)> {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            let mut statement = db
                .prepare(
                    "SELECT media_key, position_ms, duration_ms, watched
                       FROM watch_progress
                      WHERE user_id = ?1",
                )
                .ok()?;
            let rows = statement
                .query_map([USER_ID], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        (
                            row.get::<_, i64>(1)?,
                            row.get::<_, Option<i64>>(2)?,
                            row.get::<_, bool>(3)?,
                        ),
                    ))
                })
                .ok()?;
            Some(rows.filter_map(Result::ok).collect())
        })
        .unwrap_or_default()
}

fn audiobook_series_sequence(
    item: &crate::audiobookshelf::catalog::Item,
    series: &str,
) -> Option<f64> {
    item.metadata
        .series
        .iter()
        .filter(|value| {
            crate::harbinger::library_sort::series_base(value)
                .to_lowercase()
                .contains(&crate::harbinger::library_sort::series_base(series).to_lowercase())
        })
        .find_map(|value| crate::harbinger::library_sort::series_index(value))
}

fn audiobook_media_card(
    item: &crate::audiobookshelf::catalog::Item,
    relative: &std::path::Path,
    library: usize,
    saved_progress: (i64, Option<i64>, bool),
    related: &str,
) -> String {
    // The navigation id addresses the page (the same id that names the
    // stored object directory); the stable id addresses the cover
    // (@rules.harbinger.media_artwork_ids).
    let href = format!(
        "/?id={}",
        url_encode(&crate::media_store::short_id(&item.id))
    );
    let mut details_parts = Vec::new();
    if !item.metadata.series.is_empty() {
        details_parts.push(
            item.metadata
                .series
                .iter()
                .map(|series| crate::harbinger::library_sort::series_label(series))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if !item.metadata.narrators.is_empty() {
        details_parts.push(format!(
            "Narrated by {}",
            item.metadata.narrators.join(", ")
        ));
    }
    let details = details_parts.join(" · ");
    let item_mid = crate::media_store::short_id(&item.id);
    let cover_url = Some(item_artwork_url_with_version(
        &item.id,
        "cover",
        item.cover_version,
    ));
    let (position, duration, watched) = saved_progress;
    let progress = if watched {
        1.0
    } else {
        match duration {
            Some(duration) if duration > 0 => (position as f64 / duration as f64).clamp(0.0, 1.0),
            _ => 0.0,
        }
    };
    media_card_with_options(
        None,
        &href,
        &item.title,
        Some(&item.author),
        (!details.is_empty()).then_some(details.as_str()),
        progress,
        watched.then_some(0),
        relative,
        library,
        // Audiobook covers are not produced by the flagged artwork jobs
        // (metadata/images/covers), so this surface never shows the
        // refreshing placeholder.
        false,
        false,
        false,
        "audiobook",
        false,
        cover_url.as_deref(),
        Some(&item.id),
        false,
        // The card addresses its item by MID so the cover flow and every
        // player request never fall back to the internal audiobook id
        // (@rules.harbinger.media_id_format).
        Some(&item_mid),
        related,
        false,
    )
}

/// Sanitize a provider-supplied description so it can be rendered as HTML in
/// the UI. Shared by audiobook detail pages and book overviews.
pub(crate) fn description_html(value: &str) -> String {
    let mut sanitizer = ammonia::Builder::new();
    sanitizer
        .tags(std::collections::HashSet::from([
            "a",
            "b",
            "blockquote",
            "br",
            "div",
            "em",
            "h3",
            "h4",
            "h5",
            "h6",
            "i",
            "li",
            "ol",
            "p",
            "s",
            "span",
            "strong",
            "u",
            "ul",
        ]))
        .tag_attributes(std::collections::HashMap::from([(
            "a",
            std::collections::HashSet::from(["href", "title"]),
        )]))
        .generic_attributes(std::collections::HashSet::new())
        .url_schemes(std::collections::HashSet::from(["http", "https", "mailto"]))
        .link_rel(Some("noopener noreferrer"))
        .clean_content_tags(std::collections::HashSet::from([
            "audio", "base", "button", "embed", "form", "iframe", "img", "input", "link", "math",
            "meta", "noscript", "object", "script", "select", "style", "svg", "template",
            "textarea", "video",
        ]))
        .strip_comments(true);
    sanitizer.clean(value).to_string()
}

fn audiobook_detail(
    state: &AppState,
    item: &crate::audiobookshelf::catalog::Item,
    library: usize,
    catalog: Option<&crate::audiobookshelf::catalog::Catalog>,
) -> String {
    let book = &item.metadata;
    let item_short_id = crate::media_store::short_id(&item.id);
    // The item id addresses the cover through the uniform artwork route
    // (@rules.harbinger.media_artwork_ids). The opened detail page's cover
    // is full-size (@rules.harbinger.grid_artwork_small_avif).
    let cover_url = item
        .cover_path
        .as_ref()
        .map(|_| item_cover_full_url_with_version(&item.id, item.cover_version));
    let cover = match cover_url.as_deref() {
        Some(url) => format!(
            r#"<img src="{}" alt="Cover for {}">"#,
            html(url),
            html(&item.title)
        ),
        None => format!(
            r#"<div class="audiobook-cover-placeholder" role="img" aria-label="Cover unavailable for {}">No cover available</div>"#,
            html(&item.title)
        ),
    };
    let chapters = item.chapters();
    let chapter_end = chapters
        .last()
        .map(|chapter| chapter.end)
        .unwrap_or_default();
    let duration = item.duration.max(chapter_end).max(0.0);
    let (saved_position, saved_duration, watched) = audiobook_saved_progress(state, &item.id);
    let saved_seconds = if watched {
        duration
    } else {
        let reported = if saved_duration.unwrap_or_default() > 0 {
            saved_position as f64 / saved_duration.unwrap() as f64 * duration
        } else {
            saved_position as f64 / 1000.0
        };
        reported.clamp(0.0, duration)
    };
    let total_size = item.audio_files.iter().map(|file| file.size).sum::<u64>();
    let tracks = item
        .audio_files
        .iter()
        .map(|file| {
            let estimated_duration = if file.duration > 0.0 {
                file.duration
            } else if total_size > 0 {
                duration * file.size as f64 / total_size as f64
            } else if !item.audio_files.is_empty() {
                duration / item.audio_files.len() as f64
            } else {
                0.0
            };
            // Tracks are addressed by the audiobook's 7-char item id and the
            // track index, never by a filesystem path
            // (@rules.harbinger.media_artwork_ids).
            serde_json::json!({
                "title": file.title,
                "url": web_stream_url_for_track(&item.id, file.index),
                "duration": estimated_duration,
            })
        })
        .collect::<Vec<_>>();
    let track_json = serde_json::to_string(&tracks).unwrap_or_else(|_| "[]".to_owned());
    let chapter_json = serde_json::to_string(
        &chapters
            .iter()
            .map(|chapter| {
                serde_json::json!({
                    "id": chapter.id,
                    "title": chapter.title,
                    "start": chapter.start,
                    "end": chapter.end,
                })
            })
            .collect::<Vec<_>>(),
    )
    .unwrap_or_else(|_| "[]".to_owned());
    let chapter_options = if chapters.is_empty() {
        r#"<option value="0">No chapters</option>"#.to_owned()
    } else {
        chapters
            .iter()
            .enumerate()
            .map(|(index, chapter)| {
                format!(
                    r#"<option value="{}" data-audiobook-seek="{}">{} · {}</option>"#,
                    index,
                    chapter.start,
                    html(&chapter.title),
                    html(&clock_duration(chapter.end - chapter.start))
                )
            })
            .collect::<String>()
    };
    let active_chapter_index = if chapters.is_empty() {
        0
    } else {
        chapters
            .iter()
            .position(|chapter| saved_seconds >= chapter.start && saved_seconds < chapter.end)
            .unwrap_or_else(|| {
                if saved_seconds > 0.0 {
                    chapters.len() - 1
                } else {
                    0
                }
            })
    };
    let active_chapter = chapters.get(active_chapter_index);
    let active_number = active_chapter_index + 1;
    let active_title = active_chapter
        .map(|chapter| chapter.title.as_str())
        .unwrap_or(&item.title);
    let narrator_line = if book.narrators.is_empty() {
        String::new()
    } else {
        format!(
            r#"<p class="audiobook-player-narrator" id="audiobook-player-narrator">Narrated by {}</p>"#,
            html(&book.narrators.join(", "))
        )
    };
    let mut chapter_rows = String::new();
    if chapters.is_empty() {
        chapter_rows.push_str(
            r#"<div class="audiobook-empty" id="audiobook-chapters-empty">No chapter markers were found for this audiobook.</div>"#,
        );
    } else {
        for (index, chapter) in chapters.iter().enumerate() {
            let current = index == active_chapter_index;
            let complete = !current && saved_seconds >= chapter.end;
            let status_label = if complete {
                "✓".to_owned()
            } else {
                (index + 1).to_string()
            };
            let chapter_progress = if current && chapter.end > chapter.start {
                (((saved_seconds - chapter.start) / (chapter.end - chapter.start)) * 100.0)
                    .clamp(0.0, 100.0)
                    .round() as i64
            } else {
                0
            };
            chapter_rows.push_str(&format!(
                r#"<button type="button" id="audiobook-chapter-{short_id}-{index}" class="audiobook-chapter-row{current_class}" data-audiobook-chapter="{index}" data-start="{start}" data-end="{end}" data-number="{number}" aria-current="{current_attr}">
  <span class="audiobook-chapter-status{status_class}" aria-hidden="true">{status_label}</span>
  <span class="audiobook-chapter-copy">
    <span class="audiobook-chapter-title-row"><span class="audiobook-chapter-title">{title}</span><span class="audiobook-chapter-now"{now_hidden}>Now Playing</span></span>
    <span class="audiobook-chapter-meta"><span>Chapter {number}</span><span class="audiobook-dot">•</span><span>Starts {start_label}</span><span class="audiobook-chapter-progress">{chapter_progress_label}</span></span>
  </span>
  <span class="audiobook-chapter-duration">{duration_label}</span>
</button>"#,
                current_class = if current { " is-current" } else { "" },
                status_class = if complete {
                    " is-complete"
                } else if current {
                    " is-current"
                } else {
                    ""
                },
                index = index,
                short_id = item_short_id.as_str(),
                start = chapter.start,
                end = chapter.end,
                number = index + 1,
                current_attr = if current { "true" } else { "false" },
                now_hidden = if current { "" } else { " hidden" },
                chapter_progress_label = if chapter_progress > 0 && chapter_progress < 100 {
                    format!("• {chapter_progress}%")
                } else {
                    String::new()
                },
                status_label = status_label,
                title = html(&chapter.title),
                start_label = html(&clock_duration(chapter.start)),
                duration_label = html(&clock_duration(chapter.end - chapter.start)),
            ));
        }
    }
    let published = if book.published_year.is_empty() {
        book.published_date.as_str()
    } else {
        book.published_year.as_str()
    };
    let mut facts = Vec::new();
    if !book.publisher.is_empty() {
        facts.push(("Publisher", book.publisher.clone()));
    }
    if !published.is_empty() {
        facts.push(("Release Year", published.to_owned()));
    }
    if !book.language.is_empty() {
        facts.push(("Language", book.language.clone()));
    }
    let identifier = if !book.asin.is_empty() {
        Some(("ASIN / ISBN", book.asin.clone()))
    } else if !book.isbn.is_empty() {
        Some(("ASIN / ISBN", book.isbn.clone()))
    } else {
        None
    };
    if let Some(identifier) = identifier {
        facts.push(identifier);
    }
    let format_label = item
        .audio_files
        .first()
        .map(|file| {
            std::path::Path::new(&file.rel_path)
                .extension()
                .and_then(|extension| extension.to_str())
                .map(|extension| extension.to_ascii_uppercase())
                .unwrap_or_else(|| "AUDIO".to_owned())
        })
        .unwrap_or_else(|| "AUDIO".to_owned());
    let bitrate_label = if duration > 0.0 && item.size > 0 {
        format!(
            "{} · {} kbps",
            format_label,
            ((item.size as f64 * 8.0) / duration / 1000.0).round() as i64
        )
    } else {
        format_label.clone()
    };
    facts.push(("Format & Bitrate", bitrate_label));
    if item.size > 0 {
        facts.push(("File Size", format_file_size(item.size)));
    }
    let fact_tiles = facts
        .iter()
        .take(6)
        .enumerate()
        .map(|(index, (label, value))| {
            format!(
                r#"<div class="audiobook-fact" id="audiobook-fact-{index}"><dt>{}</dt><dd>{}</dd></div>"#,
                html(label),
                html(value)
            )
        })
        .collect::<String>();
    let track_items = item
        .audio_files
        .iter()
        .enumerate()
        .map(|(index, file)| {
            let name = std::path::Path::new(&file.rel_path)
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(&file.title);
            let mut meta = vec![clock_duration(file.duration)];
            if file.size > 0 {
                meta.push(format_file_size(file.size));
            }
            format!(
                r#"<li id="audiobook-track-{short_id}-{index}"><span class="audiobook-track-name">{}</span><span class="audiobook-track-meta">{}</span></li>"#,
                html(name),
                html(&meta.join(" · ")),
                short_id = item_short_id.as_str(),
            )
        })
        .collect::<String>();
    let track_count = item.audio_files.len();
    let source_track = item
        .audio_files
        .first()
        .map(|file| file.rel_path.clone())
        .unwrap_or_default();
    let matched_markup = book
        .match_provider
        .as_deref()
        .filter(|provider| !provider.trim().is_empty())
        .map(|provider| {
            let provider_name = crate::audiobookshelf::providers::Provider::from_key(provider)
                .map(|provider| provider.display_name())
                .unwrap_or(provider);
            let match_mode = if book.match_manual {
                "Manual match"
            } else {
                "Automatic match"
            };
            let cover_mode = if book.cover_kept {
                "Kept current cover"
            } else {
                "Replaced with matched cover"
            };
            let provider_id = book
                .match_provider_id
                .as_deref()
                .filter(|provider_id| !provider_id.trim().is_empty())
                .map(|provider_id| {
                    format!(
                        r#"<div><dt>Provider ID</dt><dd>{}</dd></div>"#,
                        html(provider_id)
                    )
                })
                .unwrap_or_default();
            format!(
                r#"<details class="audiobook-matched" id="audiobook-matched"><summary title="Matched from {}"><span class="audiobook-matched-check" aria-hidden="true">✓</span><span>Matched · {}</span></summary><div class="audiobook-match-detail"><dl><div><dt>Provider</dt><dd>{}</dd></div>{}<div><dt>Matched title</dt><dd>{}</dd></div><div><dt>Match</dt><dd>{}</dd></div><div><dt>Cover</dt><dd>{}</dd></div></dl></div></details>"#,
                html(provider_name),
                html(provider_name),
                html(provider_name),
                provider_id,
                html(book.title.as_deref().unwrap_or(&item.title)),
                match_mode,
                cover_mode
            )
        })
        .unwrap_or_default();
    let mut byline = Vec::new();
    if !item.author.is_empty() {
        byline.push(format!(
            r#"<span id="audiobook-byline-author">By <a class="audiobook-link" data-spa-link href="/?library={library}&author={}">{}</a></span>"#,
            html(&url_encode(&item.author)),
            html(&item.author)
        ));
    } else if !book.authors.is_empty() {
        let author = book.authors.join(", ");
        byline.push(format!(
            r#"<span id="audiobook-byline-author">By <a class="audiobook-link" data-spa-link href="/?library={library}&author={}">{}</a></span>"#,
            html(&url_encode(&author)),
            html(&author)
        ));
    }
    if !book.narrators.is_empty() {
        byline.push(format!(
            r#"<span id="audiobook-byline-narrator">Narrated by <span class="audiobook-link">{}</span></span>"#,
            html(&book.narrators.join(", "))
        ));
    }
    if !book.series.is_empty() {
        byline.push(format!(
            r#"<span id="audiobook-byline-series"><a class="audiobook-link" data-spa-link href="/?library={library}&series={}">{}</a></span>"#,
            html(&url_encode(&crate::harbinger::library_sort::series_base(&book.series[0]))),
            html(&book.series[0])
        ));
    }
    byline.push(format!(
        r#"<span id="audiobook-byline-duration" class="audiobook-byline-strong tabular-nums">{}</span>"#,
        html(&clock_duration(duration))
    ));
    if !published.is_empty() {
        byline.push(format!(
            r#"<span id="audiobook-byline-published" class="tabular-nums">{}</span>"#,
            html(published)
        ));
    }
    let byline = byline.join(r#"<span class="audiobook-dot">•</span>"#);
    let mut genre_tags: Vec<(String, String)> = Vec::new();
    for (index, genre) in book.genres.iter().chain(book.tags.iter()).enumerate() {
        let genre = genre.trim();
        if genre.is_empty()
            || genre_tags
                .iter()
                .any(|(existing, _)| existing.as_str() == genre)
        {
            continue;
        }
        if genre_tags.len() >= 6 {
            break;
        }
        genre_tags.push((
            genre.to_owned(),
            format!(
                r#"<a class="audiobook-genre" id="audiobook-genre-{index}" data-spa-link href="/?library={library}&genre={}">{}</a>"#,
                html(&url_encode(genre)),
                html(genre)
            ),
        ));
    }
    let genre_markup = if genre_tags.is_empty() {
        String::new()
    } else {
        format!(
            r#"<div class="audiobook-genres" id="audiobook-genres">{}</div>"#,
            genre_tags
                .into_iter()
                .map(|(_, markup)| markup)
                .collect::<String>()
        )
    };
    let description_source = if item.description.trim().is_empty() {
        "No book description is available in metadata.json."
    } else {
        &item.description
    };
    let description = description_html(description_source);
    let subtitle_markup = if book.subtitle.trim().is_empty() {
        String::new()
    } else {
        format!(
            r#"<p class="audiobook-subtitle">{}</p>"#,
            html(book.subtitle.trim())
        )
    };
    let progress_percent = if watched {
        100.0
    } else if duration > 0.0 {
        ((saved_seconds / duration) * 100.0).clamp(0.0, 99.0)
    } else {
        0.0
    };
    let remaining_seconds = (duration - saved_seconds).max(0.0);
    let progress_label = if watched {
        "100% finished".to_owned()
    } else {
        format!(
            "{}% · {}h {}m left",
            progress_percent.round() as i64,
            (remaining_seconds / 3600.0).floor() as i64,
            ((remaining_seconds % 3600.0) / 60.0).floor() as i64
        )
    };
    let related_markup = catalog
        .and_then(|catalog| {
            catalog.libraries.iter().find(|candidate| {
                candidate.id == item.library_id || candidate.source_index == library
            })
        })
        .map(|catalog_library| {
            let others = catalog_library
                .items
                .iter()
                .filter(|other| other.id != item.id)
                .take(3)
                .map(|other| {
                    let other_short_id = crate::media_store::short_id(&other.id);
                    let href = format!("/?id={}", url_encode(&other_short_id));
                    let cover =
                        item_artwork_url_with_version(&other.id, "cover", other.cover_version);
                    format!(
                        r#"<a class="audiobook-related-card" id="audiobook-related-{other_short_id}" data-spa-link href="{}">
  <img class="audiobook-related-cover" src="{}" alt="" loading="lazy">
  <span class="audiobook-related-copy"><span class="audiobook-related-title">{}</span><span class="audiobook-related-author">{}</span><span class="audiobook-related-meta tabular-nums">{}</span></span>
</a>"#,
                        html(&href),
                        html(&cover),
                        html(&other.title),
                        html(&other.author),
                        html(&clock_duration(other.duration))
                    )
                })
                .collect::<String>();
            if others.is_empty() {
                String::new()
            } else {
                format!(
                    r#"<section class="audiobook-related" id="audiobook-related" aria-label="More in Audiobooks">
  <div class="audiobook-related-heading" id="audiobook-related-heading"><h2 id="audiobook-related-title">More in Audiobooks</h2><span class="audiobook-related-library" id="audiobook-related-library">Library #{}</span></div>
  <div class="audiobook-related-grid" id="audiobook-related-grid">{}</div>
</section>"#,
                    library, others
                )
            }
        })
        .unwrap_or_default();
    let first_track = tracks
        .first()
        .and_then(|track| track["url"].as_str())
        .unwrap_or_default();
    let chapters_label = chapters.len().to_string();
    let duration_label = clock_duration(duration);

    format!(
        r#"<article class="audiobook-detail" id="audiobook-detail" data-audiobook-player data-item-id="{item_id}" data-title="{book_title}" data-author="{author_name}" data-duration="{duration}" data-start="{saved_seconds}" data-tracks="{tracks}" data-chapters="{chapters}">
  <div class="audiobook-glow" id="audiobook-glow" aria-hidden="true"></div>
  <div class="audiobook-stage" id="audiobook-stage">
    <section class="audiobook-player-shell" id="audiobook-player-shell" aria-label="Audiobook player">
      <div class="audiobook-player-card" id="audiobook-player-card">
        <div class="audiobook-player-top" id="audiobook-player-top">
          <div class="audiobook-player-cover" id="audiobook-player-cover">
            {cover}
            <div class="audiobook-cover-badge" id="audiobook-cover-badge">
              <span class="audiobook-eq" id="audiobook-eq" aria-hidden="true"><i></i><i></i><i></i></span>
              <span class="audiobook-chapter-badge-label tabular-nums" id="audiobook-chapter-badge">Ch. {active_number} of {chapter_total}</span>
            </div>
            <button type="button" class="audiobook-toggle-button audiobook-cover-play" id="audiobook-cover-play" title="Play or pause" aria-label="Play or pause">{play_icon}</button>
          </div>
          <div class="audiobook-player-heading" id="audiobook-player-heading">
            <div class="audiobook-player-position" id="audiobook-player-position">Chapter {active_number}</div>
            <h3 class="audiobook-current-title" id="audiobook-current-title">{initial_title}</h3>
            {narrator_line}
          </div>
        </div>
        <div class="audiobook-player-controls" id="audiobook-player-controls">
          <input class="audiobook-seek" id="audiobook-seek" type="range" min="0" max="{duration}" value="0" step="0.1" aria-label="Seek through audiobook">
          <div class="audiobook-times" id="audiobook-times"><span class="audiobook-current-time tabular-nums" id="audiobook-current-time">0:00</span><span class="audiobook-remaining-time tabular-nums" id="audiobook-remaining-time">-{duration_label}</span><span class="audiobook-total-time tabular-nums" id="audiobook-total-time">{duration_label}</span></div>
          <div class="audiobook-transport" id="audiobook-transport">
            <button type="button" class="audiobook-previous-chapter" id="audiobook-previous-chapter" title="Previous chapter" aria-label="Previous chapter">{prev_icon}</button>
            <button type="button" class="audiobook-skip-back" id="audiobook-skip-back" title="Back 15 seconds" aria-label="Back 15 seconds">{back_icon}<span>15s</span></button>
            <button type="button" class="audiobook-toggle-button audiobook-transport-play" id="audiobook-transport-play" title="Play or pause" aria-label="Play or pause">{play_icon}</button>
            <button type="button" class="audiobook-skip-forward" id="audiobook-skip-forward" title="Forward 30 seconds" aria-label="Forward 30 seconds"><span>30s</span>{forward_icon}</button>
            <button type="button" class="audiobook-next-chapter" id="audiobook-next-chapter" title="Next chapter" aria-label="Next chapter">{next_icon}</button>
          </div>
          <div class="audiobook-player-options" id="audiobook-player-options">
            <select class="audiobook-speed audiobook-chip-button" id="audiobook-speed" aria-label="Playback speed"><option value="0.5">0.50×</option><option value="0.75">0.75×</option><option value="1" selected>1.00×</option><option value="1.1">1.10×</option><option value="1.25">1.25×</option><option value="1.5">1.50×</option><option value="1.75">1.75×</option><option value="2">2.00×</option><option value="2.5">2.50×</option><option value="3">3.00×</option></select>
            <button type="button" class="audiobook-bookmark-button" id="audiobook-bookmark-button" title="Add bookmark at current timestamp">{bookmark_icon}<span>Bookmark</span></button>
            <div class="audiobook-volume-group" id="audiobook-volume-group">
              <button type="button" class="audiobook-mute" id="audiobook-mute" aria-label="Mute or unmute">{volume_icon}</button>
              <input class="audiobook-volume" id="audiobook-volume" type="range" min="0" max="1" step="0.05" value="1" aria-label="Volume">
            </div>
            <label class="audiobook-chapter-control sr-only" id="audiobook-chapter-control">Chapter <select class="audiobook-chapter-select" id="audiobook-chapter-select" aria-label="Select chapter">{chapter_options}</select></label>
          </div>
          <p class="audiobook-status" id="audiobook-status" role="status" aria-live="polite"></p>
        </div>
      </div>
    </section>
    <div class="audiobook-side" id="audiobook-side">
      <section class="audiobook-info" id="audiobook-info" aria-label="Audiobook details">
        <div class="audiobook-chips" id="audiobook-chips">
          {matched_markup}
          <span class="audiobook-chip" id="audiobook-format-chip">{format_label}</span>
          <span class="audiobook-chip audiobook-chip-muted" id="audiobook-id-chip">ID: {item_id}</span>
          <span class="audiobook-progress-pill tabular-nums" id="audiobook-progress-pill">{progress_label}</span>
        </div>
        <h2 class="audiobook-title" id="audiobook-title">{book_title}</h2>
        {subtitle_markup}
        <div class="audiobook-byline" id="audiobook-byline">{byline}</div>
        {genre_markup}
        <div class="audiobook-synopsis" id="audiobook-synopsis">
          <div class="audiobook-description" id="audiobook-description" data-expandable>{description}</div>
        </div>
        <div class="audiobook-actions" id="audiobook-actions">
          <button type="button" class="audiobook-action" id="audiobook-mark-finished" aria-pressed="{watched_attr}"><span class="audiobook-action-icon is-emerald" aria-hidden="true">✓</span><span id="audiobook-label-finished">{finished_label}</span></button>
          <button type="button" class="audiobook-action" id="audiobook-favorite" aria-pressed="false"><span class="audiobook-action-icon is-rose" aria-hidden="true">♥</span><span id="audiobook-label-favorite">Favorite</span></button>
          <button type="button" class="audiobook-action" id="audiobook-fix-match" data-book-match><span class="audiobook-action-icon is-blue" aria-hidden="true">{search_icon}</span><span>Fix match</span></button>
          <button type="button" class="audiobook-action" id="audiobook-set-cover" data-set-cover><span class="audiobook-action-icon is-blue" aria-hidden="true">{image_icon}</span><span>Set cover image</span></button>
          <button type="button" class="audiobook-action" id="audiobook-file-info" data-media-info data-info-url="{info_url}" aria-label="File information" title="File information"><span class="audiobook-action-icon is-sky" aria-hidden="true">{info_icon}</span><span>Audio &amp; file info</span></button>
        </div>
      </section>
      <section class="audiobook-tabs" id="audiobook-tabs" aria-label="Audiobook sections">
        <div class="audiobook-tabbar" id="audiobook-tabbar">
          <div class="audiobook-tablist" id="audiobook-tablist" role="tablist" aria-label="Audiobook sections">
            <button type="button" id="tab-btn-chapters" role="tab" aria-selected="true" aria-controls="panel-chapters" data-audiobook-tab="chapters" class="audiobook-tab is-active">Chapters <span class="audiobook-tab-count" id="chapter-count-pill">{chapter_total}</span></button>
            <button type="button" id="tab-btn-bookmarks" role="tab" aria-selected="false" aria-controls="panel-bookmarks" data-audiobook-tab="bookmarks" class="audiobook-tab">Bookmarks <span class="audiobook-tab-count audiobook-tab-count-quiet" id="bookmark-count-pill">0</span></button>
            <button type="button" id="tab-btn-specs" role="tab" aria-selected="false" aria-controls="panel-specs" data-audiobook-tab="specs" class="audiobook-tab">Tracks &amp; Facts</button>
          </div>
          <div class="audiobook-chapter-filter" id="chapter-filter-box">
            <input id="chapter-filter-input" type="search" placeholder="Filter chapters…" aria-label="Filter chapters">
          </div>
        </div>
        <div id="panel-chapters" role="tabpanel" aria-labelledby="tab-btn-chapters" class="audiobook-panel audiobook-chapter-list">
          {chapter_rows}
          <div class="audiobook-empty audiobook-filter-empty" id="audiobook-filter-empty" hidden>No chapters match that filter.</div>
        </div>
        <div id="panel-bookmarks" role="tabpanel" aria-labelledby="tab-btn-bookmarks" class="audiobook-panel" hidden>
          <div id="audiobook-bookmark-list"><div class="audiobook-empty" id="audiobook-bookmark-empty">No bookmarks yet. Click "Bookmark" in the player to save a timestamp.</div></div>
        </div>
        <div id="panel-specs" role="tabpanel" aria-labelledby="tab-btn-specs" class="audiobook-panel audiobook-facts-panel" hidden>
          <dl class="audiobook-facts" id="audiobook-facts">{fact_tiles}</dl>
          <div class="audiobook-source-track" id="audiobook-source-track"><div class="audiobook-fact-label" id="audiobook-source-track-label">Source Track</div><div class="audiobook-source-row" id="audiobook-source-row"><span class="audiobook-source-path" id="audiobook-source-path">{source_track}</span><span class="audiobook-source-duration tabular-nums" id="audiobook-source-duration">{duration_label}</span></div></div>
          <div class="audiobook-tracks" id="audiobook-tracks"><div class="audiobook-fact-label" id="audiobook-tracks-label">Tracks · {track_count}</div><ul id="audiobook-track-list">{track_items}</ul></div>
        </div>
      </section>
      {related_markup}
    </div>
  </div>
  <audio class="audiobook-audio" id="audiobook-audio" preload="metadata" src="{first_track}">Your browser does not support HTML audio.</audio>
</article>"#,
        book_title = html(&item.title),
        subtitle_markup = subtitle_markup,
        author_name = html(&item.author),
        duration = duration,
        saved_seconds = saved_seconds,
        tracks = html(&track_json),
        chapters = html(&chapter_json),
        cover = cover,
        active_number = active_number,
        chapter_total = chapters_label,
        play_icon = play_icon(),
        prev_icon = prev_icon(),
        back_icon = back_icon(),
        forward_icon = forward_icon(),
        next_icon = next_icon(),
        bookmark_icon = bookmark_icon(),
        volume_icon = volume_icon(),
        initial_title = html(active_title),
        narrator_line = narrator_line,
        duration_label = html(&duration_label),
        matched_markup = matched_markup,
        format_label = html(&format_label),
        item_id = html(&item_short_id),
        progress_label = html(&progress_label),
        byline = byline,
        genre_markup = genre_markup,
        description = description,
        watched_attr = if watched { "true" } else { "false" },
        finished_label = if watched { "Finished ✓" } else { "Mark finished" },
        search_icon = search_icon(),
        image_icon = image_icon(),
        info_url = html(&web_info_url(&item.id)),
        info_icon = crate::harbinger::info_button_icon(16),
        chapter_rows = chapter_rows,
        fact_tiles = fact_tiles,
        source_track = html(&source_track),
        track_count = track_count,
        track_items = track_items,
        related_markup = related_markup,
        first_track = html(first_track),
    )
}

fn play_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><polygon points="6 4 20 12 6 20 6 4"></polygon></svg>"#
}

fn prev_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M6 6h2v12H6zm3.5 6l8.5 6V6z"></path></svg>"#
}

fn next_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M6 18l8.5-6L6 6v12zM16 6v12h2V6h-2z"></path></svg>"#
}

fn back_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12.066 11.2a1 1 0 000 1.6l5.334 4A1 1 0 0019 16V8a1 1 0 00-1.6-.8l-5.333 4zM4.066 11.2a1 1 0 000 1.6l5.334 4A1 1 0 0011 16V8a1 1 0 00-1.6-.8l-5.334 4z"></path></svg>"#
}

fn forward_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M11.933 12.8a1 1 0 000-1.6L6.6 7.2A1 1 0 005 8v8a1 1 0 001.6.8l5.333-4zM19.933 12.8a1 1 0 000-1.6l-5.333-4A1 1 0 0013 8v8a1 1 0 001.6.8l5.333-4z"></path></svg>"#
}

fn bookmark_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 5a2 2 0 012-2h10a2 2 0 012 2v16l-7-3.5L5 21V5z"></path></svg>"#
}

fn volume_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><polygon points="11 5 6 9 2 9 2 15 6 15 11 19 11 5"></polygon><path d="M15.54 8.46a5 5 0 010 7.07"></path><path d="M19.07 4.93a10 10 0 010 14.14"></path></svg>"#
}

fn search_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M21 21l-6-6m2-5a7 7 0 11-14 0 7 7 0 0114 0z"></path></svg>"#
}

fn image_icon() -> &'static str {
    r#"<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="3" width="18" height="18" rx="2"></rect><circle cx="8.5" cy="8.5" r="1.5"></circle><polyline points="21 15 16 10 5 21"></polyline></svg>"#
}

fn clock_duration(seconds: f64) -> String {
    crate::harbinger::format_clock_seconds(seconds.max(0.0).round() as u64)
}

fn web_media_type(path: &std::path::Path) -> Option<(&'static str, &'static str)> {
    media_type(path)
        .or_else(|| crate::audiobookshelf::catalog::audio_mime(path).map(|mime| ("audio", mime)))
}

/// Whether `path` is a browsable media file for a library of `kind`: image
/// files for `images` libraries, video (plus audio for audiobook libraries)
/// otherwise.
fn web_library_media_type(kind: Option<&str>, include_audio: bool, path: &std::path::Path) -> bool {
    match kind {
        Some(kind) if crate::harbinger::images::is_image_library(kind) => {
            // An `images` library accepts image files and video containers;
            // per-item type is decided downstream.
            crate::harbinger::images::image_media_type(path).is_some() || media_type(path).is_some()
        }
        _ => web_media_type(path).is_some()
            && (include_audio || media_type(path).is_some()),
    }
}

pub(crate) async fn first_media_file(
    directory: &std::path::Path,
    include_audio: bool,
    kind: Option<&str>,
) -> Option<PathBuf> {
    let mut pending = vec![directory.to_path_buf()];
    while let Some(directory) = pending.pop() {
        let mut entries = tokio::fs::read_dir(directory).await.ok()?;
        let mut children = Vec::new();
        while let Ok(Some(entry)) = entries.next_entry().await {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let path = entry.path();
            let file_type = entry.file_type().await.ok()?;
            if file_type.is_file()
                && web_library_media_type(kind, include_audio, &path)
            {
                return Some(path);
            }
            if file_type.is_dir() {
                children.push(path);
            }
        }
        children.sort();
        pending.extend(children.into_iter().rev());
    }
    None
}

pub(crate) async fn media_file_count(
    directory: &std::path::Path,
    include_audio: bool,
    kind: Option<&str>,
) -> usize {
    let mut pending = vec![directory.to_path_buf()];
    let mut count = 0;
    while let Some(directory) = pending.pop() {
        let Ok(mut entries) = tokio::fs::read_dir(directory).await else {
            continue;
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            let Ok(file_type) = entry.file_type().await else {
                continue;
            };
            if file_type.is_dir() {
                pending.push(path);
            } else if file_type.is_file()
                && web_library_media_type(kind, include_audio, &path)
            {
                count += 1;
            }
        }
    }
    count
}

pub(crate) async fn web_stream(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    // Every stream addresses its media item by the same 7-char id as `/?id=`
    // and artwork. There is deliberately no library/path fallback: a filename
    // is not an item address (@rules.harbinger.media_artwork_ids).
    let Some(id) = query
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    web_stream_item(&s, id, query.track, method, headers).await
}

/// Stream a video/image item or one audiobook track, addressed by the item's
/// 7-char navigation id.
async fn web_stream_item(
    state: &AppState,
    id: &str,
    track: Option<usize>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    // `track` only exists for audiobooks; resolve that catalog directly.
    if let Some(track) = track {
        return web_stream_audiobook_track(state, id, Some(track), method, headers).await;
    }
    // Video and image items live in the in-memory media snapshot, so they
    // resolve without touching the audiobook catalog. This is the hot path for
    // movie/TV playback.
    if let Some(media) = media_for_nav_id(state, id) {
        return stream_file(&media, method, headers, false).await;
    }
    web_stream_audiobook_track(state, id, None, method, headers).await
}

/// Stream one audio track of an audiobook item (or its first track when the
/// caller did not name one).
async fn web_stream_audiobook_track(
    state: &AppState,
    id: &str,
    track: Option<usize>,
    method: Method,
    headers: HeaderMap,
) -> Response {
    // The catalog is already warm when the player page renders; a stale entry
    // answers immediately and refreshes in the background
    // (@rules.harbinger.interactive_priority).
    let catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    let Some(item) = catalog.find_item(id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file = match track {
        Some(index) => item.audio_files.iter().find(|file| file.index == index),
        None => item.audio_files.first(),
    };
    let Some(file) = file else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let media = Media {
        id: item.id.clone(),
        title: file.title.clone(),
        path: file.path.clone(),
        size: file.size,
        container: file
            .path
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("audio")
            .to_ascii_lowercase(),
        mime: file.mime.clone(),
        modified_at: 0,
        metadata_revision: item.updated_ms.max(0) as u64,
    };
    stream_file(&media, method, headers, false).await
}

pub(crate) async fn web_path(
    _state: &AppState,
    root: &std::path::Path,
    relative: &std::path::Path,
) -> Result<PathBuf, StatusCode> {
    let root = tokio::fs::canonicalize(root)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let path = tokio::fs::canonicalize(root.join(relative))
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    if path.starts_with(&root) {
        Ok(path)
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}

pub(crate) fn clean_relative_path(value: &str) -> Option<PathBuf> {
    let mut result = PathBuf::new();
    for component in PathBuf::from(value).components() {
        match component {
            Component::Normal(part) => result.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(result)
}

pub(crate) fn is_hidden_path(path: &std::path::Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with('.'))
}

pub(crate) fn contains_hidden_component(path: &std::path::Path) -> bool {
    path.components().any(|component| {
        matches!(component, Component::Normal(name) if name.to_str().is_some_and(|name| name.starts_with('.')))
    })
}

/// Lightweight background-work feed for the topbar indicator: the dashboard
/// owns the progress bars, this lets any page answer "is something running,
/// and how much is left?" without the full metrics payload.
pub(crate) async fn background_status(State(state): State<AppState>) -> Response {
    let work: Vec<serde_json::Value> = state
        .metrics
        .snapshot()
        .scans
        .iter()
        .map(|scan| {
            serde_json::json!({
                "key": scan.key,
                "library": scan.library,
                "phase": scan.phase,
                "processed": scan.processed,
                "total": scan.total,
            })
        })
        .collect();
    Json(serde_json::json!({ "work": work })).into_response()
}

pub(crate) async fn dashboard_stats(State(state): State<AppState>) -> Response {
    let snapshot = state.metrics.snapshot();
    let current = snapshot.latest.clone().unwrap_or_default();
    let generated_at = crate::clock::now_seconds();
    let config = state
        .config
        .lock()
        .map(|config| config.clone())
        .unwrap_or_else(|poison| poison.into_inner().clone());
    let library_count = config.libraries.len();
    let media = media_snapshot(&state);
    let media_count = media.len();
    let movies = config
        .libraries
        .iter()
        .filter(|library| library.kind == "movie")
        .map(|library| {
            media
                .iter()
                .filter(|item| {
                    library
                        .folders
                        .iter()
                        .any(|root| item.path.starts_with(root))
                })
                .count()
        })
        .sum::<usize>();
    let mut series = std::collections::BTreeSet::new();
    for (index, library) in config
        .libraries
        .iter()
        .enumerate()
        .filter(|(_, library)| library.kind == "tv")
    {
        for root in &library.folders {
            for item in media.iter().filter(|item| item.path.starts_with(root)) {
                series.insert((index, tv_show_title(root, &item.path)));
            }
        }
    }
    let audiobooks = crate::audiobookshelf::catalog::Catalog::cached(&state)
        .map(|catalog| {
            catalog
                .libraries
                .iter()
                .map(|library| library.items.len())
                .sum::<usize>()
        })
        .unwrap_or(0);
    let (markers_total, markers_last_24h) = state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            let total = db
                .query_row("SELECT COUNT(*) FROM media_markers", [], |row| {
                    row.get::<_, i64>(0)
                })
                .ok()?;
            let recent = db
                .query_row(
                    "SELECT COUNT(*) FROM media_markers WHERE created_at >= ?1",
                    [generated_at - 86_400],
                    |row| row.get::<_, i64>(0),
                )
                .ok()?;
            Some((total, recent))
        })
        .unwrap_or((0, 0));

    Json(serde_json::json!({
        "generated_at": generated_at,
        "current": current,
        "series": snapshot.series,
        "activities": snapshot.activities,
        "scans": snapshot.scans,
        "library": {
            "libraries": library_count,
            "media_items": media_count,
            "audiobooks": audiobooks,
            "movies": movies,
            "series": series.len(),
            "markers_total": markers_total,
            "markers_last_24h": markers_last_24h,
        },
        "disks": snapshot.disks,
    }))
    .into_response()
}

pub(crate) async fn web_index_redirect(
    headers: HeaderMap,
    surface: Option<axum::Extension<ListenerSurface>>,
) -> Response {
    if matches!(surface, Some(axum::Extension(ListenerSurface::Web))) {
        return Redirect::to("/").into_response();
    }
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.parse::<axum::http::uri::Authority>().ok())
        .map(|authority| authority.host().to_owned())
    else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let host = match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V6(_)) => format!("[{host}]"),
        _ => host,
    };
    Redirect::temporary(&format!("http://{host}:{WEB_UI_PORT}/")).into_response()
}

async fn timed_web_client(
    state: AppState,
    query: WebPath,
    request_path: String,
    headers: HeaderMap,
) -> Response {
    let started = Instant::now();
    let response = web_client(State(state), Query(query), headers).await;
    let elapsed_ms = started.elapsed().as_millis();
    if elapsed_ms > 250 {
        info!(tag = "hb", path = %request_path, elapsed_ms, "web client request completed");
    }
    response
}

pub(crate) async fn root_handler(
    State(s): State<AppState>,
    headers: HeaderMap,
    uri: Uri,
    Query(query): Query<WebPath>,
    surface: Option<axum::Extension<ListenerSurface>>,
) -> Response {
    if matches!(surface, Some(axum::Extension(ListenerSurface::Plex))) {
        return plex_root(&s).await;
    }
    // An empty path param is not a media selection: the client router treats
    // it as the (client-rendered) top-level grid, so serve the shell for it.
    let has_media_selection = query.library.is_some()
        || query.id.is_some()
        || query.path.as_deref().is_some_and(|path| !path.is_empty())
        || query.play.is_some()
        || query.episode.is_some();
    if matches!(surface, Some(axum::Extension(ListenerSurface::Web))) {
        if spa_shell_available(&headers) {
            return spa_shell_response();
        }
        return if has_media_selection {
            timed_web_client(s, query, uri.to_string(), headers).await
        } else {
            home_client(State(s), query.search).await
        };
    }
    let is_plex_client = headers.contains_key("X-Plex-Product")
        || headers.contains_key("X-Plex-Client-Identifier")
        || headers.contains_key("X-Plex-Token");
    let is_plex_query = plex_query_value(&uri, "X-Plex-Product").is_some()
        || plex_query_value(&uri, "X-Plex-Client-Identifier").is_some()
        || plex_query_value(&uri, "X-Plex-Token").is_some();
    if is_plex_client || is_plex_query {
        plex_root(&s).await
    } else if has_media_selection {
        timed_web_client(s, query, uri.to_string(), headers).await
    } else {
        home_client(State(s), query.search).await
    }
}

#[allow(dead_code)]
pub(crate) fn web_admin_exists(state: &AppState) -> bool {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM web_admin WHERE id = 1)",
                [],
                |row| row.get::<_, bool>(0),
            )
            .ok()
        })
        .unwrap_or(false)
}

pub(crate) fn users_exist(state: &AppState) -> bool {
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
                "SELECT EXISTS(SELECT 1 FROM users WHERE password_hash IS NOT NULL)",
                [],
                |row| row.get::<_, bool>(0),
            )
            .ok()
        })
        .unwrap_or(false)
}

/// Verify a password against the Harbinger administrator hash. Shared by the
/// web login and the Immich-compatible login (which asks for an email plus
/// the account password).
pub(crate) fn admin_password_valid(state: &AppState, password: &str) -> bool {
    let Some(hash) = state.db.lock().ok().and_then(|db| {
        db.query_row(
            "SELECT password_hash FROM web_admin WHERE id = 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
    }) else {
        return false;
    };
    let Ok(parsed) = PasswordHash::new(&hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub(crate) fn web_session_valid(state: &AppState, headers: &HeaderMap) -> bool {
    let token = session_cookie_token(headers).or_else(|| {
        headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .map(str::trim)
            .filter(|token| !token.is_empty())
    });
    let Some(token) = token else {
        return false;
    };
    let token_hash = hash_session_token(&token);
    let now = crate::clock::now_seconds();
    state
        .db
        .lock()
        .ok()
        .and_then(|db| {
            db.query_row(
        "SELECT EXISTS(SELECT 1 FROM web_sessions WHERE token_hash = ?1 AND expires_at > ?2)",
        (&token_hash, now), |row| row.get::<_, bool>(0)
    ).ok()
        })
        .unwrap_or(false)
}

pub(crate) async fn web_auth_gate(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    if matches!(
        request.extensions().get::<ListenerSurface>(),
        Some(ListenerSurface::Plex)
    ) {
        return next.run(request).await;
    }
    let path = request.uri().path();
    let plex_client = request.headers().contains_key("X-Plex-Product")
        || request.headers().contains_key("X-Plex-Client-Identifier")
        || request.headers().contains_key("X-Plex-Token")
        || plex_query_value(request.uri(), "X-Plex-Product").is_some()
        || plex_query_value(request.uri(), "X-Plex-Client-Identifier").is_some()
        || plex_query_value(request.uri(), "X-Plex-Token").is_some();
    let web_page = path == "/"
        || path == "/web"
        || path.starts_with("/web/")
        || path == "/settings"
        || path.starts_with("/settings/")
        || path == "/api"
        || path.starts_with("/api/");
    if !web_page || (path == "/" && plex_client) || path.starts_with("/auth") {
        return next.run(request).await;
    }
    // The retired connection probe lives in stale tabs from old builds and
    // polls /web/ping every 5 seconds; it clears its timer permanently on a
    // 404. Falling through to the router's 404 (instead of a 303 to /auth,
    // which fetch() would follow into sign-in-page spam) lets those tabs
    // silence themselves.
    if path == "/web/ping" {
        return next.run(request).await;
    }
    // First run: no account exists yet, so nothing can be signed in. Show the
    // setup page instead of the app shell, whose static chrome ("Sign out",
    // account menu) would otherwise imply an account that does not exist. A
    // stale cookie from another instance on the same host (cookies are scoped
    // by host, not port) must not make a fresh database look signed in.
    if !users_exist(&state) {
        if path == "/api" || path.starts_with("/api/") {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        return Redirect::to("/auth").into_response();
    }
    if !web_session_valid(&state, request.headers()) {
        // Fetch-based callers (the SPA polls the API) get a plain 401:
        // a 303 to /auth would be silently followed by fetch().
        if path == "/api" || path.starts_with("/api/") {
            return StatusCode::UNAUTHORIZED.into_response();
        }
        return Redirect::to("/auth").into_response();
    }
    next.run(request).await
}

pub(crate) async fn auth_page(State(state): State<AppState>) -> Response {
    let setup = !users_exist(&state);
    let (title, description, button) = if setup {
        (
            "Create administrator login",
            "Set a password for the Harbinger web interface.",
            "Create login",
        )
    } else {
        (
            "Sign in",
            "Sign in to manage your Harbinger server.",
            "Sign in",
        )
    };
    let action = if setup { "/auth/setup" } else { "/auth/login" };
    let confirm = if setup {
        r#"<label>Confirm password<input name="confirm_password" type="password" autocomplete="new-password" required></label>"#
    } else {
        ""
    };
    let body = format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><link rel="icon" href="/favicon.ico" sizes="any"><title>{title} · harbinger</title><style>body{{margin:0;min-height:100vh;display:grid;place-items:center;background:#0b1020;color:#f9fafb;font:16px system-ui}}main{{box-sizing:border-box;width:min(92vw,410px);padding:2rem;border:1px solid #374151;border-radius:1rem;background:#111827}}h1{{margin-top:0}}p{{color:#9ca3af}}form,label{{display:grid;gap:.7rem}}form{{gap:1rem}}input,button{{box-sizing:border-box;width:100%;padding:.8rem;border-radius:.5rem;font:inherit}}input{{border:1px solid #4b5563;background:#0b1020;color:white}}button{{border:0;background:#2563eb;color:white;font-weight:700;cursor:pointer}}</style></head><main><h1>{title}</h1><p>{description}</p><form method="post" action="{action}"><label>Administrator password<input name="password" type="password" minlength="8" autocomplete="{autocomplete}" required></label>{confirm}<button>{button}</button></form></main></html>"#,
        autocomplete = if setup {
            "new-password"
        } else {
            "current-password"
        }
    );
    Html(add_build_info_footer(body)).into_response()
}

pub(crate) async fn auth_setup(
    State(state): State<AppState>,
    Form(form): Form<AdminLoginForm>,
) -> Response {
    if form.password.len() < 8 || form.password != form.confirm_password || users_exist(&state) {
        return (
            StatusCode::BAD_REQUEST,
            "Setup is unavailable, passwords do not match, or the password is too short",
        )
            .into_response();
    }
    let salt = SaltString::generate(&mut OsRng);
    let Ok(hash) = Argon2::default().hash_password(form.password.as_bytes(), &salt) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let Ok(db) = state.db.lock() else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let _ = db.execute(
        "INSERT OR IGNORE INTO web_admin (id, password_hash) VALUES (1, ?1)",
        [hash.to_string()],
    );
    match db.execute(
        "INSERT OR IGNORE INTO users (id, name, username, password_hash, user_type) VALUES ('admin', 'Administrator', 'admin', ?1, 'admin')",
        [hash.to_string()],
    ) {
        Ok(1) => {}
        Ok(_) => {
            return (
                StatusCode::CONFLICT,
                "Administrator setup has already completed",
            )
                .into_response()
        }
        Err(_) => return StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
    drop(db);
    issue_web_session(&state)
}

pub(crate) async fn auth_login(
    State(state): State<AppState>,
    Form(form): Form<AdminLoginForm>,
) -> Response {
    let hash = state.db.lock().ok().and_then(|db| {
        db.query_row(
            "SELECT password_hash FROM web_admin WHERE id = 1",
            [],
            |row| row.get::<_, String>(0),
        )
        .ok()
    });
    let valid = hash
        .and_then(|hash| {
            PasswordHash::new(&hash).ok().map(|parsed| {
                Argon2::default()
                    .verify_password(form.password.as_bytes(), &parsed)
                    .is_ok()
            })
        })
        .unwrap_or(false);
    if !valid {
        return (
            StatusCode::UNAUTHORIZED,
            Html("<p>Incorrect password. <a href=\"/auth\">Try again</a></p>"),
        )
            .into_response();
    }
    issue_web_session(&state)
}

pub(crate) async fn auth_logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = session_cookie_token(&headers) {
        let token_hash = hash_session_token(&token);
        if let Ok(db) = state.db.lock() {
            let _ = db.execute(
                "DELETE FROM web_sessions WHERE token_hash = ?1",
                [&token_hash],
            );
        }
    }
    let mut response = Redirect::to("/auth").into_response();
    if let Ok(value) = HeaderValue::from_str(&session_cookie_header(None)) {
        response.headers_mut().insert(header::SET_COOKIE, value);
    }
    response
}

pub(crate) async fn stream_for_id(
    s: AppState,
    id: String,
    method: Method,
    headers: HeaderMap,
) -> Response {
    let Some(media) = find_media(&s, &id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    stream_file(&media, method, headers, false).await
}

// ============================================================================
// /api/web/* — JSON data layer for the client-side SPA
//
// The static shell (web/index.html) + web/app.js fetch these endpoints and
// render the views client-side. The data is computed with the same catalog,
// config, and cross-reference helpers as the legacy HTML paths so the two can
// never disagree. The playback watch page is intentionally absent: it stays
// on the in-page HTML path, and endpoints below answer 404 for it so the
// client router falls back.
// ============================================================================

/// A photo's card subtitle: its EXIF taken date (date only — EXIF dates are
/// camera-local and carry no timezone), or nothing when the file has not
/// been indexed yet.
fn photo_card_date(taken_at: i64) -> Option<String> {
    (taken_at > 0)
        .then(|| {
            chrono::DateTime::from_timestamp(taken_at, 0)
                .map(|date| date.format("%Y-%m-%d").to_string())
                .unwrap_or_default()
        })
        .filter(|date| !date.is_empty())
}

/// Card JSON for a media item (movie/TV/episode) — the client-side counterpart
/// of `media_card_render`.
fn media_card_json(
    state: &AppState,
    media: &Media,
    library: &ConfigLibrary,
    metadata: Option<&serde_json::Value>,
    image: Option<&crate::harbinger::images::ImageInfo>,
    root: &std::path::Path,
    library_index: usize,
    show_remove_from_continue: bool,
) -> serde_json::Value {
    let folder_index = library
        .folders
        .iter()
        .position(|folder| folder == root)
        .unwrap_or_default();
    let folder_query = (folder_index > 0)
        .then(|| format!("folder={folder_index}&"))
        .unwrap_or_default();
    let tv = library.kind == "tv";
    // Per-item: an item in an `images` library is a photo only if it is an
    // actual image file; a video living there is a normal media item (watch
    // page, progress, cross-references) rather than a photo. This drives the
    // card *kind* and its photo-specific fields.
    let is_photo = crate::harbinger::images::is_image_library(&library.kind)
        && crate::harbinger::images::is_image_item(&media.path);
    // Item hrefs stay id-only: the SPA preserves the clicked-from library
    // context in the URL on navigation
    // (@rules.harbinger.library_context_nav). Item pages are server-rendered,
    // so the library view does not claim them.
    let href = if tv {
        tv_show_href(&folder_query, library_index + 1, root, media)
    } else {
        format!(
            "/?{folder_query}id={}",
            url_encode(&crate::media_store::short_id(&media.id))
        )
    };
    let title = if tv {
        metadata
            .and_then(|item| item.get("name"))
            .and_then(serde_json::Value::as_str)
            .filter(|title| !title.is_empty())
            .map(str::to_owned)
            .or_else(|| {
                media
                    .path
                    .strip_prefix(root)
                    .ok()?
                    .components()
                    .next()
                    .map(|component| component.as_os_str().to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| media.title.clone())
    } else {
        metadata
            .and_then(|item| item.get("title"))
            .and_then(serde_json::Value::as_str)
            .filter(|title| !title.is_empty())
            .unwrap_or(&media.title)
            .to_owned()
    };
    let year = metadata
        .and_then(|item| item.get("year"))
        .and_then(serde_json::Value::as_str)
        .and_then(release_year)
        .or_else(|| {
            metadata
                .and_then(|item| item.get("release_date"))
                .and_then(serde_json::Value::as_str)
                .and_then(release_year)
        })
        .or_else(|| title_year(&title))
        .or_else(|| title_year(&media.title));
    let is_image = is_photo;
    let (subtitle, details) = if tv {
        tv_episode_card_labels(root, &media.path, metadata)
    } else if is_image {
        // Photos have no release metadata: the EXIF taken date is their
        // human-readable "when" on the card.
        (image.and_then(|info| photo_card_date(info.taken_at)), None)
    } else {
        year.map(|year| year.to_string())
            .map(|year| (Some(year), None))
            .unwrap_or_default()
    };
    let related = if is_image {
        // Photos are not video works: they never cross-reference movies.
        Vec::new()
    } else {
        let identity = if tv {
            let show_path = media
                .path
                .components()
                .next()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .unwrap_or_default();
            crate::harbinger::cross_reference::tv_identity(library_index, &show_path, &title, year)
        } else {
            crate::harbinger::cross_reference::movie_identity(
                library_index,
                &media.path.to_string_lossy(),
                &title,
                year,
            )
        };
        crate::harbinger::cross_reference::links_for(state, &identity)
    };
    let progress = metadata.map(media_card_progress).unwrap_or_default();
    let watched = progress >= 0.999;
    let card_path = media
        .path
        .strip_prefix(root)
        .ok()
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_else(|| media.title.clone());
    let watch_key = if tv {
        media
            .path
            .components()
            .next()
            .map(|component| component.as_os_str().to_string_lossy().into_owned())
            .unwrap_or_else(|| card_path.clone())
    } else {
        card_path.clone()
    };
    let allow_metadata_actions = is_metadata_library(&library.kind);
    let allow_cover_upload = !is_audiobook_library(&library.kind);
    let metadata_action_path = if allow_metadata_actions {
        let action_path = if tv {
            media
                .path
                .components()
                .next()
                .map(|component| std::path::PathBuf::from(component.as_os_str()))
                .unwrap_or_default()
        } else {
            media
                .path
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| media.path.clone())
        };
        serde_json::json!({
            "library": library_index,
            "path": action_path.to_string_lossy(),
        })
    } else {
        serde_json::Value::Null
    };
    serde_json::json!({
        "key": crate::media_store::short_id(&media.id),
        "kind": if tv { "tv" } else if is_image { "image" } else { "media" },
        // A video living in an images library is marked so the client can
        // badge its thumbnail with a play button (photos never get one).
        "videoBadge": crate::harbinger::images::is_image_library(&library.kind) && !is_image,
        "mediaId": crate::media_store::short_id(&media.id),
        "href": href,
        "title": title,
        "subtitle": subtitle,
        "details": details,
        "cover": media_cover_url(&media.id),
        // While this library's artwork work is running, cover-less cards say
        // "refreshing" instead of "unavailable" (client placeholder text).
        "backgroundWork": crate::harbinger::library_artwork_work_active(state, library_index),
        "progress": progress,
        "watched": watched,
        "unwatched": null,
        "library": library_index,
        "folder": folder_index,
        "path": card_path,
        "watchScope": "item",
        "watchKey": watch_key,
        "actions": {
            "info": true,
            "watched": !is_image,
            "removeFromContinue": show_remove_from_continue,
            "setCover": allow_cover_upload,
            "match": null,
            "metadata": metadata_action_path,
        },
        "related": crate::harbinger::cross_reference::links_json(&related),
    })
}

/// Card JSON for a TV show (top-level TV grid) — mirrors the show card in
/// `web_client`.
fn show_card_json(
    state: &AppState,
    show: &crate::harbinger::PlexTvShowGroup,
    library: &ConfigLibrary,
    section_metadata: &HashMap<String, serde_json::Value>,
    library_index: usize,
) -> Option<serde_json::Value> {
    let representative = show.episodes.iter().max_by_key(|episode| {
        section_metadata
            .get(&episode.id)
            .and_then(|metadata| metadata.get("mplex_last_viewed_at"))
            .and_then(serde_json::Value::as_i64)
            .unwrap_or_default()
    })?;
    let source_root = library
        .folders
        .iter()
        .find(|root| representative.path.starts_with(root))?;
    let show_path = representative.path.strip_prefix(source_root).ok()?.components().next()?;
    let show_path_buf = std::path::PathBuf::from(show_path.as_os_str());
    let folder_index = library
        .folders
        .iter()
        .position(|root| representative.path.starts_with(root))
        .unwrap_or_default();
    let folder_query = (folder_index > 0)
        .then(|| format!("folder={folder_index}&"))
        .unwrap_or_default();
    let href = tv_show_href(&folder_query, library_index + 1, source_root, representative);
    let progress = average_media_progress(&show.episodes, section_metadata);
    let unwatched = unwatched_episode_count(
        &show.episodes,
        &library.folders,
        section_metadata,
    );
    let season_count = show
        .episodes
        .iter()
        .filter_map(|episode| {
            library
                .folders
                .iter()
                .find(|root| episode.path.starts_with(root))
                .and_then(|root| tv_season_number(root, &episode.path))
        })
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    let season_label = format!(
        "{season_count} season{}",
        if season_count == 1 { "" } else { "s" }
    );
    let show_path_lossy = show_path_buf.to_string_lossy();
    let show_year = identity_year(section_metadata, &representative.id, &show.title);
    let related = crate::harbinger::cross_reference::links_for(
        state,
        &crate::harbinger::cross_reference::tv_identity(
            library_index,
            &show_path_lossy,
            &show.title,
            show_year,
        ),
    );
    Some(serde_json::json!({
        "key": crate::media_store::short_id(&representative.id),
        "kind": "show",
        "mediaId": crate::media_store::short_id(&representative.id),
        "href": href,
        "title": show.title,
        "subtitle": season_label,
        "details": null,
        "cover": media_cover_url(&representative.id),
        "progress": progress,
        "watched": unwatched == 0 && !show.episodes.is_empty(),
        "unwatched": unwatched,
        "library": library_index,
        "folder": folder_index,
        "path": show_path_buf.to_string_lossy().into_owned(),
        "watchScope": "show",
        "watchKey": show_path_lossy.into_owned(),
        "actions": {
            "info": true,
            "watched": false,
            "removeFromContinue": false,
            "setCover": true,
            "match": null,
            "metadata": { "library": library_index, "path": show_path_buf.to_string_lossy() },
        },
        "related": crate::harbinger::cross_reference::links_json(&related),
    }))
}

/// Folder card JSON — mirrors `folder_card`.
pub(crate) fn folder_card_json(
    name: &str,
    relative: &std::path::Path,
    library: Option<usize>,
    folder: Option<usize>,
    preview_id: Option<&str>,
    cover_id: Option<&str>,
    banner_id: Option<&str>,
    media_count: usize,
) -> serde_json::Value {
    let location_query = format!(
        "{}{}",
        library
            .map(|index| format!("library={index}&"))
            .unwrap_or_default(),
        folder
            .map(|index| format!("folder={index}&"))
            .unwrap_or_default()
    );
    serde_json::json!({
        "kind": "folder",
        "name": name,
        "href": format!("/?{}path={}", location_query, url_encode(&relative.to_string_lossy())),
        "mediaCount": media_count,
        // The folder's preview plays by media id like every other stream
        // (@rules.harbinger.media_artwork_ids).
        "preview": preview_id.map(web_stream_url),
        // The preview card's still comes from the same server-side cover URL
        // the SSR card uses — poster or generated frame grab, never a
        // client-side seek.
        "previewCover": preview_id.map(|id| item_artwork_url(id, "cover")),
        // Folder artwork is addressed by a media id in the folder
        // (@rules.harbinger.media_artwork_ids).
        "cover": cover_id.map(|id| item_artwork_url(id, "cover")),
        "banner": banner_id.map(|id| item_artwork_url(id, "banner")),
    })
}

/// Card JSON for an audiobook catalog item — mirrors `audiobook_media_card`.
fn audiobook_card_json(
    state: &AppState,
    item: &crate::audiobookshelf::catalog::Item,
    relative: &std::path::Path,
    library_index: usize,
    folder: Option<usize>,
    saved_progress: (i64, Option<i64>, bool),
) -> serde_json::Value {
    // The navigation id addresses the page (the same id that names the
    // stored object directory); the stable id addresses the cover
    // (@rules.harbinger.media_artwork_ids).
    let href = format!(
        "/?id={}",
        url_encode(&crate::media_store::short_id(&item.id))
    );
    let mut details_parts = Vec::new();
    if !item.metadata.series.is_empty() {
        details_parts.push(
            item.metadata
                .series
                .iter()
                .map(|series| crate::harbinger::library_sort::series_label(series))
                .collect::<Vec<_>>()
                .join(", "),
        );
    }
    if !item.metadata.narrators.is_empty() {
        details_parts.push(format!(
            "Narrated by {}",
            item.metadata.narrators.join(", ")
        ));
    }
    let details = details_parts.join(" · ");
    let cover = item_artwork_url_with_version(&item.id, "cover", item.cover_version);
    let (position, duration, watched) = saved_progress;
    let progress = if watched {
        1.0
    } else {
        match duration {
            Some(duration) if duration > 0 => (position as f64 / duration as f64).clamp(0.0, 1.0),
            _ => 0.0,
        }
    };
    let related = crate::harbinger::cross_reference::links_for(
        state,
        &crate::harbinger::cross_reference::audiobook_identity(library_index, item),
    );
    serde_json::json!({
        "key": crate::media_store::short_id(&item.id),
        "kind": "audiobook",
        "itemId": crate::media_store::short_id(&item.id),
        "href": href,
        "title": item.title,
        "subtitle": item.author,
        "details": (!details.is_empty()).then_some(details),
        "cover": cover,
        "progress": progress,
        "watched": watched,
        "unwatched": watched.then_some(0usize),
        "library": library_index,
        "folder": folder,
        "path": relative.to_string_lossy().into_owned(),
        "watchScope": "audiobook",
        "watchKey": relative.to_string_lossy().into_owned(),
        "actions": {
            "info": true,
            "watched": true,
            "removeFromContinue": !watched && position > 0,
            "setCover": true,
            "match": "audiobook",
            "metadata": null,
        },
        "related": crate::harbinger::cross_reference::links_json(&related),
    })
}

/// Live search results as JSON (video + books + audiobooks) — the
/// client-side counterpart of `web_search_results_markup`.
async fn web_api_search_results(
    state: &AppState,
    config: &Config,
    media_index: &[Media],
    metadata_by_library: &[HashMap<String, serde_json::Value>],
    user_id: &str,
    query: &str,
) -> Vec<serde_json::Value> {
    let needle = query.to_lowercase();
    let mut results = Vec::new();
    let mut seen_paths = std::collections::HashSet::new();
    for hit in search_media_matches(
        &config.libraries,
        metadata_by_library,
        media_index,
        &needle,
        &mut seen_paths,
    ) {
        results.push(media_card_json(
            state,
            hit.media,
            hit.library,
            hit.metadata,
            None,
            hit.root,
            hit.library_index,
            false,
        ));
    }
    let book_catalog = crate::books::catalog::Catalog::load_async(state).await;
    results.extend(crate::books::api::search_works_json(
        state,
        user_id,
        query,
        &book_catalog,
    ));
    let audiobook_catalog = crate::audiobookshelf::catalog::Catalog::load_async(state).await;
    let progress_map = audiobook_progress_map(state);
    for library in &audiobook_catalog.libraries {
        for item in &library.items {
            if !audiobook_item_matches(item, &needle) {
                continue;
            }
            let canonical = std::fs::canonicalize(&item.path).unwrap_or_else(|_| item.path.clone());
            if !seen_paths.insert(canonical) {
                continue;
            }
            let (folder_index, relative) = library
                .folders
                .iter()
                .enumerate()
                .find_map(|(index, folder)| {
                    item.path
                        .strip_prefix(std::path::Path::new(&folder.full_path))
                        .ok()
                        .map(|path| (index, path.to_path_buf()))
                })
                .unwrap_or_else(|| (0, std::path::PathBuf::from(&item.rel_path)));
            let saved_progress = progress_map.get(&item.id).copied().unwrap_or((0, None, false));
            results.push(audiobook_card_json(
                state,
                item,
                &relative,
                library.source_index,
                (folder_index > 0).then_some(folder_index),
                saved_progress,
            ));
        }
    }
    results
}

#[derive(Deserialize)]
pub(crate) struct WebApiHomeQuery {
    pub(crate) search: Option<String>,
}

/// `GET /api/web/home` — home page data: libraries, continue watching,
/// recently added, and live search results.
pub(crate) async fn api_web_home(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(query): Query<WebApiHomeQuery>,
) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let media_index = media_snapshot(&state);
    let metadata_by_library: Vec<HashMap<String, serde_json::Value>> = config
        .libraries
        .iter()
        .enumerate()
        .map(|(index, _)| plex_section_metadata(&state, index + 1))
        .collect();

    let mut libraries = Vec::new();
    for (index, library) in config.libraries.iter().enumerate() {
        if !library.enabled {
            continue;
        }
        let artwork = library_artwork(&state, library, index)
            .await
            .map(|covers| {
                let banner = covers.first().cloned();
                serde_json::json!({ "covers": covers, "banner": banner })
            })
            .unwrap_or(serde_json::Value::Null);
        libraries.push(serde_json::json!({
            "id": index,
            "name": library.name,
            "kind": library.kind,
            "label": library_kind_label(&library.kind),
            "emoji": library_kind_emoji(&library.kind),
            "href": format!("/?library={index}"),
            "folders": library.folders.len(),
            "artwork": artwork,
        }));
    }

    let user_id = crate::books::progress::web_user_id(&state, &headers);
    let (continue_items, recent_items) =
        home_shelves_data(&state, &config, &media_index[..]).await;
    let (continue_listening_cards, continue_reading_cards) =
        home_book_continue_shelves(&state, &config, &user_id);
    // Photos can surface on the home shelves; batch their EXIF taken dates
    // once so the card subtitles don't fan out per item.
    let home_image_ids: Vec<String> = continue_items
        .iter()
        .chain(recent_items.iter())
        .filter(|item| config.libraries[item.library_index].kind == "images")
        .map(|item| item.media.id.clone())
        .collect();
    let home_image_infos = crate::harbinger::images::image_info_batch(&state, &home_image_ids);
    let continue_cards: Vec<serde_json::Value> = continue_items
        .iter()
        .map(|item| {
            media_card_json(
                &state,
                &item.media,
                &config.libraries[item.library_index],
                metadata_by_library
                    .get(item.library_index)
                    .and_then(|items| items.get(&item.media.id)),
                home_image_infos.get(&item.media.id),
                &item.root,
                item.library_index,
                true,
            )
        })
        .collect();
    let mut recent_cards: Vec<serde_json::Value> = recent_items
        .iter()
        .map(|item| {
            media_card_json(
                &state,
                &item.media,
                &config.libraries[item.library_index],
                metadata_by_library
                    .get(item.library_index)
                    .and_then(|items| items.get(&item.media.id)),
                home_image_infos.get(&item.media.id),
                &item.root,
                item.library_index,
                false,
            )
        })
        .collect();
    if recent_cards.len() < crate::harbinger::WEB_HOME_SHELF_LIMIT {
        recent_cards.extend(crate::books::api::recent_works_json(
            &state,
            &user_id,
            crate::harbinger::WEB_HOME_SHELF_LIMIT - recent_cards.len(),
        ));
    }

    let search = match query.search.as_deref().unwrap_or_default().trim() {
        query if query.is_empty() => serde_json::Value::Null,
        query => serde_json::json!({
            "query": query,
            "results": web_api_search_results(
                &state,
                &config,
                &media_index[..],
                &metadata_by_library,
                &user_id,
                query,
            )
            .await,
        }),
    };

    Json(serde_json::json!({
        "libraries": libraries,
        "continueWatching": continue_cards,
        "continueListening": continue_listening_cards,
        "continueReading": continue_reading_cards,
        "recentlyAdded": recent_cards,
        "search": search,
    }))
    .into_response()
}

/// `GET /api/web/library` — library grid data for every media kind: movie
/// top-level and folder browsing, TV show grid, book work grid, and audiobook
/// item grid. Watch pages, readers, overviews, audiobook details, and TV
/// show/season views answer 404 so the client router falls back to the
/// in-page HTML path.
pub(crate) async fn api_web_library(
    State(s): State<AppState>,
    headers: HeaderMap,
    Query(mut query): Query<WebPath>,
) -> Response {
    if query.play.is_some()
        || query.episode.is_some()
        || query.chapter.is_some()
        || query.at.is_some()
        || query.char_offset.is_some()
        || query.last.is_some()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    if query.view.is_some() || query.season.is_some() {
        return StatusCode::NOT_FOUND.into_response();
    }
    if let Some(id) = query.id.clone() {
        // Media ids are watch pages, book ids belong to /api/web/books.
        let _ = media_for_item_id(&s, &id);
        return StatusCode::NOT_FOUND.into_response();
    }
    if query.library.is_none() {
        query.library = s
            .config
            .lock()
            .ok()
            .and_then(|config| (!config.libraries.is_empty()).then_some(0));
    }
    let Some(library_index) = query.library else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(library) = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(library_index).cloned())
        .filter(|library| library.enabled)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let relative = match clean_relative_path(query.path.as_deref().unwrap_or("")) {
        Some(path) => path,
        None => return StatusCode::BAD_REQUEST.into_response(),
    };
    if contains_hidden_component(&relative) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let sort_mode = crate::harbinger::library_sort::LibrarySort::parse(query.sort.as_deref());
    let offset = query.offset.unwrap_or(0);
    match library.kind.as_str() {
        "books" => {
            return api_web_book_grid(
                &s,
                &headers,
                &query,
                &library,
                library_index,
                &relative,
                sort_mode,
                offset,
            )
            .await;
        }
        "audiobooks" => {
            return api_web_audiobook_grid(
                &s,
                &query,
                &library,
                library_index,
                sort_mode,
                offset,
            )
            .await;
        }
        _ => {}
    }
    let tv = library.kind == "tv";
    // Any TV path is a show or season view (HTML); only the TV top level is a grid.
    if tv && !relative.as_os_str().is_empty() {
        return StatusCode::NOT_FOUND.into_response();
    }
    let library_root = selected_library_folder_root(&s, Some(library_index), query.folder);
    let requested_path = match web_path(&s, &library_root, &relative).await {
        Ok(path) => path,
        Err(status) => return status.into_response(),
    };
    if !requested_path.is_dir() {
        // A movie file path is the watch page.
        return StatusCode::NOT_FOUND.into_response();
    }
    let directory = requested_path;
    let media_index = media_snapshot(&s);
    let section_metadata = plex_section_metadata(&s, library_index + 1);
    let sidecar_mode = s
        .config
        .lock()
        .is_ok_and(|config| config.metadata_storage == "media");

    let mut items: Vec<serde_json::Value> = Vec::new();
    let has_more: bool;
    let mut timeline: Option<serde_json::Value> = None;

    let media_sort_key = |item: &Media| {
        media_library_sort_key(item, &section_metadata).with_size(item.size)
    };

    if tv {
        let mut media: Vec<&Media> = media_index
            .iter()
            .filter(|item| media_in_library(item, &library))
            .collect();
        let mut seen_paths = std::collections::HashSet::new();
        media.retain(|item| seen_paths.insert(item.path.clone()));
        crate::harbinger::library_sort::sort_items(&mut media, sort_mode, |item| {
            media_sort_key(*item)
        });
        let mut shows = plex_tv_show_groups(
            library_index + 1,
            &library.folders,
            media.iter().copied(),
        );
        crate::harbinger::library_sort::sort_items(&mut shows, sort_mode, |show| {
            show_library_sort_key(show, &library.folders, &section_metadata)
                .with_size(show.episodes.iter().map(|episode| episode.size).sum())
        });
        let (range, more) = library_page_bounds(shows.len(), offset);
        has_more = more;
        for show in &shows[range] {
            if let Some(card) =
                show_card_json(&s, show, &library, &section_metadata, library_index)
            {
                items.push(card);
            }
        }
    } else if relative.as_os_str().is_empty() {
        let mut media: Vec<Media> = media_index
            .iter()
            .filter(|item| media_in_library(item, &library))
            .cloned()
            .collect();
        let mut seen_paths = std::collections::HashSet::new();
        media.retain(|item| seen_paths.insert(item.path.clone()));
        let is_images = crate::harbinger::images::is_image_library(&library.kind);
        // Photos: batch the library's EXIF index once so the sort keys (taken
        // date, indexed date) and card subtitles don't fan out per item.
        let image_infos: std::collections::HashMap<
            String,
            crate::harbinger::images::ImageInfo,
        > = if is_images {
            let ids: Vec<String> = media.iter().map(|item| item.id.clone()).collect();
            crate::harbinger::images::image_info_batch(&s, &ids)
        } else {
            std::collections::HashMap::new()
        };
        if is_images {
            sort_image_media(&mut media, &image_infos, sort_mode);
        } else {
            crate::harbinger::library_sort::sort_items(&mut media, sort_mode, &media_sort_key);
        }
        // Date-sorted image grids carry the month timeline for the client's
        // right-edge rail; every other grid answers null.
        if is_images && sort_mode == crate::harbinger::library_sort::LibrarySort::Published {
            timeline = image_timeline_points(&media, &image_infos);
            tracing::info!(
                tag = "hb",
                library = %library.name,
                items = media.len(),
                points = timeline
                    .as_ref()
                    .and_then(|value| value.as_array())
                    .map_or(0, |points| points.len()),
                "image grid date timeline computed"
            );
        }
        let (range, more) = library_page_bounds(media.len(), offset);
        has_more = more;
        for media_item in &media[range] {
            let Some(source_root) = library
                .folders
                .iter()
                .find(|root| media_item.path.starts_with(root))
            else {
                continue;
            };
            items.push(media_card_json(
                &s,
                media_item,
                &library,
                section_metadata.get(&media_item.id),
                image_infos.get(&media_item.id),
                source_root,
                library_index,
                false,
            ));
        }
    } else {
        // Movie folder browsing: subfolder cards + media cards.
        let mut directories = Vec::new();
        let mut files = Vec::new();
        let mut entries = match tokio::fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(_) => return StatusCode::NOT_FOUND.into_response(),
        };
        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            let Ok(file_type) = entry.file_type().await else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with('.') {
                continue;
            }
            let child_relative = relative.join(&name);
            if file_type.is_dir() {
                directories.push((name, child_relative));
            } else if file_type.is_file()
                && web_library_media_type(Some(library.kind.as_str()), false, &path)
            {
                files.push((child_relative, path));
            }
        }
        directories.sort_by_key(|(name, _)| name.to_ascii_lowercase());
        files.sort_by_key(|(relative, _)| relative.to_string_lossy().to_lowercase());
        // Folders list first, then files, paginated one window at a time
        // (`@rules.harbinger.library_infinite_scroll`).
        let total = directories.len() + files.len();
        let (range, more) = library_page_bounds(total, offset);
        has_more = more;
        let dir_total = directories.len();
        let dir_end = range.end.min(dir_total);
        let dir_range = range.start..dir_end;
        let file_range = range.start.saturating_sub(dir_total)
            ..range.end.saturating_sub(dir_total);
        for (name, child_relative) in &directories[dir_range.clone()] {
            let folder_path = directory.join(name);
            let media_count =
                media_file_count(&folder_path, false, Some(library.kind.as_str())).await;
            if media_count == 0 {
                continue;
            }
            let preview = first_media_file(&folder_path, false, Some(library.kind.as_str()))
                .await
                .and_then(|path| path.strip_prefix(&library_root).ok().map(PathBuf::from));
            let preview_id = preview_media_id(&media_index, &library_root, preview.as_deref());
            let cover_id = (sidecar_mode
                && tokio::fs::metadata(folder_path.join(".hbgr/cover.jpg"))
                    .await
                    .is_ok())
            .then(|| representative_media_id(&media_index, &folder_path))
            .flatten();
            let banner_id = (sidecar_mode
                && tokio::fs::metadata(folder_path.join(".hbgr/banner.jpg"))
                    .await
                    .is_ok())
            .then(|| representative_media_id(&media_index, &folder_path))
            .flatten();
            items.push(folder_card_json(
                name,
                child_relative,
                Some(library_index),
                query.folder,
                preview_id.as_deref(),
                cover_id.as_deref(),
                banner_id.as_deref(),
                media_count,
            ));
        }
        for (child_relative, _path) in &files[file_range.clone()] {
            if let Some(media) =
                web_media_for_relative(&s, &library_root, child_relative).await
            {
                let source_root = library
                    .folders
                    .iter()
                    .find(|root| media.path.starts_with(root))
                    .unwrap_or(&library_root);
                items.push(media_card_json(
                    &s,
                    &media,
                    &library,
                    section_metadata.get(&media.id),
                    None,
                    source_root,
                    library_index,
                    false,
                ));
            }
        }
    }

    let mut breadcrumbs = Vec::new();
    let prefix = format!("library={library_index}&");
    let mut current = std::path::PathBuf::new();
    for component in relative.components() {
        if let std::path::Component::Normal(name) = component {
            current.push(name);
            breadcrumbs.push(serde_json::json!({
                "label": name.to_string_lossy(),
                "href": format!("/?{}path={}", prefix, url_encode(&current.to_string_lossy())),
            }));
        }
    }

    library_grid_response(
        &library,
        library_index,
        breadcrumbs,
        items,
        sort_mode,
        has_more,
        offset,
        timeline,
    )
}

/// Shared JSON shape for every kind of /api/web/library grid answer.
/// `timeline` is only answered for date-sorted image grids (the client's
/// right-edge rail); every other grid carries null.
fn library_grid_value(
    library: &ConfigLibrary,
    library_index: usize,
    breadcrumbs: Vec<serde_json::Value>,
    items: Vec<serde_json::Value>,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    has_more: bool,
    offset: usize,
    timeline: Option<serde_json::Value>,
) -> serde_json::Value {
    let options = crate::harbinger::library_sort::LibrarySort::options(&library.kind)
        .iter()
        .map(|option| option.value())
        .collect::<Vec<_>>();
    serde_json::json!({
        "view": "grid",
        "library": { "id": library_index, "name": library.name, "kind": library.kind },
        "breadcrumbs": breadcrumbs,
        "items": items,
        "sort": {
            "current": sort_mode.value(),
            "options": options,
        },
        "nextOffset": has_more.then(|| offset + crate::harbinger::WEB_LIBRARY_PAGE_SIZE),
        "timeline": timeline,
    })
}

fn library_grid_response(
    library: &ConfigLibrary,
    library_index: usize,
    breadcrumbs: Vec<serde_json::Value>,
    items: Vec<serde_json::Value>,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    has_more: bool,
    offset: usize,
    timeline: Option<serde_json::Value>,
) -> Response {
    Json(library_grid_value(
        library,
        library_index,
        breadcrumbs,
        items,
        sort_mode,
        has_more,
        offset,
        timeline,
    ))
    .into_response()
}

/// How many times show-page visits may schedule one background re-match for
/// the same show per process. The budget bounds recovery for shows that
/// genuinely have no match so repeated visits never keep searching TMDB
/// (@rules.harbinger.interactive_priority: refresh work is scheduled,
/// coalesced, and bounded).
pub(crate) const SHOW_PAGE_REMATCH_MAX_ATTEMPTS: u32 = 2;

pub(crate) fn show_page_rematch_in_flight() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static IN_FLIGHT: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::OnceLock::new();
    IN_FLIGHT.get_or_init(|| std::sync::Mutex::new(std::collections::HashSet::new()))
}

pub(crate) fn show_page_rematch_attempts() -> &'static std::sync::Mutex<std::collections::HashMap<String, u32>>
{
    static ATTEMPTS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, u32>>> =
        std::sync::OnceLock::new();
    ATTEMPTS.get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()))
}

/// Clears the in-flight entry when a recovery task finishes, even if it
/// unwinds, so a show never stays permanently un-recoverable.
struct ShowRecoveryGuard(String);

impl Drop for ShowRecoveryGuard {
    fn drop(&mut self) {
        if let Ok(mut in_flight) = show_page_rematch_in_flight().lock() {
            in_flight.remove(&self.0);
        }
    }
}

/// The show-page recovery trigger: when a show page renders without a matched
/// show record, schedule a bounded background re-match of that one show. The
/// page itself answers immediately with the fallback data (@rules.harbinger.interactive_priority);
/// the match runs in the background through the normal single-group scan path,
/// which writes the show record and marks the recovery ledger. Coalesced by
/// the in-flight set and bounded by the per-show attempt budget.
pub(crate) fn schedule_tv_show_recovery(
    state: &AppState,
    library_id: usize,
    show_id: &str,
    show_folder: &std::path::Path,
) -> bool {
    let has_token = state.config.lock().is_ok_and(|config| {
        config
            .tmdb_bearer_token
            .as_deref()
            .is_some_and(|token| !token.is_empty())
    });
    if !has_token {
        return false;
    }
    let Ok(mut in_flight) = show_page_rematch_in_flight().lock() else {
        return false;
    };
    if in_flight.contains(show_id) {
        return false;
    }
    let Ok(mut attempts) = show_page_rematch_attempts().lock() else {
        return false;
    };
    let used = attempts.get(show_id).copied().unwrap_or(0);
    if used >= SHOW_PAGE_REMATCH_MAX_ATTEMPTS {
        return false;
    }
    attempts.insert(show_id.to_owned(), used + 1);
    in_flight.insert(show_id.to_owned());
    drop(attempts);
    drop(in_flight);
    let state = state.clone();
    let folder = show_folder.to_path_buf();
    let show_id = show_id.to_owned();
    tokio::spawn(async move {
        let _guard = ShowRecoveryGuard(show_id.clone());
        let query = super::ScanQuery {
            force: None,
            path: Some(folder.to_string_lossy().into_owned()),
            refresh: None,
            assets_only: Some(false),
            manual: Some(false),
        };
        let _response =
            super::scan_library_metadata(State(state), HeaderMap::new(), Path(library_id), Query(query)).await;
    });
    true
}

/// `GET /api/web/show` — data for the unified TV show view (web/views/show.js):
/// one answer carrying the show metadata plus every season and its episodes,
/// so the client switches seasons in-page without navigating between a show
/// page and season pages. The show is addressed by the id of any of its
/// episodes (@rules.harbinger.media_artwork_ids). Episodes are deduplicated
/// per (season, episode) (@rules.harbinger.no_doubles), watch state comes from
/// the same section metadata the grids and cards read, and everything is
/// answered from the in-memory index plus bounded sidecar/DB reads — no scan
/// and no per-item fan-out (@rules.harbinger.interactive_priority).
pub(crate) async fn api_web_show(
    State(s): State<AppState>,
    Query(query): Query<WebPath>,
) -> Response {
    if query.play.is_some()
        || query.episode.is_some()
        || query.chapter.is_some()
        || query.at.is_some()
        || query.char_offset.is_some()
        || query.last.is_some()
    {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Some(id) = query.id.as_deref().map(str::trim).filter(|id| !id.is_empty()) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(address) = web_tv_show_address(&s, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(library) = s
        .config
        .lock()
        .ok()
        .and_then(|config| config.libraries.get(address.library).cloned())
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if library.kind != "tv" {
        return StatusCode::NOT_FOUND.into_response();
    }
    // `web_tv_show_address` answers the show folder itself, so the page has a
    // single stable id no matter which item it was opened from
    // (@rules.harbinger.media_artwork_ids).
    let show_folder = address.relative.clone();
    let show_directory = address.root.join(&show_folder);
    let show_id = crate::harbinger::metadata_records::show_id_for(
        address.library + 1,
        &show_folder,
    );
    let folder_index = library
        .folders
        .iter()
        .position(|folder| *folder == address.root)
        .unwrap_or_default();

    let media_index = media_snapshot(&s);
    let section_metadata = plex_section_metadata(&s, address.library + 1);

    // The show's episodes, deduplicated per (season, episode) so an episode
    // represented by multiple files appears once (@rules.harbinger.no_doubles),
    // in a deterministic order.
    let mut ordered: Vec<&Media> = media_index
        .iter()
        .filter(|media| {
            media_in_library(media, &library)
                && media
                    .path
                    .strip_prefix(&address.root)
                    .is_ok_and(|relative| relative.starts_with(&show_folder))
        })
        .collect();
    ordered.sort_by(|left, right| left.path.cmp(&right.path));
    let mut seen_episodes = std::collections::HashSet::new();
    let mut episodes: Vec<&Media> = Vec::new();
    for media in ordered {
        let season = tv_season_number(&address.root, &media.path).unwrap_or(1);
        let key = tv_episode_info(&address.root, &media.path)
            .map(|info| format!("{season}:{}", info.episode))
            .unwrap_or_else(|| format!("{season}:{}", media.id));
        if seen_episodes.insert(key) {
            episodes.push(media);
        }
    }
    let mut seasons_by_number: BTreeMap<u32, Vec<&Media>> = BTreeMap::new();
    for media in &episodes {
        let season = tv_season_number(&address.root, &media.path).unwrap_or(1);
        seasons_by_number.entry(season).or_default().push(media);
    }
    for season_episodes in seasons_by_number.values_mut() {
        season_episodes.sort_by_key(|media| {
            tv_episode_info(&address.root, &media.path)
                .map(|info| info.episode)
                .unwrap_or(u32::MAX)
        });
    }

    let episode_watched = |media: &Media| {
        section_metadata
            .get(&media.id)
            .and_then(|metadata| metadata.get("mplex_view_count"))
            .and_then(serde_json::Value::as_i64)
            .is_some_and(|count| count > 0)
    };
    let total_episodes = episodes.len();
    let watched_episodes = episodes.iter().filter(|media| episode_watched(media)).count();

    let representative = episodes.first().copied();
    let show_metadata = matched_tv_show_metadata(&s, &media_index, &show_directory);
    // A show page without a matched record schedules a bounded background
    // re-match, so a deleted or never-written show record recovers on visit
    // instead of vanishing until a manual scan (@rules.harbinger.interactive_priority).
    if show_metadata.is_none() {
        schedule_tv_show_recovery(&s, address.library, &show_id, &show_folder);
    }
    // The matched show object carries TMDB's per-season records (overview,
    // air date, episode count) — the season info source in both storage
    // modes, keyed by season number.
    let tmdb_seasons: BTreeMap<u32, &serde_json::Value> = show_metadata
        .as_ref()
        .and_then(|metadata| metadata.get("seasons"))
        .and_then(serde_json::Value::as_array)
        .map(|seasons| {
            seasons
                .iter()
                .filter_map(|season| {
                    season
                        .get("season_number")
                        .and_then(serde_json::Value::as_u64)
                        .map(|number| (number as u32, season))
                })
                .collect()
        })
        .unwrap_or_default();
    let show_title = representative
        .map(|media| tv_show_title(&address.root, &media.path))
        .unwrap_or_else(|| {
            show_folder.to_string_lossy().into_owned()
        });
    let show_year = show_metadata
        .as_ref()
        .and_then(|metadata| {
            metadata
                .get("year")
                .or_else(|| metadata.get("release_date"))
                .or_else(|| metadata.get("first_air_date"))
                .and_then(serde_json::Value::as_str)
        })
        .and_then(release_year)
        .or_else(|| title_year(&show_title));
    let show_year_end = show_metadata
        .as_ref()
        .and_then(|metadata| {
            metadata
                .get("last_episode_to_air")
                .and_then(|air| air.get("air_date"))
                .and_then(serde_json::Value::as_str)
        })
        .and_then(release_year)
        .filter(|year| show_year.is_none_or(|start| *year > start));
    let show_genres: Vec<String> = show_metadata
        .as_ref()
        .and_then(|metadata| metadata.get("genres"))
        .and_then(serde_json::Value::as_array)
        .map(|genres| {
            genres
                .iter()
                .filter_map(|genre| {
                    genre
                        .get("name")
                        .and_then(serde_json::Value::as_str)
                        .or_else(|| genre.as_str())
                })
                .filter(|name| !name.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let show_network = show_metadata
        .as_ref()
        .and_then(|metadata| metadata.get("networks"))
        .and_then(serde_json::Value::as_array)
        .and_then(|networks| networks.first())
        .and_then(|network| {
            network
                .get("name")
                .and_then(serde_json::Value::as_str)
                .or_else(|| network.as_str())
        })
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let show_summary = show_metadata
        .as_ref()
        .and_then(|metadata| {
            metadata
                .get("mplex_show_description")
                .or_else(|| metadata.get("overview"))
                .and_then(serde_json::Value::as_str)
        })
        .filter(|summary| !summary.is_empty())
        .map(str::to_owned);
    // The hero poster URL is emitted unconditionally whenever the show has
    // media: a missing cover must reach the artwork endpoint so its fetch
    // chain (poster -> frame grab -> background generate) can run, and a
    // reload lands on the artwork once it exists. The client falls back to
    // the placeholder when the URL answers 404.
    let show_cover = representative_media_id(&media_index, &show_directory)
        // The opened show's hero poster is full-size; grid show cards keep
        // the small thumbnail
        // (@rules.harbinger.grid_artwork_small_avif).
        .map(|id| item_cover_full_url(&id));

    // Intro/credits marker coverage for the whole series in one bounded query
    // (the "Series files" dialog), never one query per episode.
    let markers_indexed = match s.db.lock() {
        Ok(connection) if !episodes.is_empty() => {
            let keys = episodes
                .iter()
                .map(|media| media.id.as_str())
                .collect::<Vec<_>>();
            let placeholders = vec!["?"; keys.len()].join(", ");
            connection
                .query_row(
                    &format!(
                        "SELECT COUNT(DISTINCT media_key) FROM media_markers WHERE media_key IN ({placeholders})"
                    ),
                    rusqlite::params_from_iter(keys.iter()),
                    |row| row.get::<_, i64>(0),
                )
                .ok()
                .unwrap_or(0)
        }
        _ => 0,
    };

    let mut season_json = Vec::new();
    // Numbered seasons first in ascending order, Specials (season 0) last.
    let ordered_seasons = seasons_by_number
        .iter()
        .filter(|(number, _)| **number > 0)
        .map(|(number, season_episodes)| (*number, season_episodes.as_slice()))
        .collect::<Vec<_>>();
    let ordered_seasons = if let Some(specials) = seasons_by_number.get(&0) {
        let mut with_specials = ordered_seasons;
        with_specials.push((0, specials.as_slice()));
        with_specials
    } else {
        ordered_seasons
    };
    for (number, season_episodes) in ordered_seasons {
        // The season's own info comes from the show record's season list
        // (present in both storage modes); a season without one omits the
        // description instead of falling back to the show summary.
        let tmdb_season = tmdb_seasons.get(&number).copied();
        let mut description = tmdb_season
            .and_then(|season| season.get("overview"))
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
            .map(str::to_owned);
        let mut season_year = tmdb_season
            .and_then(|season| season.get("air_date"))
            .and_then(serde_json::Value::as_str)
            .and_then(release_year)
            .map(|year| year.to_string());
        if description.is_none() {
            description = season_episodes.iter().find_map(|media| {
                section_metadata
                    .get(&media.id)
                    .and_then(|metadata| metadata.get("mplex_season_description"))
                    .and_then(serde_json::Value::as_str)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
            });
        }
        // Without a season-level air date, the season year is the earliest
        // episode air date in it.
        if season_year.is_none() {
            season_year = season_episodes
                .iter()
                .filter_map(|media| {
                    section_metadata
                        .get(&media.id)
                        .and_then(|metadata| metadata.get("mplex_episode_metadata"))
                        .and_then(|details| details.get("air_date"))
                        .and_then(serde_json::Value::as_str)
                        .and_then(release_year)
                })
                .min()
                .map(|year| year.to_string());
        }
        let episode_json = season_episodes
            .iter()
            .map(|media| {
                let metadata = section_metadata.get(&media.id);
                let episode_details = metadata.and_then(|metadata| {
                    metadata.get("mplex_episode_metadata")
                });
                let (title, _) = tv_episode_card_labels(&address.root, &media.path, metadata);
                serde_json::json!({
                    "id": crate::media_store::short_id(&media.id),
                    "mediaId": crate::media_store::short_id(&media.id),
                    "number": tv_episode_info(&address.root, &media.path)
                        .map(|info| info.episode),
                    "title": title.unwrap_or_else(|| media.title.clone()),
                    "overview": episode_details
                        .and_then(|details| details.get("overview"))
                        .and_then(serde_json::Value::as_str)
                        .filter(|text| !text.is_empty()),
                    "airDate": episode_details
                        .and_then(|details| details.get("air_date"))
                        .and_then(serde_json::Value::as_str)
                        .filter(|text| !text.is_empty()),
                    "runtime": episode_details
                        .and_then(|details| details.get("runtime"))
                        .and_then(serde_json::Value::as_u64),
                    "progress": metadata.map(media_card_progress).unwrap_or_default(),
                    "watched": episode_watched(media),
                    "artwork": episode_artwork_url(&media.id),
                })
            })
            .collect::<Vec<_>>();
        season_json.push(serde_json::json!({
            "number": number,
            "title": if number == 0 {
                "Specials".to_owned()
            } else {
                format!("Season {number}")
            },
            "description": description,
            "year": season_year,
            "episodes": episode_json,
        }));
    }

    let related = crate::harbinger::cross_reference::links_for(
        &s,
        &crate::harbinger::cross_reference::tv_identity(
            address.library,
            &show_folder.to_string_lossy(),
            &show_title,
            show_year,
        ),
    );

    Json(serde_json::json!({
        "view": "show",
        "library": { "id": address.library, "name": library.name, "kind": library.kind },
        "folder": folder_index,
        "show": {
            "id": show_id,
            "mediaId": representative.map(|media| crate::media_store::short_id(&media.id)),
            "title": show_title,
            "path": show_folder.to_string_lossy(),
            "rootPath": show_directory.to_string_lossy(),
            "cover": show_cover,
            "summary": show_summary,
            "year": show_year,
            "yearEnd": show_year_end,
            "network": show_network,
            "genres": show_genres,
            "tmdbId": show_metadata
                .as_ref()
                .and_then(|metadata| metadata.get("id"))
                .and_then(serde_json::Value::as_i64),
            "episodes": total_episodes,
            "watched": watched_episodes,
        },
        "markersIndexed": markers_indexed,
        "seasons": season_json,
        "related": crate::harbinger::cross_reference::links_json(&related),
    }))
    .into_response()
}

/// Empty first page for a catalog-backed grid whose catalog is still warming
/// in the background. Answering immediately, instead of awaiting the build,
/// keeps library navigation responsive; the client shows a preparing note
/// and re-fetches on a bounded timer
/// (@rules.harbinger.interactive_priority).
fn library_grid_preparing_response(
    library: &ConfigLibrary,
    library_index: usize,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
) -> Response {
    let mut payload = library_grid_value(
        library,
        library_index,
        Vec::new(),
        Vec::new(),
        sort_mode,
        false,
        0,
        None,
    );
    payload["preparing"] = serde_json::Value::Bool(true);
    Json(payload).into_response()
}

/// Book work grid: one card per work (shared editions), filterable by
/// `?path=` prefix, author, series, and genre — the client-side counterpart
/// of the retired HTML book grid.
async fn api_web_book_grid(
    s: &AppState,
    headers: &HeaderMap,
    query: &WebPath,
    library: &ConfigLibrary,
    library_index: usize,
    relative: &std::path::Path,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    offset: usize,
) -> Response {
    // Never wait for a cold catalog build on a web request
    // (@rules.harbinger.interactive_priority): the last built catalog answers
    // immediately, and a missing one is rebuilt in the background while the
    // client renders a preparing note.
    let Some(catalog) = crate::books::catalog::Catalog::cached_or_refresh(s).await else {
        tracing::info!(
            tag = "hb",
            library = %library.name,
            "book catalog still warming; serving a preparing grid"
        );
        return library_grid_preparing_response(library, library_index, sort_mode);
    };
    let user_id = crate::books::progress::web_user_id(s, headers);
    let progress = crate::books::progress::progress_map(s, &user_id);
    let prefix = relative.to_string_lossy().replace('\\', "/");
    let author = query.author.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let series = query.series.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let genre = query.genre.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let mut works: Vec<Vec<&crate::books::catalog::Book>> = catalog
        .works_for_library(library_index)
        .into_iter()
        .filter(|editions| {
            let book = crate::books::api::display_edition(editions);
            if !prefix.is_empty()
                && !editions
                    .iter()
                    .any(|edition| edition.rel_path.starts_with(&prefix))
            {
                return false;
            }
            if let Some(author) = author {
                if !crate::books::catalog::authors_compatible(
                    book.author.as_deref(),
                    Some(author),
                ) {
                    return false;
                }
            }
            if let Some(series) = series {
                let Some(book_series) = book.series.as_deref() else {
                    return false;
                };
                let needle = crate::harbinger::library_sort::series_base(series).to_lowercase();
                if !crate::harbinger::library_sort::series_base(book_series)
                    .to_lowercase()
                    .contains(&needle)
                {
                    return false;
                }
            }
            if let Some(genre) = genre {
                let needle = genre.to_lowercase();
                if !book
                    .genres
                    .iter()
                    .any(|value| value.to_lowercase().contains(&needle))
                {
                    return false;
                }
            }
            true
        })
        .collect();
    crate::harbinger::library_sort::sort_series_grid(&mut works, series, sort_mode, |editions, series| {
        crate::books::api::series_sequence(editions, series)
    }, |editions| {
        let book = crate::books::api::display_edition(editions);
        let reading = crate::books::api::work_progress(&progress, editions);
        crate::harbinger::library_sort::LibrarySortKey::new(
            &book.title,
            book.author.as_deref(),
            book.modified as i64,
            book.published_year.as_deref(),
            reading.is_some_and(|progress| progress.finished),
        )
        .with_size(book.size)
    });
    let (range, more) = library_page_bounds(works.len(), offset);
    let items = works[range]
        .iter()
        .map(|editions| crate::books::api::work_card_json(s, &progress, editions))
        .collect::<Vec<_>>();
    library_grid_response(
        library,
        library_index,
        Vec::new(),
        items,
        sort_mode,
        more,
        offset,
        None,
    )
}

/// Audiobook item grid. `?path=` selects an item detail page and therefore
/// 404s here so the client router falls back to the in-page HTML detail.
async fn api_web_audiobook_grid(
    s: &AppState,
    query: &WebPath,
    library: &ConfigLibrary,
    library_index: usize,
    sort_mode: crate::harbinger::library_sort::LibrarySort,
    offset: usize,
) -> Response {
    if query.path.is_some() {
        return StatusCode::NOT_FOUND.into_response();
    }
    // Never wait for a cold catalog build on a web request
    // (@rules.harbinger.interactive_priority): the last built catalog answers
    // immediately, and a missing/stale one is rebuilt in the background while
    // the client renders a preparing note.
    let Some(catalog) = crate::audiobookshelf::catalog::Catalog::cached_or_refresh(s).await else {
        tracing::info!(
            tag = "hb",
            library = %library.name,
            "audiobook catalog still warming; serving a preparing grid"
        );
        return library_grid_preparing_response(library, library_index, sort_mode);
    };
    let Some(abs_library) = catalog
        .libraries
        .iter()
        .find(|entry| entry.source_index == library_index)
    else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let progress = audiobook_progress_map(s);
    let author = query.author.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let series = query.series.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let genre = query.genre.as_deref().map(str::trim).filter(|value| !value.is_empty());
    let mut items: Vec<&crate::audiobookshelf::catalog::Item> = abs_library
        .items
        .iter()
        .filter(|item| {
            let author_ok = author.is_none_or(|author| {
                crate::books::catalog::authors_compatible(Some(&item.author), Some(author))
            });
            let series_ok = series.is_none_or(|series| {
                item.metadata.series.iter().any(|value| {
                    crate::harbinger::library_sort::series_base(value)
                        .to_lowercase()
                        .contains(&crate::harbinger::library_sort::series_base(series).to_lowercase())
                })
            });
            let genre_ok = genre.is_none_or(|genre| {
                let needle = genre.to_lowercase();
                item.metadata.genres.iter().any(|value| {
                    value.to_lowercase().contains(&needle)
                }) || item.metadata.tags.iter().any(|value| value.to_lowercase().contains(&needle))
            });
            author_ok && series_ok && genre_ok
        })
        .collect();
    crate::harbinger::library_sort::sort_series_grid(&mut items, series, sort_mode, |item, series| {
        audiobook_series_sequence(item, series)
    }, |item| {
        let title = item
            .metadata
            .title
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(&item.title);
        let published = {
            let year = item.metadata.published_year.trim();
            let date = item.metadata.published_date.trim();
            if !year.is_empty() {
                Some(year)
            } else if !date.is_empty() {
                Some(date)
            } else {
                None
            }
        };
        let watched = progress
            .get(&item.id)
            .is_some_and(|(_, _, watched)| *watched);
        crate::harbinger::library_sort::LibrarySortKey::new(
            title,
            Some(&item.author),
            item.added_ms,
            published,
            watched,
        )
        .with_size(item.size)
    });
    let (range, more) = library_page_bounds(items.len(), offset);
    let cards = items[range].iter().map(|item| {
        let (folder_index, relative) = abs_library
            .folders
            .iter()
            .enumerate()
            .find_map(|(index, folder)| {
                item.path
                    .strip_prefix(std::path::Path::new(&folder.full_path))
                    .ok()
                    .map(|path| (index, path.to_path_buf()))
            })
            .unwrap_or_else(|| (0, std::path::PathBuf::from(&item.rel_path)));
        let saved = progress.get(&item.id).copied().unwrap_or((0, None, false));
        audiobook_card_json(
            s,
            item,
            &relative,
            library_index,
            (folder_index > 0).then_some(folder_index),
            saved,
        )
    });
    library_grid_response(
        library,
        library_index,
        Vec::new(),
        cards.collect(),
        sort_mode,
        more,
        offset,
        None,
    )
}

/// `GET /api/web/books/:library/:item` — book overview data. `:library` may
/// be `auto` (or any non-numeric value), in which case the book id alone
/// identifies the item.
pub(crate) async fn api_web_book(
    State(state): State<AppState>,
    Path((library, item)): Path<(String, String)>,
    headers: HeaderMap,
) -> Response {
    let catalog = crate::books::catalog::Catalog::load_async(&state).await;
    let Some(book) = catalog.find_id(&item).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if let Ok(library) = library.parse::<usize>() {
        if book.library_index != library {
            return StatusCode::NOT_FOUND.into_response();
        }
    }
    let user_id = crate::books::progress::web_user_id(&state, &headers);
    Json(crate::books::api::book_overview_json(&state, &catalog, &user_id, &book))
        .into_response()
}

/// `GET /api/web/browse?path=...` — directory listing for the settings
/// folder-browser modal. Returns the current path, its parent (if any), and the
/// subdirectories to enter. Mirrors the read logic of `settings_browse` but
/// returns JSON so the modal can navigate client-side.
pub(crate) async fn api_web_browse(Query(query): Query<BrowseQuery>) -> Response {
    let (directory, folders) = match browse_listing(query.path.as_deref()).await {
        Ok(listing) => listing,
        Err(error) => return browse_error_response(error),
    };
    let parent = directory.parent().map(|p| p.to_string_lossy().into_owned());
    Json(serde_json::json!({
        "path": directory.to_string_lossy(),
        "parent": parent,
        "folders": folders
            .iter()
            .map(|folder| serde_json::json!({ "name": folder.name, "path": folder.path.to_string_lossy() }))
            .collect::<Vec<_>>(),
    }))
    .into_response()
}

/// `GET /api/web/settings` — everything the tabbed settings views render.
pub(crate) async fn api_web_settings(State(state): State<AppState>) -> Response {
    let Ok(config) = state.config.lock().map(|config| config.clone()) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    let (
        bilingual_enabled,
        audio_primary,
        audio_secondary,
        subtitle_primary,
        subtitle_secondary,
    ) = effective_plex_language_settings(&state);
    let users = state
        .db
        .lock()
        .ok()
        .map(|db| {
            db.prepare(
                "SELECT id, username, user_type, is_active FROM users
                 ORDER BY user_type = 'admin' DESC, username COLLATE NOCASE",
            )
            .ok()
            .map(|mut stmt| {
                stmt.query_map([], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, i64>(3)?,
                    ))
                })
                .ok()
                .map(|rows| {
                    rows.filter_map(Result::ok)
                        .map(|(id, username, user_type, is_active)| {
                            serde_json::json!({
                                "id": id,
                                "username": username.unwrap_or(id.clone()),
                                "role": user_type,
                                "active": is_active != 0,
                            })
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
            })
            .unwrap_or_default()
        })
        .unwrap_or_default();
    let plex_pin = state
        .db
        .lock()
        .ok()
        .and_then(|db| crate::plex::api::plex_auth_pin_id(&db, None))
        .is_some();
    // Same server_identity state the legacy settings page renders from:
    // signed-in to Plex.tv, claiming/publication complete, last error.
    let plex_status = state
        .db
        .lock()
        .ok()
        .and_then(|connection| {
            connection
                .query_row(
                    "SELECT plex_account_token IS NOT NULL, claimed, plex_last_error FROM server_identity WHERE id = 1",
                    [],
                    |row| {
                        Ok((
                            row.get::<_, bool>(0)?,
                            row.get::<_, bool>(1)?,
                            row.get::<_, Option<String>>(2)?,
                        ))
                    },
                )
                .ok()
        })
        .unwrap_or((false, false, None));
    let tmdb_token_saved = config
        .tmdb_bearer_token
        .as_deref()
        .is_some_and(|token| !token.trim().is_empty());
    Json(serde_json::json!({
        "server": {
            "name": crate::harbinger::server_name(&state),
            "metadataStorage": config.metadata_storage,
        },
        "plex": {
            "authorized": plex_pin,
            "signedIn": plex_status.0,
            "claimed": plex_status.1,
            "lastError": plex_status.2,
        },
        "languages": {
            "bilingualSubtitles": bilingual_enabled,
            "audioPrimary": audio_primary,
            "audioSecondary": audio_secondary,
            "subtitlePrimary": subtitle_primary,
            "subtitleSecondary": subtitle_secondary,
        },
        "subtitleSearch": {
            // Whether any provider can answer right now (@rules.subtitles.provider_status).
            "available": crate::harbinger::subtitle_provider::subtitle_provider_settings(&state)
                .available(),
            "keySaved": config
                .subtitle_provider_api_key
                .as_deref()
                .is_some_and(|key| !key.trim().is_empty()),
            "automaticDownload": config.subtitle_automatic_download,
            "minimumScore": config.subtitle_minimum_score,
        },
        "skipping": {
            "intro": config.skip_intro_mode.as_str(),
            "credits": config.skip_credits_mode.as_str(),
            "markerDetection": config.marker_detection_enabled,
        },
        "logLevel": current_log_level().to_string(),
        "tmdbTokenSaved": tmdb_token_saved,
        "options": {
            "languages": TRANSLATION_LANGUAGES
                .iter()
                .map(|(code, label)| serde_json::json!({ "value": code, "label": label }))
                .collect::<Vec<_>>(),
            "skipModes": [
                serde_json::json!({ "value": "automatic", "label": "Automatic" }),
                serde_json::json!({ "value": "manual", "label": "Manual" }),
                serde_json::json!({ "value": "off", "label": "Off" })
            ],
            "logLevels": [
                serde_json::json!({ "value": "error", "label": "Error" }),
                serde_json::json!({ "value": "warn", "label": "Warning" }),
                serde_json::json!({ "value": "info", "label": "Info" }),
                serde_json::json!({ "value": "debug", "label": "Debug" }),
                serde_json::json!({ "value": "trace", "label": "Trace" })
            ],
            "scanUnits": [
                serde_json::json!({ "value": "seconds", "label": "seconds" }),
                serde_json::json!({ "value": "minutes", "label": "minutes" }),
                serde_json::json!({ "value": "hours", "label": "hours" })
            ],
            "libraryKinds": [
                serde_json::json!({ "value": "movie", "label": "Movies", "emoji": "🎬" }),
                serde_json::json!({ "value": "tv", "label": "TV Shows", "emoji": "📺" }),
                serde_json::json!({ "value": "images", "label": "Images", "emoji": "🖼️" }),
                serde_json::json!({ "value": "audiobooks", "label": "Audiobooks", "emoji": "🎧" }),
                serde_json::json!({ "value": "books", "label": "Books", "emoji": "📚" }),
                serde_json::json!({ "value": "other", "label": "Other", "emoji": "📁" })
            ]
        },
        "libraries": config
            .libraries
            .iter()
            .enumerate()
            .map(|(id, library)| {
                serde_json::json!({
                    "id": id,
                    "name": library.name,
                    "kind": library.kind,
                    "enabled": library.enabled,
                    "folders": library.folders.iter().map(|folder| folder.to_string_lossy().into_owned()).collect::<Vec<_>>(),
                    "showRecentlyAdded": library.show_recently_added,
                    "showContinueWatching": library.show_continue_watching,
                    "scanEnabled": library.scan_enabled,
                    "scanIntervalValue": library.scan_interval_value,
                    "scanIntervalUnit": library.scan_interval_unit,
                    "plexAgent": library.plex_agent,
                    "plexScanner": library.plex_scanner,
                    "plexLanguage": library.plex_language,
                })
            })
            .collect::<Vec<_>>(),
        "users": users,
    }))
    .into_response()
}
