use super::{
    CraftingStation, FoodStorage, InventorySlot, Item, NonZeroU64, Player, PortableStores,
    SlotAction, Stack, Survival,
};
use crate::content::ItemCategory;

/// All additions use half-points so odd quantities in an equipped pack remain exact.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CarryLoad {
    harvest: u32,
    masonry: u32,
    timber: u32,
    minerals: u32,
}

impl CarryLoad {
    pub const NORMAL: f32 = 128.0;
    pub const LIMIT: f32 = 512.0;

    fn halves(self) -> u32 {
        self.harvest + self.masonry + self.timber + self.minerals
    }

    pub fn points(self) -> f32 {
        self.halves() as f32 * 0.5
    }

    pub fn over_limit(self) -> bool {
        self.points() > Self::LIMIT
    }

    pub fn sources(self) -> impl Iterator<Item = (&'static str, f32)> {
        let mut sources = [
            ("农产", self.harvest),
            ("石砖", self.masonry),
            ("整木", self.timber),
            ("矿料", self.minerals),
        ];
        sources.sort_by_key(|&(_, value)| std::cmp::Reverse(value));
        sources
            .into_iter()
            .filter(|&(_, value)| value > 0)
            .map(|(label, value)| (label, value as f32 * 0.5))
    }

    pub fn speed_factor(self) -> f32 {
        let weight = self.points();
        if weight <= Self::NORMAL {
            1.0
        } else if weight <= 256.0 {
            1.0 - 0.2 * ((weight - Self::NORMAL) / Self::NORMAL)
        } else if weight <= Self::LIMIT {
            let y = (weight - 256.0) / 256.0;
            0.8 - 0.4 * y - 0.3 * y * y
        } else {
            0.0
        }
    }

    pub fn exertion_factor(self) -> f32 {
        let weight = self.points();
        if weight <= Self::NORMAL {
            1.0
        } else if weight <= 256.0 {
            1.0 + 0.5 * ((weight - Self::NORMAL) / Self::NORMAL)
        } else {
            let y = (weight.min(Self::LIMIT) - 256.0) / 256.0;
            1.5 + y + 1.5 * y * y
        }
    }

    pub(super) fn pickup_count(self, count: u16, unit: Self) -> u16 {
        let room = (Self::LIMIT as u32 * 2).saturating_sub(self.halves());
        room.checked_div(unit.halves())
            .map_or(count, |fits| fits.min(u32::from(count)) as u16)
    }

    pub(super) fn add(&mut self, other: Self, count: u16) {
        let quantity = u32::from(count);
        self.harvest += other.harvest * quantity;
        self.masonry += other.masonry * quantity;
        self.timber += other.timber * quantity;
        self.minerals += other.minerals * quantity;
    }

    fn include(&mut self, stack: Stack, reduced: bool) {
        use Item::*;
        let quantity = u32::from(stack.count) * if reduced { 1 } else { 2 };
        match stack.item {
            item if item.is_log() => self.timber += 6 * quantity,
            Coal | IronOre | NativeCopper | Iron | CopperIngot | GoldIngot => {
                self.minerals += 6 * quantity
            }
            CoalBlock | IronBlock | CopperBlock | GoldBlock => self.minerals += 9 * 6 * quantity,
            Stone | Cobblestone | Obsidian | Limestone | WetAdobe | FiredAdobe | WetBrick
            | DryBrick | FiredBrick | RefractoryBrick | PavingBrick | MortaredBricks
            | MasonryBundle | RoughMasonry | IrrigationBrick | BrickMud => {
                self.masonry += 4 * quantity
            }
            BrickMold if let Some(batch) = stack.mold_batch() => {
                self.masonry += 4 * quantity * u32::from(batch.count);
            }
            WheatSheaf => self.harvest += quantity * u32::from(stack.sheaf_grain().unwrap()),
            MixedSeedBatch => {}
            SugarCane | CoarseFlour | FineFlour | WheatBran => self.harvest += quantity,
            item if item.category() == ItemCategory::Produce => self.harvest += quantity,
            _ => {}
        }
    }
}

impl PortableStores {
    /// The only nested portable container carrying bulk goods is the grain sack.
    /// Its contents inherit the enclosing pack's discount exactly once.
    fn add_stack(&self, total: &mut CarryLoad, stack: Stack, reduced: bool) {
        match (stack.item, stack.storage_id()) {
            (Item::CottonBackpack, Some(id)) => {
                if let Some(slots) = self.backpacks.get(&id) {
                    for &item in slots.iter().flatten() {
                        self.add_stack(total, item, reduced);
                    }
                }
            }
            (Item::GrainSack, Some(id)) => {
                if let Some(slots) = self.grain.get(&id) {
                    for &item in slots.iter().flatten() {
                        total.include(item, reduced);
                    }
                }
            }
            _ => total.include(stack, reduced),
        }
    }

    pub(super) fn load(&self, stack: Stack, reduced: bool) -> CarryLoad {
        let mut load = CarryLoad::default();
        self.add_stack(&mut load, stack, reduced);
        load
    }

    pub(super) fn discard(&mut self, stack: Stack) {
        let Some(id) = stack.storage_id() else { return };
        if let Some(slots) = self.backpacks.remove(&id) {
            for item in slots.into_iter().flatten() {
                self.discard(item);
            }
        }
        self.contents.remove(&id);
        self.meals.remove(&id);
        self.grain.remove(&id);
    }
}

impl Survival {
    pub fn carry_load(&self) -> CarryLoad {
        let mut total = CarryLoad::default();
        if !self.crafting.is_stone_age() {
            return total;
        }
        // Hand orders move items out of the live grid while work is pending.
        // The preview has no physical stack. A completed personal order does.
        let held = self
            .inventory
            .slots()
            .iter()
            .flatten()
            .copied()
            .chain(self.crafting.food_stacks())
            .chain(
                self.craft_order(CraftingStation::Player)
                    .into_iter()
                    .flat_map(|work| work.food_stacks()),
            );
        for stack in held {
            self.portable_stores.add_stack(&mut total, stack, false);
        }
        if let Some(pack) = self.crafting.backpack() {
            self.portable_stores.add_stack(&mut total, pack, true);
        }
        total
    }

    pub fn stack_load(
        &self,
        stack: Stack,
        station: CraftingStation,
        slot: InventorySlot,
    ) -> CarryLoad {
        let reduced = match (station, slot) {
            (_, InventorySlot::Backpack) => true,
            (CraftingStation::CottonBackpack(id), InventorySlot::Container(_)) => {
                self.backpack_equipped(id)
            }
            _ => false,
        };
        self.portable_stores.load(stack, reduced)
    }

    pub fn backpack_equipped(&self, id: NonZeroU64) -> bool {
        self.crafting.backpack().and_then(Stack::storage_id) == Some(id)
    }

    pub fn backpack_slots(&self, id: NonZeroU64) -> Option<&[Option<Stack>; 9]> {
        self.owns_portable(id, Item::CottonBackpack).then(|| {
            self.portable_stores
                .backpacks
                .get(&id)
                .unwrap_or(&[None; 9])
        })
    }

    pub(super) fn load_parked_cart(
        &mut self,
        id: u64,
        player: Player,
    ) -> Result<&'static str, &'static str> {
        let cart = self
            .carts
            .opened(id, player)
            .ok_or("木车未打开或不在附近")?;
        let before = cart.load_count();
        let storage = FoodStorage::Air(cart.cell());
        let (bag, food) = self.inventory.bag_and_food();
        let pack_id = self.crafting.backpack().and_then(Stack::storage_id);
        let pack = pack_id.and_then(|id| self.portable_stores.backpacks.get_mut(&id));
        for source in bag.iter_mut().chain(pack.into_iter().flatten()) {
            let Some(stack) = *source else { continue };
            let mut bulk = CarryLoad::default();
            bulk.include(stack, false);
            if bulk.halves() == 0 || stack.item == Item::BrickMold {
                continue;
            }
            let left = food.deposit_into(cart.cargo_mut(), stack, storage);
            Stack::take_from(source, stack.count - left);
        }
        if let Some(id) = pack_id
            && self
                .portable_stores
                .backpacks
                .get(&id)
                .is_some_and(|slots| slots.iter().all(Option::is_none))
        {
            self.portable_stores.backpacks.remove(&id);
        }
        cart.record_loading(before);
        if cart.load_count() == before {
            Err("车厢无空位或背包里没有散货")
        } else {
            Ok("散货已装车")
        }
    }

    pub(super) fn backpack_action(
        &mut self,
        id: NonZeroU64,
        action: SlotAction,
    ) -> Result<&'static str, &'static str> {
        let mut slots = *self.backpack_slots(id).ok_or("棉布背包已离身")?;
        self.crafting.apply(
            &mut self.inventory,
            Some(&mut slots),
            CraftingStation::CottonBackpack(id),
            action,
        )?;
        if slots.iter().any(Option::is_some) {
            self.portable_stores.backpacks.insert(id, slots);
        } else {
            self.portable_stores.backpacks.remove(&id);
        }
        Ok("")
    }
}

pub(crate) fn backpack_guide(entries: &mut Vec<crate::guide::Entry>) {
    use crate::guide::{Entry, Method, Part, Role};
    let mut entry = Entry::from_rule(
        Method::Storage,
        "装备棉布背包",
        "survival/carrying.rs",
        vec![Part::one(Role::Station, Item::CottonBackpack, 1)],
    );
    entry.note = "在随身界面按 Shift 点击装备棉布背包。右键背包栏打开九格。装备时货物按一半计重，粮袋里的干粮只计一次；卸下后也可手持右键打开。";
    entries.push(entry);
}
