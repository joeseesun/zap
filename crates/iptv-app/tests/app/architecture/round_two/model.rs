//! Identities and evidence shared by the round two source scanner.

use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) struct Operation {
    pub owner: String,
    pub symbol: String,
}

impl Operation {
    pub fn new(owner: impl Into<String>, symbol: impl Into<String>) -> Self {
        Self {
            owner: owner.into(),
            symbol: symbol.into(),
        }
    }
}

/// Earlier routes win when two observations identify the same crossing.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Route {
    Callback,
    ReturnValue,
    ClosureBody,
    EnumVariant,
    Argument,
    Effect,
    Trigger,
    Fact,
    Workflow,
    Method,
}

impl Route {
    pub fn name(self) -> &'static str {
        match self {
            Self::Callback => "callback",
            Self::ReturnValue => "return-value",
            Self::ClosureBody => "closure-body",
            Self::EnumVariant => "enum-variant",
            Self::Argument => "argument",
            Self::Effect => "effect",
            Self::Trigger => "trigger",
            Self::Fact => "fact",
            Self::Workflow => "workflow",
            Self::Method => "method",
        }
    }
}

struct Evidence {
    route: Route,
    owner_labels: BTreeSet<String>,
}

#[derive(Default)]
pub(super) struct Crossings {
    records: BTreeMap<(String, Operation), Evidence>,
    returns: BTreeSet<String>,
}

impl Crossings {
    pub fn contains(&self, consumer: &str, operation: &Operation) -> bool {
        self.records
            .contains_key(&(consumer.to_owned(), operation.clone()))
    }

    pub fn add(&mut self, consumer: &str, operation: Operation, route: Route) {
        self.record(consumer, operation, route, None);
    }

    pub fn record(
        &mut self,
        consumer: &str,
        operation: Operation,
        route: Route,
        manual_label: Option<&str>,
    ) {
        if consumer == operation.owner {
            return;
        }
        let evidence = self
            .records
            .entry((consumer.to_owned(), operation))
            .or_insert_with(|| Evidence {
                route,
                owner_labels: BTreeSet::new(),
            });
        evidence.route = evidence.route.min(route);
        if let Some(label) = manual_label {
            evidence.owner_labels.insert(label.to_owned());
        }
    }

    pub fn record_return(&mut self, consumer: &str, operation: &Operation, hook: &str, slot: &str) {
        self.returns.insert(format!(
            "{consumer}\t{hook}\t{slot}\t{}\t{}",
            operation.owner, operation.symbol
        ));
    }

    pub fn return_rows(&self) -> Vec<String> {
        self.returns.iter().cloned().collect()
    }

    pub fn owner_evidence_rows(&self) -> Vec<String> {
        self.records
            .iter()
            .flat_map(|((consumer, operation), evidence)| {
                evidence.owner_labels.iter().map(move |label| {
                    format!(
                        "{consumer}\t{}\t{}\t{label}",
                        operation.owner, operation.symbol,
                    )
                })
            })
            .collect()
    }

    pub fn rows(&self) -> Vec<String> {
        self.records
            .iter()
            .map(|((consumer, operation), evidence)| {
                format!(
                    "{consumer}\t{}\t{}\t{}",
                    operation.owner,
                    operation.symbol,
                    evidence.route.name()
                )
            })
            .collect()
    }
}
