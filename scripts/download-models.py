#!/usr/bin/env python3
"""Download and verify pinned Telegram TinyASR models for offline bundling."""

from __future__ import annotations

import argparse
import gzip
import hashlib
import os
import pathlib
import shutil
import sys
import urllib.request

TINYASR_COMMIT = "c2e03f26442ab2e4b9e14c3919a85eede2f86d84"
BASE_URL = f"https://raw.githubusercontent.com/dkaraush/tinyasr/{TINYASR_COMMIT}/models/"

MODELS = [
    {
        "gz": "fa.tzf.gz",
        "out": "fa.tzf",
        "size": 35815700,
        "sha256": "aaec798b1752cac92070a21f76ade1eb5773d118990345006f92891978a81514",
    },
    {
        "gz": "en-ru-uk.tzf.gz",
        "out": "en-ru-uk.tzf",
        "size": 33400935,
        "sha256": "5215d4e6c90b9c119f1267862d83833ba5b6ea9c28c5df4ebefe4265e26f2f53",
    },
    {
        "gz": "silero_vad.onnx.gz",
        "out": "silero_vad.onnx",
        "size": 1936861,
        "sha256": "4f4fd094f7d05a852d037c5c190c91fd2c0b87047f4f788da63ad7322e7fbc13",
    },
    {
        "gz": "tinylid.bin.gz",
        "out": "tinylid.bin",
        "size": 3878012,
        "sha256": "3c5a84e8ef21c8245f07a9fe1f3ea2c0bf1366b2a2db7ecc26668d491ecf8e79",
    },
    {
        "gz": "tinypar.tpar.gz",
        "out": "tinypar.tpar",
        "size": 714848,
        "sha256": "e8b35212b43fd673de7fd86ced813fe44a2b126132a52b1c394d227e04917f4c",
    },
]


def sha256_file(path: pathlib.Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def ensure_gz(entry: dict, cache_dir: pathlib.Path) -> pathlib.Path:
    cache_dir.mkdir(parents=True, exist_ok=True)
    gz_path = cache_dir / entry["gz"]
    if gz_path.is_file() and gz_path.stat().st_size == entry["size"]:
        if sha256_file(gz_path) == entry["sha256"]:
            print(f"[cache ok] {entry['gz']}", flush=True)
            return gz_path
        gz_path.unlink()

    url = BASE_URL + entry["gz"]
    tmp_path = gz_path.with_suffix(gz_path.suffix + ".part")
    print(f"[download] {url}", flush=True)
    req = urllib.request.Request(url, headers={"User-Agent": "VoiceTyper-Model-Fetcher/2.0"})
    with urllib.request.urlopen(req, timeout=180) as resp, tmp_path.open("wb") as out:
        shutil.copyfileobj(resp, out, length=1024 * 1024)

    actual_size = tmp_path.stat().st_size
    if actual_size != entry["size"]:
        tmp_path.unlink(missing_ok=True)
        raise RuntimeError(
            f"Size mismatch for {entry['gz']}: expected {entry['size']}, got {actual_size}"
        )

    actual_hash = sha256_file(tmp_path)
    if actual_hash != entry["sha256"]:
        tmp_path.unlink(missing_ok=True)
        raise RuntimeError(
            f"SHA-256 mismatch for {entry['gz']}: expected {entry['sha256']}, got {actual_hash}"
        )

    tmp_path.replace(gz_path)
    print(f"[verified] {entry['gz']} ({actual_size} bytes)", flush=True)
    return gz_path


def extract_model(gz_path: pathlib.Path, out_path: pathlib.Path) -> None:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_out = out_path.with_suffix(out_path.suffix + ".tmp")
    with gzip.open(gz_path, "rb") as src, tmp_out.open("wb") as dst:
        shutil.copyfileobj(src, dst, length=1024 * 1024)
    tmp_out.replace(out_path)
    print(f"[ready]    {out_path} ({out_path.stat().st_size} bytes)", flush=True)


def main() -> int:
    repo_root = pathlib.Path(__file__).resolve().parent.parent
    default_dest = repo_root / "src-tauri" / "resources" / "models"
    default_cache = pathlib.Path(
        os.environ.get("VOICETYPER_MODEL_CACHE", repo_root / ".cache" / "models")
    )

    parser = argparse.ArgumentParser(description="Download pinned TinyASR models.")
    parser.add_argument("--dest", type=pathlib.Path, default=default_dest)
    parser.add_argument("--cache", type=pathlib.Path, default=default_cache)
    args = parser.parse_args()

    args.dest.mkdir(parents=True, exist_ok=True)
    for entry in MODELS:
        gz_path = ensure_gz(entry, args.cache)
        out_path = args.dest / entry["out"]
        if not out_path.is_file() or out_path.stat().st_size == 0:
            extract_model(gz_path, out_path)
        else:
            print(f"[exists]   {out_path} ({out_path.stat().st_size} bytes)", flush=True)

    print("All TinyASR models are ready.", flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
