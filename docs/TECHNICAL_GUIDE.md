# Technical Architecture & Implementation Guide

This document explains every technical layer of the **Rust + WebAssembly EPUB Reader**, from raw `.epub` bytes in the browser to pixels drawn on the HTML Canvas 2D surface.

---

## 1. High-Level Architecture & WASM Boundary

```text
Browser (TypeScript, src/main.ts)
  ├── File / Drag-Drop / Sample Fetch -> Uint8Array
  ├── Toolbar, TOC Drawer, Prev/Next, A-/A+, Dark/Light controls
  ├── ResizeObserver & scrollTop events
  └── <div id="reader-viewport"> + sticky <canvas id="reader-canvas">
          │
          ▼  wasm-bindgen FFI (engine/src/lib.rs)
Rust Engine (EpubReaderEngine)
  ├── epub/archive.rs   ZIP indexing, path normalization, BOM/Win-1252 decoding
  ├── epub/opf.rs       container.xml + OPF metadata, manifest, spine
  ├── epub/toc.rs       EPUB 3 nav.xhtml & EPUB 2 toc.ncx TOC extraction
  ├── content/css.rs    Scoped CSS rules, attribute selectors, inline styles
  ├── content/xhtml.rs  Streaming XHTML -> BlockNode / InlineNode AST
  ├── resource/mod.rs   Chapter AST cache + PNG/JPEG/GIF/WebP decoder cache
  ├── layout/mod.rs     TextMeasurer, wrapping, justification, anchors, theme contrast
  └── render/mod.rs     HiDPI Canvas 2D renderer with viewport scroll culling
```

### Why JavaScript Stays Thin

JavaScript ([src/main.ts](file:///c:/GameDev/Swordigo2/epub-reader/src/main.ts)) never inspects ZIP bytes, parses XML/HTML, or lays out text. It crosses the WebAssembly boundary via [EpubReaderEngine](file:///c:/GameDev/Swordigo2/epub-reader/engine/src/lib.rs):

- `new EpubReaderEngine(canvas)` — Acquires the `CanvasRenderingContext2d` from `web_sys::HtmlCanvasElement`.
- `load_epub(bytes: &[u8]) -> String` — Copies the uploaded `Uint8Array` into WASM linear memory once, parses the archive/OPF/TOC, and returns a compact JSON `BookSummary`.
- `set_viewport(width, height, dpr) -> f64` — Updates canvas backing pixels (`width * dpr`, `height * dpr`), re-layouts only if viewport width changed, and returns `total_height`.
- `open_chapter_at(index, fragment) -> String` — Parses/caches the chapter on first visit, reuses or computes `ChapterLayout`, resolves `#fragment` to `scroll_to_y`, and returns JSON `ChapterStatePayload`.
- `set_font_size(px) -> f64` / `set_theme(dark_mode) -> f64` — Recomputes layout from the already-parsed AST without re-reading or re-parsing XHTML.
- `render(scroll_y)` — Draws only the layout items intersecting the visible viewport.

---

## 2. EPUB Archive, Encoding & Path Resolution

**File:** [engine/src/epub/archive.rs](file:///c:/GameDev/Swordigo2/epub-reader/engine/src/epub/archive.rs)

### ZIP Indexing (`EpubArchive`)

An EPUB is a ZIP archive. Rather than decompressing every file upfront (which wastes RAM on large books with many images), `EpubArchive::from_bytes` scans the central directory once and stores:

- `bytes: Vec<u8>` — Owns the compressed archive bytes.
- `exact_index` and `lower_index` (`HashMap<String, usize>`) — Maps both normalized paths and `percent_decode`d paths (e.g., `Chapter%201.xhtml` and `Chapter 1.xhtml`) to ZIP entry indices for O(1) case-insensitive lookup.
- `ordered_paths: Vec<String>` — Preserves entry list for fallback `.opf` discovery.

### Validation & Fallback

`validate_epub_signature` enforces:
1. If `mimetype` exists, its trimmed text must equal `application/epub+zip` (rejecting non-EPUB ZIPs such as `.docx` or `.zip` archives with a clear `EpubError::InvalidMimetype`).
2. Either `META-INF/container.xml` or a fallback `.opf` file must exist (missing both returns `EpubError::InvalidArchive` or `EpubError::MissingContainer`).

### Character Encoding (`decode_text_bytes`)

Real-world EPUBs use UTF-8, UTF-16 (with BOM), or legacy ISO-8859-1 / Windows-1252 declarations:
1. Checks UTF-8 BOM (`0xEF 0xBB 0xBF`), UTF-16 LE BOM (`0xFF 0xFE`), and UTF-16 BE BOM (`0xFE 0xFF`).
2. Inspects the XML header (`<?xml ... encoding="iso-8859-1"?>` / `windows-1252`).
3. Attempts strict UTF-8 decoding; if declared Latin/Win-1252 or invalid UTF-8 bytes appear, maps bytes `0x80`–`0xFF` via `win1252_char` instead of producing replacement characters (`\u{FFFD}`).

### Path Normalization (`resolve_relative_path`)

Relative links inside EPUBs (`../styles/book.css` from `OEBPS/text/chapter1.xhtml`) are resolved by:
1. Stripping `#fragment` and `?query` (`strip_fragment`), while `extract_fragment` preserves the percent-decoded `#id` for TOC anchor jumping.
2. Prepending `parent_dir(base_file)` unless the href starts with `/`.
3. Collapsing `.` and popping `..` segments in `normalize_archive_path`.

---

## 3. OPF Package & Table of Contents

### OPF Parsing (`engine/src/epub/opf.rs`)

- `parse_container_opf_path` reads `META-INF/container.xml` via `quick_xml::Reader` and extracts `<rootfile full-path="...">` (preferring `media-type="application/oebps-package+xml"`), falling back to `archive.find_opf_fallback()` if missing.
- `parse_opf` matches XML tags by `local_name()` so namespace prefixes (`<dc:title>`, `<opf:metadata>`, `<title>`) work uniformly:
  - **Metadata**: `title` (default `"Untitled Book"`), `authors` (deduplicated `<dc:creator>` list, default `["Unknown Author"]`), `language`, `identifier`.
  - **Manifest**: `HashMap<String, ManifestItem>` storing `id`, `href`, `resolved_path`, `media_type`, and EPUB 3 `properties` (e.g., `nav`, `cover-image`).
  - **Spine**: Ordered `Vec<SpineItem>` resolved from `<itemref idref="..."/>`, recording warnings for missing resources instead of crashing if an optional entry is absent, and failing with `EpubError::InvalidOpf` only if the manifest or spine has zero usable entries.

### Table of Contents (`engine/src/epub/toc.rs`)

`parse_toc` resolves navigation in priority order:
1. **EPUB 3 Navigation Document**: Manifest item with `properties` containing `"nav"`. Parses `<nav epub:type="toc">` (or first `<nav>` fallback), tracking nested `<ol>`/`<ul>` depth and extracting `<a>` labels, `resolved_path`, `fragment`, and `spine_index`.
2. **EPUB 2 NCX**: Item referenced by `<spine toc="...">` or `media-type="application/x-dtbncx+xml"`. Uses `parse_ncx_preorder` with slot reservation so nested `<navPoint>` items stay in true document preorder even though closing `</navPoint>` tags arrive bottom-up.
3. **Spine Fallback**: Generates `"Section 1"`, `"Section 2"`, etc. from the spine if neither `nav` nor `.ncx` exists.

---

## 4. Scoped CSS Parser & Cascade

**File:** [engine/src/content/css.rs](file:///c:/GameDev/Swordigo2/epub-reader/engine/src/content/css.rs)

### Relative `StyleSpec` Design

Instead of baking pixel values at XHTML parse time, every node carries a relative `StyleSpec`:
- `font_scale: f64` (multiplier relative to reader `base_font_size`)
- `margin` / `padding`: `EdgeLengths` of `CssLength` (`Px`, `Em`, `Rem`, `Percent`)
- `line_height`: `LineHeightSpec::Multiplier(f64)` or `Length(CssLength)`
- `text_indent`, `text_align`, `text_transform`, `font_family` (`Serif`, `SansSerif`, `Monospace`), `bold`, `italic`, `underline`, `strikethrough`, `color`, `background_color`, `width`, `max_width`, `hidden`, `display_block`.

Because dimensions stay relative until layout, changing font size (`A+` / `A-`) or dark/light mode only re-runs layout—not XML/CSS parsing.

### Selector Chains & Attribute Selectors

- **Comments & `@rules`**: Comments (`/* ... */`) are stripped; `@import` URLs are extracted (`extract_css_imports`) and loaded recursively; other `@rules` (`@namespace`, `@media`, `@page`) are skipped without failing.
- **Combinators (`SelectorChain`)**: Parses descendant (` `) and child (`>`) combinators (e.g., `.footnote p`, `blockquote > p`). During `compute_style`, `SelectorChain::matches` walks right-to-left over the live `ancestors: &[ElementKey]` stack so scoped rules never leak globally.
- **Attribute Selectors (`AttrSelector`)**: Parses `[epub|type~='pagebreak']`, `[epub|type~='z3998:author']`, `[attr='val']`, and `[attr]`, stripping namespace prefixes (`epub|type` → `type`) and checking `:` only on `base_part` so colons inside quoted attribute values (`z3998:author`) match cleanly.
- **Specificity**: Matched rules sort by `((id_count, class_or_attr_count, tag_count), source_order)` before applying `style="..."` inline declarations.

---

## 5. Resilient XHTML Chapter Parsing

**File:** [engine/src/content/xhtml.rs](file:///c:/GameDev/Swordigo2/epub-reader/engine/src/content/xhtml.rs)

`parse_xhtml_chapter` uses `quick_xml::Reader` with `check_end_names = false` and an explicit `StackFrame` stack:

- **Head Metadata & Stylesheets**: Extracts `<title>`, `<link rel="stylesheet">`, and `<style>` blocks, loading linked CSS and `@import` files with cycle detection (`visited_css`).
- **Void HTML Elements**: `area`, `base`, `br`, `col`, `embed`, `hr`, `img`, `input`, `link`, `meta`, `param`, `source`, `track`, `wbr` never push stack frames even when written without `/>` in HTML5 EPUBs.
- **Subtree Skipping**: `<head>`, `<script>`, `<style>`, `<audio>`, `<video>`, `<noscript>`, `<canvas>`, and elements with `display: none` / `visibility: hidden` (`computed.hidden`) are ignored safely.
- **SVG Cover Support**: Inside `<svg>`, vector primitives are ignored while `<image xlink:href="...">` / `<image href="...">` is extracted as a centered `BlockNode::Image`.
- **`display: block` Inline Promotion**: Inline tags (`<span>`, `<a>`) with `display: block` (common for poetry `.line` and heading `.subhd` in EPUBs) become `BlockContainer`s inside flow containers or emit `InlineNode::LineBreak` boundaries inside headings/paragraphs.
- **Preformatted & Tabular Content**: `<pre>` preserves `\n` newlines and spaces in monospace; `<table>`/`<tr>`/`<th>`/`<td>` and `<dl>`/`<dt>`/`<dd>` map to structured block containers so dedications, title tables, and glossaries remain readable.
- **Anchors & Entities**: Captures `id` and `name` attributes (`anchor_ids` on `BlockNode` and `InlineNode::Anchor`) for `#fragment` navigation; decodes XML, numeric (`&#...;`, `&#x...;`), and Latin-1/HTML typography entities (`decode_entities`), stripping `&shy;` soft hyphens.

---

## 6. Resource Management & Image Decoding

**File:** [engine/src/resource/mod.rs](file:///c:/GameDev/Swordigo2/epub-reader/engine/src/resource/mod.rs)

- **Chapter Cache**: `ResourceManager::get_chapter(spine_index)` parses each chapter once and caches its `ChapterDocument`. Standalone image spine items (`media_type.starts_with("image/")` or `.png`/`.jpg`/`.gif`/`.webp`) are wrapped in `image_spine_chapter`.
- **Image Decoder Cache**: `ResourceManager::get_image(path)` decodes PNG, JPEG, GIF, and WebP bytes synchronously in Rust via `image::load_from_memory`, downscaling images exceeding `1600px` (`FilterType::Triangle`) to bound memory. Missing or corrupt images cache `CachedImage::Missing(reason)` so layout renders a labeled placeholder instead of crashing.

---

## 7. Layout Engine

**File:** [engine/src/layout/mod.rs](file:///c:/GameDev/Swordigo2/epub-reader/engine/src/layout/mod.rs)

- **`TextMeasurer` Trait**: Decouples layout math from the browser DOM (`CanvasTextMeasurer` in WASM vs. `MockTextMeasurer` in native `cargo test`).
- **Word-Width Memoization**: `LayoutContext::measure_cached` caches `font_css -> word -> width` per layout pass, drastically reducing WASM-to-JS `ctx.measureText` crossings on large chapters.
- **Responsive Reading Column**: Caps reading width at `720px` with responsive side margins (`18px` `< 540px`, `32px` `< 840px`, `48px` `>= 840px`), centered horizontally.
- **Inline Wrapping & Typography**:
  - Applies `TextTransform` (`Uppercase`, `Lowercase`, `Capitalize`).
  - Splits oversized words/URLs by character (`allow_break_before: true`) so nothing overflows narrow viewports, while grouping adjacent inline spans without spaces (`<em>word</em>.`) into indivisible clusters.
  - Supports first-line `text_indent`, `TextAlign::Left`/`Center`/`Right`/`Justify` (distributing extra space across gaps on non-final lines), list gutter markers (`•`, `1.`, `2.`), blockquote left borders, and image aspect-ratio scaling (`width` / `max-width` / `margin: auto`).
  - Merges contiguous runs on the same line sharing identical styles to minimize `fillText` calls.
- **Dark/Light Contrast Guard**: In Dark mode, dark publisher text colors (`luminance() < 0.25`) remap to the theme's light text color (`#e5e7eb`); in Light mode, near-white text (`luminance() > 0.85`) remaps to dark text (`#1f2937`).
- **Anchor Map**: `ChapterLayout.anchors` maps every `id` / `name` to `(y - 16.0).max(0.0)`.

---

## 8. Windowed HiDPI Canvas 2D Rendering

**Files:** [engine/src/render/mod.rs](file:///c:/GameDev/Swordigo2/epub-reader/engine/src/render/mod.rs), [src/main.ts](file:///c:/GameDev/Swordigo2/epub-reader/src/main.ts), [src/styles.css](file:///c:/GameDev/Swordigo2/epub-reader/src/styles.css)

### Virtual/Sticky Viewport Canvas

Browsers cap `<canvas>` maximum height and allocate large backing bitmaps for tall canvases. Instead, the reader uses:
- `#reader-viewport` (`overflow-y: auto`) for native desktop wheel and mobile touch scrolling.
- `.canvas-sticky-layer` (`position: sticky; top: 0; height: 100%;`) holding a single viewport-sized `<canvas>`.
- `#scroll-spacer` sized to `max(0, ceil(totalHeight - viewportHeight))` so the scrollbar reflects the exact chapter height.

During `CanvasRenderer::render`:
1. Canvas backing dimensions equal `(viewport_width * dpr, viewport_height * dpr)` (`dpr` clamped to `1.0..=3.0`) with `ctx.set_transform(dpr, 0, 0, dpr, 0, 0)`.
2. Only `LayoutItem`s whose vertical bounds `[y0, y1]` overlap `[scroll_y - 100, scroll_y + viewport_height + 100]` are drawn, translated by `-clamped_scroll`.
3. Canvas state changes (`set_font`, `set_fill_style_str`) are skipped when consecutive items match `last_font` / `last_fill`.
4. Decoded images are uploaded once into cached offscreen `HtmlCanvasElement`s via `ImageData` and drawn with `draw_image_with_html_canvas_element_and_dw_and_dh`.

### Scroll & Anchor Preservation

In `ReaderController` ([src/main.ts](file:///c:/GameDev/Swordigo2/epub-reader/src/main.ts)), `activeFragment` tracks the latest TOC anchor until manual user scrolling clears it (`ignoreNextScrollClear` prevents programmatic `scrollTop` updates from clearing it). On window resize, TOC drawer toggle, or font-size change, `restoreScrollPosition` either re-anchors to `engine.get_anchor_y(activeFragment)` or restores the exact proportional `scrollRatio`.

---

## 9. Build, Testing & Constraints

- **Native Rust Tests** ([engine/tests/integration.rs](file:///c:/GameDev/Swordigo2/epub-reader/engine/tests/integration.rs)): Because `wasm-bindgen` and `web-sys` items are gated behind `#[cfg(target_arch = "wasm32")]`, `cargo test` compiles and tests the full archive, OPF, TOC, CSS, XHTML, image decoder, and layout pipeline natively on the host OS.
- **WASM + Frontend Build**: `npm run build` runs `wasm-pack build engine --target web --out-dir ../pkg`, `tsc`, and `vite build`, emitting the production bundle in `dist/`.
- **Out-of-Scope by Design (MVP)**: DRM-protected EPUBs, fixed-layout EPUBs, scripting inside EPUB documents, audio/video playback, bookmarks, highlights, and annotations.
