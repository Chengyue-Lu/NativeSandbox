use super::*;
use engine_core::{FoodGroup, MealPreview, content::Stack};

fn hungry_player(stock: &[(Item, u16)]) -> Game {
    let mut scene = Game::stone_age_world(1122).snapshot();
    let mut mode = serde_json::to_value(scene.survival.take().unwrap()).unwrap();
    mode["food"] = serde_json::json!(3);
    mode["saturation"] = serde_json::json!(0);
    mode["nutrition"] = serde_json::json!({"water":1,"nutrients":[0,0,0,0]});
    mode["climate_enabled"] = serde_json::json!(false);
    scene.survival = Some(serde_json::from_value(mode).unwrap());
    let mut game = Game::restore(scene).unwrap();
    for &(item, count) in stock {
        assert_eq!(
            game.step(
                Motion::default(),
                &[Action::Control(ControlAction::GiveDirectItem {
                    item,
                    count
                })]
            )
            .outcomes,
            [Outcome::Control(Ok(item.label()))]
        );
    }
    game
}

fn eat(game: &mut Game, item: Item, message: &str) {
    action(game, SurvivalAction::Eat(slot(game, item)), message);
}

fn preview(game: &Game, item: Item) -> MealPreview {
    game.survival()
        .unwrap()
        .meal_preview(Stack::new(item, 1))
        .unwrap()
}

#[test]
fn fourth_grain_serving_survives_water_empty_cup_and_sqlite_reopen() {
    use Item::*;
    let mut game = hungry_player(&[
        (Bread, 1),
        (Flatbread, 2),
        (Porridge, 1),
        (BoiledWaterCup, 1),
        (Carrot, 1),
    ]);
    eat(&mut game, Bread, "Bread eaten");
    eat(&mut game, Flatbread, "Flatbread eaten");
    assert_eq!(preview(&game, Porridge).prior, 2);
    eat(&mut game, Porridge, "Porridge eaten");
    assert_eq!(game.survival().unwrap().saturation(), 17.0);
    eat(&mut game, BoiledWaterCup, "Boiled water drunk");
    eat(&mut game, Cup, "Select food or a filled waterskin");
    assert_eq!(count(&game, Cup), 1);
    assert_eq!(count(&game, Bowl), 1);
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    let mut game = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    let next = preview(&game, Flatbread);
    assert_eq!(next.group, FoodGroup::Staples);
    assert!(next.reduced());
    assert_eq!(next.saturation(), 2.5);
    eat(&mut game, Flatbread, "Flatbread eaten");
    let player = game.survival().unwrap();
    assert_eq!(player.food(), 20.0);
    assert_eq!(player.saturation(), 19.5);
    assert_eq!(player.nutrition(), [1, 0, 0, 3]);
    assert_eq!(player.hydration(), 11);
    assert_eq!(preview(&game, Bread).saturation(), 3.0);
    eat(&mut game, Carrot, "Carrot eaten");
    assert_eq!(preview(&game, Bread).saturation(), 6.0);
    assert_eq!(preview(&game, Apple).prior, 1);
}

#[test]
fn eggs_and_fish_share_a_streak_and_mixed_meals_do_not_build_one() {
    use Item::*;
    let mut game = hungry_player(&[(Egg, 4), (HomestyleMeal, 4)]);
    for _ in 0..3 {
        eat(&mut game, Egg, "Egg eaten");
    }
    assert_eq!(preview(&game, RoastedFish).saturation(), 2.5);
    assert_eq!(preview(&game, MilkCup).saturation(), 1.5);
    eat(&mut game, Egg, "Egg eaten");
    let player = game.survival().unwrap();
    assert_eq!(player.saturation(), 10.5);
    assert_eq!(player.food(), 11.0);
    assert_eq!(player.nutrition(), [12, 8, 8, 8]);
    for _ in 0..3 {
        assert_eq!(preview(&game, HomestyleMeal).saturation(), 10.0);
        eat(&mut game, HomestyleMeal, "Homestyle meal eaten");
        assert_eq!(preview(&game, Egg).prior, 0);
    }
    let next = preview(&game, HomestyleMeal);
    assert_eq!(next.saturation(), 10.0);
    assert_eq!(next.prior, 0);
    eat(&mut game, HomestyleMeal, "Homestyle meal eaten");
    assert_eq!(count(&game, Bowl), 4);
}

#[test]
fn rotating_staples_peanuts_and_vegetables_restores_all_four_reserves() {
    use Item::*;
    let mut game = hungry_player(&[(Porridge, 1), (Peanut, 1), (Tomato, 1), (Bean, 1)]);
    eat(&mut game, Porridge, "Porridge eaten");
    eat(&mut game, Peanut, "Peanuts eaten");
    assert_eq!(preview(&game, Bean).prior, 1);
    eat(&mut game, Tomato, "Tomato eaten");
    assert_eq!(preview(&game, Bean).prior, 0);
    eat(&mut game, Bean, "Beans eaten");
    let player = game.survival().unwrap();
    assert_eq!(player.nutrition(), [8, 7, 6, 5]);
    assert_eq!(player.food(), 15.0);
    assert_eq!(player.saturation(), 14.0);
}
