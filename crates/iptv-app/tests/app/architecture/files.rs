//! Source discovery shared by the application checks and coupling reporter.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(super) fn file_name(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap()
        .to_string_lossy()
        .replace('\\', "/")
}

/// Test harnesses can instantiate the application to exercise real host
/// adapters. Skip those modules when checking production dependencies.
pub(super) fn shipped(source: &str) -> String {
    let mut lines = source.lines().peekable();
    let mut result = String::new();
    while let Some(line) = lines.next() {
        let attribute = line.trim();
        if attribute.starts_with("#[cfg(") {
            let mut cfg = attribute.to_owned();
            while !cfg.ends_with(']') {
                let Some(continuation) = lines.next() else {
                    break;
                };
                cfg.push_str(continuation.trim());
            }
            let test = cfg == "#[cfg(test)]" || cfg.starts_with("#[cfg(all(test,");
            if test
                && lines
                    .peek()
                    .is_some_and(|next| next.trim_start().starts_with("mod "))
            {
                let mut depth = 0isize;
                for line in lines.by_ref() {
                    depth +=
                        line.matches('{').count() as isize - line.matches('}').count() as isize;
                    if depth <= 0 {
                        break;
                    }
                }
                continue;
            }
            result.push_str(&cfg);
        } else {
            result.push_str(line);
        }
        result.push('\n');
    }
    result
}

pub(super) fn sources(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, files);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            files.push(path);
        }
    }
}

pub(super) fn app_sources_at(crate_root: &Path) -> (PathBuf, Vec<PathBuf>) {
    let root = crate_root.join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    // Keep reporting's source set in sync with the production ratchets.
    let test_dirs = [root.join("stores/fakes"), root.join("test_support")];
    files.retain(|path| {
        !test_dirs
            .iter()
            .any(|directory| path.starts_with(directory))
    });
    files.sort_unstable();
    (root, files)
}

pub(super) fn expand_owned_files(root: &Path, roots: &[&str]) -> BTreeSet<String> {
    let mut expanded = BTreeSet::new();
    for &entry in roots {
        expanded.insert(entry.to_owned());
        let stem = entry
            .strip_suffix("/mod.rs")
            .or_else(|| entry.strip_suffix(".rs"))
            .unwrap_or(entry);
        let child_dir = root.join(stem);
        if child_dir.is_dir() {
            let mut children = Vec::new();
            sources(&child_dir, &mut children);
            for child in children {
                let name = file_name(root, &child);
                if !name.ends_with("/tests.rs") {
                    expanded.insert(name);
                }
            }
        }
    }
    expanded
}
