#!/usr/bin/env python3
"""
[INPUT]: depends on Python 3 stdlib (gzip, hashlib, json, os, pathlib, shutil, subprocess, sys, urllib, zipfile) and optional env ZAP_FFMPEG_BIN.
[OUTPUT]: fetches, SHA-256 verifies, extracts, and writes license notices for pinned static FFmpeg binaries (macos-arm64 / windows-x64 / linux-x64).
[POS]: shared build-time static FFmpeg fetcher called by tools/package-macos.sh and tools/package-windows.ps1.
[PROTOCOL]: Update this header on change, then check AGENTS.md
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import tempfile
import urllib.request
import zipfile


PINNED = {
    "macos-arm64": {
        "binary": "ffmpeg",
        "version": "9.1",
        "format": "zip",
        "url": "https://ffmpeg.martin-riedl.de/download/macos/arm64/1795207104_9.1/ffmpeg.zip",
        "archive_sha256": "1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1",
        "binary_sha256": "bc18dd239c4e699e080f0d92d3707004a160da54e12f8d4946e4145080143d40",
        "license": "GPL-3.0-or-later",
        "provider": "Martin Riedl static macOS arm64 FFmpeg release build (GPLv3, no nonfree)",
        "source_url": "https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz",
        "provider_url": "https://ffmpeg.martin-riedl.de/",
    },
    "windows-x64": {
        "binary": "ffmpeg.exe",
        "version": "6.1.1-essentials_build",
        "format": "gz",
        "url": "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-win32-x64.gz",
        "archive_sha256": "8883a3dffbd0a16cf4ef95206ea05283f78908dbfb118f73c83f4951dcc06d77",
        "binary_sha256": "04e1307997530f9cf2fe35cba2ca7e8875ca91da02f89d6c7243df819c94ad00",
        "license": "GPL-3.0-or-later",
        "provider": "Gyan.dev FFmpeg 6.1.1-essentials static win64 build via eugeneware/ffmpeg-static (GPLv3)",
        "source_url": "https://github.com/FFmpeg/FFmpeg/commit/e38092ef93",
        "provider_url": "https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1",
    },
    "linux-x64": {
        "binary": "ffmpeg",
        "version": "7.0.2",
        "format": "gz",
        "url": "https://github.com/eugeneware/ffmpeg-static/releases/download/b6.1.1/ffmpeg-linux-x64.gz",
        "archive_sha256": "bfe8a8fc511530457b528c48d77b5737527b504a3797a9bc4866aeca69c2dffa",
        "binary_sha256": "e7e7fb30477f717e6f55f9180a70386c62677ef8a4d4d1a5d948f4098aa3eb99",
        "license": "GPL-3.0-or-later",
        "provider": "John Van Sickle static linux amd64 FFmpeg 7.0.2 build via eugeneware/ffmpeg-static (GPLv3)",
        "source_url": "https://ffmpeg.org/releases/ffmpeg-7.0.2.tar.xz",
        "provider_url": "https://github.com/eugeneware/ffmpeg-static/releases/tag/b6.1.1",
    },
}

MACOS_SYSTEM_PREFIXES = ("/usr/lib/", "/System/Library/Frameworks/")


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while chunk := handle.read(1024 * 1024):
            digest.update(chunk)
    return digest.hexdigest()


def verify_macos_self_contained(binary: Path) -> None:
    """Reject any macOS ffmpeg binary that dynamically links Homebrew or non-system dylibs."""
    if sys.platform != "darwin":
        return
    out = subprocess.check_output(["otool", "-L", str(binary)], text=True)
    for line in out.splitlines()[1:]:
        ref = line.strip().split(" (compatibility")[0]
        if not ref.startswith(MACOS_SYSTEM_PREFIXES):
            raise SystemExit(
                f"refusing non-self-contained macOS ffmpeg ({binary}): links {ref}"
            )
    arch = subprocess.check_output(["file", str(binary)], text=True)
    if "arm64" not in arch:
        raise SystemExit(f"expected arm64 macOS ffmpeg binary, got: {arch.strip()}")


def write_notices(dest: Path, platform: str, spec: dict[str, str], binary_sha: str, override: str | None) -> None:
    notices = dest / "notices"
    notices.mkdir(parents=True, exist_ok=True)
    notice_text = (
        f"Bundled Static FFmpeg CLI ({platform})\n"
        f"=====================================\n\n"
        f"Version:  {spec['version']}\n"
        f"License:  {spec['license']} (compatible with Zap's AGPL-3.0-only under GPLv3/AGPLv3 Section 13)\n"
        f"Provider: {spec['provider']}\n"
        f"Origin:   {override if override else spec['url']}\n"
        f"Source:   {spec['source_url']}\n"
        f"Details:  {spec['provider_url']}\n"
        f"SHA-256:  {binary_sha}\n\n"
        "Zap invokes this standalone static FFmpeg executable solely for live audio PCM extraction\n"
        "(16 kHz mono s16le for real-time captions and 24-band FFT spectrum) and local HLS stream\n"
        "teeing for PTS-locked subtitle synchronization. Full GPL-3.0 license text is available at\n"
        "https://www.gnu.org/licenses/gpl-3.0.txt and corresponding FFmpeg source code at the\n"
        "upstream URL above.\n"
    )
    (notices / "NOTICE.txt").write_text(notice_text, encoding="utf-8")


def download(url: str, destination: Path) -> None:
    req = urllib.request.Request(url, headers={"User-Agent": "Zap-Packager/1.0"})
    with urllib.request.urlopen(req, timeout=180) as response, destination.open("wb") as out:
        shutil.copyfileobj(response, out, length=1024 * 1024)


def extract_binary(archive: Path, fmt: str, binary_name: str, target: Path) -> None:
    tmp = target.with_suffix(".tmp")
    if fmt == "zip":
        with zipfile.ZipFile(archive, "r") as zf:
            member = next(
                (info for info in zf.infolist() if not info.is_dir() and Path(info.filename).name == binary_name),
                None,
            )
            if member is None:
                raise SystemExit(f"archive {archive} does not contain {binary_name}")
            with zf.open(member, "r") as src, tmp.open("wb") as dst:
                shutil.copyfileobj(src, dst, length=1024 * 1024)
    elif fmt == "gz":
        with gzip.open(archive, "rb") as src, tmp.open("wb") as dst:
            shutil.copyfileobj(src, dst, length=1024 * 1024)
    else:
        raise SystemExit(f"unsupported archive format: {fmt}")
    tmp.replace(target)


def main() -> int:
    parser = argparse.ArgumentParser(description="Fetch and verify a pinned static FFmpeg binary.")
    parser.add_argument("--platform", required=True, choices=sorted(PINNED.keys()))
    parser.add_argument("--dest", required=True, type=Path)
    args = parser.parse_args()

    spec = PINNED[args.platform]
    dest: Path = args.dest.resolve()
    dest.mkdir(parents=True, exist_ok=True)
    binary = dest / spec["binary"]

    override = os.environ.get("ZAP_FFMPEG_BIN", "").strip()
    if override:
        src = Path(override).expanduser().resolve()
        if not src.is_file():
            raise SystemExit(f"ZAP_FFMPEG_BIN does not exist: {src}")
        shutil.copyfile(src, binary)
        if args.platform != "windows-x64":
            binary.chmod(0o755)
        if args.platform == "macos-arm64":
            verify_macos_self_contained(binary)
        actual = sha256_file(binary)
        write_notices(dest, args.platform, spec, actual, str(src))
        print(f"ffmpeg ({args.platform}): copied override {src} -> {binary}")
        return 0

    if binary.is_file() and sha256_file(binary) == spec["binary_sha256"]:
        if args.platform != "windows-x64":
            binary.chmod(binary.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
        if args.platform == "macos-arm64":
            verify_macos_self_contained(binary)
        write_notices(dest, args.platform, spec, spec["binary_sha256"], None)
        print(f"ffmpeg ({args.platform}): cached and verified at {binary}")
        return 0

    print(f"ffmpeg ({args.platform}): fetching {spec['url']} ...", file=sys.stderr)
    with tempfile.TemporaryDirectory(prefix="zap-ffmpeg-") as tmpdir:
        archive = Path(tmpdir) / f"ffmpeg.{spec['format']}"
        download(spec["url"], archive)
        archive_sha = sha256_file(archive)
        if archive_sha != spec["archive_sha256"]:
            raise SystemExit(
                f"ffmpeg archive SHA-256 mismatch for {args.platform}: "
                f"expected {spec['archive_sha256']}, got {archive_sha}"
            )
        extract_binary(archive, spec["format"], spec["binary"], binary)

    if args.platform != "windows-x64":
        binary.chmod(0o755)
    actual_sha = sha256_file(binary)
    if actual_sha != spec["binary_sha256"]:
        binary.unlink(missing_ok=True)
        raise SystemExit(
            f"ffmpeg binary SHA-256 mismatch for {args.platform}: "
            f"expected {spec['binary_sha256']}, got {actual_sha}"
        )
    if args.platform == "macos-arm64":
        verify_macos_self_contained(binary)
    write_notices(dest, args.platform, spec, actual_sha, None)
    print(f"ffmpeg ({args.platform}): ready at {binary}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
