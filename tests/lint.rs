// SPDX-FileCopyrightText: © 2026 The VictiDE authors
// SPDX-License-Identifier: MIT

//! Every protocol XML parses and is fully documented.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use roxmltree::{Document, Node};

fn xml_files() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("xml");
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", dir.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "xml"))
        .collect();
    files.sort();
    files
}

fn children<'a, 'input>(node: Node<'a, 'input>, name: &'a str) -> impl Iterator<Item = Node<'a, 'input>> {
    node.children().filter(move |child| child.has_tag_name(name))
}

/// The summary and body of a node's `<description>`, if it has one.
fn description<'a>(node: Node<'a, '_>) -> Option<(&'a str, &'a str)> {
    let desc = children(node, "description").next()?;
    Some((desc.attribute("summary").unwrap_or(""), desc.text().unwrap_or("")))
}

fn has_description(node: Node<'_, '_>) -> bool {
    matches!(description(node), Some((summary, body)) if !summary.trim().is_empty() && !body.trim().is_empty())
}

/// Collects every documentation problem of one protocol file.
fn lint(file: &Path, problems: &mut Vec<String>) {
    let text = std::fs::read_to_string(file).unwrap();
    let doc = match Document::parse(&text) {
        Ok(doc) => doc,
        Err(e) => {
            problems.push(format!("{}: does not parse: {e}", file.display()));
            return;
        }
    };
    let protocol = doc.root_element();
    let file_name = file.file_name().unwrap().to_string_lossy();
    let mut problem = |what: String| problems.push(format!("{file_name}: {what}"));

    if !protocol.has_tag_name("protocol") {
        problem("root element is not <protocol>".into());
        return;
    }
    let protocol_name = protocol.attribute("name").unwrap_or("");
    let expected = file_name.trim_end_matches(".xml").replace('-', "_");
    if protocol_name != expected {
        problem(format!("protocol name {protocol_name:?} does not match the file name"));
    }
    match children(protocol, "copyright").next().and_then(|c| c.text()) {
        Some(text) if text.contains("SPDX-License-Identifier: MIT") => {}
        _ => problem("no MIT copyright block".into()),
    }
    if !has_description(protocol) {
        problem("the protocol has no description".into());
    }

    let interfaces: Vec<Node> = children(protocol, "interface").collect();
    if interfaces.is_empty() {
        problem("no interfaces".into());
    }
    let interface_names: HashSet<&str> = interfaces.iter().filter_map(|i| i.attribute("name")).collect();
    // The interfaces of a protocol share one version (the revision, see
    // `interface_versions_match_the_crate`).
    let versions: HashSet<&str> = interfaces.iter().filter_map(|i| i.attribute("version")).collect();
    if versions.len() > 1 {
        problem(format!("the interfaces have different versions: {versions:?}"));
    }

    for interface in &interfaces {
        let name = interface.attribute("name").unwrap_or("?");
        if !(name.starts_with("limen_") && name.ends_with("_v1")) {
            problem(format!("interface {name} is not named limen_*_v1"));
        }
        if !interface
            .attribute("version")
            .and_then(|v| v.parse::<u32>().ok())
            .is_some_and(|v| v >= 1)
        {
            problem(format!("interface {name} has no version of 1 or more"));
        }
        if !has_description(*interface) {
            problem(format!("interface {name} has no description"));
        }

        let enums: HashSet<&str> = children(*interface, "enum")
            .filter_map(|e| e.attribute("name"))
            .collect();
        let mut messages = HashSet::new();

        for message in interface
            .children()
            .filter(|c| c.has_tag_name("request") || c.has_tag_name("event"))
        {
            let kind = message.tag_name().name();
            let message_name = message.attribute("name").unwrap_or("?");
            let label = format!("{kind} {name}.{message_name}");
            if !messages.insert((kind, message_name)) {
                problem(format!("{label} is defined twice"));
            }
            if !has_description(message) {
                problem(format!("{label} has no description, or an empty summary or body"));
            }
            for arg in children(message, "arg") {
                let arg_name = arg.attribute("name").unwrap_or("?");
                if arg.attribute("summary").is_none_or(|s| s.trim().is_empty()) {
                    problem(format!("{label}: argument {arg_name} has no summary"));
                }
                if let Some(target) = arg.attribute("interface") {
                    let core = target.starts_with("wl_") || target.starts_with("xdg_");
                    if !core && !interface_names.contains(target) {
                        problem(format!("{label}: argument {arg_name} names unknown interface {target}"));
                    }
                }
                if let Some(target) = arg.attribute("enum") {
                    let known = match target.split_once('.') {
                        Some((other, enum_name)) => interfaces.iter().any(|i| {
                            i.attribute("name") == Some(other)
                                && children(*i, "enum").any(|e| e.attribute("name") == Some(enum_name))
                        }),
                        None => enums.contains(target),
                    };
                    if !known {
                        problem(format!("{label}: argument {arg_name} names unknown enum {target}"));
                    }
                }
            }
        }

        for enumeration in children(*interface, "enum") {
            let enum_name = enumeration.attribute("name").unwrap_or("?");
            let mut values = HashSet::new();
            for entry in children(enumeration, "entry") {
                let entry_name = entry.attribute("name").unwrap_or("?");
                let summary = entry.attribute("summary").unwrap_or("");
                if summary.trim().is_empty() && !has_description(entry) {
                    problem(format!(
                        "enum entry {name}.{enum_name}.{entry_name} has no summary or description"
                    ));
                }
                if !values.insert(entry.attribute("value").unwrap_or("?")) {
                    problem(format!("enum {name}.{enum_name} repeats a value at {entry_name}"));
                }
            }
        }
    }
}

#[test]
fn protocols_are_present() {
    let names: Vec<String> = xml_files()
        .iter()
        .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    for expected in [
        "limen-materials-v1.xml",
        "limen-pointer-position-v1.xml",
        "limen-window-management-v1.xml",
    ] {
        assert!(names.iter().any(|n| n == expected), "{expected} is missing from xml/");
    }
}

#[test]
fn every_protocol_parses_and_is_documented() {
    let mut problems = Vec::new();
    for file in xml_files() {
        lint(&file, &mut problems);
    }
    assert!(
        problems.is_empty(),
        "documentation problems:\n  {}",
        problems.join("\n  ")
    );
}

/// The reference C scanner validates against the wayland DTD. It is optional:
/// the test passes without checking when `wayland-scanner` is not installed.
#[test]
fn reference_scanner_accepts_every_protocol() {
    for file in xml_files() {
        for mode in ["client-header", "server-header", "private-code"] {
            let output = match std::process::Command::new("wayland-scanner")
                .args(["--strict", mode])
                .arg(&file)
                .arg("/dev/null")
                .output()
            {
                Ok(output) => output,
                Err(_) => {
                    eprintln!("wayland-scanner is not installed; skipping");
                    return;
                }
            };
            assert!(
                output.status.success(),
                "wayland-scanner --strict {mode} rejects {}:\n{}",
                file.display(),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }
}

#[test]
fn embedded_xml_matches_files() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("xml");
    let read = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap();
    assert_eq!(
        limen_protocols::xml::WINDOW_MANAGEMENT_V1,
        read("limen-window-management-v1.xml")
    );
    assert_eq!(limen_protocols::xml::MATERIALS_V1, read("limen-materials-v1.xml"));
    assert_eq!(
        limen_protocols::xml::POINTER_POSITION_V1,
        read("limen-pointer-position-v1.xml")
    );
}

/// Every interface of a protocol has the version the crate names: the
/// window-management revision, the materials version.
#[test]
fn interface_versions_match_the_crate() {
    for (text, version) in [
        (
            limen_protocols::xml::WINDOW_MANAGEMENT_V1,
            limen_protocols::window_management::REVISION,
        ),
        (limen_protocols::xml::MATERIALS_V1, limen_protocols::materials::VERSION),
        (
            limen_protocols::xml::POINTER_POSITION_V1,
            limen_protocols::pointer_position::VERSION,
        ),
    ] {
        let doc = Document::parse(text).unwrap();
        let interfaces: Vec<Node<'_, '_>> = children(doc.root_element(), "interface").collect();
        assert!(!interfaces.is_empty());
        for interface in interfaces {
            assert_eq!(
                interface.attribute("version"),
                Some(version.to_string().as_str()),
                "{} has another version than the crate's {version}",
                interface.attribute("name").unwrap_or("?")
            );
        }
    }
}
