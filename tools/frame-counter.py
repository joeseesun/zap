#!/usr/bin/env python3
"""The frame counter of the cadence fixtures: draws it, and reads it back.

Each picture of a cadence fixture (`tools/make-hls-fixtures.sh --cadence`)
carries a strip across the middle of the screen: a white and a black
reference cell, then a 12-bit Gray code of the picture's number (fields, for
an interlaced fixture). One bit changes from a picture to the next, so a
camera frame that catches the screen between two pictures still reads one
of them, never a third number. The numbers run 0..4095 and wrap: every
fixture is 4096 pictures long. Every 4 seconds the whole screen flashes
white for about 0.1 s and a 1 kHz beep plays with it, over a quiet 200 Hz
tone that keeps the audio path awake.

  frame-counter.py graph --rate 60000/1001 [--interlaced] [--label TEXT]
      Prints the lavfi graph that draws a fixture: `[out0]` video, `[out1]`
      audio (`ffmpeg -f lavfi -i "$(frame-counter.py graph ...)"`).

  frame-counter.py read VIDEO [--crop W:H:X:Y] [--fields] [--slowdown K] [--display-hz HZ] [--av] [--json PATH]
      Reads the counter from a video (a render, or footage of a screen) and
      reports which pictures were shown, which were skipped (gaps) and which
      stayed up longer than the others (repeats). Footage needs `--crop`: the
      strip's rectangle in the footage, from the white cell's left edge to the
      last cell's right edge, in ffmpeg crop syntax (find it on one frame:
      `ffmpeg -i clip.mp4 -frames:v 1 frame.png`). With `--av` it also
      reports each flash and beep and the sound's offset from the picture,
      and any dark span (a blackout). `--slowdown K` is for slow-motion
      files whose timestamps run K times slower than real time (8 for
      240 fps footage stored at 30 fps); times are reported in real time.
      `--fields` reads an interlaced file (a fixture itself, not footage of a
      screen) field by field: its two fields carry different numbers.

Needs only python3 and ffmpeg.
"""

import argparse
import fractions
import json
import math
import os
import re
import shutil
import statistics
import struct
import subprocess
import sys
import tempfile

BITS = 12
PERIOD = 1 << BITS  # pictures in a fixture, and where the counter wraps
CELLS = BITS + 2  # white and black reference cells, then the bits, MSB first
SAMPLE = 5  # each cell is read as a SAMPLE x SAMPLE block, its middle 3 x 3
FLASH_EVERY_S = 4
FLASH_S = 0.1
BEEP_HZ = 1000
HUM_HZ = 200
MAX_STEP = 64  # a larger step between two readings is a misread, not a gap


def rate_of(text):
    rate = fractions.Fraction(text)
    if rate <= 0:
        raise argparse.ArgumentTypeError(f"not a positive rate: {text}")
    return rate


def flash_pictures(rate):
    """Pictures between flashes and pictures each flash lasts."""
    return round(FLASH_EVERY_S * rate), math.ceil(FLASH_S * rate - 1e-9)


def strip_rect(width, height):
    """Where the strip sits in a picture: (x, y, w, h)."""
    h = height * 160 // 1080 // 2 * 2
    return 0, (height - h) // 2 // 2 * 2, width, h


def has_drawtext():
    try:
        filters = subprocess.run(["ffmpeg", "-hide_banner", "-filters"], capture_output=True, text=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return False
    return re.search(r"\sdrawtext\s", filters) is not None


def graph(rate, width=1920, height=1080, interlaced=False, label=None):
    """The lavfi graph of a fixture whose pictures (fields when interlaced)
    come at `rate`: `[out0]` the video (frames at rate / 2 when interlaced,
    top field first), `[out1]` 48 kHz stereo audio."""
    every, lasts = flash_pictures(rate)
    period = fractions.Fraction(every) / rate
    length = fractions.Fraction(lasts) / rate
    x, y, w, h = strip_rect(width, height)
    margin = h // 8
    # Bit i of picture N's Gray code is bit i of N xor bit i + 1 of N.
    n = f"mod(N\\,{PERIOD})"
    bit = f"mod(floor({n}/pow(2\\,{CELLS - 1}-X))+floor({n}/pow(2\\,{CELLS}-X))\\,2)"
    cells = f"if(eq(X\\,0)\\,235\\,if(eq(X\\,1)\\,16\\,16+219*{bit}))"
    video = [
        f"testsrc2=size={width}x{height}:rate={rate}",
        f"drawbox=x=0:y=0:w=iw:h=ih:color=white:t=fill:enable='lt(mod(n\\,{every})\\,{lasts})'",
        f"drawbox=x=0:y={y - margin}:w=iw:h={h + 2 * margin}:color=black:t=fill",
    ]
    if label is not None and has_drawtext():
        size = height // 18
        video.append(
            f"drawtext=text='{label} %{{eif\\:n\\:d}}':fontsize={size}:fontcolor=white"
            f":box=1:boxcolor=black@0.6:boxborderw={size // 4}:x={width // 20}:y={height // 8}"
        )
    parts = [
        ",".join(video) + "[bg]",
        f"color=c=black:s={CELLS}x1:r={rate},format=gray,geq=lum='{cells}',"
        f"scale={w}:{h}:flags=neighbor,format=yuv420p[strip]",
        f"[bg][strip]overlay={x}:{y}:shortest=1,format=yuv420p"
        + (",tinterlace=mode=interleave_top,setfield=tff" if interlaced else "")
        + "[out0]",
        f"aevalsrc=exprs='0.02*sin(2*PI*{HUM_HZ}*t)+if(lt(mod(t\\,{float(period):.9f})\\,{float(length):.9f})"
        f"\\,0.5*sin(2*PI*{BEEP_HZ}*t)\\,0)':s=48000:c=stereo[out1]",
    ]
    return ";".join(parts)


def gray_to_number(gray):
    number = 0
    while gray:
        number ^= gray
        gray >>= 1
    return number


def number_to_gray(number):
    return number ^ (number >> 1)


def read_cells(block):
    """Cell levels (the middle 3 x 3 of each SAMPLE x SAMPLE block) of a
    CELLS * SAMPLE x SAMPLE gray strip."""
    row = CELLS * SAMPLE
    levels = []
    for cell in range(CELLS):
        total = 0
        for dy in (1, 2, 3):
            start = dy * row + cell * SAMPLE + 1
            total += sum(block[start:start + 3])
        levels.append(total / 9)
    return levels


def decode(levels, contrast=40):
    """The number a strip's cell levels show, or None when it cannot be
    read (too little contrast between the reference cells)."""
    white, black = levels[0], levels[1]
    if white - black < contrast:
        return None
    middle = (white + black) / 2
    gray = 0
    for level in levels[2:]:
        gray = gray << 1 | (level > middle)
    return gray_to_number(gray)


def runs(readings):
    """Consecutive equal readings as [value, first time, last time, count];
    unreadable frames (None) end nothing and start nothing."""
    out = []
    for time, value in readings:
        if value is None:
            continue
        if out and out[-1][0] == value:
            out[-1][2] = time
            out[-1][3] += 1
        else:
            out.append([value, time, time, 1])
    return out


def step(a, b):
    return (b - a) % PERIOD


def valid(s):
    return 1 <= s <= MAX_STEP


def drop_misreads(shown):
    """Drops a run whose steps in and out are both impossible while the
    step over it is a plausible one: a misread, not a picture."""
    out = []
    for i, run in enumerate(shown):
        if out and i + 1 < len(shown):
            before, after = out[-1][0], shown[i + 1][0]
            if not valid(step(before, run[0])) and not valid(step(run[0], after)) and valid(step(before, after)):
                continue
        out.append(run)
    return out


def histogram(values):
    counts = {}
    for value in values:
        counts[value] = counts.get(value, 0) + 1
    return dict(sorted(counts.items()))


def summarize(readings, slowdown=1.0, display_hz=None):
    """What a sequence of (time, number or None) readings shows."""
    total = len(readings)
    read = sum(1 for _, value in readings if value is not None)
    shown = drop_misreads(runs(readings))
    steps = [step(a[0], b[0]) for a, b in zip(shown, shown[1:])]
    good = [s for s in steps if valid(s)]
    # A picture is up from its first frame to the next picture's first:
    # the first and last are cut by the recording, so they do not count.
    holds = [(b[1] - a[1]) / slowdown * 1000 for a, b in zip(shown[1:-1], shown[2:])]
    median = statistics.median(holds) if holds else None
    repeats = [h for h in holds if median and h >= 1.5 * median]
    if good and len(good) == len(steps) and not repeats and len(set(good)) == 1:
        pattern = "every picture" if good[0] == 1 else f"every {ordinal(good[0])} picture"
    elif not steps:
        pattern = "nothing to compare"
    else:
        pattern = "irregular"
    summary = {
        "frames": total,
        "readable": read,
        "pictures": len(shown),
        "first": shown[0][0] if shown else None,
        "last": shown[-1][0] if shown else None,
        "steps": histogram(steps),
        "gaps": sum(s - 1 for s in good),
        "misreads": len(steps) - len(good),
        "median_hold_ms": round(median, 2) if median is not None else None,
        "holds_ms": histogram(round(h) for h in holds),
        "repeats": len(repeats),
        "pattern": pattern,
    }
    if display_hz:
        summary["holds_refreshes"] = histogram(round(h * display_hz / 1000) for h in holds)
    frame_steps = [b - a for (a, _), (b, _) in zip(readings, readings[1:])]
    if holds and frame_steps:
        frame_ms = statistics.median(frame_steps) / slowdown * 1000
        summary["frame_ms"] = round(frame_ms, 3)
        if frame_ms > median / 2:
            summary["warning"] = "the footage samples the screen less than twice per picture: holds and repeats are unreliable"
    return summary


def ordinal(n):
    return f"{n}{'th' if 10 <= n % 100 <= 20 else {1: 'st', 2: 'nd', 3: 'rd'}.get(n % 10, 'th')}"


def onsets(times, values, threshold, quiet):
    """Times where `values` rise to `threshold` after at least `quiet`
    seconds below it."""
    out = []
    below_since = None
    for time, value in zip(times, values):
        if value < threshold:
            if below_since is None:
                below_since = time
        else:
            if below_since is not None and time - below_since >= quiet:
                out.append(time)
            below_since = None
    return out


def spans(times, values, threshold, shortest):
    """(start, length) of each stretch of `values` below `threshold`
    lasting at least `shortest`."""
    out = []
    start = None
    for time, value in zip(times, values):
        if value < threshold:
            if start is None:
                start = time
        elif start is not None:
            if time - start >= shortest:
                out.append((start, time - start))
            start = None
    if start is not None and times and times[-1] - start >= shortest:
        out.append((start, times[-1] - start))  # still dark when the recording ends
    return out


def percentile(values, fraction):
    ordered = sorted(values)
    return ordered[min(len(ordered) - 1, int(fraction * len(ordered)))]


def av_summary(times, brightness, audio_times, loudness, slowdown):
    """Flashes, beeps, their offsets and dark spans, in real seconds."""
    real = [t / slowdown for t in times]
    result = {"flashes": [], "beeps": [], "offsets_ms": [], "dark": []}
    if brightness:
        # Ordinary pictures: flashes are a few percent of them and a
        # blackout, however long, at most a quarter.
        base, top = percentile(brightness, 0.75), max(brightness)
        if top - base > 20:
            result["flashes"] = onsets(real, brightness, base + (top - base) / 2, 0.5)
        result["dark"] = [(round(s, 3), round(n * 1000)) for s, n in spans(real, brightness, base / 4, 0.05)]
    if loudness:
        floor, peak = percentile(loudness, 0.2), max(loudness)
        if peak > 4 * floor + 1:
            result["beeps"] = onsets([t / slowdown for t in audio_times], loudness, floor + (peak - floor) * 0.3, 0.5)
    for flash in result["flashes"]:
        near = [b for b in result["beeps"] if abs(b - flash) < 0.5]
        if near:
            beep = min(near, key=lambda b: abs(b - flash))
            result["offsets_ms"].append(round((beep - flash) * 1000, 1))
    result["flashes"] = [round(t, 3) for t in result["flashes"]]
    result["beeps"] = [round(t, 3) for t in result["beeps"]]
    return result


PTS = re.compile(r"\bn:\s*(\d+)\s+pts:\s*-?\d+\s+pts_time:(-?[0-9.]+)")


def read_video(path, crop, fields=False):
    """(times, strip levels per frame, brightness per frame). With `fields`
    each interlaced frame is read as its two fields, in display order."""
    strip = f"crop={crop}" if crop else _default_crop()
    width = CELLS * SAMPLE
    graph_text = (
        f"[0:v:0]{'separatefields,' if fields else ''}split[a][b];[a]{strip},scale={width}:{SAMPLE}:flags=area,format=gray[s];"
        f"[b]scale={width}:{SAMPLE}:flags=area,format=gray[f];[s][f]vstack,showinfo[out]"
    )
    size = width * SAMPLE * 2
    levels, brightness = [], []
    with tempfile.TemporaryFile(mode="w+") as log, subprocess.Popen(
        ["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "info", "-copyts", "-i", path,
         "-filter_complex", graph_text, "-map", "[out]", "-fps_mode", "passthrough",
         "-f", "rawvideo", "-pix_fmt", "gray", "-"],
        stdout=subprocess.PIPE, stderr=log,
    ) as process:
        while True:
            block = process.stdout.read(size)
            if len(block) < size:
                break
            levels.append(read_cells(block[:size // 2]))
            brightness.append(sum(block[size // 2:]) / (size // 2))
        if process.wait():
            log.seek(0)
            raise SystemExit(f"ffmpeg could not read {path}:\n{log.read()[-2000:]}")
        log.seek(0)
        times = {int(m.group(1)): float(m.group(2)) for m in PTS.finditer(log.read())}
    if len(times) != len(levels):
        raise SystemExit(f"read {len(levels)} frames but {len(times)} timestamps")
    return [times[n] for n in range(len(levels))], levels, brightness


def _default_crop():
    """The strip of a full-frame render (any size)."""
    return "crop=iw:ih*160/1080:0:(ih-ih*160/1080)/2"


def read_audio(path, rate=8000, window=8):
    """(times, RMS of the beep's band per `window` samples), or empty
    lists when the file has no audio."""
    with tempfile.TemporaryFile(mode="w+") as log:
        result = subprocess.run(
            ["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "info", "-copyts", "-i", path, "-map", "0:a:0?",
             "-af", f"bandpass=f={BEEP_HZ}:width_type=h:w=300,aresample={rate},ashowinfo",
             "-ac", "1", "-f", "s16le", "-acodec", "pcm_s16le", "-"],
            stdout=subprocess.PIPE, stderr=log,
        )
        log.seek(0)
        text = log.read()
    if result.returncode and "does not contain any stream" in text:
        return [], []  # no audio
    if result.returncode:
        raise SystemExit(f"ffmpeg could not read the audio of {path}:\n{text[-2000:]}")
    data = result.stdout
    if not data:
        return [], []
    first = PTS.search(text)
    start = float(first.group(2)) if first else 0.0
    samples = struct.unpack(f"<{len(data) // 2}h", data[:len(data) // 2 * 2])
    times, loudness = [], []
    for at in range(0, len(samples) - window + 1, window):
        chunk = samples[at:at + window]
        times.append(start + at / rate)
        loudness.append(math.sqrt(sum(s * s for s in chunk) / window))
    return times, loudness


def report(summary):
    lines = [
        f"frames: {summary['frames']}, readable {summary['readable']}"
        + (f" ({100 * summary['readable'] / summary['frames']:.1f}%)" if summary["frames"] else ""),
        f"pictures shown: {summary['pictures']} (counter {summary['first']} .. {summary['last']})",
        "steps: " + (", ".join(f"{k} x{v}" for k, v in summary["steps"].items()) or "none"),
        f"gaps: {summary['gaps']} pictures never shown; misreads: {summary['misreads']}",
        f"repeats: {summary['repeats']} (held at least 1.5 x the median {summary['median_hold_ms']} ms)",
        "holds (ms): " + (" ".join(f"{k}:{v}" for k, v in summary["holds_ms"].items()) or "none"),
    ]
    if "holds_refreshes" in summary:
        lines.append("holds (refreshes): " + " ".join(f"{k}:{v}" for k, v in summary["holds_refreshes"].items()))
    lines.append(f"pattern: {summary['pattern']}")
    if "warning" in summary:
        lines.append(f"warning: {summary['warning']}")
    if "av" in summary:
        av = summary["av"]
        lines.append(f"flashes: {len(av['flashes'])} at {av['flashes'][:8]}{' ...' if len(av['flashes']) > 8 else ''}")
        lines.append(f"beeps: {len(av['beeps'])} at {av['beeps'][:8]}{' ...' if len(av['beeps']) > 8 else ''}")
        offsets = av["offsets_ms"]
        if offsets:
            lines.append(
                f"sound after picture (ms): mean {statistics.mean(offsets):.1f}, "
                f"min {min(offsets)}, max {max(offsets)}, over {len(offsets)} flashes"
            )
        else:
            lines.append("sound after picture: no flash with a beep within 0.5 s")
        lines.append("dark spans (start s, ms): " + (", ".join(f"{s} {n}" for s, n in av["dark"]) or "none"))
    return "\n".join(lines)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    draw = commands.add_parser("graph", help="print a fixture's lavfi graph")
    draw.add_argument("--rate", type=rate_of, required=True, help="pictures (fields when interlaced) per second")
    draw.add_argument("--size", default="1920x1080")
    draw.add_argument("--interlaced", action="store_true")
    draw.add_argument("--label")
    read = commands.add_parser("read", help="read the counter from a video")
    read.add_argument("video")
    read.add_argument("--crop", help="the strip in the video, W:H:X:Y (default: a full-frame render's)")
    read.add_argument("--slowdown", type=float, default=1.0, help="file time per real second")
    read.add_argument("--display-hz", type=float, help="also count holds in refreshes of this rate")
    read.add_argument("--fields", action="store_true",
                      help="read each frame of an interlaced recording or render as its two fields")
    read.add_argument("--av", action="store_true", help="also find flashes, beeps and dark spans")
    read.add_argument("--json", help="also write the summary as JSON to this path")
    args = parser.parse_args(argv)
    if args.command == "graph":
        width, height = (int(v) for v in args.size.split("x"))
        print(graph(args.rate, width, height, args.interlaced, args.label))
        return 0
    if not shutil.which("ffmpeg"):
        raise SystemExit("needs ffmpeg")
    if not os.path.isfile(args.video):
        raise SystemExit(f"no such file: {args.video}")
    if args.slowdown <= 0:
        raise SystemExit("--slowdown must be positive")
    times, levels, brightness = read_video(args.video, args.crop, args.fields)
    summary = summarize(list(zip(times, map(decode, levels))), args.slowdown, args.display_hz)
    if args.av:
        audio_times, loudness = read_audio(args.video)
        summary["av"] = av_summary(times, brightness, audio_times, loudness, args.slowdown)
    print(report(summary))
    if args.json:
        with open(args.json, "w", encoding="utf-8") as f:
            json.dump(summary, f, indent=1)
    return 0


if __name__ == "__main__":
    sys.exit(main())
