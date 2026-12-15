//! Kitchen-only preparations take real space in the drawer/cabinet. They never
//! become a Stack in the general inventory. Ingredient batches remain authoritative.
use super::*;
use crate::OutputBin;

/// All kitchen-only food uses this one representation. One entry is one
/// portion. Never serialize a controller, intended dish, step number or clock.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Preparation {
    pub(super) owner: BlockPosition,
    pub(super) state: PreparationState,
    pub(super) inputs: Vec<Stack>,
    pub(super) vessel: Option<Item>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreparationView {
    pub slot: usize,
    pub item: Item,
    pub state: PreparationState,
    pub local: bool,
    pub spoilage: u8,
}

impl Preparation {
    pub(crate) fn sheet(owner: BlockPosition, stack: Stack) -> Self {
        Self {
            owner,
            state: PreparationState::Sheet,
            inputs: vec![stack],
            vessel: None,
        }
    }
    pub(crate) fn contents(&self) -> &[Stack] {
        &self.inputs
    }
    pub(crate) fn valid(&self) -> bool {
        !self.inputs.is_empty()
            && self.inputs.iter().all(|s| s.valid())
            && self.vessel.is_none_or(vessel)
            && match self.state {
                PreparationState::Cut(_) => self.inputs.len() == 1,
                PreparationState::Sheet => {
                    self.inputs.len() == 1 && self.inputs[0].item == Item::DirectDough
                }
                _ => true,
            }
    }
    pub(crate) fn view(&self, owner: BlockPosition, slot: usize) -> PreparationView {
        PreparationView {
            slot,
            item: self.inputs[0].item,
            state: self.state,
            local: owner == self.owner,
            spoilage: 0,
        }
    }
    pub(super) fn accepted_by(
        &self,
        owner: BlockPosition,
        input: crate::kitchen::Input,
        food: &FoodBook,
    ) -> bool {
        self.owner == owner
            && self
                .inputs
                .first()
                .is_some_and(|s| input.accepts(self.state, s.item))
            && self.inputs.iter().all(|&s| food.fresh_enough(s))
    }
    pub(crate) fn utensils(&self) -> impl Iterator<Item = Stack> {
        self.vessel.map(|i| Stack::new(i, 1)).into_iter()
    }
}

pub(super) fn put(
    part: &mut Preparation,
    bins: &mut [OutputBin],
    staging: [Option<BlockPosition>; 2],
    food: &mut FoodBook,
) -> Result<(), &'static str> {
    let bin = staging
        .into_iter()
        .flatten()
        .find_map(|p| {
            bins.iter()
                .position(|b| b.position == p && b.slots().iter().any(Option::is_none))
        })
        .ok_or("请给半成品留一格空间")?;
    let storage = bins[bin].stored_food();
    let inputs = std::mem::take(&mut part.inputs)
        .into_iter()
        .map(|s| food.relocate(s, storage))
        .collect();
    bins[bin].store_preparation(Preparation {
        owner: part.owner,
        state: part.state,
        inputs,
        vessel: part.vessel.take(),
    });
    Ok(())
}
pub(super) fn get(
    owner: BlockPosition,
    bins: &[OutputBin],
    staging: [Option<BlockPosition>; 2],
    mut slot: usize,
) -> Option<&Preparation> {
    for pos in staging.into_iter().flatten() {
        let bin = bins.iter().find(|b| b.position == pos)?;
        let size = bin.slots().len() + bin.preparations.len();
        if slot < size {
            return bin
                .preparations
                .get(slot.checked_sub(bin.slots().len())?)
                .filter(|p| p.owner == owner);
        }
        slot -= size;
    }
    None
}
pub(super) fn discard(
    owner: BlockPosition,
    bins: &mut [OutputBin],
    staging: [Option<BlockPosition>; 2],
    mut slot: usize,
) -> Result<Preparation, &'static str> {
    for pos in staging.into_iter().flatten() {
        let Some(bin) = bins.iter_mut().find(|b| b.position == pos) else {
            continue;
        };
        let count = bin.slots().len();
        if slot >= count + bin.preparations.len() {
            slot -= count + bin.preparations.len();
            continue;
        }
        let index = slot.checked_sub(count).ok_or("这里没有半成品")?;
        if bin.preparations[index].owner != owner {
            return Err("请接回原厨房使用");
        }
        return Ok(bin.preparations.remove(index));
    }
    Err("这里没有半成品")
}
