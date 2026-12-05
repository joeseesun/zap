use super::*;

pub(super) fn struct_fields(source: &str, header: &str) -> BTreeSet<String> {
    let (_, definition) = source
        .split_once(header)
        .unwrap_or_else(|| panic!("missing `{header}`"));
    if definition.trim_start().starts_with('}') {
        return BTreeSet::new();
    }
    let (body, _) = definition
        .split_once("\n}")
        .unwrap_or_else(|| panic!("unterminated `{header}`"));
    let tokens = rust_tokens(body);
    let mut fields = BTreeSet::new();
    let mut i = 0usize;
    let mut depth = 0usize;
    while i < tokens.len() {
        if depth == 0 && tokens[i] == "#" && tokens.get(i + 1) == Some(&"[") {
            i += 2;
            let mut attr = 1usize;
            while i < tokens.len() && attr > 0 {
                match tokens[i] {
                    "[" => attr += 1,
                    "]" => attr -= 1,
                    _ => {}
                }
                i += 1;
            }
            continue;
        }
        if depth == 0 && tokens[i] == "pub" {
            i += 1;
            if tokens.get(i) == Some(&"(") {
                let mut vis = 1usize;
                i += 1;
                while i < tokens.len() && vis > 0 {
                    match tokens[i] {
                        "(" => vis += 1,
                        ")" => vis -= 1,
                        _ => {}
                    }
                    i += 1;
                }
            }
            continue;
        }
        if depth == 0
            && tokens[i].chars().next().is_some_and(is_word)
            && tokens.get(i + 1) == Some(&":")
        {
            fields.insert(tokens[i].to_owned());
            i += 2;
            // Advance past the field type to the top-level `,` separating fields.
            while i < tokens.len() {
                match tokens[i] {
                    "<" | "(" | "{" | "[" => depth += 1,
                    ">" if tokens.get(i.saturating_sub(1)) != Some(&"-") => {
                        depth = depth.saturating_sub(1);
                    }
                    ")" | "}" | "]" => depth = depth.saturating_sub(1),
                    "," if depth == 0 => {
                        i += 1;
                        break;
                    }
                    _ => {}
                }
                i += 1;
            }
            continue;
        }
        i += 1;
    }
    fields
}

#[test]
fn legacy_ui_handles_are_removed() {
    let (root, files) = app_sources();
    for file in &files {
        let name = file_name(&root, file);
        let source = code(file);
        let tokens = rust_tokens(&source);
        for pair in tokens.windows(2) {
            if pair[0] == "struct" && REMOVED_UI_STRUCTS.contains(&pair[1]) {
                panic!(
                    "{name} must not reintroduce `struct {}`; window state belongs in feature stores",
                    pair[1]
                );
            }
        }
    }
}

fn parameter_type_functions(source: &str, target_type: &str, allow_any_path: bool) -> usize {
    let tokens: Vec<_> = tokens(source).collect();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens[i] != "fn" {
            i += 1;
            continue;
        }
        // Require a function name identifier (excludes `fn(Ui)` pointer types).
        let Some(&name) = tokens.get(i + 1) else {
            break;
        };
        if !name.chars().next().is_some_and(is_word) {
            i += 1;
            continue;
        }
        i += 2;
        if tokens.get(i) == Some(&"<") {
            let mut angle = 0usize;
            while i < tokens.len() {
                match tokens[i] {
                    "<" => angle += 1,
                    ">" if tokens.get(i.saturating_sub(1)) != Some(&"-") => {
                        angle -= 1;
                        if angle == 0 {
                            i += 1;
                            break;
                        }
                    }
                    ";" | "{" => break,
                    _ => {}
                }
                i += 1;
            }
        }
        if tokens.get(i) != Some(&"(") {
            continue;
        }
        let mut paren = 0usize;
        let mut angle = 0usize;
        let mut takes_target = false;
        while i < tokens.len() {
            match tokens[i] {
                "(" => paren += 1,
                ")" => {
                    paren -= 1;
                    if paren == 0 {
                        i += 1;
                        break;
                    }
                }
                "<" if paren == 1 => angle += 1,
                ">" if paren == 1 => angle = angle.saturating_sub(1),
                ":" if paren == 1 && angle == 0 => {
                    let mut j = i + 1;
                    if tokens.get(j) == Some(&"&") {
                        j += 1;
                        if tokens.get(j) == Some(&"'") {
                            j += 2;
                        }
                        if tokens.get(j) == Some(&"mut") {
                            j += 1;
                        }
                    }
                    if allow_any_path {
                        if tokens.get(j) == Some(&"::") {
                            j += 1;
                        }
                        while tokens
                            .get(j)
                            .is_some_and(|t| t.chars().next().is_some_and(is_word))
                            && tokens.get(j + 1) == Some(&"::")
                        {
                            j += 2;
                        }
                    } else {
                        while matches!(tokens.get(j), Some(&"crate" | &"super"))
                            && tokens.get(j + 1) == Some(&"::")
                        {
                            j += 2;
                        }
                    }
                    if tokens.get(j) == Some(&target_type)
                        && matches!(tokens.get(j + 1), Some(&"," | &")"))
                    {
                        takes_target = true;
                    }
                }
                _ => {}
            }
            i += 1;
        }
        if takes_target {
            count += 1;
        }
    }
    count
}

pub(super) fn ui_parameter_functions(source: &str) -> usize {
    parameter_type_functions(source, "Ui", false)
}

pub(super) fn owner_parameter_functions(source: &str) -> usize {
    parameter_type_functions(source, "Owner", true)
}

pub(super) fn root_call_sites(source: &str) -> usize {
    let tokens: Vec<_> = tokens(source).collect();
    let mut count = 0usize;
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens[i] == "root" && tokens.get(i + 1) == Some(&"::") {
            let mut j = i + 2;
            while tokens
                .get(j)
                .is_some_and(|t| t.chars().next().is_some_and(is_word))
            {
                j += 1;
                if tokens.get(j) == Some(&"::") {
                    j += 1;
                    if tokens.get(j) == Some(&"<") {
                        let mut angle = 0usize;
                        while j < tokens.len() {
                            match tokens[j] {
                                "<" => angle += 1,
                                ">" if tokens.get(j.saturating_sub(1)) != Some(&"-") => {
                                    angle -= 1;
                                    if angle == 0 {
                                        j += 1;
                                        break;
                                    }
                                }
                                ";" | "{" => break,
                                _ => {}
                            }
                            j += 1;
                        }
                        break;
                    }
                } else {
                    break;
                }
            }
            if tokens.get(j) == Some(&"(") {
                count += 1;
                i = j + 1;
                continue;
            }
        }
        i += 1;
    }
    count
}

#[test]
fn ui_parameter_count_only_shrinks() {
    let (root, files) = app_sources();
    let mut actual: BTreeMap<&'static str, usize> =
        ALL_TREES.iter().map(|&tree| (tree, 0usize)).collect();
    for file in &files {
        let name = file_name(&root, file);
        if name.ends_with("/tests.rs") {
            continue;
        }
        *actual.entry(top_level_tree(&name)).or_default() +=
            ui_parameter_functions(&shipped(&code(file)));
    }
    assert_tree_limits(
        actual,
        &UI_PARAMETER_LIMITS,
        "ui-parameter-limits",
        "shipped functions taking whole `Ui` (UI_PARAMETER_LIMITS)",
    );
}

#[test]
fn owner_parameter_count_only_shrinks() {
    let (root, files) = app_sources();
    let mut actual: BTreeMap<&'static str, usize> =
        ALL_TREES.iter().map(|&tree| (tree, 0usize)).collect();
    for file in &files {
        let name = file_name(&root, file);
        if name.ends_with("/tests.rs") {
            continue;
        }
        *actual.entry(top_level_tree(&name)).or_default() +=
            owner_parameter_functions(&shipped(&code(file)));
    }
    assert_tree_limits(
        actual,
        &OWNER_PARAMETER_LIMITS,
        "owner-parameter-limits",
        "shipped functions taking `Owner` (OWNER_PARAMETER_LIMITS)",
    );
}

#[test]
fn root_call_site_count_only_shrinks() {
    let (root, files) = app_sources();
    let mut actual: BTreeMap<&'static str, usize> =
        ALL_TREES.iter().map(|&tree| (tree, 0usize)).collect();
    for file in &files {
        let name = file_name(&root, file);
        if name.ends_with("/tests.rs") || top_level_tree(&name) == "root" {
            continue;
        }
        *actual.entry(top_level_tree(&name)).or_default() += root_call_sites(&shipped(&code(file)));
    }
    assert_tree_limits(
        actual,
        &ROOT_CALL_SITE_LIMITS,
        "root-call-site-limits",
        "shipped `root::` call sites outside `root/` (ROOT_CALL_SITE_LIMITS)",
    );
}

#[test]
fn ui_parameter_counter_handles_refs_paths_generics_and_tests() {
    let source = "
        fn takes_value(ui: Ui) {}
        fn takes_ref(ui: &Ui, other: usize) {}
        fn takes_crate_path<T: Fn(Ui)>(ui: crate::Ui, cb: T) {}
        fn takes_sub_handle(screens: ScreensUi) {}
        fn takes_fn_ptr(cb: fn(Ui)) {}
        #[cfg(test)]
        mod tests {
            fn test_helper(ui: Ui) {}
        }
    ";
    assert_eq!(ui_parameter_functions(&shipped(source)), 3);
}
