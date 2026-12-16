//! Everyday processing is a graph of material transformations. Each operation
//! has exactly one physical address. Only terminal outputs identify a dish.
//! The personal cookbook and timed multi-station challenges do not schedule this graph.
use super::{Beat, CutStyle, Measure, Need, PreparationState as State, Recipe, Worksite};
use crate::content::Item;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug)]
pub enum Input {
    Stock(Need),
    Ready(State),
    Cut(&'static [Item], CutStyle),
    WrapMeat,
}
impl Input {
    pub fn accepts(self, state: State, item: Item) -> bool {
        match self {
            Self::Stock(_) => false,
            Self::Ready(kind) => state == kind,
            Self::Cut(items, style) => state == State::Cut(style) && items.contains(&item),
            Self::WrapMeat => matches!(
                (item, state),
                (Item::RoastedMeat, State::Cut(CutStyle::Slice))
                    | (Item::WhiteCutChicken, State::Cut(CutStyle::Shred))
                    | (Item::ChickenLeg, State::ChickenShreds)
            ),
        }
    }
}
#[derive(Clone, Copy, Debug)]
pub struct ActionStep {
    pub beat: Beat,
    /// Relative to this utensil's preceding successful action.
    pub wait_ms: u32,
    pub inputs: &'static [Input],
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Output {
    Intermediate(State),
    Dish(Recipe),
}
#[derive(Clone, Copy, Debug)]
pub struct ProcessRule {
    pub name: &'static str,
    pub site: Worksite,
    pub load: &'static [Input],
    pub steps: &'static [ActionStep],
    pub result: Output,
}
impl ProcessRule {
    pub fn hot(self) -> bool {
        matches!(
            self.site,
            Worksite::Stew | Worksite::Steam | Worksite::Pan | Worksite::Oven
        )
    }
    /// Cold mixes are optional preparation stops. The same ingredients are
    /// used inline when there is no usable portion of the mix in this kitchen.
    pub fn load_for(self, available: impl Fn(State) -> bool) -> std::borrow::Cow<'static, [Input]> {
        let mut resolved = std::borrow::Cow::Borrowed(self.load);
        for (index, input) in self.load.iter().enumerate().rev() {
            let Input::Ready(state) = *input else {
                continue;
            };
            let producer = match state {
                State::MeatFilling => Process::MixFilling,
                State::SushiVinegar => Process::SeasonRiceVinegar,
                State::PlainEgg => Process::WhiskEgg,
                _ => continue,
            };
            if !available(state) {
                let mix = producer.rule();
                debug_assert_eq!(mix.result, Output::Intermediate(state));
                debug_assert!(
                    matches!(mix.steps, [step] if step.wait_ms == 0 && step.beat == Beat::Mix && step.inputs.is_empty())
                );
                resolved
                    .to_mut()
                    .splice(index..=index, mix.load.iter().copied());
            }
        }
        resolved
    }
    fn inputs(self) -> impl Iterator<Item = &'static Input> {
        self.load
            .iter()
            .chain(self.steps.iter().flat_map(|s| s.inputs))
    }
    pub fn uses(self, item: Item) -> bool {
        self.inputs().any(|v|matches!(v,Input::Stock(n) if n.measure==Measure::Seasoning && n.options.contains(&item)))
    }
    pub fn accepts(self, state: State, item: Item) -> bool {
        self.inputs().any(|v| v.accepts(state, item))
    }
    /// Ingredient transfer is a convenience. Traverse ordinary inputs only;
    /// notebook titles and timed challenge steps never select ingredients.
    pub(super) fn uses_part(self, state: State, item: Item) -> bool {
        let mut pending = vec![self.result];
        let mut visited = vec![];
        while let Some(out) = pending.pop() {
            if visited.contains(&out) {
                continue;
            }
            visited.push(out);
            let rule = if out == self.result {
                self
            } else {
                let Some(rule) = Process::ALL
                    .iter()
                    .map(|p| p.rule())
                    .find(|r| r.result == out)
                else {
                    continue;
                };
                rule
            };
            if rule.accepts(state, item) {
                return true;
            }
            for input in rule.inputs() {
                if let Input::Ready(kind) = *input {
                    if kind == State::ChickenPieces && state == State::PoachedChicken {
                        return true;
                    }
                    pending.push(Output::Intermediate(kind));
                }
            }
        }
        false
    }
}

const fn raw(items: &'static [Item], count: u16) -> Input {
    Input::Stock(Need {
        options: items,
        count,
        measure: Measure::Piece,
        optional: false,
    })
}
const fn spice(items: &'static [Item], optional: bool) -> Input {
    Input::Stock(Need {
        options: items,
        count: 1,
        measure: Measure::Seasoning,
        optional,
    })
}
macro_rules! inputs { ($($v:expr),+) => {{ const PORTIONS:&[Input]=&[$($v),+]; PORTIONS }}; }
const fn step(beat: Beat, wait_ms: u32, inputs: &'static [Input]) -> ActionStep {
    ActionStep {
        beat,
        wait_ms,
        inputs,
    }
}
macro_rules! processes {
    ($($id:ident: $name:literal,$site:ident,[$($load:expr),* $(,)?],
        [$($act:expr),+ $(,)?] => $output:expr;)+)=>{
        #[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]
        #[serde(rename_all="snake_case")]
        pub enum Process { $($id,)+ }
        impl Process{
            pub const ALL:&'static[Self]=&[$(Self::$id,)+];
            pub const fn rule(self)->ProcessRule{
                match self{
                    $(Self::$id=>const{ProcessRule{name:$name,site:Worksite::$site,load:&[$($load),*],steps:&[$($act),+],result:$output}},)+
                }
            }
        }
    };
}
use Beat::*;
use CutStyle::*;
use Input::{Cut as Chopped, Ready, WrapMeat};
use Item::*;
use Output::{Dish, Intermediate};
const SALT: Input = spice(&[FineSalt], false);
const VINEGAR: Input = spice(&[LightRiceVinegar, AgedRiceVinegar], false);
const WATER: Input = raw(&[BoiledWaterCup], 1);
const FRUIT: &[Item] = &[Apple, Strawberry, Watermelon];
const PLATE: ActionStep = step(Serve, 0, &[]);
const MIX: ActionStep = step(Mix, 0, &[]);
const LAYER: ActionStep = step(Arrange, 0, &[]);
const SHAPE: ActionStep = step(Press, 0, &[]);

processes! {
    Poach:"小火浸鸡",Stew,[raw(&[ChickenLeg],1),raw(&[BoiledWaterCup],2)],
        [step(HeatLow,0,&[]),step(Take,22000,&[])]=>Intermediate(State::PoachedChicken);
    RiceInStock:"鸡汤焖饭",Stew,[raw(&[Rice],1),raw(&[ChickenStock],2)],
        [step(HeatMedium,0,&[]),step(Take,23000,&[])]=>Intermediate(State::StockRice);
    Sauce:"调葱姜蘸汁",Table,[spice(&[Ginger],false),spice(&[SpringOnion],false),VINEGAR,SALT,spice(&[PeanutOil],false)],
        [MIX]=>Intermediate(State::DippingSauce);
    ChickenPlate:"熟鸡件配蘸汁",Table,[Ready(State::ChickenPieces),Ready(State::DippingSauce)],
        [PLATE]=>Dish(Recipe::WhiteCutChicken);
    ChickenRice:"鸡肉与鸡汤饭合盘",Table,[Ready(State::ChickenPieces),Ready(State::StockRice),SALT,spice(&[Ginger],true),spice(&[SpringOnion],true)],
        [LAYER,PLATE]=>Dish(Recipe::HainanChickenRice);
    PreparedRice:"白切鸡配鸡汤饭",Table,[Ready(State::StockRice),raw(&[WhiteCutChicken],1)],
        [LAYER,PLATE]=>Dish(Recipe::HainanChickenRice);
    Wrap:"铺料卷饼",Table,[raw(&[Flatbread],1),WrapMeat,Chopped(&[Cabbage,Cucumber],Slice)],
        [LAYER,SHAPE,PLATE]=>Dish(Recipe::MeatWrap);
    MixFilling:"拌肉菜馅",Table,[Chopped(&[Pork],Dice),Chopped(&[Cabbage],Dice),SALT,spice(&[Ginger],true)],
        [MIX]=>Intermediate(State::MeatFilling);
    Fill:"包馅、压边",Rolling,[Ready(State::Sheet),Ready(State::MeatFilling)],
        [LAYER]=>Intermediate(State::Dumplings);
    FryDumplings:"煎底、盖焖、收干",Pan,[Ready(State::Dumplings),spice(&[PeanutOil,RenderedAnimalOil],false)],
        [step(HeatHigh,0,&[]),step(Add,6000,inputs![WATER]),step(HeatMedium,9000,&[]),step(Serve,4000,&[])]=>Dish(Recipe::Potstickers);
    Beans:"煮菜豆，加饭复热",Stew,[Chopped(&[Carrot,Cabbage],Shred),raw(&[Bean],1),WATER],
        [step(HeatMedium,0,&[]),step(Add,15000,inputs![raw(&[CookedRice],1),SALT]),step(Serve,3000,&[])]=>Dish(Recipe::GrainBeanBowl);
    BeefStew:"小火炖肉，加入土豆",Stew,[raw(&[Beef],1),raw(&[Onion],1),raw(&[BeefStock],2),spice(&[Ginger],true)],
        [step(HeatLow,0,&[]),step(Add,16000,inputs![Chopped(&[Potato],Dice),SALT]),step(Serve,12000,&[])]=>Dish(Recipe::BeefPotatoStew);
    PorridgeBase:"小火熬白粥底",Stew,[raw(&[Rice],1),raw(&[BoiledWaterCup],3)],
        [step(HeatLow,0,&[]),step(Take,18000,&[])]=>Intermediate(State::RicePorridge);
    FishPorridge:"生滚鱼片",Stew,[Ready(State::RicePorridge)],
        [step(HeatHigh,0,&[]),step(Add,3000,inputs![Chopped(&[FishMeat],Slice),Chopped(&[Ginger],Shred),SALT]),step(Serve,4000,inputs![spice(&[SpringOnion],true)])]=>Dish(Recipe::FreshFishPorridge);
    Mash:"捣泥",Table,[raw(&[BakedPotato],1)],
        [MIX,step(Take,3000,&[])]=>Intermediate(State::PotatoMash);
    PlateMash:"薯泥装碗",Table,[Ready(State::PotatoMash)],[PLATE]=>Dish(Recipe::MashedPotatoes);
    Fruit:"两种水果分区摆盘",Table,[Chopped(FRUIT,Slice)],
        [LAYER,step(Arrange,0,inputs![raw(FRUIT,1)]),PLATE]=>Dish(Recipe::SeasonalFruitPlate);
    Toss:"调味拌黄瓜",Table,[Chopped(&[Cucumber],Slice),SALT,spice(&[Garlic],true),spice(&[LightRiceVinegar],true)],
        [MIX,PLATE]=>Dish(Recipe::CucumberSalad);
    BoilEgg:"水煮蛋",Stew,[WATER,raw(&[Egg],1)],
        [step(HeatMedium,0,&[]),step(Serve,10000,&[])]=>Dish(Recipe::BoiledEgg);
    WhiskEgg:"打散鸡蛋",Table,[raw(&[Egg],1)],[MIX]=>Intermediate(State::PlainEgg);
    BeatEgg:"加水、盐调匀蛋液",Table,[Ready(State::PlainEgg),WATER,SALT],[MIX]=>Intermediate(State::BeatenEgg);
    SteamEgg:"蒸蛋，撒葱",Steam,[Ready(State::BeatenEgg),WATER],
        [step(Steam,0,&[]),step(Serve,12000,inputs![spice(&[SpringOnion],false)])]=>Dish(Recipe::SteamedEgg);
    Soup:"煮菇菜，调味盛碗",Stew,[raw(&[WhiteMushroom],1),raw(&[Cabbage],1),raw(&[BoiledWaterCup],2)],
        [step(HeatMedium,0,&[]),step(Serve,14000,inputs![SALT])]=>Dish(Recipe::MushroomSoup);
    SeasonRiceVinegar:"调寿司醋",Table,[VINEGAR,spice(&[RawSugar],false),SALT],[MIX]=>Intermediate(State::SushiVinegar);
    VinegarRice:"拌醋饭",Table,[raw(&[CookedRice],1),Ready(State::SushiVinegar)],[MIX]=>Intermediate(State::VinegarRice);
    Sushi:"握制三对，分区摆盘",Table,[Ready(State::VinegarRice),Chopped(&[RoastedFish],Slice),Chopped(&[BoiledEgg],Slice),Chopped(&[Cucumber],Shred)],
        [SHAPE,LAYER,SHAPE,LAYER,SHAPE,LAYER,PLATE]=>Dish(Recipe::SushiPlatter);
    Sear:"中火煎肉饼",Pan,[raw(&[BeefPatty],1)],
        [step(HeatMedium,0,&[]),step(Turn,0,&[]),step(Take,0,&[])]=>Intermediate(State::SearedPatty);
    Toast:"复烤两片面包",Oven,[Chopped(&[Bread],Slice)],
        [step(Bake,0,&[]),step(Take,13000,&[])]=>Intermediate(State::ToastedBread);
    StackBurger:"叠放、压制汉堡",Table,[Ready(State::ToastedBread),Chopped(&[Cabbage],Shred),Ready(State::SearedPatty),spice(&[BurgerSauce],false)],
        [LAYER,LAYER,LAYER,LAYER,SHAPE,PLATE]=>Dish(Recipe::Burger);
}

// The pan has one ordinary work cost. Splits, rhythm windows and cross-device
// deadlines are properties of a challenge, never of an ingredient.
impl Process {
    pub fn skill(self) -> super::Technique {
        use super::Worksite::*;
        if let Output::Dish(d) = self.rule().result
            && let Some(t) = d.definition().techniques.first()
        {
            return *t;
        }
        match self.rule().site {
            Pan => super::Technique::Turning,
            Stew | Steam | Oven => super::Technique::Heat,
            Board => super::Technique::Cutting,
            Table | Rolling => super::Technique::Assembly,
        }
    }
    pub const fn total_heat_ms(self) -> u32 {
        match self {
            Self::Sear => 31500,
            _ => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn notes_cannot_specify_a_second_daily_clock() {
        for &recipe in Recipe::ALL {
            for d in std::iter::once(recipe.definition()).chain(recipe.routine_variant()) {
                if d.perfect_ms.is_none() {
                    assert!(
                        d.lanes.iter().all(|l| l.steps.is_empty() && l.before == 0),
                        "{recipe:?}"
                    );
                }
            }
        }
    }
    #[test]
    fn every_intermediate_has_a_single_everyday_method_and_every_dish_a_path() {
        let mut made = Vec::new();
        let mut meals = Vec::new();
        for &process in Process::ALL {
            let rule = process.rule();
            assert!(!rule.steps.is_empty());
            match rule.result {
                Output::Intermediate(state) => {
                    assert!(
                        !made.contains(&state),
                        "duplicate ordinary method for {state:?}"
                    );
                    assert_ne!(rule.steps.last().unwrap().beat, Beat::Serve);
                    made.push(state);
                }
                Output::Dish(recipe) => {
                    assert_eq!(rule.steps.last().unwrap().beat, Beat::Serve);
                    meals.push(recipe);
                }
            }
        }
        for recipe in Recipe::ALL {
            assert!(meals.contains(recipe), "no daily process for {recipe:?}");
        }
        for state in made {
            assert!(
                Process::ALL
                    .iter()
                    .any(|p| p.rule().accepts(state, Item::ChickenLeg))
                    || state == State::PoachedChicken,
                "no outlet for {state:?}"
            );
        }
    }
}
