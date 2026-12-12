use serde::{Deserialize, Serialize};

use crate::{
    camp::CampTransfer,
    content::{Item, Stack},
    food_freshness::FoodBook,
};

pub const CURD_SECONDS: u16 = 24;
pub const DRAIN_SECONDS: u16 = 12;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
enum Phase {
    Milk,
    Heating,
    Curds,
    Draining,
    Ready,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub(crate) struct Dairy {
    phase: Phase,
    food: Stack,
    fruit: Option<Stack>,
    elapsed: u16,
}

impl Dairy {
    pub(crate) fn milk(stack: Stack) -> Self {
        debug_assert_eq!(stack.item, Item::MilkCup);
        Self {
            phase: Phase::Milk,
            food: stack.single(),
            fruit: None,
            elapsed: 0,
        }
    }

    pub(crate) fn food(self) -> Stack {
        self.food
    }

    pub(crate) fn inputs(self) -> impl Iterator<Item = Stack> {
        [Some(self.food), self.fruit].into_iter().flatten()
    }

    pub(crate) fn active_drain(self) -> bool {
        self.phase == Phase::Draining
    }

    pub(crate) fn fresh(self, book: &FoodBook) -> bool {
        self.inputs().all(|stack| book.fresh_enough(stack))
    }

    pub(crate) fn tag(&mut self, stack: Stack) {
        match stack.item {
            Item::MilkCup | Item::FreshCheese => self.food = stack,
            Item::Apple => self.fruit = Some(stack),
            _ => {}
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self.phase {
            Phase::Milk => "锅中牛奶，加入苹果",
            Phase::Heating => "凝乳中",
            Phase::Curds => "凝乳成型，装滤布",
            Phase::Draining => "滤布沥水中",
            Phase::Ready => "鲜奶酪已成，用空手取出",
        }
    }

    pub(crate) fn progress(self, lit: bool, interpolation: f32) -> Option<f32> {
        let (total, advances) = match self.phase {
            Phase::Heating => (CURD_SECONDS, lit),
            Phase::Draining => (DRAIN_SECONDS, true),
            _ => return None,
        };
        let fraction = if advances {
            interpolation.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Some((f32::from(self.elapsed) + fraction) / f32::from(total))
    }

    pub(crate) fn valid(self) -> bool {
        self.food.valid()
            && self.food.count == 1
            && self.food.item
                == match self.phase {
                    Phase::Milk | Phase::Heating => Item::MilkCup,
                    _ => Item::FreshCheese,
                }
            && self.fruit.is_some() == (self.phase == Phase::Heating)
            && self
                .fruit
                .is_none_or(|fruit| fruit.item == Item::Apple && fruit.count == 1 && fruit.valid())
            && match self.phase {
                Phase::Heating => self.elapsed < CURD_SECONDS,
                Phase::Draining => self.elapsed < DRAIN_SECONDS,
                _ => self.elapsed == 0,
            }
    }

    pub(crate) fn heat(&mut self) -> bool {
        if self.phase != Phase::Heating {
            return false;
        }
        self.elapsed += 1;
        if self.elapsed < CURD_SECONDS {
            return false;
        }
        self.phase = Phase::Curds;
        self.fruit = None;
        self.elapsed = 0;
        self.food = Stack::new(Item::FreshCheese, 1);
        true
    }

    pub(crate) fn drain(&mut self) {
        if self.phase == Phase::Draining {
            self.elapsed += 1;
            if self.elapsed == DRAIN_SECONDS {
                self.phase = Phase::Ready;
                self.elapsed = 0;
            }
        }
    }

    pub(crate) fn filter_present(self) -> bool {
        matches!(self.phase, Phase::Draining | Phase::Ready)
    }

    pub(crate) fn ready(self) -> bool {
        self.phase == Phase::Ready
    }

    pub(crate) fn interact(
        state: &mut Option<Self>,
        held: Option<Stack>,
    ) -> Result<(CampTransfer, &'static str), &'static str> {
        let batch = state.as_mut().expect("pot has a dairy batch");
        match (batch.phase, held) {
            (Phase::Milk, Some(stack)) if stack.item == Item::Apple => {
                batch.fruit = Some(stack.single());
                batch.phase = Phase::Heating;
                Ok((CampTransfer::AddFood, "苹果已加入牛奶"))
            }
            (Phase::Milk, Some(stack)) if stack.item == Item::Cup => {
                let milk = batch.food;
                *state = None;
                Ok((CampTransfer::Replace(milk), "牛奶取回"))
            }
            (Phase::Heating, None) => {
                let fruit = batch.fruit.take().expect("dairy batch has fruit");
                batch.phase = Phase::Milk;
                batch.elapsed = 0;
                Ok((CampTransfer::Take(fruit), "苹果取出"))
            }
            (Phase::Curds, Some(stack)) if stack.item == Item::FilterCloth => {
                batch.phase = Phase::Draining;
                Ok((CampTransfer::Consume, "已装滤布，开始沥水"))
            }
            (Phase::Ready, None) => {
                let output = batch.food;
                *state = None;
                Ok((
                    CampTransfer::TakePair([output, Stack::new(Item::FilterCloth, 1)]),
                    "已取鲜奶酪和滤布",
                ))
            }
            _ => Err(batch.label()),
        }
    }

    pub(crate) fn discard(state: &mut Option<Self>) -> (CampTransfer, &'static str) {
        let cloth = state.take().is_some_and(Self::filter_present);
        let transfer = if cloth {
            CampTransfer::Take(Stack::new(Item::FilterCloth, 1))
        } else {
            CampTransfer::None
        };
        (transfer, "已清掉腐败的凝乳")
    }
}
