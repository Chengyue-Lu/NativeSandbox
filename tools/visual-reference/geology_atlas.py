import argparse
from pathlib import Path

import matplotlib.pyplot as plt
from matplotlib.colors import LinearSegmentedColormap, LightSource, Normalize, to_rgb
from matplotlib.font_manager import FontProperties, fontManager
from matplotlib.patches import Patch
import numpy as np

from compare import CJK_FONT


ROOT = Path(__file__).resolve().parents[2]
HALF = 2048
ZOOM = 768
BOTTOM = -48
HEIGHT_COLORS = LinearSegmentedColormap.from_list(
    "uplands", ["#38644c", "#87a37b", "#c2ad81", "#e2d7bf"]
)
HEIGHT_NORM = Normalize(15, 160)
MATERIALS = {
    0: ("空气", "#eef3f5"),
    5: ("基底", "#354047"),
    6: ("石头", "#a1a6a8"),
    7: ("表土", "#9e7950"),
    8: ("草地", "#6c9054"),
    9: ("树干", "#785938"),
    10: ("树叶", "#6c9054"),
    12: ("铁矿", "#d37741"),
    15: ("短草", "#6c9054"),
    20: ("砂砾", "#cfbd8c"),
    25: ("水面", "#4d90a9"),
    62: ("砂砾", "#cfbd8c"),
    59: ("表土", "#9e7950"),
    63: ("植被", "#6c9054"),
    64: ("植被", "#6c9054"),
    81: ("积雪", "#f7faf9"),
    85: ("安山岩", "#847d98"),
    86: ("凝灰岩", "#657d73"),
}
LANDFORMS = [("平原", "#c2ca9a"), ("丘陵", "#a39361"), ("高原", "#9b7992"), ("河谷", "#799bb1"),
             ("漫滩", "#8fbc80"), ("高山", "#827a78")]
BIOMES = [("草地", "#adc16c"), ("林地", "#4d805b"), ("灌丛", "#d5ae72"),
          ("雪地", "#e0e7ea"), ("河岸", "#87b9a5"), ("沙漠", "#d8bd79"),
          ("针叶林", "#3c6867"), ("高山草甸", "#a2b66e"), ("裸岩峰", "#868482")]


def plot(source: Path, seeds: list[int]) -> None:
    fontManager.addfont(str(CJK_FONT))
    latin_font = ROOT / "engine/client/assets/DejaVuSans.ttf"
    fontManager.addfont(str(latin_font))
    plt.rcParams["font.family"] = [
        FontProperties(fname=str(latin_font)).get_name(),
        FontProperties(fname=str(CJK_FONT)).get_name(),
    ]
    plt.rcParams["axes.unicode_minus"] = False
    figure, grid = plt.subplots(
        2, len(seeds), figsize=(5 * len(seeds), 7.1), squeeze=False,
        gridspec_kw={"height_ratios": [4.0, 1.35]},
    )
    figure.patch.set_facecolor("#f6f7f5")
    figure.subplots_adjust(left=0.06, right=0.96, bottom=0.13, top=0.86, wspace=0.18, hspace=0.32)
    figure.text(0.06, 0.972, "多种子地形对比", fontsize=21, weight="bold", color="#263534", va="top")
    figure.text(0.061, 0.922, "每张俯视图覆盖 4,096 × 4,096 方块 · 标线对应下方的 Z = 0 剖面",
                fontsize=11, color="#49605d", va="top")

    palette = np.empty((256, 3))
    palette[:] = [0.3, 0.3, 0.3]
    for state, (_, color) in MATERIALS.items():
        palette[state] = to_rgb(color)

    for index, seed in enumerate(seeds):
        array = np.fromfile(source / f"{seed}-surface.bin", dtype=np.uint8).reshape(512, 512, 4)
        height, wet = array[:, :, 0], array[:, :, 1].astype(bool)
        base = HEIGHT_COLORS(HEIGHT_NORM(height))[:, :, :3]
        shade = LightSource(azdeg=315, altdeg=40).hillshade(
            height.astype(float), vert_exag=3.0, dx=8.0, dy=8.0
        )
        shaded = np.clip(base * (0.69 + 0.47 * shade[:, :, None]), 0, 1)
        shaded[wet] = palette[25]
        top = grid[0, index]
        top.imshow(shaded, extent=(-HALF, HALF, HALF, -HALF), interpolation="nearest")
        top.plot([-ZOOM, ZOOM], [0, 0], color="#fbf5e4", linewidth=1.4)
        top.scatter([-ZOOM, ZOOM], [0, 0], color="#fbf5e4", s=10)
        top.set_title(f"种子 {seed}  ·  高程 {height.min()}–{height.max()}", loc="left", fontsize=12)
        top.set(xticks=[-2048, 0, 2048], yticks=[-2048, 0, 2048], xlabel="X / 方块")
        top.tick_params(labelsize=8, length=2)
        if index == 0:
            top.set_ylabel("Z / 方块", fontsize=9)

        profile = np.fromfile(source / f"{seed}-profile.bin", dtype=np.uint8).reshape(2 * HALF, -1)
        top_y = BOTTOM + profile.shape[1]
        profile = profile[HALF - ZOOM:HALF + ZOOM].T
        cut = grid[1, index]
        cut.imshow(palette[profile], extent=(-ZOOM, ZOOM, BOTTOM, top_y), origin="lower",
                   interpolation="nearest", aspect="auto")
        cut.set(xticks=[-768, 0, 768], yticks=[-48, 0, 64], xlabel="X / 方块")
        cut.tick_params(labelsize=8, length=2)
        if index == 0:
            cut.set_ylabel("Y / 方块", fontsize=9)
        print(f"{seed}: min={height.min()} max={height.max()} water={wet.mean():.2%}")

    figure.legend(handles=[Patch(color=MATERIALS[state][1], label=MATERIALS[state][0])
                           for state in (25, 20, 7, 6, 85, 86, 81, 12, 5)],
                  loc="lower center", ncols=9, frameon=False, fontsize=10, bbox_to_anchor=(0.5, 0.025))
    figure.savefig(source / "seed-comparison.png", dpi=155, facecolor=figure.get_facecolor())

    figure, grid = plt.subplots(2, len(seeds), figsize=(5 * len(seeds), 9), squeeze=False)
    figure.patch.set_facecolor("#f6f7f5")
    figure.subplots_adjust(left=0.07, right=0.96, bottom=0.10, top=0.86, wspace=0.16, hspace=0.23)
    figure.text(0.07, 0.967, "同一地形上的地貌与群系", fontsize=21, weight="bold", color="#263534", va="top")
    figure.text(0.071, 0.916, "每张图覆盖 4,096 × 4,096 方块 · 同一高原可出现不同的地表群系",
                fontsize=11, color="#49605d", va="top")
    for index, seed in enumerate(seeds):
        array = np.fromfile(source / f"{seed}-surface.bin", dtype=np.uint8).reshape(512, 512, 4)
        for row, legend in enumerate((LANDFORMS, BIOMES)):
            classes = array[:, :, row + 2]
            view = np.array([to_rgb(color) for _, color in legend])[classes]
            view[array[:, :, 1].astype(bool)] = to_rgb(MATERIALS[25][1])
            axes = grid[row, index]
            axes.imshow(view, extent=(-HALF, HALF, HALF, -HALF), interpolation="nearest")
            if row == 0:
                axes.set_title(f"种子 {seed}", loc="left", fontsize=12)
            if index == 0:
                axes.set_ylabel("地貌" if row == 0 else "群系", fontsize=11, labelpad=9)
            axes.set(xticks=[-HALF, 0, HALF] if row else [], yticks=[])
            axes.tick_params(labelsize=8, length=2)
            print(f"{seed} " + " / ".join(f"{name} {(classes == i).mean():.1%}"
                                          for i, (name, _) in enumerate(legend)))
    legend = [Patch(color=color, label=name) for name, color in LANDFORMS + BIOMES + [("水面", MATERIALS[25][1])]]
    figure.legend(handles=legend, loc="lower center", ncols=8, frameon=False,
                  fontsize=10, bbox_to_anchor=(0.5, 0.03))
    figure.savefig(source / "landforms-biomes.png", dpi=145, facecolor=figure.get_facecolor())


def compare_rivers(source: Path, previous: Path) -> None:
    figure, axes = plt.subplots(1, 2, figsize=(12, 4.25), sharey=True)
    figure.patch.set_facecolor("#f6f7f5")
    figure.subplots_adjust(left=0.09, right=0.97, bottom=0.19, top=0.74, wspace=0.15)
    figure.text(0.09, 0.96, "平原河道与高原峡谷", fontsize=20, weight="bold", color="#263534", va="top")
    figure.text(0.09, 0.855, "同一种子、同一横截面 · Z = 0 · 距离按 X 方向计算", fontsize=10, color="#49605d")
    for panel, seed, center, title in zip(axes, (1122, 263), (-562, -626), ("平原浅河与漫滩", "高原深切河谷"), strict=True):
        offsets = np.arange(-90, 91)
        for directory, label, style in [(source, "版本 4", "-"), (previous, "版本 3", "--")]:
            data = np.fromfile(directory / f"{seed}-profile.bin", dtype=np.uint8).reshape(2 * HALF, -1)
            columns = data[center + HALF + offsets]
            ground = np.isin(columns, [5, 6, 7, 8, 12, 20, 59, 62, 85, 86])
            elevation = np.where(ground, np.arange(BOTTOM, BOTTOM + data.shape[1]), BOTTOM - 1).max(axis=1)
            panel.plot(offsets, elevation, linestyle=style, color="#334c43" if style == "-" else "#a46b4b", label=label)
            if style == "-":
                panel.fill_between(offsets, elevation, 10, color="#a3b398", alpha=0.68)
                panel.fill_between(offsets, elevation, 20, where=(columns == 25).any(axis=1), color="#4d90a9")
        panel.set_title(f"{title}  ·  种子 {seed}  /  X = {center}", loc="left", fontsize=11)
        panel.set(xlabel="距河道样本中心 / 方块", ylim=(10, 88), xlim=(-90, 90))
        panel.axhline(20, color="#4d90a9", linewidth=0.65, linestyle=":", zorder=0)
        panel.grid(axis="y", color="#d9e2df", alpha=0.6)
    axes[0].set_ylabel("地面 Y / 方块")
    axes[1].legend(loc="upper right", frameon=False, fontsize=9)
    figure.savefig(source / "river-sections.png", dpi=155, facecolor=figure.get_facecolor())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description="Plot native geology atlas samples")
    parser.add_argument("directory", nargs="?", type=Path, default=ROOT / "target" / "terrain-atlas")
    parser.add_argument("seeds", nargs="*", type=int, default=[1122, 263, 20261209])
    parser.add_argument("--compare-with", type=Path, help="directory containing version 3 transects")
    args = parser.parse_args()
    plot(args.directory, args.seeds)
    if args.compare_with:
        compare_rivers(args.directory, args.compare_with)
