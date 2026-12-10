#!/usr/bin/env python3
"""Earshot-inspired live stream transcription & bilingual subtitle translation engine for Zap.

Broadcast-Grade Lookahead Sync + Adaptive VAD Architecture:
  - Thread 1 (Audio Reader + Adaptive VAD): Continuously reads 100ms 16kHz PCM frames from
    ffmpeg with an exact monotonic sample-clock (`stream_ms`), NEVER blocking on ASR/MT.
    Uses a 200ms pre-roll ring buffer and adaptive noise-floor VAD to commit complete clauses
    at natural speech pauses (1.2s..3.8s) with exact `(startMs, endMs)` media timestamps.
  - Thread 2 (Warm Apple Silicon MLX Whisper + Dual-Track Translator): Keeps `mlx_whisper`
    warm in-process on Metal GPU (~200ms/clause) and translates into natural Simplified Chinese
    via Track 2 (optional OpenAI/DeepSeek API in `captions_config.json`) or Track 1 (fast
    zero-config free Chinese translation fallback).
  - Emits structured JSONL events on stdout (`--stream-jsonl`) with `startMs` & `endMs` so
    Zap's native `CaptionManager` aligns captions to the 4.5s lookahead-buffered video clock.
"""
from __future__ import annotations

import argparse
import collections
import json
import math
import os
import pathlib
import queue
import shutil
import signal
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import urllib.request
import wave

SAMPLE_RATE = 16_000
CHANNELS = 1
SAMPLE_WIDTH = 2  # s16le
FRAME_MS = 100
FRAME_BYTES = int(SAMPLE_RATE * SAMPLE_WIDTH * FRAME_MS / 1000)  # 3200 bytes

_WARM_MLX = None
_TRANSLATE_CACHE: collections.OrderedDict[str, str] = collections.OrderedDict()
_MAX_CACHE = 256
_STDOUT_LOCK = threading.Lock()
_NUMPY = None
_SPECTRUM_SMOOTH = [0.0] * 24


def _load_numpy():
    global _NUMPY
    if _NUMPY is None:
        try:
            import numpy as np  # type: ignore

            _NUMPY = np
        except Exception:
            _NUMPY = False
    return _NUMPY


def compute_spectrum_24(pcm: bytes) -> list[int]:
    """CAVA-inspired 24-band logarithmic FFT audio spectrum (0..100) with smooth gravity falloff."""
    global _SPECTRUM_SMOOTH
    np = _load_numpy()
    if np:
        samples = np.frombuffer(pcm, dtype=np.int16).astype(np.float32) / 32768.0
        if samples.size < 64:
            return [0] * 24
        window = np.hanning(samples.size).astype(np.float32)
        mag = np.abs(np.fft.rfft(samples * window)) / (samples.size * 0.25)
        freqs = np.fft.rfftfreq(samples.size, d=1.0 / SAMPLE_RATE)
        # 24 log-spaced frequency edges from 65 Hz to 7200 Hz
        edges = np.geomspace(65.0, 7200.0, 25)
        raw = []
        for i in range(24):
            mask = (freqs >= edges[i]) & (freqs < edges[i + 1])
            val = float(np.sqrt(np.mean(mag[mask] ** 2))) if np.any(mask) else 0.0
            # Perceptual dB compression + gentle high-frequency lift
            db = 20.0 * math.log10(max(val, 1e-5)) + 52.0 + (i * 0.45)
            norm = max(0.0, min(100.0, db * 1.95))
            raw.append(norm)
    else:
        rms = pcm16_rms(pcm)
        level = max(0.0, min(100.0, rms * 340.0))
        raw = [level * (0.45 + 0.55 * math.sin((i + 1) * 0.35) ** 2) for i in range(24)]

    out: list[int] = []
    for i in range(24):
        prev = _SPECTRUM_SMOOTH[i]
        cur = raw[i]
        # Fast attack (0.72), smooth CAVA gravity decay (0.58)
        smoothed = prev * 0.28 + cur * 0.72 if cur >= prev else prev * 0.58 + cur * 0.42
        _SPECTRUM_SMOOTH[i] = smoothed
        out.append(int(round(max(0.0, min(100.0, smoothed)))))
    return out


def emit_levels(bands: list[int], stream_jsonl: bool) -> None:
    if not stream_jsonl:
        return
    line = json.dumps({"status": "levels", "bands": bands}, separators=(",", ":"))
    with _STDOUT_LOCK:
        print(line, flush=True)


def zap_data_dir() -> pathlib.Path:
    if sys.platform == "darwin":
        base = pathlib.Path.home() / "Library/Application Support/Zap"
    elif os.name == "nt":
        base = pathlib.Path(os.environ.get("LOCALAPPDATA", pathlib.Path.home())) / "Zap"
    else:
        base = pathlib.Path.home() / ".local/share/zap"
    base.mkdir(parents=True, exist_ok=True)
    return base


def default_output_path() -> pathlib.Path:
    return zap_data_dir() / "live_captions.json"


def load_translate_config() -> dict[str, str]:
    cfg: dict[str, str] = {}
    cfg_path = zap_data_dir() / "captions_config.json"
    if cfg_path.exists():
        try:
            loaded = json.loads(cfg_path.read_text(encoding="utf-8"))
            if isinstance(loaded, dict):
                for k in ("endpoint", "apiKey", "model", "whisperModel", "targetLang"):
                    v = loaded.get(k)
                    if isinstance(v, str) and v.strip():
                        cfg[k] = v.strip()
        except Exception:
            pass
    if os.environ.get("ZAP_TRANSLATE_URL"):
        cfg["endpoint"] = os.environ["ZAP_TRANSLATE_URL"].strip()
    if os.environ.get("ZAP_TRANSLATE_API_KEY"):
        cfg["apiKey"] = os.environ["ZAP_TRANSLATE_API_KEY"].strip()
    elif os.environ.get("OPENAI_API_KEY") and "apiKey" not in cfg:
        cfg["apiKey"] = os.environ["OPENAI_API_KEY"].strip()
    if os.environ.get("ZAP_TRANSLATE_MODEL"):
        cfg["model"] = os.environ["ZAP_TRANSLATE_MODEL"].strip()
    return cfg


def pcm16_rms(pcm: bytes) -> float:
    count = len(pcm) // 2
    if count == 0:
        return 0.0
    samples = struct.unpack(f"<{count}h", pcm[: count * 2])
    mean_sq = sum((s / 32768.0) ** 2 for s in samples) / count
    return math.sqrt(mean_sq)


def write_wav(path: pathlib.Path, pcm: bytes) -> None:
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(CHANNELS)
        wf.setsampwidth(SAMPLE_WIDTH)
        wf.setframerate(SAMPLE_RATE)
        wf.writeframes(pcm)


def cjk_ratio(text: str) -> float:
    letters = [ch for ch in text if not ch.isspace()]
    if not letters:
        return 0.0
    cjk = sum(1 for ch in letters if "\u4e00" <= ch <= "\u9fff")
    return cjk / len(letters)


def init_warm_mlx() -> bool:
    global _WARM_MLX
    if _WARM_MLX is not None:
        return bool(_WARM_MLX)
    try:
        import mlx_whisper  # type: ignore

        _WARM_MLX = mlx_whisper
        return True
    except Exception:
        _WARM_MLX = False
        return False


def transcribe_wav(wav_path: pathlib.Path, source_lang: str, model: str) -> tuple[str, str]:
    if init_warm_mlx():
        kwargs: dict[str, object] = {
            "path_or_hf_repo": model,
            "condition_on_previous_text": False,
            "no_speech_threshold": 0.6,
        }
        if source_lang and source_lang != "auto":
            kwargs["language"] = source_lang
        res = _WARM_MLX.transcribe(str(wav_path), **kwargs)
        text = " ".join(str(res.get("text", "")).split())
        lang = str(res.get("language", source_lang or "")).strip()
        return text, lang

    if shutil.which("mlx_whisper"):
        cmd = [
            "mlx_whisper",
            str(wav_path),
            "--model",
            model,
            "--output-format",
            "txt",
            "--output-dir",
            str(wav_path.parent),
        ]
        if source_lang and source_lang != "auto":
            cmd.extend(["--language", source_lang])
        subprocess.run(cmd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        txt = wav_path.with_suffix(".txt")
        if txt.exists():
            return " ".join(txt.read_text(encoding="utf-8", errors="ignore").split()), source_lang

    if shutil.which("whisper-cli"):
        model_file = os.environ.get("ZAP_WHISPER_MODEL", "")
        if model_file and pathlib.Path(model_file).exists():
            cmd = ["whisper-cli", "-m", model_file, "-f", str(wav_path), "-nt", "-np"]
            if source_lang and source_lang != "auto":
                cmd.extend(["-l", source_lang])
            res = subprocess.run(cmd, check=True, capture_output=True, text=True)
            return " ".join(res.stdout.split()), source_lang

    raise RuntimeError("未检测到本机语音模型（请安装 mlx-whisper 或配置 whisper-cli）")


def _translate_via_llm(
    text: str, prev_context: str, target_lang: str, cfg: dict[str, str]
) -> str:
    endpoint = cfg.get("endpoint", "")
    api_key = cfg.get("apiKey", "")
    model = cfg.get("model", "gpt-4o-mini")
    if not endpoint:
        return ""
    user_prompt = f"上一句语境：{prev_context}\n当前字幕：{text}" if prev_context else text
    payload = json.dumps(
        {
            "model": model,
            "temperature": 0.1,
            "messages": [
                {
                    "role": "system",
                    "content": (
                        f"你是专业影视字幕组译者。请把直播语音精准、简练、自然地译为"
                        f"{'简体中文' if target_lang.startswith('zh') else target_lang}。"
                        "只输出译文本身，不要解释。"
                    ),
                },
                {"role": "user", "content": user_prompt},
            ],
        }
    ).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if api_key:
        headers["Authorization"] = f"Bearer {api_key}"
    req = urllib.request.Request(endpoint, data=payload, headers=headers, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=4.5) as resp:
            data = json.loads(resp.read().decode("utf-8"))
            return data["choices"][0]["message"]["content"].strip()
    except Exception:
        return ""


def _translate_free_fallback(text: str, target_lang: str) -> str:
    tl = "zh-CN" if target_lang.lower() in ("zh", "zh-cn", "zh-hans") else target_lang
    q = urllib.parse.quote(text)
    endpoints = [
        f"https://clients5.google.com/translate_a/t?client=dict-chrome-ex&sl=auto&tl={tl}&q={q}",
        f"https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl={tl}&dt=t&q={q}",
    ]
    for url in endpoints:
        req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
        try:
            with urllib.request.urlopen(req, timeout=4.5) as resp:
                data = json.loads(resp.read().decode("utf-8"))
                if isinstance(data, list) and data:
                    if isinstance(data[0], str):
                        return data[0].strip()
                    if isinstance(data[0], list) and data[0]:
                        if isinstance(data[0][0], str):
                            return data[0][0].strip()
                        parts = [
                            seg[0]
                            for seg in data[0]
                            if isinstance(seg, list) and seg and isinstance(seg[0], str)
                        ]
                        joined = "".join(parts).strip()
                        if joined:
                            return joined
        except Exception:
            continue
    return ""


def translate_text(
    text: str, prev_context: str, target_lang: str, cfg: dict[str, str]
) -> str:
    clean = text.strip()
    if not clean or not target_lang:
        return ""
    if target_lang.lower().startswith("zh") and cjk_ratio(clean) >= 0.35:
        return clean
    cache_key = f"{target_lang}::{clean}"
    if cache_key in _TRANSLATE_CACHE:
        _TRANSLATE_CACHE.move_to_end(cache_key)
        return _TRANSLATE_CACHE[cache_key]
    translated = _translate_via_llm(clean, prev_context, target_lang, cfg)
    if not translated:
        translated = _translate_free_fallback(clean, target_lang)
    if translated:
        _TRANSLATE_CACHE[cache_key] = translated
        if len(_TRANSLATE_CACHE) > _MAX_CACHE:
            _TRANSLATE_CACHE.popitem(last=False)
    return translated


def emit_event(
    output: pathlib.Path,
    stream_jsonl: bool,
    status: str,
    source_text: str,
    translated_text: str,
    lang: str,
    target_lang: str,
    start_ms: int = 0,
    end_ms: int = 0,
    detail: str = "",
) -> None:
    payload = {
        "updatedAtUnix": int(time.time()),
        "status": status,
        "startMs": start_ms,
        "endMs": end_ms,
        "sourceText": source_text,
        "translatedText": translated_text,
        "detectedLang": lang,
        "targetLang": target_lang,
        "detail": detail,
        "engine": "earshot-vad-sync",
    }
    if status == "live":
        try:
            tmp = output.with_suffix(".tmp")
            tmp.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
            os.replace(tmp, output)
        except Exception:
            pass
    if stream_jsonl:
        with _STDOUT_LOCK:
            print(json.dumps(payload, ensure_ascii=False), flush=True)
    elif status == "live":
        print(
            f"[+{start_ms/1000:.1f}s..{end_ms/1000:.1f}s] {source_text}"
            + (f"  =>  {translated_text}" if translated_text else ""),
            flush=True,
        )


def is_hallucination(text: str) -> bool:
    low = text.strip().lower().strip(".!?。！？,， ")
    return not low or low in {
        "thank you",
        "thanks for watching",
        "thank you for watching",
        "subscribe",
        "you",
        "bye",
        "mbc",
        "subtitles by",
        "谢谢观看",
        "请不吝点赞",
    }


def vad_reader_loop(
    stdout_pipe,
    segment_queue: queue.Queue,
    base_rms: float,
    min_speech_ms: int,
    max_speech_ms: int,
    pause_commit_ms: int,
    on_first_audio,
    on_levels,
    stop_event: threading.Event,
) -> None:
    """Continuously reads 100ms PCM frames, tracks exact sample clock, and segments via VAD."""
    pre_roll: collections.deque[tuple[int, bytes]] = collections.deque(maxlen=2)  # 200ms pre-roll
    active_frames: list[tuple[int, float, bytes]] = []
    in_speech = False
    silence_ms = 0
    speech_start_ms = 0
    stream_ms = 0
    noise_floor = max(0.003, base_rms * 0.5)
    first_notified = False

    def enqueue_segment(frames: list[tuple[int, float, bytes]], start_ms: int, end_ms: int) -> None:
        pcm = b"".join(f[2] for f in frames)
        if not pcm:
            return
        try:
            segment_queue.put_nowait((start_ms, end_ms, pcm))
        except queue.Full:
            try:
                segment_queue.get_nowait()
            except queue.Empty:
                pass
            try:
                segment_queue.put_nowait((start_ms, end_ms, pcm))
            except queue.Full:
                pass

    while not stop_event.is_set():
        frame = stdout_pipe.read(FRAME_BYTES)
        if not frame or len(frame) < FRAME_BYTES:
            break
        if not first_notified:
            first_notified = True
            on_first_audio()

        if on_levels is not None:
            on_levels(compute_spectrum_24(frame))

        rms = pcm16_rms(frame)
        threshold = max(base_rms, noise_floor * 2.2)
        is_voice = rms >= threshold

        if not in_speech:
            if not is_voice:
                # Slowly track ambient floor during non-speech.
                noise_floor = noise_floor * 0.94 + rms * 0.06
                pre_roll.append((stream_ms, frame))
            else:
                in_speech = True
                silence_ms = 0
                active_frames = [(t, 0.0, b) for t, b in pre_roll]
                speech_start_ms = active_frames[0][0] if active_frames else stream_ms
                active_frames.append((stream_ms, rms, frame))
                pre_roll.clear()
        else:
            active_frames.append((stream_ms, rms, frame))
            speech_dur_ms = (stream_ms + FRAME_MS) - speech_start_ms
            if is_voice:
                silence_ms = 0
            else:
                silence_ms += FRAME_MS

            if speech_dur_ms >= min_speech_ms and silence_ms >= pause_commit_ms:
                # Clean natural phrase boundary!
                enqueue_segment(active_frames, speech_start_ms, stream_ms + FRAME_MS)
                active_frames = []
                in_speech = False
                silence_ms = 0
            elif speech_dur_ms >= max_speech_ms:
                # Continuous fast speech: cut at quietest energy dip in last 400ms (4 frames).
                tail_start = max(1, len(active_frames) - 4)
                dip_idx = min(
                    range(tail_start, len(active_frames)),
                    key=lambda idx: active_frames[idx][1],
                )
                commit_part = active_frames[: dip_idx + 1]
                carry_part = active_frames[max(0, dip_idx - 1) :]  # 200ms soft overlap
                commit_end = commit_part[-1][0] + FRAME_MS
                enqueue_segment(commit_part, speech_start_ms, commit_end)
                active_frames = carry_part
                speech_start_ms = active_frames[0][0]
                silence_ms = 0

        stream_ms += FRAME_MS

    if active_frames and (stream_ms - speech_start_ms) >= 600:
        enqueue_segment(active_frames, speech_start_ms, stream_ms)
    try:
        segment_queue.put_nowait(None)
    except queue.Full:
        pass


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Zap Earshot Live Captions & Broadcast-Grade VAD Sync Engine"
    )
    parser.add_argument("--url", help="Live TV or Radio stream URL to tap via ffmpeg")
    parser.add_argument("--test-wav", help="One-shot WAV file for local verification")
    parser.add_argument("--source", default="auto", help="Source language (auto, en, ja, zh, ...)")
    parser.add_argument("--target", default="zh", help="Target translation language (default: zh)")
    parser.add_argument(
        "--model",
        default="mlx-community/whisper-tiny",
        help="mlx_whisper model repo (default: mlx-community/whisper-tiny)",
    )
    parser.add_argument("--rms-threshold", type=float, default=0.010, help="Base VAD RMS floor")
    parser.add_argument("--min-speech-ms", type=int, default=1200, help="Minimum clause length (ms)")
    parser.add_argument("--max-speech-ms", type=int, default=3400, help="Maximum clause length (ms)")
    parser.add_argument("--pause-ms", type=int, default=260, help="Natural silence commit pause (ms)")
    parser.add_argument("--output", default=str(default_output_path()), help="Live cue JSON path")
    parser.add_argument(
        "--stream-jsonl",
        action="store_true",
        help="Emit real-time JSONL status and PTS-stamped cue events on stdout for Zap native UI",
    )
    args = parser.parse_args()

    cfg = load_translate_config()
    model = cfg.get("whisperModel", args.model)
    target_lang = cfg.get("targetLang", args.target)
    out_path = pathlib.Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    if args.test_wav:
        text, lang = transcribe_wav(pathlib.Path(args.test_wav), args.source, model)
        translated = translate_text(text, "", target_lang, cfg)
        emit_event(out_path, args.stream_jsonl, "live", text, translated, lang, target_lang)
        return 0

    if not args.url:
        parser.error("Provide either --url or --test-wav")

    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        emit_event(
            out_path,
            args.stream_jsonl,
            "error",
            "",
            "",
            "",
            target_lang,
            detail="未检测到 ffmpeg（请运行 brew install ffmpeg）",
        )
        return 1

    emit_event(out_path, args.stream_jsonl, "loading", "", "", "", target_lang)
    # Warm up Apple Silicon MLX Metal shaders & weights BEFORE starting ffmpeg so
    # even the very first spoken clause finishes well inside the 4.5s lookahead buffer.
    if init_warm_mlx():
        try:
            with tempfile.TemporaryDirectory(prefix="zap-warmup-") as warm_dir:
                warm_wav = pathlib.Path(warm_dir) / "warm.wav"
                write_wav(warm_wav, b"\x00" * (SAMPLE_RATE * SAMPLE_WIDTH // 5))
                transcribe_wav(warm_wav, args.source, model)
        except Exception:
            pass

    cmd = [
        ffmpeg,
        "-loglevel",
        "error",
        "-user_agent",
        "Mozilla/5.0",
        "-reconnect",
        "1",
        "-reconnect_streamed",
        "1",
        "-i",
        args.url,
        "-vn",
        "-ac",
        str(CHANNELS),
        "-ar",
        str(SAMPLE_RATE),
        "-f",
        "s16le",
        "pipe:1",
    ]
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    assert proc.stdout is not None

    stop_event = threading.Event()

    def _handle_term(_signum: int, _frame: object) -> None:
        stop_event.set()
        proc.terminate()
        raise SystemExit(0)

    signal.signal(signal.SIGTERM, _handle_term)

    seg_queue: queue.Queue = queue.Queue(maxsize=8)

    def _on_first_audio() -> None:
        emit_event(out_path, args.stream_jsonl, "listening", "", "", "", target_lang)

    def _on_levels(bands: list[int]) -> None:
        emit_levels(bands, args.stream_jsonl)

    reader_thread = threading.Thread(
        target=vad_reader_loop,
        args=(
            proc.stdout,
            seg_queue,
            args.rms_threshold,
            args.min_speech_ms,
            args.max_speech_ms,
            args.pause_ms,
            _on_first_audio,
            _on_levels,
            stop_event,
        ),
        daemon=True,
    )
    reader_thread.start()

    prev_source = ""
    try:
        with tempfile.TemporaryDirectory(prefix="zap-earshot-") as tmp_dir:
            wav_path = pathlib.Path(tmp_dir) / "chunk.wav"
            while not stop_event.is_set():
                try:
                    item = seg_queue.get(timeout=0.5)
                except queue.Empty:
                    if not reader_thread.is_alive():
                        break
                    continue
                if item is None:
                    break
                start_ms, end_ms, pcm = item
                write_wav(wav_path, pcm)
                try:
                    text, lang = transcribe_wav(wav_path, args.source, model)
                except Exception as exc:
                    emit_event(
                        out_path,
                        args.stream_jsonl,
                        "error",
                        "",
                        "",
                        "",
                        target_lang,
                        detail=str(exc)[:140],
                    )
                    time.sleep(1.5)
                    continue
                if is_hallucination(text):
                    continue
                translated = translate_text(text, prev_source, target_lang, cfg)
                prev_source = text
                emit_event(
                    out_path,
                    args.stream_jsonl,
                    "live",
                    text,
                    translated,
                    lang,
                    target_lang,
                    start_ms=start_ms,
                    end_ms=end_ms,
                )
    finally:
        stop_event.set()
        proc.terminate()
        try:
            proc.wait(timeout=2)
        except subprocess.TimeoutExpired:
            proc.kill()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
