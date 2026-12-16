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
    BeefSlices,
    TomatoPieces,
    OptionalChili,
    NoodleStrands,
}
impl Input {
    pub fn accepts_part(self, state: State, item: Item, origin: Option<Item>) -> bool {
        self.accepts(state, item)
            && (!matches!(self, Self::BeefSlices) || origin == Some(Item::Beef))
    }
    pub fn accepts(self, state: State, item: Item) -> bool {
        match self {
            Self::Stock(_) => false,
            Self::Ready(kind) => state == kind,
            Self::Cut(items, style) => state == State::Cut(style) && items.contains(&item),
            Self::TomatoPieces => {
                item == Item::Tomato
                    && matches!(state, State::Cut(CutStyle::Dice | CutStyle::Slice))
            }
            Self::NoodleStrands => matches!(state, State::SlicedNoodles | State::PulledNoodles),
            Self::OptionalChili => item == Item::Chili && state == State::Cut(CutStyle::Slice),
            Self::BeefSlices => state == State::Cut(CutStyle::Slice) && item == Item::RoastedMeat,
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
        self.site.hot()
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
                if matches!(input, Input::NoodleStrands) {
                    pending.push(Output::Intermediate(State::PulledNoodles));
                    if state == State::Sheet {
                        return true;
                    }
                }
                if let Input::Ready(kind) = *input {
                    if kind == State::WideNoodles && state == State::Sheet {
                        return true;
                    }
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
        origin: None,
        options: items,
        count,
        measure: Measure::Piece,
        optional: false,
    })
}
const fn spice(items: &'static [Item], optional: bool) -> Input {
    Input::Stock(Need {
        origin: None,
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
const OIL: Input = spice(&[PeanutOil, RenderedAnimalOil], false);
const ONION: Input = spice(&[SpringOnion], true);
const SOY: Input = spice(&[SoySauce], false);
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
    Congee:"谷豆花生粥",Stew,[raw(&[Rice],1),raw(&[Wheat],1),raw(&[Soybean],1),raw(&[Bean],1),raw(&[Peanut],1),raw(&[BoiledWaterCup],4)],
        [step(HeatLow,0,&[]),step(Add,22000,inputs![Input::Stock(super::menu::sourced(&[DriedFruit],Apple)),Input::Stock(super::menu::sourced(&[DriedFruit],Strawberry))]),
         step(Mix,6000,inputs![spice(&[RawSugar],false)]),step(Serve,2000,&[])]=>Dish(Recipe::EightTreasureCongee);
    SimmerRibs:"加盐煨肋排",Stew,[Chopped(&[PorkRibs],Dice),raw(&[BoiledWaterCup],2),SALT,spice(&[Ginger],true)],
        [step(HeatMedium,0,&[]),step(Take,16000,&[])]=>Intermediate(State::SimmeredRibs);
    SweetSour:"调糖醋汁",Table,[Input::Stock(super::menu::spice(&[RawSugar],2,false)),VINEGAR,SOY],
        [MIX]=>Intermediate(State::SweetSourSauce);
    Glaze:"煎肋排、合汁收浓",Pan,[Ready(State::SimmeredRibs),OIL],
        [step(HeatMedium,0,&[]),step(Turn,0,&[]),step(Add,0,inputs![Ready(State::SweetSourSauce)]),step(Take,8000,&[])]=>Intermediate(State::GlazedRibs);
    PlateRibs:"拌醋装盘",Table,[Ready(State::GlazedRibs),VINEGAR],[MIX,PLATE]=>Dish(Recipe::SweetSourRibs);
    RollBun:"擀半发面皮",Rolling,[raw(&[HalfRisenDough],1)],[SHAPE,step(Take,0,&[])]=>Intermediate(State::HalfRisenSheet);
    Aspic:"拌汤冻肉馅",Table,[Chopped(&[Pork],Dice),raw(&[StockJelly],1),SALT,ONION,spice(&[Ginger],true)],[MIX]=>Intermediate(State::AspicFilling);
    SealBun:"包馅收褶",Table,[Ready(State::HalfRisenSheet),Ready(State::AspicFilling)],[SHAPE,step(Take,0,&[])]=>Intermediate(State::SealedBun);
    FryBun:"煎底、加水盖焖",Pan,[Ready(State::SealedBun),OIL],
        [step(HeatMedium,0,&[]),step(Add,6000,inputs![WATER]),step(HeatMedium,12000,&[]),step(Serve,5000,&[])]=>Dish(Recipe::PanFriedBuns);
    Dressing:"调葱油醋汁",Table,[ONION,VINEGAR,SOY,spice(&[ScallionOil],false)],[MIX]=>Intermediate(State::ScallionDressing);
    TofuPlate:"豆腐居中、排蛋浇汁",Table,[Chopped(&[Tofu],Slice),Chopped(&[CenturyEgg],Slice),Ready(State::ScallionDressing)],
        [LAYER,LAYER,step(Add,0,&[]),PLATE]=>Dish(Recipe::CenturyEggTofu);
    PullNoodles:"拉面",Rolling,[raw(&[DirectDough],1)],[SHAPE,step(Take,0,&[])]=>Intermediate(State::PulledNoodles);
    BoilNoodles:"煮面、捞出",Stew,[Input::NoodleStrands,raw(&[BoiledWaterCup],2)],
        [step(HeatHigh,0,&[]),step(Take,10000,&[])]=>Intermediate(State::BoiledNoodles);
    HeatStock:"复热牛汤",Stew,[raw(&[BeefStock],2)],[step(HeatMedium,0,&[]),step(Take,18000,&[])]=>Intermediate(State::HotBeefStock);
    BeefNoodles:"合汤摆肉、淋辣椒油",Table,[Ready(State::BoiledNoodles),Ready(State::HotBeefStock),Input::BeefSlices,SALT,ONION,spice(&[ChiliOil],false)],
        [LAYER,PLATE]=>Dish(Recipe::LanzhouBeefNoodles);
    EggMeatCongee:"加肉煨粥、下皮蛋",Stew,[Ready(State::RicePorridge)],
        [step(HeatLow,0,&[]),step(Add,0,inputs![Chopped(&[LeanPork],Slice)]),step(Add,6000,inputs![Chopped(&[CenturyEgg],Slice)]),step(Serve,4000,inputs![ONION,SALT])]=>Dish(Recipe::CenturyEggPorkCongee);
    Claypot:"焖饭铺料煎锅巴",Stew,[raw(&[Rice],1),raw(&[BoiledWaterCup],2)],
        [step(HeatMedium,0,&[]),step(Add,12000,inputs![raw(&[CookedHam],1),raw(&[TenderBeanPod],1)]),step(HeatLow,6000,inputs![OIL]),step(Serve,9000,inputs![SOY])]=>Dish(Recipe::ClaypotRice);
    BraiseChicken:"焖鸡、开盖收汁",Stew,[Chopped(&[RawChicken],Dice),raw(&[ChickenStock],2),spice(&[Ginger],true),spice(&[SoyBeanPaste],false),spice(&[RiceWine],false)],
        [step(HeatLow,0,&[]),step(Add,12000,inputs![Chopped(&[Potato],Dice),Chopped(&[WhiteMushroom],Slice)]),step(HeatMedium,9000,&[]),step(Serve,3000,&[])]=>Dish(Recipe::YellowBraisedChicken);
    BraiseBeef:"番茄底汁焖肉",Stew,[Input::TomatoPieces,raw(&[Onion],1)],
        [step(HeatMedium,0,&[]),step(HeatLow,6000,inputs![Chopped(&[BeefBrisket],Dice),raw(&[BeefStock],2),spice(&[RiceWine],true)]),
         step(Add,22000,inputs![Input::TomatoPieces]),step(Serve,6000,inputs![SALT])]=>Dish(Recipe::TomatoBeefBrisket);
    GlazePork:"化糖、焖肉收汁",Stew,[spice(&[RawSugar],false),OIL],
        [step(HeatMedium,0,&[]),step(Add,6000,inputs![Chopped(&[PorkBelly],Dice)]),
         step(HeatLow,3000,inputs![raw(&[BoiledWaterCup],2),SOY,spice(&[RiceWine],false),spice(&[Ginger],true),spice(&[StarAnise],true)]),
         step(HeatMedium,24000,&[]),step(Serve,6000,&[])]=>Dish(Recipe::RedBraisedPork);
    SourFish:"煮酸汤下鱼片",Stew,[raw(&[FermentedCabbage],1),raw(super::menu::FISH_BROTH,2),spice(&[Ginger],true),spice(&[Garlic],true),spice(&[Chili],true)],
        [step(HeatMedium,0,&[]),step(Add,13000,inputs![Chopped(&[FishMeat],Slice)]),step(Serve,5000,inputs![SALT])]=>Dish(Recipe::PickledCabbageFish);
    SteamWhole:"上汽、蒸整鱼",Steam,[Chopped(&[CleanedWholeFish],Slice),raw(&[BoiledWaterCup],2),SALT,spice(&[Ginger],true),spice(&[RiceWine],true)],
        [step(HeatHigh,0,&[]),step(Steam,3000,&[]),step(Take,16000,&[])]=>Intermediate(State::SteamedWholeFish);
    DressFish:"出屉淋葱油",Table,[Ready(State::SteamedWholeFish),spice(&[ScallionOil],false)],
        [MIX,PLATE]=>Dish(Recipe::SteamedFish);
    Caramel:"熬糖倒盅",Stew,[spice(&[RawSugar],false),WATER],
        [step(HeatMedium,0,&[]),step(Take,8000,&[])]=>Intermediate(State::CaramelCup);
    FillCustard:"拌蛋奶入盅",Table,[Ready(State::CaramelCup),raw(&[Egg],1),raw(&[MilkCup],1),spice(&[RawSugar],false)],
        [MIX,LAYER]=>Intermediate(State::FilledCustard);
    SteamCustard:"上汽、蒸布丁",Steam,[Ready(State::FilledCustard),raw(&[BoiledWaterCup],2)],
        [step(HeatHigh,0,&[]),step(Steam,3000,&[]),step(Take,18000,&[])]=>Intermediate(State::SteamedCustard);
    InvertCustard:"倒扣装盘",Table,[Ready(State::SteamedCustard)],[LAYER,PLATE]=>Dish(Recipe::CaramelPudding);
    FryTofu:"煎豆腐勾芡盖焖",Pan,[Chopped(&[Tofu],Slice),OIL],
        [step(HeatMedium,0,&[]),step(Turn,0,&[]),step(Add,0,inputs![Chopped(&[WhiteMushroom],Slice),Input::OptionalChili,raw(&[BoiledWaterCup],1),raw(&[PotatoStarch],1),SOY]),step(Serve,8000,&[])]=>Dish(Recipe::HomestyleTofu);
    TofuBroth:"煮菇下豆腐",Stew,[raw(super::menu::STOCK,2)],
        [step(HeatMedium,0,&[]),step(Add,6000,inputs![Chopped(&[WhiteMushroom],Slice)]),step(HeatLow,6000,inputs![Chopped(&[Tofu],Dice)]),step(Serve,8000,inputs![SALT,ONION])]=>Dish(Recipe::TofuSoup);
    PlainRice:"焖白饭",Stew,[raw(&[Rice],1),raw(&[BoiledWaterCup],2)],
        [step(HeatMedium,0,&[]),step(Take,23000,&[])]=>Intermediate(State::CookedGrains);
    Slurry:"调粉浆",Table,[raw(&[FineFlour],1),WATER],[MIX]=>Intermediate(State::FlourSlurry);
    Curry:"煸香焖肉收浓",Stew,[Chopped(&[Beef],Dice),Chopped(&[Carrot],Dice),Chopped(&[Onion],Dice),raw(&[CurryPowder],1),spice(&[PeanutOil],false),SALT],
        [step(HeatMedium,0,&[]),step(HeatLow,6000,inputs![WATER]),step(HeatMedium,16000,&[]),step(Add,0,inputs![Ready(State::FlourSlurry)]),step(Take,6000,&[])]=>Intermediate(State::CurryTopping);
    PlateCurry:"饭边浇汁",Table,[Ready(State::CookedGrains),Ready(State::CurryTopping)],[LAYER,PLATE]=>Dish(Recipe::BeefCurryRice);
    FinishStew:"原汤调咖喱",Stew,[raw(&[BeefPotatoStew],1),raw(&[FineFlour],1),raw(&[CurryPowder],1)],
        [step(HeatMedium,0,&[]),step(Take,6000,&[])]=>Intermediate(State::PotatoCurry);
    CurryOnRice:"白饭配土豆咖喱",Table,[raw(&[CookedRice],1),Ready(State::PotatoCurry)],[LAYER,PLATE]=>Dish(Recipe::BeefCurryRice);
    ThreadMeat:"穿串、抹油",Table,[Chopped(&[Mutton],Dice),Chopped(&[Onion],Slice),OIL],[LAYER,step(Brush,0,&[])]=>Intermediate(State::SkeweredMeat);
    RoastSkewers:"翻串撒料",Skewers,[Ready(State::SkeweredMeat)],
        [step(HeatMedium,0,&[]),step(Turn,6000,&[]),step(Turn,6000,&[]),step(Add,3000,inputs![SALT,spice(&[Cumin],false)]),step(Serve,3000,&[])]=>Dish(Recipe::CuminLamb);
    MixFishGlaze:"调糖醋芡汁",Table,[VINEGAR,spice(&[RawSugar],false),SOY,raw(&[PotatoStarch],1),WATER],[MIX]=>Intermediate(State::FishGlaze);
    GlazeFish:"翻煎挂汁",Pan,[Chopped(&[CleanedWholeFish],Slice),OIL,spice(&[Ginger],true)],
        [step(HeatMedium,0,&[]),step(Turn,8000,&[]),step(HeatLow,7000,inputs![Ready(State::FishGlaze)]),step(Serve,5000,&[])]=>Dish(Recipe::SweetSourFish);

    MixPastry:"拌油酥面坯",Basin,[raw(&[FineFlour],2),WATER,spice(&[RenderedAnimalOil],false)],[MIX]=>Intermediate(State::Shortcrust);
    RollShell:"擀底与盖",Rolling,[Ready(State::Shortcrust)],[SHAPE,SHAPE,step(Take,0,&[])]=>Intermediate(State::PieShell);
    SweetenApples:"拌糖苹果馅",Table,[Chopped(&[Apple],Slice),Chopped(&[Apple],Slice),spice(&[RawSugar],false)],[MIX]=>Intermediate(State::SweetApples);
    FillPie:"铺馅封边",Table,[Ready(State::PieShell),Ready(State::SweetApples)],[LAYER,SHAPE,step(Take,0,&[])]=>Intermediate(State::ApplePieRaw);
    BakePie:"中档烤派",Oven,[Ready(State::ApplePieRaw)],[step(Bake,0,&[]),step(Serve,23000,&[])]=>Dish(Recipe::ApplePie);
    Crust:"压饼屑底",Table,[raw(&[BreadCrumbs],1),spice(&[RenderedAnimalOil],false)],[SHAPE,step(Take,0,&[])]=>Intermediate(State::CrumbCrust);
    CheeseMix:"拌乳酪糊",Basin,[raw(&[FreshCheese],2),raw(&[Egg],1),raw(&[MilkCup],1),spice(&[RawSugar],false)],[MIX]=>Intermediate(State::CheesecakeBatter);
    PourCheese:"铺乳酪糊",Table,[Ready(State::CrumbCrust),Ready(State::CheesecakeBatter)],[LAYER]=>Intermediate(State::CheesecakeRaw);
    BakeCheese:"低档烤糕",Oven,[Ready(State::CheesecakeRaw)],[step(BakeLow,0,&[]),step(Take,22000,&[]),step(Serve,6000,&[])]=>Dish(Recipe::Cheesecake);
    CakeMix:"拌蛋糕糊",Basin,[raw(&[FineFlour],1),raw(&[Egg],1),raw(&[MilkCup],1),spice(&[RawSugar],false),OIL],[MIX]=>Intermediate(State::CakeBatter);
    BakeCake:"中档烤糕",Oven,[Ready(State::CakeBatter)],[step(Bake,0,&[]),step(Take,20000,&[]),step(Take,6000,&[])]=>Intermediate(State::CakeBase);
    DecorateCake:"抹酪分层摆果",Table,[Ready(State::CakeBase),raw(&[FreshCheese],1),Chopped(&[Strawberry],Slice),Chopped(&[Apple],Slice)],[MIX,LAYER,LAYER,LAYER,PLATE]=>Dish(Recipe::FruitCake);
    BrownMutton:"加汤收干",Pan,[Chopped(&[Mutton],Dice),Chopped(&[Carrot],Dice),Chopped(&[Onion],Dice),SALT,OIL],
        [step(HeatMedium,0,&[]),step(Add,7000,inputs![raw(super::menu::STOCK,1)]),step(Take,8000,&[])]=>Intermediate(State::ShepherdFilling);
    TopWithMash:"铺肉覆薯泥",Table,[Ready(State::ShepherdFilling),raw(&[MashedPotatoes],2)],[LAYER,SHAPE,step(Take,0,&[])]=>Intermediate(State::ShepherdPieRaw);
    BakeMash:"中档烤派",Oven,[Ready(State::ShepherdPieRaw)],[step(Bake,0,&[]),step(Serve,20000,&[])]=>Dish(Recipe::ShepherdsPie);
    RollPizza:"擀披萨底",Rolling,[raw(&[RisenDough],1)],[SHAPE,step(Take,0,&[])]=>Intermediate(State::PizzaRound);
    TopPizza:"抹酱铺料",Table,[Ready(State::PizzaRound),Chopped(&[WhiteMushroom],Slice),Chopped(&[CookedHam],Slice),raw(&[AgedCheese],1),spice(&[TomatoSauce],false),OIL],
        [step(Brush,0,&[]),LAYER,LAYER]=>Intermediate(State::PizzaRaw);
    BakePizza:"高档烤披萨",Oven,[Ready(State::PizzaRaw)],[step(BakeHigh,0,&[]),step(Serve,17000,&[])]=>Dish(Recipe::Pizza);

    ThinSheet:"擀薄皮",Rolling,[Ready(State::Sheet)],[SHAPE,step(Take,0,&[])]=>Intermediate(State::ThinSheet);
    SealDumplings:"包馅封口",Table,[Ready(State::ThinSheet),Ready(State::AspicFilling)],[SHAPE,step(Take,0,&[])]=>Intermediate(State::SealedDumplings);
    SteamDumplings:"上汽蒸包",Steam,[Ready(State::SealedDumplings),raw(&[BoiledWaterCup],2)],[step(HeatHigh,0,&[]),step(Steam,3000,&[]),step(Serve,18000,&[])]=>Dish(Recipe::SoupDumplings);
    LayerScallions:"抹葱油卷叠",Rolling,[Ready(State::Sheet),spice(&[ScallionOil],false),spice(&[SpringOnion],false),SALT],[step(Brush,0,&[]),LAYER]=>Intermediate(State::ScallionRoll);
    FlattenRoll:"压平饼坯",Rolling,[Ready(State::ScallionRoll)],[SHAPE,step(Take,0,&[])]=>Intermediate(State::PancakeRaw);
    FryPancake:"中火翻烙",Pan,[Ready(State::PancakeRaw)],[step(HeatMedium,0,&[]),step(Turn,0,&[]),step(Serve,0,&[])]=>Dish(Recipe::ScallionPancake);
    FryMince:"炒肉臊",Pan,[raw(&[MincedPork],1)],[step(HeatMedium,0,&[]),step(Add,5000,inputs![spice(&[SoyBeanPaste],false)]),step(Take,4000,&[])]=>Intermediate(State::MeatCrumbles);
    SeasonBowl:"调红油碗底",Table,[spice(&[ChiliOil],false),SOY],[MIX]=>Intermediate(State::SeasonedBowl);
    DanDan:"拌汁铺臊",Table,[Ready(State::SeasonedBowl),Ready(State::BoiledNoodles),Ready(State::MeatCrumbles),spice(&[ChiliOil],false),ONION],[MIX,LAYER,PLATE]=>Dish(Recipe::DanDanNoodles);
    SlowSauce:"熬肉酱",Pan,[raw(&[MincedPork],1),OIL],[step(HeatMedium,0,&[]),step(HeatLow,5000,inputs![spice(&[SoyBeanPaste],false),WATER]),step(Take,12000,&[])]=>Intermediate(State::BeanMeatSauce);
    PlateSauce:"浇酱分放菜码",Table,[Ready(State::BoiledNoodles),Ready(State::BeanMeatSauce),Chopped(&[Cucumber],Shred),Chopped(&[Carrot],Shred)],[LAYER,LAYER,PLATE]=>Dish(Recipe::ZhajiangNoodles);
    HeatOil:"热花生油",Pan,[spice(&[PeanutOil],false)],[step(HeatHigh,0,&[]),step(Take,6000,&[])]=>Intermediate(State::HotOil);
    TopNoodles:"铺蒜椒葱",Table,[Ready(State::BoiledWideNoodles),Chopped(&[Garlic],Dice),Chopped(&[DriedChili],Dice),ONION],[LAYER]=>Intermediate(State::ToppedNoodles);
    Splash:"泼油调味",Table,[Ready(State::ToppedNoodles),Ready(State::HotOil),VINEGAR,SALT],[MIX,PLATE]=>Dish(Recipe::OilSplashedNoodles);
    BoilWide:"煮宽面",Stew,[Ready(State::WideNoodles),raw(&[BoiledWaterCup],2)],[step(HeatHigh,0,&[]),step(Take,10000,&[])]=>Intermediate(State::BoiledWideNoodles);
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
            Pan | Skewers => super::Technique::Turning,
            Stew | Steam | Oven => super::Technique::Heat,
            Board => super::Technique::Cutting,
            Table | Rolling | Basin => super::Technique::Assembly,
        }
    }
    pub fn initial_vessel(self, load: &[Input]) -> Option<Item> {
        match self {
            Self::WhiskEgg | Self::BeatEgg
                if !load
                    .iter()
                    .any(|i| matches!(i, Input::Ready(State::PlainEgg))) =>
            {
                Some(Bowl)
            }
            Self::Caramel => Some(Ramekin),
            Self::SeasonBowl => Some(Bowl),
            Self::BakeCake
            | Self::BakeMash
            | Self::BakePizza
            | Self::BakeCheese
            | Self::BakePie => Some(BakingTray),
            _ => None,
        }
    }
    pub const fn total_heat_ms(self) -> u32 {
        match self {
            Self::Sear => 31500,
            Self::Glaze => 10000,
            Self::FryTofu | Self::FryPancake => 14000,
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
