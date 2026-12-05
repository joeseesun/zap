//! Round two crossing records, source measurements and scanner fixtures.

#[cfg(test)]
mod fixtures;
mod measure;
mod model;
mod report;
mod scan;
mod source;
mod walk;

pub(super) use report::write_report;

#[test]
fn round_two_inventory_is_reported_without_a_checked_in_baseline() {
    use std::path::Path;

    let app_crate = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = app_crate.join("../..");
    let round_one = app_crate.join("tests/app/architecture-data");
    let output = tempfile::tempdir().unwrap();
    write_report(&root, &round_one, output.path()).unwrap();
    let records = std::fs::read_to_string(output.path().join("crossings.tsv")).unwrap();
    assert!(!records.is_empty());
}
