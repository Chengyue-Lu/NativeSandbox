"""Capture frozen rows from the native block gallery and label the samples."""

import argparse
import json
import math
import shutil
import sqlite3
import tempfile
from contextlib import closing
from itertools import groupby
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont, ImageOps

from compare import DEVELOPMENT, REFERENCES, run


FILES = {
    "land": "01-terrain.png",
    "plants": "02-plants.png",
    "building": "03-building.png",
    "fluids": "04-fluids.png",
    "signals": "05-signals.png",
    "details": "06-variants.png",
    "wheat": "07-wheat.png",
}


def frame_for(exe, database, row, image):
    with closing(sqlite3.connect(database)) as store, store:
        metadata = json.loads(store.execute("SELECT metadata FROM world").fetchone()[0])
        metadata.update(feet=row["feet"], yaw=math.pi, pitch=row["pitch"], vertical_speed=0.0)
        store.execute("UPDATE world SET metadata=?", (json.dumps(metadata),))
    archive = REFERENCES / "minecraft-26.3" / "client.jar"
    run(exe, "--world", database, "--resource-pack", "26.3", archive,
        "--capture-frame", image, "--view-radius", "2", "--render-radius", "2", backend="dx12")


def sample_tile(frame, card, row):
    x, y, z = card["position"]
    camera_x, camera_y, camera_z = row["feet"]
    pitch = row["pitch"]
    dx = x + 0.5 - camera_x
    dy = y + 0.65 - camera_y - 1.54
    dz = z + 0.5 - camera_z
    depth = dy * math.sin(pitch) + dz * math.cos(pitch)
    vertical = dy * math.cos(pitch) - dz * math.sin(pitch)
    scale = frame.height / (2 * math.tan(math.radians(67 / 2))) / depth
    sx = frame.width / 2 - dx * scale
    sy = frame.height / 2 - vertical * scale
    bounds = (sx - 1.27 * scale, sy - 1.29 * scale, sx + 1.27 * scale, sy + 1.29 * scale)
    if any(value < 0 for value in bounds) or bounds[2] > frame.width or bounds[3] > frame.height:
        raise ValueError(f"Panel {card['code']} would be clipped by the capture")
    sample = frame.crop(tuple(round(value) for value in bounds))
    return ImageOps.fit(sample, (206, 206), method=Image.Resampling.LANCZOS)


def write_sheet(directory, group, rows, frames):
    body_font = ImageFont.truetype("C:/Windows/Fonts/msyh.ttc", 18)
    label_font = ImageFont.truetype("C:/Windows/Fonts/msyh.ttc", 19)
    title_font = ImageFont.truetype("C:/Windows/Fonts/msyhbd.ttc", 30)
    mono_font = ImageFont.truetype("C:/Windows/Fonts/consola.ttf", 15)
    canvas = Image.new("RGB", (1368, 112 + 272 * len(rows)), "#f2f4ef")
    draw = ImageDraw.Draw(canvas)
    draw.text((28, 17), rows[0]["title"], fill="#193431", font=title_font)
    draw.text((30, 63), "原生检查场 · 26.3 资源 · 固定画面", fill="#4b625f", font=body_font)
    for index, (row, filename) in enumerate(zip(rows, frames, strict=True)):
        with Image.open(filename).convert("RGB") as frame:
            for col, card in enumerate(row["cards"]):
                x, y = 28 + col * 219, 103 + index * 272
                draw.rounded_rectangle((x, y, x + 211, y + 257), radius=6, fill="#fffefa")
                canvas.paste(sample_tile(frame, card, row), (x + 3, y + 3))
                draw.text((x + 8, y + 214), f"{card['code']}  {card['label']}", fill="#193431", font=label_font)
                draw.text((x + 8, y + 239), card["id"].split(":")[1], fill="#57716d", font=mono_font)
    canvas.save(directory / FILES[group])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("world", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--exe", type=Path, default=DEVELOPMENT / "target/release/engine-client.exe")
    parser.add_argument("--group", choices=FILES)
    args = parser.parse_args()
    output = args.output.resolve(strict=True)
    world = args.world.resolve(strict=True)
    exe = args.exe.resolve(strict=True)
    rows = json.loads((output / "positions.json").read_text(encoding="utf-8-sig"))
    target = (DEVELOPMENT / "target").resolve(strict=True)
    with tempfile.TemporaryDirectory(prefix="gallery-capture-", dir=target) as work:
        scratch = Path(work).resolve(strict=True)
        assert scratch.parent == target
        camera = scratch / "camera.sqlite3"
        shutil.copy2(world, camera)
        for group, grouped_rows in groupby(rows, key=lambda row: row["group"]):
            if args.group and group != args.group:
                continue
            group_rows = list(grouped_rows)
            frames = []
            for index, row in enumerate(group_rows):
                filename = scratch / f"{group}-{index}.png"
                frame_for(exe, camera, row, filename)
                frames.append(filename)
            write_sheet(output, group, group_rows, frames)
    lines = ["# 方块检查场", "", "图卡使用原生世界快照，编号与方块状态对应。V 开头是连接、朝向或开合样本，W 开头是小麦生长阶段。", ""]
    for group, grouped_rows in groupby(rows, key=lambda row: row["group"]):
        group_rows = list(grouped_rows)
        lines += [f"## {group_rows[0]['title']}", "", f"[打开图卡]({FILES[group]})", "",
                  "| 编号 | 方块 | 注册名 | 游戏坐标 X, Y, Z |", "|---|---|---|---|"]
        for row in group_rows:
            for card in row["cards"]:
                position = ", ".join(map(str, card["position"]))
                lines.append(f"| {card['code']} | {card['label']} | `{card['id']}` | `{position}` |")
        lines.append("")
    (output / "index.md").write_text("\n".join(lines), encoding="utf-8")


if __name__ == "__main__":
    main()
