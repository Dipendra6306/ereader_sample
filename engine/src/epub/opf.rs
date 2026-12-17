use std::collections::HashMap;

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Serialize;

use crate::epub::archive::{normalize_archive_path, resolve_relative_path, EpubArchive};
use crate::error::{EpubError, Result};

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct BookMetadata {
    pub title: String,
    pub authors: Vec<String>,
    pub language: Option<String>,
    pub identifier: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManifestItem {
    pub id: String,
    pub href: String,
    pub resolved_path: String,
    pub media_type: String,
    pub properties: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineItem {
    pub idref: String,
    pub href: String,
    pub resolved_path: String,
    pub media_type: String,
    pub linear: bool,
}

#[derive(Debug, Clone)]
pub struct OpfPackage {
    pub opf_path: String,
    pub metadata: BookMetadata,
    pub manifest: HashMap<String, ManifestItem>,
    pub spine: Vec<SpineItem>,
    pub spine_toc_id: Option<String>,
    pub warnings: Vec<String>,
}

/// Parses `META-INF/container.xml` to locate the primary OPF package path, falling back to `.opf` search.
pub fn parse_container_opf_path(archive: &EpubArchive) -> Result<String> {
    if let Ok(xml) = archive.read_string("META-INF/container.xml") {
        let mut reader = Reader::from_str(&xml);
        reader.config_mut().trim_text(true);

        let mut fallback_path: Option<String> = None;

        loop {
            match reader.read_event() {
                Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                    if local_name_eq(e.local_name().as_ref(), b"rootfile") {
                        let mut full_path: Option<String> = None;
                        let mut media_type: Option<String> = None;
                        for attr in e.attributes().flatten() {
                            let key = attr.key.local_name();
                            if let Ok(val) = attr.decode_and_unescape_value(reader.decoder()) {
                                if key.as_ref() == b"full-path" {
                                    full_path = Some(val.into_owned());
                                } else if key.as_ref() == b"media-type" {
                                    media_type = Some(val.into_owned());
                                }
                            }
                        }
                        if let Some(path) = full_path {
                            let normalized = normalize_archive_path(&path);
                            if media_type.as_deref() == Some("application/oebps-package+xml") {
                                return Ok(normalized);
                            }
                            if fallback_path.is_none() {
                                fallback_path = Some(normalized);
                            }
                        }
                    }
                }
                Ok(Event::Eof) => break,
                Err(_) => break,
                _ => {}
            }
        }

        if let Some(path) = fallback_path {
            return Ok(path);
        }
    }

    archive.find_opf_fallback().ok_or_else(|| {
        EpubError::MissingOpf("No <rootfile full-path=...> found in container.xml".to_string())
    })
}

/// Parses the OPF package document (metadata, manifest, and spine).
pub fn parse_opf(archive: &EpubArchive, opf_path: &str) -> Result<OpfPackage> {
    let xml = archive
        .read_string(opf_path)
        .map_err(|_| EpubError::MissingOpf(format!("Could not read OPF file '{opf_path}'")))?;

    let mut reader = Reader::from_str(&xml);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = false;

    let mut title: Option<String> = None;
    let mut authors: Vec<String> = Vec::new();
    let mut language: Option<String> = None;
    let mut identifier: Option<String> = None;

    let mut manifest: HashMap<String, ManifestItem> = HashMap::new();
    let mut spine_refs: Vec<(String, bool)> = Vec::new();
    let mut spine_toc_id: Option<String> = None;
    let mut warnings: Vec<String> = Vec::new();

    let mut in_metadata = false;
    let mut current_meta_tag: Option<String> = None;
    let mut meta_text_buf = String::new();

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                if name == b"metadata" {
                    in_metadata = true;
                } else if in_metadata
                    && (name == b"title"
                        || name == b"creator"
                        || name == b"language"
                        || name == b"identifier")
                {
                    current_meta_tag = Some(String::from_utf8_lossy(name).into_owned());
                    meta_text_buf.clear();
                } else if name == b"item" {
                    if let Some(item) = parse_manifest_item(e, &reader, opf_path) {
                        manifest.insert(item.id.clone(), item);
                    }
                } else if name == b"spine" {
                    for attr in e.attributes().flatten() {
                        if attr.key.local_name().as_ref() == b"toc" {
                            if let Ok(v) = attr.decode_and_unescape_value(reader.decoder()) {
                                spine_toc_id = Some(v.into_owned());
                            }
                        }
                    }
                } else if name == b"itemref" {
                    if let Some(itemref) = parse_spine_itemref(e, &reader) {
                        spine_refs.push(itemref);
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                if name == b"item" {
                    if let Some(item) = parse_manifest_item(e, &reader, opf_path) {
                        manifest.insert(item.id.clone(), item);
                    }
                } else if name == b"itemref" {
                    if let Some(itemref) = parse_spine_itemref(e, &reader) {
                        spine_refs.push(itemref);
                    }
                }
            }
            Ok(Event::Text(ref e)) if current_meta_tag.is_some() => {
                if let Ok(text) = e.unescape() {
                    meta_text_buf.push_str(&text);
                }
            }
            Ok(Event::CData(ref e)) if current_meta_tag.is_some() => {
                meta_text_buf.push_str(&String::from_utf8_lossy(e.as_ref()));
            }
            Ok(Event::End(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                if name == b"metadata" {
                    in_metadata = false;
                    current_meta_tag = None;
                } else if let Some(tag) = current_meta_tag.take() {
                    let trimmed = meta_text_buf
                        .split_whitespace()
                        .collect::<Vec<_>>()
                        .join(" ");
                    if !trimmed.is_empty() {
                        match tag.as_str() {
                            "title" if title.is_none() => title = Some(trimmed),
                            "creator" => {
                                if !authors.contains(&trimmed) {
                                    authors.push(trimmed);
                                }
                            }
                            "language" if language.is_none() => language = Some(trimmed),
                            "identifier" if identifier.is_none() => identifier = Some(trimmed),
                            _ => {}
                        }
                    }
                    meta_text_buf.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => {
                return Err(EpubError::InvalidOpf(format!(
                    "Malformed OPF XML in '{opf_path}': {e}"
                )));
            }
            _ => {}
        }
    }

    if manifest.is_empty() {
        return Err(EpubError::InvalidOpf(
            "OPF manifest contains no resources".to_string(),
        ));
    }

    let mut spine: Vec<SpineItem> = Vec::with_capacity(spine_refs.len());
    for (idref, linear) in spine_refs {
        if let Some(item) = manifest.get(&idref) {
            if !archive.contains(&item.resolved_path) {
                warnings.push(format!(
                    "Spine resource '{}' (path '{}') is missing from archive",
                    idref, item.resolved_path
                ));
            }
            spine.push(SpineItem {
                idref,
                href: item.href.clone(),
                resolved_path: item.resolved_path.clone(),
                media_type: item.media_type.clone(),
                linear,
            });
        } else {
            warnings.push(format!(
                "Spine itemref '{idref}' does not exist in OPF manifest"
            ));
        }
    }

    if spine.is_empty() {
        return Err(EpubError::InvalidOpf(
            "OPF spine contains no readable chapter entries".to_string(),
        ));
    }

    let metadata = BookMetadata {
        title: title.unwrap_or_else(|| "Untitled Book".to_string()),
        authors: if authors.is_empty() {
            vec!["Unknown Author".to_string()]
        } else {
            authors
        },
        language,
        identifier,
    };

    Ok(OpfPackage {
        opf_path: opf_path.to_string(),
        metadata,
        manifest,
        spine,
        spine_toc_id,
        warnings,
    })
}

fn parse_manifest_item(
    e: &quick_xml::events::BytesStart<'_>,
    reader: &Reader<&[u8]>,
    opf_path: &str,
) -> Option<ManifestItem> {
    let mut id: Option<String> = None;
    let mut href: Option<String> = None;
    let mut media_type: Option<String> = None;
    let mut properties: Vec<String> = Vec::new();

    for attr in e.attributes().flatten() {
        let key = attr.key.local_name();
        let Ok(val) = attr.decode_and_unescape_value(reader.decoder()) else {
            continue;
        };
        match key.as_ref() {
            b"id" => id = Some(val.into_owned()),
            b"href" => href = Some(val.into_owned()),
            b"media-type" => media_type = Some(val.into_owned()),
            b"properties" => {
                properties = val.split_whitespace().map(|s| s.to_string()).collect();
            }
            _ => {}
        }
    }

    let (id, href) = (id?, href?);
    let resolved_path = resolve_relative_path(opf_path, &href);
    Some(ManifestItem {
        id,
        href,
        resolved_path,
        media_type: media_type.unwrap_or_default(),
        properties,
    })
}

fn parse_spine_itemref(
    e: &quick_xml::events::BytesStart<'_>,
    reader: &Reader<&[u8]>,
) -> Option<(String, bool)> {
    let mut idref: Option<String> = None;
    let mut linear = true;

    for attr in e.attributes().flatten() {
        let key = attr.key.local_name();
        let Ok(val) = attr.decode_and_unescape_value(reader.decoder()) else {
            continue;
        };
        match key.as_ref() {
            b"idref" => idref = Some(val.into_owned()),
            b"linear" => linear = val.trim() != "no",
            _ => {}
        }
    }

    idref.map(|id| (id, linear))
}

fn local_name_eq(local: &[u8], expected: &[u8]) -> bool {
    local.eq_ignore_ascii_case(expected)
}
