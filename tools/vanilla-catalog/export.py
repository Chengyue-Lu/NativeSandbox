"""Export vanilla item registries using the local Java reports and client assets."""

import argparse
import csv
import hashlib
import json
import re
from collections import Counter
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.request import urlopen
from zipfile import ZipFile


DEVELOPMENT = Path(__file__).resolve().parents[2]
PROJECT = DEVELOPMENT.parent

ITEM_PROTOTYPES = {
    "stone": "Stone", "dirt": "Dirt", "oak_log": "Log", "oak_planks": "Lumber", "birch_planks": "Lumber",
    "stick": "Stick", "coal": "Coal", "iron_ore": "IronOre", "iron_ingot": "Iron",
    "furnace": "Furnace", "wooden_pickaxe": "WoodPick", "stone_pickaxe": "StonePick",
    "stone_hoe": "Hoe", "wheat_seeds": "Seeds", "wheat": "Wheat", "bread": "Bread",
    "sand": "Sand", "hopper": "Hopper", "cobblestone": "Cobblestone",
}
RELATED_PROTOTYPES = {
    "chest": "OutputBin", "water_bucket": "WaterBucket", "lava_bucket": "LavaBucket",
    "lever": "SignalSwitch", "redstone": "SignalWire", "piston": "Actuator",
    "flint_and_steel": "Igniter",
}
BLOCK_PROTOTYPES = {"grass_block", "oak_leaves", "coal_ore", "obsidian", "bedrock"}
FIRST = {
    "crafting_table", "bucket", "raw_iron", "charcoal", "torch", "glass", "flint",
    "gravel", "sugar_cane", "bowl", "iron_pickaxe", "iron_shovel", "iron_axe",
}
AUTOMATION = {
    "barrel", "trapped_chest", "redstone_block", "redstone_torch", "repeater", "comparator",
    "target", "observer", "dropper", "dispenser", "sticky_piston", "note_block",
    "daylight_detector", "tripwire_hook", "redstone_lamp", "sculk_sensor",
}
SECOND = {
    "apple", "carrot", "potato", "beetroot", "beetroot_seeds", "sandstone",
    "copper_ingot", "gold_ingot", "raw_copper", "raw_gold", "diamond", "anvil",
    "white_bed", "oak_sign", "oak_sapling", "glass_pane", "oak_door",
    "oak_trapdoor", "oak_fence", "oak_fence_gate", "oak_slab", "oak_stairs", "shears",
    "melon_seeds", "pumpkin_seeds",
}
ADMIN = {
    "air", "barrier", "light", "structure_void", "structure_block", "jigsaw",
    "debug_stick", "knowledge_book", "test_block", "test_instance_block",
}


def load_json(path):
    return json.loads(path.read_text(encoding="utf-8"))


def chinese_language(work, version_file):
    cached = work / "zh_CN-26.3.json"
    if not cached.is_file():
        index_metadata = load_json(version_file)["assetIndex"]
        with urlopen(index_metadata["url"], timeout=30) as response:
            index = response.read()
        if hashlib.sha1(index).hexdigest() != index_metadata["sha1"]:
            raise ValueError("The official 26.3 asset index failed its published hash check")
        checksum = json.loads(index)["objects"]["minecraft/lang/zh_cn.json"]["hash"]
        with urlopen(f"https://resources.download.minecraft.net/{checksum[:2]}/{checksum}", timeout=30) as response:
            source = response.read()
        if hashlib.sha1(source).hexdigest() != checksum:
            raise ValueError("The official 26.3 Chinese language asset failed its published hash check")
        cached.write_bytes(source)
    return load_json(cached)


def export_csv(path, header, rows):
    with NamedTemporaryFile("w", dir=path.parent, newline="", encoding="utf-8-sig", delete=False) as output:
        temporary = Path(output.name)
        try:
            writer = csv.writer(output)
            writer.writerow(header)
            writer.writerows(rows)
            output.close()
            temporary.replace(path)
        finally:
            output.close()
            temporary.unlink(missing_ok=True)


def legacy_registry(sources):
    item_source = (sources / "item" / "Item.java").read_text(encoding="utf-8")
    block_source = (sources / "block" / "Block.java").read_text(encoding="utf-8")
    bindings = (sources / "init" / "Blocks.java").read_text(encoding="utf-8")
    registration = item_source.split("public static void registerItems() {", 1)[1].split(
        "private static void registerItemBlock", 1
    )[0]
    block_names = dict(re.findall(r'\b(\w+)\s*=\s*(?:\(\w+\))?getRegisteredBlock\("([^"]+)"\)', bindings))
    block_ids = {name: int(number) for number, name in
                 re.findall(r'\bregisterBlock\(\s*(\d+),\s*"([^"]+)"', block_source)}
    air_name = re.search(r'AIR_ID\s*=\s*new ResourceLocation\("([^"]+)"\)', block_source)[1]
    air_number = re.search(r"registerBlock\(\s*(\d+),\s*AIR_ID,", block_source)[1]
    block_ids[air_name] = int(air_number)
    explicit = [(int(number), name, "专门物品") for number, name in
                re.findall(r'\bregisterItem\(\s*(\d+),\s*"([^"]+)"', registration)]
    block_items = [block_names[field] for field in
                   re.findall(r'\bregisterItemBlock\(\s*Blocks\.(\w+)', registration)]
    combined = explicit + [(block_ids[name], name, "方块物品") for name in block_items]
    assert len(combined) == len(re.findall(r"\bregisterItem(?:Block)?\(", registration))
    assert len({entry[0] for entry in combined}) == len({entry[1] for entry in combined}) == len(combined)
    return sorted(combined)


def category(name, components, same_id_block):
    if name in ADMIN or "command_block" in name:
        return "技术与管理"
    if name.endswith("_spawn_egg"):
        return "生物生成"
    if name in AUTOMATION or name in {"lever", "piston", "redstone", "hopper"} or name.endswith(
        ("_button", "_pressure_plate")
    ):
        return "红石与物流"
    if components.keys() & {"minecraft:food", "minecraft:consumable"}:
        return "食物与消耗品"
    if name.endswith(("_seeds", "_sapling", "_leaves")) or name in {"wheat", "sugar_cane"}:
        return "植物与农作物"
    if name.endswith(("_boat", "_raft", "minecart", "rail")):
        return "交通"
    if name.endswith("bucket") or name in {"glass_bottle", "cauldron"}:
        return "流体与容器"
    if components.keys() & {"minecraft:tool", "minecraft:weapon", "minecraft:equippable", "minecraft:max_damage"}:
        return "工具与装备"
    if name in {"furnace", "blast_furnace", "smoker", "crafting_table", "chest", "anvil", "brewing_stand"}:
        return "工作站与库存"
    if name.endswith(("_bed", "_sign", "_banner", "_hanging_sign", "candle")):
        return "家具与装饰"
    return "方块与建筑" if same_id_block else "材料与其他物品"


def recommendation(name, group):
    if group == "技术与管理":
        return "技术项"
    if group == "生物生成" or name.endswith("_bucket") and name not in {"water_bucket", "lava_bucket", "powder_snow_bucket"}:
        return "暂缓生物依赖"
    if name in ITEM_PROTOTYPES or name in RELATED_PROTOTYPES or name in BLOCK_PROTOTYPES or name in FIRST:
        return "01 基础闭环"
    if name in SECOND or name in AUTOMATION:
        return "02 设施与扩展"
    return "03 按需选择"


def current_state(name, direct_items):
    if name in direct_items:
        return "已登记", direct_items[name]
    if name in ITEM_PROTOTYPES:
        return "已有同类物品原型", ITEM_PROTOTYPES[name]
    if name in RELATED_PROTOTYPES:
        return "有相近机制", RELATED_PROTOTYPES[name]
    if name in BLOCK_PROTOTYPES:
        return "已有地形状态", ""
    return "待逐项选择", ""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--work", type=Path, default=DEVELOPMENT / "target/vanilla-catalog")
    parser.add_argument("--output", type=Path, help="CSV output directory, defaults to WORK/export")
    args = parser.parse_args()
    out = args.output or args.work / "export"
    out.mkdir(parents=True, exist_ok=True)
    selections_path = PROJECT / "mc_native_plan_v0.2/research/vanilla_items_26.3.csv"
    selections = {}
    if selections_path.is_file():
        with selections_path.open(newline="", encoding="utf-8-sig") as file:
            selections = {row["物品ID"]: row["选用"] for row in csv.DictReader(file)}
    legacy = legacy_registry(PROJECT / "references/minecraft-1.12.2/sources/server/net/minecraft")
    legacy_ids = {name: number for number, name, _ in legacy}
    reports = args.work / "26.3/reports"
    registries = load_json(reports / "registries.json")
    items = registries["minecraft:item"]["entries"]
    blocks = registries["minecraft:block"]["entries"]
    current_reference = PROJECT / "references/minecraft-26.3"
    zh = chinese_language(args.work, current_reference / "26.3.json")
    component_files = reports / "minecraft/components/item"
    with ZipFile(current_reference / "client.jar") as client:
        en = json.loads(client.read("assets/minecraft/lang/en_us.json"))
        item_assets = {path.split("/")[-1].removesuffix(".json") for path in client.namelist()
                       if path.startswith("assets/minecraft/items/") and path.endswith(".json")}
    item_names = {key.removeprefix("minecraft:") for key in items}
    assert item_names == item_assets == {file.stem for file in component_files.glob("*.json")}
    core_items = (DEVELOPMENT / "engine/core/src/content.rs").read_text(encoding="utf-8")
    direct_items = {}
    for table in ("DIRECT_ITEMS", "VEGETATION_ITEMS"):
        entries = core_items.split(f"const {table}:", 1)[1].split("];", 1)[0]
        direct_items.update(re.findall(r'\(\s*"minecraft:([\w]+)",\s*Some\(Item::(\w+)\)', entries))
    assert direct_items.keys() <= item_names
    assert set(ITEM_PROTOTYPES) | set(RELATED_PROTOTYPES) | BLOCK_PROTOTYPES | FIRST | SECOND | AUTOMATION <= item_names
    rows = []
    summaries = Counter()
    for key, entry in sorted(items.items(), key=lambda pair: pair[1]["protocol_id"]):
        name = key.removeprefix("minecraft:")
        components = load_json(component_files / f"{name}.json")["components"]
        language_key = components["minecraft:item_name"]["translate"]
        group = category(name, components, key in blocks)
        priority = recommendation(name, group)
        state, native_item = current_state(name, direct_items)
        summaries[priority] += 1
        rows.append((
            key, zh[language_key], en[language_key], group, priority, selections.get(key, ""), state, native_item,
            entry["protocol_id"], legacy_ids.get(name, ""), components["minecraft:max_stack_size"],
            components.get("minecraft:max_damage", ""), components["minecraft:item_model"],
        ))
    assert len({row[8] for row in rows}) == len(rows)
    export_csv(out / "vanilla_items_26.3.csv", (
        "物品ID", "中文名", "英文名", "用途分类", "建议批次", "选用", "原型状态", "原型物品",
        "26.3 协议编号", "1.12.2 同名数字ID", "默认堆叠上限", "默认最大耐久", "客户端物品模型ID",
    ), rows)
    export_csv(out / "vanilla_items_1.12.2.csv", ("1.12.2 数字ID", "物品ID", "注册入口", "26.3 同名条目"), (
        (number, f"minecraft:{name}", origin, f"minecraft:{name}" if name in item_names else "")
        for number, name, origin in legacy
    ))
    print(f"26.3: {len(rows)} items | 1.12.2: {len(legacy)} numeric IDs | same names: {len(item_names & legacy_ids.keys())}")
    for priority, count in sorted(summaries.items()):
        print(f"{priority}: {count}")


if __name__ == "__main__":
    main()
