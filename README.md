# WORDMAN 🏙️

```
 ██╗    ██╗ ██████╗ ██████╗ ██████╗ ███╗   ███╗ █████╗ ███╗   ██╗
 ██║    ██║██╔═══██╗██╔══██╗██╔══██╗████╗ ████║██╔══██╗████╗  ██║
 ██║ █╗ ██║██║   ██║██████╔╝██║  ██║██╔████╔██║███████║██╔██╗ ██║
 ██║███╗██║██║   ██║██╔══██╗██║  ██║██║╚██╔╝██║██╔══██║██║╚██╗██║
 ╚███╔███╔╝╚██████╔╝██║  ██║██████╔╝██║ ╚═╝ ██║██║  ██║██║ ╚████║
  ╚══╝╚══╝  ╚═════╝ ╚═╝  ╚═╝╚═════╝ ╚═╝     ╚═╝╚═╝  ╚═╝╚═╝  ╚═══╝
```

> **A revolutionary free-form word editor where your pages come alive as 3D cities**

[![License](https://img.shields.io/badge/license-MIT%2FApache--2.0-blue.svg)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.70%2B-orange.svg)](https://www.rust-lang.org/)
[![egui](https://img.shields.io/badge/egui-0.29.1-brightgreen.svg)](https://github.com/emilk/egui)

---

## 🌟 What is WORDMAN?

WORDMAN is not just another word processor—it's a **living document editor** where your creative work transforms into an interactive 3D cityscape. Every text box, image, and element you place becomes a building in your personal City View, creating a unique visual representation of your document's structure.

### ✨ Key Features

- **🎨 Free-Form Canvas**: Place text, images, and shapes anywhere on a 1232×1788 pixel page
- **🏗️ City View Mode**: Watch your document transform into a 3D software-rendered city
- **🎬 Cinema Orbit**: Automated camera flythrough with 110-second day/night cycles
- **📸 Export Everything**: PNG, PDF, City snapshots, and animated GIF flythroughs
- **🤖 AI-Ready**: Built-in MCP (Model Context Protocol) server for agent integration
- **💾 Smart Autosave**: JSON-based persistence with automatic backups
- **🎯 Template System**: Quick-start with built-in templates and themes
- **📐 12-Column Grid**: Precision layout with snap-to-grid support

---

## 🚀 Quick Start

### Prerequisites

- Rust 1.70 or later
- A display (for GUI mode)

### Installation

```bash
# Clone the repository
git clone https://github.com/MOHAMED-EL-HADDIOUI/WORDMAN.git
cd WORDMAN

# Build release version
cargo build --release

# Run WORDMAN
cargo run --release
```

---

## 🎮 Usage

### Editor Mode

1. **Add Elements**: Click the canvas to add text boxes, images, or shapes
2. **Format Text**: Use inline formatting for bold, italic, underline
3. **Arrange**: Drag elements freely or use the 12-column grid for alignment
4. **Save**: Auto-saves to `wordman_document.json` every 1.2 seconds

### City View Mode

Press the **City View** button to enter 3D mode:

- **Orbit Camera**: Your document becomes a living cityscape
- **Press P**: Toggle presentation mode
- **Day/Night Cycle**: Automatic 110-second atmospheric transitions
- **Record GIF**: Capture animated flythroughs of your city

### Keyboard Shortcuts

- `Ctrl+Z` / `Ctrl+Y` - Undo/Redo
- `Ctrl+S` - Save
- `Ctrl+O` - Open
- `P` (City View) - Presentation mode
- `Delete` - Remove selected elements

---

## 🏗️ Architecture

WORDMAN is built with:

- **[egui/eframe](https://github.com/emilk/egui)**: Immediate-mode GUI framework
- **Custom 3D Renderer**: Hand-rolled software renderer for City View
- **MCP Server**: Localhost HTTP server on `127.0.0.1:3845/mcp`
- **19 AI Tools**: Full document manipulation via Model Context Protocol

### Project Structure

```
wordman/
├── src/
│   ├── main.rs         # App entry, UI, state machine
│   ├── city.rs         # 3D renderer and City View logic
│   ├── model.rs        # Element definitions and text layout
│   ├── layout.rs       # Design tokens and grid system
│   ├── persist.rs      # JSON save/load and fingerprinting
│   ├── sample.rs       # Templates and sample content
│   ├── assets.rs       # Built-in assets and image handling
│   ├── export.rs       # PNG/PDF/GIF export
│   └── mcp.rs          # MCP server implementation
├── assets/fonts/       # Bundled TTF fonts
└── Cargo.toml
```

---

## 🤖 AI Integration

WORDMAN includes a **Streamable HTTP MCP server** that enables AI agents to:

- Read and modify documents programmatically
- Control City View camera and atmosphere
- Export documents in multiple formats
- Execute undo/redo operations
- Capture screenshots and recordings

**Server Endpoint**: `http://127.0.0.1:3845/mcp`  
**Protocol**: JSON-RPC with 19 available tools

---

## 🧪 Testing

```bash
# Run all tests (17 headless-safe unit tests)
cargo test

# Run specific test suites
cargo test persist::tests
cargo test sample::tests
cargo test model::tests
cargo test mcp::tests

# Run a single test
cargo test sample::tests::sample_text_never_overflows_its_box -- --exact

# Quick compile check
cargo check
```

---

## 📦 Export Options

- **PNG**: High-quality raster images
- **PDF**: Image-only PDFs (no text extraction)
- **City View**: Rendered 3D screenshots
- **Animated GIF**: Recorded cinema flythrough sequences
- **Markdown**: Import/export document content

---

## 🎨 Design Philosophy

WORDMAN embraces:

1. **Freedom**: No rigid page flow, place elements anywhere
2. **Visualization**: See your document structure in 3D
3. **Simplicity**: One Rust binary, no complex dependencies
4. **Creativity**: Transform writing into architectural art

---

## 🛠️ Development

### Commands

```bash
cargo check          # Fast compile check
cargo build --release  # Optimized build
cargo run            # Launch GUI (not for headless testing)
cargo test           # Run test suite
```

### Dependencies

All dependencies are **exact-pinned** in `Cargo.toml`:
- `eframe = "=0.29.1"`
- `egui = "=0.29.1"`
- `image = "=0.25.5"`
- `serde = "=1.0.210"`
- `serde_json = "=1.0.128"`

> ⚠️ Do not loosen version pins—egui APIs differ across versions

---

## 📄 License

Licensed under either of:

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or http://www.apache.org/licenses/LICENSE-2.0)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or http://opensource.org/licenses/MIT)

at your option.

---

## 🤝 Contributing

Contributions are welcome! Please feel free to submit a Pull Request.

---

## 🙏 Acknowledgments

- Built with [egui](https://github.com/emilk/egui) by Emil Ernerfeldt
- Inspired by the intersection of writing and architecture
- Thanks to the Rust community for excellent tools

---

<div align="center">

**Made with ❤️ and Rust**

[Report Bug](https://github.com/MOHAMED-EL-HADDIOUI/WORDMAN/issues) · [Request Feature](https://github.com/MOHAMED-EL-HADDIOUI/WORDMAN/issues)

</div>
