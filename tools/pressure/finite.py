"""Replay the finite-fluid pressure fixture and sample it under the DX12 memory cap."""

import argparse
import csv
import json
from pathlib import Path
import sqlite3

from run import CLIENT, MEMORY_BUDGET, PACK, WARMUP, dump, percentiles, profile_process, run_baseline, summarize


SECONDS = 20
TIMINGS = ("total_us", "contact_us", "outlet_us", "movement_us", "thin_us", "volume_visits")


def headless(folder):
    run_baseline("finite-sim", folder)
    result = {}
    for size in ("small", "large"):
        ledger = json.loads((folder / f"{size}.json").read_text(encoding="utf-8"))
        with (folder / f"{size}.csv").open(newline="", encoding="utf-8") as file:
            ticks = list(csv.DictReader(file))
        assert len(ticks) == SECONDS * 20
        phases = {}
        for phase, rows in (
            ("before_stop", [row for row in ticks if int(row["tick"]) < ledger["stop_tick"]]),
            ("after_stop", [row for row in ticks if int(row["tick"]) >= ledger["stop_tick"]]),
        ):
            phases[phase] = {key: percentiles([int(row[key]) for row in rows]) for key in TIMINGS}
            phases[phase]["ticks_over_50ms"] = sum(int(row["total_us"]) > 50_000 for row in rows)
            phases[phase]["max_tick_us"] = max(int(row["total_us"]) for row in rows)
        result[size] = {**ledger, **phases}
    dump(folder / "summary.json", result)
    return result


def graphics(folder, expected):
    run_baseline("finite-profile", folder)
    world = folder / "world.sqlite3"
    peak = profile_process(
        [CLIENT, "--world", world, "--resource-pack", "26.3", PACK,
         "--view-radius", "16", "--render-radius", "32", "--frame-limit", "0", "--vsync",
         "--profile", folder / "profile.csv", str(SECONDS), "--profile-actions", folder / "actions.json"],
        folder, SECONDS, cap=True,
    )
    return graphics_summary(folder, expected, peak)


def graphics_summary(folder, expected, peak):
    world = folder / "world.sqlite3"
    result = summarize(folder, SECONDS)
    # The client CSV counts the original level-based scheduler in these fields.
    for key in ("fluid_scheduler", "peak_fluid_pending", "final_fluid_pending"):
        result.pop(key, None)
    with (folder / "profile.csv").open(newline="", encoding="utf-8") as file:
        turns = [
            int(row["present_interval_us"]) for row in csv.DictReader(file)
            if row["event"] == "frame" and int(row["elapsed_us"]) >= WARMUP * 1_000_000
            and (70 <= int(row["tick"]) % 240 <= 82 or 150 <= int(row["tick"]) % 240 <= 162)
        ]
    turn_intervals = percentiles(turns)
    with sqlite3.connect(world.resolve().as_uri() + "?mode=ro", uri=True) as db:
        assert db.execute("PRAGMA user_version").fetchone()[0] == 4
        state = json.loads(db.execute("SELECT metadata FROM world").fetchone()[0])
    reopened = json.loads(run_baseline("check", world))
    assert reopened == {"tick": 700, "sections": 5244, "streaming": False}
    assert state["tick"] == reopened["tick"]
    water = state["finite_water"]
    lava = water["lava"]
    water["cooling_water"] = lava["cooling_water"]
    for key, stored in (("water", water), ("lava", lava)):
        actual = sum(volume for _, volume in stored["volumes"])
        assert actual == expected[key]["stored"]
        for metric in ("supplied", "collected", "cooled", "thin_cutoff", "cooling_water"):
            if metric in expected[key]:
                assert stored.get(metric, 0) == expected[key][metric], (key, metric)
    assert peak <= MEMORY_BUDGET
    result.update(
        memory_limit_bytes=MEMORY_BUDGET, job_peak_process_commit=peak,
        turn_interval_us=turn_intervals, reopened=reopened, final_ledger_matches_headless=True,
        passed_fps=result["fps"] > 120
        and result["present_interval_us"]["p99"] <= 8333 and turn_intervals["p99"] <= 8333,
        passed_ticks=result["peak_tick_backlog"] == 0 and result["over_50ms_ticks"] == 0,
    )
    dump(folder / "summary.json", result)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    args = parser.parse_args()
    directory = args.directory.resolve()
    directory.mkdir(parents=True)
    simulation = headless(directory / "headless")
    print("Headless replay verified. Starting the 35-second DX12 run.", flush=True)
    result = graphics(directory / "dx12", simulation["large"])
    print(f"{result['fps']:.1f} FPS, turn P99 {result['turn_interval_us']['p99']} µs, "
          f"Tick P99 {result['tick_us']['p99']} µs, frames passed={result['passed_fps']}", flush=True)


if __name__ == "__main__":
    main()
