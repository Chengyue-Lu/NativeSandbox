use crate::{
    content::{Item, Stack},
    guide::{Entry, Method, Part, Role},
};

pub const SLOTS: usize = 3;

pub(crate) fn accepts(item: Item) -> bool {
    matches!(
        item,
        Item::Wheat
            | Item::Rice
            | Item::Soybean
            | Item::Bean
            | Item::Peanut
            | Item::CoarseFlour
            | Item::FineFlour
            | Item::WheatBran
            | Item::DryGrass
            | Item::LongStraw
    )
}

pub(crate) fn accepts_batch(slots: &[Option<Stack>], item: Item) -> bool {
    slots.iter().flatten().all(|stack| stack.item == item)
}

pub(crate) fn guide_entries(entries: &mut Vec<Entry>) {
    let mut entry = Entry::from_rule(
        Method::Storage,
        "用粮袋装干货",
        "grain_sack.rs",
        vec![Part::one(Role::Station, Item::GrainSack, 1)],
    );
    entry.note = "手持粮袋右键打开。三个格子只能装同一种干谷、干豆、干粉或干秆。Shift 点击快速转移，Shift 双击批量取出。";
    entries.push(entry);
}
