import csv
import hashlib
import json
import re
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.request import urlopen


DEVELOPMENT = Path(__file__).resolve().parents[2]
PROJECT = DEVELOPMENT.parent
REFERENCE = PROJECT / "references/minecraft-26.3"
SHARED_ASSETS = REFERENCE / "assets"
ASSETS = DEVELOPMENT / "target/reference-assets"
OUTPUT = ASSETS / "world-audio"
BLOCK_ROLES = ("step", "fall", "hit", "break", "place")
EXTRA_EVENTS = (
    "block.fire.extinguish", "block.brewing_stand.brew",
    "entity.item.pickup", "entity.generic.eat", "entity.player.burp",
    "block.chest.open", "block.chest.close",
    "item.flintandsteel.use", "item.hoe.till", "item.bucket.fill", "item.bucket.empty_lava",
    "block.lever.click", "block.piston.extend", "block.piston.contract",
    "block.furnace.fire_crackle", "block.fire.ambient", "block.lava.ambient",
    "block.lava.pop", "block.lava.extinguish",
    "entity.player.hurt", "entity.player.hurt_on_fire", "entity.player.hurt_drown",
    "entity.player.small_fall", "entity.player.big_fall", "entity.player.death",
    "ui.button.click", "ui.toast.in",
    "entity.player.splash", "entity.player.splash.high_speed", "entity.player.swim",
    "ambient.underwater.enter", "ambient.underwater.exit", "ambient.underwater.loop",
    "block.water.ambient", "entity.lightning_bolt.thunder",
) + tuple(
    f"entity.{animal}.{event}"
    for animal, extra in {
        "cow": ("step", "milk"),
        "sheep": ("step", "shear"),
        "pig": ("step",),
        "chicken": ("step", "egg"),
        "salmon": ("flop",),
    }.items()
    for event in ("ambient", "hurt", "death", *extra)
)
BLOCK_ALIASES = {
    "slate": "deepslate", "chalk": "calcite", "copper": "copper_block", "relay": "redstone_lamp",
    "foundation": "bedrock", "grass": "grass_block", "log": "oak_log", "leaves": "oak_leaves",
    "planks": "oak_planks", "wood_slab": "oak_slab", "wild_grass": "short_grass",
    "crop": "wheat", "young_crop": "wheat", "ripe_crop": "wheat", "river_grass": "seagrass",
    "module_smelter": "furnace", "frosted_glass": "glass", "lamp": "redstone_lamp",
    "output_bin": "chest", "wooden_box": "oak_planks", "signal_switch": "lever", "signal_switch_on": "lever",
    "actuator": "piston", "actuator_on": "piston",
    "apple_sapling": "oak_sapling", "daisy": "oxeye_daisy",
    "iris": "blue_orchid", "gentian": "allium",
    "poplar_leaves": "birch_leaves", "apple_leaves": "oak_leaves",
    "degraded_farmland": "farmland",
}
BLOCK_ALIASES.update({
    "stripped_oak": "stripped_oak_log", "stripped_birch": "stripped_birch_log",
    "wet_adobe": "mud_bricks", "fired_adobe": "bricks",
    "wet_brick": "clay", "dry_brick": "clay", "fired_brick": "bricks", "refractory_brick": "bricks",
    "wet_jar": "flower_pot", "dry_jar": "flower_pot", "ceramic_jar": "flower_pot",
    "wet_pot": "flower_pot", "dry_pot": "flower_pot", "stone_mortar": "andesite",
    "farm_table": "crafting_table", "wood_fence": "oak_fence",
    "charcoal_logs": "oak_log", "charcoal_lit": "campfire",
    "charcoal_cover": "dirt", "charcoal_exposed": "coal_block",
})
for direction in ("north", "east", "south", "west"):
    BLOCK_ALIASES[f"stone_waymarker_{direction}"] = "andesite"
    for part in ("foot", "head"):
        BLOCK_ALIASES[f"straw_bed_{part}_{direction}"] = "hay_block"
for axis in ("x", "z"):
    for suffix in ("", "_open"):
        BLOCK_ALIASES[f"wood_gate_{axis}{suffix}"] = "oak_fence_gate"
for suffix in ("", "_fish", "_mutton"):
    BLOCK_ALIASES[f"cutting_board{suffix}"] = "oak_planks"
for base in ("wood_pile", "campfire"):
    for suffix in ("", "_rack", "_pot", "_pot_one", "_pot_two"):
        BLOCK_ALIASES[f"{base}{suffix}"] = "oak_log" if base == "wood_pile" else "campfire"

for level in range(1, 8):
    BLOCK_ALIASES[f"farmland_{level}"] = "farmland"
    BLOCK_ALIASES[f"degraded_farmland_{level}"] = "farmland"
CROP_SOUND_BLOCKS = {
    "wheat": "wheat", "potato": "potatoes", "soybean": "wheat", "cabbage": "wheat",
    "rice": "wheat", "bean": "wheat", "carrot": "carrots", "tomato": "wheat",
    "cucumber": "wheat", "onion": "wheat", "strawberry": "sweet_berry_bush",
    "watermelon": "melon_stem", "peanut": "wheat", "white_mushroom": "brown_mushroom",
}
for crop, original in CROP_SOUND_BLOCKS.items():
    for state in (f"wild_{crop}", f"{crop}_crop", f"young_{crop}", f"ripe_{crop}"):
        BLOCK_ALIASES[state] = original


def fetch(path, url, expected, cached):
    def valid(data):
        return len(data) == expected["size"] and hashlib.sha1(data).hexdigest() == expected["sha1"]

    if path.is_file():
        data = path.read_bytes()
        if valid(data):
            return data
    data = cached.read_bytes() if cached.is_file() else b""
    if not valid(data):
        with urlopen(url, timeout=20) as response:
            data = response.read(expected["size"] + 1)
    if not valid(data):
        raise ValueError(f"Downloaded asset does not match the reference index: {path.name}")
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(data)
    return data


def main():
    version = json.loads((REFERENCE / "26.3.json").read_bytes())
    index = version["assetIndex"]
    index_path = Path("indexes") / f"{index['id']}.json"
    raw = fetch(ASSETS / index_path, index["url"], index, SHARED_ASSETS / index_path)
    objects = json.loads(raw)["objects"]

    def asset(key, path):
        info = objects[key]
        digest = info["hash"]
        url = f"https://resources.download.minecraft.net/{digest[:2]}/{digest}"
        return fetch(path, url, {"size": info["size"], "sha1": digest},
                     SHARED_ASSETS / path.relative_to(ASSETS))

    sounds = json.loads(asset("minecraft/sounds.json", ASSETS / "footsteps-sounds.json"))
    rows_path = PROJECT / "mc_native_plan_v0.2/research/vanilla_sound_26.3/block_sound_roles.csv"
    with rows_path.open(encoding="utf-8-sig", newline="") as stream:
        original_blocks = {row["block_id"].removeprefix("minecraft:"): row for row in csv.DictReader(stream)}
    content = (DEVELOPMENT / "engine/core/src/content.rs").read_text(encoding="utf-8")
    registry = content.split("const NAMES:", 1)[1].split("];", 1)[0]
    blocks = {}
    for block in re.findall(r'"sandbox:([a-z0-9_]+)"', registry):
        if block in {"air", "spring", "lava_source", "fire", "falling_water"} or block.startswith(
            ("shallow_flow_", "water_level_", "lava_flow_")
        ):
            continue
        original = "redstone_wire" if block.startswith("signal_wire") else BLOCK_ALIASES.get(block, block)
        row = original_blocks[original]
        assert row["variants_of_mapping_in_block"] == "1"
        blocks[f"sandbox:{block}"] = {
            "volume": float(row["sound_type_volume"]), "pitch": float(row["sound_type_pitch"]),
            **{role: row[role].removeprefix("minecraft:") for role in BLOCK_ROLES},
        }

    clip_indices = {}

    def variants(event, chain=(), volume=1.0, pitch=1.0):
        if event in chain:
            raise ValueError(f"Recursive sound event: {event}")
        if event == "intentionally_empty":
            return
        for entry in sounds[event]["sounds"]:
            if isinstance(entry, str):
                entry = {"name": entry}
            name = entry["name"].removeprefix("minecraft:")
            gain = volume * entry.get("volume", 1.0)
            speed = pitch * entry.get("pitch", 1.0)
            if entry.get("type") == "event":
                yield from variants(name, (*chain, event), gain, speed)
            else:
                key = f"minecraft/sounds/{name}.ogg"
                index = clip_indices.setdefault(key, len(clip_indices))
                yield {"sample": index, "weight": entry.get("weight", 1), "volume": gain, "pitch": speed}

    selected = set(EXTRA_EVENTS)
    selected.update(block[role] for block in blocks.values() for role in BLOCK_ROLES)
    events = {event: list(variants(event)) for event in sorted(selected)}
    files = [f'{objects[key]["hash"]}.ogg' for key in clip_indices]
    effect_files = dict(zip(clip_indices, files))
    clip_indices.clear()
    music_variants = list(variants("music.game"))
    track_files = {key: f'{objects[key]["hash"]}.ogg' for key in clip_indices}
    music_files = list(track_files.values())
    tracks = [{"file": music_files[variant["sample"]], "weight": variant["weight"],
               "volume": variant["volume"]} for variant in music_variants]
    OUTPUT.mkdir(parents=True, exist_ok=True)
    jobs = [*effect_files.items(), *track_files.items()]
    with ThreadPoolExecutor(max_workers=10) as workers:
        list(workers.map(lambda job: asset(job[0], OUTPUT / job[1]), jobs))
    manifest = OUTPUT / "manifest.json"
    pending = manifest.with_suffix(".tmp")
    pending.write_text(json.dumps({"samples": files, "events": events, "blocks": blocks,
                                   "music": tracks}, indent=2) + "\n",
                       encoding="utf-8")
    pending.replace(manifest)
    print(f"Verified {len(files)} clips for {len(events)} events and {len(blocks)} blocks,"
          f" plus {len(tracks)} music tracks in {OUTPUT}")


if __name__ == "__main__":
    main()
