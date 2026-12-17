pub mod archive;
pub mod opf;
pub mod toc;

use serde::Serialize;

use crate::error::Result;
use archive::EpubArchive;
use opf::{parse_container_opf_path, parse_opf, BookMetadata, OpfPackage};
use toc::{parse_toc, TocEntry};

/// Parsed high-level EPUB book representation (archive + metadata + spine + TOC).
pub struct EpubBook {
    pub archive: EpubArchive,
    pub opf: OpfPackage,
    pub toc: Vec<TocEntry>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ChapterSummary {
    pub index: usize,
    pub title: String,
    pub href: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct BookSummary {
    pub metadata: BookMetadata,
    pub chapter_count: usize,
    pub chapters: Vec<ChapterSummary>,
    pub toc: Vec<TocEntry>,
    pub warnings: Vec<String>,
}

impl EpubBook {
    /// Parses an EPUB file from raw bytes into its archive, OPF package, and TOC.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        let archive = EpubArchive::from_bytes(bytes)?;
        let opf_path = parse_container_opf_path(&archive)?;
        let opf = parse_opf(&archive, &opf_path)?;
        let toc = parse_toc(&archive, &opf);
        Ok(Self { archive, opf, toc })
    }

    /// Returns the best-known display title for a spine chapter index.
    pub fn chapter_title(&self, spine_index: usize) -> String {
        if let Some(entry) = self
            .toc
            .iter()
            .find(|t| t.spine_index == Some(spine_index))
        {
            return entry.title.clone();
        }
        format!("Chapter {}", spine_index + 1)
    }

    /// Builds a JSON-serializable summary for the thin JS wrapper.
    pub fn summary(&self) -> BookSummary {
        let chapters = (0..self.opf.spine.len())
            .map(|idx| ChapterSummary {
                index: idx,
                title: self.chapter_title(idx),
                href: self.opf.spine[idx].href.clone(),
            })
            .collect();

        BookSummary {
            metadata: self.opf.metadata.clone(),
            chapter_count: self.opf.spine.len(),
            chapters,
            toc: self.toc.clone(),
            warnings: self.opf.warnings.clone(),
        }
    }
}
