//! End-to-end verification of the boundary delay switch across `isolated!`
//! child processes, covering hit logging on passing runs, operation+phase
//! selection before occurrence counting, and separate source-preparation hits
//! for local return after casting, second-tile opening, and iPad reauthorization.

use std::path::Path;
use std::process::Command;

fn run_child_scenario(
    scenario: &str,
    log_path: &Path,
    extra_env: &[(&str, &str)],
) -> Vec<serde_json::Value> {
    let exe = std::env::current_exe().expect("current test executable");
    let mut cmd = Command::new(exe);
    cmd.args([scenario, "--exact", "--nocapture", "--test-threads=1"])
        .env_remove(crate::isolated::CHILD)
        .env_remove("NEXTEST")
        .env_remove("NEXTEST_EXECUTION_MODE")
        .env_remove("NEXTEST_TEST_NAME")
        .env_remove(iptv_runtime::boundary_delay::SCENARIO_ENV)
        .env_remove(iptv_runtime::boundary_delay::DELAY_MS_ENV)
        .env_remove(iptv_runtime::boundary_delay::SPEC_ENV)
        .env_remove(iptv_runtime::boundary_delay::SCENARIO_SELECTOR_ENV)
        .env_remove(iptv_runtime::boundary_delay::OPERATION_SELECTOR_ENV)
        .env_remove(iptv_runtime::boundary_delay::PHASE_SELECTOR_ENV)
        .env_remove(iptv_runtime::boundary_delay::SURFACE_SELECTOR_ENV)
        .env_remove(iptv_runtime::boundary_delay::OCCURRENCE_SELECTOR_ENV)
        .env(iptv_runtime::boundary_delay::LOG_ENV, log_path);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let output = cmd.output().expect("spawn child scenario");
    assert!(
        output.status.success(),
        "child scenario {scenario} failed ({}):\nstdout:\n{}\nstderr:\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    let raw = std::fs::read_to_string(log_path).unwrap_or_else(|e| {
        panic!(
            "expected boundary delay log at {} for {scenario}: {e}",
            log_path.display()
        )
    });
    raw.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str(line).expect("valid JSONL hit record"))
        .collect()
}

#[test]
fn records_separate_source_preparation_hit_for_cast_return() {
    let dir = tempfile::tempdir().unwrap();
    let log_file = dir.path().join("cast_return.jsonl");
    let scenario = "casting::picking_the_selected_named_receiver_returns_playback_to_this_device";
    let records = run_child_scenario(
        scenario,
        &log_file,
        &[
            (iptv_runtime::boundary_delay::DELAY_MS_ENV, "25"),
            (
                iptv_runtime::boundary_delay::OPERATION_SELECTOR_ENV,
                "source_preparation",
            ),
            (
                iptv_runtime::boundary_delay::PHASE_SELECTOR_ENV,
                "cast_return",
            ),
            (iptv_runtime::boundary_delay::SURFACE_SELECTOR_ENV, "0"),
            (iptv_runtime::boundary_delay::OCCURRENCE_SELECTOR_ENV, "1"),
        ],
    );
    assert_eq!(records.len(), 1, "expected exactly 1 hit: {records:?}");
    assert_eq!(records[0]["scenario"], scenario);
    assert_eq!(records[0]["operation"], "source_preparation");
    assert_eq!(records[0]["phase"], "cast_return");
    assert_eq!(records[0]["surface"], 0);
    assert_eq!(records[0]["occurrence"], 1);
    assert_eq!(records[0]["delay_ms"], 25);
    assert_eq!(records[0]["outcome"], "completed");
}

#[test]
fn records_separate_source_preparation_hit_for_second_tile_opening() {
    let dir = tempfile::tempdir().unwrap();
    let log_file = dir.path().join("second_tile.jsonl");
    let scenario = "casting::multiview_adds_a_second_tile_at_the_default_streams_at_once";
    let records = run_child_scenario(
        scenario,
        &log_file,
        &[
            (iptv_runtime::boundary_delay::DELAY_MS_ENV, "25"),
            (
                iptv_runtime::boundary_delay::OPERATION_SELECTOR_ENV,
                "source_preparation",
            ),
            (
                iptv_runtime::boundary_delay::PHASE_SELECTOR_ENV,
                "multiview_tile",
            ),
            (iptv_runtime::boundary_delay::SURFACE_SELECTOR_ENV, "1"),
            (iptv_runtime::boundary_delay::OCCURRENCE_SELECTOR_ENV, "1"),
        ],
    );
    assert_eq!(records.len(), 1, "expected exactly 1 hit: {records:?}");
    assert_eq!(records[0]["scenario"], scenario);
    assert_eq!(records[0]["operation"], "source_preparation");
    assert_eq!(records[0]["phase"], "multiview_tile");
    assert_eq!(records[0]["surface"], 1);
    assert_eq!(records[0]["occurrence"], 1);
    assert_eq!(records[0]["delay_ms"], 25);
    assert_eq!(records[0]["outcome"], "completed");
}

#[test]
fn records_separate_source_preparation_hit_for_ipad_reauthorization() {
    let dir = tempfile::tempdir().unwrap();
    let log_file = dir.path().join("ipad_reauth.jsonl");
    let scenario = "ipad_windows::ipad_another_app_beside_changes_nothing_and_a_reauthorized_return_reopens_once";
    let records = run_child_scenario(
        scenario,
        &log_file,
        &[
            (iptv_runtime::boundary_delay::DELAY_MS_ENV, "25"),
            (
                iptv_runtime::boundary_delay::OPERATION_SELECTOR_ENV,
                "source_preparation",
            ),
            (
                iptv_runtime::boundary_delay::PHASE_SELECTOR_ENV,
                "reauthorize",
            ),
            (iptv_runtime::boundary_delay::SURFACE_SELECTOR_ENV, "0"),
            (iptv_runtime::boundary_delay::OCCURRENCE_SELECTOR_ENV, "1"),
        ],
    );
    assert_eq!(records.len(), 1, "expected exactly 1 hit: {records:?}");
    assert_eq!(records[0]["scenario"], scenario);
    assert_eq!(records[0]["operation"], "source_preparation");
    assert_eq!(records[0]["phase"], "reauthorize");
    assert_eq!(records[0]["surface"], 0);
    assert_eq!(records[0]["occurrence"], 1);
    assert_eq!(records[0]["delay_ms"], 25);
    assert_eq!(records[0]["outcome"], "completed");
}

#[test]
fn targets_native_cast_load_without_counting_earlier_phases() {
    let dir = tempfile::tempdir().unwrap();
    let log_file = dir.path().join("native_load.jsonl");
    let scenario =
        "casting::native_airplay_remote_controls_and_play_here_share_the_one_stream_handoff";
    let records = run_child_scenario(
        scenario,
        &log_file,
        &[
            (iptv_runtime::boundary_delay::DELAY_MS_ENV, "25"),
            (iptv_runtime::boundary_delay::OPERATION_SELECTOR_ENV, "cast"),
            (
                iptv_runtime::boundary_delay::PHASE_SELECTOR_ENV,
                "native.load",
            ),
            (iptv_runtime::boundary_delay::OCCURRENCE_SELECTOR_ENV, "1"),
        ],
    );
    assert_eq!(records.len(), 1, "expected exactly 1 hit: {records:?}");
    assert_eq!(records[0]["scenario"], scenario);
    assert_eq!(records[0]["operation"], "cast");
    assert_eq!(records[0]["phase"], "native.load");
    assert_eq!(records[0]["occurrence"], 1);
    assert_eq!(records[0]["delay_ms"], 25);
    assert_eq!(records[0]["outcome"], "completed");
}
