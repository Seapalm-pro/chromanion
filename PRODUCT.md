# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

## Users

Windows desktop users who keep many tabs and workspaces open and want a fast, low-memory browser without Google account bloat, telemetry, or multi-hundred-megabyte idle RAM usage.

## Product Purpose

Chromanion (`rust-shell/`) is a lightweight Windows web browser built on Rust (`tao` + `wry` / system WebView2) that delivers full modern web and Chrome MV3 extension compatibility while keeping inactive tabs at zero memory until displayed.

## Positioning

Chromanion ships as a ~2 MB native Rust shell over system WebView2 with strict deferred loading (including zero loading on unfocused/minimized startup), automatic memory saving with native Windows audio detection, shared-session workspaces, a native Rust ad/tracker blocker, and a native Rust Chrome MV3 extension bridge.

## Operating Context

Daily Windows 11 desktop browsing (light and dark system themes, normal and InPrivate windows, multi-window sessions, keyboard-driven navigation, Chrome Web Store extensions such as Bitwarden). The modular shell UI (`rust-shell/src/ui/shell/`, assembled into `$OUT_DIR/shell.html` at build time) renders the persistent browser frame (sidebar/top strip, toolbar, bookmarks bar), the New Tab surface (`chromanion://newtab`), internal management pages (`chromanion://settings`, `chromanion://extensions`, `chromanion://bookmarks`, `chromanion://history`, `chromanion://downloads`, `chromanion://passwords`, `chromanion://tasks`, `chromanion://about`), omnibox autocomplete, and overlays.

## Capabilities and Constraints

- Single shared `WebContext` across shell UI, tabs, and extension popups.
- Exact layout geometry synchronized with `rust-shell/src/runtime/window_geometry.rs`: left/right sidebar `256px` (collapsed `56px`), toolbar `46px`, top layout chrome `86px` (`42px` tab strip + `44px` toolbar), optional bookmarks bar `30px`.
- Any overlay covering `#content-slot` over an external page must toggle `set_overlay_open` via IPC so the child WebView2 does not occlude shell UI.
- Three hot-swappable layouts (Left default, Right, Top), Windows system theme sync plus Light/Dark override, and distinct InPrivate window mode.
- Workspaces support 9 colors and user-chosen icons/emojis; tab drag-and-drop reorders tabs, moves tabs across workspaces, and supports detaching tabs.
- Zero external runtime assets or CDN fonts: UI is embedded in the binary via `build.rs` and `include_str!(concat!(env!("OUT_DIR"), "/shell.html"))`.

## Brand Commitments

- Name: **Chromanion**, French UI copy.
- Mascot logo: `rust-shell/assets/chromanion-128.png` (served at `/logo.png`).
- Visual direction (user-confirmed): **Neutral precision** — alabaster/graphite surfaces, crisp 1px hairlines, ultra-clean toolbar with unified `⋯` menu and sidebar utility dock, minimalist New Tab with quick access and a single quiet memory status line.

## Product Principles

- Restraint over chrome: the browser frame recedes so web content and tasks lead.
- Earned familiarity: standard browser affordances, predictable keyboard shortcuts, immediate scannability.
- Honest lightness: surface memory and tab states quietly without turning the UI into a telemetry dashboard.
- Consistent craft across every surface: uniform SVG iconography, one spacing and elevation grammar, complete interactive states.
