"""Run the Release world-generation probes on Windows (requires psutil)."""

import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
import json
import math
import os
from pathlib import Path
import statistics
import subprocess
import time

import psutil

from run import VideoMemory


ROOT = Path(__file__).resolve().parents[2]
RADII = (128, 256, 512, 1024)
THREADS = (1, 4, 8, 16)


class PdhGpu:
    """Measure the busiest GPU engine used by this process and its local bytes."""

    def __init__(self):
        self.memory = VideoMemory()
        self.engines = w.HANDLE()
        if self.memory.query:
            self.memory.api.PdhAddEnglishCounterW(
                self.memory.query, c.c_wchar_p(r"\GPU Engine(*)\Utilization Percentage"),
                c.c_size_t(0), c.byref(self.engines),
            )

    def sample(self, pid):
        local = self.memory.sample(pid)
        if not self.engines:
            return local, None
        size, count = w.DWORD(), w.DWORD()
        call = self.memory.api.PdhGetFormattedCounterArrayW
        flag = 0x200  # PDH_FMT_DOUBLE
        call(self.engines, flag, c.byref(size), c.byref(count), None)
        if not size.value:
            return local, None
        buffer = c.create_string_buffer(size.value)
        if call(self.engines, flag, c.byref(size), c.byref(count), buffer):
            return local, None

        class Value(c.Structure):
            _fields_ = [("status", w.DWORD), ("percentage", c.c_double)]

        class Item(c.Structure):
            _fields_ = [("name", w.LPWSTR), ("value", Value)]

        items = c.cast(buffer, c.POINTER(Item * count.value)).contents
        engines = [item.value.percentage for item in items
                   if item.name.startswith(f"pid_{pid}_") and item.value.status in (0, 1)]
        return local, max(engines, default=None)

    def close(self):
        self.memory.close()


def run_probe(command, folder, timeout, is_client):
    folder.mkdir(parents=True, exist_ok=False)
    samples = []
    start = time.perf_counter()
    gpu = PdhGpu() if is_client else None
    try:
        with (folder / "client.log").open("wb") as log, subprocess.Popen(
            command, stdout=log, stderr=subprocess.STDOUT, cwd=folder,
            env={**os.environ, "WGPU_BACKEND": "dx12"},
        ) as child:
            process = psutil.Process(child.pid)
            process.cpu_percent()
            while child.poll() is None:
                elapsed = time.perf_counter() - start
                if elapsed > timeout:
                    child.kill()
                    raise TimeoutError(f"{folder}: {timeout}s")
                try:
                    memory = process.memory_info()
                    cpu = process.cpu_percent() / psutil.cpu_count()
                    local, busy = gpu.sample(child.pid) if gpu else (None, None)
                    samples.append((round(elapsed * 1e3, 3), cpu, memory.peak_wset,
                                    memory.peak_pagefile, local, busy))
                except (psutil.NoSuchProcess, psutil.AccessDenied):
                    pass
                time.sleep(0.1)
            status = child.wait()
    finally:
        if gpu:
            gpu.close()
    with (folder / "samples.csv").open("w", newline="", encoding="utf-8") as output:
        writer = csv.writer(output)
        writer.writerow(("since_process_start_ms", "cpu_percent_of_host", "peak_working_set_bytes",
                         "peak_commit_bytes", "gpu_local_bytes", "gpu_busiest_engine_percent"))
        writer.writerows(samples)
    lines = (folder / "client.log").read_text(encoding="utf-8", errors="replace").splitlines()
    prefix = "worldgen-bench " if is_client else ""
    if status:
        raise RuntimeError(f"{folder}: exit code {status}\n" + "\n".join(lines[-15:]))
    report = next(json.loads(line[len(prefix):]) for line in reversed(lines)
                  if line.startswith(prefix + "{"))
    report.update(resource_peaks(samples))
    return report


def resource_peaks(samples):
    """Summarize process-lifetime samples, whose clock starts before engine entry."""
    peaks = {}
    for i, name in enumerate(("cpu_percent_of_host", "working_set_bytes", "commit_bytes",
                              "gpu_local_bytes", "gpu_busy_percent"), 1):
        values = [sample[i] for sample in samples if sample[i] is not None]
        peaks["peak_" + name] = max(values, default=None)
        if i in (1, 5):
            peaks["median_" + name] = statistics.median(values) if values else None
    return peaks


def frames(samples):
    if not samples:
        return {"count": 0}
    ordered = sorted(samples)
    return {"count": len(ordered), **{
        f"p{rank}_ms": ordered[math.ceil(rank / 100 * len(ordered)) - 1] / 1000
        for rank in (50, 95, 99, 100)
    }}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--build", type=Path, default=ROOT / "target" / "release")
    parser.add_argument("--mode", choices=["core", "client", "both", "default"], default="both")
    parser.add_argument("--radii", nargs="+", type=int, choices=RADII, default=RADII)
    parser.add_argument("--threads", nargs="+", type=int, default=THREADS)
    parser.add_argument("--seed", type=int, default=1122)
    parser.add_argument("--repeats", type=int, default=3)
    parser.add_argument("--timeout", type=float, default=600)
    args = parser.parse_args()
    build = args.build.resolve()
    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=False)
    with (output / "results.jsonl").open("w", encoding="utf-8") as result:
        for repeat in range(args.repeats):
            for radius in (("default",) if args.mode == "default" else args.radii):
                tag = f"r{radius}-{repeat + 1}"
                probes = []
                if args.mode in ("both", "core"):
                    order = ("forward", "reverse")[repeat % 2]
                    probes.extend((f"core-{tag}-t{workers}", [
                        build / "examples" / "worldgen_bench.exe", str(radius),
                        str(workers), str(args.seed), order], False)
                        for workers in args.threads)
                if args.mode in ("both", "client", "default"):
                    folder = f"client-{tag}"
                    render_radius = 16 if radius == "default" else min(radius // 16, 16)
                    probes.append((folder, [
                        build / "engine-client.exe", "--world", output / folder / "world.sqlite3",
                        "--stone-age", "--seed", str(args.seed),
                        "--benchmark-entry", str(radius), "--render-radius", str(render_radius),
                        "--frame-limit", "60", "--player-skin", "explorer"], True))
                for name, command, is_client in probes:
                    report = run_probe(command, output / name, args.timeout, is_client)
                    if is_client:
                        report["background_frames"] = frames(report.pop("background_frames_us"))
                        report["steady_frames"] = frames(report.pop("steady_frames_us"))
                    else:
                        report["columns_per_sec"] = report["columns"] * 1000 / report["wall_ms"]
                    result.write(json.dumps({"run": name, **report}) + "\n")
                    result.flush()
                    print(name, "completed", flush=True)


if __name__ == "__main__":
    main()

