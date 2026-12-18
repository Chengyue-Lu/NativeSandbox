use super::super::{Scratch, action, advance, count, slot};
use super::{
    aim, collect, collect_materials, craft, look_at, mine, nearby, open_naturally,
    preserve_evidence,
};
use engine_core::{
    AIR, Action, Animal, AnimalKind, BlockPosition, BlockState, CraftingStation, Game, Motion,
    Outcome, StoneAgeTask, SurvivalAction,
    content::{self, Item},
};
use engine_store::WorldStore;

#[path = "chef_ceramics.rs"]
mod ceramics;

fn use_item(game: &mut Game, item: Item, message: &str) {
    let selected = slot(game, item);
    action(game, SurvivalAction::Load(selected), message);
}

fn empty_hand(game: &Game) -> usize {
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .rposition(Option::is_none)
        .expect("free hand")
}

fn clear_vegetation(game: &mut Game, at: BlockPosition) {
    if game.world().block(at).is_some_and(content::is_plant) {
        assert!(aim(game, at, false), "could not clear vegetation at {at:?}");
        let hand = empty_hand(game);
        action(
            game,
            SurvivalAction::Mine(hand),
            "Block mined - move close to pick up",
        );
    }
}

fn place(game: &mut Game, at: BlockPosition, item: Item) {
    clear_vegetation(game, at);
    let below = at.checked_offset([0, -1, 0]).unwrap();
    for attempt in 0..10 {
        assert!(
            aim(game, below, true),
            "could not see support for {item:?} at {at:?}"
        );
        let selected = slot(game, item);
        let step = game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Place(selected))],
        );
        match step.outcomes.as_slice() {
            [Outcome::SurvivalMessage("Block placed")] => {
                assert_ne!(game.world().block(at), Some(AIR));
                return;
            }
            [Outcome::SurvivalMessage("Placement blocked")]
                if item == Item::WoodFence && attempt < 9 =>
            {
                advance(game, 40)
            }
            other => panic!(
                "could not place {item:?} at {at:?}: {other:?}, occupant {:?}",
                game.survival()
                    .unwrap()
                    .animals()
                    .iter()
                    .find(|animal| animal.position == at)
                    .map(|animal| animal.id)
            ),
        }
    }
}

fn raw_log(game: &mut Game, land: &[(BlockPosition, BlockState)]) -> Item {
    let held_log = |game: &Game| {
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .flatten()
            .find(|s| s.item.is_raw_log())
            .map(|s| s.item)
    };
    if let Some(log) = held_log(game) {
        return log;
    }
    for _ in 0..3 {
        let tree = mine(
            game,
            land,
            |s| content::log_item(s).is_some_and(Item::is_raw_log),
            Some(Item::StoneAxe),
        );
        collect(game, tree, |item| item.item.is_raw_log());
        if let Some(log) = held_log(game) {
            return log;
        }
        let next = game
            .survival()
            .unwrap()
            .drops()
            .iter()
            .filter(|drop| drop.stack.item.is_raw_log())
            .min_by_key(|drop| {
                (0..3)
                    .map(|i| drop.position.0[i].abs_diff(tree.0[i]))
                    .sum::<u32>()
            })
            .map(|drop| (drop.position, drop.stack.item));
        if let Some((at, log)) = next {
            ceramics::collect_nearby_drop(game, at, log, 0);
            if let Some(log) = held_log(game) {
                return log;
            }
        }
    }
    panic!(
        "natural wood drops were not picked up, {} occupied slots at tick {}",
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .flatten()
            .count(),
        game.tick()
    )
}

fn make_wood_stock(
    game: &mut Game,
    natural: &[(BlockPosition, BlockState)],
    lumber: u16,
    sticks: u16,
) {
    let pocket = CraftingStation::Player;
    while count(game, Item::Lumber) < lumber || count(game, Item::Stick) < sticks {
        if count(game, Item::Stick) >= sticks || count(game, Item::Lumber) == 0 {
            let log = raw_log(game, natural);
            craft(game, pocket, log.peeled_log().unwrap());
            craft(game, pocket, Item::Lumber);
        } else {
            craft(game, pocket, Item::Stick);
        }
    }
}

fn animal(game: &Game, id: u64) -> Animal {
    game.survival()
        .unwrap()
        .animals()
        .iter()
        .copied()
        .find(|animal| animal.id == id)
        .expect("the same living animal")
}

fn visible_animal(game: &mut Game, id: u64) -> bool {
    let target = animal(game, id);
    let center = target.center_at(game.tick());
    let at = BlockPosition(center.map(|v| v.floor() as i32));
    let selected = |state: &Game| state.target_animal().is_some_and(|a| a.id == id);
    let [x, y, z] = center;
    if target.domesticated
        && target.kind == AnimalKind::Cow
        && game.review_pose([x, y + 1.45, z + 0.1], 0., -1.535).is_ok()
        && selected(game)
    {
        return true;
    }
    look_at(game, at, selected)
}
#[track_caller]
fn aim_animal(game: &mut Game, id: u64) {
    assert!(
        visible_animal(game, id),
        "could not reach {:?} at tick {}",
        animal(game, id),
        game.tick()
    );
}

fn find_pen(game: &mut Game, close_to: Animal) -> BlockPosition {
    let [x, y, z] = close_to.position.0;
    for radius in 1_i32..=13 {
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs().max(dz.abs()) != radius {
                    continue;
                }
                for dy in [0, -1, 1] {
                    let north_west = BlockPosition([x + dx, y + dy, z + dz]);
                    let [px, py, pz] = north_west.0.map(|v| v as f32);
                    if game
                        .review_pose([px + 1.5, py + 4.0, pz + 1.5], 0.0, 0.0)
                        .is_err()
                    {
                        continue;
                    }
                    let ground_is_flat = (0..4).all(|rx| {
                        (-2..5).all(|rz| {
                            let at = north_west.checked_offset([rx, 0, rz]).unwrap();
                            let below = at.checked_offset([0, -1, 0]).unwrap();
                            let above = at.checked_offset([0, 1, 0]).unwrap();
                            game.world().block(below).is_some_and(|s| {
                                content::is_solid(s) && content::vertical_bounds(s)[1] == 1.0
                            }) && game
                                .world()
                                .block(at)
                                .is_some_and(|s| s == AIR || content::is_plant(s))
                                && game.world().block(above) == Some(AIR)
                        })
                    });
                    if ground_is_flat {
                        return north_west;
                    }
                }
            }
        }
    }
    panic!(
        "no clear four-by-five pasture near cow at {:?}",
        close_to.position
    );
}

fn build_pen(game: &mut Game, corner: BlockPosition) -> BlockPosition {
    let gate = corner.checked_offset([1, 0, 0]).unwrap();
    clear_vegetation(game, gate);
    // Approach the north gate from a solid cell outside it so it faces across Z.
    assert!(look_at(
        game,
        gate.checked_offset([0, -1, 0]).unwrap(),
        |g| {
            let [dx, _, dz] = g.player().direction();
            dz > dx.abs()
                && g.aim()
                    .is_some_and(|hit| hit.block.checked_offset(hit.face) == Some(gate))
        }
    ));
    let door = slot(game, Item::FenceGate);
    action(game, SurvivalAction::Place(door), "Block placed");
    assert_eq!(game.world().block(gate), Some(content::GATE_X));
    for dx in 0..4 {
        for dz in 0..5 {
            if dx == 0 || dx == 3 || dz == 0 || dz == 4 {
                let at = corner.checked_offset([dx, 0, dz]).unwrap();
                if at != gate {
                    place(game, at, Item::WoodFence);
                }
            }
        }
    }
    gate
}

fn tame_in_pen(game: &mut Game, id: u64, gate: BlockPosition, feed: Item) {
    let [x, y, z] = gate.0.map(|v| v as f32);
    assert!(aim(game, gate, false));
    let hand = empty_hand(game);
    action(game, SurvivalAction::Load(hand), "Fence gate opened");
    // A wild animal can be hidden by the neighbouring fence. Recheck
    // visibility from the approach to the gate before using the rope.
    for _ in 0..60 {
        if visible_animal(game, id) {
            break;
        }
        assert!(aim(game, gate, false));
        advance(game, 10);
    }
    aim_animal(game, id);
    let rope = slot(game, Item::GrassCord);
    action(
        game,
        SurvivalAction::UseAnimal { id, slot: rope },
        "已牵住动物，保持距离并引回圈内",
    );
    let inside = |animal: Animal, tick| {
        let [cx, cy, cz] = animal.pose(tick, 0.0).feet;
        cx >= x - 0.02 && cx < x + 2.0 && (cy - y).abs() < 1.0 && cz >= z + 1.0 && cz < z + 4.0
    };
    if !inside(animal(game, id), game.tick()) {
        let outside = [
            [0.5, -1.45],
            [0.5, -0.7],
            [0.5, -2.5],
            [-0.35, -1.45],
            [1.35, -1.45],
        ]
        .into_iter()
        .map(|[dx, dz]| [x + dx, y, z + dz])
        .find(|&feet| game.review_pose(feet, 0.0, 0.0).is_ok())
        .expect("an accessible approach outside the gate");
        for _ in 0..18 {
            let feet = animal(game, id).pose(game.tick(), 0.0).feet;
            if (feet[0] - outside[0]).hypot(feet[2] - outside[2]) < 2.0 {
                break;
            }
            advance(game, 20);
        }
        game.review_pose([x + 0.5, y, z + 3.7], 0.0, 0.0).unwrap();
        for _ in 0..14 {
            if inside(animal(game, id), game.tick()) {
                break;
            }
            advance(game, 20);
        }
    }
    assert!(
        inside(animal(game, id), game.tick()),
        "id did not pass the gate: {:?}, gate {gate:?}",
        animal(game, id).position
    );
    assert!(aim(game, gate, false));
    action(game, SurvivalAction::Load(hand), "Fence gate closed");
    assert_eq!(animal(game, id).pen(), Some(gate));
    aim_animal(game, id);
    action(
        game,
        SurvivalAction::UseAnimal { id, slot: hand },
        "已解开并收回绳子",
    );
    let bait = slot(game, feed);
    action(game, SurvivalAction::UseAnimal { id, slot: bait }, "已驯养");
    assert!(animal(game, id).domesticated);
}

fn butcher(game: &mut Game, id: u64, gate: BlockPosition, rack: BlockPosition) {
    // Wait for the animal to finish crossing into the pen before starting the held action.
    if animal(game, id).kind == AnimalKind::Chicken {
        advance(game, 50);
    }
    let kind = animal(game, id).kind;
    let (raw, meat) = match kind {
        AnimalKind::Cow => (Item::CowCarcass, Item::Beef),
        AnimalKind::Chicken => (Item::ChickenCarcass, Item::RawChicken),
        _ => panic!("unexpected test livestock {kind:?}"),
    };
    let before = count(game, meat);
    let hook = rack.checked_offset([0, 1, 0]).unwrap();
    let knife = slot(game, Item::ButcherKnife);
    let held = Motion {
        held_slot: Some(knife),
        use_held: true,
        ..Motion::default()
    };
    aim_animal(game, id);
    assert_eq!(
        game.step(
            held,
            &[Action::Survival(SurvivalAction::UseAnimal {
                id,
                slot: knife
            })]
        )
        .outcomes,
        [Outcome::SurvivalMessage("屠宰中")]
    );
    for _ in 0..60 {
        if !game
            .survival()
            .unwrap()
            .animals()
            .iter()
            .any(|a| a.id == id)
        {
            break;
        }
        aim_animal(game, id);
        game.step(held, &[]);
    }
    let carcass = (-4..=4)
        .flat_map(|dx| (-4..=4).filter_map(move |dz| gate.checked_offset([dx, 0, dz])))
        .find(|&at| game.world().block(at).and_then(content::carcass_item) == Some(raw))
        .expect("carcass from the animal raised in the pen");
    assert!(aim(game, carcass, false));
    let empty = empty_hand(game);
    action(game, SurvivalAction::Load(empty), "已抱起胴体");
    assert!(aim(game, hook, false));
    use_item(game, raw, "胴体已挂上木架");
    assert!(look_at(game, hook, |g| {
        g.player().feet[1] == rack.0[1] as f32 && g.aim().is_some_and(|hit| hit.block == hook)
    }));
    assert_eq!(
        game.step(held, &[Action::Survival(SurvivalAction::Load(knife))])
            .outcomes,
        [Outcome::SurvivalMessage("分切胴体中")]
    );
    for _ in 0..60 {
        game.step(held, &[]);
    }
    assert_eq!(
        game.world()
            .block(hook)
            .and_then(content::butcher_rack_part)
            .map(|(part, _)| part),
        Some(content::BUTCHER_RACK_HOOK),
        "processing must release the carcass into actual drops"
    );
    collect(game, rack, |stack| {
        stack.item == meat
            || (kind == AnimalKind::Cow && matches!(stack.item, Item::Leather | Item::RawBeefSteak))
    });
    assert!(
        count(game, meat) > before,
        "collected {meat:?} from {kind:?}"
    );
}

fn reach_leather_sieve() -> (Game, BlockPosition) {
    let mut game = open_naturally();
    let workbench = game
        .survival()
        .unwrap()
        .stone_age_progress()
        .unwrap()
        .workbench_site
        .unwrap();
    let bench = CraftingStation::Table(workbench);
    let pocket = CraftingStation::Player;
    let natural = nearby(&game, workbench);
    collect_materials(&mut game, &natural, 13, 2, 5);
    for _ in 0..6 {
        craft(&mut game, pocket, Item::GrassCord);
    }
    assert!(aim(&mut game, workbench, false));
    craft(&mut game, bench, Item::StoneAxe);
    craft(&mut game, pocket, Item::ButcherKnife);
    make_wood_stock(&mut game, &natural, 22, 26);
    for item in [Item::WoodFence; 5].into_iter().chain([
        Item::FenceGate,
        Item::ButcherRack,
        Item::SieveFrame,
    ]) {
        assert!(aim(&mut game, workbench, false));
        craft(&mut game, bench, item);
    }
    let cow = game
        .survival()
        .unwrap()
        .animals()
        .iter()
        .copied()
        .find(|a| a.kind == AnimalKind::Cow && !a.young())
        .expect("an adult from a surveyed natural herd");
    let corner = find_pen(&mut game, cow);
    eprintln!(
        "pasture {corner:?} near cow {} at {:?}",
        cow.id, cow.position
    );
    let gate = build_pen(&mut game, corner);
    tame_in_pen(&mut game, cow.id, gate, Item::GrassFiber);
    let rack = gate.checked_offset([1, 0, -2]).unwrap();
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    store.save(&game).unwrap();
    let mut game = store.load().unwrap().unwrap();
    place(&mut game, rack, Item::ButcherRack);
    butcher(&mut game, cow.id, gate, rack);
    assert_eq!(count(&game, Item::Leather), 2);
    assert_eq!(count(&game, Item::Beef), 12);

    for item in [Item::LeatherStrip, Item::LeatherMesh] {
        craft(&mut game, pocket, item);
    }
    let sieve = gate.checked_offset([-1, 0, -2]).unwrap();
    place(&mut game, sieve, Item::SieveFrame);
    assert!(aim(&mut game, sieve, false));
    use_item(&mut game, Item::LeatherMesh, "筛网已装上");
    assert_eq!(game.world().block(sieve), Some(content::SIEVE));
    let progress = game.survival().unwrap().stone_age_progress().unwrap();
    for task in [
        StoneAgeTask::TameAnimal,
        StoneAgeTask::ButcherLeather,
        StoneAgeTask::SieveReady,
    ] {
        assert!(progress.achieved(task), "{task:?}");
    }
    store.save(&game).unwrap();
    let game = store.load().unwrap().unwrap();
    assert_eq!(game.world().block(sieve), Some(content::SIEVE));
    eprintln!(
        "natural cow {}, closed gate {gate:?}, leather sieve {sieve:?}, tick {}",
        cow.id,
        game.tick()
    );
    (game, sieve)
}

#[test]
fn natural_husbandry_makes_the_first_screen_from_its_own_leather() {
    let (game, _) = reach_leather_sieve();
    preserve_evidence(&game, "CHEF_HUSBANDRY_WORLD");
}
