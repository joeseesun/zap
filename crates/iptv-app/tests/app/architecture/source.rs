use super::*;

pub(super) const ALL_TREES: &[&str] = &[
    "crate",
    "guide",
    "host",
    "kit",
    "library_ui",
    "playback",
    "root",
    "screens",
    "shell",
    "stores",
    "wiring",
];

pub(super) fn top_level_tree(file: &str) -> &'static str {
    if let Some((dir, _)) = file.split_once('/') {
        ALL_TREES
            .iter()
            .copied()
            .find(|&tree| tree != "crate" && tree == dir)
            .unwrap_or_else(|| {
                panic!(
                    "unregistered top-level directory `{dir}` for `{file}`; register it in ALL_TREES"
                )
            })
    } else {
        let stem = file.strip_suffix(".rs").unwrap_or(file);
        ALL_TREES
            .iter()
            .copied()
            .find(|&tree| tree != "crate" && tree == stem)
            .unwrap_or("crate")
    }
}

pub(super) fn assert_tree_limits(
    actual: BTreeMap<&'static str, usize>,
    expected: &[(&'static str, usize)],
    data_file: &str,
    label: &str,
) {
    assert!(
        expected.windows(2).all(|pair| pair[0].0 < pair[1].0),
        "{label} tree list must be strictly sorted by tree name"
    );
    let expected_map: BTreeMap<&'static str, usize> = expected.iter().copied().collect();
    if bless_counts(data_file, &expected_map, &actual, false) {
        return;
    }
    let actual_total: usize = actual.values().sum();
    let expected_total: usize = expected_map.values().sum();
    assert_eq!(
        actual, expected_map,
        "{label} changed per tree (actual total={actual_total}, limit total={expected_total}); \
         lower only the converted tree's entry as it shrinks"
    );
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

pub(super) fn code(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn app_sources() -> (PathBuf, Vec<PathBuf>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&root, &mut files);
    // Unit test fakes and preview fixtures are outside the production graph.
    let synthetic = [root.join("stores/fakes"), root.join("test_support")];
    files.retain(|file| {
        !synthetic
            .iter()
            .any(|directory| file.starts_with(directory))
    });
    (root, files)
}

pub(super) fn rust_tokens(source: &str) -> Vec<&str> {
    let bytes = source.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment.
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        // Nested block comment.
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i += 2;
            let mut depth = 1usize;
            while i + 1 < bytes.len() && depth > 0 {
                if bytes[i] == b'/' && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            continue;
        }
        // Raw string literal: r"...", r#"..."#, br"...", br#"..."#
        let raw_start = if b == b'r' {
            Some(i + 1)
        } else if b == b'b' && bytes.get(i + 1) == Some(&b'r') {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut j) = raw_start {
            let mut hashes = 0usize;
            while bytes.get(j) == Some(&b'#') {
                hashes += 1;
                j += 1;
            }
            if bytes.get(j) == Some(&b'"') {
                j += 1;
                while j < bytes.len() {
                    if bytes[j] == b'"' {
                        let mut k = j + 1;
                        let mut matched = 0usize;
                        while matched < hashes && bytes.get(k) == Some(&b'#') {
                            matched += 1;
                            k += 1;
                        }
                        if matched == hashes {
                            j = k;
                            break;
                        }
                    }
                    j += 1;
                }
                out.push("\"\"");
                i = j;
                continue;
            }
        }
        // Normal or byte string literal.
        let str_start = if b == b'"' {
            Some(i + 1)
        } else if b == b'b' && bytes.get(i + 1) == Some(&b'"') {
            Some(i + 2)
        } else {
            None
        };
        if let Some(mut j) = str_start {
            while j < bytes.len() {
                if bytes[j] == b'\\' {
                    j += 2;
                } else if bytes[j] == b'"' {
                    j += 1;
                    break;
                } else {
                    j += 1;
                }
            }
            out.push("\"\"");
            i = j;
            continue;
        }
        // Character literal (not a lifetime like `'a`).
        if b == b'\'' {
            if bytes.get(i + 1) == Some(&b'\\') {
                let mut j = i + 2;
                while j < bytes.len() && bytes[j] != b'\'' {
                    j += 1;
                }
                out.push("''");
                i = (j + 1).min(bytes.len());
                continue;
            }
            if let Some(ch) = source[i + 1..].chars().next() {
                let end = i + 1 + ch.len_utf8();
                if bytes.get(end) == Some(&b'\'') {
                    out.push("''");
                    i = end + 1;
                    continue;
                }
            }
        }
        let ch = source[i..].chars().next().unwrap();
        if is_word(ch) {
            let start = i;
            i += ch.len_utf8();
            while i < bytes.len() {
                let next = source[i..].chars().next().unwrap();
                if is_word(next) {
                    i += next.len_utf8();
                } else {
                    break;
                }
            }
            out.push(&source[start..i]);
        } else if source[i..].starts_with("::") {
            out.push("::");
            i += 2;
        } else {
            let len = ch.len_utf8();
            out.push(&source[i..i + len]);
            i += len;
        }
    }
    out
}

/// The `[start, end)` token span of each argument of the call whose `(` is
/// at `open`. A closure's own `|a, b|` parameters split like arguments; the
/// predicates this reads take one.
pub(super) fn call_arguments(tokens: &[&str], open: usize) -> Vec<(usize, usize)> {
    let mut args = Vec::new();
    let mut depth = 0usize;
    let mut start = open + 1;
    for (j, &token) in tokens.iter().enumerate().skip(open) {
        match token {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                if depth == 0 {
                    if start < j {
                        args.push((start, j));
                    }
                    return args;
                }
            }
            "," if depth == 1 => {
                args.push((start, j));
                start = j + 1;
            }
            _ => {}
        }
    }
    args
}

/// The index of the token that closes the group opened at `open`.
pub(super) fn group_end(tokens: &[&str], open: usize) -> usize {
    let mut depth = 0usize;
    for (j, &token) in tokens.iter().enumerate().skip(open) {
        match token {
            "(" | "[" | "{" => depth += 1,
            ")" | "]" | "}" => {
                depth -= 1;
                if depth == 0 {
                    return j;
                }
            }
            _ => {}
        }
    }
    tokens.len()
}

/// A `fn` item in a test source.
pub(super) struct FnItem<'a> {
    pub(super) name: &'a str,
    /// Its parameters' names (`self` for a receiver).
    pub(super) params: Vec<&'a str>,
    /// Its body's token span, braces excluded.
    pub(super) body: (usize, usize),
}

pub(super) fn fn_items<'a>(tokens: &[&'a str]) -> Vec<FnItem<'a>> {
    let mut items = Vec::new();
    for i in 0..tokens.len().saturating_sub(2) {
        if tokens[i] != "fn" || !tokens[i + 1].chars().next().is_some_and(is_word) {
            continue;
        }
        let mut j = i + 2;
        if tokens.get(j) == Some(&"<") {
            // Generics; `->` inside (`F: Fn(&Screen) -> bool`) closes none.
            let mut depth = 0usize;
            while j < tokens.len() {
                match tokens[j] {
                    "<" => depth += 1,
                    ">" if tokens[j - 1] != "-" => {
                        depth -= 1;
                        if depth == 0 {
                            j += 1;
                            break;
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
        }
        if tokens.get(j) != Some(&"(") {
            continue;
        }
        let params = call_arguments(tokens, j)
            .into_iter()
            .map(|(start, end)| {
                tokens[start..end]
                    .iter()
                    .copied()
                    .take_while(|&tok| tok != ":")
                    .find(|&tok| {
                        tok != "mut" && tok != "ref" && tok.chars().next().is_some_and(is_word)
                    })
                    .unwrap_or("_")
            })
            .collect();
        let mut k = group_end(tokens, j) + 1;
        while k < tokens.len() && tokens[k] != "{" && tokens[k] != ";" {
            k += 1;
        }
        if tokens.get(k) != Some(&"{") {
            continue;
        }
        items.push(FnItem {
            name: tokens[i + 1],
            params,
            body: (k + 1, group_end(tokens, k)),
        });
    }
    items
}
