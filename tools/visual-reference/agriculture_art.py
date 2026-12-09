"""Prepare the pinned MIT agriculture overlays for the local 26.3 resource pack."""

import argparse
from pathlib import Path
from urllib.request import urlretrieve
from zipfile import ZIP_DEFLATED, ZipFile


ROOT = Path(__file__).resolve().parents[2]
TARGET = ROOT / "target"
DELIGHT = "dd8b9b0bfec916a2da88a6d64e3a37f4a02c3259"
CROPTOPIA = "bae8e837dbb1743fd6b73a93cc320f0c0800fc14"


def archive(cache, name, repo, revision):
    path = cache / f"{name}.zip"
    if not path.exists():
        temporary = path.with_suffix(".download")
        urlretrieve(f"https://codeload.github.com/{repo}/zip/{revision}", temporary)
        temporary.replace(path)
    return ZipFile(path)


def copy(output, sources, source, target):
    data = sources.read(source)
    if not data.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError(f"Expected PNG: {source}")
    output.writestr(f"assets/sandbox/textures/{target}.png", data)


def crop(output, sources, base, name, wild, stages, seed, produce):
    for target, texture in zip(
        (f"wild_{name}", f"{name}_crop", f"young_{name}", f"ripe_{name}"),
        (wild, *stages), strict=True,
    ):
        copy(output, sources, f"{base}/block/{texture}.png", f"block/{target}")
    copy(output, sources, f"{base}/item/{seed}.png", f"item/{name}_seeds")
    copy(output, sources, f"{base}/item/{produce}.png", f"item/{name}")


def prepare(path):
    cache = TARGET / "agriculture-sources"
    cache.mkdir(parents=True, exist_ok=True)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(".tmp")
    with (
        archive(cache, "delight", "vectorwing/FarmersDelight", DELIGHT) as delight,
        archive(cache, "croptopia-v3", "ExcessiveAmountsOfZombies/Croptopia", CROPTOPIA) as croptopia,
        ZipFile(temporary, "w", compression=ZIP_DEFLATED) as output,
    ):
        fd = f"FarmersDelight-{DELIGHT}"
        ct = f"Croptopia-{CROPTOPIA}"
        output.writestr("licenses/FarmersDelight.txt", delight.read(f"{fd}/LICENSE"))
        output.writestr("licenses/Croptopia.txt", croptopia.read(f"{ct}/LICENSE"))
        fd += "/src/main/resources/assets/farmersdelight/textures"
        ct += "/common/src/main/resources/assets/croptopia/textures"
        for name, prefix, wild, stage_indexes, seed in [
            ("cabbage", "cabbages", "wild_cabbages", (0, 4, 7), "cabbage_seeds"),
            ("tomato", "tomatoes", "wild_tomatoes", (0, 2, 3), "tomato_seeds"),
            ("onion", "onions", "wild_onions", (0, 1, 3), "onion"),
            ("rice", "rice", "wild_rice_bottom", (0, 2, 3), "rice"),
        ]:
            stages = tuple(f"{prefix}_stage{i}" for i in stage_indexes)
            crop(output, delight, fd, name, wild, stages, seed, name)
        for name, source in [
            ("bean", "greenbean"), ("soybean", "soybean"), ("cucumber", "cucumber"),
            ("strawberry", "strawberry"), ("peanut", "peanut"),
        ]:
            stages = tuple(f"{source}_crop_stage{i}" for i in (0, 1, 3))
            crop(output, croptopia, ct, name, stages[-1], stages, f"{source}_seed", source)
        copy(output, croptopia, f"{ct}/block/apple_sapling.png", "block/apple_sapling")
    temporary.replace(path)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", nargs="?", type=Path, default=TARGET / "agriculture-art.zip")
    path = parser.parse_args().output
    prepare(path)
    print(path.resolve())
