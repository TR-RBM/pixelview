"""Measures the startup time and the peak memory use of pixelview.

Usage: python3 tests/measure.py BINARY DISPLAY [--runs N] [--out FILE.tsv] [--folder] [NAME_PART ...]

Each image is opened through a link in a folder of its own, so that the viewer finds no other
image to load ahead and the memory is that of the one image. With --folder the image is opened
where it lies, among its neighbours.

The time runs from just before the process is started (CLOCK_MONOTONIC, read in this script) to
the moment the viewer has given the finished frame to the display server, which it reports with
--timing on the same clock. Without an image this is the first drawn empty window, with an image
the first frame that shows the whole image. The peak memory use is the resident set size high
water mark (VmHWM in /proc/PID/status), read by the viewer at that moment and read again by this
script after the viewer has been idle for a while.
"""

import argparse
import csv
import os
import statistics
import sys
import tempfile
import time
from pathlib import Path

import drive

IMAGES = Path(__file__).resolve().parent / "images"
IDLE_SECONDS = 0.4


def peak_rss_kb(pid):
    try:
        with open("/proc/{}/status".format(pid), encoding="utf-8") as status:
            for line in status:
                if line.startswith("VmHWM:"):
                    return int(line.split()[1])
    except OSError:
        return None
    return None


def run_once(binary, display, path, work, alone):
    config = tempfile.mkdtemp(dir=work)
    if path and alone:
        link = Path(tempfile.mkdtemp(dir=work)) / path.name
        os.symlink(path, link)
        path = link
    arguments = [str(path)] if path else []
    viewer = drive.Viewer(binary, arguments, display, config)
    try:
        event = viewer.wait_event("image" if path else "window", timeout=60.0)
        if event is None:
            return None
        elapsed_ms = (int(event["t_ns"]) - viewer.started_ns) / 1e6
        time.sleep(IDLE_SECONDS)
        return elapsed_ms, int(event["peak_rss_kb"]), peak_rss_kb(viewer.process.pid)
    finally:
        viewer.close()


def measure(binary, display, path, runs, work, alone):
    results = [run_once(binary, display, path, work, alone) for _ in range(runs)]
    results = [result for result in results if result]
    if not results:
        return None
    times = sorted(result[0] for result in results)
    return {
        "median_ms": statistics.median(times),
        "min_ms": times[0],
        "max_ms": times[-1],
        "rss_drawn_kb": max(result[1] for result in results),
        "rss_idle_kb": max(result[2] or 0 for result in results),
        "runs": len(results),
    }


def cases(parts):
    with open(IMAGES / "manifest.tsv", encoding="utf-8", newline="") as source:
        rows = list(csv.DictReader(source, delimiter="\t"))
    chosen = [row for row in rows if row["path"].split("/")[-1].startswith("photo-")]
    chosen.sort(key=lambda row: (int(row["width"]) * int(row["height"]), row["path"]))
    yield "no image", None, "-", 0
    for row in chosen:
        if parts and not any(part in row["path"] for part in parts):
            continue
        size = "{} x {} px".format(row["width"], row["height"])
        yield row["path"], IMAGES / row["path"], size, int(row["bytes"])


def main():
    parser = argparse.ArgumentParser(description="Measure the startup time and the peak memory use of pixelview.")
    parser.add_argument("binary")
    parser.add_argument("display")
    parser.add_argument("parts", nargs="*")
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--out")
    parser.add_argument("--folder", action="store_true", help="open each image among its neighbours")
    options = parser.parse_args()
    lines = [["image", "size", "file_bytes", "median_ms", "min_ms", "max_ms", "peak_rss_drawn_kb", "peak_rss_idle_kb", "runs"]]
    with tempfile.TemporaryDirectory() as work:
        for name, path, size, file_bytes in cases(options.parts):
            if path and not path.is_file():
                print("missing", name, file=sys.stderr)
                continue
            result = measure(options.binary, options.display, path, options.runs, work, not options.folder)
            if result is None:
                print("no result", name, file=sys.stderr)
                continue
            lines.append([
                name, size, str(file_bytes),
                "{:.1f}".format(result["median_ms"]), "{:.1f}".format(result["min_ms"]), "{:.1f}".format(result["max_ms"]),
                str(result["rss_drawn_kb"]), str(result["rss_idle_kb"]), str(result["runs"]),
            ])
            print("\t".join(lines[-1]), flush=True)
    if options.out:
        with open(options.out, "w", encoding="utf-8", newline="") as target:
            csv.writer(target, delimiter="\t", lineterminator="\n").writerows(lines)
    return 0


if __name__ == "__main__":
    sys.exit(main())
