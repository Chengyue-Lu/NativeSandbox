use crate::{
    content::Item,
    guide::{Entry, Method, Part, Role},
};

pub const CAPACITY: u16 = 4;

pub(crate) fn accepts(item: Item) -> bool {
    if item.is_retired() {
        return false;
    }
    crate::kitchen::Recipe::for_product(item).is_some()
        || crate::camp::is_hot_meal(item)
        || matches!(
            item,
            Item::FreshCheese
                | Item::Flatbread
                | Item::SugaredStrawberries
                | Item::GrainPotatoCrisp
                | Item::CrispMixedBeans
                | Item::JamBread
                | Item::Bread
                | Item::StrawberryPastry
        )
}

pub(crate) fn guide_entries(entries: &mut Vec<Entry>) {
    let mut row = Entry::from_rule(
        Method::Storage,
        "用餐盒存熟食",
        "meal_box.rs",
        vec![Part::one(Role::Station, Item::MealBox, 1)],
    );
    row.note = "手持餐盒右键打开，最多装四份同种熟食。存取后沿用原有鲜度。";
    entries.push(row);
}
