//! Source measurements emitted as data by the architecture test binary.

use std::collections::{BTreeMap, BTreeSet};

use syn::visit::{self, Visit};
use syn::{Expr, FnArg, Item, Member, Pat, Type, UseTree};

use super::scan::Scan;
use super::source::{Imports, Source, binding, path_parts, test_only, type_argument, type_name};

/// M3 counts reference files per screen and each overlay use outside its
/// definition. Reference-only module declarations do not create uses.
pub(super) fn screen_rows(scan: &Scan<'_>) -> Vec<String> {
    let mut references = BTreeMap::<(String, String), usize>::new();
    for (source, functions) in scan.sources.iter().zip(&scan.functions) {
        let module = source.module();
        let mut imports = ScreenImports::default();
        imports.visit_file(&source.syntax);
        let screens = imports.screens.into_iter().chain(
            functions
                .iter()
                .flat_map(|function| function.observations.screen_refs.iter().cloned()),
        );
        for screen in screens {
            if module != screen && !module.starts_with(&format!("{screen}::")) {
                references.insert((screen, source.file.clone()), 1);
            }
        }
        if source.file != "kit/overlay.rs" {
            for function in functions {
                for (variant, count) in &function.observations.overlay_refs {
                    *references
                        .entry((format!("Overlay::{variant}"), source.file.clone()))
                        .or_default() += count;
                }
            }
        }
    }
    references
        .into_iter()
        .map(|((screen, file), count)| format!("{screen}\t{file}\t{count}"))
        .collect()
}

#[derive(Default)]
struct ScreenImports {
    screens: BTreeSet<String>,
}

impl ScreenImports {
    fn names(&mut self, tree: &UseTree, mut parents: Vec<String>) {
        match tree {
            UseTree::Path(path) => {
                parents.push(path.ident.to_string());
                self.names(&path.tree, parents);
            }
            UseTree::Group(group) => {
                for branch in &group.items {
                    self.names(branch, parents.clone());
                }
            }
            UseTree::Rename(rename) => {
                parents.push(rename.ident.to_string());
                self.screen(&parents);
            }
            UseTree::Name(name) => {
                parents.push(name.ident.to_string());
                self.screen(&parents);
            }
            UseTree::Glob(_) => self.screen(&parents),
        }
    }

    fn screen(&mut self, path: &[String]) {
        let path = path.strip_prefix(&["crate".to_owned()]).unwrap_or(path);
        if let [tree, screen, ..] = path
            && matches!(tree.as_str(), "screens" | "library_ui")
            && screen != "self"
        {
            self.screens.insert(format!("{tree}::{screen}"));
        }
    }
}

impl<'ast> Visit<'ast> for ScreenImports {
    fn visit_item_use(&mut self, import: &'ast syn::ItemUse) {
        self.names(&import.tree, Vec::new());
    }

    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        if !test_only(&module.attrs) {
            visit::visit_item_mod(self, module);
        }
    }
}

/// M4 lists each feature port method once, independently of its call count.
pub(super) fn port_rows(sources: &[Source]) -> Vec<String> {
    sources
        .iter()
        .filter(|source| source.file.starts_with("stores/") && source.file != "stores/ports.rs")
        .flat_map(|source| {
            source
                .syntax
                .items
                .iter()
                .filter_map(|item| {
                    let Item::Trait(port) = item else { return None };
                    port.ident.to_string().ends_with("Port").then_some(port)
                })
                .flat_map(|port| {
                    port.items.iter().filter_map(|item| {
                        let syn::TraitItem::Fn(method) = item else {
                            return None;
                        };
                        Some(format!("{}\t{}", source.owner, method.sig.ident))
                    })
                })
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// M4 counts state fields accessed by `Runtime` methods and functions taking
/// a typed runtime receiver. Owners come from the field's declared type.
pub(super) fn runtime_rows(sources: &[Source]) -> Vec<String> {
    let mut fields = BTreeMap::new();
    for source in sources {
        let imports = Imports::from_items(&source.syntax.items);
        for item in &source.syntax.items {
            if let Item::Struct(runtime) = item
                && runtime.ident == "Runtime"
            {
                fields.extend(runtime.fields.iter().filter_map(|field| {
                    let name = field.ident.as_ref()?.to_string();
                    let owner = state_module(&field.ty, &imports)?;
                    Some((name, owner))
                }));
            }
        }
    }
    let mut rows = BTreeMap::new();
    for source in sources {
        let module = runtime_module(source);
        for item in &source.syntax.items {
            match item {
                Item::Impl(item)
                    if !test_only(&item.attrs)
                        && type_name(&item.self_ty).as_deref() == Some("Runtime") =>
                {
                    for item in &item.items {
                        if let syn::ImplItem::Fn(function) = item
                            && !test_only(&function.attrs)
                        {
                            let mut scan = runtime_accesses(&function.sig, &fields);
                            scan.visit_block(&function.block);
                            record_runtime(
                                &mut rows,
                                &fields,
                                &module,
                                &source.file,
                                &function.sig.ident.to_string(),
                                scan.accesses,
                            );
                        }
                    }
                }
                Item::Fn(function) if !test_only(&function.attrs) => {
                    let mut scan = runtime_accesses(&function.sig, &fields);
                    scan.visit_block(&function.block);
                    record_runtime(
                        &mut rows,
                        &fields,
                        &module,
                        &source.file,
                        &function.sig.ident.to_string(),
                        scan.accesses,
                    );
                }
                _ => {}
            }
        }
    }
    rows.into_iter()
        .map(|((consumer, owner, field, site), count)| {
            format!("{consumer}\t{owner}\t{field}\t{site}\t{count}")
        })
        .collect()
}

fn state_module(ty: &Type, imports: &Imports) -> Option<String> {
    if let Some(inner) = type_argument(ty)
        && let Some(module) = state_module(inner, imports)
    {
        return Some(module);
    }
    let Type::Path(path) = ty else { return None };
    let parts = imports.resolve(&path.path, "lib");
    if let [module, _, ..] = parts.as_slice() {
        Some(module.clone())
    } else {
        None
    }
}

fn runtime_module(source: &Source) -> String {
    source
        .module()
        .split("::")
        .next()
        .unwrap_or_default()
        .to_owned()
}

fn runtime_accesses<'a>(
    sig: &syn::Signature,
    fields: &'a BTreeMap<String, String>,
) -> RuntimeAccesses<'a> {
    let names = sig
        .inputs
        .iter()
        .filter_map(|argument| match argument {
            FnArg::Receiver(_) => Some("self".to_owned()),
            FnArg::Typed(typed) if type_name(&typed.ty).as_deref() == Some("Runtime") => {
                binding(&typed.pat)
            }
            _ => None,
        })
        .map(|name| (name, true))
        .collect();
    RuntimeAccesses {
        bindings: vec![names],
        fields,
        accesses: BTreeMap::new(),
    }
}

type RuntimeSite = (String, String, String, String);

fn record_runtime(
    rows: &mut BTreeMap<RuntimeSite, usize>,
    fields: &BTreeMap<String, String>,
    consumer: &str,
    file: &str,
    function: &str,
    accesses: BTreeMap<String, usize>,
) {
    for (field, count) in accesses {
        let owner = &fields[&field];
        if owner != consumer {
            *rows
                .entry((
                    consumer.to_owned(),
                    owner.clone(),
                    field,
                    format!("{file}::{function}"),
                ))
                .or_default() += count;
        }
    }
}

struct RuntimeAccesses<'a> {
    bindings: Vec<BTreeMap<String, bool>>,
    fields: &'a BTreeMap<String, String>,
    accesses: BTreeMap<String, usize>,
}

impl RuntimeAccesses<'_> {
    fn is_runtime(&self, expression: &Expr) -> bool {
        match expression {
            Expr::Path(path) if path.path.segments.len() == 1 => {
                let name = path.path.segments[0].ident.to_string();
                self.bindings
                    .iter()
                    .rev()
                    .find_map(|scope| scope.get(&name))
                    .copied()
                    .unwrap_or(false)
            }
            Expr::Reference(reference) => self.is_runtime(&reference.expr),
            Expr::Paren(paren) => self.is_runtime(&paren.expr),
            _ => false,
        }
    }
}

impl<'ast> Visit<'ast> for RuntimeAccesses<'_> {
    fn visit_block(&mut self, block: &'ast syn::Block) {
        self.bindings.push(BTreeMap::new());
        visit::visit_block(self, block);
        self.bindings.pop();
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        visit::visit_local(self, local);
        if let Some(name) = binding(&local.pat) {
            let runtime = matches!(&local.pat, Pat::Type(typed) if type_name(&typed.ty).as_deref() == Some("Runtime"))
                || local
                    .init
                    .as_ref()
                    .is_some_and(|init| self.is_runtime(&init.expr));
            self.bindings
                .last_mut()
                .expect("runtime binding scope")
                .insert(name, runtime);
        }
    }

    fn visit_expr_field(&mut self, field: &'ast syn::ExprField) {
        if self.is_runtime(&field.base)
            && let Member::Named(member) = &field.member
        {
            let name = member.to_string();
            if self.fields.contains_key(&name) {
                *self.accesses.entry(name).or_default() += 1;
            }
        }
        visit::visit_expr_field(self, field);
    }
}

/// M5 reports source sites by kind in the composition and root modules.
pub(super) fn wiring_rows(scan: &Scan<'_>) -> Vec<String> {
    let mut rows = Vec::new();
    for (source, functions) in scan.sources.iter().zip(&scan.functions) {
        if !(source.file.starts_with("root/") || source.file == "shell/app.rs") {
            continue;
        }
        for function in functions {
            let observed = &function.observations;
            for (category, count) in [
                ("callback", observed.callbacks),
                ("effect", observed.effects),
                ("registration", observed.registrations),
            ] {
                if count > 0 {
                    rows.push(format!(
                        "{category}\t{}\t{}\t{count}",
                        source.file, function.name
                    ));
                }
            }
        }
    }
    rows.sort_unstable();
    rows
}

/// M6 tracks tests by tier, leaving OS-specific timing to the host job.
pub(super) fn test_rows(app: &[Source], tests: &[Source]) -> Vec<String> {
    let mut rows = BTreeSet::new();
    for source in app.iter().chain(tests) {
        let mut all = TestNames::default();
        all.visit_file(&source.syntax);
        for (name, identifiers) in &all.tests {
            let mut identifiers = identifiers.clone();
            let mut active = BTreeSet::new();
            let mut pending = Vec::from_iter(identifiers.iter().cloned());
            while let Some(helper) = pending.pop() {
                if !active.insert(helper.clone()) {
                    continue;
                }
                if let Some(words) = all.helpers.get(&helper) {
                    for word in words {
                        if identifiers.insert(word.clone()) {
                            pending.push(word.clone());
                        }
                    }
                }
            }
            let tier = match source.file.as_str() {
                file if file.starts_with("root/") => Some("workflow"),
                file if file.starts_with("stores/")
                    && (identifiers.iter().any(|word| word.starts_with("Fake"))
                        || all.has_fake) =>
                {
                    Some("fake-store")
                }
                file if file.starts_with("tests/app/")
                    && !file.starts_with("tests/app/architecture") =>
                {
                    if identifiers
                        .iter()
                        .any(|word| word == "mount_page_state" || word == "PageState")
                    {
                        Some("page")
                    } else if identifiers
                        .iter()
                        .any(|word| word == "isolated" || word == "Headless" || word == "Fixture")
                    {
                        Some("scenario")
                    } else {
                        None
                    }
                }
                _ => None,
            };
            if let Some(tier) = tier {
                rows.insert(format!("{tier}\t{}\t{name}", source.file));
            }
        }
    }
    rows.into_iter().collect()
}

#[derive(Default)]
struct TestNames {
    module: Vec<String>,
    tests: Vec<(String, BTreeSet<String>)>,
    helpers: BTreeMap<String, BTreeSet<String>>,
    has_fake: bool,
}

impl<'ast> Visit<'ast> for TestNames {
    fn visit_item_mod(&mut self, module: &'ast syn::ItemMod) {
        self.module.push(module.ident.to_string());
        visit::visit_item_mod(self, module);
        self.module.pop();
    }

    fn visit_item_struct(&mut self, item: &'ast syn::ItemStruct) {
        self.has_fake |= item.ident.to_string().starts_with("Fake");
    }

    fn visit_item_fn(&mut self, function: &'ast syn::ItemFn) {
        let mut identifiers = Identifiers::default();
        identifiers.visit_block(&function.block);
        if function
            .attrs
            .iter()
            .any(|attr| attr.path().is_ident("test"))
        {
            let name = self
                .module
                .iter()
                .cloned()
                .chain([function.sig.ident.to_string()])
                .collect::<Vec<_>>()
                .join("::");
            self.tests.push((name, identifiers.0));
        } else {
            self.helpers
                .entry(function.sig.ident.to_string())
                .or_default()
                .extend(identifiers.0);
        }
    }
}

#[derive(Default)]
struct Identifiers(BTreeSet<String>);

impl<'ast> Visit<'ast> for Identifiers {
    fn visit_path(&mut self, path: &'ast syn::Path) {
        self.0.extend(path_parts(path));
        visit::visit_path(self, path);
    }
}

/// The fallback kind is evidence from the exact guard shape. The separate
/// window sharing inventory describes why it is present.
pub(super) fn absent_rows(scan: &Scan<'_>) -> Vec<String> {
    scan.sources
        .iter()
        .zip(&scan.functions)
        .flat_map(|(source, functions)| {
            functions.iter().flat_map(|function| {
                function
                    .observations
                    .absent
                    .iter()
                    .enumerate()
                    .map(|(index, (store, fallback))| {
                        format!(
                            "{store}\t{}\t{}#{}\t{fallback}",
                            source.file,
                            function.name,
                            index + 1
                        )
                    })
            })
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}
