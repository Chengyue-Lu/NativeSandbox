//! Source cues live on the open cookbook. No world toast or task flag.
//! Special cases describe forms that share an inventory ID and those where
//! the acquisition step is not captured by a prep recipe.
use super::*;

pub(super) fn source(item: Item, origin: Option<Item>) -> Option<String> {
    use Item::*;
    let text = match item {
        DriedFruit if origin == Some(Apple) => "苹果树低枝摘果，挂晾晒架晒干。",
        DriedFruit if origin == Some(Strawberry) => "草莓挂晾晒架晒干。苹果干不能替代。",
        RoastedMeat if origin == Some(Beef) => "用牛肉熬牛高汤，同时取出熟牛肉。",
        RoastedFish => "淡水鱼在营火烤架上烤熟。",
        BoiledEgg => "鸡蛋和一杯熟水入煮锅，中火煮熟。",
        Wheat => "收整捆小麦，脱粒后手筛或风选。",
        Bean => "菜豆留到成熟后收获。",
        TenderBeanPod => "菜豆尚嫩时空手摘荚。",
        Apple => "在结果的苹果树低枝对准熟果采摘。",
        Rice => "在水边采野生稻种，再种稻收谷。",
        Cumin => "草甸、灌丛采种，栽培后收获。",
        StarAnise => "在林地或河岸找八角，采种后栽培。",
        Ginger => "河岸采姜种，栽培后收获。",
        WhiteMushroom => "林地找白蘑菇，也能采种栽培。",
        Chili => "灌丛采辣椒种，栽培后收获。",
        SpringOnion | Garlic => "草甸或林地采种，栽培后收获。",
        ChickenLeg => "在切配板上分切生鸡肉。",
        Beef | Mutton | RawChicken | Pork => "圈养成畜取胴体，上屠宰架分切。",
        MilkCup => "手持空杯对产奶牛挤奶。",
        Egg => "供养圈内母鸡，在鸡窝收蛋。",
        Fish => "用石鱼叉捕淡水鱼。净整鱼与鱼片分别加工。",
        FineFlour => "水力石磨磨麦，粗麦粉再过粉筛。",
        BoiledWaterCup => "木杯取水，营火烧开或陶锅煮水分装。",
        PeanutOil => "木榨配滤布，四份花生、一个空杯。",
        RenderedAnimalOil => "屠宰得动物脂肪，陶锅炼油后用杯接取。",
        RawSugar => "甘蔗用木榨取汁，再用陶锅熬糖。",
        FineSalt => "含盐沙上筛得粗盐，陶锅加水煮收。",
        CoarseSalt => "采含盐沙，装皮筛网过筛。",
        RiceWine => "酿造大桶装稻米、熟水和酒曲。",
        LightRiceVinegar => "料酒加酒曲和熟水开酿，初成即取清香醋。",
        AgedRiceVinegar => "清香米醋留在大桶，继续酿造。",
        SoyBeanPaste => "大豆、细粉、精盐、熟水和酒曲入酿造桶。",
        SoySauce => "酿造桶做酱油，较豆酱多一杯水，另备滤布。",
        CurryPowder => "水力石磨依次放孜然、干姜、鲜辣椒。",
        DriedChili | DriedGinger => "采下后挂晾晒架，干透再取。",
        PotatoSlurry | SoySlurry => "水力石磨接水，放原料和空碗湿磨。",
        SlakedLime => "石灰岩经大陶窑烧成生石灰，高级台加水消化。",
        Tofu => "豆浆用盐卤点凝，压模器配滤布压成。",
        CenturyEgg => "鸡蛋、精盐、熟石灰和筛净黏土入发酵容器。",
        PotatoStarch => "马铃薯湿磨成浆，压模器配滤布取粉。",
        FilterCloth => "棉铃去籽，手纺织布，用石刀裁滤布。",
        StockJelly => "高汤或肉汤放在熟成架，冷凝后取用。",
        AgedCheese => "鲜奶酪留在熟成架两日。",
        FreshCheese => "牛奶配滤布，在装锅灶上加热。",
        RisenDough => "直接面团可自然发酵，半发面也能续发。",
        MashedPotatoes => "先烤马铃薯，在厨台捣泥，用碗盛出。",
        SaltedPork => "陶罐里用精盐腌猪肉。",
        CookedHam => "陶罐里用精盐腌猪肉，装煎盘的灶上煎熟。",
        CookedRice => "稻米加水，用营地陶锅煮成白饭。",
        FishSoup | MeatSoup => "鱼肉或畜肉加水，在陶锅煮汤。",
        Bread => "细粉加水做小麦面团，砖炉或厨房烤炉烤熟。",
        BakingTray | Ramekin | DinnerPlate => "筛净黏土在切配板塑坯，晾干后用窑烧制。",
        _ => {
            if let Some(crop) = engine_core::CropKind::ALL
                .into_iter()
                .find(|c| c.produce() == item)
            {
                return Some(format!("野外采种，种植后收获{}。", name(crop.produce())));
            }
            if let Some(p) =
                kitchen::PrepRecipe::all().find(|p| p.product() == item && !p.is_continuation())
            {
                let inputs = p
                    .ingredients()
                    .map(|(i, n)| format!("{}×{n}", name(i)))
                    .collect::<Vec<_>>()
                    .join("、");
                let site = if p.fixture() == kitchen::Fixture::Grill {
                    "煎盘"
                } else {
                    p.fixture().label()
                };
                return Some(format!("{site} · {inputs}"));
            }
            return None;
        }
    };
    Some(text.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_specialty_inputs_have_a_source_in_the_open_book() {
        let mut missing = Vec::new();
        for r in kitchen::advanced() {
            for n in r.definition().needs {
                for &item in n.options {
                    if source(item, n.origin).is_none() {
                        missing.push(item);
                    }
                }
            }
        }
        assert!(missing.is_empty(), "missing cookbook sources {missing:?}");
    }
}
