"""Run repeatable Windows Release baselines using scratch worlds and local 26.3 resources."""

import argparse
import csv
import ctypes as c
from ctypes import wintypes as w
import hashlib
import json
import math
import os
from pathlib import Path
import shutil
import sqlite3
import statistics
import subprocess
import time


ROOT = Path(__file__).resolve().parents[2]
BUILD = ROOT / "target" / "release"
BASELINE = BUILD / "examples" / "baseline.exe"
CLIENT = BUILD / "engine-client.exe"
PACK = ROOT.parent / "references" / "minecraft-26.3" / "client.jar"
WARMUP = 15
REPEATS = 3
MEMORY_BUDGET = 4 * 1024**3


class ProcessCounters(c.Structure):
    _fields_ = [("size", w.DWORD), ("faults", w.DWORD)] + [
        (name, c.c_size_t) for name in (
            "peak_ws", "working_set", "peak_paged_pool", "paged_pool",
            "peak_nonpaged_pool", "nonpaged_pool", "commit", "peak_commit", "private",
        )
    ]


class PdhValue(c.Structure):
    _fields_ = [("status", w.DWORD), ("bytes", c.c_longlong)]


class PdhItem(c.Structure):
    _fields_ = [("name", w.LPWSTR), ("value", PdhValue)]


class VideoMemory:
    def __init__(self):
        self.api = c.WinDLL("pdh")
        self.query = w.HANDLE()
        self.counter = w.HANDLE()
        if not self.api.PdhOpenQueryW(None, c.c_size_t(0), c.byref(self.query)):
            self.api.PdhAddEnglishCounterW(
                self.query, c.c_wchar_p(r"\GPU Process Memory(*)\Local Usage"),
                c.c_size_t(0), c.byref(self.counter),
            )

    def sample(self, pid):
        if not self.counter or self.api.PdhCollectQueryData(self.query):
            return None
        size, count = w.DWORD(), w.DWORD()
        flag = 0x400  # PDH_FMT_LARGE
        self.api.PdhGetFormattedCounterArrayW(self.counter, flag, c.byref(size), c.byref(count), None)
        if not size.value:
            return None
        buffer = c.create_string_buffer(size.value)
        if self.api.PdhGetFormattedCounterArrayW(
            self.counter, flag, c.byref(size), c.byref(count), buffer,
        ):
            return None
        items = c.cast(buffer, c.POINTER(PdhItem * count.value)).contents
        values = [
            item.value.bytes for item in items
            if item.name.startswith(f"pid_{pid}_") and item.value.status in (0, 1)
        ]
        return sum(values) if values else None

    def close(self):
        if self.query:
            self.api.PdhCloseQuery(self.query)


class JobLimits(c.Structure):
    _fields_ = [
        ("process_time", c.c_longlong), ("job_time", c.c_longlong), ("flags", w.DWORD),
        ("min_ws", c.c_size_t), ("max_ws", c.c_size_t), ("max_processes", w.DWORD),
        ("affinity", c.c_size_t), ("priority", w.DWORD), ("scheduling", w.DWORD),
    ]


class JobMemory(c.Structure):
    _fields_ = [
        ("basic", JobLimits), ("io", c.c_ulonglong * 6), ("process_limit", c.c_size_t),
        ("job_limit", c.c_size_t), ("peak_process", c.c_size_t), ("peak_job", c.c_size_t),
    ]


def cap_memory(kernel, process_handle):
    kernel.CreateJobObjectW.restype = w.HANDLE
    job = w.HANDLE(kernel.CreateJobObjectW(None, None))
    if not job:
        raise c.WinError()
    limits = JobMemory()
    limits.basic.flags = 0x100  # JOB_OBJECT_LIMIT_PROCESS_MEMORY
    limits.process_limit = MEMORY_BUDGET
    if not kernel.SetInformationJobObject(job, 9, c.byref(limits), c.sizeof(limits)):
        error = c.WinError()
        kernel.CloseHandle(job)
        raise error
    if not kernel.AssignProcessToJobObject(job, process_handle):
        error = c.WinError()
        kernel.CloseHandle(job)
        raise error
    return job


def profile_process(arguments, folder, seconds, *, cap=False, backend="dx12"):
    kernel = c.WinDLL("kernel32")
    kernel.OpenProcess.argtypes = (w.DWORD, w.BOOL, w.DWORD)
    kernel.OpenProcess.restype = w.HANDLE
    get_memory = c.WinDLL("psapi").GetProcessMemoryInfo
    get_memory.argtypes = (w.HANDLE, c.POINTER(ProcessCounters), w.DWORD)
    get_memory.restype = w.BOOL
    video = VideoMemory()
    with (folder / "client.log").open("wb") as log, (folder / "memory.csv").open(
        "w", newline="", encoding="utf-8"
    ) as memory:
        out = csv.writer(memory)
        out.writerow(("seconds_from_launch", "working_set", "private_commit", "wddm_local_usage"))
        start = time.monotonic()
        with subprocess.Popen(
            arguments, cwd=ROOT, env={**os.environ, "WGPU_BACKEND": backend},
            stdout=log, stderr=subprocess.STDOUT,
        ) as process:
            raw_handle = kernel.OpenProcess(0x1101 if cap else 0x1000, False, process.pid)
            handle = w.HANDLE(raw_handle)
            job = None
            peak = None
            try:
                if not handle or kernel.GetPriorityClass(handle) != 0x20:
                    raise RuntimeError("benchmark expects Windows normal priority")
                if cap:
                    job = cap_memory(kernel, handle)
                while process.poll() is None:
                    elapsed = time.monotonic() - start
                    if elapsed > seconds + WARMUP + 40:
                        raise TimeoutError("profile failed to finish its fixed Tick sequence")
                    counters = ProcessCounters()
                    counters.size = c.sizeof(counters)
                    if get_memory(handle, c.byref(counters), counters.size):
                        out.writerow((f"{elapsed:.3f}", counters.working_set, counters.private, video.sample(process.pid)))
                    try:
                        process.wait(1.0)
                    except subprocess.TimeoutExpired:
                        continue
                if process.returncode:
                    raise RuntimeError(f"client exited {process.returncode}; see {log.name}")
                if job:
                    account = JobMemory()
                    if not kernel.QueryInformationJobObject(job, 9, c.byref(account), c.sizeof(account), None):
                        raise c.WinError()
                    assert account.process_limit == MEMORY_BUDGET
                    peak = account.peak_process
            finally:
                if process.poll() is None:
                    process.kill()
                if handle:
                    kernel.CloseHandle(handle)
                if job:
                    kernel.CloseHandle(job)
                video.close()
    return peak


def run_baseline(*arguments):
    return subprocess.check_output(
        [BASELINE, *map(str, arguments)], cwd=ROOT, text=True, encoding="utf-8", timeout=90,
    )


def dump(path, data):
    path.write_text(json.dumps(data, indent=2), encoding="utf-8")


def percentiles(values):
    values = sorted(values)
    return {f"p{cut}": values[math.ceil(len(values) * cut / 100) - 1] for cut in (50, 95, 99)}


def longest_streak(values, threshold):
    current = longest = 0
    for value in values:
        current = current + 1 if value > threshold else 0
        longest = max(longest, current)
    return longest


def world_state(path, expected_tick, machines):
    with sqlite3.connect(path) as db:
        revision, raw = db.execute("SELECT revision, metadata FROM world").fetchone()
        meta = json.loads(raw)
        sections = db.execute("SELECT x,y,z,data FROM section ORDER BY x,y,z").fetchall()
    assert revision == 2 and meta["tick"] == expected_tick and len(sections) == 50
    if machines:
        furnaces = meta["survival"]["furnaces"]
        bins = meta["survival"]["bins"]
        assert len(furnaces) == len(bins) == machines
        for furnace, bin_ in zip(furnaces, bins):
            iron = furnace["output"] + bin_["ingots"]
            assert iron == expected_tick // 200 and furnace["input"] + iron == 64
    return hashlib.sha256(json.dumps([meta, sections]).encode()).hexdigest()


FLUID_QUEUE_COLUMNS = ("fluid_ready", "fluid_missing_terrain", "fluid_scheduled", "fluid_due")


def fluid_queue(row):
    return {key.removeprefix("fluid_"): int(row[key]) for key in FLUID_QUEUE_COLUMNS}


def summarize(folder, seconds, stop=None):
    with (folder / "profile.csv").open(newline="", encoding="utf-8") as raw:
        rows = list(csv.DictReader(raw))
    assert all(None not in row and None not in row.values() for row in rows)
    frames = [row for row in rows if row["event"] == "frame"]
    ticks = [row for row in rows if row["event"] == "tick"]
    assert len(ticks) == (seconds + WARMUP) * 20
    sizes = {(int(row["width"]), int(row["height"])) for row in frames}
    assert len(sizes) == 1, f"framebuffer changed: {sizes}"
    frames_in_window = [row for row in frames if int(row["elapsed_us"]) >= WARMUP * 1_000_000]
    intervals = [int(row["present_interval_us"]) for row in frames_in_window]
    ticks_in_window = ticks[WARMUP * 20:]
    activity_keys = (
        "terrain_placed", "terrain_removed", "water_edits", "lava_edits", "fluid_reactions",
        "drops_spawned", "drops_removed", "drops_burned", "drops_expired",
        "bin_lids_opened", "bin_lids_closed",
        "fires_spread", "fires_extinguished", "fires_expired",
    )
    activity = {key: sum(int(row.get(key) or 0) for row in ticks_in_window) for key in activity_keys}
    active_ticks = {
        int(row["tick"]) for row in ticks_in_window
        if any(int(row.get(key) or 0) for key in activity_keys)
    }
    active_frames = [int(row["present_interval_us"]) for row in frames_in_window
                     if int(row["tick"]) in active_ticks]
    reaction_ticks = [int(row["tick"]) for row in ticks_in_window if int(row.get("fluid_reactions") or 0)]
    last = int(ticks[-1]["elapsed_us"])
    assert frames_in_window and last >= (seconds + WARMUP) * 1_000_000
    with (folder / "memory.csv").open(newline="", encoding="utf-8") as raw:
        memory = list(csv.DictReader(raw))
    assert len(memory) > seconds // 2
    memory_summary = {
        key: max((int(row[key]) for row in memory if row[key]), default=None)
        for key in ("working_set", "private_commit", "wddm_local_usage")
    }
    ticks_us = [int(row["tick_us"]) for row in ticks_in_window]
    lid_frames = [int(row["present_interval_us"]) for row in frames_in_window
                  if int(row.get("moving_lids") or 0) > 0]
    interval_seconds = (last / 1_000_000) - WARMUP
    result = {
        "size": sizes.pop(), "frames": len(frames_in_window), "wall_us": last,
        "fps": len(frames_in_window) / interval_seconds,
        "observed_tps": len(ticks_in_window) / interval_seconds,
        "mean_mspt": statistics.fmean(ticks_us) / 1_000,
        "longest_slow_frame_streak": longest_streak(intervals, 8_333),
        "over_frame_budget_ms": sum(max(0, value - 8_333) for value in intervals) / 1_000,
        "present_interval_us": percentiles(intervals),
        "frames_over_8333us": sum(interval > 8333 for interval in intervals),
        "max_present_interval_us": max(intervals),
        "frames_over_50ms": sum(interval > 50_000 for interval in intervals),
        "max_acquire_us": max(int(row.get("acquire_us") or 0) for row in frames_in_window),
        "max_submit_present_us": max(int(row.get("submit_present_us") or 0) for row in frames_in_window),
        "surface_misses": sum(int(row.get("surface_misses") or 0) for row in frames_in_window),
        "tick_us": percentiles(ticks_us),
        "over_50ms_ticks": sum(int(row["tick_us"]) > 50_000 for row in ticks_in_window),
        "peak_tick_backlog": max(int(row["backlog"]) for row in ticks_in_window),
        "hopper_moves": sum(int(row.get("hopper_moves") or 0) for row in ticks_in_window),
        "fluid_edits": sum(int(row.get("fluid_edits") or 0) for row in ticks_in_window),
        "fluid_edits_total": sum(int(row.get("fluid_edits") or 0) for row in ticks),
        "activity": activity,
        "activity_ticks": len(active_ticks),
        "reaction_tick_range": [reaction_ticks[0], reaction_ticks[-1]] if reaction_ticks else None,
        "activity_present_interval_us": percentiles(active_frames) if active_frames else None,
        "first_mesh_us": next(int(row["elapsed_us"]) for row in frames if int(row["cached"]) > 0),
        "cached_range": [min(int(row["cached"]) for row in frames_in_window), max(int(row["cached"]) for row in frames_in_window)],
        "visible_peak": max(int(row["visible"]) for row in frames_in_window),
        "wanted_peak": max(int(row["wanted"]) for row in frames_in_window),
        "in_flight_peak": max(int(row["in_flight"]) for row in frames_in_window),
        "vertex_bytes_peak": max(int(row["vertex_bytes"]) for row in frames_in_window),
        "queued": sum(int(row["queued"]) for row in frames_in_window),
        "discarded": sum(int(row["discarded"]) for row in frames_in_window),
        "max_result_age_us": max(int(row["max_result_age_us"]) for row in frames_in_window),
        "max_upload_us": max(int(row["upload_us"]) for row in frames_in_window),
        "max_blended_faces": max(int(row.get("blended_faces") or 0) for row in frames_in_window),
        "peak_fluid_pending": max(int(row.get("fluid_pending") or 0) for row in ticks_in_window),
        "final_fluid_pending": int(ticks_in_window[-1].get("fluid_pending") or 0),
        "peak_visible_bins": max(int(row.get("visible_bins") or 0) for row in frames_in_window),
        "peak_moving_lids": max(int(row.get("moving_lids") or 0) for row in frames_in_window),
        "peak_bin_upload_bytes": max(int(row.get("bin_upload_bytes") or 0) for row in frames_in_window),
        "moving_lid_present_us": percentiles(lid_frames) if lid_frames else None,
        "peak_bytes": memory_summary, "dxgi_budget_bytes": None,
    }
    if "fluid_examined" in ticks[0]:
        assert all(sum(fluid_queue(row).values()) == int(row["fluid_pending"]) for row in ticks)
        examined = sum(int(row["fluid_examined"]) for row in ticks_in_window)
        unchanged = sum(int(row["fluid_unchanged"]) for row in ticks_in_window)
        result["fluid_scheduler"] = {
            "examined": examined,
            "unchanged": unchanged,
            "skipped_notices": sum(int(row.get("fluid_skipped_notices") or 0) for row in ticks_in_window),
            "unchanged_share": unchanged / examined if examined else None,
            "actual_edits": result["fluid_edits"],
            "first": fluid_queue(ticks_in_window[0]),
            "last": fluid_queue(ticks_in_window[-1]),
            "peaks": {key.removeprefix("fluid_"): max(int(row[key]) for row in ticks_in_window)
                      for key in FLUID_QUEUE_COLUMNS},
            "max_ready_wait_ticks": max(int(row["fluid_max_ready_wait_ticks"]) for row in ticks_in_window),
            "max_overdue_ticks": max(int(row["fluid_max_overdue_ticks"]) for row in ticks_in_window),
        }
        if stop:
            after_stop = [row for row in ticks_in_window if int(row["tick"]) >= stop["last_removal_tick"]]
            assert after_stop
            last_busy = max((int(row["tick"]) for row in after_stop if int(row["fluid_pending"])), default=None)
            empty_since = (last_busy + 1) if last_busy is not None else int(after_stop[0]["tick"])
            last_tick = int(after_stop[-1]["tick"])
            result["fluid_stop"] = {
                **stop,
                "actual_source_removals": sum(
                    int(row["terrain_removed"]) for row in ticks_in_window
                    if stop["stop_start_tick"] <= int(row["tick"]) <= stop["last_removal_tick"]
                ),
                "queue_at_stop": fluid_queue(after_stop[0]),
                "drained_after_ticks": empty_since - stop["last_removal_tick"] if empty_since <= last_tick else None,
                "observed_after_ticks": last_tick - stop["last_removal_tick"],
                "after_stop_edits": sum(int(row["fluid_edits"]) for row in after_stop),
            }
    return result


def stop_fluid_feed(events, stop_tick):
    active = set()
    kept = []
    for tick, coordinates, operation in sorted(events, key=lambda event: event[0]):
        if operation in ("bins-open", "bins-close"):
            kept.append((tick, coordinates, operation))
        elif tick < stop_tick:
            kept.append((tick, coordinates, operation))
            position = tuple(coordinates)
            if operation in ("sandbox:spring", "sandbox:lava_source"):
                active.add(position)
            else:
                active.discard(position)
    assert active, "the stop phase must have an active feed"
    # Spread source removal across ticks to avoid an artificial bulk-edit spike.
    removal_budget = 64
    for index, position in enumerate(sorted(active)):
        kept.append((stop_tick + index // removal_budget, position, "remove-fluid-source"))
    return kept, {
        "stop_start_tick": stop_tick + 1,
        "last_removal_tick": stop_tick + (len(active) - 1) // removal_budget + 1,
        "scheduled_source_removals": len(active),
    }


def target_run(root, load, count, timing, seconds, stress=None, quantity=0, fluid_stop_after=None):
    suffix = f"-{stress}-{quantity}" if stress else ""
    if fluid_stop_after is not None:
        suffix += f"-stop-{fluid_stop_after}s"
    folder = root / f"target-{load}-{count}-{timing}-{seconds}{suffix}"
    folder.mkdir()
    world = folder / "world.sqlite3"
    if load == "stream":
        run_baseline("target-stream", world)
    else:
        extra = (stress, quantity) if stress else ()
        run_baseline("target-fixture", world, load, count, timing, *extra)
    print(f"{folder.name}: 4 GiB cap, 256 visible, 512 preparation", flush=True)
    replay = []
    stop = None
    terrain = load in ("churn", "chests")
    if terrain:
        actions = folder / "terrain-actions.json"
        extra = ("chests", quantity if stress == "fluid" else 0) if load == "chests" else ()
        events = run_baseline("terrain-script", (seconds + WARMUP) * 20, count, *extra)
        if fluid_stop_after is not None:
            events, stop = stop_fluid_feed(json.loads(events), (WARMUP + fluid_stop_after) * 20)
            if stop["last_removal_tick"] >= (seconds + WARMUP) * 20:
                raise ValueError("source removals must finish within the observation window")
            events = json.dumps(events, separators=(",", ":"))
        actions.write_text(events, encoding="utf-8")
        replay = ["--profile-actions", actions]
    peak = profile_process(
        [CLIENT, "--world", world, "--resource-pack", "26.3", PACK,
         "--render-radius", "32", "--view-radius", "16", "--frame-limit", "0",
         "--vsync",
         "--profile", folder / "profile.csv", str(seconds), *replay], folder, seconds, cap=True,
    )
    return target_summary(folder, load, count, seconds, stress, quantity, peak, stop)


def target_summary(folder, load, count, seconds, stress, quantity, peak, stop):
    world = folder / "world.sqlite3"
    terrain = load in ("churn", "chests")
    result = summarize(folder, seconds, stop)
    assert "Fifo" in (folder / "client.log").read_text(encoding="utf-8")
    with sqlite3.connect(world) as db:
        revision, metadata = db.execute("SELECT revision, metadata FROM world").fetchone()
        section_count = db.execute("SELECT count(*) FROM section").fetchone()[0]
        if stress == "fluid":
            finals = {"water": 0, "lava": 0}
            for (data,) in db.execute("SELECT data FROM section"):
                if not any(name in data for name in ("sandbox:shallow_flow_", "sandbox:water_level_",
                                                      "sandbox:falling_water", "sandbox:lava_flow_")):
                    continue
                section = json.loads(data)
                for index, name in enumerate(section["palette"]):
                    if name.startswith(("sandbox:shallow_flow_", "sandbox:water_level_")) or name == "sandbox:falling_water":
                        finals["water"] += section["cells"].count(index)
                    elif name.startswith("sandbox:lava_flow_"):
                        finals["lava"] += section["cells"].count(index)
                for _, index in section.get("liquids", ()):
                    name = section["liquid_palette"][index]
                    if name.startswith(("sandbox:shallow_flow_", "sandbox:water_level_")) or name == "sandbox:falling_water":
                        finals["water"] += 1
                    elif name.startswith("sandbox:lava_flow_"):
                        finals["lava"] += 1
            result["final_flow_cells"] = finals
    state = json.loads(metadata)
    assert revision == 2 and state["tick"] == 20 * (seconds + WARMUP)
    assert section_count < 128 if load == "stream" else section_count == 5244
    reopened = json.loads(run_baseline("check", world))
    assert reopened == {"tick": state["tick"], "sections": section_count, "streaming": load == "stream"}
    mode = state.get("survival", {})
    result["final_counts"] = {
        key: len(mode.get(key, [])) for key in ("furnaces", "hoppers", "drops")
    }
    drops = mode.get("drops", [])
    if drops:
        assert sum(drop["stack"]["count"] for drop in drops) == len(drops)
        assert all("scatter" in drop for drop in drops)
        if not terrain:
            assert len({drop["scatter"] for drop in drops}) == len(drops)
    result["drop_block_positions"] = len({tuple(drop["position"]) for drop in drops})
    for key, case in (("furnaces", "furnace"), ("hoppers", "hopper"), ("drops", "drops")):
        if key == "drops" and (terrain or seconds + WARMUP >= 300):
            # Normal ground-item expiry applies at 6,000 ticks.
            continue
        expect = count if load in (case, "mixed", "animated", "pile", "churn", "chests") else 0
        if key == "hoppers" and stress == "hoppers":
            expect = quantity
        assert result["final_counts"][key] == expect
    if terrain:
        activity = result["activity"]
        result["chambers"] = max(count * 128 // 1000, 32)
        result["cobblestone_drops"] = sum(drop["stack"]["count"] for drop in drops
                                          if drop["stack"]["item"] in ("cobblestone", "minecraft:cobblestone"))
        result["continued_churn"] = (
            all(value for key, value in activity.items()
                if not key.startswith("bin_") and (load == "chests" or not key.startswith("fires_")))
            and result["max_blended_faces"] > 0
            and result["cobblestone_drops"] > 0
            and result["reaction_tick_range"] is not None
            and result["reaction_tick_range"][-1] >= (seconds + WARMUP) * 20 - 192
        )
        if not stress:
            assert result["continued_churn"], activity
        assert (quantity if stress == "drops" else count) + activity["drops_spawned"] - activity["drops_removed"] == len(drops)
    if load == "chests":
        bins = mode.get("bins", [])
        expected_bins = quantity if stress == "boxes" else count
        assert len(bins) == expected_bins
        assert result["activity"]["bin_lids_opened"] >= expected_bins
        assert result["activity"]["bin_lids_closed"] >= expected_bins
        assert result["peak_moving_lids"] > 0
        result["total_lid_changes"] = result["activity"]["bin_lids_opened"] + result["activity"]["bin_lids_closed"]
        result["final_counts"]["bins"] = len(bins)
        result["stress"] = {"kind": stress, "quantity": quantity}
        if stress == "fluid":
            result["basin_footprint_cells"] = math.ceil(math.sqrt(quantity))**2
    containers = [*mode.get("hoppers", []), *mode.get("bins", [])]
    inventory = [slot for container in containers for slot in container.get("slots", []) if slot]
    ore = sum(f["input"] for f in mode.get("furnaces", []))
    ore += sum(slot["count"] for slot in inventory if slot["item"] in ("iron_ore", "minecraft:iron_ore"))
    iron = sum(f["output"] for f in mode.get("furnaces", []))
    iron += sum(slot["count"] for slot in inventory if slot["item"] in ("iron", "minecraft:iron_ingot"))
    iron += sum(b.get("ingots", 0) for b in mode.get("bins", []) if "slots" not in b)
    assert iron + ore == result["final_counts"]["furnaces"] * 64
    stones = sum(slot["count"] for hopper in mode.get("hoppers", []) for slot in hopper["slots"]
                 if slot and slot["item"] in ("stone", "minecraft:stone"))
    links = min(result["final_counts"]["hoppers"], result["final_counts"]["furnaces"]) // 8 * 4
    assert stones == (result["final_counts"]["hoppers"] - links) // 4 * 80
    with (folder / "profile.csv").open(newline="", encoding="utf-8") as raw:
        turns = [
            int(row["present_interval_us"]) for row in csv.DictReader(raw)
            if row["event"] == "frame" and int(row["elapsed_us"]) >= WARMUP * 1_000_000
            and (70 <= int(row["tick"]) % 240 <= 82 or 150 <= int(row["tick"]) % 240 <= 162)
        ]
    turn_intervals = percentiles(turns) if turns else None
    result.update(
        memory_limit_bytes=MEMORY_BUDGET, job_peak_process_commit=peak, iron=iron, ore=ore,
        turn_interval_us=turn_intervals,
        reopened=reopened, circulating_stone=stones, passed_fps=result["fps"] > 120
            and result["present_interval_us"]["p99"] <= 8333
            and turn_intervals is not None and turn_intervals["p99"] <= 8333,
    )
    reported_peak = peak if peak is not None else result["peak_bytes"]["private_commit"]
    assert reported_peak and reported_peak <= MEMORY_BUDGET
    result["passed_ticks"] = result["peak_tick_backlog"] == 0 and result["over_50ms_ticks"] == 0
    dump(folder / "summary.json", result)
    print(f"{folder.name}: {result['fps']:.1f} FPS, p99={result['present_interval_us']['p99']} us, "
          f"MSPT p99={result['tick_us']['p99'] / 1000:.2f}, queue={result['peak_fluid_pending']}, "
          f"peak={reported_peak / 1024**2:.1f} MiB, live={result['final_counts']}", flush=True)
    return result


def target_headless(root):
    results = []
    for count in (500, 1000):
        for case in ("hopper", "furnace", "drops", "mixed"):
            for timing in ("sync", "stagger") if case != "drops" else ("sync",):
                raw = json.loads(run_baseline("target-sim", case, count, timing))
                raw["p_ns"] = percentiles(raw["tick_ns"])
                raw["max_hopper_moves_in_tick"] = max(raw["hopper_moves"])
                results.append({"case": case, "count": count, "timing": timing, **raw})
                print(f"{case} {count} {timing}: p99={raw['p_ns']['p99']} ns, "
                      f"iron={raw['iron']}, max transfers={raw['max_hopper_moves_in_tick']}", flush=True)
    dump(root / "target-simulation.json", results)


def render(root, group):
    machines = 64 if group == "combined" else 0
    fixture = root / f"{group}-fixture.sqlite3"
    run_baseline("fixture", fixture, machines)
    seconds = 600 if group == "long" else 60
    if group == "render":
        cases = [(radius, trial) for trial in range(1, REPEATS + 1) for radius in (0, 2, 4)]
    elif group == "combined":
        cases = [(0, 1), (4, 1)]
    else:
        cases = [(4, 1)]
    digest = None
    for radius, trial in cases:
        folder = root / f"{group}-r{radius}-{trial}"
        folder.mkdir()
        world = folder / "world.sqlite3"
        shutil.copyfile(fixture, world)
        print(f"{folder.name}: {WARMUP}s warmup, {seconds}s sample", flush=True)
        profile_process(
            [CLIENT, "--world", world, "--resource-pack", "26.3", PACK, "--render-radius",
             str(radius), "--profile", folder / "profile.csv", str(seconds)],
            folder, seconds,
        )
        result = summarize(folder, seconds)
        result["world_digest"] = world_state(world, (seconds + WARMUP) * 20, machines)
        digest = digest or result["world_digest"]
        assert digest == result["world_digest"], "render settings changed authoritative results"
        dump(folder / "summary.json", result)
        print(f"{folder.name}: frame p99={result['present_interval_us']['p99']} us, "
              f"Tick p99={result['tick_us']['p99']} us, cache={result['cached_range']}", flush=True)


def headless(root):
    saves, simulations = [], []
    for trial in range(1, REPEATS + 1):
        for size in (50, 200, 500):
            output = run_baseline("save", root / f"save-{size}-{trial}.sqlite3", size)
            saves.extend({"trial": trial, **json.loads(line)} for line in output.splitlines())
        for size in (1, 64, 256):
            for workload in ("active", "blocked", "idle"):
                case = json.loads(run_baseline("sim", size, workload))
                case["tick_ns_percentiles"] = percentiles(case["tick_ns"])
                case["over_50ms_ticks"] = sum(sample > 50_000_000 for sample in case["tick_ns"])
                simulations.append({"trial": trial, "workload": workload, **case})
    dump(root / "save.json", saves)
    dump(root / "simulation.json", simulations)
    for size in (50, 200, 500):
        samples = [case["save"]["elapsed_us"] for case in saves if case["sections"] == size and case["case"] == "unchanged"]
        print(f"unchanged save, {size} sections: median {statistics.median(samples):.0f} us")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--group", choices=("all", "headless", "render", "long", "combined", "target", "target-sim"), default="all")
    parser.add_argument("--load", choices=("hopper", "furnace", "drops", "mixed", "animated", "pile", "stream", "churn", "chests"), default="mixed")
    parser.add_argument("--count", type=int, choices=(0, 500, 1000), default=1000)
    parser.add_argument("--timing", choices=("sync", "stagger"), default="sync")
    parser.add_argument("--seconds", type=int, default=60)
    parser.add_argument("--stress", choices=("boxes", "hoppers", "drops", "fluid"))
    parser.add_argument("--quantity", type=int)
    parser.add_argument("--fluid-stop-after", type=int, metavar="SECONDS",
                        help="stop feeding sources this many seconds into the target sample")
    args = parser.parse_args()
    if args.fluid_stop_after is not None and (
        args.group != "target" or args.stress != "fluid" or not 2 <= args.fluid_stop_after < args.seconds
    ):
        parser.error("--fluid-stop-after requires the target fluid workload and a point within the sample")
    root = args.output.resolve()
    root.mkdir(parents=True, exist_ok=True)
    if args.group == "target-sim":
        target_headless(root)
        return
    if args.group == "target":
        if not 15 <= args.seconds <= 600:
            parser.error("--seconds must be 15 to 600 for the target")
        if (args.stress is None) != (args.quantity is None):
            parser.error("--stress and --quantity must be supplied together")
        if args.stress and (args.load != "chests" or not args.count <= args.quantity <= 100_000):
            parser.error("scale testing requires --load chests and a quantity between count and 100000")
        if args.load == "chests" and not args.count:
            parser.error("the chest workload requires a 500 or 1000 baseline")
        target_run(root, args.load, args.count, args.timing, args.seconds, args.stress, args.quantity or 0,
                   args.fluid_stop_after)
        return
    if args.group in ("headless", "all"):
        headless(root)
    if args.group != "headless":
        pack_hash = hashlib.file_digest(PACK.open("rb"), "sha256").hexdigest()
        dump(root / "resource.json", {"sha256": pack_hash, "version": "26.3", "backend": "dx12"})
        for group in ("render", "combined", "long") if args.group == "all" else (args.group,):
            render(root, group)


if __name__ == "__main__":
    main()
