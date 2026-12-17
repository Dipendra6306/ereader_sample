use std::collections::HashMap;

use crate::content::css::{
    CssLength, FontFamily, LineHeightSpec, RgbaColor, StyleSpec, TextAlign, TextTransform,
};
use crate::content::xhtml::{BlockNode, ChapterDocument, InlineNode};
use crate::resource::{CachedImage, ResourceManager};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeMode {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub background: RgbaColor,
    pub text: RgbaColor,
    pub muted: RgbaColor,
    pub border: RgbaColor,
    pub quote_bg: RgbaColor,
    pub quote_bar: RgbaColor,
    pub placeholder_bg: RgbaColor,
}

impl ThemeMode {
    pub fn palette(self) -> ThemePalette {
        match self {
            ThemeMode::Light => ThemePalette {
                background: RgbaColor::rgb(250, 248, 245),
                text: RgbaColor::rgb(31, 41, 55),
                muted: RgbaColor::rgb(107, 114, 128),
                border: RgbaColor::rgb(209, 213, 219),
                quote_bg: RgbaColor::rgb(243, 240, 234),
                quote_bar: RgbaColor::rgb(156, 163, 175),
                placeholder_bg: RgbaColor::rgb(229, 231, 235),
            },
            ThemeMode::Dark => ThemePalette {
                background: RgbaColor::rgb(22, 24, 29),
                text: RgbaColor::rgb(229, 231, 235),
                muted: RgbaColor::rgb(156, 163, 175),
                border: RgbaColor::rgb(55, 65, 81),
                quote_bg: RgbaColor::rgb(31, 34, 42),
                quote_bar: RgbaColor::rgb(107, 114, 128),
                placeholder_bg: RgbaColor::rgb(38, 41, 50),
            },
        }
    }
}

/// Abstracts Canvas 2D text width measurement so layout is testable both in WASM and native Rust tests.
pub trait TextMeasurer {
    fn measure_width(&mut self, text: &str, font_css: &str) -> f64;
}

#[derive(Debug, Clone)]
pub struct LayoutRun {
    pub x: f64,
    pub text: String,
    pub font_css: String,
    pub font_size: f64,
    pub color: RgbaColor,
    pub bg_color: Option<RgbaColor>,
    pub underline: bool,
    pub strikethrough: bool,
}

#[derive(Debug, Clone)]
pub enum LayoutItem {
    BoxBackground {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        color: RgbaColor,
        left_border_color: Option<RgbaColor>,
        left_border_width: f64,
    },
    TextLine {
        y: f64,
        baseline_y: f64,
        height: f64,
        runs: Vec<LayoutRun>,
    },
    Rule {
        x: f64,
        y: f64,
        width: f64,
        thickness: f64,
        color: RgbaColor,
    },
    Image {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        resolved_path: String,
        alt: String,
        missing_reason: Option<String>,
    },
}

impl LayoutItem {
    pub fn bounds_y(&self) -> (f64, f64) {
        match self {
            LayoutItem::BoxBackground { y, height, .. } => (*y, *y + *height),
            LayoutItem::TextLine { y, height, .. } => (*y, *y + *height),
            LayoutItem::Rule { y, thickness, .. } => (*y, *y + *thickness),
            LayoutItem::Image { y, height, .. } => (*y, *y + *height),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ChapterLayout {
    pub chapter_index: usize,
    pub viewport_width: f64,
    pub base_font_size: f64,
    pub theme: ThemeMode,
    pub column_x: f64,
    pub column_width: f64,
    pub total_height: f64,
    pub items: Vec<LayoutItem>,
    pub anchors: HashMap<String, f64>,
}

#[derive(Debug, Clone)]
pub struct LayoutConfig {
    pub viewport_width: f64,
    pub base_font_size: f64,
    pub theme: ThemeMode,
}

pub fn compute_chapter_layout<M: TextMeasurer>(
    chapter_index: usize,
    doc: &ChapterDocument,
    resources: &mut ResourceManager,
    measurer: &mut M,
    config: &LayoutConfig,
) -> ChapterLayout {
    let vp_w = config.viewport_width.max(240.0);
    let max_col = 720.0_f64;
    let min_side_margin = if vp_w < 540.0 {
        18.0
    } else if vp_w < 840.0 {
        32.0
    } else {
        48.0
    };
    let column_width = (vp_w - min_side_margin * 2.0).min(max_col).max(160.0);
    let column_x = ((vp_w - column_width) * 0.5).max(min_side_margin);

    let mut ctx = LayoutContext {
        resources,
        measurer,
        base_font_size: config.base_font_size.clamp(12.0, 32.0),
        palette: config.theme.palette(),
        theme: config.theme,
        items: Vec::new(),
        anchors: HashMap::new(),
        width_cache: HashMap::new(),
    };

    let mut cursor_y = 32.0;
    for block in &doc.blocks {
        cursor_y = ctx.layout_block(block, column_x, column_width, cursor_y);
    }

    let total_height = (cursor_y + 72.0).max(200.0);

    ChapterLayout {
        chapter_index,
        viewport_width: vp_w,
        base_font_size: ctx.base_font_size,
        theme: config.theme,
        column_x,
        column_width,
        total_height,
        items: ctx.items,
        anchors: ctx.anchors,
    }
}

struct LayoutContext<'a, M: TextMeasurer> {
    resources: &'a mut ResourceManager,
    measurer: &'a mut M,
    base_font_size: f64,
    palette: ThemePalette,
    theme: ThemeMode,
    items: Vec<LayoutItem>,
    anchors: HashMap<String, f64>,
    width_cache: HashMap<String, HashMap<String, f64>>,
}

impl<'a, M: TextMeasurer> LayoutContext<'a, M> {
    fn measure_cached(&mut self, text: &str, font_css: &str) -> f64 {
        if let Some(font_map) = self.width_cache.get(font_css) {
            if let Some(&w) = font_map.get(text) {
                return w;
            }
        }
        let w = self.measurer.measure_width(text, font_css);
        self.width_cache
            .entry(font_css.to_string())
            .or_default()
            .insert(text.to_string(), w);
        w
    }

    fn record_anchors(&mut self, ids: &[String], y: f64) {
        let target_y = (y - 16.0).max(0.0);
        for id in ids {
            self.anchors.entry(id.clone()).or_insert(target_y);
        }
    }

    fn resolve_text_color(&self, specified: Option<RgbaColor>) -> RgbaColor {
        match specified {
            None => self.palette.text,
            Some(c) => {
                if c.a == 0 {
                    return self.palette.text;
                }
                match self.theme {
                    ThemeMode::Dark if c.luminance() < 0.25 => self.palette.text,
                    ThemeMode::Light if c.luminance() > 0.85 => self.palette.text,
                    _ => c,
                }
            }
        }
    }

    fn resolve_bg_color(&self, specified: Option<RgbaColor>) -> Option<RgbaColor> {
        let c = specified?;
        if c.a == 0 {
            return None;
        }
        match self.theme {
            ThemeMode::Dark if c.luminance() > 0.85 => Some(self.palette.quote_bg),
            ThemeMode::Light if c.luminance() < 0.15 => Some(self.palette.quote_bg),
            _ => Some(c),
        }
    }

    fn resolve_edges(
        &self,
        style: &StyleSpec,
        avail_width: f64,
    ) -> (f64, f64, f64, f64, f64, f64, f64, f64) {
        let font_px = self.base_font_size * style.font_scale;
        let mt = style
            .margin
            .top
            .resolve_px(font_px, self.base_font_size, avail_width)
            .max(0.0);
        let mr = style
            .margin
            .right
            .resolve_px(font_px, self.base_font_size, avail_width)
            .max(0.0);
        let mb = style
            .margin
            .bottom
            .resolve_px(font_px, self.base_font_size, avail_width)
            .max(0.0);
        let ml = style
            .margin
            .left
            .resolve_px(font_px, self.base_font_size, avail_width)
            .max(0.0);

        let pt = style
            .padding
            .top
            .resolve_px(font_px, self.base_font_size, avail_width)
            .max(0.0);
        let pr = style
            .padding
            .right
            .resolve_px(font_px, self.base_font_size, avail_width)
            .max(0.0);
        let pb = style
            .padding
            .bottom
            .resolve_px(font_px, self.base_font_size, avail_width)
            .max(0.0);
        let pl = style
            .padding
            .left
            .resolve_px(font_px, self.base_font_size, avail_width)
            .max(0.0);

        (mt, mr, mb, ml, pt, pr, pb, pl)
    }

    fn resolve_line_height(&self, style: &StyleSpec, font_px: f64) -> f64 {
        let raw = match style.line_height {
            LineHeightSpec::Multiplier(m) => font_px * m,
            LineHeightSpec::Length(len) => len.resolve_px(font_px, self.base_font_size, font_px),
        };
        raw.max(font_px * 1.15)
    }

    fn layout_block(&mut self, block: &BlockNode, x: f64, avail_width: f64, start_y: f64) -> f64 {
        match block {
            BlockNode::Heading {
                style,
                anchor_ids,
                inlines,
                ..
            }
            | BlockNode::Paragraph {
                style,
                anchor_ids,
                inlines,
            } => {
                if style.hidden {
                    return start_y;
                }
                let (mt, mr, mb, ml, pt, pr, pb, pl) = self.resolve_edges(style, avail_width);
                let box_x = x + ml;
                let box_w = (avail_width - ml - mr).max(80.0);
                let inner_x = box_x + pl;
                let inner_w = (box_w - pl - pr).max(60.0);
                let box_y = start_y + mt;
                self.record_anchors(anchor_ids, box_y);
                let content_start_y = box_y + pt;

                let bg_idx = self.items.len();
                let bg_color = self.resolve_bg_color(style.background_color);
                if let Some(c) = bg_color {
                    self.items.push(LayoutItem::BoxBackground {
                        x: box_x,
                        y: box_y,
                        width: box_w,
                        height: 0.0,
                        color: c,
                        left_border_color: None,
                        left_border_width: 0.0,
                    });
                }

                let end_content_y =
                    self.layout_inlines(inlines, style, inner_x, inner_w, content_start_y);
                let box_bottom = end_content_y + pb;

                if bg_color.is_some() {
                    if let Some(LayoutItem::BoxBackground { height, .. }) =
                        self.items.get_mut(bg_idx)
                    {
                        *height = (box_bottom - box_y).max(0.0);
                    }
                }

                box_bottom + mb
            }
            BlockNode::Blockquote {
                style,
                anchor_ids,
                blocks,
            } => {
                if style.hidden {
                    return start_y;
                }
                let (mt, mr, mb, ml, pt, pr, pb, pl) = self.resolve_edges(style, avail_width);
                let box_x = x + ml;
                let box_w = (avail_width - ml - mr).max(100.0);
                let box_y = start_y + mt;
                self.record_anchors(anchor_ids, box_y);

                let bg_idx = self.items.len();
                let bg_color = self
                    .resolve_bg_color(style.background_color)
                    .unwrap_or(self.palette.quote_bg);
                self.items.push(LayoutItem::BoxBackground {
                    x: box_x,
                    y: box_y,
                    width: box_w,
                    height: 0.0,
                    color: bg_color,
                    left_border_color: Some(self.palette.quote_bar),
                    left_border_width: 3.5,
                });

                let mut y = box_y + pt;
                let inner_x = box_x + pl;
                let inner_w = (box_w - pl - pr).max(60.0);
                for child in blocks {
                    y = self.layout_block(child, inner_x, inner_w, y);
                }
                let box_bottom = y + pb;

                if let Some(LayoutItem::BoxBackground { height, .. }) = self.items.get_mut(bg_idx)
                {
                    *height = (box_bottom - box_y).max(0.0);
                }

                box_bottom + mb
            }
            BlockNode::List {
                ordered,
                style,
                anchor_ids,
                items,
            } => {
                if style.hidden {
                    return start_y;
                }
                let (mt, mr, mb, ml, pt, pr, pb, pl) = self.resolve_edges(style, avail_width);
                let list_y = start_y + mt;
                self.record_anchors(anchor_ids, list_y);
                let mut y = list_y + pt;
                let inner_x = x + ml + pl;
                let inner_w = (avail_width - ml - mr - pl - pr).max(80.0);

                for (idx, item) in items.iter().enumerate() {
                    self.record_anchors(&item.anchor_ids, y);
                    let marker = if *ordered {
                        format!("{}.", idx + 1)
                    } else {
                        "•".to_string()
                    };
                    let font_px = self.base_font_size * item.style.font_scale;
                    let font_css = make_font_css(font_px, false, false, item.style.font_family);
                    let marker_w = self.measurer.measure_width(&marker, &font_css);
                    let marker_x = (inner_x - marker_w - 8.0).max(x);
                    let marker_color = self.resolve_text_color(item.style.color);
                    let line_h = self.resolve_line_height(&item.style, font_px);
                    let baseline_offset = (line_h + font_px * 0.72) * 0.5;

                    let before_len = self.items.len();
                    let mut item_y = y;
                    for child in &item.blocks {
                        item_y = self.layout_block(child, inner_x, inner_w, item_y);
                    }

                    let first_baseline = self.items[before_len..]
                        .iter()
                        .find_map(|it| match it {
                            LayoutItem::TextLine {
                                y: ly,
                                baseline_y,
                                height,
                                ..
                            } => Some((*ly, *baseline_y, *height)),
                            _ => None,
                        })
                        .unwrap_or((y, y + baseline_offset, line_h));

                    self.items.insert(
                        before_len,
                        LayoutItem::TextLine {
                            y: first_baseline.0,
                            baseline_y: first_baseline.1,
                            height: first_baseline.2,
                            runs: vec![LayoutRun {
                                x: marker_x,
                                text: marker,
                                font_css,
                                font_size: font_px,
                                color: marker_color,
                                bg_color: None,
                                underline: false,
                                strikethrough: false,
                            }],
                        },
                    );

                    let item_mb = item
                        .style
                        .margin
                        .bottom
                        .resolve_px(font_px, self.base_font_size, inner_w)
                        .max(0.0);
                    y = item_y + item_mb;
                }

                y + pb + mb
            }
            BlockNode::Container {
                style,
                anchor_ids,
                blocks,
            } => {
                if style.hidden {
                    return start_y;
                }
                let (mt, mr, mb, ml, pt, pr, pb, pl) = self.resolve_edges(style, avail_width);
                let box_x = x + ml;
                let box_w = (avail_width - ml - mr).max(80.0);
                let box_y = start_y + mt;
                self.record_anchors(anchor_ids, box_y);

                let bg_idx = self.items.len();
                let bg_color = self.resolve_bg_color(style.background_color);
                if let Some(c) = bg_color {
                    self.items.push(LayoutItem::BoxBackground {
                        x: box_x,
                        y: box_y,
                        width: box_w,
                        height: 0.0,
                        color: c,
                        left_border_color: None,
                        left_border_width: 0.0,
                    });
                }

                let mut y = box_y + pt;
                let inner_x = box_x + pl;
                let inner_w = (box_w - pl - pr).max(60.0);
                for child in blocks {
                    y = self.layout_block(child, inner_x, inner_w, y);
                }
                let box_bottom = y + pb;
                if bg_color.is_some() {
                    if let Some(LayoutItem::BoxBackground { height, .. }) =
                        self.items.get_mut(bg_idx)
                    {
                        *height = (box_bottom - box_y).max(0.0);
                    }
                }
                box_bottom + mb
            }
            BlockNode::Image {
                resolved_path,
                alt,
                width_attr,
                height_attr,
                style,
                anchor_ids,
            } => {
                if style.hidden {
                    return start_y;
                }
                let (mt, mr, mb, ml, _, _, _, _) = self.resolve_edges(style, avail_width);
                let box_x = x + ml;
                let max_w = (avail_width - ml - mr).max(80.0);
                let y = start_y + mt;
                self.record_anchors(anchor_ids, y);

                let align = if style.margin_left_auto && style.margin_right_auto {
                    TextAlign::Center
                } else {
                    style.text_align
                };

                let end_y = self.layout_image_box(
                    resolved_path,
                    alt,
                    style.width.or(*width_attr),
                    *height_attr,
                    style.max_width,
                    align,
                    box_x,
                    max_w,
                    y,
                );
                end_y + mb
            }
            BlockNode::HorizontalRule { style, anchor_ids } => {
                if style.hidden {
                    return start_y;
                }
                let (mt, mr, mb, ml, _, _, _, _) = self.resolve_edges(style, avail_width);
                let y = start_y + mt;
                self.record_anchors(anchor_ids, y);
                let w = (avail_width - ml - mr).max(40.0);
                self.items.push(LayoutItem::Rule {
                    x: x + ml,
                    y,
                    width: w,
                    thickness: 1.5,
                    color: self.palette.border,
                });
                y + 1.5 + mb
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn layout_image_box(
        &mut self,
        resolved_path: &str,
        alt: &str,
        width_spec: Option<CssLength>,
        height_spec: Option<CssLength>,
        max_width_spec: Option<CssLength>,
        align: TextAlign,
        x: f64,
        avail_w: f64,
        y: f64,
    ) -> f64 {
        let base_font = self.base_font_size;
        let max_allowed_w = max_width_spec
            .map(|mw| mw.resolve_px(base_font, base_font, avail_w).min(avail_w))
            .unwrap_or(avail_w)
            .max(16.0);

        let (draw_w, draw_h, missing_reason) = match self.resources.get_image(resolved_path) {
            CachedImage::Ready(img) => {
                let nat_w = f64::from(img.width.max(1));
                let nat_h = f64::from(img.height.max(1));
                let desired_w = width_spec
                    .map(|w| w.resolve_px(base_font, base_font, avail_w))
                    .unwrap_or(nat_w);
                let target_w = desired_w.min(max_allowed_w).max(16.0);
                let target_h = match (width_spec, height_spec) {
                    (Some(_), Some(h_spec)) => {
                        let raw_h = h_spec.resolve_px(base_font, base_font, nat_h);
                        if desired_w > 0.0 {
                            raw_h * (target_w / desired_w)
                        } else {
                            target_w * (nat_h / nat_w)
                        }
                    }
                    _ => target_w * (nat_h / nat_w),
                };
                (target_w, target_h.clamp(12.0, 960.0), None)
            }
            CachedImage::Missing(reason) => (max_allowed_w.min(360.0), 54.0, Some(reason.clone())),
        };

        let draw_x = match align {
            TextAlign::Right => x + (avail_w - draw_w).max(0.0),
            TextAlign::Left => x,
            TextAlign::Center | TextAlign::Justify => x + (avail_w - draw_w).max(0.0) * 0.5,
        };

        self.items.push(LayoutItem::Image {
            x: draw_x,
            y,
            width: draw_w,
            height: draw_h,
            resolved_path: resolved_path.to_string(),
            alt: alt.to_string(),
            missing_reason,
        });

        y + draw_h + 6.0
    }

    fn layout_inlines(
        &mut self,
        inlines: &[InlineNode],
        block_style: &StyleSpec,
        x: f64,
        avail_width: f64,
        start_y: f64,
    ) -> f64 {
        #[derive(Clone)]
        struct WordFrag {
            text: String,
            font_css: String,
            font_size: f64,
            width: f64,
            color: RgbaColor,
            bg_color: Option<RgbaColor>,
            underline: bool,
            strikethrough: bool,
            has_leading_space: bool,
            space_width: f64,
            allow_break_before: bool,
        }

        enum Segment {
            Break,
            Anchor(String),
            Image {
                resolved_path: String,
                alt: String,
                width_attr: Option<CssLength>,
                height_attr: Option<CssLength>,
            },
            Word(WordFrag),
        }

        let base_font_size = self.base_font_size;
        let default_font_px = base_font_size * block_style.font_scale;
        let first_line_indent = if matches!(block_style.text_align, TextAlign::Left | TextAlign::Justify)
        {
            block_style
                .text_indent
                .resolve_px(default_font_px, base_font_size, avail_width)
                .clamp(0.0, avail_width * 0.35)
        } else {
            0.0
        };

        let mut segments: Vec<Segment> = Vec::new();
        let mut pending_space_width: Option<f64> = None;

        for node in inlines {
            match node {
                InlineNode::LineBreak => {
                    pending_space_width = None;
                    segments.push(Segment::Break);
                }
                InlineNode::Anchor(id) => {
                    segments.push(Segment::Anchor(id.clone()));
                }
                InlineNode::Image {
                    resolved_path,
                    alt,
                    width_attr,
                    height_attr,
                } => {
                    pending_space_width = None;
                    segments.push(Segment::Image {
                        resolved_path: resolved_path.clone(),
                        alt: alt.clone(),
                        width_attr: *width_attr,
                        height_attr: *height_attr,
                    });
                }
                InlineNode::Text { text, style } => {
                    let transformed = apply_text_transform(text, style.text_transform);
                    let font_size = (base_font_size * style.font_scale).max(10.0);
                    let font_css =
                        make_font_css(font_size, style.bold, style.italic, style.font_family);
                    let color = self.resolve_text_color(style.color);
                    let bg_color = self.resolve_bg_color(style.background_color);
                    let space_w = self.measure_cached(" ", &font_css);

                    let mut chars = transformed.chars().peekable();
                    while let Some(&ch) = chars.peek() {
                        if ch == ' ' {
                            chars.next();
                            if pending_space_width.is_none() {
                                pending_space_width = Some(space_w);
                            }
                            continue;
                        }
                        let mut word = String::new();
                        while let Some(&c) = chars.peek() {
                            if c == ' ' {
                                break;
                            }
                            word.push(c);
                            chars.next();
                        }
                        let word_w = self.measure_cached(&word, &font_css);
                        let max_word_line_w = (avail_width - first_line_indent).max(80.0);
                        if word_w <= max_word_line_w {
                            segments.push(Segment::Word(WordFrag {
                                text: word,
                                font_css: font_css.clone(),
                                font_size,
                                width: word_w,
                                color,
                                bg_color,
                                underline: style.underline,
                                strikethrough: style.strikethrough,
                                has_leading_space: pending_space_width.is_some(),
                                space_width: pending_space_width.unwrap_or(0.0),
                                allow_break_before: false,
                            }));
                            pending_space_width = None;
                        } else {
                            let mut chunk = String::new();
                            let mut first_chunk = true;
                            for c in word.chars() {
                                let mut candidate = chunk.clone();
                                candidate.push(c);
                                let cand_w = self.measurer.measure_width(&candidate, &font_css);
                                if cand_w > max_word_line_w && !chunk.is_empty() {
                                    let cw = self.measurer.measure_width(&chunk, &font_css);
                                    segments.push(Segment::Word(WordFrag {
                                        text: chunk,
                                        font_css: font_css.clone(),
                                        font_size,
                                        width: cw,
                                        color,
                                        bg_color,
                                        underline: style.underline,
                                        strikethrough: style.strikethrough,
                                        has_leading_space: first_chunk
                                            && pending_space_width.is_some(),
                                        space_width: if first_chunk {
                                            pending_space_width.unwrap_or(0.0)
                                        } else {
                                            0.0
                                        },
                                        allow_break_before: !first_chunk,
                                    }));
                                    first_chunk = false;
                                    pending_space_width = None;
                                    chunk = String::new();
                                    chunk.push(c);
                                } else {
                                    chunk = candidate;
                                }
                            }
                            if !chunk.is_empty() {
                                let cw = self.measurer.measure_width(&chunk, &font_css);
                                segments.push(Segment::Word(WordFrag {
                                    text: chunk,
                                    font_css: font_css.clone(),
                                    font_size,
                                    width: cw,
                                    color,
                                    bg_color,
                                    underline: style.underline,
                                    strikethrough: style.strikethrough,
                                    has_leading_space: first_chunk
                                        && pending_space_width.is_some(),
                                    space_width: if first_chunk {
                                        pending_space_width.unwrap_or(0.0)
                                    } else {
                                        0.0
                                    },
                                    allow_break_before: !first_chunk,
                                }));
                                pending_space_width = None;
                            }
                        }
                    }
                }
            }
        }

        enum LineToken {
            Break,
            Anchor(String),
            Image {
                resolved_path: String,
                alt: String,
                width_attr: Option<CssLength>,
                height_attr: Option<CssLength>,
            },
            Cluster {
                frags: Vec<WordFrag>,
                total_width: f64,
                space_before: f64,
            },
        }

        let mut tokens: Vec<LineToken> = Vec::new();
        for seg in segments {
            match seg {
                Segment::Break => tokens.push(LineToken::Break),
                Segment::Anchor(id) => tokens.push(LineToken::Anchor(id)),
                Segment::Image {
                    resolved_path,
                    alt,
                    width_attr,
                    height_attr,
                } => tokens.push(LineToken::Image {
                    resolved_path,
                    alt,
                    width_attr,
                    height_attr,
                }),
                Segment::Word(frag) => {
                    let join_prev = !frag.has_leading_space && !frag.allow_break_before;
                    if join_prev {
                        if let Some(LineToken::Cluster {
                            frags,
                            total_width,
                            ..
                        }) = tokens.last_mut()
                        {
                            *total_width += frag.width;
                            frags.push(frag);
                            continue;
                        }
                    }
                    let space_before = if frag.has_leading_space {
                        frag.space_width
                    } else {
                        0.0
                    };
                    let w = frag.width;
                    tokens.push(LineToken::Cluster {
                        frags: vec![frag],
                        total_width: w,
                        space_before,
                    });
                }
            }
        }

        let mut y = start_y;
        let mut current_line: Vec<(Vec<WordFrag>, f64, f64)> = Vec::new();
        let mut current_w = 0.0;
        let mut is_first_line = true;

        let default_line_h = self.resolve_line_height(block_style, default_font_px);

        let emit_line = |items: &mut Vec<LayoutItem>,
                         line: &mut Vec<(Vec<WordFrag>, f64, f64)>,
                         line_y: &mut f64,
                         is_last_line_of_para: bool,
                         line_indent: f64,
                         align: TextAlign| {
            if line.is_empty() {
                return;
            }

            let mut max_font_px = default_font_px;
            let mut content_w = 0.0;
            let mut gaps = 0usize;
            for (idx, (frags, cw, sb)) in line.iter().enumerate() {
                for f in frags {
                    if f.font_size > max_font_px {
                        max_font_px = f.font_size;
                    }
                }
                if idx > 0 && *sb > 0.0 {
                    content_w += *sb;
                    gaps += 1;
                }
                content_w += *cw;
            }

            let line_h = match block_style.line_height {
                LineHeightSpec::Multiplier(m) => (max_font_px * m).max(default_line_h),
                LineHeightSpec::Length(len) => {
                    len.resolve_px(max_font_px, base_font_size, max_font_px)
                        .max(max_font_px * 1.15)
                }
            };
            let baseline_y = *line_y + (line_h + max_font_px * 0.72) * 0.5;

            let line_avail = (avail_width - line_indent).max(40.0);
            let extra_space = (line_avail - content_w).max(0.0);
            let start_x = match align {
                TextAlign::Left | TextAlign::Justify => x + line_indent,
                TextAlign::Center => x + extra_space * 0.5,
                TextAlign::Right => x + extra_space,
            };
            let justify_extra_per_gap = if align == TextAlign::Justify
                && !is_last_line_of_para
                && gaps > 0
                && extra_space < line_avail * 0.35
            {
                extra_space / (gaps as f64)
            } else {
                0.0
            };

            let mut cursor_x = start_x;
            let mut runs: Vec<LayoutRun> = Vec::new();
            let mut prev_end_x = f64::NAN;
            for (idx, (frags, _cw, sb)) in line.drain(..).enumerate() {
                let mut added_space = false;
                if idx > 0 && sb > 0.0 {
                    cursor_x += sb + justify_extra_per_gap;
                    added_space = true;
                }
                for (f_idx, frag) in frags.into_iter().enumerate() {
                    let is_word_gap = f_idx == 0 && added_space;
                    let can_merge_no_gap = !is_word_gap && (prev_end_x - cursor_x).abs() < 0.1;
                    let can_merge_with_space = is_word_gap && justify_extra_per_gap == 0.0;

                    if can_merge_no_gap || can_merge_with_space {
                        if let Some(prev) = runs.last_mut() {
                            if prev.font_css == frag.font_css
                                && prev.color == frag.color
                                && prev.bg_color == frag.bg_color
                                && prev.underline == frag.underline
                                && prev.strikethrough == frag.strikethrough
                            {
                                if can_merge_with_space {
                                    prev.text.push(' ');
                                }
                                prev.text.push_str(&frag.text);
                                cursor_x += frag.width;
                                prev_end_x = cursor_x;
                                continue;
                            }
                        }
                    }
                    runs.push(LayoutRun {
                        x: cursor_x,
                        text: frag.text,
                        font_css: frag.font_css,
                        font_size: frag.font_size,
                        color: frag.color,
                        bg_color: frag.bg_color,
                        underline: frag.underline,
                        strikethrough: frag.strikethrough,
                    });
                    cursor_x += frag.width;
                    prev_end_x = cursor_x;
                }
            }

            items.push(LayoutItem::TextLine {
                y: *line_y,
                baseline_y,
                height: line_h,
                runs,
            });
            *line_y += line_h;
        };

        for token in tokens {
            match token {
                LineToken::Anchor(id) => {
                    self.record_anchors(&[id], y);
                }
                LineToken::Break => {
                    if current_line.is_empty() {
                        y += default_line_h * 0.65;
                    } else {
                        let indent = if is_first_line { first_line_indent } else { 0.0 };
                        emit_line(
                            &mut self.items,
                            &mut current_line,
                            &mut y,
                            true,
                            indent,
                            block_style.text_align,
                        );
                        is_first_line = false;
                        current_w = 0.0;
                    }
                }
                LineToken::Image {
                    resolved_path,
                    alt,
                    width_attr,
                    height_attr,
                } => {
                    let indent = if is_first_line { first_line_indent } else { 0.0 };
                    emit_line(
                        &mut self.items,
                        &mut current_line,
                        &mut y,
                        true,
                        indent,
                        block_style.text_align,
                    );
                    is_first_line = false;
                    current_w = 0.0;
                    y = self.layout_image_box(
                        &resolved_path,
                        &alt,
                        width_attr,
                        height_attr,
                        None,
                        block_style.text_align,
                        x,
                        avail_width,
                        y,
                    );
                }
                LineToken::Cluster {
                    frags,
                    total_width,
                    space_before,
                } => {
                    let indent = if is_first_line { first_line_indent } else { 0.0 };
                    let line_avail = (avail_width - indent).max(40.0);
                    let needed = if current_line.is_empty() {
                        total_width
                    } else {
                        space_before + total_width
                    };
                    if !current_line.is_empty() && current_w + needed > line_avail {
                        emit_line(
                            &mut self.items,
                            &mut current_line,
                            &mut y,
                            false,
                            indent,
                            block_style.text_align,
                        );
                        is_first_line = false;
                        current_w = total_width;
                        current_line.push((frags, total_width, 0.0));
                    } else {
                        current_w += needed;
                        current_line.push((frags, total_width, space_before));
                    }
                }
            }
        }

        let indent = if is_first_line { first_line_indent } else { 0.0 };
        emit_line(
            &mut self.items,
            &mut current_line,
            &mut y,
            true,
            indent,
            block_style.text_align,
        );

        y
    }
}

fn apply_text_transform(text: &str, transform: TextTransform) -> String {
    match transform {
        TextTransform::None => text.to_string(),
        TextTransform::Uppercase => text.to_uppercase(),
        TextTransform::Lowercase => text.to_lowercase(),
        TextTransform::Capitalize => {
            let mut out = String::with_capacity(text.len());
            let mut cap_next = true;
            for ch in text.chars() {
                if ch.is_whitespace() {
                    cap_next = true;
                    out.push(ch);
                } else if cap_next {
                    for uc in ch.to_uppercase() {
                        out.push(uc);
                    }
                    cap_next = false;
                } else {
                    out.push(ch);
                }
            }
            out
        }
    }
}

pub fn make_font_css(font_size_px: f64, bold: bool, italic: bool, family: FontFamily) -> String {
    let family_css = match family {
        FontFamily::Serif => "Georgia, \"Times New Roman\", serif",
        FontFamily::SansSerif => "system-ui, -apple-system, \"Segoe UI\", sans-serif",
        FontFamily::Monospace => "ui-monospace, \"Cascadia Code\", Consolas, monospace",
    };
    match (italic, bold) {
        (true, true) => format!("italic bold {:.1}px {family_css}", font_size_px),
        (true, false) => format!("italic {:.1}px {family_css}", font_size_px),
        (false, true) => format!("bold {:.1}px {family_css}", font_size_px),
        (false, false) => format!("{:.1}px {family_css}", font_size_px),
    }
}
