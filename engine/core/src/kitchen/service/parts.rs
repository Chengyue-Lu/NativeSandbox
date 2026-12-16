//! Kitchen-only preparations occupy exact physical drawer slots. They never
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
    pub origin: Option<Item>,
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
            origin: crate::kitchen::menu::origin_of(self.inputs[0]),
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
            && self.inputs.first().is_some_and(|s| {
                input.accepts_part(self.state, s.item, crate::kitchen::menu::origin_of(*s))
            })
            && self.inputs.iter().all(|&s| food.fresh_enough(s))
    }
    pub(crate) fn utensils(&self) -> impl Iterator<Item = Stack> {
        self.vessel.map(|i| Stack::new(i, 1)).into_iter()
    }
}

pub(super) fn put(
    part: &mut Preparation,
    bins: &mut [OutputBin],
    staging: &StorageLinks,
    food: &mut FoodBook,
) -> Result<(), &'static str> {
    for pos in &staging.drawers {
        if let Ok(i) = bins.binary_search_by_key(pos, |b| b.position)
            && let Some(slot) = bins[i].empty_slot()
        {
            return place(part, &mut bins[i], slot, food);
        }
    }
    Err("请给半成品留一格空间")
}

pub(super) fn place(
    part: &mut Preparation,
    bin: &mut OutputBin,
    slot: usize,
    food: &mut FoodBook,
) -> Result<(), &'static str> {
    if bin.slots().get(slot) != Some(&None) || bin.preparations.contains_key(&slot) {
        return Err("请选择空余暂存格");
    }
    let storage = bin.stored_food();
    let inputs = std::mem::take(&mut part.inputs)
        .into_iter()
        .map(|s| food.relocate(s, storage))
        .collect();
    bin.preparations.insert(
        slot,
        Preparation {
            owner: part.owner,
            state: part.state,
            inputs,
            vessel: part.vessel.take(),
        },
    );
    Ok(())
}

pub(super) fn get<'a>(
    owner: BlockPosition,
    bins: &'a [OutputBin],
    staging: &StorageLinks,
    slot: usize,
) -> Option<&'a Preparation> {
    let (i, local) = staging.drawer_cell(bins, slot)?;
    bins[i]
        .preparations
        .get(&local)
        .filter(|p| p.owner == owner)
}
pub(super) fn discard(
    owner: BlockPosition,
    bins: &mut [OutputBin],
    staging: &StorageLinks,
    slot: usize,
) -> Result<Preparation, &'static str> {
    let (i, local) = staging.drawer_cell(bins, slot).ok_or("这里没有半成品")?;
    if bins[i]
        .preparations
        .get(&local)
        .is_some_and(|p| p.owner != owner)
    {
        return Err("请接回原厨房使用");
    }
    bins[i].preparations.remove(&local).ok_or("这里没有半成品")
}
