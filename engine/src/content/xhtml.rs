use std::collections::HashSet;

use quick_xml::events::Event;
use quick_xml::Reader;

use crate::content::css::{
    extract_css_imports, parse_length, CssLength, ElementKey, FontFamily, RgbaColor, StyleSpec,
    Stylesheet, TextTransform,
};
use crate::epub::archive::{resolve_relative_path, EpubArchive};

#[derive(Debug, Clone)]
pub struct InlineStyle {
    pub font_scale: f64,
    pub bold: bool,
    pub italic: bool,
    pub font_family: FontFamily,
    pub text_transform: TextTransform,
    pub underline: bool,
    pub strikethrough: bool,
    pub color: Option<RgbaColor>,
    pub background_color: Option<RgbaColor>,
}

impl From<&StyleSpec> for InlineStyle {
    fn from(spec: &StyleSpec) -> Self {
        Self {
            font_scale: spec.font_scale,
            bold: spec.bold,
            italic: spec.italic,
            font_family: spec.font_family,
            text_transform: spec.text_transform,
            underline: spec.underline,
            strikethrough: spec.strikethrough,
            color: spec.color,
            background_color: spec.background_color,
        }
    }
}

#[derive(Debug, Clone)]
pub enum InlineNode {
    Text { text: String, style: InlineStyle },
    LineBreak,
    Anchor(String),
    Image {
        resolved_path: String,
        alt: String,
        width_attr: Option<CssLength>,
        height_attr: Option<CssLength>,
    },
}

#[derive(Debug, Clone)]
pub struct ListItem {
    pub style: StyleSpec,
    pub anchor_ids: Vec<String>,
    pub blocks: Vec<BlockNode>,
}

#[derive(Debug, Clone)]
pub enum BlockNode {
    Heading {
        level: u8,
        style: StyleSpec,
        anchor_ids: Vec<String>,
        inlines: Vec<InlineNode>,
    },
    Paragraph {
        style: StyleSpec,
        anchor_ids: Vec<String>,
        inlines: Vec<InlineNode>,
    },
    Blockquote {
        style: StyleSpec,
        anchor_ids: Vec<String>,
        blocks: Vec<BlockNode>,
    },
    List {
        ordered: bool,
        style: StyleSpec,
        anchor_ids: Vec<String>,
        items: Vec<ListItem>,
    },
    Image {
        resolved_path: String,
        alt: String,
        width_attr: Option<CssLength>,
        height_attr: Option<CssLength>,
        style: StyleSpec,
        anchor_ids: Vec<String>,
    },
    HorizontalRule {
        style: StyleSpec,
        anchor_ids: Vec<String>,
    },
    Container {
        style: StyleSpec,
        anchor_ids: Vec<String>,
        blocks: Vec<BlockNode>,
    },
}

#[derive(Debug, Clone)]
pub struct ChapterDocument {
    pub path: String,
    pub title: Option<String>,
    pub body_style: StyleSpec,
    pub blocks: Vec<BlockNode>,
    pub warnings: Vec<String>,
}

/// Creates a synthetic ChapterDocument for standalone spine image entries (e.g. cover images in spine).
pub fn image_spine_chapter(image_path: &str) -> ChapterDocument {
    let mut style = StyleSpec::default_root();
    style.text_align = crate::content::css::TextAlign::Center;
    ChapterDocument {
        path: image_path.to_string(),
        title: Some("Illustration".to_string()),
        body_style: StyleSpec::default_root(),
        blocks: vec![BlockNode::Image {
            resolved_path: image_path.to_string(),
            alt: "Illustration".to_string(),
            width_attr: None,
            height_attr: None,
            style,
            anchor_ids: Vec::new(),
        }],
        warnings: Vec::new(),
    }
}

/// Parses an XHTML chapter document, loading referenced stylesheets and `@import`s from `archive`.
pub fn parse_xhtml_chapter(
    archive: &EpubArchive,
    chapter_path: &str,
    xhtml: &str,
) -> ChapterDocument {
    let mut stylesheet = Stylesheet::default();
    let mut warnings = Vec::new();
    let mut title: Option<String> = None;

    let (linked_css, inline_css, parsed_title) = extract_head_metadata(xhtml);
    if !parsed_title.is_empty() {
        title = Some(parsed_title);
    }

    let mut visited_css = HashSet::new();
    for href in linked_css {
        let resolved = resolve_relative_path(chapter_path, &href);
        load_stylesheet_recursive(archive, &resolved, &mut stylesheet, &mut visited_css, &mut warnings);
    }
    for css_text in inline_css {
        for imp in extract_css_imports(&css_text) {
            let resolved_imp = resolve_relative_path(chapter_path, &imp);
            load_stylesheet_recursive(
                archive,
                &resolved_imp,
                &mut stylesheet,
                &mut visited_css,
                &mut warnings,
            );
        }
        stylesheet.merge(Stylesheet::parse(&css_text));
    }

    let mut reader = Reader::from_str(xhtml);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = false;

    enum FrameKind {
        Root {
            blocks: Vec<BlockNode>,
            pending_inlines: Vec<InlineNode>,
        },
        Body {
            blocks: Vec<BlockNode>,
            pending_inlines: Vec<InlineNode>,
        },
        BlockContainer {
            tag: String,
            blocks: Vec<BlockNode>,
            pending_inlines: Vec<InlineNode>,
        },
        Heading {
            level: u8,
            inlines: Vec<InlineNode>,
        },
        Paragraph {
            inlines: Vec<InlineNode>,
            preformatted: bool,
        },
        Blockquote {
            blocks: Vec<BlockNode>,
            pending_inlines: Vec<InlineNode>,
        },
        List {
            ordered: bool,
            items: Vec<ListItem>,
        },
        ListItemFrame {
            blocks: Vec<BlockNode>,
            pending_inlines: Vec<InlineNode>,
        },
        Inline {
            tag: String,
            break_after: bool,
        },
        Svg {
            blocks: Vec<BlockNode>,
            depth: usize,
        },
        Ignored {
            tag: String,
        },
    }

    struct StackFrame {
        kind: FrameKind,
        style: StyleSpec,
        element_key: ElementKey,
        anchor_ids: Vec<String>,
    }

    impl StackFrame {
        fn tag_matches(&self, closing: &str) -> bool {
            match &self.kind {
                FrameKind::Root { .. } => false,
                FrameKind::Body { .. } => closing == "body",
                FrameKind::BlockContainer { tag, .. } => tag == closing,
                FrameKind::Heading { level, .. } => closing == format!("h{level}"),
                FrameKind::Paragraph { preformatted, .. } => {
                    if *preformatted {
                        closing == "pre"
                    } else {
                        closing == "p" || closing == "dt"
                    }
                }
                FrameKind::Blockquote { .. } => closing == "blockquote",
                FrameKind::List { ordered, .. } => {
                    (*ordered && closing == "ol") || (!*ordered && closing == "ul")
                }
                FrameKind::ListItemFrame { .. } => closing == "li",
                FrameKind::Inline { tag, .. } => tag == closing,
                FrameKind::Svg { .. } => closing == "svg",
                FrameKind::Ignored { tag } => tag == closing,
            }
        }
    }

    fn flush_inlines(pending: &mut Vec<InlineNode>, blocks: &mut Vec<BlockNode>, style: &StyleSpec) {
        let trimmed = trim_inlines(std::mem::take(pending));
        if !trimmed.is_empty() {
            blocks.push(BlockNode::Paragraph {
                style: StyleSpec {
                    margin: crate::content::css::EdgeLengths::zero(),
                    padding: crate::content::css::EdgeLengths::zero(),
                    background_color: None,
                    ..style.clone()
                },
                anchor_ids: Vec::new(),
                inlines: trimmed,
            });
        }
    }

    fn push_inline(stack: &mut [StackFrame], inline: InlineNode) {
        for frame in stack.iter_mut().rev() {
            match &mut frame.kind {
                FrameKind::Heading { inlines, .. }
                | FrameKind::Paragraph { inlines, .. } => {
                    inlines.push(inline);
                    return;
                }
                FrameKind::BlockContainer {
                    pending_inlines, ..
                }
                | FrameKind::Blockquote {
                    pending_inlines, ..
                }
                | FrameKind::ListItemFrame {
                    pending_inlines, ..
                }
                | FrameKind::Body {
                    pending_inlines, ..
                }
                | FrameKind::Root {
                    pending_inlines, ..
                } => {
                    pending_inlines.push(inline);
                    return;
                }
                FrameKind::Inline { .. } => continue,
                FrameKind::List { .. } | FrameKind::Svg { .. } | FrameKind::Ignored { .. } => {
                    return
                }
            }
        }
    }

    fn push_block(stack: &mut [StackFrame], block: BlockNode) {
        for frame in stack.iter_mut().rev() {
            let frame_style = frame.style.clone();
            match &mut frame.kind {
                FrameKind::Svg { blocks, .. } => {
                    blocks.push(block);
                    return;
                }
                FrameKind::BlockContainer {
                    blocks,
                    pending_inlines,
                    ..
                }
                | FrameKind::Blockquote {
                    blocks,
                    pending_inlines,
                }
                | FrameKind::ListItemFrame {
                    blocks,
                    pending_inlines,
                }
                | FrameKind::Body {
                    blocks,
                    pending_inlines,
                }
                | FrameKind::Root {
                    blocks,
                    pending_inlines,
                } => {
                    flush_inlines(pending_inlines, blocks, &frame_style);
                    blocks.push(block);
                    return;
                }
                _ => continue,
            }
        }
    }

    fn finalize(frame: StackFrame, stack: &mut Vec<StackFrame>) {
        let style = frame.style;
        let anchor_ids = frame.anchor_ids;
        if style.hidden {
            return;
        }
        match frame.kind {
            FrameKind::Heading { level, inlines } => {
                let inlines = trim_inlines(inlines);
                if !inlines.is_empty() {
                    push_block(
                        stack,
                        BlockNode::Heading {
                            level,
                            style,
                            anchor_ids,
                            inlines,
                        },
                    );
                }
            }
            FrameKind::Paragraph {
                inlines,
                preformatted,
            } => {
                let inlines = if preformatted {
                    inlines
                } else {
                    trim_inlines(inlines)
                };
                if !inlines.is_empty() {
                    push_block(
                        stack,
                        BlockNode::Paragraph {
                            style,
                            anchor_ids,
                            inlines,
                        },
                    );
                }
            }
            FrameKind::Blockquote {
                mut blocks,
                mut pending_inlines,
            } => {
                flush_inlines(&mut pending_inlines, &mut blocks, &style);
                if !blocks.is_empty() {
                    push_block(
                        stack,
                        BlockNode::Blockquote {
                            style,
                            anchor_ids,
                            blocks,
                        },
                    );
                }
            }
            FrameKind::List { ordered, items } => {
                if !items.is_empty() {
                    push_block(
                        stack,
                        BlockNode::List {
                            ordered,
                            style,
                            anchor_ids,
                            items,
                        },
                    );
                }
            }
            FrameKind::ListItemFrame {
                mut blocks,
                mut pending_inlines,
            } => {
                flush_inlines(&mut pending_inlines, &mut blocks, &style);
                if !blocks.is_empty() {
                    for parent in stack.iter_mut().rev() {
                        if let FrameKind::List { items, .. } = &mut parent.kind {
                            items.push(ListItem {
                                style,
                                anchor_ids,
                                blocks,
                            });
                            return;
                        }
                    }
                    for b in blocks {
                        push_block(stack, b);
                    }
                }
            }
            FrameKind::BlockContainer {
                mut blocks,
                mut pending_inlines,
                ..
            } => {
                flush_inlines(&mut pending_inlines, &mut blocks, &style);
                if !blocks.is_empty() {
                    push_block(
                        stack,
                        BlockNode::Container {
                            style,
                            anchor_ids,
                            blocks,
                        },
                    );
                }
            }
            FrameKind::Svg { blocks, .. } => {
                for b in blocks {
                    push_block(stack, b);
                }
            }
            FrameKind::Body {
                mut blocks,
                mut pending_inlines,
            } => {
                flush_inlines(&mut pending_inlines, &mut blocks, &style);
                for b in blocks {
                    push_block(stack, b);
                }
            }
            FrameKind::Inline { break_after, .. } => {
                if break_after {
                    push_inline(stack, InlineNode::LineBreak);
                }
            }
            FrameKind::Root { .. } | FrameKind::Ignored { .. } => {}
        }
    }

    let root_style = StyleSpec::default_root();
    let mut stack = vec![StackFrame {
        kind: FrameKind::Root {
            blocks: Vec::new(),
            pending_inlines: Vec::new(),
        },
        style: root_style.clone(),
        element_key: ElementKey {
            tag: "html".to_string(),
            id: None,
            classes: Vec::new(),
            attrs: Vec::new(),
        },
        anchor_ids: Vec::new(),
    }];

    let mut body_style = root_style;
    let mut body_blocks: Option<Vec<BlockNode>> = None;
    let mut inside_body = false;
    let has_body_tag = xhtml.to_ascii_lowercase().contains("<body");

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if matches!(stack.last().map(|f| &f.kind), Some(FrameKind::Ignored { .. })) {
                    if !is_void_html_tag(&tag) {
                        stack.push(StackFrame {
                            kind: FrameKind::Ignored { tag: tag.clone() },
                            style: StyleSpec::default_root(),
                            element_key: ElementKey {
                                tag,
                                id: None,
                                classes: Vec::new(),
                                attrs: Vec::new(),
                            },
                            anchor_ids: Vec::new(),
                        });
                    }
                    continue;
                }

                // Inside SVG, track nested <svg> depth and extract <image xlink:href="..."> for cover pages.
                if let Some(svg_idx) = stack.iter().rposition(|f| matches!(f.kind, FrameKind::Svg { .. })) {
                    if tag == "svg" {
                        if let FrameKind::Svg { ref mut depth, .. } = stack[svg_idx].kind {
                            *depth += 1;
                        }
                        continue;
                    }
                    if tag == "image" {
                        let attrs = extract_attrs(e, &reader);
                        if let Some(src) = attrs.href_or_src() {
                            let resolved = resolve_relative_path(chapter_path, &src);
                            let mut img_style = StyleSpec::default_root();
                            img_style.text_align = crate::content::css::TextAlign::Center;
                            let anchor_ids = attrs.anchor_ids();
                            push_block(
                                &mut stack,
                                BlockNode::Image {
                                    resolved_path: resolved,
                                    alt: attrs.alt.unwrap_or_else(|| "Cover Image".to_string()),
                                    width_attr: attrs.width,
                                    height_attr: attrs.height,
                                    style: img_style,
                                    anchor_ids,
                                },
                            );
                        }
                    }
                    continue;
                }

                if matches!(
                    tag.as_str(),
                    "head" | "script" | "style" | "audio" | "video" | "noscript" | "canvas"
                ) {
                    stack.push(StackFrame {
                        kind: FrameKind::Ignored { tag: tag.clone() },
                        style: StyleSpec::default_root(),
                        element_key: ElementKey {
                            tag,
                            id: None,
                            classes: Vec::new(),
                            attrs: Vec::new(),
                        },
                        anchor_ids: Vec::new(),
                    });
                    continue;
                }

                if tag == "svg" {
                    let attrs = extract_attrs(e, &reader);
                    let el_key = attrs.to_element_key(&tag);
                    let ancestors: Vec<ElementKey> =
                        stack.iter().map(|f| f.element_key.clone()).collect();
                    let parent_style = stack
                        .last()
                        .map(|f| f.style.clone())
                        .unwrap_or_else(StyleSpec::default_root);
                    let computed = stylesheet.compute_style(
                        &parent_style,
                        &ancestors,
                        &el_key,
                        attrs.style.as_deref(),
                    );
                    stack.push(StackFrame {
                        kind: FrameKind::Svg {
                            blocks: Vec::new(),
                            depth: 0,
                        },
                        style: computed,
                        element_key: el_key,
                        anchor_ids: attrs.anchor_ids(),
                    });
                    continue;
                }

                let attrs = extract_attrs(e, &reader);
                let el_key = attrs.to_element_key(&tag);
                let ancestors: Vec<ElementKey> =
                    stack.iter().map(|f| f.element_key.clone()).collect();
                let parent_style = stack
                    .last()
                    .map(|f| f.style.clone())
                    .unwrap_or_else(StyleSpec::default_root);
                let computed = stylesheet.compute_style(
                    &parent_style,
                    &ancestors,
                    &el_key,
                    attrs.style.as_deref(),
                );

                if tag == "body" {
                    inside_body = true;
                    body_style = computed.clone();
                    stack.push(StackFrame {
                        kind: FrameKind::Body {
                            blocks: Vec::new(),
                            pending_inlines: Vec::new(),
                        },
                        style: computed,
                        element_key: el_key,
                        anchor_ids: attrs.anchor_ids(),
                    });
                    continue;
                }

                // Void tags in HTML5 can appear as Event::Start without closing tags.
                if is_void_html_tag(&tag) {
                    if !computed.hidden {
                        handle_void_element(&tag, &attrs, &computed, chapter_path, &mut stack);
                    }
                    continue;
                }

                // If display:none / visibility:hidden, ignore entire subtree.
                if computed.hidden {
                    stack.push(StackFrame {
                        kind: FrameKind::Ignored { tag },
                        style: computed,
                        element_key: el_key,
                        anchor_ids: Vec::new(),
                    });
                    continue;
                }

                let anchor_ids = attrs.anchor_ids();
                match tag.as_str() {
                    "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                        let level = tag[1..].parse::<u8>().unwrap_or(1);
                        stack.push(StackFrame {
                            kind: FrameKind::Heading {
                                level,
                                inlines: Vec::new(),
                            },
                            style: computed,
                            element_key: el_key,
                            anchor_ids,
                        });
                    }
                    "p" | "dt" => stack.push(StackFrame {
                        kind: FrameKind::Paragraph {
                            inlines: Vec::new(),
                            preformatted: false,
                        },
                        style: computed,
                        element_key: el_key,
                        anchor_ids,
                    }),
                    "pre" => stack.push(StackFrame {
                        kind: FrameKind::Paragraph {
                            inlines: Vec::new(),
                            preformatted: true,
                        },
                        style: computed,
                        element_key: el_key,
                        anchor_ids,
                    }),
                    "blockquote" => stack.push(StackFrame {
                        kind: FrameKind::Blockquote {
                            blocks: Vec::new(),
                            pending_inlines: Vec::new(),
                        },
                        style: computed,
                        element_key: el_key,
                        anchor_ids,
                    }),
                    "ul" | "ol" => stack.push(StackFrame {
                        kind: FrameKind::List {
                            ordered: tag == "ol",
                            items: Vec::new(),
                        },
                        style: computed,
                        element_key: el_key,
                        anchor_ids,
                    }),
                    "li" => stack.push(StackFrame {
                        kind: FrameKind::ListItemFrame {
                            blocks: Vec::new(),
                            pending_inlines: Vec::new(),
                        },
                        style: computed,
                        element_key: el_key,
                        anchor_ids,
                    }),
                    "div" | "section" | "article" | "header" | "footer" | "main" | "aside"
                    | "figure" | "figcaption" | "nav" | "dl" | "dd" | "table" | "thead"
                    | "tbody" | "tfoot" | "tr" | "td" | "th" | "center" => {
                        stack.push(StackFrame {
                            kind: FrameKind::BlockContainer {
                                tag,
                                blocks: Vec::new(),
                                pending_inlines: Vec::new(),
                            },
                            style: computed,
                            element_key: el_key,
                            anchor_ids,
                        });
                    }
                    _ => {
                        let in_text_block = stack.iter().rev().any(|f| match f.kind {
                            FrameKind::Heading { .. } | FrameKind::Paragraph { .. } => true,
                            FrameKind::Inline { .. } => false,
                            _ => false,
                        }) && !matches!(
                            stack.last().map(|f| &f.kind),
                            Some(
                                FrameKind::BlockContainer { .. }
                                    | FrameKind::Body { .. }
                                    | FrameKind::Blockquote { .. }
                                    | FrameKind::ListItemFrame { .. }
                                    | FrameKind::Root { .. }
                            )
                        );

                        if computed.display_block && !in_text_block {
                            stack.push(StackFrame {
                                kind: FrameKind::BlockContainer {
                                    tag,
                                    blocks: Vec::new(),
                                    pending_inlines: Vec::new(),
                                },
                                style: computed,
                                element_key: el_key,
                                anchor_ids,
                            });
                        } else {
                            if computed.display_block {
                                push_inline(&mut stack, InlineNode::LineBreak);
                            }
                            for aid in &anchor_ids {
                                push_inline(&mut stack, InlineNode::Anchor(aid.clone()));
                            }
                            stack.push(StackFrame {
                                kind: FrameKind::Inline {
                                    tag,
                                    break_after: computed.display_block,
                                },
                                style: computed,
                                element_key: el_key,
                                anchor_ids,
                            });
                        }
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if matches!(stack.last().map(|f| &f.kind), Some(FrameKind::Ignored { .. })) {
                    continue;
                }
                if stack.iter().any(|f| matches!(f.kind, FrameKind::Svg { .. })) {
                    if tag == "image" {
                        let attrs = extract_attrs(e, &reader);
                        if let Some(src) = attrs.href_or_src() {
                            let resolved = resolve_relative_path(chapter_path, &src);
                            let mut img_style = StyleSpec::default_root();
                            img_style.text_align = crate::content::css::TextAlign::Center;
                            let anchor_ids = attrs.anchor_ids();
                            push_block(
                                &mut stack,
                                BlockNode::Image {
                                    resolved_path: resolved,
                                    alt: attrs.alt.unwrap_or_else(|| "Cover Image".to_string()),
                                    width_attr: attrs.width,
                                    height_attr: attrs.height,
                                    style: img_style,
                                    anchor_ids,
                                },
                            );
                        }
                    }
                    continue;
                }

                let attrs = extract_attrs(e, &reader);
                let el_key = attrs.to_element_key(&tag);
                let ancestors: Vec<ElementKey> =
                    stack.iter().map(|f| f.element_key.clone()).collect();
                let parent_style = stack
                    .last()
                    .map(|f| f.style.clone())
                    .unwrap_or_else(StyleSpec::default_root);
                let computed = stylesheet.compute_style(
                    &parent_style,
                    &ancestors,
                    &el_key,
                    attrs.style.as_deref(),
                );
                if computed.hidden {
                    continue;
                }
                for aid in attrs.anchor_ids() {
                    push_inline(&mut stack, InlineNode::Anchor(aid));
                }
                handle_void_element(&tag, &attrs, &computed, chapter_path, &mut stack);
            }
            Ok(Event::Text(ref e)) => {
                if matches!(
                    stack.last().map(|f| &f.kind),
                    Some(FrameKind::Ignored { .. } | FrameKind::Svg { .. })
                ) {
                    continue;
                }
                if !inside_body && has_body_tag {
                    continue;
                }

                let is_pre = stack.iter().any(|f| {
                    matches!(
                        f.kind,
                        FrameKind::Paragraph {
                            preformatted: true,
                            ..
                        }
                    )
                });
                let decoded = decode_html_text(e);
                let style = stack
                    .last()
                    .map(|f| InlineStyle::from(&f.style))
                    .unwrap_or_else(|| InlineStyle::from(&StyleSpec::default_root()));

                if is_pre {
                    let mut first = true;
                    for line in decoded.split('\n') {
                        if !first {
                            push_inline(&mut stack, InlineNode::LineBreak);
                        }
                        first = false;
                        let clean_line = line.trim_end_matches('\r');
                        if !clean_line.is_empty() {
                            push_inline(
                                &mut stack,
                                InlineNode::Text {
                                    text: clean_line.to_string(),
                                    style: style.clone(),
                                },
                            );
                        }
                    }
                } else {
                    let normalized = normalize_inline_ws(&decoded);
                    if !normalized.is_empty() {
                        let in_list_directly = matches!(
                            stack.last().map(|f| &f.kind),
                            Some(FrameKind::List { .. })
                        );
                        if !in_list_directly {
                            push_inline(
                                &mut stack,
                                InlineNode::Text {
                                    text: normalized,
                                    style,
                                },
                            );
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if tag == "svg" {
                    if let Some(FrameKind::Svg { ref mut depth, .. }) =
                        stack.last_mut().map(|f| &mut f.kind)
                    {
                        if *depth > 0 {
                            *depth -= 1;
                            continue;
                        }
                    }
                }
                if stack.len() <= 1 || tag == "html" || is_void_html_tag(&tag) {
                    continue;
                }
                if let Some(pos) = stack.iter().rposition(|f| f.tag_matches(&tag)) {
                    while stack.len() > pos {
                        let Some(frame) = stack.pop() else {
                            break;
                        };
                        if let FrameKind::Body {
                            mut blocks,
                            mut pending_inlines,
                        } = frame.kind
                        {
                            flush_inlines(&mut pending_inlines, &mut blocks, &frame.style);
                            body_blocks = Some(blocks);
                            inside_body = false;
                        } else {
                            finalize(frame, &mut stack);
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                warnings.push(format!("XHTML parse warning in '{chapter_path}': {e}"));
                break;
            }
            _ => {}
        }
    }

    while stack.len() > 1 {
        let Some(frame) = stack.pop() else {
            break;
        };
        if let FrameKind::Body {
            mut blocks,
            mut pending_inlines,
        } = frame.kind
        {
            flush_inlines(&mut pending_inlines, &mut blocks, &frame.style);
            body_blocks = Some(blocks);
        } else {
            finalize(frame, &mut stack);
        }
    }

    let blocks = if let Some(b) = body_blocks {
        b
    } else if let Some(mut root) = stack.pop() {
        match &mut root.kind {
            FrameKind::Root {
                blocks,
                pending_inlines,
            } => {
                flush_inlines(pending_inlines, blocks, &root.style);
                std::mem::take(blocks)
            }
            _ => Vec::new(),
        }
    } else {
        Vec::new()
    };

    return ChapterDocument {
        path: chapter_path.to_string(),
        title,
        body_style,
        blocks,
        warnings,
    };

    fn handle_void_element(
        tag: &str,
        attrs: &TagAttrs,
        computed: &StyleSpec,
        chapter_path: &str,
        stack: &mut [StackFrame],
    ) {
        match tag {
            "br" => push_inline(stack, InlineNode::LineBreak),
            "hr" => push_block(
                stack,
                BlockNode::HorizontalRule {
                    style: computed.clone(),
                    anchor_ids: attrs.anchor_ids(),
                },
            ),
            "img" => {
                if let Some(src) = attrs.src.as_deref() {
                    let resolved = resolve_relative_path(chapter_path, src);
                    let alt = attrs.alt.clone().unwrap_or_default();
                    let is_inline_ctx = matches!(
                        stack.last().map(|f| &f.kind),
                        Some(
                            FrameKind::Paragraph { .. }
                                | FrameKind::Heading { .. }
                                | FrameKind::Inline { .. }
                        )
                    );
                    if is_inline_ctx {
                        push_inline(
                            stack,
                            InlineNode::Image {
                                resolved_path: resolved,
                                alt,
                                width_attr: attrs.width,
                                height_attr: attrs.height,
                            },
                        );
                    } else {
                        push_block(
                            stack,
                            BlockNode::Image {
                                resolved_path: resolved,
                                alt,
                                width_attr: attrs.width,
                                height_attr: attrs.height,
                                style: computed.clone(),
                                anchor_ids: attrs.anchor_ids(),
                            },
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

fn load_stylesheet_recursive(
    archive: &EpubArchive,
    resolved_path: &str,
    stylesheet: &mut Stylesheet,
    visited: &mut HashSet<String>,
    warnings: &mut Vec<String>,
) {
    let key = resolved_path.to_lowercase();
    if visited.contains(&key) {
        return;
    }
    visited.insert(key);

    match archive.read_string(resolved_path) {
        Ok(css_text) => {
            for imp in extract_css_imports(&css_text) {
                let imp_path = resolve_relative_path(resolved_path, &imp);
                load_stylesheet_recursive(archive, &imp_path, stylesheet, visited, warnings);
            }
            stylesheet.merge(Stylesheet::parse(&css_text));
        }
        Err(_) => warnings.push(format!("Missing stylesheet '{resolved_path}'")),
    }
}

fn is_void_html_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

struct TagAttrs {
    id: Option<String>,
    name: Option<String>,
    class: Option<String>,
    style: Option<String>,
    src: Option<String>,
    href: Option<String>,
    alt: Option<String>,
    width: Option<CssLength>,
    height: Option<CssLength>,
    all_attrs: Vec<(String, String)>,
}

impl TagAttrs {
    fn to_element_key(&self, tag: &str) -> ElementKey {
        ElementKey {
            tag: tag.to_string(),
            id: self.id.clone(),
            classes: self
                .class
                .as_deref()
                .map(|c| c.split_whitespace().map(|s| s.to_string()).collect())
                .unwrap_or_default(),
            attrs: self.all_attrs.clone(),
        }
    }

    fn anchor_ids(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(ref id) = self.id {
            if !id.is_empty() {
                out.push(id.clone());
            }
        }
        if let Some(ref name) = self.name {
            if !name.is_empty() && !out.contains(name) {
                out.push(name.clone());
            }
        }
        out
    }

    fn href_or_src(&self) -> Option<String> {
        self.src.clone().or_else(|| self.href.clone())
    }
}

fn extract_attrs(e: &quick_xml::events::BytesStart<'_>, reader: &Reader<&[u8]>) -> TagAttrs {
    let mut attrs = TagAttrs {
        id: None,
        name: None,
        class: None,
        style: None,
        src: None,
        href: None,
        alt: None,
        width: None,
        height: None,
        all_attrs: Vec::new(),
    };

    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.local_name().as_ref()).to_ascii_lowercase();
        let Ok(val) = attr.decode_and_unescape_value(reader.decoder()) else {
            continue;
        };
        let v = val.into_owned();
        attrs.all_attrs.push((key.clone(), v.clone()));
        match key.as_str() {
            "id" => attrs.id = Some(v),
            "name" => attrs.name = Some(v),
            "class" => attrs.class = Some(v),
            "style" => attrs.style = Some(v),
            "src" => attrs.src = Some(v),
            "href" => attrs.href = Some(v),
            "alt" => attrs.alt = Some(v),
            "width" => attrs.width = parse_html_dim(&v),
            "height" => attrs.height = parse_html_dim(&v),
            _ => {}
        }
    }

    attrs
}

fn parse_html_dim(val: &str) -> Option<CssLength> {
    let trimmed = val.trim();
    if let Some(len) = parse_length(trimmed) {
        return Some(len);
    }
    trimmed.parse::<f64>().ok().map(CssLength::Px)
}

fn extract_head_metadata(xhtml: &str) -> (Vec<String>, Vec<String>, String) {
    let mut reader = Reader::from_str(xhtml);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = false;

    let mut linked_css = Vec::new();
    let mut inline_css = Vec::new();
    let mut title = String::new();
    let mut in_style = false;
    let mut in_title = false;
    let mut style_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if tag == "style" {
                    in_style = true;
                    style_buf.clear();
                } else if tag == "title" {
                    in_title = true;
                } else if tag == "link" {
                    if let Some(href) = extract_stylesheet_href(e, &reader) {
                        linked_css.push(href);
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if tag == "link" {
                    if let Some(href) = extract_stylesheet_href(e, &reader) {
                        linked_css.push(href);
                    }
                }
            }
            Ok(Event::Text(ref e)) => {
                if in_style {
                    if let Ok(t) = e.unescape() {
                        style_buf.push_str(&t);
                    }
                } else if in_title {
                    title.push_str(&decode_html_text(e));
                }
            }
            Ok(Event::CData(ref e)) if in_style => {
                style_buf.push_str(&String::from_utf8_lossy(e.as_ref()));
            }
            Ok(Event::End(ref e)) => {
                let tag = String::from_utf8_lossy(e.local_name().as_ref()).to_ascii_lowercase();
                if tag == "style" && in_style {
                    in_style = false;
                    if !style_buf.trim().is_empty() {
                        inline_css.push(style_buf.clone());
                    }
                    style_buf.clear();
                } else if tag == "title" {
                    in_title = false;
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    (
        linked_css,
        inline_css,
        title.split_whitespace().collect::<Vec<_>>().join(" "),
    )
}

fn extract_stylesheet_href(
    e: &quick_xml::events::BytesStart<'_>,
    reader: &Reader<&[u8]>,
) -> Option<String> {
    let mut is_stylesheet = false;
    let mut href = None;
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.local_name().as_ref()).to_ascii_lowercase();
        let Ok(val) = attr.decode_and_unescape_value(reader.decoder()) else {
            continue;
        };
        if key == "rel" && val.split_whitespace().any(|r| r.eq_ignore_ascii_case("stylesheet")) {
            is_stylesheet = true;
        } else if key == "href" {
            href = Some(val.into_owned());
        }
    }
    if is_stylesheet {
        href
    } else {
        None
    }
}

fn decode_html_text(e: &quick_xml::events::BytesText<'_>) -> String {
    let raw = String::from_utf8_lossy(e.as_ref());
    decode_entities(&raw)
}

pub fn decode_entities(input: &str) -> String {
    if !input.contains('&') {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        if let Some(semi) = after.find(';') {
            if semi <= 12 {
                let entity = &after[..semi];
                if entity == "shy" {
                    rest = &after[semi + 1..];
                    continue;
                }
                if let Some(ch) = resolve_entity(entity) {
                    out.push(ch);
                    rest = &after[semi + 1..];
                    continue;
                }
            }
        }
        out.push('&');
        rest = after;
    }
    out.push_str(rest);
    out
}

fn resolve_entity(entity: &str) -> Option<char> {
    if let Some(hex) = entity.strip_prefix("#x").or_else(|| entity.strip_prefix("#X")) {
        return u32::from_str_radix(hex, 16).ok().and_then(char::from_u32);
    }
    if let Some(dec) = entity.strip_prefix('#') {
        return dec.parse::<u32>().ok().and_then(char::from_u32);
    }
    match entity {
        "amp" => Some('&'),
        "lt" => Some('<'),
        "gt" => Some('>'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        "nbsp" => Some('\u{00A0}'),
        "iexcl" => Some('\u{00A1}'),
        "cent" => Some('\u{00A2}'),
        "pound" => Some('\u{00A3}'),
        "curren" => Some('\u{00A4}'),
        "yen" => Some('\u{00A5}'),
        "sect" => Some('\u{00A7}'),
        "copy" => Some('\u{00A9}'),
        "ordf" => Some('\u{00AA}'),
        "laquo" => Some('\u{00AB}'),
        "reg" => Some('\u{00AE}'),
        "deg" => Some('\u{00B0}'),
        "plusmn" => Some('\u{00B1}'),
        "sup2" => Some('\u{00B2}'),
        "sup3" => Some('\u{00B3}'),
        "para" => Some('\u{00B6}'),
        "middot" => Some('\u{00B7}'),
        "sup1" => Some('\u{00B9}'),
        "ordm" => Some('\u{00BA}'),
        "raquo" => Some('\u{00BB}'),
        "frac14" => Some('\u{00BC}'),
        "frac12" => Some('\u{00BD}'),
        "frac34" => Some('\u{00BE}'),
        "iquest" => Some('\u{00BF}'),
        "Agrave" => Some('\u{00C0}'),
        "Aacute" => Some('\u{00C1}'),
        "Acirc" => Some('\u{00C2}'),
        "Atilde" => Some('\u{00C3}'),
        "Auml" => Some('\u{00C4}'),
        "Aring" => Some('\u{00C5}'),
        "AElig" => Some('\u{00C6}'),
        "Ccedil" => Some('\u{00C7}'),
        "Egrave" => Some('\u{00C8}'),
        "Eacute" => Some('\u{00C9}'),
        "Ecirc" => Some('\u{00CA}'),
        "Euml" => Some('\u{00CB}'),
        "Igrave" => Some('\u{00CC}'),
        "Iacute" => Some('\u{00CD}'),
        "Icirc" => Some('\u{00CE}'),
        "Iuml" => Some('\u{00CF}'),
        "Ntilde" => Some('\u{00D1}'),
        "Ograve" => Some('\u{00D2}'),
        "Oacute" => Some('\u{00D3}'),
        "Ocirc" => Some('\u{00D4}'),
        "Otilde" => Some('\u{00D5}'),
        "Ouml" => Some('\u{00D6}'),
        "times" => Some('\u{00D7}'),
        "Oslash" => Some('\u{00D8}'),
        "Ugrave" => Some('\u{00D9}'),
        "Uacute" => Some('\u{00DA}'),
        "Ucirc" => Some('\u{00DB}'),
        "Uuml" => Some('\u{00DC}'),
        "szlig" => Some('\u{00DF}'),
        "agrave" => Some('\u{00E0}'),
        "aacute" => Some('\u{00E1}'),
        "acirc" => Some('\u{00E2}'),
        "atilde" => Some('\u{00E3}'),
        "auml" => Some('\u{00E4}'),
        "aring" => Some('\u{00E5}'),
        "aelig" => Some('\u{00E6}'),
        "ccedil" => Some('\u{00E7}'),
        "egrave" => Some('\u{00E8}'),
        "eacute" => Some('\u{00E9}'),
        "ecirc" => Some('\u{00EA}'),
        "euml" => Some('\u{00EB}'),
        "igrave" => Some('\u{00EC}'),
        "iacute" => Some('\u{00ED}'),
        "icirc" => Some('\u{00EE}'),
        "iuml" => Some('\u{00EF}'),
        "ntilde" => Some('\u{00F1}'),
        "ograve" => Some('\u{00F2}'),
        "oacute" => Some('\u{00F3}'),
        "ocirc" => Some('\u{00F4}'),
        "otilde" => Some('\u{00F5}'),
        "ouml" => Some('\u{00F6}'),
        "divide" => Some('\u{00F7}'),
        "oslash" => Some('\u{00F8}'),
        "ugrave" => Some('\u{00F9}'),
        "uacute" => Some('\u{00FA}'),
        "ucirc" => Some('\u{00FB}'),
        "uuml" => Some('\u{00FC}'),
        "yuml" => Some('\u{00FF}'),
        "OElig" => Some('\u{0152}'),
        "oelig" => Some('\u{0153}'),
        "Scaron" => Some('\u{0160}'),
        "scaron" => Some('\u{0161}'),
        "Yuml" => Some('\u{0178}'),
        "ensp" => Some('\u{2002}'),
        "emsp" => Some('\u{2003}'),
        "thinsp" => Some('\u{2009}'),
        "ndash" => Some('\u{2013}'),
        "mdash" => Some('\u{2014}'),
        "lsquo" => Some('\u{2018}'),
        "rsquo" => Some('\u{2019}'),
        "sbquo" => Some('\u{201A}'),
        "ldquo" => Some('\u{201C}'),
        "rdquo" => Some('\u{201D}'),
        "bdquo" => Some('\u{201E}'),
        "dagger" => Some('\u{2020}'),
        "Dagger" => Some('\u{2021}'),
        "bull" => Some('\u{2022}'),
        "hellip" => Some('\u{2026}'),
        "permil" => Some('\u{2030}'),
        "prime" => Some('\u{2032}'),
        "Prime" => Some('\u{2033}'),
        "lsaquo" => Some('\u{2039}'),
        "rsaquo" => Some('\u{203A}'),
        "euro" => Some('\u{20AC}'),
        "trade" => Some('\u{2122}'),
        "larr" => Some('\u{2190}'),
        "uarr" => Some('\u{2191}'),
        "rarr" => Some('\u{2192}'),
        "darr" => Some('\u{2193}'),
        "harr" => Some('\u{2194}'),
        "minus" => Some('\u{2212}'),
        "infin" => Some('\u{221E}'),
        "ne" => Some('\u{2260}'),
        "le" => Some('\u{2264}'),
        "ge" => Some('\u{2265}'),
        _ => None,
    }
}

fn normalize_inline_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_space = false;
    for ch in s.chars() {
        if ch == '\u{00A0}' {
            out.push('\u{00A0}');
            prev_space = false;
        } else if ch.is_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else {
            out.push(ch);
            prev_space = false;
        }
    }
    out
}

fn trim_inlines(mut inlines: Vec<InlineNode>) -> Vec<InlineNode> {
    let mut idx = 0;
    while idx < inlines.len() {
        match &mut inlines[idx] {
            InlineNode::Anchor(_) => {
                idx += 1;
            }
            InlineNode::Text { text, .. } => {
                let trimmed = text.trim_start().to_string();
                if trimmed.is_empty() {
                    inlines.remove(idx);
                } else {
                    *text = trimmed;
                    break;
                }
            }
            _ => break,
        }
    }
    while let Some(last) = inlines.last_mut() {
        match last {
            InlineNode::Text { text, .. } => {
                let trimmed = text.trim_end().to_string();
                if trimmed.is_empty() {
                    inlines.pop();
                } else {
                    *text = trimmed;
                    break;
                }
            }
            _ => break,
        }
    }
    inlines
}
