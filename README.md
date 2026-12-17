# Rust + WebAssembly EPUB Reader (MVP)

An independent, local-first EPUB parsing, layout, and HTML Canvas 2D rendering engine written in **Rust** and compiled to **WebAssembly (WASM)**, paired with a minimal **Vite + TypeScript** browser shell.

For an in-depth walkthrough of every module, data structure, CSS/XHTML edge case, and Canvas rendering technique, see [docs/TECHNICAL_GUIDE.md](docs/TECHNICAL_GUIDE.md).

## Architecture

```text
USER -> Upload .epub (or Load Sample)
  -> TypeScript Browser Shell (src/main.ts)
    -> Rust WASM Module (EpubReaderEngine)
      ├── epub/       (ZIP extraction, container.xml, OPF metadata/manifest/spine, NCX/NAV TOC)
      ├── content/    (Scoped CSS parser + resilient XHTML parser -> Block/Inline AST)
      ├── resource/   (Chapter AST & decoded PNG/JPEG/GIF/WebP image cache)
      ├── layout/     (Canvas text measurement, word wrapping, alignment, anchors, contrast)
      └── render/     (Windowed HiDPI HTML Canvas 2D renderer with scroll culling)
    -> <canvas> Rendered Book
```

## Prerequisites

- **Rust** (`rustup` + `rustc` / `cargo`) with the `wasm32-unknown-unknown` target:
  ```sh
  rustup target add wasm32-unknown-unknown
  ```
- **Node.js** (v20+) and **npm** (`wasm-pack` is included in `devDependencies`)

## Setup, Build, and Run

From `epub-reader/`:

```sh
# 1. Install JavaScript build dependencies (Vite, TypeScript, wasm-pack)
npm install

# 2. Build the Rust WASM package and start the Vite dev server
npm run build:wasm
npm run dev
```

Or build the full production bundle and preview it locally:

```sh
npm run build
npm run preview
```

## Running Tests

Run the Rust integration test suite (also regenerates `public/sample-book.epub` and `samples/sample-book.epub`):

```sh
cd engine
cargo test
```

## Project Structure

- [docs/TECHNICAL_GUIDE.md](docs/TECHNICAL_GUIDE.md) — Deep technical documentation of the entire pipeline.
- `engine/src/lib.rs` — `wasm-bindgen` entry point (`EpubReaderEngine`) exposing `load_epub`, `set_viewport`, `open_chapter_at`, `set_font_size`, `set_theme`, `get_anchor_y`, and `render`.
- `engine/src/error.rs` — Typed `EpubError` enum mapped to user-visible error messages.
- `engine/src/epub/` — ZIP extraction (`archive.rs`), OPF parser (`opf.rs`), and NCX/NAV TOC parser (`toc.rs`).
- `engine/src/content/` — Scoped CSS parser (`css.rs`) and XHTML chapter parser (`xhtml.rs`).
- `engine/src/resource/mod.rs` — `ResourceManager` caching parsed chapters and decoded images.
- `engine/src/layout/mod.rs` — Responsive column layout, Canvas text measurement, wrapping, justification, `#fragment` anchors, and theme contrast protection.
- `engine/src/render/mod.rs` — HiDPI HTML Canvas 2D renderer with viewport scroll culling and offscreen image surface caching.
- `src/` — Thin TypeScript wrapper handling file upload, `ResizeObserver`, scroll events, and reader toolbar/navigation controls.
