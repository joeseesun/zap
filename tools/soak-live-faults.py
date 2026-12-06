#!/usr/bin/env python3
"""Seeded real-player (mpv) randomized fault soak against tools/mock-live-cuts.py.

Not run in CI. Drives tools/mock-live-cuts.py with a seeded fault schedule and
launches desktop `guide_window_preview` (real libmpv) on an isolated test data
directory (and silently on Hyprland workspace 9 when available so it does not
disturb the active desktop).

Reads both the app log and mock log, prints a Markdown summary table (stalls,
median/worst seconds frozen per stall, seconds to picture after each fault
ended, peak connections, reconnect count, failure cards shown), and exits
non-zero on:
  - Invariant 1: mock peak connections > --max-connections
  - Invariant 3: two proactive in-place reconnects < 30 s apart
  - Recovery slower than --max-recovery-secs after a fault ended
"""

from __future__ import annotations

import argparse
import datetime
import json
import os
import random
import re
import shlex
import shutil
import signal
import statistics
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
MOCK_SCRIPT = REPO_ROOT / "tools" / "mock-live-cuts.py"


@dataclass
class FaultEpisode:
    index: int
    kind: str
    params: str
    started_at: float
    ended_at: float
    buffering_at: float | None = None
    reopen_at: float | None = None
    ready_at: float | None = None


def default_mpv_lib_dir() -> Path:
    for candidate in (
        REPO_ROOT / "target" / "mpv-runtime-linux" / "lib",
        REPO_ROOT.parent / "patina-iptv" / "target" / "mpv-runtime-linux" / "lib",
    ):
        if (candidate / "libmpv.so.2").exists():
            return candidate
    return REPO_ROOT / "target" / "mpv-runtime-linux" / "lib"


def default_binary() -> Path:
    return REPO_ROOT / "target" / "debug" / "examples" / "guide_window_preview"


def format_mtime(path: Path) -> str:
    ts = path.stat().st_mtime
    return datetime.datetime.fromtimestamp(ts).astimezone().strftime("%Y-%m-%d %H:%M:%S %z")


def build_schedule(seed: int, duration_secs: float) -> list[tuple[float, str, float, float | None]]:
    """Returns list of (offset_s, kind, fault_secs, rate_or_none)."""
    rng = random.Random(seed)
    schedule: list[tuple[float, str, float, float | None]] = []
    # Leave 20 s initial warmup and 25 s tail for final recovery observation.
    t = 20.0
    while t + 30.0 < duration_secs:
        kind = rng.choice(["trickle", "silent"])
        fault_secs = round(rng.uniform(15.0, 25.0), 1)
        rate = round(rng.uniform(0.03, 0.25), 3) if kind == "trickle" else None
        schedule.append((t, kind, fault_secs, rate))
        # Healthy gap >= 45 s between faults so each episode settles cleanly.
        t += fault_secs + rng.uniform(45.0, 70.0)
    return schedule


def launch_app(
    binary: Path,
    home: Path,
    mpv_lib_dir: Path,
    log_path: Path,
    pid_path: Path,
    workspace: int | None,
) -> subprocess.Popen[str] | None:
    wrapper = home / "run.sh"
    wrapper.write_text(
        "#!/usr/bin/env bash\n"
        f"export HOME={shlex.quote(str(home))}\n"
        "export IPTV_RS_AUDIO=null\n"
        f"export IPTV_RS_MPV_LIB_DIR={shlex.quote(str(mpv_lib_dir))}\n"
        f"export LD_LIBRARY_PATH={shlex.quote(str(mpv_lib_dir))}:${{LD_LIBRARY_PATH:-}}\n"
        "export RUST_LOG=info\n"
        f"echo $$ > {shlex.quote(str(pid_path))}\n"
        f"exec {shlex.quote(str(binary))} > {shlex.quote(str(log_path))} 2>&1\n",
        encoding="utf-8",
    )
    wrapper.chmod(0o755)
    if workspace is not None and shutil.which("hyprctl") is not None:
        lua = f'hl.dispatch(hl.dsp.exec_cmd("[workspace {workspace} silent] {wrapper}"))'
        subprocess.run(["hyprctl", "repl", lua], check=True, stdout=subprocess.DEVNULL)
        return None
    return subprocess.Popen([str(wrapper)], text=True)


def stop_app(proc: subprocess.Popen[str] | None, pid_path: Path) -> None:
    if pid_path.exists():
        try:
            pid = int(pid_path.read_text(encoding="utf-8").strip())
            os.kill(pid, signal.SIGTERM)
            time.sleep(0.5)
            try:
                os.kill(pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
        except (ValueError, ProcessLookupError):
            pass
    if proc is not None and proc.poll() is None:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except subprocess.TimeoutExpired:
            proc.kill()


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", type=Path, default=default_binary())
    parser.add_argument("--mpv-lib-dir", type=Path, default=default_mpv_lib_dir())
    parser.add_argument("--minutes", type=float, default=15.0)
    parser.add_argument("--seed", type=int, default=1337)
    parser.add_argument("--transport", choices=["ts", "hls"], default="ts")
    parser.add_argument("--max-connections", type=int, default=1)
    parser.add_argument("--max-recovery-secs", type=float, default=20.0)
    parser.add_argument("--port", type=int, default=18091)
    parser.add_argument("--workspace", type=int, default=9)
    return parser.parse_args()


def main() -> int:
    args = parse_args()
    binary = args.binary.resolve()
    mpv_lib_dir = args.mpv_lib_dir.resolve()
    if not binary.exists():
        print(f"error: binary not found: {binary}", file=sys.stderr)
        return 2
    if not (mpv_lib_dir / "libmpv.so.2").exists():
        print(f"error: pinned libmpv.so.2 not found in {mpv_lib_dir}", file=sys.stderr)
        return 2

    duration_secs = max(30.0, args.minutes * 60.0)
    schedule = build_schedule(args.seed, duration_secs)
    target_path = "/live/a.ts" if args.transport == "ts" else "/live/a.m3u8"

    print(f"binary: {binary} (mtime: {format_mtime(binary)})", flush=True)
    print(
        f"soak: seed={args.seed} transport={args.transport} minutes={args.minutes:.1f} "
        f"max_connections={args.max_connections} max_recovery_secs={args.max_recovery_secs:.1f} "
        f"faults={len(schedule)}",
        flush=True,
    )

    mock = subprocess.Popen(
        [
            sys.executable,
            str(MOCK_SCRIPT),
            "--port",
            str(args.port),
            "--max-connections",
            str(args.max_connections),
            "--ts-close-secs",
            "180",
            "--hls-token-secs",
            "180",
            "--alias",
            f"/ch0/index.m3u8={target_path}",
        ],
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    peak_conns = [0]
    mock_refusals = [0]
    mock_ts_opens = [0]

    def read_mock() -> None:
        assert mock.stdout is not None
        for line in mock.stdout:
            m = re.search(r"peak=(\d+)", line)
            if m:
                peak_conns[0] = max(peak_conns[0], int(m.group(1)))
            if "TS open " in line:
                mock_ts_opens[0] += 1
            if "refused" in line or "429" in line:
                mock_refusals[0] += 1

    threading.Thread(target=read_mock, daemon=True).start()
    time.sleep(5.0)

    episodes: list[FaultEpisode] = []
    stalls: list[float] = []
    proactive_times: list[float] = []
    reconnect_count = [0]
    failure_cards = [0]

    with tempfile.TemporaryDirectory(prefix=f"mpv-soak-{args.seed}-") as home_str:
        home = Path(home_str)
        env = dict(
            os.environ,
            HOME=home_str,
            IPTV_RS_AUDIO="null",
            IPTV_RS_MPV_LIB_DIR=str(mpv_lib_dir),
            LD_LIBRARY_PATH=f"{mpv_lib_dir}:{os.environ.get('LD_LIBRARY_PATH', '')}",
            RUST_LOG="info",
        )
        seed_env = dict(env, PATINA_GUIDE_WINDOW_WALKTHROUGH="1")
        subprocess.run(
            [str(binary), "seed"],
            env=seed_env,
            check=True,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        settings_path = home / ".local/share/iptv-rs/settings.json"
        settings = json.loads(settings_path.read_text(encoding="utf-8"))
        settings["playlists.max_connections"] = args.max_connections
        settings_path.write_text(json.dumps(settings), encoding="utf-8")

        log_path = home / "app.log"
        pid_path = home / "app.pid"
        log_path.touch()
        proc = launch_app(binary, home, mpv_lib_dir, log_path, pid_path, args.workspace)

        stop_tail = threading.Event()
        ready_ev = threading.Event()
        lock = threading.Lock()
        current_stall_start: list[float | None] = [None]

        def tail_log() -> None:
            with log_path.open("r", encoding="utf-8", errors="replace") as f:
                while not stop_tail.is_set():
                    line = f.readline()
                    if not line:
                        time.sleep(0.05)
                        continue
                    now = time.time()
                    line = line.rstrip()
                    with lock:
                        if not ready_ev.is_set():
                            if "state: ready" in line or "firstRender" in line:
                                ready_ev.set()
                            continue

                        if "provider throughput stalled; reopening" in line:
                            proactive_times.append(now)
                            reconnect_count[0] += 1
                        elif (
                            ("iptv live input " in line and "reopening" in line)
                            or ("iptv player 0 open:" in line and "reconnecting" in line)
                            or "iptv player 0 retry" in line
                        ):
                            reconnect_count[0] += 1

                        if "state: error" in line or "Playback failed" in line:
                            failure_cards[0] += 1

                        if "state: buffering" in line and current_stall_start[0] is None:
                            current_stall_start[0] = now
                            if episodes and episodes[-1].buffering_at is None:
                                episodes[-1].buffering_at = now

                        if (
                            episodes
                            and episodes[-1].reopen_at is None
                            and (
                                "reopening" in line
                                or ("iptv player 0 open:" in line and "reconnecting" in line)
                                or "iptv player 0 retry" in line
                            )
                        ):
                            episodes[-1].reopen_at = now

                        if "state: ready" in line or "firstRender" in line:
                            if current_stall_start[0] is not None:
                                stalls.append(now - current_stall_start[0])
                                current_stall_start[0] = None
                            if (
                                episodes
                                and episodes[-1].ready_at is None
                                and (
                                    episodes[-1].buffering_at is not None
                                    or episodes[-1].reopen_at is not None
                                )
                            ):
                                episodes[-1].ready_at = now

        threading.Thread(target=tail_log, daemon=True).start()

        try:
            if not ready_ev.wait(timeout=25.0):
                print("error: app never reached initial ready state", file=sys.stderr)
                return 1
            soak_start = time.time()
            print(f"app ready; running {duration_secs:.0f}s soak...", flush=True)

            for idx, (offset_s, kind, fault_secs, rate) in enumerate(schedule, start=1):
                wait = (soak_start + offset_s) - time.time()
                if wait > 0:
                    time.sleep(wait)
                if kind == "trickle":
                    url = f"http://127.0.0.1:{args.port}/control/trickle?secs={fault_secs}&rate={rate}"
                    params = f"secs={fault_secs},rate={rate}"
                else:
                    url = f"http://127.0.0.1:{args.port}/control/silent?secs={fault_secs}"
                    params = f"secs={fault_secs}"
                now = time.time()
                with lock:
                    episodes.append(
                        FaultEpisode(
                            index=idx,
                            kind=kind,
                            params=params,
                            started_at=now,
                            ended_at=now + fault_secs,
                        )
                    )
                urllib.request.urlopen(url, timeout=5).read()
                print(
                    f"  [{idx}/{len(schedule)}] +{offset_s:.0f}s injected {kind} ({params})",
                    flush=True,
                )

            remaining = (soak_start + duration_secs) - time.time()
            if remaining > 0:
                time.sleep(remaining)
        finally:
            stop_tail.set()
            stop_app(proc, pid_path)
            mock.terminate()
            try:
                mock.wait(timeout=5)
            except subprocess.TimeoutExpired:
                mock.kill()

    # Compute metrics.
    median_stall = statistics.median(stalls) if stalls else 0.0
    worst_stall = max(stalls) if stalls else 0.0
    after_end_recoveries: list[float] = []
    unrecovered = 0
    for ep in episodes:
        if ep.ready_at is not None:
            after_end_recoveries.append(max(0.0, ep.ready_at - ep.ended_at))
        elif ep.buffering_at is not None:
            unrecovered += 1
            after_end_recoveries.append(float("inf"))

    worst_after_end = max(after_end_recoveries) if after_end_recoveries else 0.0

    # Check invariants.
    failures: list[str] = []
    if peak_conns[0] > args.max_connections:
        failures.append(
            f"Invariant 1 failed: peak connections {peak_conns[0]} > limit {args.max_connections}"
        )
    for t1, t2 in zip(proactive_times, proactive_times[1:]):
        if t2 - t1 < 30.0:
            failures.append(
                f"Invariant 3 failed: proactive reconnects {t2 - t1:.2f}s apart (< 30 s)"
            )
    if unrecovered > 0:
        failures.append(f"Recovery failed: {unrecovered} fault(s) never returned to ready")
    if worst_after_end > args.max_recovery_secs:
        failures.append(
            f"Recovery bound failed: worst post-fault recovery {worst_after_end:.2f}s > {args.max_recovery_secs:.2f}s"
        )

    print("\n### Real-Player Soak Summary\n", flush=True)
    print(f"- Binary: `{binary}` (`mtime: {format_mtime(binary)}`)", flush=True)
    print(
        f"- Seed: `{args.seed}`, Transport: `{args.transport}`, Duration: `{args.minutes:.1f} min`, "
        f"Limit: `{args.max_connections}`\n",
        flush=True,
    )
    print("| Metric | Value |", flush=True)
    print("|---|---:|", flush=True)
    print(f"| Faults injected | {len(episodes)} |", flush=True)
    print(f"| Stalls observed | {len(stalls)} |", flush=True)
    print(f"| Seconds frozen per stall (median) | {median_stall:.2f} s |", flush=True)
    print(f"| Seconds frozen per stall (worst) | {worst_stall:.2f} s |", flush=True)
    print(
        f"| Worst seconds to picture after fault ended | {worst_after_end:.2f} s |",
        flush=True,
    )
    print(f"| Peak connections (mock) | {peak_conns[0]} |", flush=True)
    print(f"| Mock TS opens | {mock_ts_opens[0]} |", flush=True)
    print(f"| Reconnect count | {reconnect_count[0]} |", flush=True)
    print(f"| Failure cards shown | {failure_cards[0]} |", flush=True)

    print("\n| # | Fault | Params | Fault -> Buffering | Fault -> Reopen | Fault -> Ready | Post-Fault End -> Ready |", flush=True)
    print("|---:|---|---|---:|---:|---:|---:|", flush=True)
    for ep in episodes:
        b = f"{ep.buffering_at - ep.started_at:.2f} s" if ep.buffering_at else "-"
        r = f"{ep.reopen_at - ep.started_at:.2f} s" if ep.reopen_at else "-"
        ok = f"{ep.ready_at - ep.started_at:.2f} s" if ep.ready_at else "NEVER"
        post = (
            f"{max(0.0, ep.ready_at - ep.ended_at):.2f} s"
            if ep.ready_at is not None
            else ("NEVER" if ep.buffering_at is not None else "0.00 s")
        )
        print(f"| {ep.index} | {ep.kind} | `{ep.params}` | {b} | {r} | {ok} | {post} |", flush=True)

    if failures:
        print("\nFAILURES:", file=sys.stderr, flush=True)
        for msg in failures:
            print(f"  - {msg}", file=sys.stderr, flush=True)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
