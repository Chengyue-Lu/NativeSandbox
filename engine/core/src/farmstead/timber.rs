use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing,
    MultiblockDefinition, MultiblockPort, Player, World,
    content::{
        Item, Stack, WOOD_TIMBER_MACHINE, WOOD_TIMBER_MACHINE_PART, WOOD_TIMBER_MACHINE_PART_WEST,
        WOOD_TIMBER_MACHINE_WEST,
    },
    guide::{Entry, Method, Part, Role},
};

pub static TIMBER_MACHINE: MultiblockDefinition<1> = MultiblockDefinition {
    id: "sandbox:wood_timber_machine",
    controller_block: WOOD_TIMBER_MACHINE,
    controller_item: Item::WoodTimberMachine,
    shell_block: WOOD_TIMBER_MACHINE_PART,
    shell: [[0, 0, 1]],
    ports: &[
        MultiblockPort {
            id: "feed",
            offset: [0; 3],
            face: [0, 0, -1],
            requires_air: false,
        },
        MultiblockPort {
            id: "axle_west",
            offset: [0; 3],
            face: [-1, 0, 0],
            requires_air: false,
        },
        MultiblockPort {
            id: "axle_east",
            offset: [0; 3],
            face: [1, 0, 0],
            requires_air: false,
        },
    ],
};

pub const fn is_controller(state: BlockState) -> bool {
    matches!(state, WOOD_TIMBER_MACHINE..=WOOD_TIMBER_MACHINE_WEST)
}

pub const fn is_part(state: BlockState) -> bool {
    matches!(state, WOOD_TIMBER_MACHINE..=WOOD_TIMBER_MACHINE_PART_WEST)
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Installation {
    pub controller: BlockPosition,
    pub facing: HorizontalFacing,
}

impl Installation {
    pub(crate) fn toward(controller: BlockPosition, player: Player, face: [i32; 3]) -> Self {
        let [dx, _, dz] = player.direction();
        let facing = if face[0] != 0 {
            HorizontalFacing::facing_player([0.0, 0.0, dz])
        } else if face[2] != 0 {
            HorizontalFacing::facing_player([if dx < 0.0 { -1.0 } else { 1.0 }, 0.0, 0.0])
        } else {
            HorizontalFacing::facing_player(player.direction())
        };
        Self { controller, facing }
    }

    pub(crate) fn at(world: &World<DenseSection>, position: BlockPosition) -> Option<Self> {
        let state = world.block(position)?;
        let controller = is_controller(state);
        let turn = match state {
            WOOD_TIMBER_MACHINE..=WOOD_TIMBER_MACHINE_WEST => state - WOOD_TIMBER_MACHINE,
            WOOD_TIMBER_MACHINE_PART..=WOOD_TIMBER_MACHINE_PART_WEST => {
                state - WOOD_TIMBER_MACHINE_PART
            }
            _ => return None,
        };
        let facing = HorizontalFacing::ALL[turn as usize];
        let at = if controller {
            position
        } else {
            position.checked_offset(facing.rotate(TIMBER_MACHINE.shell[0]).map(|value| -value))?
        };
        let installed = Self {
            controller: at,
            facing,
        };
        installed
            .parts()?
            .iter()
            .all(|edit| world.block(edit.position) == Some(edit.state))
            .then_some(installed)
    }

    pub(crate) fn parts(self) -> Option<[BlockEdit; 2]> {
        let [annex] = TIMBER_MACHINE.shell_cells(self.controller, self.facing)?;
        let facing = self.facing as BlockState;
        Some([
            BlockEdit {
                position: self.controller,
                state: WOOD_TIMBER_MACHINE + facing,
            },
            BlockEdit {
                position: annex,
                state: WOOD_TIMBER_MACHINE_PART + facing,
            },
        ])
    }

    pub(crate) fn removal(self) -> Option<[BlockEdit; 2]> {
        Some(self.parts()?.map(|part| BlockEdit { state: AIR, ..part }))
    }
}

pub fn controller_at(world: &World<DenseSection>, part: BlockPosition) -> Option<BlockPosition> {
    Installation::at(world, part).map(|installed| installed.controller)
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum TimberOrder {
    #[default]
    Boards,
    Rods,
    Flume,
}

impl TimberOrder {
    pub(crate) const ALL: [Self; 3] = [Self::Boards, Self::Rods, Self::Flume];
    pub(crate) const LOGS: [Item; 4] = [
        Item::Log,
        Item::BirchLog,
        Item::StrippedLog,
        Item::StrippedBirchLog,
    ];

    pub(crate) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub(crate) fn next(self) -> Self {
        match self {
            Self::Boards => Self::Rods,
            Self::Rods => Self::Flume,
            Self::Flume => Self::Boards,
        }
    }

    pub(crate) fn product(self, log: Stack) -> Option<(Stack, Option<Stack>)> {
        if !Self::LOGS.contains(&log.item) {
            return None;
        }
        let wood = log
            .wood_species()
            .expect("registered logs carry a wood species");
        let product = match self {
            Self::Boards => Stack::lumber(wood, 6),
            Self::Rods => Stack::new(Item::Stick, 12).with_wood_species(wood),
            Self::Flume => Stack::new(Item::WoodenFlume, 1),
        };
        let bark =
            matches!(log.item, Item::Log | Item::BirchLog).then(|| Stack::new(Item::Bark, 1));
        Some((product, bark))
    }

    pub(crate) const fn ticks(self) -> u16 {
        match self {
            Self::Boards | Self::Rods => 100,
            Self::Flume => 140,
        }
    }

    pub(crate) fn for_product(item: Item) -> Option<Self> {
        match item {
            Item::Lumber => Some(Self::Boards),
            Item::Stick => Some(Self::Rods),
            Item::WoodenFlume => Some(Self::Flume),
            _ => None,
        }
    }
}

pub(super) fn guide_structure(entries: &mut Vec<Entry>) {
    let mut structure = Entry::from_rule(
        Method::Processing,
        "放置水力木料机",
        "farmstead/timber.rs",
        vec![
            Part::one(Role::Station, Item::WoodTimberMachine, 1),
            Part::one(Role::Station, Item::ShortAxle, 1),
        ],
    );
    structure.note = "机身占水平两格。控制格侧面的轴孔接一格短轴，另一端接转动的木水轮。";
    structure.structure = Some(TIMBER_MACHINE.blueprint());
    entries.push(structure);
}
