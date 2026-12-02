#!/usr/bin/env python3
"""Checks the cadence fixtures' frame counter (tools/frame-counter.py):
the Gray code, what a sequence of readings says, and, with ffmpeg, a
rendered fixture read back whole and decimated 2:1, as a 59.94p stream on
a 29.97 Hz display would be shown."""

import importlib.util
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    "frame_counter", Path(__file__).resolve().parents[1] / "frame-counter.py"
)
counter = importlib.util.module_from_spec(spec)
spec.loader.exec_module(counter)


def levels(number, white=200, black=30):
    """The cell levels of a strip showing `number`."""
    gray = counter.number_to_gray(number)
    bits = [(gray >> (counter.BITS - 1 - i)) & 1 for i in range(counter.BITS)]
    return [white, black] + [white if bit else black for bit in bits]


def readings(numbers, every=1 / 60):
    return [(i * every, n) for i, n in enumerate(numbers)]


class GrayCode(unittest.TestCase):
    def test_one_bit_changes_from_each_picture_to_the_next_and_at_the_wrap(self):
        for n in range(counter.PERIOD):
            self.assertEqual(counter.gray_to_number(counter.number_to_gray(n)), n)
            changed = counter.number_to_gray(n) ^ counter.number_to_gray((n + 1) % counter.PERIOD)
            self.assertEqual(bin(changed).count("1"), 1, n)

    def test_a_blend_of_two_pictures_reads_as_one_of_them(self):
        for n in (0, 1, 511, 2047, 4095):
            after = (n + 1) % counter.PERIOD
            blend = [(a + b) / 2 for a, b in zip(levels(n), levels(after))]
            # Exactly half way is the threshold: a little either side reads one.
            for lean in (-1, 1):
                mixed = [m + lean * (b - a) / 10 for m, a, b in zip(blend, levels(n), levels(after))]
                self.assertIn(counter.decode(mixed), (n, after))

    def test_too_little_contrast_reads_nothing(self):
        self.assertIsNone(counter.decode(levels(5, white=100, black=80)))
        self.assertEqual(counter.decode(levels(5, white=140, black=80)), 5)


class Summary(unittest.TestCase):
    def test_every_picture_once(self):
        summary = counter.summarize(readings(range(100)))
        self.assertEqual(summary["pattern"], "every picture")
        self.assertEqual((summary["gaps"], summary["repeats"], summary["misreads"]), (0, 0, 0))
        self.assertEqual(summary["steps"], {1: 99})

    def test_every_second_picture_is_a_gap_each_time(self):
        summary = counter.summarize(readings(range(0, 200, 2), 1 / 30))
        self.assertEqual(summary["pattern"], "every 2nd picture")
        self.assertEqual((summary["steps"], summary["gaps"], summary["repeats"]), ({2: 99}, 99, 0))

    def test_camera_frames_showing_the_same_picture_are_one_picture(self):
        # A 240 fps camera on a 60 Hz screen: four frames a picture.
        numbers = [n for n in range(50) for _ in range(4)]
        summary = counter.summarize(readings(numbers, 1 / 240), display_hz=60)
        self.assertEqual((summary["pictures"], summary["pattern"]), (50, "every picture"))
        self.assertEqual(summary["holds_refreshes"], {1: 48})
        self.assertNotIn("warning", summary)

    def test_a_picture_held_twice_as_long_is_a_repeat(self):
        numbers = [n for n in range(50) for _ in range(8 if n == 20 else 4)]
        summary = counter.summarize(readings(numbers, 1 / 240), display_hz=60)
        self.assertEqual((summary["repeats"], summary["gaps"], summary["pattern"]), (1, 0, "irregular"))
        self.assertEqual(summary["holds_refreshes"], {1: 47, 2: 1})

    def test_a_missing_picture_is_a_gap(self):
        numbers = [n for n in range(50) if n != 30]
        summary = counter.summarize(readings(numbers))
        self.assertEqual((summary["gaps"], summary["steps"], summary["pattern"]), (1, {1: 47, 2: 1}, "irregular"))

    def test_the_counter_wraps(self):
        summary = counter.summarize(readings([4094, 4095, 0, 1, 2]))
        self.assertEqual((summary["steps"], summary["pattern"]), ({1: 4}, "every picture"))

    def test_a_misread_frame_is_dropped_and_unreadable_frames_are_skipped(self):
        numbers = list(range(20))
        numbers[7] = 3000
        numbers[12] = None
        summary = counter.summarize(readings(numbers))
        self.assertEqual(summary["readable"], 19)
        self.assertEqual((summary["misreads"], summary["gaps"]), (0, 2))
        self.assertEqual(summary["steps"], {1: 15, 2: 2})

    def test_slow_motion_times_are_real_times(self):
        # 240 fps footage stored at 30 fps: eight times slower.
        numbers = [n for n in range(20) for _ in range(4)]
        summary = counter.summarize(readings(numbers, 1 / 30), slowdown=8)
        self.assertEqual(summary["median_hold_ms"], 16.67)

    def test_flashes_beeps_and_dark_spans(self):
        times = [i / 100 for i in range(1000)]
        bright = [235 if 2.0 <= t < 2.1 or 6.0 <= t < 6.1 else (5 if 4.0 <= t < 4.5 else 120) for t in times]
        audio_times = [i / 1000 for i in range(10000)]
        loud = [9000 if 2.03 <= t < 2.13 or 6.03 <= t < 6.13 else 50 for t in audio_times]
        av = counter.av_summary(times, bright, audio_times, loud, 1.0)
        self.assertEqual(av["flashes"], [2.0, 6.0])
        self.assertEqual(av["beeps"], [2.03, 6.03])
        self.assertEqual(av["offsets_ms"], [30.0, 30.0])
        self.assertEqual(av["dark"], [(4.0, 500)])
        # A blackout still on when the recording ends counts too.
        bright[-30:] = [5] * 30
        self.assertEqual(counter.av_summary(times, bright, [], [], 1.0)["dark"], [(4.0, 500), (9.7, 290)])


class Graph(unittest.TestCase):
    def test_flash_period_and_length_in_pictures(self):
        rates = {"25": (100, 3), "30000/1001": (120, 3), "50": (200, 5), "60000/1001": (240, 6)}
        for rate, expected in rates.items():
            self.assertEqual(counter.flash_pictures(counter.rate_of(rate)), expected, rate)

    def test_graph_names_both_outputs(self):
        text = counter.graph(counter.rate_of("50"), interlaced=True)
        self.assertIn("[out0]", text)
        self.assertIn("[out1]", text)
        self.assertIn("tinterlace=mode=interleave_top", text)
        self.assertIn("mod(t\\,4.000000000)\\,0.100000000)", text)
        self.assertIn("mod(N\\,4096)", text, "the counter wraps where the Gray code does")


@unittest.skipUnless(shutil.which("ffmpeg"), "needs ffmpeg")
class Rendered(unittest.TestCase):
    """A 59.94p fixture rendered to a file reads as every picture; the
    same file decimated 2:1 reads as exactly every second picture."""

    @classmethod
    def setUpClass(cls):
        cls.directory = tempfile.TemporaryDirectory()
        out = Path(cls.directory.name)
        cls.full, cls.half = out / "full.mp4", out / "half.mp4"
        cls.interlaced, cls.silent = out / "interlaced.ts", out / "silent.mp4"
        graph = counter.graph(counter.rate_of("60000/1001"), 320, 180)
        run = ["ffmpeg", "-nostdin", "-loglevel", "error", "-y"]
        subprocess.run(run + ["-f", "lavfi", "-i", counter.graph(counter.rate_of("50"), 320, 180, interlaced=True),
                              "-frames:v", "100", "-c:v", "libx264", "-preset", "ultrafast", "-qp", "10",
                              "-flags", "+ildct+ilme", "-field_order", "tt", "-an", str(cls.interlaced)], check=True)
        subprocess.run(run + ["-f", "lavfi", "-i", graph, "-frames:v", "600", "-c:v", "libx264", "-preset", "ultrafast",
                              "-qp", "10", "-c:a", "aac", "-shortest", str(cls.full)], check=True)
        subprocess.run(run + ["-i", str(cls.full), "-vf", "select='not(mod(n\\,2))',setpts=N/(30000/1001)/TB",
                              "-r", "30000/1001", "-c:v", "libx264", "-preset", "ultrafast", "-qp", "10",
                              "-c:a", "copy", str(cls.half)], check=True)
        subprocess.run(run + ["-i", str(cls.full), "-an", "-c:v", "copy", str(cls.silent)], check=True)

    @classmethod
    def tearDownClass(cls):
        cls.directory.cleanup()

    def read(self, path):
        times, cells, bright = counter.read_video(str(path), None)
        summary = counter.summarize(list(zip(times, map(counter.decode, cells))))
        audio_times, loud = counter.read_audio(str(path))
        summary["av"] = counter.av_summary(times, bright, audio_times, loud, 1.0)
        return summary

    def test_the_whole_render_is_every_picture(self):
        summary = self.read(self.full)
        self.assertEqual((summary["frames"], summary["readable"], summary["pictures"]), (600, 600, 600))
        self.assertEqual((summary["first"], summary["last"]), (0, 599))
        self.assertEqual(summary["pattern"], "every picture")
        self.assertEqual(summary["av"]["flashes"], [4.004, 8.008])
        self.assertEqual(len(summary["av"]["offsets_ms"]), 2, "each flash has its beep")
        for offset in summary["av"]["offsets_ms"]:
            self.assertLess(abs(offset), 2, "the beep starts with the flash")

    def test_an_interlaced_render_read_by_field_is_every_field(self):
        times, cells, _ = counter.read_video(str(self.interlaced), None, fields=True)
        summary = counter.summarize(list(zip(times, map(counter.decode, cells))))
        self.assertEqual((summary["pictures"], summary["first"], summary["last"]), (200, 0, 199))
        self.assertEqual(summary["pattern"], "every picture")
        self.assertEqual(summary["median_hold_ms"], 20.0)

    def test_footage_without_sound_has_no_beeps(self):
        self.assertEqual(counter.read_audio(str(self.silent)), ([], []))

    def test_decimated_two_to_one_is_exactly_every_second_picture(self):
        summary = self.read(self.half)
        self.assertEqual((summary["frames"], summary["readable"]), (300, 300))
        self.assertEqual(summary["steps"], {2: 299})
        self.assertEqual((summary["gaps"], summary["repeats"], summary["misreads"]), (299, 0, 0))
        self.assertEqual(summary["pattern"], "every 2nd picture")
        self.assertEqual(summary["median_hold_ms"], 33.37)


if __name__ == "__main__":
    unittest.main()
