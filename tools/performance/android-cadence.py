#!/usr/bin/env python3
"""Summarizes what tools/perf-android-cadence.sh collected from a device.

  android-cadence.py DIR [--json PATH]

DIR holds the raw evidence, kept so a run can be read again:
- `display-start.txt`, `display-end.txt`: `dumpsys display` (the active mode);
- `latency.txt`: `dumpsys SurfaceFlinger --latency <layer>` polled without a
  break, each poll after a line `@ <device ns>`; a poll's first line is the
  refresh period (ns), then one line per recent frame: desired present,
  actual present and ready times (ns), oldest first, zeros for unused rows;
- `window.txt`: two log lines marking where the polling started and ended
  (`logcat -v monotonic`: seconds on SurfaceFlinger's clock);
- `logcat.txt`: the app's `CCodecBufferChannel` and `PatinaVideo` lines
  (`logcat -v epoch`);
- `run.txt`: `key=value` lines: package, pid, layer, start, end (device ns).

What it reports:
- the display mode at the start and the end;
- frames queued to the video layer per second: from the surface frame
  numbers the codec's "no present fence" warnings name, when they span 10 s
  or more; otherwise estimated as presented plus dropped;
- frames presented per second and the gaps between them in refreshes, from
  the latency polls, counted only where consecutive polls overlapped
  (coverage: the share of the run they covered);
- compositor drops: the codec's "no present fence" warnings for the app's
  process;
- `PatinaVideo` counters (from the pacing build): each line's numeric
  `key=value` fields, the first and last value and the rate of each that
  rises.
"""

import argparse
import json
import re
import statistics
import sys
from pathlib import Path

PENDING = (1 << 63) - 1  # SurfaceFlinger's "not known yet"
# The mode's refresh rate: `refreshRate` until Android 15, then
# `peakRefreshRate` (beside a `vsyncRate` that adaptive panels can set apart).
MODE = re.compile(
    r"mActiveSfDisplayMode=DisplayMode\{id=(\d+), width=(\d+), height=(\d+),.*?(?:\bpeakRefreshRate|\brefreshRate)=([0-9.]+)"
)
NO_FENCE = re.compile(r"no present fence for frame (\d+)")
FIELD = re.compile(r"(\w+)=(-?\d+(?:\.\d+)?)\b")


def display_mode(text):
    """(mode id, width, height, refresh Hz) of the active mode, or None."""
    match = MODE.search(text)
    if not match:
        return None
    return int(match.group(1)), int(match.group(2)), int(match.group(3)), float(match.group(4))


def polls(text):
    """Each latency poll: (device ns, refresh period ns, [(desired, actual,
    ready)]) with unused rows left out."""
    out = []
    at = None
    lines = None
    for line in text.splitlines():
        line = line.strip()
        if line.startswith("@ "):
            if lines is not None:
                out.append(poll(at, lines))
            at, lines = int(line[2:]), []
        elif lines is not None and line:
            lines.append(line)
    if lines is not None:
        out.append(poll(at, lines))
    return [p for p in out if p is not None]


def poll(at, lines):
    if not lines or not lines[0].isdigit():
        return None
    period = int(lines[0])
    rows = []
    for line in lines[1:]:
        fields = line.split()
        if len(fields) != 3 or not all(f.lstrip("-").isdigit() for f in fields):
            continue
        desired, actual, ready = map(int, fields)
        if desired == 0:
            continue  # an unused row, or no frame of the stream
        rows.append((desired, actual, ready))
    return at, period, rows


def window_of(text):
    """(start, end) in ns of the polling, from its two `logcat -v
    monotonic` marks, or None."""
    marks = {}
    for line in text.splitlines():
        fields = line.split()
        if len(fields) >= 2 and fields[-1] in ("start", "end"):
            try:
                marks[fields[-1]] = round(float(fields[0]) * 1e9)
            except ValueError:
                continue
    if "start" in marks and "end" in marks and marks["end"] > marks["start"]:
        return marks["start"], marks["end"]
    return None


def presented(all_polls, window=None):
    """Frames presented during the polling, the stretches of it the polls
    did not cover, and the window it spans: (present times, uncovered,
    (start, end)), all on the latency clock (ns).

    Frames are keyed by their desired present time; a frame whose present
    time was still pending takes it from a later poll. The window is the
    polling's, when known (`window_of`); otherwise it starts at the first
    poll's newest present (what it holds is history) and lasts as long as
    the polling did. Two consecutive polls overlap when the later
    one still holds a frame the earlier one saw: nothing presented between
    them can have been missed. Otherwise the stretch from the earlier
    poll's newest present to the later one's oldest is uncovered."""
    frames = {}
    uncovered = []
    newest = None  # (desired, newest resolved present) so far
    gap_from = None  # an uncovered stretch whose end is not resolved yet
    first_at = last_at = start = None
    for at, _, rows in all_polls:
        if not rows:
            continue
        resolved = [actual for _, actual, _ in rows if actual != PENDING]
        if newest is not None and min(desired for desired, _, _ in rows) > newest[0] and newest[1] is not None:
            gap_from = newest[1]
        if gap_from is not None and resolved:
            uncovered.append((gap_from, min(resolved)))
            gap_from = None
        for desired, actual, _ in rows:
            if actual != PENDING or desired not in frames:
                frames[desired] = actual
        latest = max(resolved) if resolved else None
        if newest is not None and newest[1] is not None and (latest is None or latest < newest[1]):
            latest = newest[1]
        newest = (max(desired for desired, _, _ in rows), latest)
        if start is None:
            first_at, start = at, latest
        last_at = at
    if window is not None:
        start, end = window
    elif start is None:
        return [], [], None
    else:
        end = start + (last_at - first_at)
    if gap_from is not None:
        uncovered.append((gap_from, end))
    times = sorted(t for t in frames.values() if t != PENDING and start < t <= end)
    return times, uncovered, (start, end)


def cadence(times, uncovered, period, window):
    """Presented frames per second, the gap histogram (in refreshes) and the
    coverage, over the stretches of the window the polls covered."""
    if window is None or window[1] <= window[0]:
        return {"presented": len(times), "coverage": 0.0, "span_s": 0.0}
    start, end = window
    span = end - start
    lost = sum(max(0, min(b, end) - max(a, start)) for a, b in uncovered)
    gaps = {}
    for a, b in zip(times, times[1:]):
        if any(a < stop and b > begin for begin, stop in uncovered):
            continue
        refreshes = round((b - a) / period)
        gaps[refreshes] = gaps.get(refreshes, 0) + 1
    covered = span - lost
    # The longest covered wait for a new frame, the ends of the window included.
    edges = [start, *times, end]
    waits = [b - a for a, b in zip(edges, edges[1:])
             if not any(a < stop and b > begin for begin, stop in uncovered)]
    return {
        "presented": len(times),
        "span_s": round(span / 1e9, 3),
        "coverage": round(covered / span, 4),
        "presented_per_s": round(len(times) / (covered / 1e9), 3) if covered > 0 else None,
        "gaps_refreshes": dict(sorted(gaps.items())),
        "longest_wait_s": round(max(waits) / 1e9, 3) if waits else None,
    }


def logcat(text, start_s, end_s):
    """The run's "no present fence" warnings and PatinaVideo lines:
    ([(epoch s, surface frame number or None)], [(epoch s, {key: number})])."""
    fences = []
    counters = []
    for line in text.splitlines():
        fields = line.split(None, 1)
        if not fields:
            continue
        try:
            at = float(fields[0])
        except ValueError:
            continue
        if not start_s <= at <= end_s:
            continue
        if "CCodecBufferChannel" in line and "no present fence" in line:
            number = NO_FENCE.search(line)
            fences.append((at, int(number.group(1)) if number else None))
        elif "PatinaVideo" in line:
            body = line.split("PatinaVideo", 1)[1]
            values = {key: float(value) for key, value in FIELD.findall(body)}
            if values:
                counters.append((at, values))
    return fences, counters


def counter_summary(counters):
    """First, last and the per-second rate of each rising PatinaVideo field."""
    if not counters:
        return {}
    (t0, first), (t1, last) = counters[0], counters[-1]
    out = {}
    for key, value in last.items():
        entry = {"first": first.get(key), "last": value}
        if key in first and t1 > t0 and value >= first[key] and value != first[key]:
            entry["per_s"] = round((value - first[key]) / (t1 - t0), 3)
        out[key] = entry
    return out


def summarize(directory):
    d = Path(directory)
    run = dict(line.split("=", 1) for line in (d / "run.txt").read_text().splitlines() if "=" in line)
    start, end = int(run["start"]), int(run["end"])
    seconds = (end - start) / 1e9
    summary = {
        "package": run.get("package"),
        "pid": run.get("pid"),
        "layer": run.get("layer"),
        "seconds": round(seconds, 1),
        "mode_start": display_mode((d / "display-start.txt").read_text()),
        "mode_end": display_mode((d / "display-end.txt").read_text()),
    }
    all_polls = polls((d / "latency.txt").read_text())
    periods = [p for _, p, _ in all_polls]
    period = statistics.median(periods) if periods else None
    summary["polls"] = len(all_polls)
    if period:
        summary["refresh_hz"] = round(1e9 / period, 3)
        marks = d / "window.txt"
        times, uncovered, window = presented(all_polls, window_of(marks.read_text()) if marks.exists() else None)
        summary.update(cadence(times, uncovered, period, window))
        if len(set(periods)) > 1:
            summary["note"] = "the refresh period changed during the run"
    fences, counters = logcat((d / "logcat.txt").read_text(errors="replace"), start / 1e9, end / 1e9)
    summary["no_present_fence"] = len(fences)
    summary["no_present_fence_per_min"] = round(len(fences) / seconds * 60, 2) if seconds else None
    layers = int(run.get("layers", "1"))
    summary["layers"] = layers
    numbered = [(t, n) for t, n in fences if n is not None]
    if layers > 1:
        # Every player's codec warns in the same process: no telling whose.
        summary["queued_from"] = None
    elif len(numbered) >= 2 and numbered[-1][0] - numbered[0][0] >= 10 and numbered[-1][1] > numbered[0][1]:
        (a_t, a_n), (b_t, b_n) = numbered[0], numbered[-1]
        summary["queued_per_s"] = round((b_n - a_n) / (b_t - a_t), 3)
        summary["queued_from"] = f"surface frame numbers {a_n}..{b_n} over {b_t - a_t:.1f} s"
    elif summary.get("presented_per_s") is not None and seconds:
        summary["queued_per_s"] = round(summary["presented_per_s"] + len(fences) / seconds, 3)
        summary["queued_from"] = "presented + dropped (too few numbered drops to count directly)"
    summary["patina_video"] = counter_summary(counters)
    return summary


def report(s):
    def mode(m):
        return f"{m[1]}x{m[2]} @ {m[3]:g} Hz (mode {m[0]})" if m else "unknown"

    lines = [
        f"layer: {s['layer']} (pid {s['pid']}), {s['seconds']} s",
        f"display: {mode(s['mode_start'])}" + ("" if s["mode_end"] == s["mode_start"] else f" -> {mode(s['mode_end'])}"),
        "queued: " + (f"{s['queued_per_s']} frames/s ({s['queued_from']})" if "queued_per_s" in s
                      else "unknown" + (f" ({s['layers']} video layers: the codec warnings cannot be told apart)"
                                        if s["layers"] > 1 else "")),
    ]
    if s.get("presented_per_s") is not None:
        lines.append(f"presented: {s['presented_per_s']} frames/s at {s.get('refresh_hz')} Hz; "
                     f"coverage {100 * s['coverage']:.1f}% of {s['span_s']} s ({s['polls']} polls)")
        lines.append("presented gaps (refreshes: count): "
                     + " ".join(f"{k}:{v}" for k, v in s["gaps_refreshes"].items()))
        lines.append(f"longest wait for a new frame: {s['longest_wait_s']} s")
        if s["coverage"] < 0.95:
            lines.append("warning: coverage below 95%: not presented evidence (polls were too far apart)")
    else:
        lines.append(f"presented: nothing from {s['polls']} polls (is the video playing on that layer?)")
    if s.get("note"):
        lines.append(f"note: {s['note']}")
    lines.append(f"no present fence: {s['no_present_fence']} ({s['no_present_fence_per_min']}/min)"
                 + (f", from all {s['layers']} video layers' codecs" if s["layers"] > 1 else ""))
    if s["patina_video"]:
        lines.append("PatinaVideo: " + ", ".join(
            f"{k} {v['first']}->{v['last']}" + (f" ({v['per_s']}/s)" if "per_s" in v else "")
            for k, v in s["patina_video"].items()))
    else:
        lines.append("PatinaVideo: no lines (a build without the pacing counters)")
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("directory")
    parser.add_argument("--json", help="also write the summary as JSON to this path")
    args = parser.parse_args(argv)
    summary = summarize(args.directory)
    print(report(summary))
    if args.json:
        Path(args.json).write_text(json.dumps(summary, indent=1) + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
