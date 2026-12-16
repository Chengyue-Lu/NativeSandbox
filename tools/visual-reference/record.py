"""Record the live client playing a repeatable block, fluid, fire, and chest scene."""

import argparse
import csv
import ctypes as c
from ctypes import wintypes
import json
from pathlib import Path
import shutil
import sqlite3
import subprocess
from tempfile import TemporaryDirectory
import time

from compare import CJK_FONT, DEVELOPMENT, REFERENCES, run

CAPTIONS = [
    ("00:00:01,000", "00:00:05,500", "箱盖开合，漏斗向熔炉供矿"),
    ("00:00:05,500", "00:00:09,500", "右侧水从台阶落下，浅水边缘形成斜面"),
    ("00:00:09,500", "00:00:13,500", "中间水流与岩浆相遇，交界处生成圆石"),
    ("00:00:13,500", "00:00:16,700", "采集方块，掉落物浮动，圆石再生"),
    ("00:00:16,700", "00:00:18,300", "左侧木板被点燃，火蔓延并烧毁掉落物"),
    ("00:00:18,300", "00:00:23,000", "水扑灭火焰，移除水源后水流退去"),
    ("00:00:23,000", "00:00:27,800", "两口箱子错峰开合，圆石再次生成"),
]


def prepare(save, replay):
    blocks = {(x, 0, z): "stone" for x in range(16) for z in range(16)}
    blocks.update({(7, y, 0): "stone" for y in range(1, 4)})
    for x in range(4, 10):
        for z in (9, 10, 11):
            if z != 10 or x in (4, 9):
                blocks[x, 1, z] = "frosted_glass"
    blocks.pop((6, 0, 10))
    for x in (1, 4):
        for z in range(4, 9):
            blocks[x, 1, z] = "stone"
    blocks[2, 1, 7] = "stone"
    blocks[2, 2, 7] = "stone"
    bins = [(6, 1, 5), (8, 1, 5)]
    for point in bins:
        blocks[point] = "stone_bound_chest"
    furnace, hopper = (9, 1, 4), (9, 2, 4)
    blocks[furnace] = "furnace"
    blocks[hopper] = "hopper"
    wood = [(11, 1, 7), (12, 1, 7), (12, 1, 8), (13, 1, 7), (13, 1, 8)]
    for point in wood:
        blocks[point] = "planks"

    with sqlite3.connect(save) as db:
        states = ["sandbox:air"] + sorted({"sandbox:" + block for block in blocks.values()})
        cells = [0] * 4096
        for (x, y, z), block in blocks.items():
            cells[x + 16 * z + 256 * y] = states.index("sandbox:" + block)
        db.execute("UPDATE section SET data=? WHERE x=0 AND y=0 AND z=0",
                   (json.dumps({"palette": states, "cells": cells}),))
        meta = json.loads(db.execute("SELECT metadata FROM world").fetchone()[0])
        meta.update(tick=0, feet=[7.5, 4.0, 0.5], yaw=3.14159265, pitch=-0.56, vertical_speed=0.0)
        mode = meta["survival"]
        mode["furnaces"] = [{"position": furnace, "input": 0, "fuel": {"item": "coal", "count": 1},
                             "output": 0, "heat_left": 0, "progress": 0}]
        mode["hoppers"] = [{"position": hopper, "outlet": [0, -1, 0], "cooldown": 0,
                            "slots": [{"item": "iron_ore", "count": 8}, None, None, None, None]}]
        mode["bins"] = [{"position": point, "ingots": 0, "cooldown": 0} for point in bins]
        db.execute("UPDATE world SET metadata=?", (json.dumps(meta),))

    events = [
        (55, [0, 1], "bins-open"),
        (100, [0, 1], "bins-close"),
        (112, [2, 3, 7], "sandbox:spring"),
        (185, [5, 1, 10], "sandbox:spring"),
        (197, [8, 1, 10], "sandbox:lava_source"),
        (272, [7, 1, 10], "harvest"),
        (280, [6, 1, 7], "sandbox:dirt"),
        (293, [10, 2, 7], "sandbox:dirt"),
        (318, [6, 1, 7], "harvest"),
        (335, [10, 1, 7], "sandbox:fire"),
        (347, [10, 2, 7], "harvest"),
        (364, [10, 2, 7], "sandbox:spring"),
        (402, [10, 2, 7], "sandbox:air"),
        (424, [2, 3, 7], "sandbox:air"),
        (462, [0, 2], "bins-open"),
        (473, [1, 2], "bins-open"),
        (490, [7, 1, 10], "harvest"),
        (515, [0, 1], "bins-close"),
    ]
    replay.write_text(json.dumps(events), encoding="utf-8")


def client_window(process):
    user = c.windll.user32
    callback_type = c.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    user.EnumWindows.argtypes = [callback_type, wintypes.LPARAM]
    user.GetWindowThreadProcessId.argtypes = [wintypes.HWND, c.POINTER(wintypes.DWORD)]
    user.IsWindowVisible.argtypes = [wintypes.HWND]
    until = time.monotonic() + 10
    while process.poll() is None and time.monotonic() < until:
        windows = []

        @callback_type
        def check(window, _):
            owner = wintypes.DWORD()
            user.GetWindowThreadProcessId(window, c.byref(owner))
            if owner.value == process.pid and user.IsWindowVisible(window):
                windows.append(window)
                return False
            return True

        user.EnumWindows(check, 0)
        if windows:
            return windows[0]
        time.sleep(0.08)
    raise RuntimeError("The replay client did not open a recording window")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    output = args.output.resolve()
    output.mkdir(parents=True)
    exe = DEVELOPMENT / "target/release/engine-client.exe"
    archive = REFERENCES / "minecraft-26.3/client.jar"
    save, replay, samples = (output / name for name in ("world.sqlite3", "replay.json", "profile.csv"))
    run(exe, "--runtime-lab", "--world", save, "--smoke", backend="dx12")
    prepare(save, replay)
    captions = "\n\n".join(f"{index}\n{start} --> {end}\n{text}"
                            for index, (start, end, text) in enumerate(CAPTIONS, 1))
    (output / "timeline.srt").write_text(captions + "\n", encoding="utf-8")
    with (
        TemporaryDirectory(prefix="subtitle-font-", dir=output) as font_dir,
        (output / "client.log").open("w", encoding="utf-8") as log,
    ):
        fonts = Path(font_dir)
        shutil.copyfile(CJK_FONT, fonts / CJK_FONT.name)
        with subprocess.Popen(
            [exe, "--world", save, "--resource-pack", "26.3", archive,
             "--render-radius", "1", "--frame-limit", "60", "--profile", samples, "20",
             "--profile-fixed-camera", "--profile-actions", replay],
            cwd=DEVELOPMENT, stdout=log, stderr=subprocess.STDOUT,
        ) as client:
            try:
                window = client_window(client)
                subprocess.run(
                    ["ffmpeg", "-hide_banner", "-loglevel", "warning", "-f", "lavfi",
                     "-i", f"gfxcapture=hwnd={window}:capture_cursor=0:display_border=1:max_framerate=30,"
                           "hwdownload,format=bgra",
                     "-t", "31", "-vf", f"scale=1600:-2,fps=30,subtitles=timeline.srt:fontsdir={fonts.name}:"
                     "force_style='FontName=Sandbox Catalog Sans,FontSize=19,Outline=1,Shadow=0,MarginV=18'",
                     "-c:v", "libx264",
                     "-preset", "fast", "-crf", "18", "-pix_fmt", "yuv420p",
                     "-movflags", "+faststart", output / "world-replay.mp4"],
                    cwd=output, check=True, timeout=45,
                )
                if client.wait(timeout=20) != 0:
                    raise RuntimeError("The replay client exited with an error")
            finally:
                if client.poll() is None:
                    client.terminate()
    metrics = ["bin_lids_opened", "bin_lids_closed", "hopper_moves", "water_edits", "lava_edits", "fluid_reactions",
               "terrain_placed", "terrain_removed", "drops_spawned", "drops_removed",
               "fires_spread", "fires_extinguished"]
    with samples.open(encoding="utf-8", newline="") as stream:
        ticks = [row for row in csv.DictReader(stream) if row["event"] == "tick"]
    counts = {metric: sum(int(row[metric]) for row in ticks) for metric in metrics}
    with sqlite3.connect(save) as db:
        meta = json.loads(db.execute("SELECT metadata FROM world").fetchone()[0])
        counts["iron_ingots"] = meta["survival"]["furnaces"][0]["output"]
    (output / "activity.json").write_text(json.dumps(counts, indent=2), encoding="utf-8")
    missing = [metric for metric, count in counts.items() if count == 0]
    if missing:
        raise RuntimeError(f"No observed events for: {', '.join(missing)}")
    print(output / "world-replay.mp4")


if __name__ == "__main__":
    main()
