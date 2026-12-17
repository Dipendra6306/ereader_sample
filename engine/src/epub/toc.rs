use std::collections::HashMap;

use quick_xml::events::Event;
use quick_xml::Reader;
use serde::Serialize;

use crate::epub::archive::{extract_fragment, resolve_relative_path, EpubArchive};
use crate::epub::opf::OpfPackage;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct TocEntry {
    pub title: String,
    pub href: String,
    pub resolved_path: String,
    pub fragment: Option<String>,
    pub spine_index: Option<usize>,
    pub depth: usize,
}

/// Builds a Table of Contents from EPUB 3 `nav` document, EPUB 2 `ncx`, or spine fallback.
pub fn parse_toc(archive: &EpubArchive, opf: &OpfPackage) -> Vec<TocEntry> {
    let spine_lookup: HashMap<String, usize> = opf
        .spine
        .iter()
        .enumerate()
        .map(|(idx, s)| (s.resolved_path.to_lowercase(), idx))
        .collect();

    // 1. Try EPUB 3 navigation document (`properties="nav"`).
    if let Some(nav_item) = opf
        .manifest
        .values()
        .find(|item| item.properties.iter().any(|p| p == "nav"))
    {
        if let Ok(html) = archive.read_string(&nav_item.resolved_path) {
            let entries = parse_nav_xhtml(&html, &nav_item.resolved_path, &spine_lookup);
            if !entries.is_empty() {
                return entries;
            }
        }
    }

    // 2. Try EPUB 2 NCX document (`spine toc="..."` or `application/x-dtbncx+xml`).
    let ncx_item = opf
        .spine_toc_id
        .as_ref()
        .and_then(|id| opf.manifest.get(id))
        .or_else(|| {
            opf.manifest
                .values()
                .find(|item| item.media_type == "application/x-dtbncx+xml")
        });

    if let Some(ncx) = ncx_item {
        if let Ok(xml) = archive.read_string(&ncx.resolved_path) {
            let entries = parse_ncx_preorder(&xml, &ncx.resolved_path, &spine_lookup);
            if !entries.is_empty() {
                return entries;
            }
        }
    }

    // 3. Fallback: generate TOC from spine items.
    opf.spine
        .iter()
        .enumerate()
        .map(|(idx, item)| TocEntry {
            title: format!("Section {}", idx + 1),
            href: item.href.clone(),
            resolved_path: item.resolved_path.clone(),
            fragment: None,
            spine_index: Some(idx),
            depth: 0,
        })
        .collect()
}

fn parse_nav_xhtml(
    html: &str,
    nav_path: &str,
    spine_lookup: &HashMap<String, usize>,
) -> Vec<TocEntry> {
    let mut reader = Reader::from_str(html);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = false;

    let mut entries = Vec::new();
    let mut in_toc_nav = false;
    let mut nav_depth = 0usize;
    let mut ol_depth = 0usize;

    let mut current_href: Option<String> = None;
    let mut current_label = String::new();
    let mut collecting_a = false;
    let mut fallback_entries = Vec::new();
    let mut in_any_nav = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                if name == b"nav" {
                    let mut is_toc = false;
                    for attr in e.attributes().flatten() {
                        let key = attr.key.local_name();
                        if key.as_ref() == b"type" || attr.key.as_ref() == b"epub:type" {
                            if let Ok(v) = attr.decode_and_unescape_value(reader.decoder()) {
                                if v.split_whitespace().any(|t| t == "toc") {
                                    is_toc = true;
                                }
                            }
                        }
                    }
                    if is_toc {
                        in_toc_nav = true;
                        nav_depth = 1;
                        ol_depth = 0;
                    } else if !in_toc_nav {
                        in_any_nav = true;
                        nav_depth = 1;
                        ol_depth = 0;
                    } else {
                        nav_depth += 1;
                    }
                } else if in_toc_nav || in_any_nav {
                    if name == b"ol" || name == b"ul" {
                        ol_depth += 1;
                    } else if name == b"a" {
                        for attr in e.attributes().flatten() {
                            if attr.key.local_name().as_ref() == b"href" {
                                if let Ok(v) = attr.decode_and_unescape_value(reader.decoder()) {
                                    current_href = Some(v.into_owned());
                                    current_label.clear();
                                    collecting_a = true;
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Text(ref e)) if collecting_a => {
                if let Ok(t) = e.unescape() {
                    current_label.push_str(&t);
                }
            }
            Ok(Event::End(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                if name == b"a" && collecting_a {
                    collecting_a = false;
                    if let Some(href) = current_href.take() {
                        let label = normalize_ws(&current_label);
                        if !label.is_empty() {
                            let resolved = resolve_relative_path(nav_path, &href);
                            let fragment = extract_fragment(&href);
                            let spine_index = spine_lookup.get(&resolved.to_lowercase()).copied();
                            let entry = TocEntry {
                                title: label,
                                href,
                                resolved_path: resolved,
                                fragment,
                                spine_index,
                                depth: ol_depth.saturating_sub(1),
                            };
                            if in_toc_nav {
                                entries.push(entry);
                            } else if in_any_nav {
                                fallback_entries.push(entry);
                            }
                        }
                    }
                    current_label.clear();
                } else if (in_toc_nav || in_any_nav) && (name == b"ol" || name == b"ul") {
                    ol_depth = ol_depth.saturating_sub(1);
                } else if name == b"nav" {
                    if in_toc_nav {
                        nav_depth = nav_depth.saturating_sub(1);
                        if nav_depth == 0 {
                            break;
                        }
                    } else if in_any_nav {
                        nav_depth = nav_depth.saturating_sub(1);
                        if nav_depth == 0 {
                            in_any_nav = false;
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    if entries.is_empty() {
        fallback_entries
    } else {
        entries
    }
}

fn parse_ncx_preorder(
    xml: &str,
    ncx_path: &str,
    spine_lookup: &HashMap<String, usize>,
) -> Vec<TocEntry> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);
    reader.config_mut().check_end_names = false;

    struct Frame {
        depth: usize,
        label: String,
        src: Option<String>,
        slot_index: Option<usize>,
    }

    let mut slots: Vec<Option<TocEntry>> = Vec::new();
    let mut stack: Vec<Frame> = Vec::new();
    let mut in_nav_label = false;
    let mut in_text = false;

    loop {
        match reader.read_event() {
            Ok(Event::Start(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                if name == b"navPoint" {
                    let depth = stack.len();
                    let slot_index = slots.len();
                    slots.push(None);
                    stack.push(Frame {
                        depth,
                        label: String::new(),
                        src: None,
                        slot_index: Some(slot_index),
                    });
                } else if name == b"navLabel" {
                    in_nav_label = true;
                } else if name == b"text" && in_nav_label {
                    in_text = true;
                } else if name == b"content" {
                    if let Some(top) = stack.last_mut() {
                        if top.src.is_none() {
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"src" {
                                    if let Ok(v) =
                                        attr.decode_and_unescape_value(reader.decoder())
                                    {
                                        top.src = Some(v.into_owned());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Empty(ref e)) => {
                if e.local_name().as_ref() == b"content" {
                    if let Some(top) = stack.last_mut() {
                        if top.src.is_none() {
                            for attr in e.attributes().flatten() {
                                if attr.key.local_name().as_ref() == b"src" {
                                    if let Ok(v) =
                                        attr.decode_and_unescape_value(reader.decoder())
                                    {
                                        top.src = Some(v.into_owned());
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(Event::Text(ref e)) if in_text => {
                if let (Some(top), Ok(t)) = (stack.last_mut(), e.unescape()) {
                    top.label.push_str(&t);
                }
            }
            Ok(Event::End(ref e)) => {
                let local = e.local_name();
                let name = local.as_ref();
                if name == b"text" {
                    in_text = false;
                } else if name == b"navLabel" {
                    in_nav_label = false;
                } else if name == b"navPoint" {
                    if let Some(done) = stack.pop() {
                        if let (Some(src), Some(slot)) = (done.src, done.slot_index) {
                            let title = normalize_ws(&done.label);
                            if !title.is_empty() {
                                let resolved = resolve_relative_path(ncx_path, &src);
                                let fragment = extract_fragment(&src);
                                let spine_index =
                                    spine_lookup.get(&resolved.to_lowercase()).copied();
                                slots[slot] = Some(TocEntry {
                                    title,
                                    href: src,
                                    resolved_path: resolved,
                                    fragment,
                                    spine_index,
                                    depth: done.depth,
                                });
                            }
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }

    slots.into_iter().flatten().collect()
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}
