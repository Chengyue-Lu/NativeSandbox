use std::collections::{BTreeSet, VecDeque};

use crate::{
    BlockPosition, BlockState, DenseSection, HorizontalFacing, World,
    content::{CHEF_FIXTURE_FIRST, Item},
};

use super::{Kitchen, is_kitchen};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Role {
    Counter,
    Fixed,
    Worktop,
    SteamBasket,
    Rack,
    Independent,
}

macro_rules! fixtures {
    ($( $kind:ident => $item:ident, $role:ident, $label:literal; )+) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
        #[serde(rename_all = "snake_case")]
        pub enum Fixture { $( $kind, )+ }

        impl Fixture {
            pub const ALL: &[Self] = &[ $(Self::$kind,)+ ];

            pub const fn item(self) -> Item {
                match self { $( Self::$kind => Item::$item, )+ }
            }

            const fn from_item(item: Item) -> Option<Self> {
                match item { $( Item::$item if !matches!(Self::$kind, Self::Stew) => Some(Self::$kind), )+ _ => None }
            }

            const fn role(self) -> Role {
                match self { $( Self::$kind => Role::$role, )+ }
            }

            pub const fn label(self) -> &'static str {
                match self { $( Self::$kind => $label, )+ }
            }
        }
    }
}

fixtures! {
    Counter => KitchenCounter, Counter, "操作台面";
    Drawer => KitchenCounterDrawer, Counter, "抽屉台面";
    Cabinet => KitchenCabinet, Counter, "厨柜";
    Stew => KitchenBoilingPot, Fixed, "厨房灶 · 煮锅";
    Grill => KitchenStove, Fixed, "厨房灶";
    Oven => KitchenOven, Fixed, "厨房烤炉";
    Board => KitchenPrepBoard, Worktop, "厨房切配板";
    Bowl => KitchenMixingBowl, Worktop, "和面盆";
    Rolling => KitchenRollingBoard, Worktop, "揉面板";
    Steamer => KitchenSteamer, SteamBasket, "蒸屉";
    SpiceRack => KitchenSpiceRack, Rack, "调料架";
    DishRack => KitchenDishRack, Rack, "餐具架";
    ToolRack => KitchenToolRack, Rack, "厨具挂架";
    CombinedRack => KitchenCombinedRack, Rack, "厨房置物架";
    Fermenter => KitchenFermenter, Independent, "发酵容器";
    Brewery => KitchenBrewery, Independent, "酿造大桶";
    AgingRack => KitchenAgingRack, Independent, "熟成架";
    TofuPress => KitchenTofuPress, Independent, "压模器";
    DiningTable => KitchenDiningTable, Independent, "餐桌";
    Pot => KitchenBoilingPot, Independent, "厨房煮锅";
}

const NEIGHBORS: [[i32; 3]; 4] = [[-1, 0, 0], [1, 0, 0], [0, 0, -1], [0, 0, 1]];

impl Fixture {
    pub const fn item_state(item: Item) -> Option<BlockState> {
        match Self::from_item(item) {
            Some(fixture) => Some(fixture.state(HorizontalFacing::North)),
            None => None,
        }
    }

    pub const fn state(self, facing: HorizontalFacing) -> BlockState {
        CHEF_FIXTURE_FIRST + self as BlockState * 4 + facing as BlockState
    }

    pub fn decode(state: BlockState) -> Option<(Self, HorizontalFacing)> {
        let index = state.checked_sub(CHEF_FIXTURE_FIRST)? as usize;
        Some((*Self::ALL.get(index / 4)?, HorizontalFacing::ALL[index % 4]))
    }

    pub fn at(world: &World<DenseSection>, at: BlockPosition) -> Option<Self> {
        Self::decode(world.block(at)?).map(|(kind, _)| kind)
    }

    fn conducts(self) -> bool {
        matches!(self.role(), Role::Counter | Role::Fixed)
    }

    pub fn cooks(self) -> bool {
        matches!(self.role(), Role::Fixed | Role::Worktop | Role::Independent)
            && !matches!(self, Self::DiningTable | Self::Pot)
    }
    pub fn accessible(self) -> bool {
        matches!(self.role(), Role::Fixed | Role::Worktop | Role::Independent)
    }

    /// These are portable kitchen tools. Furniture and fixed bodies stay in place.
    pub fn removable_tool(self) -> bool {
        matches!(self.role(), Role::Rack | Role::Worktop | Role::SteamBasket)
            || matches!(
                self,
                Self::Pot | Self::TofuPress | Self::AgingRack | Self::Fermenter | Self::Brewery
            )
    }
    pub fn countertop(self) -> bool {
        self.role() == Role::Counter
    }

    pub fn requires_top(self) -> bool {
        matches!(self.role(), Role::Worktop | Role::SteamBasket)
    }

    pub fn has_storage(self) -> bool {
        matches!(
            self,
            Self::Drawer | Self::Cabinet | Self::DishRack | Self::CombinedRack | Self::SpiceRack
        )
    }

    pub fn can_rest_on(self, below: BlockState) -> bool {
        let lower = Self::decode(below).map(|(kind, _)| kind);
        match self.role() {
            Role::Worktop => {
                is_kitchen(below) || lower.is_some_and(|part| part.role() == Role::Counter)
            }
            Role::SteamBasket => lower == Some(Self::Stew),
            Role::Rack | Role::Independent
                if matches!(
                    self,
                    Self::TofuPress
                        | Self::SpiceRack
                        | Self::DishRack
                        | Self::CombinedRack
                        | Self::ToolRack
                ) =>
            {
                is_kitchen(below)
                    || lower.is_some_and(|part| part.role() == Role::Counter)
                    || crate::content::is_solid(below) && lower.is_none()
            }
            _ => crate::content::is_solid(below),
        }
    }

    pub fn height(self) -> f32 {
        match self {
            Self::SpiceRack => return 10. / 16.,
            Self::ToolRack => return 12. / 16.,
            Self::Stew => return 21. / 16.,
            Self::DishRack | Self::TofuPress | Self::Pot => return 8. / 16.,
            _ => {}
        }
        match self.role() {
            Role::Worktop | Role::SteamBasket => match self {
                Self::Bowl | Self::Steamer => 5.0 / 16.0,
                _ => 2.0 / 16.0,
            },
            _ => 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ConnectedDevice {
    pub at: BlockPosition,
    pub fixture: Fixture,
    pub steamer: bool,
    pub grill: Option<GrillMount>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Deserialize, serde::Serialize)]
pub enum GrillMount {
    Pot,
    Pan,
    Skewers,
}

impl GrillMount {
    pub const fn item(self) -> Item {
        match self {
            Self::Pot => Item::KitchenBoilingPot,
            Self::Pan => Item::KitchenFryingPan,
            Self::Skewers => Item::KitchenSkewers,
        }
    }

    pub fn from_item(item: Item) -> Option<Self> {
        match item {
            Item::KitchenBoilingPot => Some(Self::Pot),
            Item::KitchenFryingPan => Some(Self::Pan),
            Item::KitchenSkewers => Some(Self::Skewers),
            _ => None,
        }
    }
}

/// Computes ownership from the loaded blocks. Nothing about the aisle is stored
/// in an order, so opening from the fixture and from a counter use the same address.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Connection {
    pub centers: Vec<BlockPosition>,
    pub devices: Vec<ConnectedDevice>,
    pub racks: Vec<BlockPosition>,
    pub pantries: Vec<BlockPosition>,
}

impl Connection {
    /// Isolated tools keep their physical address. They do not acquire a
    /// drawer, shared pantry, challenge room or any neighbouring workstation.
    pub fn single(world: &World<DenseSection>, at: BlockPosition, fixture: Fixture) -> Self {
        Self {
            centers: vec![at],
            devices: vec![ConnectedDevice {
                at,
                fixture,
                steamer: fixture == Fixture::Stew
                    && at
                        .checked_offset([0, 1, 0])
                        .is_some_and(|p| Fixture::at(world, p) == Some(Fixture::Steamer)),
                grill: None,
            }],
            ..Default::default()
        }
    }
    pub fn from_fixture(world: &World<DenseSection>, at: BlockPosition) -> Self {
        let start = match Fixture::at(world, at).map(Fixture::role) {
            Some(Role::Worktop | Role::SteamBasket) => {
                let Some(base) = at.checked_offset([0, -1, 0]) else {
                    return Self::default();
                };
                base
            }
            _ => at,
        };
        let start = if Fixture::at(world, at)
            .is_some_and(|f| f.role() == Role::Rack || f == Fixture::TofuPress)
        {
            at.checked_offset([0, -1, 0])
                .filter(|&a| {
                    Fixture::at(world, a).is_some_and(|f| f.role() == Role::Counter)
                        || world.block(a).is_some_and(is_kitchen)
                })
                .unwrap_or(start)
        } else {
            start
        };
        Self::scan(world, start)
    }

    /// Only manual skills provided by this specific station are trainable here.
    pub fn practice_at(&self, at: BlockPosition) -> Option<super::Technique> {
        use super::Technique::*;
        let center = self.owner()?;
        let Some(d) = self.devices.iter().find(|d| d.at == at) else {
            return (at == center).then_some(Assembly);
        };
        match d.fixture {
            Fixture::Board => Some(Cutting),
            Fixture::Grill if matches!(d.grill, Some(GrillMount::Pan | GrillMount::Skewers)) => {
                Some(Turning)
            }
            Fixture::Stew | Fixture::Oven => Some(Heat),
            Fixture::Rolling => Some(Assembly),
            _ => None,
        }
    }

    pub fn owner(&self) -> Option<BlockPosition> {
        match self.centers.as_slice() {
            [only] => Some(*only),
            _ => None,
        }
    }

    pub(crate) fn order_storage(&mut self, bins: &[crate::OutputBin]) {
        let key = |p: &BlockPosition| {
            bins.binary_search_by_key(p, |b| b.position)
                .ok()
                .and_then(|i| bins[i].kitchen_link)
                .map_or(u64::MAX, |(_, sequence)| sequence)
        };
        self.pantries.sort_by_key(key);
        self.racks.sort_by_key(key);
    }

    pub fn staging_positions(&self, world: &World<DenseSection>) -> Vec<BlockPosition> {
        let Some(owner) = self.owner() else {
            return Vec::new();
        };
        let Some(drawer) = world
            .block(owner)
            .and_then(|b| Kitchen::from_part(owner, b))
            .and_then(Kitchen::drawer)
        else {
            return Vec::new();
        };
        std::iter::once(drawer)
            .chain(
                self.pantries
                    .iter()
                    .copied()
                    .filter(|&at| Fixture::at(world, at) == Some(Fixture::Drawer)),
            )
            .collect()
    }
    pub fn vessel_position(&self, world: &World<DenseSection>) -> Option<BlockPosition> {
        self.owner()?;
        self.racks.iter().copied().find(|&at| {
            matches!(
                Fixture::at(world, at),
                Some(Fixture::DishRack | Fixture::CombinedRack)
            )
        })
    }

    pub fn spice_position(&self, world: &World<DenseSection>) -> Option<BlockPosition> {
        self.owner()?;
        self.racks
            .iter()
            .copied()
            .find(|&at| Fixture::at(world, at) == Some(Fixture::SpiceRack))
    }

    pub fn conflicted(&self) -> bool {
        self.centers.len() > 1
    }

    pub fn scan(world: &World<DenseSection>, start: BlockPosition) -> Self {
        Self::scan_without(world, start, None)
    }

    pub(super) fn scan_without(
        world: &World<DenseSection>,
        start: BlockPosition,
        removed: Option<BlockPosition>,
    ) -> Self {
        let mut queue = VecDeque::from([start]);
        let mut seen = BTreeSet::new();
        let mut centers = BTreeSet::new();
        let mut devices = Vec::new();
        let mut racks = BTreeSet::new();
        let mut pantries = BTreeSet::new();

        while let Some(at) = queue.pop_front() {
            if Some(at) == removed || !seen.insert(at) {
                continue;
            }
            let Some(block) = world.block(at) else {
                continue;
            };
            let kitchen = Kitchen::from_part(at, block).filter(|kitchen| kitchen.intact(world));
            let fixture = Fixture::decode(block).map(|(kind, _)| kind);
            if kitchen.is_none() && !fixture.is_some_and(Fixture::conducts) {
                continue;
            }

            if let Some(kitchen) = kitchen {
                centers.insert(kitchen.anchor);
                pantries.extend(kitchen.drawer());
            }
            if fixture == Some(Fixture::Drawer) {
                pantries.insert(at);
            }

            let above = at
                .checked_offset([0, 1, 0])
                .and_then(|position| Fixture::at(world, position).map(|kind| (position, kind)));
            if let Some((pos, part)) = above
                && part.role() == Role::Rack
            {
                racks.insert(pos);
            }
            match fixture {
                Some(kind) if kind.role() == Role::Fixed => {
                    devices.push(ConnectedDevice {
                        at,
                        fixture: kind,
                        steamer: kind == Fixture::Stew
                            && above.is_some_and(|(_, k)| k == Fixture::Steamer),
                        grill: None,
                    });
                }
                _ => {
                    if let Some((at, kind)) = above.filter(|(_, kind)| {
                        kind.role() == Role::Worktop || *kind == Fixture::TofuPress
                    }) {
                        devices.push(ConnectedDevice {
                            at,
                            fixture: kind,
                            steamer: false,
                            grill: None,
                        });
                    }
                }
            }

            for next in NEIGHBORS
                .into_iter()
                .filter_map(|offset| at.checked_offset(offset))
            {
                if Fixture::at(world, next).is_some_and(|k| k.role() == Role::Rack) {
                    racks.insert(next);
                } else if !seen.contains(&next) {
                    queue.push_back(next);
                }
            }
        }
        devices.sort_by_key(|device| device.at);
        Self {
            centers: centers.into_iter().collect(),
            devices,
            racks: racks.into_iter().collect(),
            pantries: pantries.into_iter().collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AIR, BlockEdit, SectionPosition};

    #[test]
    fn drills_follow_only_the_current_tool_and_mount() {
        use super::super::Technique::*;
        let center = BlockPosition([0, 0, 0]);
        let mut c = Connection {
            centers: vec![center],
            ..Default::default()
        };
        for (i, (fixture, grill, expected)) in [
            (Fixture::Board, None, Some(Cutting)),
            (Fixture::Rolling, None, Some(Assembly)),
            (Fixture::Stew, None, Some(Heat)),
            (Fixture::Oven, None, Some(Heat)),
            (Fixture::Grill, Some(GrillMount::Pan), Some(Turning)),
            (Fixture::Grill, None, None),
            (Fixture::Grill, Some(GrillMount::Skewers), Some(Turning)),
            (Fixture::Fermenter, None, None),
            (Fixture::Brewery, None, None),
            (Fixture::AgingRack, None, None),
            (Fixture::TofuPress, None, None),
            (Fixture::Cabinet, None, None),
            (Fixture::Bowl, None, None),
        ]
        .into_iter()
        .enumerate()
        {
            let at = BlockPosition([i as i32 + 1, 0, 0]);
            c.devices.push(ConnectedDevice {
                at,
                fixture,
                steamer: false,
                grill,
            });
            assert_eq!(c.practice_at(at), expected, "{fixture:?}");
        }
        assert_eq!(c.practice_at(center), Some(Assembly));
        assert_eq!(c.practice_at(BlockPosition([42, 0, 0])), None);
    }
    #[test]
    fn side_connections_cross_sections_follow_alternate_routes_and_detect_conflict() {
        let first = Kitchen {
            anchor: BlockPosition([14, 1, 5]),
            facing: HorizontalFacing::North,
        };
        let second = Kitchen {
            anchor: BlockPosition([20, 1, 5]),
            facing: HorizontalFacing::North,
        };
        let mut world =
            World::new([[0, 0, 0], [1, 0, 0]].map(|pos| SectionPosition::new(pos).unwrap()));
        world.apply(&first.edits(false).unwrap()).unwrap();
        world.apply(&second.edits(false).unwrap()).unwrap();
        let set = |world: &mut World<DenseSection>, pos, kind: Option<Fixture>| {
            world
                .apply(&[BlockEdit {
                    position: BlockPosition(pos),
                    state: kind.map_or(AIR, |k| k.state(HorizontalFacing::North)),
                }])
                .unwrap();
        };
        set(&mut world, [16, 1, 5], Some(Fixture::Counter));
        set(&mut world, [16, 2, 5], Some(Fixture::Board));
        set(&mut world, [17, 1, 5], Some(Fixture::Stew));
        set(&mut world, [17, 2, 5], Some(Fixture::Steamer));
        set(&mut world, [17, 1, 6], Some(Fixture::Stew));
        set(&mut world, [16, 1, 6], Some(Fixture::Counter));
        set(&mut world, [15, 1, 6], Some(Fixture::Counter));
        set(&mut world, [18, 1, 5], Some(Fixture::Fermenter));
        set(&mut world, [19, 1, 5], Some(Fixture::Counter));
        let view = Connection::scan(&world, first.anchor);
        assert_eq!(view.owner(), Some(first.anchor));
        assert_eq!(view.devices.len(), 3);
        assert_eq!(
            view.devices
                .iter()
                .filter(|d| d.fixture == Fixture::Stew)
                .count(),
            2
        );
        assert_eq!(view.devices.iter().filter(|d| d.steamer).count(), 1);
        assert_eq!(
            Connection::from_fixture(&world, BlockPosition([16, 2, 5])),
            view
        );

        set(&mut world, [16, 2, 5], None);
        assert_eq!(Connection::scan(&world, first.anchor).devices.len(), 2);
        set(&mut world, [16, 1, 5], None);
        assert_eq!(Connection::scan(&world, first.anchor).devices.len(), 2);
        set(&mut world, [18, 1, 5], Some(Fixture::Counter));
        assert!(Connection::scan(&world, first.anchor).conflicted());
        assert_eq!(Connection::scan(&world, first.anchor).owner(), None);
        set(&mut world, [18, 1, 5], None);
        assert_eq!(
            Connection::scan(&world, first.anchor).owner(),
            Some(first.anchor)
        );
        set(&mut world, [16, 1, 6], None);
        assert!(Connection::scan(&world, first.anchor).devices.is_empty());
    }
}
