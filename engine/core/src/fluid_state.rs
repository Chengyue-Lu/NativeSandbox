use std::num::NonZeroU8;

use crate::{
    AIR, BlockState,
    content::{self, FluidKind, KELP, RIVER_GRASS},
};

const LEVEL_MASK: u8 = 0x0f;
const LAVA: u8 = 0x10;
const SOURCE: u8 = 0x20;

/// A resident liquid layer uses one byte per cell, including its empty value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FluidState(NonZeroU8);

impl FluidState {
    pub fn from_code(code: u8) -> Option<Self> {
        let level = code & LEVEL_MASK;
        let source = code & SOURCE != 0;
        (code & !(LEVEL_MASK | LAVA | SOURCE) == 0
            && (1..=FluidKind::FULL as u8).contains(&level)
            && (!source || level == FluidKind::FULL as u8)
            && (code & LAVA == 0 || level.is_multiple_of(2)))
        .then(|| Self(NonZeroU8::new(code).expect("a fluid level is positive")))
    }

    pub fn code(self) -> u8 {
        self.0.get()
    }

    pub fn kind(self) -> FluidKind {
        if self.code() & LAVA == 0 {
            FluidKind::Water
        } else {
            FluidKind::Lava
        }
    }

    pub fn level(self) -> u8 {
        self.code() & LEVEL_MASK
    }

    pub fn source(self) -> bool {
        self.code() & SOURCE != 0
    }

    pub fn finite_water(units: u8) -> Option<Self> {
        Self::finite(FluidKind::Water, units)
    }

    pub fn finite(kind: FluidKind, units: u8) -> Option<Self> {
        let level = units.div_ceil(crate::WATER_UNITS_PER_DOSE);
        Self::from_code(match kind {
            FluidKind::Water => level,
            FluidKind::Lava => (level.div_ceil(2) * 2) | LAVA,
        })
    }

    /// Decode the historic block representation used by generators and editing commands.
    pub fn split_block(block: BlockState) -> (BlockState, Option<Self>) {
        if (content::WET_RIM_FIRST..=content::WET_RIM_LAST).contains(&block) {
            let code = block - content::WET_RIM_FIRST;
            let rim = content::WATERWHEEL_PART + code / content::WET_RIM_STRIDE;
            let level = (code % content::WET_RIM_STRIDE) as u8;
            let water = if level == 0 {
                SOURCE | FluidKind::FULL as u8
            } else {
                level
            };
            return (rim, Self::from_code(water));
        }
        let Some(kind) = FluidKind::at(block) else {
            return (block, None);
        };
        let level = kind.strength(block) as u8;
        let flags =
            (u8::from(kind == FluidKind::Lava) * LAVA) | (u8::from(kind.is_source(block)) * SOURCE);
        let fluid = Self::from_code(level | flags).expect("known fluid state is encodable");
        let terrain = if matches!(block, KELP | RIVER_GRASS) {
            block
        } else {
            AIR
        };
        (terrain, Some(fluid))
    }

    /// Water flow sees the gaps between the paddles. Targeting and dismantling
    /// still see the wheel, so wet parts cannot be displaced like ordinary water.
    pub(crate) fn flow_view(block: BlockState) -> BlockState {
        if content::is_wheel_rim(block) {
            Self::split_block(block)
                .1
                .map_or(AIR, |fluid| fluid.project(AIR))
        } else {
            block
        }
    }

    pub fn project(self, terrain: BlockState) -> BlockState {
        if matches!(
            terrain,
            content::WATERWHEEL_PART | content::WATERWHEEL_PART_Z
        ) && self.kind() == FluidKind::Water
        {
            let offset = (terrain - content::WATERWHEEL_PART) * content::WET_RIM_STRIDE;
            content::WET_RIM_FIRST
                + offset
                + if self.source() {
                    0
                } else {
                    u32::from(self.level())
                }
        } else if terrain != AIR {
            terrain
        } else if self.source() {
            self.kind().source()
        } else {
            self.kind().flow_state(u32::from(self.level()))
        }
    }
}
