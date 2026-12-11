use std::collections::{BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use super::{Animal, AnimalKind};
use crate::{
    BlockPosition, DenseSection, World,
    fence::DIRECTIONS,
    husbandry::{FeedFamily, TroughContents, Troughs},
};

pub(super) const VISIT_TICKS: u64 = 56;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) enum TroughAction {
    Feed,
    Drink,
}

impl TroughAction {
    fn available(
        world: &World<DenseSection>,
        troughs: &Troughs,
        position: BlockPosition,
        animal: AnimalKind,
    ) -> Option<Self> {
        let contents = troughs.at(position)?;
        if !contents.valid_for(world.block(position)?) {
            return None;
        }
        match contents {
            TroughContents::Water(_) => Some(Self::Drink),
            TroughContents::Feed { family, .. }
                if FeedFamily::for_animal(animal) == Some(family) =>
            {
                Some(Self::Feed)
            }
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(super) struct TroughVisit {
    pub(super) trough: BlockPosition,
    pub(super) approach: BlockPosition,
    pub(super) action: TroughAction,
    pub(super) started: Option<u64>,
    pub(super) from_heading: i16,
}

impl TroughVisit {
    pub(super) fn animation_active(self, at: u64) -> bool {
        self.started
            .is_some_and(|start| at < start.saturating_add(VISIT_TICKS))
    }

    pub(super) fn available(
        self,
        world: &World<DenseSection>,
        troughs: &Troughs,
        animal: AnimalKind,
    ) -> bool {
        TroughAction::available(world, troughs, self.trough, animal) == Some(self.action)
    }

    pub(super) fn valid(self) -> bool {
        self.approach.0[1] == self.trough.0[1]
            && super::horizontal_distance(self.approach, [self.trough.0[0], self.trough.0[2]]) == 1
            && (-6_284..=6_284).contains(&self.from_heading)
    }
}

pub(super) enum Activity {
    Roam,
    Rest,
    Graze,
    VisitTrough,
}

pub(super) fn choose(animal: Animal, can_graze: bool, roll: u64) -> Activity {
    let pick = roll % 100;
    if animal.kind == AnimalKind::Fish {
        return if pick < 70 {
            Activity::Roam
        } else {
            Activity::Rest
        };
    }
    if animal.domesticated {
        return match pick {
            0..=44 => Activity::Roam,
            75..=99 => Activity::VisitTrough,
            _ => Activity::Rest,
        };
    }
    if can_graze && pick >= 76 {
        Activity::Graze
    } else if pick < 55 {
        Activity::Roam
    } else {
        Activity::Rest
    }
}

pub(super) fn find_visit(
    animal: Animal,
    world: &World<DenseSection>,
    troughs: &Troughs,
    region: &BTreeSet<BlockPosition>,
    roll: u64,
    allowed: &impl Fn(BlockPosition) -> bool,
) -> Option<TroughVisit> {
    if troughs.is_empty() {
        return None;
    }
    let preferred = if roll.rotate_left(17).is_multiple_of(2) {
        TroughAction::Feed
    } else {
        TroughAction::Drink
    };
    let mut fallback = None;
    let mut seen = BTreeSet::from([animal.position]);
    let mut frontier = VecDeque::from([animal.position]);
    let direction_start = (roll.rotate_left(29) % DIRECTIONS.len() as u64) as usize;

    // Pen boundaries constrain the search. Check possible stand cells, never the container itself.
    while let Some(approach) = frontier.pop_front() {
        for offset in 0..DIRECTIONS.len() {
            let direction = DIRECTIONS[(direction_start + offset) % DIRECTIONS.len()];
            let Some(neighbor) = approach.checked_offset(direction) else {
                continue;
            };
            if !region.contains(&neighbor) {
                continue;
            }
            if let Some(action) = TroughAction::available(world, troughs, neighbor, animal.kind) {
                let visit = TroughVisit {
                    trough: neighbor,
                    approach,
                    action,
                    started: None,
                    from_heading: 0,
                };
                if action == preferred {
                    return Some(visit);
                }
                fallback.get_or_insert(visit);
            } else if !seen.contains(&neighbor) && allowed(neighbor) {
                seen.insert(neighbor);
                frontier.push_back(neighbor);
            }
        }
    }
    fallback
}

pub(super) fn idle_ticks(fish: bool, roll: u64) -> u64 {
    let pause = roll.rotate_left(13);
    if fish {
        30 + pause % 51
    } else {
        60 + pause % 101
    }
}
