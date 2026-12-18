use std::io::{Cursor, Write};
use std::path::Path;

use epub_engine::content::css::RgbaColor;
use epub_engine::epub::EpubBook;
use epub_engine::error::EpubError;
use epub_engine::layout::{
    compute_chapter_layout, LayoutConfig, LayoutItem, TextMeasurer, ThemeMode,
};
use epub_engine::resource::{CachedImage, ResourceManager};
use image::{ImageBuffer, Rgba};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

struct MockTextMeasurer;

impl TextMeasurer for MockTextMeasurer {
    fn measure_width(&mut self, text: &str, font_css: &str) -> f64 {
        let px = font_css
            .split_whitespace()
            .find_map(|tok| tok.strip_suffix("px").and_then(|n| n.parse::<f64>().ok()))
            .unwrap_or(16.0);
        text.chars().count() as f64 * (px * 0.52)
    }
}

fn generate_sample_png() -> Vec<u8> {
    let width = 320u32;
    let height = 180u32;
    let img: ImageBuffer<Rgba<u8>, Vec<u8>> = ImageBuffer::from_fn(width, height, |x, y| {
        let r = ((x * 255) / width) as u8;
        let g = ((y * 255) / height) as u8;
        let b = 160u8;
        if x < 6 || y < 6 || x >= width - 6 || y >= height - 6 {
            Rgba([30, 58, 138, 255])
        } else {
            Rgba([r, g, b, 255])
        }
    });
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, image::ImageFormat::Png)
        .expect("encode sample PNG");
    buf.into_inner()
}

fn build_sample_epub(omit_optional_resources: bool) -> Vec<u8> {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        zip.start_file("mimetype", stored).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();

        zip.start_file("META-INF/container.xml", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
        )
        .unwrap();

        zip.start_file("OEBPS/content.opf", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" unique-identifier="bookid" version="3.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="bookid">urn:uuid:11111111-2222-3333-4444-555555555555</dc:identifier>
    <dc:title>Chronicles of the Rustacean Archive</dc:title>
    <dc:creator>Ada Lovelace</dc:creator>
    <dc:creator>Ferris the Crab</dc:creator>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="css" href="styles/book.css" media-type="text/css"/>
    <item id="img1" href="images/diagram.png" media-type="image/png"/>
    <item id="ch1" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch2" href="text/chapter2.xhtml" media-type="application/xhtml+xml"/>
    <item id="ch3" href="text/chapter3.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="ch1"/>
    <itemref idref="ch2"/>
    <itemref idref="ch3"/>
  </spine>
</package>"#,
        )
        .unwrap();

        zip.start_file("OEBPS/nav.xhtml", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
  <head><title>Table of Contents</title></head>
  <body>
    <nav epub:type="toc">
      <ol>
        <li><a href="text/chapter1.xhtml">Chapter 1: Foundations</a></li>
        <li><a href="text/chapter2.xhtml">Chapter 2: Typography &amp; Lists</a></li>
        <li><a href="text/chapter3.xhtml">Chapter 3: Illustrations &amp; Epilogue</a></li>
      </ol>
    </nav>
  </body>
</html>"#,
        )
        .unwrap();

        zip.start_file("OEBPS/toc.ncx", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <navMap>
    <navPoint id="np1" playOrder="1"><navLabel><text>Chapter 1: Foundations</text></navLabel><content src="text/chapter1.xhtml"/></navPoint>
    <navPoint id="np2" playOrder="2"><navLabel><text>Chapter 2: Typography &amp; Lists</text></navLabel><content src="text/chapter2.xhtml"/></navPoint>
    <navPoint id="np3" playOrder="3"><navLabel><text>Chapter 3: Illustrations &amp; Epilogue</text></navLabel><content src="text/chapter3.xhtml"/></navPoint>
  </navMap>
</ncx>"#,
        )
        .unwrap();

        if !omit_optional_resources {
            zip.start_file("OEBPS/styles/book.css", deflated).unwrap();
            zip.write_all(
                br#"
body { line-height: 1.6; color: #111827; }
h1 { text-align: center; color: #1e3a8a; }
.lead { font-size: 1.15em; }
.note { background-color: #eef2ff; padding: 10px 14px; margin: 12px 0; }
"#,
            )
            .unwrap();

            zip.start_file("OEBPS/images/diagram.png", deflated).unwrap();
            zip.write_all(&generate_sample_png()).unwrap();
        }

        zip.start_file("OEBPS/text/chapter1.xhtml", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head>
    <title>Chapter 1: Foundations</title>
    <link rel="stylesheet" type="text/css" href="../styles/book.css"/>
  </head>
  <body>
    <h1>Chapter 1: Foundations</h1>
    <p class="lead">Welcome to the <strong>Rust + WebAssembly</strong> EPUB reader test book. This opening paragraph verifies <em>inline formatting</em>, including <b>bold text</b>, <i>italic phrases</i>, and smart entities like &ldquo;typographic quotes&rdquo; &mdash; all rendered onto HTML Canvas.</p>
    <div class="note">
      <p>Notice how relative paths like <code>../styles/book.css</code> resolve cleanly inside the ZIP archive.<br/>Line breaks inside paragraphs are preserved as well.</p>
    </div>
    <blockquote>
      <p>Simplicity is prerequisite for reliability. Every module from ZIP extraction to Canvas rendering runs locally in the browser.</p>
    </blockquote>
    <hr/>
    <p style="text-align: right; color: #4b5563;">&mdash; End of Chapter One</p>
  </body>
</html>"#,
        )
        .unwrap();

        zip.start_file("OEBPS/text/chapter2.xhtml", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head>
    <title>Chapter 2: Typography &amp; Lists</title>
    <link rel="stylesheet" type="text/css" href="../styles/book.css"/>
  </head>
  <body>
    <h1>Chapter 2: Typography &amp; Lists</h1>
    <h2>Unordered Architecture Checklist</h2>
    <ul>
      <li><strong>EPUB Archive:</strong> ZIP extraction and path normalization.</li>
      <li><strong>OPF Parser:</strong> Metadata, manifest items, and spine order.</li>
      <li><strong>Layout Engine:</strong> Responsive wrapping for desktop and mobile viewports.</li>
    </ul>
    <h3>Ordered Reading Pipeline</h3>
    <ol>
      <li>Read uploaded bytes into WebAssembly linear memory.</li>
      <li>Parse XHTML structure into block and inline nodes.</li>
      <li>Measure text widths and draw visible items to Canvas 2D.</li>
    </ol>
    <h4>Subheading Level 4</h4>
    <h5>Subheading Level 5</h5>
    <h6>Subheading Level 6</h6>
    <p style="text-align: justify;">Justified paragraphs distribute extra horizontal space evenly between words on wrapped lines while keeping the final line aligned cleanly to the left margin. Long tokens like https://example.org/rust/wasm/epub/reader/very-long-segment-that-must-wrap-cleanly also wrap safely without overflowing.</p>
  </body>
</html>"#,
        )
        .unwrap();

        zip.start_file("OEBPS/text/chapter3.xhtml", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
  <head>
    <title>Chapter 3: Illustrations &amp; Epilogue</title>
    <link rel="stylesheet" type="text/css" href="../styles/book.css"/>
  </head>
  <body>
    <h1>Chapter 3: Illustrations &amp; Epilogue</h1>
    <p>Below is an embedded PNG illustration decoded directly in Rust and rendered onto the Canvas 2D surface:</p>
    <img src="../images/diagram.png" alt="Gradient test illustration"/>
    <p>Even when an optional resource is missing or an unsupported tag like <custom-tag>appears</custom-tag>, the reader preserves inner text and renders cleanly without crashing.</p>
  </body>
</html>"#,
        )
        .unwrap();

        zip.finish().unwrap();
    }
    buf.into_inner()
}

#[test]
fn parses_sample_epub_and_layouts_all_chapters() {
    let bytes = build_sample_epub(false);

    // Also emit sample EPUB files so the web app's "Load Sample Book" button works immediately.
    let public_sample = Path::new("../public/sample-book.epub");
    if let Some(parent) = public_sample.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(public_sample, &bytes).unwrap();

    let samples_copy = Path::new("../samples/sample-book.epub");
    if let Some(parent) = samples_copy.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(samples_copy, &bytes).unwrap();

    let book = EpubBook::from_bytes(bytes).expect("parse valid sample epub");
    assert_eq!(book.opf.metadata.title, "Chronicles of the Rustacean Archive");
    assert_eq!(
        book.opf.metadata.authors,
        vec!["Ada Lovelace".to_string(), "Ferris the Crab".to_string()]
    );
    assert_eq!(book.opf.spine.len(), 3);
    assert_eq!(book.toc.len(), 3);
    assert_eq!(book.toc[0].spine_index, Some(0));
    assert_eq!(book.toc[1].spine_index, Some(1));
    assert_eq!(book.toc[2].spine_index, Some(2));

    let mut resources = ResourceManager::new(book);
    let mut measurer = MockTextMeasurer;

    // Test all 3 chapters + viewport widths + font sizes + light/dark themes.
    for chapter_idx in 0..3 {
        let doc = resources.get_chapter(chapter_idx).unwrap().clone();
        assert!(doc.warnings.is_empty(), "unexpected warnings: {:?}", doc.warnings);

        let mobile_layout = compute_chapter_layout(
            chapter_idx,
            &doc,
            &mut resources,
            &mut measurer,
            &LayoutConfig {
                viewport_width: 360.0,
                base_font_size: 16.0,
                theme: ThemeMode::Light,
            },
        );
        let desktop_layout = compute_chapter_layout(
            chapter_idx,
            &doc,
            &mut resources,
            &mut measurer,
            &LayoutConfig {
                viewport_width: 1200.0,
                base_font_size: 16.0,
                theme: ThemeMode::Light,
            },
        );
        let large_font_layout = compute_chapter_layout(
            chapter_idx,
            &doc,
            &mut resources,
            &mut measurer,
            &LayoutConfig {
                viewport_width: 1200.0,
                base_font_size: 26.0,
                theme: ThemeMode::Dark,
            },
        );

        assert!(mobile_layout.column_width < desktop_layout.column_width);
        assert!(large_font_layout.total_height > desktop_layout.total_height);

        // Verify no text line overflows the reading column on narrow viewports.
        for item in &mobile_layout.items {
            if let LayoutItem::TextLine { runs, .. } = item {
                for run in runs {
                    let w = measurer.measure_width(&run.text, &run.font_css);
                    assert!(
                        run.x + w <= mobile_layout.column_x + mobile_layout.column_width + 2.0,
                        "Text overflowed column in chapter {chapter_idx}: '{}' (x={}, w={}, col_end={})",
                        run.text,
                        run.x,
                        w,
                        mobile_layout.column_x + mobile_layout.column_width
                    );
                }
            }
        }
    }

    // Verify chapter 3 image decoded cleanly.
    match resources.get_image("OEBPS/images/diagram.png") {
        CachedImage::Ready(img) => {
            assert_eq!(img.width, 320);
            assert_eq!(img.height, 180);
        }
        CachedImage::Missing(reason) => panic!("Expected image to decode, got missing: {reason}"),
    }

    // Verify dark mode remaps dark publisher colors (`#111827`) to readable light text.
    let ch1 = resources.get_chapter(0).unwrap().clone();
    let dark_layout = compute_chapter_layout(
        0,
        &ch1,
        &mut resources,
        &mut measurer,
        &LayoutConfig {
            viewport_width: 900.0,
            base_font_size: 18.0,
            theme: ThemeMode::Dark,
        },
    );
    let has_light_text = dark_layout.items.iter().any(|it| match it {
        LayoutItem::TextLine { runs, .. } => runs
            .iter()
            .any(|r| r.color == RgbaColor::rgb(229, 231, 235)),
        _ => false,
    });
    assert!(has_light_text, "Dark mode should remap dark publisher text color");
}

#[test]
fn handles_missing_optional_css_and_image_gracefully() {
    let bytes = build_sample_epub(true);
    let book = EpubBook::from_bytes(bytes).expect("EPUB without optional CSS/img should still open");
    let mut resources = ResourceManager::new(book);
    let mut measurer = MockTextMeasurer;

    let ch3 = resources.get_chapter(2).unwrap().clone();
    assert!(!ch3.warnings.is_empty(), "Missing stylesheet should emit a warning");

    let layout = compute_chapter_layout(
        2,
        &ch3,
        &mut resources,
        &mut measurer,
        &LayoutConfig {
            viewport_width: 800.0,
            base_font_size: 18.0,
            theme: ThemeMode::Light,
        },
    );

    let missing_img = layout.items.iter().find_map(|item| match item {
        LayoutItem::Image {
            missing_reason,
            alt,
            ..
        } => Some((missing_reason.clone(), alt.clone())),
        _ => None,
    });
    assert!(missing_img.is_some());
    let (reason, alt) = missing_img.unwrap();
    assert!(reason.is_some());
    assert_eq!(alt, "Gradient test illustration");
}

#[test]
fn rejects_corrupted_and_invalid_epubs_with_clear_errors() {
    let err = EpubBook::from_bytes(b"not a zip file".to_vec())
        .err()
        .expect("should reject non-zip");
    assert!(matches!(err, EpubError::InvalidArchive(_)));

    // Valid ZIP with wrong mimetype
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let opts = SimpleFileOptions::default();
        zip.start_file("mimetype", opts).unwrap();
        zip.write_all(b"application/pdf").unwrap();
        zip.finish().unwrap();
    }
    let err = EpubBook::from_bytes(buf.into_inner())
        .err()
        .expect("should reject invalid mimetype");
    assert!(matches!(err, EpubError::InvalidMimetype(_)));
}

#[test]
fn supports_real_world_epub_quirks_svg_cover_css_chains_fragments_and_encodings() {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        // Intentionally omit `mimetype` and `container.xml`? Include container.xml but omit `mimetype`
        zip.start_file("META-INF/container.xml", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
        )
        .unwrap();

        zip.start_file("content.opf", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Real-World Quirks Book</dc:title>
    <dc:creator>Jules Verne</dc:creator>
  </metadata>
  <manifest>
    <item id="ncx" href="toc.ncx" media-type="application/x-dtbncx+xml"/>
    <item id="css" href="main.css" media-type="text/css"/>
    <item id="coverimg" href="cover.png" media-type="image/png"/>
    <item id="cover" href="cover.xhtml" media-type="application/xhtml+xml"/>
    <item id="body" href="book.xhtml" media-type="application/xhtml+xml"/>
    <item id="imgspine" href="cover.png" media-type="image/png"/>
  </manifest>
  <spine toc="ncx">
    <itemref idref="cover"/>
    <itemref idref="body"/>
    <itemref idref="imgspine"/>
  </spine>
</package>"#,
        )
        .unwrap();

        zip.start_file("toc.ncx", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <navMap>
    <navPoint id="n1" playOrder="1"><navLabel><text>Cover</text></navLabel><content src="cover.xhtml"/></navPoint>
    <navPoint id="n2" playOrder="2"><navLabel><text>Part One</text></navLabel><content src="book.xhtml#part1"/></navPoint>
    <navPoint id="n3" playOrder="3"><navLabel><text>Part Two</text></navLabel><content src="book.xhtml#part2"/></navPoint>
  </navMap>
</ncx>"#,
        )
        .unwrap();

        zip.start_file("cover.png", deflated).unwrap();
        zip.write_all(&generate_sample_png()).unwrap();

        zip.start_file("main.css", deflated).unwrap();
        zip.write_all(
            br#"
.hidden-note { display: none; }
.footnote p { font-size: 0.75em; text-align: right; }
p { text-indent: 1.5em; }
.upper { text-transform: uppercase; text-decoration: underline; }
"#,
        )
        .unwrap();

        // SVG cover page
        zip.start_file("cover.xhtml", deflated).unwrap();
        zip.write_all(
            br#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink">
<body>
  <svg viewBox="0 0 320 180">
    <image width="320" height="180" xlink:href="cover.png"/>
  </svg>
</body>
</html>"#,
        )
        .unwrap();

        // Windows-1252 encoded chapter with HTML entities, descendant selectors, display:none, pre, table, and fragments
        zip.start_file("book.xhtml", deflated).unwrap();
        let mut xhtml_bytes = br#"<?xml version="1.0" encoding="ISO-8859-1"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><link rel="stylesheet" href="main.css"/><meta charset="ISO-8859-1"></head>
<body>
  <div class="hidden-note"><p>SECRET HIDDEN TEXT</p></div>
  <h2 id="part1" class="upper">Part One: Caf"#.to_vec();
        xhtml_bytes.push(0xE9); // Windows-1252 / Latin-1 'é'
        xhtml_bytes.extend_from_slice(
            br#" &laquo;Nautilus&raquo;</h2>
  <p>First novel paragraph with text&shy;indent and <u>underlined</u> words.</p>
  <pre>line 1
  line 2</pre>
  <table><tr><th>Item</th><td>Value</td></tr></table>
  <div class="footnote"><p>Tiny footnote only</p></div>
  <h2 id="part2">Part Two</h2>
  <p>Final section.</p>
</body>
</html>"#,
        );
        zip.write_all(&xhtml_bytes).unwrap();
        zip.finish().unwrap();
    }

    let book = EpubBook::from_bytes(buf.into_inner()).expect("parse real-world quirks epub");
    assert_eq!(book.toc.len(), 3);
    assert_eq!(book.toc[1].fragment.as_deref(), Some("part1"));
    assert_eq!(book.toc[2].fragment.as_deref(), Some("part2"));
    assert_eq!(book.toc[2].spine_index, Some(1));

    let mut res = ResourceManager::new(book);
    let mut measurer = MockTextMeasurer;

    // 1. SVG cover renders image!
    let cover_doc = res.get_chapter(0).unwrap().clone();
    let cover_layout = compute_chapter_layout(
        0,
        &cover_doc,
        &mut res,
        &mut measurer,
        &LayoutConfig {
            viewport_width: 800.0,
            base_font_size: 18.0,
            theme: ThemeMode::Light,
        },
    );
    assert!(
        cover_layout
            .items
            .iter()
            .any(|it| matches!(it, LayoutItem::Image { missing_reason: None, .. })),
        "SVG cover image should be extracted and decoded"
    );

    // 2. Body chapter: hidden text excluded, Latin-1 decoded, upper/underline applied, anchors recorded, `.footnote p` doesn't shrink main `<p>`
    let body_doc = res.get_chapter(1).unwrap().clone();
    let body_layout = compute_chapter_layout(
        1,
        &body_doc,
        &mut res,
        &mut measurer,
        &LayoutConfig {
            viewport_width: 800.0,
            base_font_size: 18.0,
            theme: ThemeMode::Light,
        },
    );

    let all_text: Vec<String> = body_layout
        .items
        .iter()
        .filter_map(|it| match it {
            LayoutItem::TextLine { runs, .. } => {
                Some(runs.iter().map(|r| r.text.as_str()).collect::<String>())
            }
            _ => None,
        })
        .collect();
    let joined = all_text.join("\n");
    assert!(!joined.contains("SECRET HIDDEN TEXT"));
    assert!(joined.contains("PART ONE: CAFÉ «NAUTILUS»"), "got: {joined}");
    assert!(joined.contains("textindent"), "shy entity should strip cleanly: {joined}");
    assert!(joined.contains("line 2"), "pre newlines preserved: {joined}");

    let p1_y = *body_layout.anchors.get("part1").expect("part1 anchor");
    let p2_y = *body_layout.anchors.get("part2").expect("part2 anchor");
    assert!(p2_y > p1_y);

    // 3. Standalone spine image renders cleanly
    let img_doc = res.get_chapter(2).unwrap().clone();
    let img_layout = compute_chapter_layout(
        2,
        &img_doc,
        &mut res,
        &mut measurer,
        &LayoutConfig {
            viewport_width: 800.0,
            base_font_size: 18.0,
            theme: ThemeMode::Light,
        },
    );
    assert!(img_layout
        .items
        .iter()
        .any(|it| matches!(it, LayoutItem::Image { missing_reason: None, .. })));
}

#[test]
fn supports_css_attribute_selectors_and_display_block_spans() {
    let mut buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut buf);
        let deflated = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);

        zip.start_file("META-INF/container.xml", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles><rootfile full-path="package.opf" media-type="application/oebps-package+xml"/></rootfiles>
</container>"#,
        )
        .unwrap();

        zip.start_file("package.opf", deflated).unwrap();
        zip.write_all(
            br#"<?xml version="1.0"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Poetry</dc:title></metadata>
  <manifest>
    <item id="css" href="book.css" media-type="text/css"/>
    <item id="ch" href="ch.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine><itemref idref="ch"/></spine>
</package>"#,
        )
        .unwrap();

        zip.start_file("book.css", deflated).unwrap();
        zip.write_all(
            br#"
.line { display: block; }
.subhd { display: block; }
span[epub|type~='pagebreak'] { font-size: smaller; color: rgb(180,180,180); }
div[epub|type~='z3998:author'] { font-size: small; font-weight: bold; text-align: center; }
"#,
        )
        .unwrap();

        zip.start_file("ch.xhtml", deflated).unwrap();
        zip.write_all(
            br#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<head><link rel="stylesheet" href="book.css"/></head>
<body>
  <h2>SECTION IV <span class="subhd">FAIRY STORIES</span></h2>
  <div epub:type="z3998:author">SAMUEL TAYLOR COLERIDGE</div>
  <p>Before <span epub:type="pagebreak">178</span> after</p>
  <div class="poem">
    <span class="line">Roses are red</span>
    <span class="line">Violets are blue</span>
  </div>
</body>
</html>"#,
        )
        .unwrap();
        zip.finish().unwrap();
    }

    let book = EpubBook::from_bytes(buf.into_inner()).unwrap();
    let mut res = ResourceManager::new(book);
    let mut measurer = MockTextMeasurer;
    let doc = res.get_chapter(0).unwrap().clone();
    let layout = compute_chapter_layout(
        0,
        &doc,
        &mut res,
        &mut measurer,
        &LayoutConfig {
            viewport_width: 800.0,
            base_font_size: 18.0,
            theme: ThemeMode::Light,
        },
    );

    let lines: Vec<String> = layout
        .items
        .iter()
        .filter_map(|it| match it {
            LayoutItem::TextLine { runs, .. } => {
                Some(runs.iter().map(|r| r.text.as_str()).collect::<String>())
            }
            _ => None,
        })
        .collect();

    assert!(lines.iter().any(|l| l == "SECTION IV"), "lines: {lines:?}");
    assert!(lines.iter().any(|l| l == "FAIRY STORIES"), "lines: {lines:?}");
    assert!(lines.iter().any(|l| l == "Roses are red"), "lines: {lines:?}");
    assert!(lines.iter().any(|l| l == "Violets are blue"), "lines: {lines:?}");

    let has_muted_pagebreak = layout.items.iter().any(|it| match it {
        LayoutItem::TextLine { runs, .. } => runs
            .iter()
            .any(|r| r.text == "178" && r.color == RgbaColor::rgb(180, 180, 180) && r.font_size < 16.0),
        _ => false,
    });
    assert!(has_muted_pagebreak, "pagebreak span should be styled muted and smaller");

    let author_centered_bold = layout.items.iter().any(|it| match it {
        LayoutItem::TextLine { runs, .. } => runs.iter().any(|r| {
            r.text == "SAMUEL TAYLOR COLERIDGE"
                && r.x > layout.column_x + 40.0
                && r.font_css.contains("bold")
        }),
        _ => false,
    });
    assert!(author_centered_bold, "z3998:author div should be centered and bold");
}

#[test]
fn handles_nested_svg_and_leading_anchor_whitespace() {
    let buf = Vec::new();
    let mut zip = ZipWriter::new(Cursor::new(buf));
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let deflated = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);

    zip.start_file("mimetype", stored).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();
    zip.start_file("META-INF/container.xml", deflated).unwrap();
    zip.write_all(br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#).unwrap();
    zip.start_file("OEBPS/content.opf", deflated).unwrap();
    zip.write_all(br#"<?xml version="1.0"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:title>Parser Fixes Test</dc:title><dc:creator>Test</dc:creator></metadata><manifest><item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/><item id="img" href="cover.png" media-type="image/png"/></manifest><spine><itemref idref="ch1"/></spine></package>"#).unwrap();
    zip.start_file("OEBPS/cover.png", deflated).unwrap();
    zip.write_all(&generate_sample_png()).unwrap();
    zip.start_file("OEBPS/ch1.xhtml", deflated).unwrap();
    zip.write_all(br#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink"><body>
      <svg viewBox="0 0 100 100"><svg viewBox="0 0 50 50"><rect/></svg><image xlink:href="cover.png"/></svg>
      <p><a id="p1"/>   Leading anchor text</p>
    </body></html>"#).unwrap();

    let epub_bytes = zip.finish().unwrap().into_inner();
    let book = EpubBook::from_bytes(epub_bytes).unwrap();
    let mut res = ResourceManager::new(book);
    let doc = res.get_chapter(0).unwrap().clone();

    let has_cover = doc.blocks.iter().any(|b| matches!(b, epub_engine::content::xhtml::BlockNode::Image { resolved_path, .. } if resolved_path == "OEBPS/cover.png"));
    assert!(has_cover, "Nested <svg> should not close outer <svg> before <image>");

    let has_trimmed_text = doc.blocks.iter().any(|b| match b {
        epub_engine::content::xhtml::BlockNode::Paragraph { inlines, .. } => inlines.iter().any(|inl| match inl {
            epub_engine::content::xhtml::InlineNode::Text { text, .. } => text == "Leading anchor text",
            _ => false,
        }),
        _ => false,
    });
    assert!(has_trimmed_text, "Whitespace after leading empty <a> anchor should be trimmed");
}
