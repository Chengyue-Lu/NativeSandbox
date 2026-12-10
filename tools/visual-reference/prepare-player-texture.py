"""Bake three Kenney Blocky Characters 2.0 skins into the native 16 px tile array."""

import argparse
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile

from PIL import Image


PARTS = ("head", "torso", "arm-right", "arm-left", "leg-right", "leg-left")
SKINS = ("m", "a", "j")
# (Normal axis, direction, local U axis/sign, local V axis/sign), +Z is front.
FACES = ((2, 1, 0, 1, 1, -1), (2, -1, 0, -1, 1, -1),
         (0, 1, 2, -1, 1, -1), (0, -1, 2, 1, 1, -1),
         (1, 1, 0, 1, 2, 1), (1, -1, 0, 1, 2, -1))
EDGE = 16


def parse_mesh(text):
    positions, coordinates, groups = [], [], {}
    for line in text.splitlines():
        if not line.strip():
            continue
        op, *args = line.split()
        if op == "g":
            faces = groups.setdefault(args[0], [])
        elif op == "v":
            positions.append(tuple(round(float(value), 5) for value in args[:3]))
        elif op == "vt":
            coordinates.append(tuple(map(float, args[:2])))
        elif op == "f":
            polygon = []
            for token in args:
                position, coordinate, _ = map(int, token.split("/"))
                polygon.append((positions[position - 1], coordinates[coordinate - 1]))
            faces.append(polygon)
    return groups


def bake(image, groups):
    tiles = bytearray()
    for part in PARTS:
        polygons = groups[part]
        points = [position for polygon in polygons for position, _ in polygon]
        low = tuple(map(min, zip(*points)))
        high = tuple(map(max, zip(*points)))
        for axis, direction, uaxis, usign, vaxis, vsign in FACES:
            face = {}
            plane = (high if direction > 0 else low)[axis]
            for polygon in polygons:
                if not all(position[axis] == plane for position, _ in polygon):
                    continue
                for position, uv in polygon:
                    u = int(position[uaxis] == (high if usign > 0 else low)[uaxis])
                    v = int(position[vaxis] == (high if vsign > 0 else low)[vaxis])
                    face[u, v] = uv
            if len(face) != 4:
                raise ValueError(f"Expected one quad in {part} on axis {axis} at {plane}")
            for y in range(EDGE):
                v = (y + 0.5) / EDGE
                for x in range(EDGE):
                    u = (x + 0.5) / EDGE
                    su, sv = (sum(face[i, j][component] * (u if i else 1-u) * (v if j else 1-v)
                                  for i, j in face) for component in range(2))
                    tiles.extend(image.getpixel((int((su % 1) * image.width), int((-sv % 1) * image.height))))
    return tiles


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    pixels = bytearray()
    with ZipFile(args.archive) as archive:
        folder = "Models/OBJ format/"
        for skin in SKINS:
            groups = parse_mesh(archive.read(folder + f"character-{skin}.obj").decode())
            with Image.open(BytesIO(archive.read(folder + f"Textures/texture-{skin}.png"))) as image:
                pixels.extend(bake(image.convert("RGBA"), groups))
    assert len(pixels) == len(SKINS) * len(PARTS) * len(FACES) * EDGE * EDGE * 4
    args.output.write_bytes(pixels)
