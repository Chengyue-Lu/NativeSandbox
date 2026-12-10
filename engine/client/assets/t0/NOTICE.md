# Stone Age prototype art

The first opening items use 16×16 source textures. Imported source art retains its original pixels and transparency. The wood textures are samples of a published color map.

| Local files | Upstream files and model | License |
| --- | --- | --- |
| grass_fiber, grass_cord, pebble | Survivalist Essentials `textures/item/plant_fiber.png`, `plant_string.png`, `rock_stone.png` | MIT |
| crude_tool, stone_knife | Survivalist Essentials `textures/item/crude_hatchet.png`, `crude_knife.png`. Upstream item models use the `item/handheld` parent. The client builds a one-pixel-deep mesh from each sprite's alpha boundary. | MIT |
| bark, dry_grass | Farmer's Delight `textures/item/tree_bark.png`, `straw.png` | MIT |
| leaf, biscuit | Croptopia v3 `textures/item/tea_leaves.png`, `toast.png`. The biscuit sprite is a temporary asset for shape and inventory-scale review. | MIT |
| oak_0, oak_1, birch_0, birch_1 | ambientCG `Wood049_1K-JPG_Color.jpg`, area sampled to 16×16. The side sample is rotated 90°. The end-face proxy is the center crop. Contrast is 1.30×. The birch variant is blended 42% toward RGB (225, 211, 173). | CC0 |

- Survivalist Essentials pinned at `83b182f5ea2461014f828b1d7d49d5c764fd8c68`. See [upstream license](https://github.com/wendall911/SurvivalistEssentials/blob/83b182f5ea2461014f828b1d7d49d5c764fd8c68/LICENSE) and [local license](LICENSE-SURVIVALIST.txt).
- Farmer's Delight pinned at `dd8b9b0bfec916a2da88a6d64e3a37f4a02c3259`. See [upstream license](https://github.com/vectorwing/FarmersDelight/blob/dd8b9b0bfec916a2da88a6d64e3a37f4a02c3259/LICENSE) and [local license](LICENSE-FARMERS-DELIGHT.txt).
- Croptopia v3 pinned at `bae8e837dbb1743fd6b73a93cc320f0c0800fc14`. See [upstream license](https://github.com/ExcessiveAmountsOfZombies/Croptopia/blob/bae8e837dbb1743fd6b73a93cc320f0c0800fc14/LICENSE) and [local license](LICENSE-CROPTOPIA.txt).
- ambientCG [Wood049](https://ambientcg.com/view?id=Wood049) is covered by the [ambientCG CC0 terms](https://docs.ambientcg.com/license/).
