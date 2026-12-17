use std::fmt;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsValue;

/// Errors returned by the EPUB parsing, layout, and rendering pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EpubError {
    InvalidArchive(String),
    InvalidMimetype(String),
    MissingContainer(String),
    MissingOpf(String),
    InvalidOpf(String),
    MissingResource(String),
    XmlParseError(String),
    RenderError(String),
    ChapterOutOfBounds { index: usize, total: usize },
}

impl fmt::Display for EpubError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            EpubError::InvalidArchive(msg) => write!(f, "Invalid EPUB archive: {msg}"),
            EpubError::InvalidMimetype(msg) => write!(f, "Unsupported EPUB mimetype: {msg}"),
            EpubError::MissingContainer(msg) => {
                write!(f, "Missing or invalid META-INF/container.xml: {msg}")
            }
            EpubError::MissingOpf(msg) => write!(f, "Missing OPF package document: {msg}"),
            EpubError::InvalidOpf(msg) => write!(f, "Invalid OPF package structure: {msg}"),
            EpubError::MissingResource(msg) => write!(f, "Missing EPUB resource: {msg}"),
            EpubError::XmlParseError(msg) => write!(f, "XML parsing error: {msg}"),
            EpubError::RenderError(msg) => write!(f, "Rendering failure: {msg}"),
            EpubError::ChapterOutOfBounds { index, total } => {
                write!(
                    f,
                    "Chapter index {index} is out of bounds (book has {total} chapters)"
                )
            }
        }
    }
}

impl std::error::Error for EpubError {}

#[cfg(target_arch = "wasm32")]
impl From<EpubError> for JsValue {
    fn from(err: EpubError) -> Self {
        JsValue::from_str(&err.to_string())
    }
}

pub type Result<T> = std::result::Result<T, EpubError>;
