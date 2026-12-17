pub mod content;
pub mod epub;
pub mod error;
pub mod layout;
pub mod render;
pub mod resource;

#[cfg(target_arch = "wasm32")]
use serde::Serialize;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use web_sys::HtmlCanvasElement;

#[cfg(target_arch = "wasm32")]
use crate::epub::EpubBook;
#[cfg(target_arch = "wasm32")]
use crate::error::EpubError;
#[cfg(target_arch = "wasm32")]
use crate::layout::{compute_chapter_layout, ChapterLayout, LayoutConfig, ThemeMode};
#[cfg(target_arch = "wasm32")]
use crate::render::{CanvasRenderer, CanvasTextMeasurer};
#[cfg(target_arch = "wasm32")]
use crate::resource::ResourceManager;

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn engine_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

#[cfg(target_arch = "wasm32")]
#[derive(Serialize)]
struct ChapterStatePayload {
    chapter_index: usize,
    chapter_count: usize,
    chapter_title: String,
    total_height: f64,
    scroll_to_y: f64,
    warnings: Vec<String>,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub struct EpubReaderEngine {
    renderer: CanvasRenderer,
    resources: Option<ResourceManager>,
    current_layout: Option<ChapterLayout>,
    current_chapter: usize,
    font_size: f64,
    dark_mode: bool,
    viewport_width: f64,
    viewport_height: f64,
    dpr: f64,
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
impl EpubReaderEngine {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: HtmlCanvasElement) -> Result<EpubReaderEngine, JsValue> {
        let renderer = CanvasRenderer::new(canvas)?;
        Ok(Self {
            renderer,
            resources: None,
            current_layout: None,
            current_chapter: 0,
            font_size: 18.0,
            dark_mode: false,
            viewport_width: 800.0,
            viewport_height: 600.0,
            dpr: 1.0,
        })
    }

    /// Loads an EPUB file from raw bytes, parses metadata/manifest/spine/TOC, and returns JSON BookSummary.
    pub fn load_epub(&mut self, bytes: &[u8]) -> Result<String, JsValue> {
        let book = EpubBook::from_bytes(bytes.to_vec())?;
        let summary = book.summary();
        let json = serde_json::to_string(&summary)
            .map_err(|e| EpubError::RenderError(format!("Failed serializing book summary: {e}")))?;

        self.renderer.clear_image_cache();
        self.resources = Some(ResourceManager::new(book));
        self.current_layout = None;
        self.current_chapter = 0;

        Ok(json)
    }

    /// Updates the Canvas viewport dimensions & DPR and re-layouts the current chapter if needed.
    pub fn set_viewport(&mut self, width: f64, height: f64, dpr: f64) -> Result<f64, JsValue> {
        let width_changed = (self.viewport_width - width.max(240.0)).abs() > 0.5;
        self.viewport_width = width.max(240.0);
        self.viewport_height = height.max(200.0);
        self.dpr = dpr.clamp(1.0, 3.0);
        self.renderer
            .resize(self.viewport_width, self.viewport_height, self.dpr);

        if self.resources.is_some() && (width_changed || self.current_layout.is_none()) {
            self.recompute_layout()?;
        } else if self.resources.is_none() {
            self.renderer.render_empty(self.dark_mode)?;
        }

        Ok(self.total_height())
    }

    /// Parses (if not cached), lays out, and selects a chapter by spine index; returns JSON ChapterStatePayload.
    pub fn open_chapter(&mut self, index: usize) -> Result<String, JsValue> {
        self.open_chapter_at(index, None)
    }

    /// Opens a chapter at an optional `#fragment` anchor id and returns JSON ChapterStatePayload.
    pub fn open_chapter_at(
        &mut self,
        index: usize,
        fragment: Option<String>,
    ) -> Result<String, JsValue> {
        let target_theme = if self.dark_mode {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        let layout_is_valid = self.current_layout.as_ref().is_some_and(|l| {
            l.chapter_index == index
                && (l.viewport_width - self.viewport_width).abs() < 0.5
                && (l.base_font_size - self.font_size).abs() < 0.05
                && l.theme == target_theme
        });

        self.current_chapter = index;
        let warnings = if layout_is_valid {
            self.resources
                .as_mut()
                .and_then(|r| r.get_chapter(index).ok().map(|d| d.warnings.clone()))
                .unwrap_or_default()
        } else {
            self.recompute_layout()?
        };

        let scroll_to_y = fragment
            .as_deref()
            .and_then(|frag| {
                self.current_layout
                    .as_ref()
                    .and_then(|l| l.anchors.get(frag).copied())
            })
            .unwrap_or(0.0);

        let res = self.resources.as_ref().ok_or_else(|| {
            EpubError::InvalidArchive("No EPUB book is currently loaded".to_string())
        })?;

        let mut chapter_title = res.book().chapter_title(index);
        if chapter_title == format!("Chapter {}", index + 1)
            || chapter_title == format!("Section {}", index + 1)
        {
            if let Ok(doc) = self
                .resources
                .as_mut()
                .expect("resources present")
                .get_chapter(index)
            {
                if let Some(ref html_title) = doc.title {
                    if !html_title.trim().is_empty() {
                        chapter_title = html_title.clone();
                    }
                }
            }
        }

        let res = self.resources.as_ref().expect("resources present");
        let payload = ChapterStatePayload {
            chapter_index: index,
            chapter_count: res.book().opf.spine.len(),
            chapter_title,
            total_height: self.total_height(),
            scroll_to_y,
            warnings,
        };

        serde_json::to_string(&payload)
            .map_err(|e| EpubError::RenderError(format!("Serialization error: {e}")).into())
    }

    pub fn set_font_size(&mut self, font_size: f64) -> Result<f64, JsValue> {
        let clamped = font_size.clamp(12.0, 32.0);
        if (self.font_size - clamped).abs() > 0.05 {
            self.font_size = clamped;
            if self.resources.is_some() {
                self.recompute_layout()?;
            }
        }
        Ok(self.total_height())
    }

    pub fn set_theme(&mut self, dark_mode: bool) -> Result<f64, JsValue> {
        if self.dark_mode != dark_mode {
            self.dark_mode = dark_mode;
            if self.resources.is_some() {
                self.recompute_layout()?;
            } else {
                self.renderer.render_empty(self.dark_mode)?;
            }
        }
        Ok(self.total_height())
    }

    pub fn render(&mut self, scroll_y: f64) -> Result<(), JsValue> {
        match (&self.current_layout, &mut self.resources) {
            (Some(layout), Some(res)) => {
                self.renderer.render(layout, res, scroll_y)?;
            }
            _ => {
                self.renderer.render_empty(self.dark_mode)?;
            }
        }
        Ok(())
    }

    pub fn get_font_size(&self) -> f64 {
        self.font_size
    }

    pub fn is_dark_mode(&self) -> bool {
        self.dark_mode
    }

    pub fn total_height(&self) -> f64 {
        self.current_layout
            .as_ref()
            .map(|l| l.total_height)
            .unwrap_or(self.viewport_height)
    }

    pub fn get_anchor_y(&self, fragment: &str) -> f64 {
        self.current_layout
            .as_ref()
            .and_then(|l| l.anchors.get(fragment).copied())
            .unwrap_or(0.0)
    }

    fn recompute_layout(&mut self) -> Result<Vec<String>, EpubError> {
        let res = self.resources.as_mut().ok_or_else(|| {
            EpubError::InvalidArchive("No EPUB book is currently loaded".to_string())
        })?;
        let doc = res.get_chapter(self.current_chapter)?.clone();
        let warnings = doc.warnings.clone();

        let config = LayoutConfig {
            viewport_width: self.viewport_width,
            base_font_size: self.font_size,
            theme: if self.dark_mode {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
        };

        let mut measurer = CanvasTextMeasurer::new(self.renderer.context());
        let layout =
            compute_chapter_layout(self.current_chapter, &doc, res, &mut measurer, &config);
        self.current_layout = Some(layout);
        Ok(warnings)
    }
}
