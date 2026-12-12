"""Replay comparable Release windows and verify their reopened world state on Windows."""

import argparse
from array import array
from collections import Counter
import csv
from dataclasses import dataclass
import hashlib
import json
import math
from pathlib import Path
import shutil
import sqlite3
import statistics
import subprocess

from run import CLIENT, MEMORY_BUDGET, PACK, ROOT, WARMUP, dump, profile_process, run_baseline


@dataclass(frozen=True)
class Case:
    fixture: tuple[str, ...]
    route: str = "stationary"
    view: int = 8
    preparation: int = 8
    replay: str | None = None
    seconds: int = 60


CASES = {
    "natural": Case(("runtime-fixture", "natural"), view=12, preparation=12),
    "forest": Case(("runtime-fixture", "forest"), view=12, preparation=12),
    "stream": Case(("target-stream",), "sprint", 16, 24),
    "edits": Case(("target-fixture", "churn", "500", "sync"), "walk", 16, 32, "edits"),
    "entities": Case(("target-fixture", "drops", "1000", "stagger")),
    "mechanisms": Case(("target-fixture", "chests", "1000", "stagger"), replay="lids"),
    "machines": Case(("target-fixture", "furnace", "1000", "stagger")),
    "logistics": Case(("target-fixture", "mixed", "1000", "sync")),
    "signals": Case(("runtime-fixture", "signals"), replay="signals"),
    "construction": Case(("runtime-fixture", "glassworks"), view=12, preparation=12),
    "construction-motion": Case(("runtime-fixture", "glassworks"), "walk", 12, 12),
    "large-view": Case(("target-stream",), "walk", 32, 32),
    "ui": Case(("runtime-fixture", "natural"), replay="inventory"),
    "saves": Case(("target-fixture", "churn", "500", "sync"), "walk", 12, 12, "saves"),
    "reload": Case(("runtime-fixture", "glassworks"), view=12, preparation=12, replay="reload"),
    "feature": Case(("runtime-fixture", "relay"), replay="feature"),
    "long": Case(("target-stream",), "sprint", 12, 16, seconds=600),
}

FRAME_TIMES = (
    "redraw_us", "acquire_us", "submit_present_us", "render_prepare_us", "cull_us",
    "blend_us", "encode_us", "mesh_poll_us", "mesh_capture_us", "sky_columns_us",
    "upload_us", "max_result_age_us",
)
TICK_TIMES = (
    "tick_prepare_us", "stream_load_us", "player_movement_us", "world_rules_us",
    "actions_us", "finite_fluids_us", "relays_us", "objects_us", "wildlife_snow_us",
    "stream_evict_us",
)
MESH_WORK = (
    "mesh_jobs_completed", "mesh_queue_work_us", "mesh_build_work_us",
    "mesh_light_work_us", "mesh_result_wait_us",
)
FRAME_COUNTS = (
    "draw_calls", "instances", "triangles", "vertex_buffer_creates",
    "vertex_upload_bytes", "section_upload_bytes", "blend_upload_bytes", "blended_faces",
    "queued", "discarded", "surface_misses",
)
TICK_COUNTS = (
    "hopper_moves", "fluid_edits", "terrain_placed", "terrain_removed",
    "fluid_reactions", "drops_spawned", "drops_removed", "bin_lids_opened",
    "bin_lids_closed",
)


def distribution(values):
    ordered = sorted(values)
    if not ordered:
        return None
    result = {f"p{q:g}": ordered[math.ceil(len(ordered) * q / 100) - 1]
              for q in (50, 95, 99, 99.9)}
    return {**result, "mean": statistics.fmean(ordered), "max": ordered[-1]}


def fps_low(intervals, fraction):
    count = math.ceil(len(intervals) * fraction)
    return 1_000_000 / statistics.fmean(sorted(intervals)[-count:])


def replay_actions(case, seconds):
    warm = WARMUP * 20
    finish = warm + seconds * 20
    actions = []
    if case.replay in ("edits", "saves", "lids"):
        count = 1000 if case.replay == "lids" else 500
        extra = ("chests", 0) if case.replay == "lids" else ()
        actions = json.loads(run_baseline("terrain-script", finish, count, *extra))
    if case.replay == "saves":
        actions.extend((tick, [], "save") for tick in range(warm + 3, finish - 2, 100))
    if case.replay == "reload":
        actions.append((warm + seconds * 10, [], "reload-materials"))
    if case.replay == "inventory":
        actions.extend(((warm + 1, [], "inventory-open"), (finish - 2, [], "inventory-close")))
    if case.replay == "feature":
        actions.extend((tick, [], "relay-toggle") for tick in
                       range(warm + 1, finish - 2, max(4, seconds * 5)))
    if case.replay == "signals":
        start_ticks = list(range(warm + 1, finish - 80, 120)) or [warm + 1]
        if len(start_ticks) % 2 == 0:
            start_ticks.pop()
        for tick in start_ticks:
            actions.extend((tick, [x, 4, z], "signal-toggle")
                           for x in range(16, 144, 16) for z in range(2, 66, 2))
    return sorted(actions, key=lambda event: event[0])


def world_state(path, *, count_signals=False):
    with sqlite3.connect(path.as_uri() + "?mode=ro", uri=True) as db:
        revision, metadata = db.execute("SELECT revision,metadata FROM world").fetchone()
        world = json.loads(metadata)
        xyz_data = db.execute("SELECT x,y,z,data FROM section ORDER BY x,y,z")
        digest = hashlib.sha256(json.dumps(world, sort_keys=True).encode())
        sections = 0
        signals = Counter()
        for x, y, z, data in xyz_data:
            digest.update(json.dumps([x, y, z, data], separators=(",", ":")).encode())
            sections += 1
            if count_signals and "sandbox:signal_" in data:
                section = json.loads(data)
                cells = Counter(section["cells"])
                for index, name in enumerate(section["palette"]):
                    if name.startswith("sandbox:signal_wire_"):
                        signals["powered_wires"] += cells[index]
                    elif name in ("sandbox:signal_switch_on", "sandbox:actuator_on"):
                        signals[name.removeprefix("sandbox:")] += cells[index]
    survival = world.get("survival") or {}
    furnaces = survival.get("furnaces", ())
    hoppers = survival.get("hoppers", ())
    bins = survival.get("bins", ())
    inventory = [slot for container in (*hoppers, *bins) for slot in container.get("slots", ()) if slot]

    def material(items):
        return sum(slot["count"] for slot in inventory if slot["item"] in items)

    ore = sum(furnace["input"] for furnace in furnaces) + material(("iron_ore", "minecraft:iron_ore"))
    iron = (sum(furnace["output"] for furnace in furnaces) + material(("iron", "minecraft:iron_ingot"))
            + sum(bin_.get("ingots", 0) for bin_ in bins if "slots" not in bin_))
    relay_counts = {count for _, count in world["relays"]}
    return {
        "tick": world["tick"], "revision": revision, "feet": world["feet"],
        "saved_sections": sections, "seed": survival.get("seed"),
        "furnaces": len(furnaces), "hoppers": len(hoppers),
        "ore": ore, "iron": iron, "stone_in_containers": material(("stone", "minecraft:stone")),
        "drops": len(survival.get("drops", ())),
        "bins": len(bins),
        "relay_counts": sorted(relay_counts), "signals": dict(signals),
        "relay_enabled": world["relay_enabled"],
        "relays": len(world["relays"]),
        "sha256": digest.hexdigest(),
    }


def hardware():
    query = ("$gpu = Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion; "
             "$cpu = Get-CimInstance Win32_Processor | Select-Object Name,NumberOfCores,NumberOfLogicalProcessors; "
             "$os = Get-CimInstance Win32_OperatingSystem | Select-Object Caption,Version,BuildNumber; "
             "$ram = (Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory; "
             "@{gpu=@($gpu);cpu=@($cpu);os=$os;ram_bytes=$ram} | ConvertTo-Json -Depth 4 -Compress")
    result = subprocess.check_output(["pwsh", "-NoProfile", "-Command",
                                      "[Console]::OutputEncoding = [Text.Encoding]::UTF8; " + query],
                                     encoding="utf-8", timeout=30)
    return json.loads(result)


def information(path):
    with path.open("rb") as file:
        return {"path": str(path), "sha256": hashlib.file_digest(file, "sha256").hexdigest()}


def summarize(folder, seconds, expected_size):
    cutoff = WARMUP * 1_000_000
    frame_samples = {key: array("Q") for key in (
        "present_interval_us", "cpu_without_acquire_submit_us", *FRAME_TIMES)}
    tick_samples = {key: array("Q") for key in ("tick_us", *TICK_TIMES)}
    frame_totals = dict.fromkeys(FRAME_COUNTS, 0)
    mesh_worker_totals = dict.fromkeys(MESH_WORK, 0)
    tick_totals = dict.fromkeys(TICK_COUNTS, 0)
    focus = Counter()
    operations = {}
    gpu = array("d")
    tick_count = last_us = backlog = cache = queue = blended = reused = 0

    def record(row, samples):
        for key, values in samples.items():
            values.append(int(row[key]))

    def count(row, totals):
        for key in totals:
            totals[key] += int(row[key])

    with (folder / "profile.csv").open(newline="", encoding="utf8") as file:
        for row in csv.DictReader(file):
            if None in row or None in row.values():
                raise ValueError(f"malformed profile row in {folder}")
            at = int(row["elapsed_us"])
            event = row["event"]
            if event == "tick":
                tick_count += 1
                last_us = at
                if tick_count > WARMUP * 20:
                    record(row, tick_samples)
                    count(row, tick_totals)
                    backlog = max(backlog, int(row["backlog"]))
            elif event == "frame" and at - int(row["present_interval_us"]) >= cutoff:
                size = (int(row["width"]), int(row["height"]))
                if size != expected_size:
                    raise ValueError(f"expected {expected_size}, presented {size}")
                cpu = int(row["redraw_us"]) - int(row["acquire_us"]) - int(row["submit_present_us"])
                row["cpu_without_acquire_submit_us"] = max(0, cpu)
                record(row, frame_samples)
                count(row, frame_totals)
                count(row, mesh_worker_totals)
                cache = max(cache, int(row["cached"]))
                queue = max(queue, int(row["wanted"]))
                if int(row["blended_faces"]):
                    blended += 1
                    reused += int(row["blend_upload_bytes"]) == 0
            elif event in ("focus", "occluded") and at >= cutoff:
                focus[f"{event}={row['present_interval_us']}"] += 1
            elif at >= cutoff and row["event_us"]:
                value = float(row["event_us"])
                if event == "gpu":
                    gpu.append(value)
                else:
                    operations.setdefault(event, []).append(value)
    interval_us = frame_samples.pop("present_interval_us")
    frame_cpu = frame_samples.pop("cpu_without_acquire_submit_us")
    expected_ticks = (WARMUP + seconds) * 20
    if tick_count != expected_ticks or not interval_us:
        raise ValueError(f"incomplete replay in {folder}: {tick_count} ticks, {len(interval_us)} frames")
    wall_s = (last_us - cutoff) / 1_000_000
    tick_us = tick_samples.pop("tick_us")
    with (folder / "memory.csv").open(newline="", encoding="utf8") as file:
        memory = list(csv.DictReader(file))
    peak_memory = {key: max((int(row[key]) for row in memory if row[key]), default=None)
                   for key in ("working_set", "private_commit", "wddm_local_usage")}

    result = {
        "sample_wall_s": wall_s, "frames": len(interval_us), "ticks": len(tick_us),
        "fps": len(interval_us) / wall_s, "fps_1pct_low": fps_low(interval_us, 0.01),
        "fps_0_1pct_low": fps_low(interval_us, 0.001),
        "frame_interval_us": distribution(interval_us),
        "redraw_without_acquire_submit_us": distribution(frame_cpu),
        "gpu_pass_us": distribution(gpu), "gpu_observations": len(gpu),
        "observed_tps": len(tick_us) / wall_s,
        "tick_us": distribution(tick_us),
        "ticks_over_50_ms": sum(sample > 50_000 for sample in tick_us),
        "frames_over_50_ms": sum(sample > 50_000 for sample in interval_us),
        "backlog_peak": backlog,
        "frame_timing_us": {key: distribution(values) for key, values in frame_samples.items()},
        "tick_phases_us": {key: distribution(values) for key, values in tick_samples.items()},
        "mesh_worker_totals": mesh_worker_totals,
        "mesh_cache_peak": cache, "mesh_queue_peak": queue,
        "frame_totals": frame_totals, "tick_totals": tick_totals,
        "blended_frames": blended, "blended_frames_without_upload": reused,
        "visibility_events": dict(focus),
        "memory_peak_bytes": peak_memory,
        "operations": {name: len(values) for name, values in operations.items()},
        "operation_us": operations,
    }
    allocation_file = folder / "profile.allocations.csv"
    if allocation_file.is_file():
        with allocation_file.open(newline="", encoding="utf8") as file:
            observations = [row for row in csv.DictReader(file) if int(row["elapsed_us"]) >= cutoff]
        if len(observations) >= 2:
            start, end = observations[0], observations[-1]
            elapsed = (int(end["elapsed_us"]) - int(start["elapsed_us"])) / 1_000_000
            changes = {key: int(end[key]) - int(start[key]) for key in (
                "allocations", "reallocations", "deallocations", "allocated_bytes", "deallocated_bytes")}
            result["rust_allocator_sample"] = {
                "wall_s": elapsed, **changes,
                "allocations_per_s": changes["allocations"] / elapsed,
                "allocated_bytes_per_s": changes["allocated_bytes"] / elapsed,
            }
    return result


def verify(case, fixture, result, actions):
    initial, final = fixture, result["world"]
    if result["operations"].get("save_failed"):
        raise ValueError("a benchmark save failed")
    if case.fixture[0] == "target-fixture":
        for key in ("furnaces", "hoppers", "bins", "stone_in_containers"):
            if initial[key] != final[key]:
                raise ValueError(f"fixture changed {key}: {initial[key]} to {final[key]}")
        if initial["ore"] + initial["iron"] != final["ore"] + final["iron"]:
            raise ValueError("smelting and transfer lost or duplicated ore")
    if case.replay == "signals":
        switched = final["signals"].get("signal_switch_on", 0)
        wires = final["signals"].get("powered_wires", 0)
        if switched != len({tuple(pos) for _, pos, _ in actions}) or wires < switched:
            raise ValueError(f"signal workload did not propagate through the fixture: {final['signals']}")
        if result["ticks"] >= 100 and final["signals"].get("actuator_on", 0) != switched:
            raise ValueError(f"signal workload did not reach all actuators: {final['signals']}")
    if case.replay == "feature":
        enabled = initial["relay_enabled"]
        expected = 0
        prior = 0
        for tick, _, _ in actions:
            if enabled:
                expected += tick - prior
            enabled = not enabled
            prior = tick
        if enabled:
            expected += final["tick"] - prior
        if (final["relays"], final["relay_enabled"], final["relay_counts"]) != (
                initial["relays"], enabled, [expected]):
            raise ValueError("relays did not retain their blocks and accumulate only enabled ticks")
    required = {
        "saves": ("save", 2), "reload": ("reload", 1), "inventory": ("inventory_open", 1),
    }.get(case.replay)
    if required and result["operations"].get(required[0], 0) < required[1]:
        raise ValueError(f"missing scheduled {required[0]} events")


def run_case(options, case, client, mode, fixture, actions, folder, seconds):
    folder.mkdir()
    world = folder / "world.sqlite3"
    shutil.copyfile(fixture, world)
    width, height = options.size
    rate = ["--frame-limit", str(options.fps), "--vsync"] if mode == "capped" else [
        "--frame-limit", "0", "--profile-uncapped"]
    peak = profile_process([
        client, "--world", world, "--resource-pack", "26.3", options.pack,
        "--profile", folder / "profile.csv", str(seconds), "--profile-actions", actions,
        "--view-radius", str(case.view), "--render-radius", str(case.preparation),
        "--profile-size", str(width), str(height), "--profile-route", case.route,
        *rate, *(["--profile-gpu"] if options.gpu else []),
    ], folder, seconds, cap=options.cap_memory, backend=options.backend)
    expected_present = "Fifo" if mode == "capped" else "Immediate"
    graphics = next(line for line in (folder / "client.log").read_text(encoding="utf-8", errors="replace").splitlines()
                    if line.startswith("Graphics: "))
    if not graphics.endswith(expected_present):
        raise ValueError(f"unexpected presentation mode: {graphics}")
    result = summarize(folder, seconds, (width, height))
    result["graphics"] = graphics
    result["job_peak_process_commit"] = peak
    result["world"] = world_state(world, count_signals=case.replay == "signals")
    result["reopened"] = json.loads(run_baseline("check", world))
    if result["reopened"]["tick"] != (WARMUP + seconds) * 20:
        raise ValueError(f"saved world ended at the wrong tick: {result['reopened']}")
    dump(folder / "summary.json", result)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--case", choices=(*CASES, "all"), action="append")
    parser.add_argument("--before", type=Path)
    parser.add_argument("--after", type=Path, default=CLIENT)
    parser.add_argument("--before-revision", help="Git revision for the reference executable")
    parser.add_argument("--after-revision", help="Git revision for the candidate executable")
    parser.add_argument("--backend", choices=("dx12", "vulkan"), default="dx12")
    parser.add_argument("--mode", choices=("both", "capped", "uncapped"), default="both")
    parser.add_argument("--fps", type=int, default=120)
    parser.add_argument("--size", type=int, nargs=2, default=(1600, 1000), metavar=("WIDTH", "HEIGHT"))
    parser.add_argument("--seconds", type=int)
    parser.add_argument("--trials", type=int, default=3)
    parser.add_argument("--gpu", action="store_true")
    parser.add_argument("--cap-memory", action="store_true", help="apply the existing 4 GiB job limit")
    parser.add_argument("--pack", type=Path, default=PACK)
    args = parser.parse_args()
    if args.trials < 1 or args.seconds is not None and not 1 <= args.seconds <= 600:
        parser.error("use at least one trial and a sample duration of 1 to 600 seconds")
    if not 1 <= args.fps <= 1000 or min(args.size) < 1:
        parser.error("frame limit and size must be positive, with an FPS limit of up to 1000")
    repo_revision = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    args.pack = args.pack.resolve(strict=True)
    clients = [("after", args.after.resolve(strict=True), args.after_revision)]
    if args.before:
        clients.insert(0, ("before", args.before.resolve(strict=True), args.before_revision))
    modes = ("capped", "uncapped") if args.mode == "both" else (args.mode,)
    requested = args.case or ["natural"]
    cases = CASES if "all" in requested else dict.fromkeys(requested)
    root = args.output.resolve()
    root.mkdir(parents=True)
    dump(root / "manifest.json", {
        "harness_revision": repo_revision, "hardware": hardware(), "resource_pack": information(args.pack),
        "rustc": subprocess.check_output(["rustc", "-Vv"], cwd=ROOT, text=True).strip(),
        "client": {label: {**information(path), "revision": revision} for label, path, revision in clients},
        "backend": args.backend, "mode": modes, "capped_fps": args.fps, "size": args.size,
        "smooth_lighting": True, "warmup_s": WARMUP, "trials": args.trials, "gpu_queries": args.gpu,
        "commit_limit_bytes": MEMORY_BUDGET if args.cap_memory else None,
        "cases": {name: {**vars(CASES[name]), "seconds": args.seconds or CASES[name].seconds}
                  for name in cases},
    })
    index = []
    for name in cases:
        case = CASES[name]
        seconds = args.seconds or case.seconds
        directory = root / name
        directory.mkdir()
        fixture = directory / "fixture.sqlite3"
        run_baseline(case.fixture[0], fixture, *case.fixture[1:])
        initial = world_state(fixture)
        dump(directory / "fixture.json", initial)
        actions = directory / "actions.json"
        commands = replay_actions(case, seconds)
        actions.write_text(json.dumps(commands, separators=(",", ":")), encoding="utf-8")
        digest = None
        for mode in modes:
            for trial in range(1, args.trials + 1):
                order = clients if trial % 2 else clients[::-1]
                for label, client, _ in order:
                    folder = directory / f"{mode}-{trial}-{label}"
                    print(f"{name} {mode} {trial}/{args.trials} {label}", flush=True)
                    result = run_case(args, case, client, mode, fixture, actions, folder, seconds)
                    verify(case, initial, result, commands)
                    digest = digest or result["world"]["sha256"]
                    matched = digest == result["world"]["sha256"]
                    index.append({"case": name, "mode": mode, "trial": trial, "client": label,
                                  "world_matched": matched, "summary": str((folder / "summary.json").relative_to(root))})
                    dump(root / "runs.json", index)
                    if not matched:
                        raise ValueError(f"authoritative state diverged in {folder}")
                    print(f"  {result['fps']:.1f} FPS, frame P99 {result['frame_interval_us']['p99']/1000:.2f} ms, "
                          f"Tick P99 {result['tick_us']['p99']/1000:.2f} ms", flush=True)


if __name__ == "__main__":
    main()
