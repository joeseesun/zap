#!/usr/bin/env python3
"""Earshot-inspired live stream transcription & bilingual subtitle translation sidecar for Zap.

Taps any live IPTV / Radio HLS / MPEG-TS / HTTP audio stream via ffmpeg into 16 kHz mono PCM,
detects speech via RMS silence gating (matching crates/iptv-captions/src/audio.rs), transcribes
locally on-device with mlx_whisper (Apple Silicon GPU) or whisper-cli (whisper.cpp), optionally
translates each sentence into the target language (OpenAI-compatible / local LLM endpoint or
Earshot/Bergamot sidecar), and writes the active bilingual cue atomically to:
  ~/Library/Application Support/Zap/live_captions.json

Usage:
  python3 tools/earshot-live.py --url "https://stream.radioparadise.com/aac-320" --target zh
  python3 tools/earshot-live.py --test-wav /path/to/sample.wav --target zh
"""
from __future__ import annotations

import argparse
import json
import math
import os
import pathlib
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request
import wave

SAMPLE_RATE = 16_000
CHANNELS = 1
SAMPLE_WIDTH = 2  # s16le


def default_output_path() -> pathlib.Path:
    if sys.platform == "darwin":
        base = pathlib.Path.home() / "Library/Application Support/Zap"
    elif os.name == "nt":
        base = pathlib.Path(os.environ.get("LOCALAPPDATA", pathlib.Path.home())) / "Zap"
    else:
        base = pathlib.Path.home() / ".local/share/zap"
    base.mkdir(parents=True, exist_ok=True)
    return base / "live_captions.json"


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


def transcribe_wav(wav_path: pathlib.Path, source_lang: str, model: str) -> str:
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
            return " ".join(txt.read_text(encoding="utf-8", errors="ignore").split())
    if shutil.which("whisper-cli"):
        model_file = os.environ.get("ZAP_WHISPER_MODEL", "")
        if model_file and pathlib.Path(model_file).exists():
            cmd = [
                "whisper-cli",
                "-m",
                model_file,
                "-f",
                str(wav_path),
                "-nt",
                "-np",
            ]
            if source_lang and source_lang != "auto":
                cmd.extend(["-l", source_lang])
            res = subprocess.run(cmd, check=True, capture_output=True, text=True)
            return " ".join(res.stdout.split())
    raise RuntimeError(
        "No local ASR runner ready. Install mlx-whisper (Apple Silicon) or set ZAP_WHISPER_MODEL for whisper-cli."
    )


def translate_text(text: str, target_lang: str) -> str:
    endpoint = os.environ.get("ZAP_TRANSLATE_URL", "").strip()
    api_key = os.environ.get("ZAP_TRANSLATE_API_KEY", "").strip() or os.environ.get(
        "OPENAI_API_KEY", ""
    ).strip()
    model = os.environ.get("ZAP_TRANSLATE_MODEL", "gpt-4o-mini").strip()
    if not endpoint or not target_lang or not text.strip():
        return ""
    payload = json.dumps(
        {
            "model": model,
            "temperature": 0.1,
            "messages": [
                {
                    "role": "system",
                    "content": f"Translate the following live TV/radio caption concisely into {target_lang}. Output only the translation.",
                },
                {"role": "user", "content": text},
            ],
        }
    ).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if api_key:
        headers["Authorization"] = f"Bearer {api_key}"
    req = urllib.request.Request(endpoint, data=payload, headers=headers, method="POST")
    try:
        with urllib.request.urlopen(req, timeout=8) as resp:
            data = json.loads(resp.read().decode("utf-8"))
            return data["choices"][0]["message"]["content"].strip()
    except Exception:
        return ""


def publish_cue(output: pathlib.Path, source_text: str, translated_text: str, target_lang: str) -> None:
    payload = {
        "updatedAtUnix": int(time.time()),
        "sourceText": source_text,
        "translatedText": translated_text,
        "targetLang": target_lang,
        "engine": "earshot-local",
    }
    tmp = output.with_suffix(".tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp, output)


def main() -> int:
    parser = argparse.ArgumentParser(description="Zap Earshot Live Captions & Translation Sidecar")
    parser.add_argument("--url", help="Live TV or Radio stream URL to tap via ffmpeg")
    parser.add_argument("--test-wav", help="One-shot WAV file for local verification")
    parser.add_argument("--source", default="auto", help="Source language (auto, en, ja, zh, ...)")
    parser.add_argument("--target", default="zh", help="Target translation language (e.g. zh, en)")
    parser.add_argument(
        "--model",
        default="mlx-community/whisper-tiny",
        help="mlx_whisper model repo (default: mlx-community/whisper-tiny)",
    )
    parser.add_argument("--chunk-sec", type=float, default=4.5, help="Audio chunk length in seconds")
    parser.add_argument("--rms-threshold", type=float, default=0.012, help="Silence RMS gate")
    parser.add_argument("--output", default=str(default_output_path()), help="Live cue JSON path")
    args = parser.parse_args()

    out_path = pathlib.Path(args.output)
    out_path.parent.mkdir(parents=True, exist_ok=True)

    if args.test_wav:
        text = transcribe_wav(pathlib.Path(args.test_wav), args.source, args.model)
        translated = translate_text(text, args.target)
        publish_cue(out_path, text, translated, args.target)
        print(json.dumps({"source": text, "translated": translated, "output": str(out_path)}, ensure_ascii=False))
        return 0

    if not args.url:
        parser.error("Provide either --url or --test-wav")

    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg is required on PATH to tap live stream audio")

    cmd = [
        ffmpeg,
        "-loglevel",
        "error",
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
    chunk_bytes = int(args.chunk_sec * SAMPLE_RATE * SAMPLE_WIDTH)
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE)
    assert proc.stdout is not None
    try:
        with tempfile.TemporaryDirectory(prefix="zap-earshot-") as tmp_dir:
            wav_path = pathlib.Path(tmp_dir) / "chunk.wav"
            while True:
                buf = proc.stdout.read(chunk_bytes)
                if not buf:
                    break
                if pcm16_rms(buf) < args.rms_threshold:
                    continue
                write_wav(wav_path, buf)
                try:
                    text = transcribe_wav(wav_path, args.source, args.model)
                except Exception as exc:
                    print(f"[earshot-live] ASR error: {exc}", file=sys.stderr)
                    continue
                if not text:
                    continue
                translated = translate_text(text, args.target)
                publish_cue(out_path, text, translated, args.target)
                print(f"[CAPTION] {text}" + (f"  =>  {translated}" if translated else ""), flush=True)
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
