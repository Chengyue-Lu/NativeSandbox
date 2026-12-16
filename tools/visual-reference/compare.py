"""Capture the same frozen native sample with the local 26.3 resource archive."""

import argparse
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import tempfile


DEVELOPMENT = Path(__file__).resolve().parents[2]
REFERENCES = DEVELOPMENT.parent / "references"
FONT_DIR = DEVELOPMENT.parent / "MC_Pixel_Studio/assets/engine"
CJK_FONT = FONT_DIR / "SandboxCatalogSans-Regular.ttf"
LATIN_FONT = FONT_DIR / "DejaVuSans.ttf"


def run(exe, *arguments, backend):
    subprocess.run(
        [exe, *arguments],
        cwd=DEVELOPMENT,
        env={**os.environ, "WGPU_BACKEND": backend},
        check=True,
        timeout=35,
    )


def arrange_sample(save, front=False):
    blocks = {
        (2, 1, 5): "log",
        (3, 1, 5): "grass",
        (4, 1, 5): "dirt",
        (6, 1, 5): "leaves",
        (8, 1, 5): "planks",
        (9, 1, 5): "sand",
        (1, 1, 4): "shallow_flow_1",
        (2, 1, 4): "shallow_flow_3",
        (4, 1, 4): "shallow_flow_2",
        (4, 1, 3): "stone",
        (5, 1, 3): "cobblestone",
        (6, 1, 3): "obsidian",
        (7, 1, 3): "lava_flow_3",
        (7, 1, 4): "lava_flow_1",
        (3, 1, 4): "stone",
        (5, 1, 4): "stone",
        (8, 1, 3): "fire",
        (9, 1, 3): "fire",
        (8, 1, 4): "stone",
        (3, 2, 4): "stone_bound_chest",
        (5, 2, 4): "stone_bound_chest",
        (8, 2, 4): "stone_bound_chest",
    }
    with sqlite3.connect(save) as db:
        stored = db.execute("SELECT data FROM section WHERE x=0 AND y=0 AND z=0").fetchone()
        section = json.loads(stored[0])
        for (x, y, z), kind in blocks.items():
            name = "sandbox:" + kind
            if name not in section["palette"]:
                section["palette"].append(name)
            section["cells"][x + 16 * z + 256 * y] = section["palette"].index(name)
        db.execute("UPDATE section SET data=? WHERE x=0 AND y=0 AND z=0", (json.dumps(section),))
        version, raw = db.execute("SELECT revision, metadata FROM world").fetchone()
        meta = json.loads(raw)
        meta.update(tick=0, feet=[5.75, 2.15, 0.75], yaw=3.14159265, pitch=-0.4, vertical_speed=0.0)
        if front:
            meta.update(feet=[8.5, 2.02, 1.6], pitch=-0.28)
        meta["survival"]["furnaces"][0]["heat_left"] = 1
        meta["survival"]["furnaces"][1]["heat_left"] = 0
        meta["survival"]["bins"] = [
            {"position": [3, 2, 4], "ingots": 0, "cooldown": 0,
             "lid": {"since": 0, "from": 10, "open": True}},
            {"position": [5, 2, 4], "ingots": 0, "cooldown": 0,
             "lid": {"since": 0, "from": 3, "open": True}},
            {"position": [8, 2, 4], "ingots": 0, "cooldown": 0},
        ]
        db.execute("UPDATE world SET metadata=?", (json.dumps(meta),))
        return version


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, default=DEVELOPMENT / "target/debug/engine-client.exe")
    parser.add_argument("--vulkan", action="store_true", help="also capture 26.3 using Vulkan")
    parser.add_argument("--front", action="store_true", help="face the closed chest directly")
    args = parser.parse_args()
    exe = args.exe.resolve(strict=True)
    target = DEVELOPMENT / "target"
    target.mkdir(exist_ok=True)
    work = Path(tempfile.mkdtemp(prefix="appearance-", dir=target))
    save = work / "sample.sqlite3"
    run(exe, "--runtime-lab", "--world", save, "--smoke", backend="dx12")
    revision = arrange_sample(save, args.front)
    reference = REFERENCES / "minecraft-26.3" / "client.jar"
    for backend in ("dx12", "vulkan") if args.vulkan else ("dx12",):
        frame = work / f"26.3-{backend}.png"
        run(exe, "--runtime-lab", "--world", save, "--resource-pack", "26.3", reference,
            "--capture-frame", frame, backend=backend)
    with sqlite3.connect(save) as db:
        found = db.execute("SELECT revision, metadata FROM world").fetchone()
        if found[0] != revision or json.loads(found[1])["tick"] != 0:
            raise RuntimeError("the capture advanced or saved the comparison world")
    print(f"Same camera, saved tick 0, frames in {work}")


if __name__ == "__main__":
    main()
