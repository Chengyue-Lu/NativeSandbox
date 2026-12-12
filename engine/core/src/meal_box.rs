use crate::{
    content::Item,
    guide::{Entry, Method, Part, Role},
};

pub const CAPACITY: u16 = 4;

pub(crate) fn accepts(item: Item) -> bool {
    item == Item::HomestyleMeal
        || item == Item::FreshCheese
        || item == Item::Flatbread
        || item == Item::SugaredStrawberries
        || crate::camp::is_hot_meal(item)
}

pub(crate) fn guide_entries(entries: &mut Vec<Entry>) {
    let mut row = Entry::from_rule(
        Method::Storage,
        "随身装盒",
        "meal_box.rs",
        vec![Part::one(Role::Station, Item::MealBox, 1)],
    );
    row.note = "手持餐盒右键打开。一个格子可装最多四份同种熟食，开盒和分取延续原来的鲜度。";
    entries.push(row);
}
