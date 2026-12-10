# Stone Age prototype art

The first opening items use 16×16 source textures. Imported source art retains its original pixels and transparency. The wood textures are samples of a published color map.

| Local files | Upstream files and model | License |
| --- | --- | --- |
| grass_fiber, grass_cord, pebble | Survivalist Essentials `textures/item/plant_fiber.png`, `plant_string.png`, `rock_stone.png` | MIT |
| crude_tool, stone_knife | Survivalist Essentials `textures/item/crude_hatchet.png`, `crude_knife.png`. Upstream item models use the `item/handheld` parent. The client builds a one-pixel-deep mesh from each sprite's alpha boundary. | MIT |
| wooden_cup | Survivalist Essentials `textures/item/wooden_cup.png` and the upstream `item/generated` model type. | MIT |
| raw-water-cup, boiled-water-cup | Survivalist Essentials `textures/item/wooden_cup.png`. Dark pixels in the existing bowl interior are recolored in two water palettes, retaining alpha and the wooden silhouette. Adapted 2026-12-10. | MIT |
| bark, dry_grass | Farmer's Delight `textures/item/tree_bark.png`, `straw.png` | MIT |
| leaf, biscuit | Croptopia v3 `textures/item/tea_leaves.png`, `toast.png`. The biscuit sprite is a temporary asset for shape and inventory-scale review. | MIT |
| wet_adobe, wet_jar, wet_pot | TerraFirmaCraft `textures/block/mud_bricks/fluvisol.png`, `textures/item/ceramic/unfired_vessel.png` and `unfired_pot.png`. The three original PNGs are redistributed unchanged. | EUPL-1.2 |
| ceramic_jar, ceramic_pot | TerraFirmaCraft `textures/item/ceramic/vessel.png` and `pot.png`, original PNGs. | EUPL-1.2 |
| fire_drill | No Tree Punching `textures/item/fire_starter.png` and `models/item/fire_starter.json` for the source silhouette. The client adds the same alpha-boundary thickness used for the stone tools. | MIT |
| fired_adobe | Ceramics `textures/block/kiln_side.png`, original PNG, applied to each hardened kiln wall. | MIT |
| jar-blank.json, pot-blank.json | Adapted from TerraFirmaCraft's Blockbench models `models/block/ceramic/small_vessel_unfired.json` and `models/block/firepit_pot.json` on 2026-12-10. The jar is centered in a single block. The pot retains the original clay elements and UVs with a five-unit vertical shift to rest on a surface. | EUPL-1.2 |
| jar-blank-atlas, pot-blank-side, pot-blank-bottom, jar-dry-atlas, pot-dry-side, pot-dry-bottom, dry_jar, dry_pot | TerraFirmaCraft `textures/block/ceramic/small_vessel/small_vessel.png` and `textures/block/ceramic/large_vessel/{side,bottom}.png`. Wet pot hues and the dry variants use color transforms of source pixels and preserve the source alpha. Variants adapted on 2026-12-10. | EUPL-1.2 |
| jar-fired.json, camp-logs.json, camp-rack.json, camp-pot.json | TerraFirmaCraft Blockbench `models/block/ceramic/small_vessel.json`, `models/block/firepit_log_{1,2,3}.json`, and `models/block/firepit_pot.json`. The jar is centered. The three wood elements are combined and the firepit pot is split into its wooden rack and clay pot with hanger. Source rotations and UVs are retained. Adapted 2026-12-10. | EUPL-1.2 |
| camp-logs-fresh, camp-logs-lit, camp-rack-atlas, camp-pot-side, camp-pot-bottom, campfire-icon | TerraFirmaCraft `textures/block/devices/firepit/{log_fresh,log_red,stick}.png`, `textures/block/ceramic/large_vessel/{side,bottom}.png` and `textures/item/firepit.png`. Original PNGs. | EUPL-1.2 |
| cooking-rack | Orthographic thumbnail from the TerraFirmaCraft rack elements and stick atlas above. Sampled to 16×16. Adapted 2026-12-10. | EUPL-1.2 |
| baked-potato, roasted-fish, roasted-egg, roasted-mutton | TerraFirmaCraft `textures/item/food/{baked_potato,cooked_lake_trout,cooked_egg,cooked_mutton}.png`. Original PNGs. | EUPL-1.2 |
| straw-bed.json, straw-bed, straw-bed-top, straw-bed-side | TerraFirmaCraft Blockbench `models/block/thatch_bed_head.json`, `textures/item/thatch_bed.png`, and `textures/block/thatch.png`. The model is reduced to four of sixteen units in height. Its face locations are retained, with thatch on top, area-sampled thatch on the upper edge and the listed CC0 oak sample on the base. The source icon and thatch top are used unchanged. Adapted 2026-12-10. | EUPL-1.2 for TerraFirmaCraft sources, CC0 for oak input |
| status-thirst-illness, status-tired, status-exhausted, status-wet, status-cold, status-warm, status-cold-illness, status-saturated | Lucide `icons/{biohazard,moon,moon-star,droplet,snowflake,flame,thermometer,zap}.svg`. White stroke rasterized to 16×16 with resvg-py 0.5.0, with tint applied at runtime. Adapted 2026-12-10. | ISC, with upstream Feather MIT portions |
| oak_0, oak_1, birch_0, birch_1 | ambientCG `Wood049_1K-JPG_Color.jpg`, area sampled to 16×16. The side sample is rotated 90°. The end-face proxy is the center crop. Contrast is 1.30×. The birch variant is blended 42% toward RGB (225, 211, 173). | CC0 |

- Survivalist Essentials pinned at `83b182f5ea2461014f828b1d7d49d5c764fd8c68`. See [upstream license](https://github.com/wendall911/SurvivalistEssentials/blob/83b182f5ea2461014f828b1d7d49d5c764fd8c68/LICENSE) and [local license](LICENSE-SURVIVALIST.txt).
- Farmer's Delight pinned at `dd8b9b0bfec916a2da88a6d64e3a37f4a02c3259`. See [upstream license](https://github.com/vectorwing/FarmersDelight/blob/dd8b9b0bfec916a2da88a6d64e3a37f4a02c3259/LICENSE) and [local license](LICENSE-FARMERS-DELIGHT.txt).
- Croptopia v3 pinned at `bae8e837dbb1743fd6b73a93cc320f0c0800fc14`. See [upstream license](https://github.com/ExcessiveAmountsOfZombies/Croptopia/blob/bae8e837dbb1743fd6b73a93cc320f0c0800fc14/LICENSE) and [local license](LICENSE-CROPTOPIA.txt).
- TerraFirmaCraft pinned at `8dbb10c75b783e54e988e5e3449f299912f31e6a`. See [upstream license](https://github.com/TerraFirmaCraft/TerraFirmaCraft/blob/8dbb10c75b783e54e988e5e3449f299912f31e6a/LICENSE.txt) and [local license](LICENSE-TERRAFIRMACRAFT.txt).
- No Tree Punching pinned at `05c46ca24a69302f0b1fe86b48a54e5704cf4928`. See [upstream license](https://github.com/alcatrazEscapee/no-tree-punching/blob/05c46ca24a69302f0b1fe86b48a54e5704cf4928/LICENSE) and [local license](LICENSE-NO-TREE-PUNCHING.txt).
- Ceramics pinned at `6e311137ecc7f9ed2a4b2761af7fe020a768f020`. See [upstream license](https://github.com/KnightMiner/Ceramics/blob/6e311137ecc7f9ed2a4b2761af7fe020a768f020/LICENSE) and [local license](LICENSE-CERAMICS.txt).
- Lucide 0.468.0 pinned at `f12b0de177fbc2a6795e99be065887e72b237123`. See [upstream license](https://github.com/lucide-icons/lucide/blob/f12b0de177fbc2a6795e99be065887e72b237123/LICENSE), [local ISC license](LICENSE-LUCIDE.txt) and [Feather MIT license](LICENSE-FEATHER.txt).
- ambientCG [Wood049](https://ambientcg.com/view?id=Wood049) is covered by the [ambientCG CC0 terms](https://docs.ambientcg.com/license/).
