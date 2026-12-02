#!/usr/bin/env python3
"""Exercise the real smoke wait against synthetic ActivityManager observations."""
import json
import importlib.util
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

ROOT = Path(__file__).resolve().parents[2]
SOURCE = (ROOT / "tools/ci/android-smoke.sh").read_text()
STOP_EVENTS = re.search(r"(?ms)^stop_events\(\) \{\n.*?^\}", SOURCE)
WAIT = re.search(r"(?ms)^wait_stopped\(\) \{\n.*?^\}", SOURCE)
BACKGROUND = re.search(r'(?ms)^step "background and resume"\n(.*?)^echo "  ok: activity stopped"', SOURCE)
FAILURE = re.search(r"(?ms)^stall_wait=.*?^fail\(\) \{\n.*?^\}", SOURCE)
if STOP_EVENTS is None or WAIT is None or BACKGROUND is None or FAILURE is None:
    raise RuntimeError("Android smoke must expose its stopped-state wait and background journey")

MOCK = '''import json, os, pathlib, sys
root = pathlib.Path(os.environ["LIFECYCLE_CASE"])
# Diagnostic snapshots write directly to a named file. Event polls and dumpsys
# confirmations are captured through pipes by stop_events/wait_stopped.
snapshot = next((path for path in root.glob("activities-*.log")
                 if os.path.samestat(path.stat(), os.fstat(sys.stdout.fileno()))), None)
if snapshot is not None:
    calls = root / "snapshots.json"
    history = json.loads(calls.read_text()) if calls.exists() else []
    history.append({"file": snapshot.name, "args": sys.argv[1:]})
    calls.write_text(json.dumps(history))
    print("mState=RESUMED")
    raise SystemExit(0)
if sys.argv[1:3] == ["logcat", "-b"]:
    calls = root / "event_calls.json"
    history = json.loads(calls.read_text()) if calls.exists() else []
    responses = json.loads((root / "event_responses.json").read_text())
    response = responses[min(len(history), len(responses) - 1)]
    history.append(sys.argv[1:])
    calls.write_text(json.dumps(history))
    print(response["text"])
    raise SystemExit(response.get("code", 0))
calls = root / "calls.json"
history = json.loads(calls.read_text()) if calls.exists() else []
responses = json.loads((root / "responses.json").read_text())
response = responses[min(len(history), len(responses) - 1)]
history.append(sys.argv[1:])
calls.write_text(json.dumps(history))
print(response["text"])
raise SystemExit(response.get("code", 0))
'''


UI_SPEC = importlib.util.spec_from_file_location("android_ui_snapshot", ROOT / "tools/ci/android/ui-snapshot.py")
UI = importlib.util.module_from_spec(UI_SPEC)
UI_SPEC.loader.exec_module(UI)


class FavoritesAccessibility(unittest.TestCase):
    def tree(self, *nodes):
        root = ET.Element("hierarchy")
        for attributes in nodes:
            ET.SubElement(root, "node", attributes)
        return root

    def test_counts_accept_native_text_and_labels_without_double_counting(self):
        tree = self.tree({"text": "Favorites · Generated group · 2 of 3"},
                         {"content-desc": "Favorites · Generated group · 2 of 3"})
        self.assertEqual(UI.favorites_count(tree), (2, 3))
        self.assertEqual(UI.favorites_count(self.tree({"text": "Favorites · Generated · 0 of 3"})), (0, 3))

    def test_missing_conflicting_or_invalid_counts_fail_closed(self):
        for tree in (self.tree(),
                     self.tree({"text": "Favorites · Generated · 4 of 3"}),
                     self.tree({"text": "Favorites · Generated · 1 of 3"},
                               {"text": "Favorites · Other generated · 0 of 2"})):
            with self.assertRaises(ValueError):
                UI.favorites_count(tree)

    def test_menu_navigation_observes_actual_selected_item(self):
        tree = self.tree({"content-desc": "Manage favorites…", "selected": "false"},
                         {"content-desc": "Generated action", "selected": "true"})
        self.assertFalse(UI.selected(tree, "Manage favorites…"))
        tree[0].set("selected", "true")
        tree[1].set("selected", "false")
        self.assertTrue(UI.selected(tree, "Manage favorites…"))

    def test_context_absence_observes_text_and_labels_and_requires_a_snapshot(self):
        self.assertFalse(UI.absent(self.tree(), "More options"))
        self.assertFalse(UI.absent(self.tree({"text": "More options"}), "More options"))
        self.assertFalse(UI.absent(self.tree({"content-desc": "Channel options…"}), "Channel options…"))
        self.assertTrue(UI.absent(self.tree({"text": "Generated guide channel"}), "More options"))

    def test_selection_and_editor_observations_fail_closed_until_ready(self):
        for tree in (self.tree(), self.tree({"selected": "true", "content-desc": "Generated one"},
                                          {"selected": "true", "content-desc": "Generated two"})):
            with self.assertRaises(ValueError):
                UI.selected_label(tree)
        self.assertEqual(UI.selected_label(self.tree({"selected": "true", "content-desc": "Search"})), "Search")
        self.assertFalse(UI.editor_closed(self.tree()))
        self.assertFalse(UI.editor_closed(self.tree({"text": "Favorites · Generated · 0 of 3"})))
        self.assertFalse(UI.editor_closed(self.tree({"text": UI.CONFIRMATION})))
        self.assertTrue(UI.editor_closed(self.tree({"text": "Generated guide channel"})))

    def test_touch_uses_enabled_button_bounds_not_its_child_text(self):
        tree = self.tree({"content-desc": "Cancel", "clickable": "true", "enabled": "true", "bounds": "[40,80][240,180]"},
                         {"text": "Cancel", "clickable": "false", "enabled": "true", "bounds": "[80,100][160,160]"})
        self.assertEqual(UI.button_center(tree, "Cancel"), (140, 130))

    def test_ambiguous_disabled_or_invalid_touch_targets_fail_closed(self):
        button = {"content-desc": "Remove all", "clickable": "true", "enabled": "true", "bounds": "[10,20][110,120]"}
        for tree in (self.tree(), self.tree(button, dict(button, bounds="[10,140][110,240]")),
                     self.tree(dict(button, enabled="false")),
                     self.tree(dict(button, bounds="[-10,20][0,120]")),
                     self.tree(dict(button, bounds="[10,20][10,120]"))):
            with self.assertRaises(ValueError):
                UI.button_center(tree, "Remove all")

    def test_covered_toolbar_touch_keeps_its_pre_modal_measured_point(self):
        before = self.tree({"content-desc": "Add all", "clickable": "true", "enabled": "true", "bounds": "[40,30][240,90]"})
        modal = self.tree({"text": UI.CONFIRMATION},
                          {"content-desc": "Cancel", "clickable": "true", "bounds": "[40,140][240,200]"},
                          {"content-desc": "Remove all", "clickable": "true", "bounds": "[40,220][240,280]"})
        self.assertEqual(UI.covered_button_center(before, modal, "Add all"), (140, 60))
        for invalid in (self.tree(), self.tree({"text": UI.CONFIRMATION},
                        {"content-desc": "Cancel", "clickable": "true", "bounds": "[40,30][240,90]"})):
            with self.assertRaises(ValueError):
                UI.covered_button_center(before, invalid, "Add all")

    def test_confirmation_is_distinct_from_toolbar_remove_all(self):
        self.assertFalse(UI.confirmation_open(self.tree({"content-desc": "Remove all"})))
        self.assertTrue(UI.confirmation_open(self.tree({"text": UI.CONFIRMATION})))


class FavoritesObservationWait(unittest.TestCase):
    def run_menu_pick(self, observations, wanted):
        with tempfile.TemporaryDirectory(prefix="patina-menu-pick-") as temporary:
            root = Path(temporary)
            for index, label in enumerate(observations, 1):
                tree = ET.Element("hierarchy")
                ET.SubElement(tree, "node", {"selected": "true", "content-desc": label})
                ET.ElementTree(tree).write(root / f"{index}.xml")
            functions = "\n".join(re.search(rf"(?ms)^{name}\(\) \{{\n.*?^\}}", SOURCE)[0]
                                  for name in ("ui_wait", "ui_selected_changed", "ui_pick_menu_item"))
            script = r'''
ui_probe=$UI_PROBE
ui_xml=$UI_CASE/current.xml
samples=0
python3() { "$UI_PYTHON" "$@"; }
ui_dump() {
  samples=$((samples + 1))
  observed=$samples
  [ "$observed" -le "$UI_OBSERVATIONS" ] || observed=$UI_OBSERVATIONS
  cp "$UI_CASE/$observed.xml" "$ui_xml"
}
keys() { printf '%s\n' "$*" >> "$UI_CASE/keys.txt"; }
pause() { :; }
fail() { echo "$* samples=$samples" >&2; exit 1; }
cp "$UI_CASE/1.xml" "$ui_xml"
''' + functions + '\nui_pick_menu_item "$UI_WANTED"\n'
            result = subprocess.run(["bash", "-c", script], capture_output=True, text=True,
                                    env=dict(os.environ, UI_CASE=str(root), UI_PYTHON=sys.executable,
                                             UI_PROBE=str(ROOT / "tools/ci/android/ui-snapshot.py"),
                                             UI_OBSERVATIONS=str(len(observations)), UI_WANTED=wanted), timeout=15)
            return result, (root / "keys.txt").read_text().splitlines()

    def test_compact_more_waits_for_a_changed_selection_before_selecting(self):
        result, actions = self.run_menu_pick(["Add to favorites", "Add to favorites", "More options"], "More options")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(actions, ["KEYCODE_DPAD_DOWN", "KEYCODE_DPAD_CENTER"])

    def test_advanced_menu_walk_uses_actual_labels_and_selects_once(self):
        result, actions = self.run_menu_pick(["Search", "Generated action", "Manage favorites…"], "Manage favorites…")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(actions, ["KEYCODE_DPAD_DOWN", "KEYCODE_DPAD_DOWN", "KEYCODE_DPAD_CENTER"])

    def test_stuck_compact_menu_does_not_replay_down_or_select(self):
        result, actions = self.run_menu_pick(["Add to favorites"], "More options")
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("samples=6", result.stderr)
        self.assertEqual(actions, ["KEYCODE_DPAD_DOWN"])

    def run_menu_wait(self, observations):
        with tempfile.TemporaryDirectory(prefix="patina-ui-wait-") as temporary:
            root = Path(temporary)
            for index, label in enumerate(observations, 1):
                tree = ET.Element("hierarchy")
                ET.SubElement(tree, "node", {"selected": "true", "content-desc": label})
                ET.ElementTree(tree).write(root / f"{index}.xml")
            wait = re.search(r"(?ms)^ui_wait\(\) \{\n.*?^\}", SOURCE)[0]
            selected = re.search(r"(?ms)^ui_selected_changed\(\) \{\n.*?^\}", SOURCE)[0]
            script = r'''
ui_probe=$UI_PROBE
ui_xml=$UI_CASE/current.xml
samples=0
actions=0
python3() { "$UI_PYTHON" "$@"; }
ui_dump() {
  samples=$((samples + 1))
  observed=$samples
  [ "$observed" -le "$UI_OBSERVATIONS" ] || observed=$UI_OBSERVATIONS
  cp "$UI_CASE/$observed.xml" "$ui_xml"
}
keys() { actions=$((actions + 1)); }
pause() { :; }
fail() { echo "$* samples=$samples actions=$actions" >&2; exit 1; }
''' + wait + "\n" + selected + r'''
keys KEYCODE_DPAD_DOWN
ui_wait "selection transition" ui_selected_changed Search
printf '%s %s %s' "$samples" "$actions" "$menu_selection"
'''
            return subprocess.run(["bash", "-c", script], capture_output=True, text=True,
                                  env=dict(os.environ, UI_CASE=str(root), UI_PYTHON=sys.executable,
                                           UI_PROBE=str(ROOT / "tools/ci/android/ui-snapshot.py"),
                                           UI_OBSERVATIONS=str(len(observations))), timeout=15)

    def test_stale_selection_is_observed_again_without_replaying_down(self):
        result = self.run_menu_wait(["Search", "Search", "Manage favorites…"])
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stdout, "3 1 Manage favorites…")

    def test_unchanged_selection_stops_after_bounded_observations(self):
        result = self.run_menu_wait(["Search"])
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("samples=6 actions=1", result.stderr)


@unittest.skipUnless(os.name == "posix" and shutil.which("bash"), "Android smoke uses a Unix host")
class FailureEvidence(unittest.TestCase):
    def run_fail(self, silent_probes, stall_wait):
        with tempfile.TemporaryDirectory(prefix="patina-failure-") as temporary:
            root = Path(temporary)
            script = '''
pkg=com.synthetic.patina
out=$FAILURE_CASE
phase="generated step"
adb() {
  printf '%s|%s\\n' "$phase" "$*" >> "$out/calls.txt"
  case "$*" in
    "shell cat /proc/uptime /proc/loadavg")
      # The probe runs in a command substitution, so count its calls on disk.
      [ "$(grep -c 'proc/uptime' "$out/calls.txt")" -gt "$SILENT_PROBES" ] || return 124
      echo "generated uptime" ;;
  esac
}
# Host tools are not under test.
top() { :; }
ps() { :; }
pgrep() { :; }
pause() { sleep 0.05; }
mark() { echo "$phase|mark" >> "$out/calls.txt"; }
''' + FAILURE[0] + '''
stall_wait=$STALL_WAIT
fail "generated failure"
'''
            result = subprocess.run(
                [shutil.which("bash"), "-euo", "pipefail", "-c", script], text=True,
                capture_output=True, check=False, timeout=30,
                env=dict(os.environ, FAILURE_CASE=str(root), SILENT_PROBES=str(silent_probes),
                         STALL_WAIT=str(stall_wait)),
            )
            calls = [line.split("|", 1) for line in (root / "calls.txt").read_text().splitlines()]
            return result, calls, (root / "host-at-failure.log").read_text()

    def test_recovered_guest_is_read_before_logcat_is_cleared_and_still_fails(self):
        result, calls, host = self.run_fail(silent_probes=2, stall_wait=60)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("FAIL: generated failure", result.stderr)
        self.assertIn("guest answering", result.stderr)
        self.assertEqual(host.count("no guest answer"), 2)
        self.assertIn("generated uptime", host)
        commands = [command for _, command in calls]
        # The host and the emulator console are read before waiting on the guest.
        self.assertLess(commands.index("emu avd status"),
                        commands.index("shell cat /proc/uptime /proc/loadavg"))
        logcat = next(i for i, command in enumerate(commands) if command.startswith("logcat -d -b main"))
        self.assertEqual(calls[logcat][0], "failure evidence")
        self.assertLess(logcat, commands.index("mark"))
        self.assertEqual(calls[commands.index("mark")][0], "failure diagnostics")

    def test_silent_guest_wait_is_bounded_and_skips_the_long_captures(self):
        result, calls, host = self.run_fail(silent_probes=100000, stall_wait=1)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn("guest silent", result.stderr)
        self.assertIn("after waiting, guest silent", host)
        self.assertNotIn("failure evidence", [phase for phase, _ in calls])
        # The short captures are still attempted.
        self.assertIn(["failure diagnostics", "exec-out screencap -p"], calls)
        self.assertIn(["failure diagnostics", "mark"], calls)


@unittest.skipUnless(os.name == "posix" and shutil.which("bash"), "Android smoke uses a Unix host")
class Lifecycle(unittest.TestCase):
    STOP_LINE = (
        "12-02 01:13:21.612  4253  4253 I wm_on_stop_called: "
        "[166947740,com.synthetic.host.TvActivity,STOP_ACTIVITY_ITEM,42]"
    )

    def run_wait(self, responses, event_responses=None, attempts=None, baseline=None,
                 background=False, act="com.synthetic.patina/com.synthetic.host.TvActivity"):
        if event_responses is None:
            event_responses = (
                [{"text": ""}, {"text": self.STOP_LINE}] if background
                else [{"text": self.STOP_LINE}]
            )
        with tempfile.TemporaryDirectory(prefix="patina-lifecycle-") as temporary:
            root = Path(temporary)
            (root / "responses.json").write_text(json.dumps(responses))
            (root / "event_responses.json").write_text(json.dumps(event_responses))
            (root / "adb.py").write_text(MOCK)
            script = f'''
pkg=com.synthetic.patina
act={act}
out=$LIFECYCLE_CASE
adb() {{ "$LIFECYCLE_PYTHON" "$LIFECYCLE_CASE/adb.py" "$@"; }}
pause() {{ :; }}
mark() {{ :; }}
keys() {{ :; }}
fail() {{ echo "$*" >&2; exit 1; }}
'''
            script += STOP_EVENTS[0] + "\n" + WAIT[0] + "\n"
            if background:
                script += BACKGROUND[1]
            else:
                args = []
                if attempts is not None:
                    args.append(str(attempts))
                elif baseline is not None:
                    args.append("40")
                if baseline is not None:
                    args.append(str(baseline))
                script += "wait_stopped" + (f" {' '.join(args)}" if args else "")
            result = subprocess.run(
                [shutil.which("bash"), "-euo", "pipefail", "-c", script], text=True,
                capture_output=True, check=False,
                env=dict(os.environ, LIFECYCLE_CASE=str(root), LIFECYCLE_PYTHON=sys.executable),
            )
            calls_file = root / "calls.json"
            calls = json.loads(calls_file.read_text()) if calls_file.exists() else []
            expected_call = ["shell", "dumpsys", "activity", "-p", "com.synthetic.patina", "activities"]
            for call in calls:
                self.assertEqual(call, expected_call)
            event_calls_file = root / "event_calls.json"
            event_calls = json.loads(event_calls_file.read_text()) if event_calls_file.exists() else []
            expected_event_call = ["logcat", "-b", "events", "-d", "-s", "wm_on_stop_called:I", "*:S"]
            for call in event_calls:
                self.assertEqual(call, expected_event_call)
            snapshots_file = root / "snapshots.json"
            snapshots = json.loads(snapshots_file.read_text()) if snapshots_file.exists() else []
            self.assertEqual(snapshots, [
                {"file": "activities-before-home.log", "args": expected_call},
            ] if background else [])
            if background:
                self.assertEqual((root / "activities-before-home.log").read_text(), "mState=RESUMED\n")
            diagnostic = root / "activities.log"
            return result, calls, event_calls, diagnostic.read_text() if diagnostic.exists() else None

    def test_one_successful_observation_is_not_rechecked(self):
        result, calls, event_calls, diagnostic = self.run_wait([
            {"text": "ActivityRecord{synthetic state=STOPPED}"},
            {"text": "mState=RESUMED"},
        ], background=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(calls), 1)
        self.assertEqual(len(event_calls), 2)
        self.assertIsNone(diagnostic)

    def test_supported_activity_dump_formats(self):
        for stopped in ("state=STOPPED", "  mState=STOPPED", "  mAppStopped=true"):
            with self.subTest(stopped=stopped):
                result, calls, event_calls, _ = self.run_wait([{"text": stopped}], attempts=20)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(len(calls), 1)
                self.assertEqual(len(event_calls), 1)

    def test_waits_for_new_stop_event_without_polling_dumpsys(self):
        other = (
            "12-02 01:10:00.967  1286  1286 I wm_on_stop_called: "
            "[203729880,com.google.android.apps.nexuslauncher.NexusLauncherActivity,STOP_ACTIVITY_ITEM,60]\n"
            "12-02 01:10:01.000  4253  4253 I wm_on_stop_called: "
            "[166947741,com.synthetic.host.TvActivityOther,STOP_ACTIVITY_ITEM,10]"
        )
        earlier = f"{other}\n{self.STOP_LINE}"
        second_stop = f"{earlier}\n{self.STOP_LINE}"
        result, calls, event_calls, diagnostic = self.run_wait(
            [{"text": "mState=STOPPED"}],
            event_responses=[
                {"text": earlier},     # baseline before KEYCODE_HOME
                {"text": earlier},     # poll 1: only earlier stop
                {"text": earlier},     # poll 2: still only earlier stop
                {"text": second_stop}, # poll 3: new stop observed
            ],
            background=True,
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(event_calls), 4)
        self.assertEqual(len(calls), 1)
        self.assertIsNone(diagnostic)

    def test_short_activity_class_name_resolves_against_package(self):
        short_stop = (
            "12-02 01:13:21.612  4253  4253 I wm_on_stop_called: "
            "[166947740,com.synthetic.patina.TvActivity,STOP_ACTIVITY_ITEM,42]"
        )
        result, calls, event_calls, _ = self.run_wait(
            [{"text": "mState=STOPPED"}],
            event_responses=[{"text": short_stop}],
            attempts=5,
            act="com.synthetic.patina/.TvActivity",
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(event_calls), 1)
        self.assertEqual(len(calls), 1)

    def test_unstopped_activity_fails_with_existing_poll_limits_and_diagnostics(self):
        for attempts, expected_events, background in ((20, 20, False), (None, 40, False), (None, 21, True)):
            with self.subTest(attempts=attempts, background=background):
                result, calls, event_calls, diagnostic = self.run_wait(
                    [{"text": "mState=RESUMED\nmAppStopped=false"}],
                    event_responses=[{"text": ""}],
                    attempts=attempts,
                    background=background,
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(len(event_calls), expected_events)
                self.assertEqual(len(calls), 1)
                self.assertIn("did not stop", result.stderr)
                self.assertIn("mState=RESUMED", diagnostic)

    def test_failed_event_logcat_fails_without_dumpsys(self):
        result, calls, event_calls, diagnostic = self.run_wait(
            [{"text": "mState=STOPPED"}],
            event_responses=[{"text": self.STOP_LINE, "code": 7}],
            attempts=20,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(len(event_calls), 1)
        self.assertEqual(len(calls), 0)
        self.assertIn("cannot inspect activity shutdown events", result.stderr)
        self.assertIsNone(diagnostic)

    def test_failed_adb_output_cannot_acknowledge_shutdown(self):
        result, calls, event_calls, diagnostic = self.run_wait(
            [{"text": "mState=STOPPED", "code": 7}],
            attempts=20,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(len(event_calls), 1)
        self.assertEqual(len(calls), 1)
        self.assertIn("cannot inspect", result.stderr)
        self.assertIn("mState=STOPPED", diagnostic)

    def test_similar_field_values_do_not_acknowledge_shutdown(self):
        result, calls, _, diagnostic = self.run_wait(
            [{"text": "mState=STOPPED_LATER\nmAppStopped=trueSoon"}],
            attempts=2,
        )
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(len(calls), 1)
        self.assertIn("did not stop", result.stderr)
        self.assertIn("STOPPED_LATER", diagnostic)

    def test_no_polling_loop_invokes_dumpsys_activity(self):
        script = (Path(__file__).with_name("android-smoke.sh")).read_text(encoding="utf-8")

        def strip_shell_quotes_and_comments(line: str) -> str:
            out = []
            in_single = False
            in_double = False
            escape = False
            for idx, ch in enumerate(line):
                if escape:
                    escape = False
                    continue
                if in_single:
                    if ch == "'":
                        in_single = False
                    continue
                if in_double:
                    if ch == "\\":
                        escape = True
                    elif ch == '"':
                        in_double = False
                    continue
                if ch == "\\":
                    escape = True
                    continue
                if ch == "'":
                    in_single = True
                    out.append(" ")
                    continue
                if ch == '"':
                    in_double = True
                    out.append(" ")
                    continue
                if ch == "#" and (idx == 0 or line[idx - 1].isspace()):
                    break
                out.append(ch)
            return "".join(out).strip()

        # wait_stopped must never poll `dumpsys activity` inside a loop (#445:
        # acquires WindowManagerGlobalLock during multiview HOME transitions).
        # Other polling loops are capped at the single existing `wait_destroyed` call.
        loop_depth = 0
        current_fn = ""
        hits = []
        for line_no, raw in enumerate(script.splitlines(), 1):
            stripped = strip_shell_quotes_and_comments(raw)
            fn_match = re.match(r"^([a-zA-Z_][a-zA-Z0-9_]*)\s*\(\)\s*\{", stripped)
            if fn_match:
                current_fn = fn_match.group(1)
            elif raw.startswith("}"):
                current_fn = ""
            loop_opens = len(re.findall(r"(?:^|[;|&])\s*(?:while|for|until)\b", stripped))
            loop_depth += loop_opens
            if loop_depth > 0 and "dumpsys activity" in stripped:
                self.assertNotEqual(
                    current_fn,
                    "wait_stopped",
                    f"android-smoke.sh:{line_no} polls `dumpsys activity` inside wait_stopped (#445)",
                )
                hits.append((current_fn, line_no))
            loop_closes = len(re.findall(r"(?:^|[;|&])\s*done(?=$|[\s;|&<>])", stripped))
            loop_depth = max(0, loop_depth - loop_closes)
        self.assertLessEqual(
            len(hits),
            1,
            f"android-smoke.sh polling loops calling `dumpsys activity` grew past wait_destroyed: {hits}",
        )


if __name__ == "__main__":
    unittest.main()
