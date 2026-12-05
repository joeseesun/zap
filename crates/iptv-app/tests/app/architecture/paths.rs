use super::*;

const VIEW_TREES: [&str; 7] = [
    "guide",
    "kit",
    "library_ui",
    "playback",
    "screens",
    "shell",
    "wiring",
];
pub(super) const FEATURE_TREES: [&str; 4] = ["guide", "playback", "library_ui", "screens"];

pub(super) fn host_file(name: &str) -> bool {
    name == "host.rs" || name.starts_with("host/")
}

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

pub(super) fn is_word(character: char) -> bool {
    character.is_ascii_alphanumeric() || character == '_'
}

pub(super) fn tokens(mut source: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        source = source.trim_start();
        let first = source.chars().next()?;
        let length = if is_word(first) {
            source
                .find(|character| !is_word(character))
                .unwrap_or(source.len())
        } else if source.starts_with("::") {
            2
        } else {
            first.len_utf8()
        };
        let (token, rest) = source.split_at(length);
        source = rest;
        Some(token)
    })
}

/// Expand use trees as well as ordinary paths so aliases, groups and globs
/// cannot hide an import. Qualified calls have the same boundary as imports.
pub(super) fn paths_from<'a>(source: &'a str, root: &str) -> BTreeSet<Vec<&'a str>> {
    let tokens: Vec<_> = tokens(source).collect();
    let mut paths = BTreeSet::new();
    for (at, pair) in tokens.windows(2).enumerate() {
        if pair == [root, "::"] {
            expand_path(&tokens, &mut (at + 2), &mut Vec::new(), &mut paths);
        }
    }
    paths
}

fn expand_path<'a>(
    tokens: &[&'a str],
    at: &mut usize,
    prefix: &mut Vec<&'a str>,
    paths: &mut BTreeSet<Vec<&'a str>>,
) {
    let Some(&component) = tokens.get(*at) else {
        return;
    };
    *at += 1;
    if component == "{" {
        while tokens.get(*at).is_some_and(|token| *token != "}") {
            expand_path(tokens, at, prefix, paths);
            if tokens.get(*at) == Some(&"as") {
                *at += 2;
            }
            if tokens.get(*at) != Some(&",") {
                break;
            }
            *at += 1;
        }
        if tokens.get(*at) == Some(&"}") {
            *at += 1;
        }
    } else if component == "*" || component.chars().next().is_some_and(is_word) {
        prefix.push(component);
        if tokens.get(*at) == Some(&"::") {
            *at += 1;
            // Skip turbofish generic arguments `::<...>` so `a::b::<T>::c` or
            // `a::b::<T>()` retains its path.
            if tokens.get(*at) == Some(&"<") {
                let mut angle = 1usize;
                *at += 1;
                while *at < tokens.len() && angle > 0 {
                    match tokens[*at] {
                        "<" => angle += 1,
                        ">" if tokens.get(at.saturating_sub(1)) != Some(&"-") => angle -= 1,
                        _ => {}
                    }
                    *at += 1;
                }
                if tokens.get(*at) == Some(&"::") {
                    *at += 1;
                    expand_path(tokens, at, prefix, paths);
                } else {
                    paths.insert(prefix.clone());
                }
            } else {
                expand_path(tokens, at, prefix, paths);
            }
        } else {
            paths.insert(prefix.clone());
        }
        prefix.pop();
    }
}

pub(super) fn is_module_in(root: &Path, tree: &str, name: &str) -> bool {
    if !name.chars().next().is_some_and(|c| c.is_ascii_lowercase()) {
        return false;
    }
    let module = root.join(tree).join(name);
    module.with_extension("rs").is_file() || module.join("mod.rs").is_file()
}

pub(super) fn is_view_dependency(root: &Path, name: &str) -> bool {
    matches!(
        name,
        "*" | "self"
            | "App"
            | "Ui"
            | "SharedUi"
            | "GuideUi"
            | "PlaybackUi"
            | "ChromeUi"
            | "ScreensUi"
            | "ViewMode"
            | "Playback"
            | "debug_overlay"
            | "schedule"
    ) || VIEW_TREES
        .into_iter()
        .any(|tree| name == tree || is_module_in(root, tree, name))
}

/// Root private imports are visible to descendants. Check short crate paths
/// and relative paths that climb from the current file to the crate root.
pub(super) fn rooted_paths<'a>(source: &'a str, file: &str) -> BTreeSet<Vec<&'a str>> {
    let mut absolute = paths_from(source, "crate");
    let depth = file
        .strip_suffix("/mod.rs")
        .unwrap_or(file)
        .split('/')
        .count();
    for path in paths_from(source, "super") {
        let parents = path.iter().take_while(|part| **part == "super").count() + 1;
        if parents >= depth && parents <= path.len() {
            absolute.insert(path[parents - 1..].to_vec());
        }
    }
    absolute
}

#[test]
fn direct_screen_imports_follow_the_shrink_only_list() {
    let (root, files) = app_sources();
    let mut found = BTreeSet::new();
    for file in files {
        let name = file_name(&root, &file);
        if name.ends_with("/tests.rs") {
            continue;
        }
        let Some((tree, _)) = name.split_once('/') else {
            continue;
        };
        if !FEATURE_TREES.contains(&tree) {
            continue;
        }
        let source = shipped(&code(&file));
        for path in rooted_paths(&source, &name) {
            let first = path[0];
            for &other in &FEATURE_TREES {
                if other == tree {
                    continue;
                }
                let module = if first == other {
                    path.get(1).copied().unwrap_or("*")
                } else if is_module_in(&root, other, first) {
                    first
                } else {
                    continue;
                };
                assert!(
                    !matches!(module, "*" | "self"),
                    "{name} imports all of {other}"
                );
                found.insert((name.clone(), format!("{other}::{module}")));
            }
        }
    }
    let expected = CROSS_SCREEN_IMPORTS
        .iter()
        .map(|(file, module)| (file.to_string(), module.to_string()))
        .collect();
    if bless_rows(
        "cross-screen-imports",
        &expected,
        &found,
        |(file, module)| format!("{file}\t{module}"),
    ) {
        return;
    }
    assert_eq!(found, expected);
}

#[test]
fn grouped_and_aliased_paths_expose_their_dependencies() {
    let source = "
        use crate::{host::{self, Path}, screens::{settings_view as settings, *}, Ui};
        use super::super::wiring::{data::catalog, runtime::Runtime};
        let status = crate :: playback :: video :: has_source(0);
        #[cfg(test)]
        mod tests { use crate::App; }
    ";
    let source = shipped(source);
    assert_eq!(
        paths_from(&source, "crate"),
        BTreeSet::from([
            vec!["host", "self"],
            vec!["host", "Path"],
            vec!["screens", "settings_view"],
            vec!["screens", "*"],
            vec!["Ui"],
            vec!["playback", "video", "has_source"],
        ])
    );
    assert!(paths_from(&source, "super").contains(&vec!["super", "wiring", "data", "catalog"]));
}

#[test]
fn kit_has_no_feature_shell_or_dispatch_wiring_dependency() {
    let (root, files) = app_sources();
    for file in files {
        let name = file_name(&root, &file);
        if !name.starts_with("kit/") || name.ends_with("/tests.rs") {
            continue;
        }
        let source = shipped(&code(&file));
        for path in rooted_paths(&source, &name) {
            let first = path[0];
            for forbidden in FEATURE_TREES.into_iter().chain(["shell"]) {
                assert!(
                    first != forbidden && !is_module_in(&root, forbidden, first),
                    "{name} depends on {forbidden} via {}",
                    path.join("::")
                );
            }
            if first == "wiring" {
                let submodule = path.get(1).copied().unwrap_or("*");
                assert!(
                    KIT_WIRING_SERVICES.contains(&submodule),
                    "{name} depends on wiring::{submodule} (only {} are allowed in kit/)",
                    KIT_WIRING_SERVICES.join(", ")
                );
            } else {
                assert!(
                    !is_module_in(&root, "wiring", first),
                    "{name} depends on wiring via root alias {}",
                    path.join("::")
                );
            }
        }
    }
    // Keep the ambient wiring facades themselves free of feature trees and shell
    // so `kit/` cannot transitively depend on them.
    for service in KIT_WIRING_SERVICES.iter() {
        let name = format!("wiring/{service}.rs");
        let source = shipped(&code(&root.join(&name)));
        for path in rooted_paths(&source, &name) {
            let first = path[0];
            for forbidden in FEATURE_TREES.into_iter().chain(["shell"]) {
                assert!(
                    first != forbidden && !is_module_in(&root, forbidden, first),
                    "{name} (used by kit/) depends on {forbidden} via {}",
                    path.join("::")
                );
            }
        }
    }
}

#[test]
fn feature_trees_never_name_shell() {
    let (root, files) = app_sources();
    for file in files {
        let name = file_name(&root, &file);
        let Some((tree, _)) = name.split_once('/') else {
            continue;
        };
        if !FEATURE_TREES.contains(&tree) || name.ends_with("/tests.rs") {
            continue;
        }
        let source = shipped(&code(&file));
        for path in rooted_paths(&source, &name) {
            let first = path[0];
            assert!(
                first != "shell" && !is_module_in(&root, "shell", first),
                "{name} names shell via {}; route through wiring::navigation instead",
                path.join("::")
            );
        }
    }
}
