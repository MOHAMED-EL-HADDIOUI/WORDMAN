# AGENTS.md

WORDMAN is a single Rust binary crate: an egui/eframe free-form page editor whose elements become buildings in a software-rendered City View. This directory is not a git repository.

## Commands

- `cargo check` is the quick compile check; `cargo build --release` builds the optimized binary.
- `cargo test` runs all 17 headless-safe unit tests. Focused runs: `cargo test persist::tests`, `cargo test sample::tests`, `cargo test model::tests`, or `cargo test mcp::tests`; run one test exactly with, for example, `cargo test sample::tests::sample_text_never_overflows_its_box -- --exact`.
- `cargo run` opens a native GUI window. Do not use it for headless verification; use `cargo test`/`cargo check`.
- No CI, lint, rustfmt, or clippy configuration is present.
- Direct dependencies are exact-pinned in `Cargo.toml`. Do not loosen the pins or run `cargo update`; egui APIs differ across versions.

## Architecture

- `src/main.rs` is the large monolith: binary entrypoint, `App`, editor UI, mode state machine (`Editor`/`Entering`/`City`/`Leaving`), font installation, file dialogs, and autosave orchestration. City-only state includes cinema orbit, presentation mode (`P`), `day_t`/`day_auto` (110-second cycle), and `pending_edit`, which is applied only after the `Leaving` transition completes.
- `src/layout.rs` contains design tokens, the fixed 1232×1788 page, the 12-column grid (`col_x`/`span_w`), and the type scale. `src/model.rs` re-exports the page constants.
- `src/model.rs` defines `Element`/`ElementKind`. Its `text_job()`/`text_job_runs()` are the canonical text layout used by the renderer, the fit-height action, and tests; `line_height`/`letter_spacing` and `TextRun` inline character-range overrides (bold/italic/underline/fg/font_kind/font_size) control typography. Inline selection formatting reads `TextEditState.cursor.char_range()` into `App::text_selection_range`.
- `src/city.rs` is a hand-rolled software 3D renderer (`V3`, `Camera`, projection/clipping, painter calls), not egui 3D. Page elements become city buildings; selected elements highlight their building and text towers get rooftop masts.
- `src/persist.rs` owns JSON save/load and the FNV-1a fingerprint; `src/sample.rs` owns the startup sample, templates/themes/presets, and layout tests; `src/assets.rs` owns six procedural built-in assets and dropped-image decoding; `src/export.rs` encodes PNG and image-only PDF exports without extra dependencies.
- `src/mcp.rs` embeds a localhost **Streamable HTTP MCP server** on `127.0.0.1:3845/mcp` (override with `WORDMAN_MCP_ADDR`). Tools are queued to the GUI thread through an mpsc channel and executed in `App::update`; 19 tools cover document read/write, inline `format_text`, view, mode/City View, atmosphere, snap, undo/redo, save, reset, `screenshot`, tiled PNG/PDF/City exports, and animated GIF flythrough export. Inspector toggles can make agent access read-only or require `confirm: true` for destructive tools. Project `opencode.json` registers it for OpenCode (`oauth: false`, `protocol: "legacy"`). Protocol: `POST /mcp` JSON-RPC (initialize 2025-06-18, tools/list, tools/call); notifications return `202`; `GET /health` is a readiness check.
- `assets/fonts/*.ttf` are bundled and embedded with `include_bytes!`, so builds do not need system fonts. `brand_font_definitions()` registers `ui`, `bold`, `serif`, `serif-bold`, and `mono-bold`; there are no italic faces because egui synthesizes italics.
- The gradient wordmark uses one `LayoutJob` section per letter; a single `RichText` cannot reproduce its per-letter colors.
- `project.md` and `mon_fichier.md` are scratch files, not specifications.

## Persistence invariants

- The active document path lives in `App::save_path` (defaults to `wordman_document.json` in the process CWD). Startup loads that file instead of the sample; editor autosave writes there after about 1.2 seconds and keeps a `.bak` copy. Running the binary from the repository root can create or overwrite that file. File menu supports New/Open/Save As/Recent, templates, themes, Markdown import/export, and PNG/PDF/City exports. City View records clean animated GIF flythroughs (`export_flythrough` / HUD Record GIF) through the screenshot-event pipeline; `CityRecording` temporarily takes over camera/presentation/cinema and restores them on completion.
- `Element` Areas are non-interactable paint/order layers (`z_generation` salt); parent-UI widgets handle input. Keep this structure when touching selection/drag code, and call `sync_multi_selection()` after direct `selected` changes. Whole-document swaps bump `z_generation` so layer order matches element vector order.
- When changing `Element` or `ElementKind`, update the `Saved*` structs, save/load conversion, and `persist::fingerprint()`; the fingerprint controls autosave change detection. New persisted fields need `#[serde(default)]` for old documents. The persistence tests require legacy loading and byte-identical save → load → save output.
- Built-in assets are persisted by name. Dropped images are base64-encoded original image bytes (despite the `png_b64` field name) and decoded through the `image` crate.
- Persistence tests use explicit paths under `std::env::temp_dir()` and clean them up, so `cargo test` does not touch the real document.

## Layout and testing gotchas

- Elements use absolute page coordinates; there is no reflow. Canvas movement/resize is clamped inline (x to `[-120, PAGE_W-24]`, y to `[-80, PAGE_H-24]`), and page overhang is deliberately drawn with hatch strips.
- The sample tests measure with the real bundled fonts. They enforce that every sample element is inside the page, elements never overlap, and text fits its box; failures identify the offending element ID. Run `cargo test` after changing the sample, bundled fonts, type scale, or page grid.
