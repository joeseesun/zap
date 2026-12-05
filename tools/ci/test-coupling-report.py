#!/usr/bin/env python3
"""Exercise the report with synthetic lists in a real two-commit Git history."""
import importlib.util
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch


SPEC = importlib.util.spec_from_file_location("coupling_report", Path(__file__).with_name("coupling-report.py"))
REPORT = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(REPORT)


class CouplingReportTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        root = Path(directory.name)
        root_patch = patch.object(REPORT, "ROOT", root)
        root_patch.start()
        self.addCleanup(root_patch.stop)
        REPORT.git("init", "--quiet")
        REPORT.git("config", "user.name", "Synthetic")
        REPORT.git("config", "user.email", "synthetic@example.test")
        self.base = self.commit("before data")
        self.data = root / REPORT.DATA
        self.data.mkdir(parents=True)

    def commit(self, message):
        REPORT.git("add", ".")
        REPORT.git("commit", "--quiet", "--allow-empty", "-m", message)
        return REPORT.revision("HEAD")

    def rows(self, name, content):
        (self.data / f"{name}.tsv").write_text(content, encoding="utf-8")

    def test_tables_use_checked_in_revision_and_expose_bootstrap_base(self):
        self.rows("converted-store-needs", "a\tfind\tb\nb\tread\ta\n")
        self.rows("converted-stores", "a\tstores/a.rs\t\t\nb\tstores/b.rs\t\t\n")
        self.rows("root-file-limits", "root/a.rs\t5\t0\t2\n")
        self.rows("store-root-operation-edges", "stores/a.rs\troot::find\n")
        self.rows("cross-screen-imports", "")
        self.rows("window-stores-outside-shell-and-root", "")
        for name in ("owner-parameter-limits", "root-call-site-limits",
                     "view-runtime-settings-ref-limits", "ui-parameter-limits",
                     "external-signal-write-limits"):
            self.rows(name, "crate\t1\n")
        head = self.commit("with data")
        self.rows("converted-store-needs", "")
        report = "\n".join(REPORT.render(head, "Head"))
        self.assertIn("| Checked-in needs | 2 |", report)
        self.assertIn("| Root forwarders | 2 |", report)
        self.assertIn("| a | b | 1 | 1 |", report)
        self.assertIn("predates the architecture data files", "\n".join(REPORT.render(self.base, "Base")))
        self.assertEqual(REPORT.git("merge-base", head, self.base), self.base)

    def test_missing_and_malformed_lists(self):
        self.assertIsNone(REPORT.load_rows(self.base, "missing", 2))
        with self.assertRaisesRegex(ValueError, "has no converted-store-needs.tsv"):
            REPORT.render(self.base, "Head", required=True)
        self.rows("explicit", "a\t1\n")
        self.assertEqual(REPORT.load_rows(self.data, "explicit", 2), [("a", "1")])
        with self.assertRaisesRegex(ValueError, "has no missing.tsv"):
            REPORT.load_rows(self.base, "missing", 2, required=True)
        self.rows("bad", "b\t1\na\t2\n")
        with self.assertRaisesRegex(ValueError, "strictly sorted"):
            REPORT.load_rows(None, "bad", 2)
        self.rows("bad", "a\t1\na\t2\n")
        with self.assertRaisesRegex(ValueError, "unique keys"):
            REPORT.load_rows(None, "bad", 2, key_columns=1)
        self.rows("bad", "a\n")
        with self.assertRaisesRegex(ValueError, "2 columns"):
            REPORT.load_rows(None, "bad", 2)

    def test_head_scenario_timings_use_existing_host_artifacts(self):
        self.rows("ignored", "not a timing")
        (self.data / "vod-empty.txt").write_text("250\n", encoding="utf-8")
        (self.data / "vod-loaded.txt").write_text("320\n", encoding="utf-8")
        self.assertEqual(REPORT.scenario_timings(self.data), [("vod-empty", 250), ("vod-loaded", 320)])

    def test_invalid_revision_fails_instead_of_looking_like_missing_data(self):
        with self.assertRaises(subprocess.CalledProcessError):
            REPORT.revision("missing-revision")


if __name__ == "__main__":
    unittest.main()
