#!/usr/bin/env python3
"""Earshot-inspired live stream transcription & bilingual subtitle translation engine for Zap.

Dual-track progressive design:
  - Track 1 (Zero-config default): In-process Apple Silicon mlx_whisper (warm Metal GPU,
    <250ms per chunk) or whisper-cli fallback + built-in lightweight Chinese translation
    (zero API key required).
  - Track 2 (Pro subtitle quality): Optional OpenAI-compatible LLM endpoint configured via
    `~/Library/Application Support/Zap/captions_config.json` or `ZAP_TRANSLATE_URL` /
    `ZAP_TRANSLATE_API_KEY` / `OPENAI_API_KEY`.

Supports `--stream-jsonl` for zero-latency stdout piping directly into Zap's native UI,
while also atomically writing `live_captions.json` for external inspection.
"""
from __future__ import annotations

import argparse
import collections
import json
import math
import os
import pathlib
import shutil
import signal
import ssl
import struct
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
import wave

SAMPLE_RATE = 16_000
CHANNELS = 1
SAMPLE_WIDTH = 2  # s16le

_WARM_MLX = None
_TRANSLATE_CACHE: collections.OrderedDict[str, str] = collections.OrderedDict()
_MAX_CACHE = 256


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
    user_prompt = (
        f"上一句语境：{prev_context}\n当前字幕：{text}" if prev_context else text
    )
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
        with urllib.request.urlopen(req, timeout=5) as resp:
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
            with urllib.request.urlopen(req, timeout=5.0) as resp:
                data = json.loads(resp.read().decode("utf-8"))
                if isinstance(data, list) and data:
                    # clients5 format: [["译文", "en"]] or ["译文"]
                    if isinstance(data[0], str):
                        return data[0].strip()
                    if isinstance(data[0], list) and data[0]:
                        if isinstance(data[0][0], str):
                            return data[0][0].strip()
                        # gtx format: [[["译文", "orig", ...], ...]]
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
    detail: str = "",
) -> None:
    payload = {
        "updatedAtUnix": int(time.time()),
        "status": status,
        "sourceText": source_text,
        "translatedText": translated_text,
        "detectedLang": lang,
        "targetLang": target_lang,
        "detail": detail,
        "engine": "earshot-dual-track",
    }
    if status == "live":
        try:
            tmp = output.with_suffix(".tmp")
            tmp.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf-8")
            os.replace(tmp, output)
        except Exception:
            pass
    if stream_jsonl:
        print(json.dumps(payload, ensure_ascii=False), flush=True)
    elif status == "live":
        print(
            f"[CAPTION] {source_text}"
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


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Zap Earshot Live Captions & Dual-Track Bilingual Translation Engine"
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
    parser.add_argument("--chunk-sec", type=float, default=3.2, help="Audio chunk length in seconds")
    parser.add_argument("--rms-threshold", type=float, default=0.010, help="Silence RMS gate")
    parser.add_argument("--output", default=str(default_output_path()), help="Live cue JSON path")
    parser.add_argument(
        "--stream-jsonl",
        action="store_true",
        help="Emit real-time JSONL status and cue events on stdout for Zap native UI",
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
    chunk_bytes = int(args.chunk_sec * SAMPLE_RATE * SAMPLE_WIDTH)
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    assert proc.stdout is not None

    def _handle_term(_signum: int, _frame: object) -> None:
        proc.terminate()
        raise SystemExit(0)

    signal.signal(signal.SIGTERM, _handle_term)

    prev_source = ""
    notified_listening = False
    try:
        with tempfile.TemporaryDirectory(prefix="zap-earshot-") as tmp_dir:
            wav_path = pathlib.Path(tmp_dir) / "chunk.wav"
            while True:
                buf = proc.stdout.read(chunk_bytes)
                if not buf:
                    break
                if not notified_listening:
                    notified_listening = True
                    emit_event(out_path, args.stream_jsonl, "listening", "", "", "", target_lang)
                if pcm16_rms(buf) < args.rms_threshold:
                    continue
                write_wav(wav_path, buf)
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
                    time.sleep(2.0)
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
                )
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=2)
        except subprocess.TimeoutExpired:
            proc.kill()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
