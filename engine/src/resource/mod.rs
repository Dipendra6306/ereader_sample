use std::collections::HashMap;

use image::imageops::FilterType;

use crate::content::xhtml::{image_spine_chapter, parse_xhtml_chapter, ChapterDocument};
use crate::epub::EpubBook;
use crate::error::{EpubError, Result};

const MAX_DECODED_IMAGE_DIM: u32 = 1600;

#[derive(Debug, Clone)]
pub struct DecodedImageData {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

#[derive(Debug, Clone)]
pub enum CachedImage {
    Ready(DecodedImageData),
    Missing(String),
}

/// Manages parsed chapter caching and on-demand image decoding for the active EPUB book.
pub struct ResourceManager {
    book: EpubBook,
    chapters: HashMap<usize, ChapterDocument>,
    images: HashMap<String, CachedImage>,
}

impl ResourceManager {
    pub fn new(book: EpubBook) -> Self {
        Self {
            book,
            chapters: HashMap::new(),
            images: HashMap::new(),
        }
    }

    pub fn book(&self) -> &EpubBook {
        &self.book
    }

    /// Returns a cached parsed chapter, or extracts & parses it once from the archive.
    pub fn get_chapter(&mut self, spine_index: usize) -> Result<&ChapterDocument> {
        let total = self.book.opf.spine.len();
        if spine_index >= total {
            return Err(EpubError::ChapterOutOfBounds {
                index: spine_index,
                total,
            });
        }

        if !self.chapters.contains_key(&spine_index) {
            let spine_item = &self.book.opf.spine[spine_index];
            let path = spine_item.resolved_path.clone();
            let is_image = spine_item.media_type.starts_with("image/")
                || has_image_extension(&path);

            let doc = if is_image {
                image_spine_chapter(&path)
            } else {
                let xhtml = self.book.archive.read_string(&path).map_err(|_| {
                    EpubError::MissingResource(format!(
                        "Chapter {} ('{}') is missing from the EPUB archive",
                        spine_index + 1,
                        path
                    ))
                })?;
                parse_xhtml_chapter(&self.book.archive, &path, &xhtml)
            };
            self.chapters.insert(spine_index, doc);
        }

        Ok(self.chapters.get(&spine_index).expect("chapter just inserted"))
    }

    /// Decodes and caches PNG/JPEG/GIF/WebP image bytes on demand. Missing/corrupt images are recorded gracefully.
    pub fn get_image(&mut self, resolved_path: &str) -> &CachedImage {
        if !self.images.contains_key(resolved_path) {
            let decoded = match self.book.archive.read_bytes(resolved_path) {
                Ok(bytes) => match image::load_from_memory(&bytes) {
                    Ok(img) => {
                        let resized = if img.width() > MAX_DECODED_IMAGE_DIM
                            || img.height() > MAX_DECODED_IMAGE_DIM
                        {
                            img.resize(
                                MAX_DECODED_IMAGE_DIM,
                                MAX_DECODED_IMAGE_DIM,
                                FilterType::Triangle,
                            )
                        } else {
                            img
                        };
                        let rgba_img = resized.to_rgba8();
                        let (width, height) = rgba_img.dimensions();
                        CachedImage::Ready(DecodedImageData {
                            width,
                            height,
                            rgba: rgba_img.into_raw(),
                        })
                    }
                    Err(e) => CachedImage::Missing(format!("Unsupported or corrupt image ({e})")),
                },
                Err(_) => CachedImage::Missing(format!("Missing image '{resolved_path}'")),
            };
            self.images.insert(resolved_path.to_string(), decoded);
        }

        self.images
            .get(resolved_path)
            .expect("image entry just inserted")
    }
}

fn has_image_extension(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".png")
        || lower.ends_with(".jpg")
        || lower.ends_with(".jpeg")
        || lower.ends_with(".gif")
        || lower.ends_with(".webp")
}
