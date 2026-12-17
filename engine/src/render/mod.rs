#[cfg(target_arch = "wasm32")]
use std::collections::HashMap;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{Clamped, JsCast};
#[cfg(target_arch = "wasm32")]
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement, ImageData};

#[cfg(target_arch = "wasm32")]
use crate::error::{EpubError, Result};
#[cfg(target_arch = "wasm32")]
use crate::layout::{ChapterLayout, LayoutItem, TextMeasurer};
#[cfg(target_arch = "wasm32")]
use crate::resource::{CachedImage, DecodedImageData, ResourceManager};

#[cfg(target_arch = "wasm32")]
pub struct CanvasTextMeasurer<'a> {
    ctx: &'a CanvasRenderingContext2d,
    last_font: String,
}

#[cfg(target_arch = "wasm32")]
impl<'a> CanvasTextMeasurer<'a> {
    pub fn new(ctx: &'a CanvasRenderingContext2d) -> Self {
        Self {
            ctx,
            last_font: String::new(),
        }
    }
}

#[cfg(target_arch = "wasm32")]
impl<'a> TextMeasurer for CanvasTextMeasurer<'a> {
    fn measure_width(&mut self, text: &str, font_css: &str) -> f64 {
        if self.last_font != font_css {
            self.ctx.set_font(font_css);
            self.last_font.clear();
            self.last_font.push_str(font_css);
        }
        self.ctx
            .measure_text(text)
            .map(|m| m.width())
            .unwrap_or(text.len() as f64 * 8.0)
    }
}

#[cfg(target_arch = "wasm32")]
pub struct CanvasRenderer {
    canvas: HtmlCanvasElement,
    ctx: CanvasRenderingContext2d,
    dpr: f64,
    viewport_width: f64,
    viewport_height: f64,
    image_surfaces: HashMap<String, HtmlCanvasElement>,
}

#[cfg(target_arch = "wasm32")]
impl CanvasRenderer {
    pub fn new(canvas: HtmlCanvasElement) -> Result<Self> {
        let ctx_obj = canvas
            .get_context("2d")
            .map_err(|e| EpubError::RenderError(format!("Failed getting 2D context: {e:?}")))?
            .ok_or_else(|| EpubError::RenderError("Canvas 2D context unavailable".to_string()))?;

        let ctx: CanvasRenderingContext2d = ctx_obj
            .dyn_into()
            .map_err(|_| EpubError::RenderError("Invalid CanvasRenderingContext2d".to_string()))?;

        Ok(Self {
            canvas,
            ctx,
            dpr: 1.0,
            viewport_width: 800.0,
            viewport_height: 600.0,
            image_surfaces: HashMap::new(),
        })
    }

    pub fn context(&self) -> &CanvasRenderingContext2d {
        &self.ctx
    }

    pub fn clear_image_cache(&mut self) {
        self.image_surfaces.clear();
    }

    pub fn resize(&mut self, width: f64, height: f64, dpr: f64) {
        let safe_w = width.max(240.0);
        let safe_h = height.max(200.0);
        let safe_dpr = dpr.clamp(1.0, 3.0);

        let pixel_w = (safe_w * safe_dpr).round() as u32;
        let pixel_h = (safe_h * safe_dpr).round() as u32;

        if self.canvas.width() != pixel_w {
            self.canvas.set_width(pixel_w);
        }
        if self.canvas.height() != pixel_h {
            self.canvas.set_height(pixel_h);
        }

        self.viewport_width = safe_w;
        self.viewport_height = safe_h;
        self.dpr = safe_dpr;
    }

    pub fn render_empty(&self, dark_mode: bool) -> Result<()> {
        let palette = if dark_mode {
            crate::layout::ThemeMode::Dark.palette()
        } else {
            crate::layout::ThemeMode::Light.palette()
        };
        self.ctx
            .set_transform(self.dpr, 0.0, 0.0, self.dpr, 0.0, 0.0)
            .map_err(|e| EpubError::RenderError(format!("Canvas transform failed: {e:?}")))?;
        self.ctx.set_fill_style_str(&palette.background.to_css());
        self.ctx
            .fill_rect(0.0, 0.0, self.viewport_width, self.viewport_height);
        Ok(())
    }

    pub fn render(
        &mut self,
        layout: &ChapterLayout,
        resources: &mut ResourceManager,
        scroll_y: f64,
    ) -> Result<()> {
        let palette = layout.theme.palette();
        let max_scroll = (layout.total_height - self.viewport_height).max(0.0);
        let clamped_scroll = scroll_y.clamp(0.0, max_scroll);

        self.ctx
            .set_transform(self.dpr, 0.0, 0.0, self.dpr, 0.0, 0.0)
            .map_err(|e| EpubError::RenderError(format!("Canvas transform failed: {e:?}")))?;

        self.ctx.set_fill_style_str(&palette.background.to_css());
        self.ctx
            .fill_rect(0.0, 0.0, self.viewport_width, self.viewport_height);

        self.ctx.set_text_baseline("alphabetic");
        let mut last_font = String::new();
        let mut last_fill = String::new();

        let vis_top = clamped_scroll - 100.0;
        let vis_bottom = clamped_scroll + self.viewport_height + 100.0;

        for item in &layout.items {
            let (iy0, iy1) = item.bounds_y();
            if iy1 < vis_top || iy0 > vis_bottom {
                continue;
            }

            match item {
                LayoutItem::BoxBackground {
                    x,
                    y,
                    width,
                    height,
                    color,
                    left_border_color,
                    left_border_width,
                } => {
                    let draw_y = *y - clamped_scroll;
                    let fill_css = color.to_css();
                    if last_fill != fill_css {
                        self.ctx.set_fill_style_str(&fill_css);
                        last_fill = fill_css;
                    }
                    self.ctx.fill_rect(*x, draw_y, *width, *height);

                    if let Some(border_color) = left_border_color {
                        if *left_border_width > 0.0 {
                            let border_css = border_color.to_css();
                            if last_fill != border_css {
                                self.ctx.set_fill_style_str(&border_css);
                                last_fill = border_css;
                            }
                            self.ctx.fill_rect(*x, draw_y, *left_border_width, *height);
                        }
                    }
                }
                LayoutItem::Rule {
                    x,
                    y,
                    width,
                    thickness,
                    color,
                } => {
                    let fill_css = color.to_css();
                    if last_fill != fill_css {
                        self.ctx.set_fill_style_str(&fill_css);
                        last_fill = fill_css;
                    }
                    self.ctx
                        .fill_rect(*x, *y - clamped_scroll, *width, *thickness);
                }
                LayoutItem::TextLine {
                    y,
                    baseline_y,
                    height,
                    runs,
                } => {
                    let draw_baseline = *baseline_y - clamped_scroll;
                    let draw_line_y = *y - clamped_scroll;
                    for run in runs {
                        let needs_measure =
                            run.bg_color.is_some() || run.underline || run.strikethrough;
                        if last_font != run.font_css {
                            self.ctx.set_font(&run.font_css);
                            last_font.clone_from(&run.font_css);
                        }
                        let rw = if needs_measure {
                            self.ctx
                                .measure_text(&run.text)
                                .map(|m| m.width())
                                .unwrap_or(0.0)
                        } else {
                            0.0
                        };

                        if let Some(bg) = run.bg_color {
                            let bg_css = bg.to_css();
                            if last_fill != bg_css {
                                self.ctx.set_fill_style_str(&bg_css);
                                last_fill = bg_css;
                            }
                            self.ctx.fill_rect(
                                run.x,
                                draw_line_y + 2.0,
                                rw,
                                (*height - 4.0).max(run.font_size),
                            );
                        }

                        let color_css = run.color.to_css();
                        if last_fill != color_css {
                            self.ctx.set_fill_style_str(&color_css);
                            last_fill = color_css;
                        }
                        let _ = self.ctx.fill_text(&run.text, run.x, draw_baseline);

                        if run.underline && rw > 0.0 {
                            let line_thick = (run.font_size * 0.06).max(1.0);
                            self.ctx.fill_rect(
                                run.x,
                                draw_baseline + (run.font_size * 0.14).max(1.5),
                                rw,
                                line_thick,
                            );
                        }
                        if run.strikethrough && rw > 0.0 {
                            let line_thick = (run.font_size * 0.06).max(1.0);
                            self.ctx.fill_rect(
                                run.x,
                                draw_baseline - run.font_size * 0.28,
                                rw,
                                line_thick,
                            );
                        }
                    }
                }
                LayoutItem::Image {
                    x,
                    y,
                    width,
                    height,
                    resolved_path,
                    alt,
                    missing_reason,
                } => {
                    let draw_y = *y - clamped_scroll;
                    if missing_reason.is_some() {
                        let bg_css = palette.placeholder_bg.to_css();
                        self.ctx.set_fill_style_str(&bg_css);
                        self.ctx.fill_rect(*x, draw_y, *width, *height);
                        self.ctx.set_stroke_style_str(&palette.border.to_css());
                        self.ctx
                            .stroke_rect(*x + 0.5, draw_y + 0.5, *width - 1.0, *height - 1.0);

                        let label = if alt.trim().is_empty() {
                            "[Image unavailable]".to_string()
                        } else {
                            format!("[Image: {}]", alt.trim())
                        };
                        let font_css = "13px sans-serif";
                        self.ctx.set_font(font_css);
                        last_font = font_css.to_string();
                        let muted_css = palette.muted.to_css();
                        self.ctx.set_fill_style_str(&muted_css);
                        last_fill = muted_css;
                        let _ = self
                            .ctx
                            .fill_text(&label, *x + 12.0, draw_y + *height * 0.5 + 4.0);
                    } else {
                        self.ensure_image_surface(resolved_path, resources)?;
                        if let Some(surface) = self.image_surfaces.get(resolved_path) {
                            let _ = self
                                .ctx
                                .draw_image_with_html_canvas_element_and_dw_and_dh(
                                    surface, *x, draw_y, *width, *height,
                                );
                        }
                    }
                }
            }
        }

        Ok(())
    }

    fn ensure_image_surface(
        &mut self,
        resolved_path: &str,
        resources: &mut ResourceManager,
    ) -> Result<()> {
        if self.image_surfaces.contains_key(resolved_path) {
            return Ok(());
        }
        let img_data = match resources.get_image(resolved_path) {
            CachedImage::Ready(data) => data.clone(),
            CachedImage::Missing(_) => return Ok(()),
        };
        let offscreen = build_offscreen_canvas(&img_data)?;
        self.image_surfaces
            .insert(resolved_path.to_string(), offscreen);
        Ok(())
    }
}

#[cfg(target_arch = "wasm32")]
fn build_offscreen_canvas(data: &DecodedImageData) -> Result<HtmlCanvasElement> {
    let window = web_sys::window()
        .ok_or_else(|| EpubError::RenderError("Global window unavailable".to_string()))?;
    let document = window
        .document()
        .ok_or_else(|| EpubError::RenderError("DOM document unavailable".to_string()))?;
    let el = document
        .create_element("canvas")
        .map_err(|e| EpubError::RenderError(format!("Failed creating offscreen canvas: {e:?}")))?;
    let canvas: HtmlCanvasElement = el
        .dyn_into()
        .map_err(|_| EpubError::RenderError("Invalid offscreen HtmlCanvasElement".to_string()))?;
    canvas.set_width(data.width);
    canvas.set_height(data.height);

    let ctx: CanvasRenderingContext2d = canvas
        .get_context("2d")
        .map_err(|e| EpubError::RenderError(format!("Offscreen 2D context error: {e:?}")))?
        .ok_or_else(|| EpubError::RenderError("Offscreen 2D context missing".to_string()))?
        .dyn_into()
        .map_err(|_| EpubError::RenderError("Invalid offscreen 2D context".to_string()))?;

    let image_data = ImageData::new_with_u8_clamped_array_and_sh(
        Clamped(data.rgba.as_slice()),
        data.width,
        data.height,
    )
    .map_err(|e| EpubError::RenderError(format!("Failed creating ImageData: {e:?}")))?;

    ctx.put_image_data(&image_data, 0.0, 0.0)
        .map_err(|e| EpubError::RenderError(format!("Failed uploading image pixels: {e:?}")))?;

    Ok(canvas)
}
