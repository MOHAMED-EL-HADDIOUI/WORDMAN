<div align="center">

<img src="assets/branding/wordman-logo.svg" alt="WORDMAN" width="620">

**A free-form word editor where every page becomes a 3D city.**

[![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-1FB5C9?style=flat-square)](#license)
[![Rust](https://img.shields.io/badge/rust-2021%20edition-F2A900?style=flat-square&logo=rust&logoColor=111111)](https://www.rust-lang.org/)
[![egui](https://img.shields.io/badge/egui-0.29.1-A878FF?style=flat-square)](https://github.com/emilk/egui)
[![MCP](https://img.shields.io/badge/MCP-19%20tools-1FB5C9?style=flat-square)](#mcp-server)
[![Tests](https://img.shields.io/badge/tests-17%20headless--safe-F2A900?style=flat-square)](#testing)

</div>

<img src="assets/branding/wordman-banner.svg" alt="WORDMAN — Write the page. Raise the city." width="100%">

## Write the page. Raise the city.

WORDMAN is a free-form page editor for people who treat layout as part of the writing. Place text, images and shapes anywhere on a fixed **1232 × 1788** page — then press the button and watch it become a walkable, software-rendered 3D city. Paragraphs turn into towers, pictures are printed across façades, and the tallest headline grows a rooftop mast.

- **Print-like canvas.** Absolute placement on a fixed page with a 12-column grid, snapping guides, rulers, and deliberately drawn hatch strips where elements overhang the paper.
- **Your document is the map.** City View builds its skyline directly from element positions and styles. Click a building to fly to it, double-click it to come back and edit.
- **Agent-ready by design.** An embedded MCP server exposes 19 tools to local AI agents, with read-only and confirm-destructive guardrails in the Inspector.

---

## Screenshots

**The editor** — free-form canvas, live inspector, and the bundled op-ed sample.

![WORDMAN editor](assets/branding/screenshot-editor.png)

**City View** — the real renderer, captured at night and at golden hour.

| Night | Golden hour |
| :---: | :---: |
| <img src="assets/branding/screenshot-city-night.png" alt="WORDMAN City View at night with moon and lit windows" width="100%"> | <img src="assets/branding/screenshot-city-golden.png" alt="WORDMAN City View at golden hour" width="100%"> |

---

## Features

### The page

| Area | What it does |
| --- | --- |
| **Canvas** | Fixed 1232 × 1788 page, zoom (15–250%), pan, fit page, 12-column grid, snap at 4 / 8 / 16 px, Alt+drag to bypass guides. |
| **Tools** | Select (`V`), Text (`T`), Image (`I`), Hand (`H`) — plus multi-selection for group moves, alignment, and duplication. |
| **Typography** | Bundled Space Grotesk, Libre Baskerville, and JetBrains Mono. Per-element family, size, color, alignment, line height, letter spacing, and drop caps — plus inline selection formatting for bold, italic, underline, and color, and a one-click *Fit height to text* action. |
| **Elements** | Text boxes, images, and shapes (starburst, circle badge, arrow, card) with multi-select alignment and distribution, lock, duplicate, and z-order controls. |
| **Images** | Six procedural built-in illustrations, or drop any PNG/JPG onto the page. Replace, crop with inset sliders, reset crop, contain / cover / stretch fit, and ink-border, polaroid, or tape-corner frames. |
| **Starter kits** | 5 templates (*Op-Ed Front Page, Event Poster, Zine Spread, Magazine Cover, Blank Page*), 4 themes (*Zine Desk, Noir, Blueprint, Sunset*), and 4 editorial presets (*Pull quote, Masthead strip, Caption / credit, Amber callout*). |
| **Inspector** | Live geometry and style controls, inline format state, layer order (front / back / center), lock, duplicate, and MCP agent settings. |

### City View

- **Software 3D renderer** — no GPU API required for the city itself: projection, clipping, and painter calls are hand-rolled.
- **Buildings with meaning** — each element becomes a structure at its page position; text renders as lit towers, images are tiled onto façades, flat elements become low slabs.
- **Living atmosphere** — a 110-second day/night cycle with dawn, noon, golden hour, stars, clouds, and a moon. Toggle auto-cycle or scrub to any hour with the HUD slider.
- **Cinema orbit** — a slow automatic camera tour; grab the view at any moment to take over.
- **Walk it** — drag to look, WASD/arrows to fly, Space/E up, C/Q down, wheel to dolly, click a building to fly to it, double-click to jump back to the editor on that element. `Esc` returns to the page; `P` toggles presentation mode (HUD hidden). A minimap tracks your position over the page.

### Files, exports & autosave

- **Autosave** — writes `wordman_document.json` about 1.2 seconds after a change and keeps a `.bak` copy. Startup loads that document if present, otherwise the built-in sample.
- **File menu** — New, Open, Save, Save As, recent files, recover backup, templates, themes, and Markdown import / export.
- **Exports** — full-resolution page PNG (1232 × 1788), image-only PDF, clean City View PNG (HUD hidden), animated GIF flythroughs (2–15 s at 2–12 fps), and Markdown.

---

## Quick start

**Prerequisites:** a recent stable Rust toolchain and a desktop display. All fonts and sample art are bundled — no network or system assets needed at runtime.

```bash
git clone https://github.com/MOHAMED-EL-HADDIOUI/WORDMAN.git
cd WORDMAN

cargo build --release

./target/release/wordman        # Windows: target\release\wordman.exe
```

Or run it straight from Cargo:

```bash
cargo run --release
```

> The app reads and autosaves `wordman_document.json` in its working directory. Run it from a folder where you are happy to keep that file.

---

## Usage

### Editor shortcuts

| Keys | Action |
| --- | --- |
| `V` / `T` / `I` / `H` | Select / Text / Image / Hand tool |
| `Ctrl+Z` / `Ctrl+Y` or `Ctrl+Shift+Z` | Undo / redo |
| `Ctrl+S` | Save now |
| `Ctrl+D` | Duplicate selection |
| `Delete` | Delete selection |
| `F` | Fit page to window |
| Arrow keys | Nudge selection 1 px (`Shift` = 10 px) |
| Wheel / `Ctrl`+wheel | Pan / zoom toward cursor |
| `Alt`+drag | Move without snapping or guides |
| Double-click | Edit a text box |
| `Esc` | Leave text editing, or toggle Editor ↔ City View |

### City View controls

| Input | Action |
| --- | --- |
| Drag | Look around |
| `WASD` / arrows | Fly horizontally |
| `Space` / `E` · `C` / `Q` | Rise · descend |
| Wheel | Dolly in / out |
| Click · double-click | Fly to building · edit it back on the page |
| `P` | Presentation mode (hide HUD) |
| `Esc` | Back to the editor |

---

## MCP server

WORDMAN embeds a localhost **Streamable HTTP MCP server** so an AI agent can drive the running app alongside you.

- **Endpoint:** `http://127.0.0.1:3845/mcp` — override with the `WORDMAN_MCP_ADDR` environment variable.
- **Protocol:** JSON-RPC over Streamable HTTP (`initialize` protocol version `2025-06-18`); notifications return `202`.
- **Readiness:** `GET http://127.0.0.1:3845/health` returns `{"ok":true,...}` when the app is up.
- **Execution model:** tool calls are queued to the GUI thread and executed inside the live app, so changes, screenshots, and exports reflect the real window.

`opencode.json` in this repository registers the server for OpenCode:

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "wordman": {
        "type": "remote",
        "url": "http://127.0.0.1:3845/mcp",
        "oauth": false,
        "protocol": "legacy"
      }
    }
  }
}
```

Other MCP clients can point at the same URL with OAuth disabled.

### Tools (19)

| Group | Tools |
| --- | --- |
| **Inspect** | `get_state` |
| **Author & edit** | `load_document`, `add_element`, `update_element`, `delete_element`, `format_text`, `select_element` |
| **View & mode** | `set_tool`, `set_view`, `set_mode`, `set_atmosphere`, `set_snap` |
| **History & file** | `history`, `save_document`, `reset_sample` |
| **Capture & export** | `screenshot`, `export_page`, `export_city`, `export_flythrough` |

**Guardrails** (Inspector → Agent control):

- **Agent read-only** blocks every mutating tool while leaving `get_state`, `screenshot`, and exports available.
- **Confirm destructive calls** requires `{"confirm": true}` for `delete_element`, `load_document`, `reset_sample`, and `save_document`.

---

## Under the hood

Five direct crates, exact-pinned in `Cargo.toml` — `eframe` / `egui` `=0.29.1`, `image` `=0.25.5`, `serde` `=1.0.210`, `serde_json` `=1.0.128`. Everything visual beyond egui is built in: the 3D city renderer, text layout over the bundled fonts, PNG and image-only PDF encoders, GIF encoder, and the MCP HTTP server.

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, `App` state machine (`Editor` / `Entering` / `City` / `Leaving`), editor UI, chrome, shortcuts, dialogs, autosave orchestration. |
| `src/city.rs` | Hand-rolled software 3D renderer (`V3`, `Camera`, projection, clipping) that turns page elements into buildings. |
| `src/model.rs` | `Element` / `ElementKind` definitions, canonical text layout (`text_job`), `TextRun` inline overrides. |
| `src/layout.rs` | Design tokens, the 1232 × 1788 page, 12-column grid, type scale, and brand gradient. |
| `src/persist.rs` | JSON save/load, FNV-1a fingerprint for autosave change detection, legacy-document compatibility. |
| `src/sample.rs` | Startup op-ed sample, templates, themes, and editorial presets. |
| `src/assets.rs` | Six procedural built-in illustrations and dropped-image decoding. |
| `src/export.rs` | PNG, image-only PDF, and animated GIF encoding with no extra dependencies. |
| `src/mcp.rs` | Localhost Streamable HTTP MCP server, tool schemas, and protocol tests. |
| `assets/fonts/` | Bundled TTF families (Space Grotesk, Libre Baskerville, JetBrains Mono), embedded via `include_bytes!`. |

### Design language

The UI is built to feel like **an IRIX workstation that landed on a zine desk** — deep navy chrome, warm paper, monospaced micro-labels, teal accents, and a spectrum rule that fades between the brand colors.

| Token | Hex | Used for |
| --- | --- | --- |
| Ink | `#0E1220` | App background and deep chrome |
| Paper | `#F6F1E4` | Page surface and light type |
| Teal | `#1FB5C9` | Primary accent, selection, city grid |
| Violet | `#A878FF` | Secondary buildings and highlights |
| Amber | `#F2A900` | Sun, callouts, masthead energy |
| Red | `#E5323B` | Recording dot, editorial marks |

The brand gradient runs **teal → violet → amber**, echoed by the logo lockup, the gradient wordmark, and the city skyline palette. Brand sources live in `assets/branding/` (`wordman-logo.svg`, `wordman-icon.svg`, `wordman-banner.svg`) and are built directly from the bundled fonts and palette.

---

## Testing

WORDMAN ships 17 headless-safe unit tests — no window required.

```bash
cargo test                  # all tests
cargo check                 # fast compile check

# focused suites
cargo test persist::tests
cargo test sample::tests
cargo test model::tests
cargo test mcp::tests

# one exact test
cargo test sample::tests::sample_text_never_overflows_its_box -- --exact
```

The sample tests measure with the real bundled fonts and enforce that every sample element stays inside the page, never overlaps another element, and fits its box. Persistence tests cover legacy loading and byte-identical save → load → save output.

---

## Contributing

Issues and pull requests are welcome.

- Keep changes consistent with the existing module boundaries and naming.
- When you change `Element` or `ElementKind`, update the `Saved*` structs, save/load conversion, and `persist::fingerprint()`; new persisted fields need `#[serde(default)]`.
- Run `cargo test` after touching the sample, bundled fonts, type scale, page grid, or MCP schemas.
- Do not loosen the exact dependency pins in `Cargo.toml` — egui APIs differ across versions.

---

## License

Licensed under either of

- Apache License, Version 2.0 ([apache.org/licenses/LICENSE-2.0](https://www.apache.org/licenses/LICENSE-2.0))
- MIT license ([opensource.org/licenses/MIT](https://opensource.org/licenses/MIT))

at your option.

---

<div align="center">

**Write the page. Raise the city.**

[Report a bug](https://github.com/MOHAMED-EL-HADDIOUI/WORDMAN/issues) · [Request a feature](https://github.com/MOHAMED-EL-HADDIOUI/WORDMAN/issues) · [Source](https://github.com/MOHAMED-EL-HADDIOUI/WORDMAN)

Built in Rust with [egui](https://github.com/emilk/egui).

</div>
