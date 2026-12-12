use engine_core::{
    AIR, Action, BlockPosition, ControlAction, CraftingStation, Game, HeldUse, InventorySlot,
    Motion, Outcome, SECTION_BLOCKS, SlotAction, SoundCue, SurvivalAction,
    content::{BAG_SIZE, Item, SPRING, STONE, Stack},
};
use serde_json::json;

fn bank() -> Game {
    let mut view = Game::stone_age_world(1122).snapshot();
    view.stream = None;
    view.player.feet = [5.5, 2.0, 5.5];
    view.player.pitch = -0.79;
    view.player.yaw = 0.0;
    let source = BlockPosition([5, 1, 3]);
    let mut cells = vec![AIR; SECTION_BLOCKS];
    for x in 0..16 {
        for z in 0..16 {
            for y in 0..2 {
                cells[BlockPosition([x, y, z]).split().1.offset()] = STONE;
            }
        }
    }
    cells[source.split().1.offset()] = SPRING;
    view.sections.insert(source.split().0, cells);
    let mut mode = serde_json::to_value(view.survival.take().unwrap()).unwrap();
    mode["nutrition"]["water"] = json!(12);
    view.survival = Some(serde_json::from_value(mode).unwrap());
    let game = Game::restore(view).unwrap();
    assert_eq!(game.water_target(), Some(source));
    game
}

fn give(game: &mut Game, item: Item, count: u16) -> usize {
    let command = ControlAction::GiveDirectItem { item, count };
    let step = game.step(Motion::default(), &[Action::Control(command)]);
    assert_eq!(step.outcomes, [Outcome::Control(Ok(item.label()))]);
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|slot| slot.is_some_and(|stack| stack.item == item))
        .unwrap()
}

fn stack(game: &Game, slot: usize) -> Stack {
    game.survival().unwrap().inventory().slots()[slot].unwrap()
}

// Loading, pouring, a failed use or the following idle ticks must never sound like a sip.
fn perform(game: &mut Game, action: SurvivalAction, expected: Option<SoundCue>) {
    let step = game.step(Motion::default(), &[Action::Survival(action)]);
    let consumption = |step: &engine_core::GameStep| {
        step.sounds
            .iter()
            .map(|s| s.cue)
            .filter(|cue| matches!(cue, SoundCue::Drink | SoundCue::Burp))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        consumption(&step),
        expected.as_slice(),
        "{action:?} {:?}",
        step.outcomes
    );
    assert!(consumption(&game.step(Motion::default(), &[])).is_empty());
}

#[test]
fn a_held_vessel_draws_one_serving_only_on_success() {
    for (item, capacity) in [
        (Item::CeramicJar, 2),
        (Item::Waterskin, 4),
        (Item::DurableWaterskin, 8),
    ] {
        let mut game = bank();
        let vessel = give(&mut game, item, 1);
        perform(&mut game, SurvivalAction::Eat(vessel), None);
        assert_eq!(game.survival().unwrap().hydration(), 12);
        let cups = give(&mut game, Item::BoiledWaterCup, capacity);
        let swap = SurvivalAction::Inventory {
            station: CraftingStation::Player,
            action: SlotAction::Swap(InventorySlot::Offhand, cups),
        };
        perform(&mut game, swap, None);
        for amount in 1..=capacity {
            perform(&mut game, SurvivalAction::UseCarriedJar(vessel), None);
            assert_eq!(stack(&game, vessel).water_portions().amount(), amount as u8);
        }
        perform(
            &mut game,
            SurvivalAction::Eat(vessel),
            Some(SoundCue::Drink),
        );
        assert_eq!(game.survival().unwrap().hydration(), 20);
        let remaining = stack(&game, vessel).water_portions();
        assert_eq!(remaining.amount(), capacity as u8 - 1);
        assert!(remaining.is_boiled());
        let progress = game.survival().unwrap().stone_age_progress().unwrap();
        assert_eq!(progress.drank_from_waterskin, item.is_waterskin());
        assert_eq!(
            progress.drank_from_durable_waterskin,
            item == Item::DurableWaterskin
        );
        let mut game = Game::restore(game.snapshot()).unwrap();
        perform(&mut game, SurvivalAction::Eat(vessel), None);
        assert_eq!(stack(&game, vessel).water_portions(), remaining);
        assert_eq!(game.survival().unwrap().inventory().count(item), 1);
    }
}

#[test]
fn shore_and_cups_emit_once_without_chewing_or_burping() {
    let mut game = bank();
    let shore = SurvivalAction::Load(BAG_SIZE - 1);
    perform(&mut game, shore, Some(SoundCue::Drink));
    assert_eq!(game.survival().unwrap().hydration(), 20);
    perform(&mut game, shore, None);
    for (item, hydration) in [
        (Item::Cup, 20),
        (Item::BoiledWaterCup, 20),
        (Item::MilkCup, 17),
    ] {
        let mut game = bank();
        let main = give(&mut game, item, 1);
        if item == Item::Cup {
            perform(&mut game, SurvivalAction::Load(main), None);
            assert_eq!(stack(&game, main).item, Item::WaterCup);
            assert_eq!(game.survival().unwrap().hydration(), 12);
        }
        assert!(stack(&game, main).is_drink());
        perform(
            &mut game,
            SurvivalAction::Inventory {
                station: CraftingStation::Player,
                action: SlotAction::Swap(InventorySlot::Offhand, main),
            },
            None,
        );
        perform(
            &mut game,
            SurvivalAction::UseOffhand(HeldUse::Eat),
            Some(SoundCue::Drink),
        );
        assert_eq!(game.survival().unwrap().hydration(), hydration);
        assert_eq!(
            game.survival().unwrap().crafting().offhand().unwrap().item,
            Item::Cup
        );
        perform(&mut game, SurvivalAction::UseOffhand(HeldUse::Eat), None);
    }

    let mut game = bank();
    let food = give(&mut game, Item::Watermelon, 1);
    assert!(!stack(&game, food).is_drink());
    perform(&mut game, SurvivalAction::Eat(food), Some(SoundCue::Burp));
}
