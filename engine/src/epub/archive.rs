use std::collections::HashMap;
use std::io::{Cursor, Read};

use zip::ZipArchive;

use crate::error::{EpubError, Result};

/// Wrapper around an in-memory EPUB ZIP archive with normalized path lookup.
pub struct EpubArchive {
    bytes: Vec<u8>,
    exact_index: HashMap<String, usize>,
    lower_index: HashMap<String, usize>,
    ordered_paths: Vec<String>,
}

impl EpubArchive {
    /// Opens an EPUB archive from raw bytes and indexes its entries.
    pub fn from_bytes(bytes: Vec<u8>) -> Result<Self> {
        if bytes.is_empty() {
            return Err(EpubError::InvalidArchive(
                "Uploaded file is empty".to_string(),
            ));
        }

        let cursor = Cursor::new(&bytes);
        let mut archive = ZipArchive::new(cursor).map_err(|e| {
            EpubError::InvalidArchive(format!("Corrupted or unsupported ZIP file ({e})"))
        })?;

        let mut exact_index = HashMap::with_capacity(archive.len() * 2);
        let mut lower_index = HashMap::with_capacity(archive.len() * 2);
        let mut ordered_paths = Vec::with_capacity(archive.len());

        for idx in 0..archive.len() {
            let file = archive.by_index(idx).map_err(|e| {
                EpubError::InvalidArchive(format!("Failed reading ZIP entry #{idx}: {e}"))
            })?;
            if file.is_dir() {
                continue;
            }
            let normalized = normalize_archive_path(file.name());
            let decoded = percent_decode(&normalized);

            ordered_paths.push(normalized.clone());
            lower_index.entry(normalized.to_lowercase()).or_insert(idx);
            exact_index.entry(normalized).or_insert(idx);

            lower_index.entry(decoded.to_lowercase()).or_insert(idx);
            exact_index.entry(decoded).or_insert(idx);
        }

        let epub = Self {
            bytes,
            exact_index,
            lower_index,
            ordered_paths,
        };

        epub.validate_epub_signature()?;
        Ok(epub)
    }

    /// Validates `mimetype` (when present) and ensures `META-INF/container.xml` or a fallback `.opf` exists.
    fn validate_epub_signature(&self) -> Result<()> {
        let has_container = self.find_index("META-INF/container.xml").is_some();
        let has_opf = self.find_opf_fallback().is_some();

        if let Some(mime_bytes) = self.read_optional("mimetype")? {
            let mime_str = decode_text_bytes(&mime_bytes);
            let trimmed = mime_str.trim();
            if trimmed != "application/epub+zip" {
                return Err(EpubError::InvalidMimetype(format!(
                    "Expected 'application/epub+zip', found '{trimmed}'"
                )));
            }
        } else if !has_container && !has_opf {
            return Err(EpubError::InvalidArchive(
                "Missing 'mimetype' and 'META-INF/container.xml'".to_string(),
            ));
        }

        if !has_container && !has_opf {
            return Err(EpubError::MissingContainer(
                "File 'META-INF/container.xml' was not found in archive".to_string(),
            ));
        }

        Ok(())
    }

    /// Searches for the first `.opf` file in the archive if `container.xml` is missing or broken.
    pub fn find_opf_fallback(&self) -> Option<String> {
        self.ordered_paths
            .iter()
            .find(|p| p.to_ascii_lowercase().ends_with(".opf"))
            .cloned()
    }

    /// Reads an entry as raw bytes, returning `MissingResource` if absent.
    pub fn read_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let idx = self
            .find_index(path)
            .ok_or_else(|| EpubError::MissingResource(path.to_string()))?;
        self.read_by_index(idx, path)
    }

    /// Reads an entry if it exists, returning `Ok(None)` when absent.
    pub fn read_optional(&self, path: &str) -> Result<Option<Vec<u8>>> {
        match self.find_index(path) {
            Some(idx) => self.read_by_index(idx, path).map(Some),
            None => Ok(None),
        }
    }

    /// Reads an entry as text, handling UTF-8, UTF-16 BOM, and ISO-8859-1 / Windows-1252 encodings.
    pub fn read_string(&self, path: &str) -> Result<String> {
        let bytes = self.read_bytes(path)?;
        Ok(decode_text_bytes(&bytes))
    }

    /// Checks whether a normalized path exists in the archive.
    pub fn contains(&self, path: &str) -> bool {
        self.find_index(path).is_some()
    }

    fn find_index(&self, path: &str) -> Option<usize> {
        let normalized = normalize_archive_path(path);
        if let Some(&idx) = self.exact_index.get(&normalized) {
            return Some(idx);
        }
        let decoded = percent_decode(&normalized);
        if let Some(&idx) = self.exact_index.get(&decoded) {
            return Some(idx);
        }
        self.lower_index
            .get(&normalized.to_lowercase())
            .or_else(|| self.lower_index.get(&decoded.to_lowercase()))
            .copied()
    }

    fn read_by_index(&self, idx: usize, path: &str) -> Result<Vec<u8>> {
        let cursor = Cursor::new(&self.bytes);
        let mut archive = ZipArchive::new(cursor).map_err(|e| {
            EpubError::InvalidArchive(format!("Failed reopening ZIP archive: {e}"))
        })?;
        let mut file = archive.by_index(idx).map_err(|e| {
            EpubError::InvalidArchive(format!("Failed reading entry '{path}': {e}"))
        })?;
        let mut out = Vec::with_capacity(file.size().min(16 * 1024 * 1024) as usize);
        file.read_to_end(&mut out).map_err(|e| {
            EpubError::InvalidArchive(format!("Failed decompressing entry '{path}': {e}"))
        })?;
        Ok(out)
    }
}

/// Decodes UTF-8, UTF-16 (LE/BE BOM), or Windows-1252/ISO-8859-1 fallback text bytes.
pub fn decode_text_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return decode_utf8_or_win1252(&bytes[3..]);
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    decode_utf8_or_win1252(bytes)
}

fn decode_utf8_or_win1252(bytes: &[u8]) -> String {
    let head_len = bytes.len().min(256);
    let head_lower = String::from_utf8_lossy(&bytes[..head_len]).to_ascii_lowercase();
    let declared_latin = head_lower.contains("iso-8859-1") || head_lower.contains("windows-1252");

    if !declared_latin {
        if let Ok(s) = std::str::from_utf8(bytes) {
            return s.strip_prefix('\u{feff}').unwrap_or(s).to_string();
        }
    }

    // Fallback to Windows-1252 mapping (superset of ISO-8859-1) so accented characters never corrupt.
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        out.push(win1252_char(b));
    }
    out.strip_prefix('\u{feff}').unwrap_or(&out).to_string()
}

fn win1252_char(b: u8) -> char {
    match b {
        0x80 => '\u{20AC}',
        0x82 => '\u{201A}',
        0x83 => '\u{0192}',
        0x84 => '\u{201E}',
        0x85 => '\u{2026}',
        0x86 => '\u{2020}',
        0x87 => '\u{2021}',
        0x88 => '\u{02C6}',
        0x89 => '\u{2030}',
        0x8A => '\u{0160}',
        0x8B => '\u{2039}',
        0x8C => '\u{0152}',
        0x8E => '\u{017D}',
        0x91 => '\u{2018}',
        0x92 => '\u{2019}',
        0x93 => '\u{201C}',
        0x94 => '\u{201D}',
        0x95 => '\u{2022}',
        0x96 => '\u{2013}',
        0x97 => '\u{2014}',
        0x98 => '\u{02DC}',
        0x99 => '\u{2122}',
        0x9A => '\u{0161}',
        0x9B => '\u{203A}',
        0x9C => '\u{0153}',
        0x9E => '\u{017E}',
        0x9F => '\u{0178}',
        other => char::from(other),
    }
}

/// Resolves a relative href (possibly containing `..`, `.`, `%20`, or `#fragment`) against a base file path.
pub fn resolve_relative_path(base_file: &str, href: &str) -> String {
    let without_fragment = strip_fragment(href);
    let trimmed = without_fragment.trim();
    if trimmed.is_empty() {
        return normalize_archive_path(base_file);
    }

    let decoded = percent_decode(trimmed).replace('\\', "/");
    if let Some(stripped) = decoded.strip_prefix('/') {
        return normalize_archive_path(stripped);
    }

    let base_dir = parent_dir(base_file);
    let combined = if base_dir.is_empty() {
        decoded
    } else {
        format!("{base_dir}/{decoded}")
    };
    normalize_archive_path(&combined)
}

/// Extracts any `#fragment` identifier from an href.
pub fn extract_fragment(href: &str) -> Option<String> {
    let (_, frag) = href.split_once('#')?;
    let clean = percent_decode(frag.trim());
    if clean.is_empty() {
        None
    } else {
        Some(clean)
    }
}

/// Strips any `#fragment` or `?query` suffix from an href.
pub fn strip_fragment(href: &str) -> &str {
    let no_frag = href.split('#').next().unwrap_or(href);
    no_frag.split('?').next().unwrap_or(no_frag)
}

/// Returns the parent directory of an archive path without trailing slash.
pub fn parent_dir(path: &str) -> &str {
    let clean = path.trim_start_matches('/');
    match clean.rfind('/') {
        Some(pos) => &clean[..pos],
        None => "",
    }
}

/// Normalizes slashes, `.` and `..` segments in an archive path.
pub fn normalize_archive_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for segment in replaced.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

/// Decodes `%XX` sequences in URLs/paths.
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
