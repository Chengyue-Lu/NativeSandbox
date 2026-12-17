//! T1 positions from the design team's kitchen chapter. Recipe eligibility
//! and completion are always queried from the running game.
use super::*;
use Item::*;
use engine_core::kitchen::{self as k, Award, Progress, Recipe, Technique};

struct Node {
    title: &'static str,
    icon: Item,
    point: [f32; 2],
    parent: Option<usize>,
    also_from: &'static [usize],
    desc: &'static str,
    goal: &'static str,
}
struct Star {
    r: Recipe,
    point: [f32; 2],
    family: &'static str,
}
struct Everyday {
    item: Item,
    station: &'static str,
    needs: &'static str,
    leads: &'static str,
}
#[rustfmt::skip]
const NODES:&[Node]=&[
Node{title:"厨台",icon:KitchenTable,point:[0.,0.],parent:None,also_from:&[],desc:"连接厨具，调拌、装配和出餐。",goal:"放好一座完整的双格厨台。"},
Node{title:"食谱制作",icon:KitchenCookbook,point:[0.,-144.],parent:Some(0),also_from:&[],desc:"副手查料，可将菜谱发给厨台作备忘。日常做菜可直接投料。",goal:"八张纸和一支炭笔装订成书。"},
Node{title:"操作台面",icon:KitchenCounter,point:[-176.,0.],parent:Some(0),also_from:&[],desc:"侧接台面可放厨具。抽屉台面扩充暂存，厨柜独立收纳。",goal:"接入任一台面，包括抽屉台面和厨柜。"},
Node{title:"日常出餐",icon:GrainBeanBowl,point:[-176.,-144.],parent:Some(0),also_from:&[],desc:"任选一道厨房日常菜。",goal:"十二道日常菜，亲手做好任意一道。"},
Node{title:"厨柜",icon:KitchenCabinet,point:[-288.,-192.],parent:Some(2),also_from:&[],desc:"上面承托厨具，柜内独立收纳。",goal:"接通一件厨柜。"},
Node{title:"厨房置物",icon:KitchenCombinedRack,point:[-288.,-320.],parent:Some(4),also_from:&[2],desc:"在调料架用空玻璃瓶点同种液体调料，每瓶最多 16 份。",goal:"接入调料架、餐具架或厨房置物架。"},
Node{title:"切配板",icon:KitchenPrepBoard,point:[-352.,0.],parent:Some(2),also_from:&[],desc:"切料、改刀，备好肉菜就能卷饼。",goal:"把厨房切配板放在已接通的台面上。"},
Node{title:"切配",icon:StoneKnife,point:[-528.,0.],parent:Some(6),also_from:&[],desc:"切片、切丝、切丁节拍不同。累计三次完美切配可在日常简化操作。",goal:"在切配板通过一次独立练习。"},
Node{title:"和面盆",icon:KitchenMixingBowl,point:[-432.,-192.],parent:Some(2),also_from:&[],desc:"拌粉水，做面团或糕糊。",goal:"和面盆通过下方台面接入。"},
Node{title:"揉面板",icon:KitchenRollingBoard,point:[-592.,-192.],parent:Some(2),also_from:&[],desc:"擀皮、拉面，也能练习成形。",goal:"揉面板通过下方台面接入。"},
Node{title:"手工面",icon:HandmadeNoodles,point:[-592.,-320.],parent:Some(9),also_from:&[6],desc:"用揉面板切面，领取手工面。",goal:"亲手制出一份手工面。"},
Node{title:"装锅灶",icon:KitchenBoilingPot,point:[-176.,160.],parent:Some(0),also_from:&[],desc:"厨房灶装上煮锅，可再接蒸屉。燃料按燃烧时间消耗。",goal:"接入一座装锅的厨房灶。"},
Node{title:"蒸屉",icon:KitchenSteamer,point:[-320.,304.],parent:Some(11),also_from:&[],desc:"给炖煮灶添一层蒸屉。",goal:"在接通的炖煮灶装上蒸屉。"},
Node{title:"控火",icon:KitchenStove,point:[-368.,160.],parent:Some(11),also_from:&[14, 18],desc:"调档、保温，再按时取出。",goal:"在任一可练控火的热工位通过练习。"},
Node{title:"厨房灶",icon:KitchenStove,point:[0.,176.],parent:Some(0),also_from:&[],desc:"灶上可装煮锅、平煎盘或串烤架。空闲时潜行使用可取下附件。",goal:"接入一座厨房灶。"},
Node{title:"平煎盘",icon:KitchenFryingPan,point:[-144.,320.],parent:Some(14),also_from:&[],desc:"煎锅贴或肉饼。",goal:"在接通的厨房灶装上平煎盘。"},
Node{title:"串烤架",icon:KitchenSkewers,point:[144.,320.],parent:Some(14),also_from:&[],desc:"按位置翻串，给羊肉上色。",goal:"在接通的厨房灶装上串烤架。"},
Node{title:"翻动",icon:KitchenFryingPan,point:[0.,352.],parent:Some(14),also_from:&[],desc:"跟着节拍翻面或翻串。",goal:"在装有煎盘或串架的灶上通过翻动练习。"},
Node{title:"厨房烤炉",icon:KitchenOven,point:[176.,160.],parent:Some(0),also_from:&[],desc:"烤面包，也能在做菜时复烤。",goal:"把厨房烤炉接入厨台。"},
Node{title:"成形装配",icon:Potstickers,point:[176.,0.],parent:Some(0),also_from:&[],desc:"按序叠料，蓄力压制，再拖放到位。",goal:"从厨台的装配区或揉面板通过独立练习。"},
Node{title:"发酵容器",icon:KitchenFermenter,point:[256.,-160.],parent:Some(0),also_from:&[],desc:"养酵种、制酿引，也能发酸菜。",goal:"放好一只发酵容器或用它完成加工。"},
Node{title:"酿造大桶",icon:KitchenBrewery,point:[480.,-160.],parent:Some(0),also_from:&[],desc:"用酿引制酒、醋、酱与酱油。",goal:"放好一只酿造大桶或用它完成加工。"},
Node{title:"米醋",icon:LightRiceVinegar,point:[608.,-160.],parent:Some(21),also_from:&[],desc:"用料酒酿成清香或醇厚米醋。",goal:"亲手酿出任一种米醋。"},
Node{title:"熟成架",icon:KitchenAgingRack,point:[160.,-320.],parent:Some(0),also_from:&[],desc:"六格独立计时。鲜奶酪熟成两天，高汤或肉汤可同时冷凝成汤冻。",goal:"放好熟成架或用它完成加工。"},
Node{title:"压模器",icon:KitchenTofuPress,point:[352.,-320.],parent:Some(0),also_from:&[],desc:"压制豆腐，也能从薯浆分出淀粉。",goal:"放好压模器或用它完成加工。"},
Node{title:"豆腐制作",icon:Tofu,point:[544.,-320.],parent:Some(24),also_from:&[],desc:"亲手做出第一块豆腐。",goal:"亲手用压模器制出豆腐。"},
Node{title:"餐桌",icon:KitchenDiningTable,point:[-176.,-304.],parent:Some(3),also_from:&[],desc:"名菜可分两份，取走一份后盘中减量。完美菜可另摆永久陈列。",goal:"放好餐桌或在桌上摆出一份真菜。"},
];
#[rustfmt::skip]
const STARS:&[Star]=&[
Star{r:Recipe::EightTreasureCongee,point:[103.0,-96.99],family:"粥类"},
Star{r:Recipe::ClaypotRice,point:[206.0,-0.0],family:"米饭"},
Star{r:Recipe::CuminLamb,point:[103.0,96.99],family:"牛羊肉"},
Star{r:Recipe::ScallionPancake,point:[-103.0,96.99],family:"面点"},
Star{r:Recipe::CenturyEggTofu,point:[-206.0,0.0],family:"豆制品"},
Star{r:Recipe::TofuSoup,point:[-103.0,-96.99],family:"豆制品"},
Star{r:Recipe::CenturyEggPorkCongee,point:[36.67,-222.65],family:"粥类"},
Star{r:Recipe::YellowBraisedChicken,point:[241.48,-154.75],family:"鸡肉"},
Star{r:Recipe::RedBraisedPork,point:[333.3,-14.45],family:"猪肉"},
Star{r:Recipe::CaramelPudding,point:[-305.84,90.03],family:"甜品"},
Star{r:Recipe::HomestyleTofu,point:[-320.57,-62.88],family:"豆制品"},
Star{r:Recipe::PickledCabbageFish,point:[-185.31,-186.36],family:"鱼类"},
Star{r:Recipe::HainanChickenRice,point:[0.0,-336.0],family:"米饭"},
Star{r:Recipe::TomatoBeefBrisket,point:[250.5,-290.98],family:"牛羊肉"},
Star{r:Recipe::SoupDumplings,point:[250.5,290.98],family:"面点"},
Star{r:Recipe::Cheesecake,point:[0.0,336.0],family:"甜品"},
Star{r:Recipe::SushiPlatter,point:[-250.5,290.98],family:"米饭"},
Star{r:Recipe::SteamedFish,point:[-433.88,168.0],family:"鱼类"},
Star{r:Recipe::SweetSourFish,point:[-501.0,0.0],family:"鱼类"},
Star{r:Recipe::BeefCurryRice,point:[-130.32,-439.39],family:"米饭"},
Star{r:Recipe::SweetSourRibs,point:[130.32,-439.39],family:"猪肉"},
Star{r:Recipe::Burger,point:[555.42,248.9],family:"西式料理"},
Star{r:Recipe::ShepherdsPie,point:[371.12,372.5],family:"西式料理"},
Star{r:Recipe::ApplePie,point:[130.32,439.39],family:"甜品"},
Star{r:Recipe::FruitCake,point:[-130.32,439.39],family:"甜品"},
Star{r:Recipe::Pizza,point:[-371.12,372.5],family:"西式料理"},
Star{r:Recipe::PanFriedBuns,point:[-555.42,248.9],family:"面点"},
Star{r:Recipe::OilSplashedNoodles,point:[-655.16,87.4],family:"面条"},
Star{r:Recipe::ZhajiangNoodles,point:[-655.16,-87.4],family:"面条"},
Star{r:Recipe::DanDanNoodles,point:[-555.42,-248.9],family:"面条"},
Star{r:Recipe::LanzhouBeefNoodles,point:[-371.12,-372.5],family:"面条"},
];
#[rustfmt::skip]
const FOOD:&[Everyday]=&[
Everyday{item:RoastedMeat,station:"营火烤架",needs:"畜禽肉或分切肉",leads:"麦饼卷熟肉"},
Everyday{item:RoastedFish,station:"营火烤架",needs:"整鱼或鱼片",leads:"寿司拼盘"},
Everyday{item:RoastedEgg,station:"营火烤架",needs:"鸡蛋",leads:""},
Everyday{item:BakedPotato,station:"营火烤架",needs:"马铃薯",leads:"马铃薯泥、谷薯脆饼"},
Everyday{item:Porridge,station:"陶锅",needs:"小麦、水",leads:""},
Everyday{item:CookedRice,station:"陶锅",needs:"稻米、水",leads:"谷豆菜碗、寿司拼盘、扬州炒饭、谷薯脆饼"},
Everyday{item:MeatSoup,station:"陶锅",needs:"牛、羊、猪或鸡肉和水",leads:"小笼包、生煎包"},
Everyday{item:FishSoup,station:"陶锅",needs:"鱼肉、卷心菜、水",leads:""},
Everyday{item:DriedVegetables,station:"晾架",needs:"胡萝卜或卷心菜",leads:""},
Everyday{item:DriedFruit,station:"晾架",needs:"苹果或草莓",leads:"八宝粥"},
Everyday{item:SaltedPork,station:"小陶罐",needs:"猪肉、精盐",leads:"熟火腿"},
Everyday{item:PickledCabbage,station:"小陶罐",needs:"卷心菜、精盐",leads:""},
Everyday{item:Flatbread,station:"营火烤架",needs:"粗麦粉、水",leads:"麦饼卷熟肉"},
Everyday{item:Bread,station:"砖炉或厨房烤炉",needs:"小麦面团",leads:"果酱面包、汉堡、奶酪蛋糕"},
Everyday{item:StrawberryPastry,station:"砖炉或厨房烤炉",needs:"草莓点心坯",leads:""},
Everyday{item:GrainPotatoCrisp,station:"独立砖炉",needs:"细粉、白饭、烤马铃薯各一份",leads:""},
Everyday{item:CrispMixedBeans,station:"独立砖炉",needs:"大豆和菜豆各一份，先在厨台配成双豆烘料",leads:""},
Everyday{item:DriedVegetableMushrooms,station:"独立砖炉",needs:"胡萝卜、卷心菜、番茄、黄瓜、洋葱、白蘑菇",leads:"鱼汤"},
Everyday{item:SugaredStrawberries,station:"小陶罐",needs:"草莓、粗糖",leads:"果酱面包"},
Everyday{item:JamBread,station:"厨台",needs:"面包和浓果膏各一份",leads:""},
Everyday{item:FreshCheese,station:"陶锅或厨房煮锅",needs:"牛奶一杯、滤布",leads:"干酪、奶酪蛋糕、水果蛋糕"},
Everyday{item:GrainBeanBowl,station:"原料与工位",needs:"白饭×1、干菜豆×1、胡萝卜或卷心菜×1、熟水×1、盐×1，碗×1。切配板、炖煮灶。",leads:""},
Everyday{item:MeatWrap,station:"原料与工位",needs:"麦饼×1、烤肉片或熟鸡丝×1、卷心菜或黄瓜×1。浸熟鸡腿或白切鸡可拆丝。切配板、厨台装配区。",leads:""},
Everyday{item:Potstickers,station:"原料与工位",needs:"直接面团×1、猪肉×1、卷心菜×1、熟水×1、油×1、盐×1，姜×1可选。揉面板、切配板、煎烤灶（平煎盘），餐盘×1。",leads:""},
Everyday{item:WhiteCutChicken,station:"原料与工位",needs:"鸡腿肉×1、熟水×2、姜×1、葱×1、米醋×1、盐×1、植物油×1，餐盘×1。炖煮灶、切配板、厨台调拌区。",leads:"海南鸡饭、麦饼卷熟肉"},
Everyday{item:BeefPotatoStew,station:"原料与工位",needs:"牛肉×1、马铃薯×1、洋葱×1、牛高汤×2、盐×1，姜×1可选，碗×1。炖煮灶、切配板。",leads:"咖喱牛肉饭"},
Everyday{item:FreshFishPorridge,station:"原料与工位",needs:"稻米×1、熟水×3、净鱼肉×1、姜×1、盐×1，葱×1可选，碗×1。炖煮灶、切配板。",leads:""},
Everyday{item:MashedPotatoes,station:"原料与工位",needs:"烤马铃薯×1、碗×1。厨台捣泥区。",leads:"牧羊人派"},
Everyday{item:SeasonalFruitPlate,station:"原料与工位",needs:"苹果、草莓等已有可生食水果中任选两种，各×1，餐盘×1。切配板、厨台装配区。",leads:""},
Everyday{item:CucumberSalad,station:"原料与工位",needs:"黄瓜×1、盐×1、餐盘×1。切配板、厨台调拌区。调味可加蒜×1或清香米醋×1。",leads:""},
Everyday{item:BoiledEgg,station:"原料与工位",needs:"鸡蛋×1、熟水×1。炖煮灶。",leads:"寿司拼盘"},
Everyday{item:SteamedEgg,station:"原料与工位",needs:"鸡蛋×1、熟水×2、盐×1、葱×1、碗×1。厨台调拌区、炖煮灶（装蒸屉）。",leads:""},
Everyday{item:MushroomSoup,station:"原料与工位",needs:"白蘑菇×1、卷心菜×1、熟水×2、盐×1、碗×1。炖煮灶。",leads:""},
Everyday{item:CookedHam,station:"厨房灶与平煎盘",needs:"咸肉",leads:"煲仔饭、扬州炒饭、披萨"},
Everyday{item:AgedCheese,station:"熟成架",needs:"鲜奶酪，熟成两天",leads:"披萨"},
Everyday{item:Tofu,station:"厨房煮锅和压模器",needs:"豆浆×2、盐卤×1，凝乳后配滤布压制",leads:"皮蛋豆腐、家常豆腐、豆腐汤、麻婆豆腐"},
Everyday{item:CenturyEgg,station:"发酵容器",needs:"鸡蛋×2、精盐×1、熟石灰×1、筛净黏土×1",leads:"皮蛋瘦肉粥、皮蛋豆腐"},
Everyday{item:FermentedCabbage,station:"发酵容器",needs:"卷心菜×2、精盐×1",leads:"酸菜鱼"},
];

const TABS: [&str; 4] = ["厨房与技法", "名菜星图", "日常食录", "成就"];
#[derive(Default)]
pub(crate) struct Page {
    tab: usize,
    selection: [usize; 4],
    sheet: usize,
    known: u32,
    views: [Option<([f32; 2], f32)>; 2],
    star_read: usize,
    accessible: u64,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Pick {
    Tab(usize),
    Select(usize),
    Next,
    Previous,
    Reset,
}
impl Page {
    pub(super) fn sync(&mut self, p: &Progress) {
        self.accessible = STARS
            .iter()
            .enumerate()
            .filter(|(_, s)| p.check_recipe(s.r).is_ok())
            .fold(0, |b, (i, _)| b | (1 << i));
        self.known = 0;
        for i in 0..NODES.len() {
            if done(p, i) {
                self.known |= 1 << i;
            }
        }
    }
    fn shown(&self, i: usize) -> bool {
        let node = &NODES[i];
        let known = |index: usize| self.known & (1 << index) != 0;
        known(i) || node.parent.is_none_or(known) || node.also_from.iter().copied().any(known)
    }
}
fn done(p: &Progress, i: usize) -> bool {
    match i {
        0 => true,
        1 => p.has_made(KitchenCookbook),
        2 => [KitchenCounter, KitchenCounterDrawer, KitchenCabinet]
            .iter()
            .any(|&v| p.seen_equipment(v)),
        3 => Recipe::ALL
            .iter()
            .any(|&r| r.definition().perfect_ms.is_none() && p.dish(r).cooked > 0),
        5 => [KitchenSpiceRack, KitchenDishRack, KitchenCombinedRack]
            .iter()
            .any(|&v| p.seen_equipment(v)),
        7 => p.mastered(Technique::Cutting),
        10 => p.made_product_line(HandmadeNoodles),
        13 => p.mastered(Technique::Heat),
        17 => p.mastered(Technique::Turning),
        19 => p.mastered(Technique::Assembly),
        22 => p.has_made(LightRiceVinegar) || p.has_made(AgedRiceVinegar),
        25 => p.made_product_line(Tofu),
        _ => p.seen_equipment(NODES[i].icon),
    }
}
pub(crate) fn pick(v: &mut View, p: Pick, player: &Survival, game: &Game) {
    let st = &mut v.kitchen;
    match p {
        Pick::Tab(t) => {
            if st.tab < 2 {
                st.views[st.tab] = Some((v.center, v.zoom));
            }
            st.tab = t;
            if t == 1 {
                st.star_read = k::advanced()
                    .filter(|&r| player.chef_progress().check_recipe(r).is_ok())
                    .count();
            }
            (v.center, v.zoom) = st.views.get(t).copied().flatten().unwrap_or(([0.; 2], 1.));
        }
        Pick::Select(i) => st.selection[st.tab] = i,
        Pick::Reset => {
            v.center = [0.; 2];
            v.zoom = 1.;
        }
        Pick::Next => {
            let (_, missing) = gaps(
                Award::ALL[st.selection[3]],
                player.chef_progress(),
                player,
                game,
            );
            st.sheet = (st.sheet + 1).min(missing.len().saturating_sub(1) / 6);
            return;
        }
        Pick::Previous => {
            st.sheet = st.sheet.saturating_sub(1);
            return;
        }
    }
    st.sheet = 0;
}
fn name(item: Item) -> &'static str {
    crate::catalog_data::chinese_name(item).unwrap_or_else(|| item.label())
}
fn requirements(r: Recipe, p: &Progress) -> Vec<&'static str> {
    let mut req: Vec<_> = r
        .definition()
        .techniques
        .iter()
        .filter(|&&t| !p.mastered(t))
        .map(|t| t.label())
        .collect();
    if let Some(i) = r.product_line().filter(|&i| !p.made_product_line(i)) {
        req.push(if i == Tofu {
            "豆腐制作"
        } else {
            "手工面"
        });
    }
    req
}
struct Frame {
    chart: Rect,
    side: Rect,
    s: f32,
}
impl Frame {
    fn new(l: &Layout) -> Self {
        let [x, y, w, h] = l.board;
        let s = l.scale;
        let sidebar = (219. * s).min(w * 0.34);
        let chart = [x + 9. * s, y + 49. * s, w - sidebar - 27. * s, h - 62. * s];
        Self {
            chart,
            side: [x + w - sidebar - 10. * s, chart[1], sidebar, chart[3]],
            s,
        }
    }
    fn tab(&self, i: usize) -> Rect {
        let [x, y, w, _] = self.chart;
        let stride = (w / 4.).min(112. * self.s);
        [
            x + i as f32 * stride,
            y - 38. * self.s,
            stride - 5. * self.s,
            28. * self.s,
        ]
    }
    fn reset(&self) -> Rect {
        let [x, y, w, _] = self.side;
        [
            x + w - 62. * self.s,
            y - 38. * self.s,
            62. * self.s,
            28. * self.s,
        ]
    }
    fn scale(&self, tab: usize) -> f32 {
        // Leave physical space for a card's label at the bottom edge even
        // at large UI scales. A single scale preserves both axes.
        let [w, h] = if tab == 0 {
            [1216., 640.]
        } else {
            [1311., 879.]
        };
        let available = [self.chart[2] - 6. * self.s, self.chart[3] - 32. * self.s];
        let scale = (available[0] / (w + 76.)).min(available[1] / (h + 76.));
        scale
            .min((available[0] - 17. * self.s) / w)
            .min((available[1] - 17. * self.s) / h)
            .max(0.001)
    }
    fn node(&self, v: &View, point: [f32; 2]) -> Rect {
        let mid = center(self.chart);
        let scale = self.scale(v.kitchen.tab) * v.zoom;
        let span = (scale * 76.).clamp(17. * self.s, 51. * self.s);
        let pos = |i: usize| mid[i] + (point[i] + v.center[i]) * scale - span / 2.;
        [pos(0), pos(1), span, span]
    }
    fn fits(&self, [x, y, w, h]: Rect) -> bool {
        let [u, v, a, b] = self.chart;
        x > u && y > v && x + w < u + a && y + h + 14. * self.s < v + b
    }
    fn list(&self, tab: usize, i: usize) -> Rect {
        let [x, y, w, h] = self.chart;
        let (cols, rows) = if tab == 2 { (4, 10) } else { (2, 4) };
        let cw = w / cols as f32;
        let ch = h / rows as f32;
        [
            x + (i % cols) as f32 * cw,
            y + (i / cols) as f32 * ch,
            cw - 4. * self.s,
            ch - 4. * self.s,
        ]
    }
    fn action(&self, i: usize) -> Rect {
        let [x, y, w, h] = self.side;
        let a = (w - 24. * self.s) / 2.;
        [
            x + 10. * self.s + i as f32 * (a + 4. * self.s),
            y + h - 39. * self.s,
            a,
            26. * self.s,
        ]
    }
    fn locate(&self, v: &View, cursor: PhysicalPosition<f64>) -> Option<usize> {
        let tab = v.kitchen.tab;
        let count = [NODES.len(), STARS.len(), FOOD.len(), Award::ALL.len()][tab];
        (0..count).find(|&i| match tab {
            0 if !v.kitchen.shown(i) => false,
            0 | 1 => {
                let rect = self.node(
                    v,
                    if tab == 0 {
                        NODES[i].point
                    } else {
                        STARS[i].point
                    },
                );
                self.fits(rect) && inside(rect, cursor)
            }
            _ => inside(self.list(tab, i), cursor),
        })
    }
}
pub(super) fn drag_scale(l: &Layout, v: &View) -> f32 {
    Frame::new(l).scale(v.kitchen.tab) * v.zoom
}
pub(super) fn graph_center(l: &Layout) -> [f32; 2] {
    center(Frame::new(l).chart)
}
pub(super) fn click(l: &Layout, v: &View, cursor: PhysicalPosition<f64>) -> Click {
    let f = Frame::new(l);
    let tab = v.kitchen.tab;
    for i in 0..4 {
        if inside(f.tab(i), cursor) {
            return Click::Chef(Pick::Tab(i));
        }
    }
    if tab < 2 && inside(f.reset(), cursor) {
        return Click::Chef(Pick::Reset);
    }
    if let Some(i) = f.locate(v, cursor) {
        return Click::Chef(Pick::Select(i));
    }
    if inside(f.chart, cursor) && tab < 2 {
        return Click::Pan;
    }
    let i = v.kitchen.selection[tab];
    if tab == 3 {
        if inside(f.action(0), cursor) {
            return Click::Chef(Pick::Previous);
        }
        if inside(f.action(1), cursor) {
            return Click::Chef(Pick::Next);
        }
    } else if inside(f.action(0), cursor) && (tab != 1 || v.kitchen.accessible & (1 << i) != 0) {
        let item = match tab {
            0 => NODES[i].icon,
            1 => STARS[i].r.definition().product,
            _ => FOOD[i].item,
        };
        return Click::Lookup(item);
    } else if tab == 1 && inside(f.action(1), cursor) {
        return Click::Chef(Pick::Tab(0));
    }
    Click::None
}
fn fit_text(c: &mut Canvas, rect: Rect, title: &str, color: [f32; 4]) {
    let [x, y, w, h] = rect;
    let t = c.fit_catalog_text(title, w);
    c.text(x, y + 0.5 * h - 5.8 * c.scale, &t, color);
}
fn chip(c: &mut Canvas, f: &Frame, rect: Rect, i: Item, title: &str, selected: bool, got: bool) {
    let [x, y, w, h] = rect;
    let s = f.s;
    c.guide_panel(
        rect,
        if selected {
            [0.085, 0.225, 0.215, 1.]
        } else {
            [0.034, 0.07, 0.104, 1.]
        },
        0.065,
    );
    let sz = (h - 6. * s).min(32. * s);
    c.catalog_icon([x + 5. * s, y + (h - sz) / 2., sz, sz], i);
    if got {
        c.rect(x, y, 2.5 * s, h, theme::COMPLETE);
    }
    fit_text(
        c,
        [x + sz + 9. * s, y, w - sz - 12. * s, h],
        title,
        if got { theme::COMPLETE } else { TEXT },
    );
}
fn route(c: &mut Canvas, f: &Frame, start: [f32; 2], end: [f32; 2], active: bool) {
    let Some([a, b]) = clipped_segment(f.chart, start, end) else {
        return;
    };
    let color = if active {
        theme::GOLD
    } else {
        [0.15, 0.31, 0.39, 1.]
    };
    connector(c, a, b, color, if active { 1.35 * f.s } else { 0.75 * f.s });
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    let len = dx.hypot(dy);
    if len > 38. * f.s {
        let tail = [a[0] + dx * 0.61, a[1] + dy * 0.61];
        let r = f.s * 5. / len;
        for slope in [-0.55, 0.55] {
            connector(
                c,
                tail,
                [
                    tail[0] - dx * r + dy * r * slope,
                    tail[1] - dy * r - dx * r * slope,
                ],
                color,
                f.s,
            );
        }
    }
}
fn constellation(
    c: &mut Canvas,
    l: &Layout,
    f: &Frame,
    v: &View,
    progress: &Progress,
    active: usize,
) {
    let tab = v.kitchen.tab;
    if tab == 0 {
        for (i, node) in NODES.iter().enumerate() {
            if let Some(from) = node.parent
                && v.kitchen.shown(i)
                && v.kitchen.shown(from)
            {
                route(
                    c,
                    f,
                    center(f.node(v, NODES[from].point)),
                    center(f.node(v, node.point)),
                    active == i || active == from,
                );
            }
        }
    } else {
        // The rings indicate complexity, never a prerequisite.
        for size in [1., 2., 3.] {
            let mut prev = None;
            for j in 0..=96 {
                let a = j as f32 * std::f32::consts::TAU / 96.;
                let p = center(f.node(v, [206. * size * a.cos(), 112. * size * a.sin()]));
                if let Some(last) = prev
                    && let Some([a, b]) = clipped_segment(f.chart, last, p)
                {
                    connector(c, a, b, [0.079, 0.155, 0.216, 1.], 0.52 * f.s);
                }
                prev = Some(p);
            }
        }
        let r = f.node(v, [0., 0.]);
        if f.fits(r) {
            c.catalog_icon(r, KitchenCookbook);
        }
    }
    let count = if tab == 0 { NODES.len() } else { STARS.len() };
    for i in 0..count {
        let (pt, title, icon, frame, got, star) = if tab == 0 {
            if !v.kitchen.shown(i) {
                continue;
            }
            let n = &NODES[i];
            (
                n.point,
                n.title,
                n.icon,
                match i {
                    0 => TaskFrame::Main,
                    7 | 13 | 17 | 19 | 10 | 25 => TaskFrame::Research,
                    _ => TaskFrame::Side,
                },
                done(progress, i),
                false,
            )
        } else {
            let n = &STARS[i];
            let d = n.r.definition();
            let state = progress.dish(n.r);
            if progress.check_recipe(n.r).is_err() && state.cooked == 0 {
                let r = f.node(v, n.point);
                if f.fits(r) {
                    let [x, y] = center(r);
                    let near = requirements(n.r, progress).len() == 1;
                    let size = if active == i {
                        5.
                    } else if near {
                        3.
                    } else {
                        1.8
                    } * f.s;
                    c.rect(
                        x - size,
                        y - size,
                        2. * size,
                        2. * size,
                        if near { theme::GOLD } else { MUTED },
                    );
                }
                continue;
            }
            (
                n.point,
                name(d.product),
                d.product,
                if state.first_perfect {
                    TaskFrame::Graduation
                } else {
                    TaskFrame::Side
                },
                state.cooked > 0,
                state.first_perfect,
            )
        };
        let rect = f.node(v, pt);
        if !f.fits(rect) {
            continue;
        }
        graph::draw_card(
            c,
            l,
            rect,
            (title, icon, frame),
            graph::CardState {
                active: i == active,
                bright: true,
                done: got,
                favorite: false,
                label_min_scale: 0.71,
            },
        );
        if star {
            let [x, y, w, _] = rect;
            let (cx, cy) = (x + w - 3. * f.s, y + 2. * f.s);
            let points: Vec<_> = (0..10)
                .map(|j| {
                    let r = f.s * if j % 2 == 0 { 6. } else { 2.75 };
                    let a = (j as f32 * 0.2 - 0.5) * std::f32::consts::PI;
                    [cx + r * a.cos(), cy + r * a.sin()]
                })
                .collect();
            c.polygon(&points, theme::GOLD);
        }
        c.scale = f.s;
    }
}

fn gaps(award: Award, log: &Progress, mode: &Survival, g: &Game) -> (usize, Vec<String>) {
    let all = |items: &[Item], got: &dyn Fn(Item) -> bool| {
        (
            items.len(),
            items
                .iter()
                .filter(|&&i| !got(i))
                .map(|&i| name(i).to_string())
                .collect(),
        )
    };
    match award {
        Award::Forager => all(k::RAW_FOOD, &|i| log.has_tasted(i)),
        Award::Carnivore => all(k::MEAT_MENU, &|i| log.has_made(i)),
        Award::Kitchen => all(k::REQUIRED_EQUIPMENT, &|i| log.best_kitchen().contains(&i)),
        Award::Practice => (
            Technique::ALL.len(),
            Technique::ALL
                .iter()
                .filter(|&&t| !log.mastered(t))
                .map(|t| t.label().into())
                .collect(),
        ),
        Award::Feast => {
            let present = mode.best_dining_tables(g.world()).0;
            (
                6,
                k::Course::ALL
                    .into_iter()
                    .filter(|c| !present.contains(c))
                    .map(|c| c.label().into())
                    .collect(),
            )
        }
        Award::EveryDish => all(&k::chef_menu().collect::<Vec<_>>(), &|i| log.has_made(i)),
        Award::Michelin | Award::Banquet => {
            let displayed = if award == Award::Banquet {
                mode.best_dining_tables(g.world()).1
            } else {
                vec![]
            };
            let missing = STARS
                .iter()
                .filter(|s| {
                    if award == Award::Michelin {
                        !log.dish(s.r).first_perfect
                    } else {
                        !displayed.contains(&s.r)
                    }
                })
                .map(|s| {
                    if log.check_recipe(s.r).is_ok() {
                        name(s.r.definition().product).into()
                    } else {
                        format!("{} · 待解锁", s.family)
                    }
                })
                .collect();
            (STARS.len(), missing)
        }
    }
}
pub(super) fn draw(
    c: &mut Canvas,
    l: &Layout,
    v: &View,
    g: &Game,
    cursor: Option<PhysicalPosition<f64>>,
) {
    let Some(mode) = g.survival() else { return };
    let p = mode.chef_progress();
    let f = Frame::new(l);
    let st = &v.kitchen;
    let tab = st.tab;
    let hover = cursor.and_then(|pt| f.locate(v, pt));
    let i = hover.unwrap_or(st.selection[tab]);
    let s = f.s;
    let unlocked = k::advanced().filter(|&r| p.check_recipe(r).is_ok()).count();
    let progress = match tab {
        0 => format!(
            "{} / {}",
            (0..NODES.len()).filter(|&i| done(p, i)).count(),
            NODES.len()
        ),
        1 => format!("已知 {unlocked} / {}", STARS.len()),
        2 => format!(
            "做过 {} / {}",
            FOOD.iter().filter(|e| p.has_made(e.item)).count(),
            FOOD.len()
        ),
        _ => format!("成就积分  {}", p.points()),
    };
    for (j, label) in TABS.iter().enumerate() {
        let n = unlocked.saturating_sub(st.star_read);
        let label = if j == 1 && tab != 1 && n > 0 {
            format!("{label} +{n}")
        } else {
            (*label).into()
        };
        button(c, f.tab(j), &label, j == tab);
    }
    let [bx, by, bw, bh] = f.side;
    fit_text(
        c,
        [bx, by - 38. * s, bw - 64. * s, 28. * s],
        &progress,
        theme::GOLD,
    );
    if tab < 2 {
        button(c, f.reset(), "全图", false);
    }
    let active = match tab {
        0 | 1 => {
            constellation(c, l, &f, v, p, i);
            true
        }
        2 => {
            for (j, e) in FOOD.iter().enumerate() {
                chip(
                    c,
                    &f,
                    f.list(tab, j),
                    e.item,
                    name(e.item),
                    j == i,
                    p.has_made(e.item),
                );
            }
            true
        }
        _ => {
            for (j, a) in Award::ALL.into_iter().enumerate() {
                let rect = f.list(tab, j);
                let item = [
                    Apple,
                    RoastedMeat,
                    KitchenTable,
                    StoneKnife,
                    KitchenDiningTable,
                    KitchenCookbook,
                    SushiPlatter,
                    FruitCake,
                ][j];
                let [x, y, w, h] = rect;
                let got = p.earned(a);
                c.guide_panel(
                    rect,
                    if i == j {
                        [0.045, 0.163, 0.172, 1.]
                    } else {
                        [0.028, 0.058, 0.098, 1.]
                    },
                    0.06,
                );
                let sz = (h - 22. * s).min(42. * s);
                c.catalog_icon([x + 10. * s, y + (h - sz) * 0.5, sz, sz], item);
                let x = x + sz + 17. * s;
                fit_text(
                    c,
                    [x, y + h / 2. - 19. * s, w - sz - 22. * s, 18. * s],
                    a.label(),
                    if got { theme::GOLD } else { TEXT },
                );
                fit_text(
                    c,
                    [x, y + h / 2. + 2. * s, w - sz - 22. * s, 18. * s],
                    &format!(
                        "{}  ·  {} 分",
                        if got { "已达成" } else { "进行中" },
                        a.points()
                    ),
                    if got { theme::COMPLETE } else { MUTED },
                );
            }
            false
        }
    };
    c.scale = s;
    c.guide_panel(f.side, [0.02, 0.046, 0.072, 1.], 0.07);
    let left = bx + 13. * s;
    let width = bw - 26. * s;
    let mut y = by + 14. * s;
    let mut say = |c: &mut Canvas, t: &str, color: [f32; 4]| {
        if y > by + bh - 61. * s {
            return;
        }
        y = wrapped(c, [left, y, width, 0.], t, color) + 7. * s;
    };
    match tab {
        0 => {
            let node = &NODES[i];
            say(c, node.title, theme::GOLD);
            say(
                c,
                if done(p, i) { "已完成" } else { "待完成" },
                if done(p, i) { theme::COMPLETE } else { MUTED },
            );
            say(c, node.desc, TEXT);
            if !done(p, i) {
                say(c, node.goal, TEXT);
            }
            if let Some(j) = node.parent {
                say(c, &format!("前序  {}", NODES[j].title), MUTED);
            }
            let next = NODES
                .iter()
                .filter(|n| n.parent == Some(i))
                .map(|n| n.title)
                .collect::<Vec<_>>();
            if !next.is_empty() {
                say(c, &format!("后续  {}", next.join("、")), ACTIVE);
            }
        }
        1 => {
            let star = &STARS[i];
            let r = star.r;
            let d = r.definition();
            let state = p.dish(r);
            let req = requirements(r, p);
            say(c, star.family, theme::GOLD);
            if !req.is_empty() {
                say(c, "未解锁", MUTED);
                say(c, &format!("尚缺  {}", req.join("、")), TEXT);
            } else {
                c.scale = 1.14 * s;
                say(c, name(d.product), TEXT);
                c.scale = s;
                say(
                    c,
                    &format!("出餐 {} 次  ·  享用 {} 次", state.cooked, state.eaten),
                    ACTIVE,
                );
                if let Some(ms) = state.best_perfect_ms {
                    say(
                        c,
                        &format!("完美  {:.2} 秒", ms as f32 / 1000.),
                        theme::GOLD,
                    );
                    say(c, "已解锁永久陈列", theme::COMPLETE);
                    if let Some(duration) = p.automation_ms(r) {
                        say(c, &format!("自动制作  {} 秒", duration / 1000), ACTIVE);
                    }
                } else {
                    say(
                        c,
                        &format!("完美时限  {} 秒", d.perfect_ms.unwrap() / 1000),
                        MUTED,
                    );
                }
                if let Some(effect) = k::Benefit::of(d.product) {
                    say(c, effect.label(), theme::GOLD);
                    say(c, effect.description(), TEXT);
                }
                let mut stations = vec![];
                for lane in d.lanes {
                    let kind = lane.site.item();
                    if !stations.contains(&kind) {
                        stations.push(kind);
                    }
                }
                say(
                    c,
                    &stations
                        .into_iter()
                        .map(name)
                        .collect::<Vec<_>>()
                        .join("、"),
                    MUTED,
                );
            }
            button(c, f.action(1), "看技法", false);
        }
        2 => {
            let e = &FOOD[i];
            say(c, name(e.item), theme::GOLD);
            say(
                c,
                if p.has_made(e.item) {
                    "已制作"
                } else {
                    "尚未制作"
                },
                ACTIVE,
            );
            say(c, e.station, MUTED);
            say(c, e.needs, TEXT);
            if !e.leads.is_empty() {
                say(c, &format!("可用于  {}", e.leads), ACTIVE);
            }
        }
        _ => {
            let a = Award::ALL[i];
            say(c, a.label(), theme::GOLD);
            say(c, a.description(), TEXT);
            let (total, missing) = gaps(a, p, mode, g);
            say(
                c,
                &format!(
                    "{} / {}  ·  {}",
                    total - missing.len(),
                    total,
                    if p.earned(a) { "已达成" } else { "尚缺" }
                ),
                ACTIVE,
            );
            let pages = missing.len().div_ceil(6).max(1);
            let page = if st.selection[3] == i {
                st.sheet.min(pages - 1)
            } else {
                0
            };
            for item in missing.iter().skip(page * 6).take(6) {
                say(c, item, MUTED);
            }
            if pages > 1 {
                button(c, f.action(0), "上一页", false);
                button(
                    c,
                    f.action(1),
                    &format!("{}/{}  下一页", page + 1, pages),
                    false,
                );
            }
        }
    }
    if active && (tab != 1 || p.check_recipe(STARS[i].r).is_ok()) {
        button(c, f.action(0), "查图鉴", false);
    }
    c.scale = s;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kitchen_chapter_matches_the_active_recipe_registry() {
        assert_eq!(STARS.len(), k::advanced().count());
        for r in k::advanced() {
            assert_eq!(STARS.iter().filter(|s| s.r == r).count(), 1);
        }
        assert_eq!(FOOD.len(), k::daily_food().count());
        for item in k::daily_food() {
            assert_eq!(FOOD.iter().filter(|f| f.item == item).count(), 1);
        }
        let mut page = Page::default();
        page.sync(&Progress::default());
        assert_eq!((0..NODES.len()).filter(|&i| page.shown(i)).count(), 12);
        for (i, n) in NODES.iter().enumerate() {
            if let Some(parent) = n.parent {
                page.known = 1 << parent;
                assert!(page.shown(i), "{}", n.title);
            }
        }
        assert!(
            NODES
                .iter()
                .enumerate()
                .skip(1)
                .all(|(i, n)| n.parent.is_some_and(|j| j < i))
        );
        assert_eq!(page.accessible, 0);
    }
    #[test]
    fn all_stars_have_unique_hit_targets_at_default_scale() {
        for size in [(960, 540), (1280, 720), (1920, 1080)] {
            let mut v = View::default();
            v.chapter = Chapter::Kitchen;
            v.kitchen.tab = 1;
            let f = Frame::new(&Layout::new(size));
            for (i, n) in STARS.iter().enumerate() {
                let [x, y] = center(f.node(&v, n.point));
                assert_eq!(
                    f.locate(&v, PhysicalPosition::new(x as f64, y as f64)),
                    Some(i),
                    "{} {size:?}",
                    n.family
                );
            }
        }
    }
}
