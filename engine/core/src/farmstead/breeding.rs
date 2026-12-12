use std::num::NonZeroU64;

use serde::{Deserialize, Serialize};

use crate::{
    AIR, BlockEdit, BlockPosition, BlockState, DenseSection, HorizontalFacing,
    MultiblockDefinition, Player, SeedLine, World,
    content::{
        BREEDING_TABLE, BREEDING_TABLE_PART, BREEDING_TABLE_PART_WEST, BREEDING_TABLE_RECORDING,
        BREEDING_TABLE_RECORDING_WEST, BREEDING_TABLE_WEST, Item,
    },
    guide::{Entry, Method, Part, Role},
};

pub static BREEDING_DESK: MultiblockDefinition<1> = MultiblockDefinition {
    id: "sandbox:breeding_table",
    controller_block: BREEDING_TABLE,
    controller_item: Item::BreedingTable,
    shell_block: BREEDING_TABLE_PART,
    shell: [[1, 0, 0]],
    ports: &[],
};

pub const fn is_controller(state: BlockState) -> bool {
    matches!(state, BREEDING_TABLE..=BREEDING_TABLE_RECORDING_WEST)
}

pub const fn is_recording(state: BlockState) -> bool {
    matches!(
        state,
        BREEDING_TABLE_RECORDING..=BREEDING_TABLE_RECORDING_WEST
    )
}

pub const fn is_part(state: BlockState) -> bool {
    matches!(state, BREEDING_TABLE..=BREEDING_TABLE_PART_WEST)
}

#[derive(Clone, Copy)]
pub(crate) struct Installation {
    pub controller: BlockPosition,
    pub facing: HorizontalFacing,
    pub recording: bool,
}

impl Installation {
    pub(crate) fn toward(controller: BlockPosition, player: Player) -> Self {
        Self {
            controller,
            facing: HorizontalFacing::facing_player(player.direction()),
            recording: false,
        }
    }

    pub(crate) fn at(world: &World<DenseSection>, position: BlockPosition) -> Option<Self> {
        let state = world.block(position)?;
        let turn = match state {
            BREEDING_TABLE..=BREEDING_TABLE_WEST => state - BREEDING_TABLE,
            BREEDING_TABLE_RECORDING..=BREEDING_TABLE_RECORDING_WEST => {
                state - BREEDING_TABLE_RECORDING
            }
            BREEDING_TABLE_PART..=BREEDING_TABLE_PART_WEST => state - BREEDING_TABLE_PART,
            _ => return None,
        };
        let facing = HorizontalFacing::ALL[turn as usize];
        let controller = if is_controller(state) {
            position
        } else {
            position.checked_offset(facing.rotate(BREEDING_DESK.shell[0]).map(|n| -n))?
        };
        let desk = Self {
            controller,
            facing,
            recording: is_recording(world.block(controller)?),
        };
        desk.parts()?
            .iter()
            .all(|part| world.block(part.position) == Some(part.state))
            .then_some(desk)
    }

    pub(crate) fn parts(self) -> Option<[BlockEdit; 2]> {
        let [annex] = BREEDING_DESK.shell_cells(self.controller, self.facing)?;
        let facing = self.facing as BlockState;
        let head = if self.recording {
            BREEDING_TABLE_RECORDING
        } else {
            BREEDING_TABLE
        };
        Some([
            BlockEdit {
                position: self.controller,
                state: head + facing,
            },
            BlockEdit {
                position: annex,
                state: BREEDING_TABLE_PART + facing,
            },
        ])
    }

    pub(crate) fn removal(self) -> Option<[BlockEdit; 2]> {
        Some(self.parts()?.map(|part| BlockEdit { state: AIR, ..part }))
    }
}

pub fn controller_at(world: &World<DenseSection>, part: BlockPosition) -> Option<BlockPosition> {
    Installation::at(world, part).map(|desk| desk.controller)
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct FieldConditions {
    pub moisture: u8,
    pub irrigated: bool,
    pub degraded: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fertilizer_dose: Option<u16>,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TrialPlanting {
    pub at: BlockPosition,
    pub tick: u64,
    pub conditions: FieldConditions,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct TrialHarvest {
    pub units: u16,
    pub conditions: FieldConditions,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct SeedTrial {
    pub parents: [SeedLine; 2],
    pub offspring: SeedLine,
    pub planting: Option<TrialPlanting>,
    pub harvest: Option<TrialHarvest>,
}

impl SeedTrial {
    pub(crate) fn valid(self, tick: u64) -> bool {
        self.parents.iter().all(|line| line.valid())
            && self.parents[0].cross(self.parents[1]) == Some(self.offspring)
            && self
                .planting
                .is_none_or(|planting| planting.tick <= tick && planting.conditions.moisture <= 7)
            && self.harvest.is_none_or(|sample| {
                self.planting.is_some()
                    && (1..=self.offspring.max_yield(false)).contains(&sample.units)
                    && sample.conditions.moisture <= 7
            })
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct DeskNotes {
    pub id: NonZeroU64,
    pub controller: Option<BlockPosition>,
    pub trials: Vec<SeedTrial>,
}

pub(super) fn guide_structure(entries: &mut Vec<Entry>, has_research: bool) {
    let mut placement = Entry::from_rule(
        Method::Processing,
        "放置双格农作台",
        "farmstead/breeding.rs",
        vec![Part::one(Role::Station, Item::BreedingTable, 1)],
    );
    placement.note = "预留两格水平净空和完整的支撑顶面。对准任一格打开同一工作台。";
    placement.structure = Some(BREEDING_DESK.blueprint());
    entries.push(placement);

    if has_research {
        let mut study = Entry::from_rule(
            Method::Processing,
            "记录观察并研究",
            "research.rs",
            vec![
                Part::one(Role::Station, Item::BreedingTable, 1),
                Part::one(Role::Tool, Item::PaperAndPen, 1),
            ],
        );
        study.note = "手持纸笔对准研究目标，用使用键记录。带纸笔和所需材料回农作台开始研究，在高级工作台制作已解锁的方案。";
        entries.push(study);
        return;
    }

    let mut crossing = Entry::from_rule(
        Method::Processing,
        "选择同种亲本",
        "farmstead/breeding.rs",
        vec![
            Part::one(Role::Station, Item::BreedingTable, 1),
            Part::one(Role::Input, Item::Seeds, 2),
            Part::one(Role::Product, Item::Seeds, 1),
        ],
    );
    crossing.note = "在农作台两格各放一份同种、不同品系的种子。点产物下单，领取带双亲记录的后代种。用光标悬停可查看真实品系。";
    entries.push(crossing);

    let mut setup = Entry::from_rule(
        Method::Processing,
        "为农作台装纸笔",
        "farmstead/breeding.rs",
        vec![
            Part::one(Role::Station, Item::BreedingTable, 1),
            Part::one(Role::Input, Item::PaperAndPen, 1),
        ],
    );
    setup.note =
        "持配套纸笔对农作台任一格右键。此后领出的后代可以在初播和采熟时记录地块、湿度与实际收成。";
    entries.push(setup);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SectionPosition;

    #[test]
    fn both_halves_resolve_the_same_controller_in_all_four_turns() {
        let mut world = World::new([SectionPosition::new([0; 3]).unwrap()]);
        let center = BlockPosition([8, 1, 8]);
        for facing in HorizontalFacing::ALL {
            for recording in [false, true] {
                let desk = Installation {
                    controller: center,
                    facing,
                    recording,
                };
                let parts = desk.parts().unwrap();
                world.apply(&parts).unwrap();
                for part in parts {
                    let actual = Installation::at(&world, part.position).unwrap();
                    assert_eq!(actual.controller, center);
                    assert_eq!(actual.facing, facing);
                    assert_eq!(actual.recording, recording);
                }
                world.apply(&desk.removal().unwrap()).unwrap();
            }
        }
    }
}
