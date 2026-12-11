use engine_core::{StatusKind, Survival};

pub(super) struct StatusInfo {
    pub name: &'static str,
    pub tint: [f32; 4],
    pub trigger: &'static str,
    pub effect: &'static str,
    pub remedy: &'static str,
}

pub(super) fn info(kind: StatusKind) -> StatusInfo {
    use StatusKind::*;
    let (name, tint, trigger, effect, remedy) = match kind {
        Preview => ("测试状态", super::ACTIVE, "", "", ""),
        Tired => (
            "疲劳",
            [0.66, 0.71, 0.94, 1.0],
            "连续清醒累计达到 18 个游戏小时。",
            "移动与采掘变慢。继续清醒会进入精疲力尽。",
            "用草床休息。轻度疲劳可先睡 2 小时，疲劳积累较多时选 4 小时。",
        ),
        Exhausted => (
            "精疲力尽",
            [0.84, 0.64, 0.93, 1.0],
            "连续清醒累计达到 28 个游戏小时。",
            "移动与采掘进一步减慢。",
            "在草床上至少睡 4 小时。睡 2 小时只能缓解到疲劳，睡满 6 小时还能获得休息充分。",
        ),
        Wet => (
            "潮湿",
            [0.43, 0.71, 0.96, 1.0],
            "淋到雨，或整个人没入水中。",
            "体感温度下降 5°C，潮湿时一般寒冷也会累积感冒风险。",
            "先离水避雨。靠近点燃的火堆约 2.5 秒可晾干，夜间也有效。",
        ),
        Chilled => (
            "寒冷",
            [0.69, 0.83, 0.96, 1.0],
            "体感温度降到 4°C 或以下。",
            "饱和度和饱食度消耗加快。体感 -5°C 或以下时，干冷也会累积感冒风险。",
            "离水避雨，靠火晾干和取暖。体感升到 7°C 时解除寒冷。",
        ),
        Warm => (
            "温暖",
            [1.0, 0.69, 0.35, 1.0],
            "体感温度升到 24°C 或以上，例如靠近点燃的火堆。",
            "离水避雨后，温暖时约 10 秒晾干。火堆热量充足时再提速四倍。体感降到 21.5°C 时解除温暖。",
            "",
        ),
        ColdIllness => (
            "受寒生病",
            [0.80, 0.83, 0.57, 1.0],
            "湿冷或体感 -5°C 及以下的干冷累计 6 个游戏小时。潮湿且体感 0°C 或以下时累积加倍。",
            "持续 3 个游戏小时。移动变慢并周期性掉血，额外食物消耗可与寒冷叠加。",
            "避雨、靠火晾干。保持饱腹可减轻症状，病程到期后恢复。",
        ),
        WaterborneIllness => (
            "生水不适",
            [0.76, 0.81, 0.34, 1.0],
            "每次饮用生水都有 12% 概率触发，饱腹充足时降至 6%。",
            "持续 12 个游戏小时，期间会额外损失水分。",
            "改喝煮过的水，及时补水，等状态自行消退。出发前可备好熟水。",
        ),
        Saturated => (
            "饱腹充足",
            [0.93, 0.77, 0.38, 1.0],
            "饱食度已满，且饱和度达到 12。",
            "提高移动速度和跳跃高度，降低生水致病概率，并减轻受寒生病的症状。",
            "",
        ),
        Thirsty => (
            "口渴",
            [0.46, 0.75, 1.0, 1.0],
            "当前水分为 3 至 6 点。",
            "移动速度降低 10%。水分降至 2 点时进入脱水。",
            "喝熟水或吃能补水的食物，水分超过 6 点后解除。",
        ),
        Dehydrated => (
            "脱水",
            [1.0, 0.56, 0.40, 1.0],
            "当前水分为 2 点或更低。",
            "移动速度降低 20%，无法疾跑。",
            "喝熟水。一杯能补 8 点水分，超过 6 点即可解除口渴和脱水。",
        ),
        Malnourished => (
            "营养不足",
            [0.93, 0.73, 0.43, 1.0],
            "当前健康度不超过 6 点。",
            "采掘所需时间增加 15%，每次自然回血量减半。",
            "在背包悬停状态图标查看最缺的营养。按住 Shift 查看食物的详细补给，补足后健康度超过 6 点即可解除。",
        ),
        WellRested => (
            "休息充分",
            [0.60, 0.87, 1.0, 1.0],
            "在草床上完成一次足 6 个游戏小时的睡眠。",
            "接下来 6 个游戏小时内，采掘所需时间缩短约一成。",
            "",
        ),
    };
    StatusInfo {
        name,
        tint,
        trigger,
        effect,
        remedy,
    }
}

pub(super) fn detail(kind: StatusKind, player: &Survival) -> Option<String> {
    match kind {
        StatusKind::Thirsty | StatusKind::Dehydrated => {
            Some(format!("水分 {} / 20", player.hydration()))
        }
        StatusKind::Malnourished => {
            let reserves = player.nutrition();
            let lowest = reserves.into_iter().min().unwrap();
            let missing = ["蛋白质", "脂肪", "维生素", "微量元素"]
                .into_iter()
                .zip(reserves)
                .filter_map(|(name, reserve)| (reserve == lowest).then_some(name))
                .collect::<Vec<_>>()
                .join("、");
            Some(format!("最缺：{missing}"))
        }
        _ => None,
    }
}
