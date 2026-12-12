use super::{Scratch, action, advance, aim_at, collect_ground, count, slot};
use engine_core::{
    AIR, Action, BlockEdit, BlockPosition, ControlAction, CraftingStation, Game, InventorySlot,
    Motion, Outcome, SECTION_BLOCKS, Season, SectionPosition, SlotAction, SurvivalAction,
    TerrainEdit, WORLD_DAY_TICKS,
    content::{
        APPLE_FRUIT_SITE, BAG_SIZE, DIRT, Item, LOG, STONE, Stack, WILD_GRASS, WoodSpecies,
        is_leaves, log_item,
    },
};
use engine_store::WorldStore;

// Roots and heights sampled from the Forestry generator for seed 1122.
const WILD: [(WoodSpecies, [i32; 3], i32); 6] = [
    (WoodSpecies::Oak, [61, 45, 55], 5),
    (WoodSpecies::Birch, [-3, 40, 91], 6),
    (WoodSpecies::Spruce, [-25, 42, -26], 8),
    (WoodSpecies::Poplar, [-105, 22, 106], 6),
    (WoodSpecies::Apple, [-1, 47, -110], 5),
    (WoodSpecies::Acacia, [316, 44, 238], 4),
];

fn tool(game: &mut Game, item: Item) {
    assert!(matches!(item, Item::StoneKnife | Item::StoneAxe));
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::GiveDirectItem {
                item,
                count: 1
            })]
        )
        .outcomes,
        [Outcome::Control(Ok(item.label()))]
    );
}

fn cutting(game: &Game, species: WoodSpecies) -> u16 {
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .flatten()
        .filter(|stack| stack.item == Item::TreeCutting && stack.wood_species() == Some(species))
        .map(|s| s.count)
        .sum()
}

// Bare hands on the surrounding natural leaves and grass provide the supports and ties.
fn gather_supports(game: &mut Game, [x, y, z]: [i32; 3]) {
    let bare = BAG_SIZE - 1;
    for dx in -5..=5 {
        for dz in -5..=5 {
            if count(game, Item::Stick) == 12 && count(game, Item::GrassFiber) == 12 {
                return;
            }
            let Some((at, state)) = (-4..=8).rev().find_map(|dy| {
                let at = BlockPosition([x + dx, y + dy, z + dz]);
                let block = game.world().block(at)?;
                (block != AIR).then_some((at, block))
            }) else {
                continue;
            };
            if !(state == WILD_GRASS && count(game, Item::GrassFiber) < 12
                || is_leaves(state)
                    && count(game, Item::Stick) < 12
                    && game
                        .world()
                        .block(at.checked_offset([0, -1, 0]).unwrap())
                        .is_some_and(is_leaves))
            {
                continue;
            }
            let [a, b, c] = at.0.map(|v| v as f32);
            if game
                .review_pose([a + 0.5, b + 1., c + 0.5], 0., -1.55)
                .is_err()
                || game.aim().map(|h| h.block) != Some(at)
            {
                continue;
            }
            action(
                game,
                SurvivalAction::Mine(bare),
                "Block mined - move close to pick up",
            );
            advance(game, 16);
        }
    }
}

fn take_wild_cuttings(game: &mut Game) {
    tool(game, Item::StoneKnife);
    let knife = slot(game, Item::StoneKnife);
    for (species, [x, y, z], height) in WILD {
        let root = BlockPosition([x, y, z]);
        let top = BlockPosition([x, y + height, z]);
        game.review_pose(
            [x as f32 + 0.5, (y + height + 1) as f32, z as f32 + 0.5],
            0.,
            -1.55,
        )
        .unwrap();
        assert_eq!(game.aim().unwrap().block, top);
        assert_eq!(
            WoodSpecies::from_leaves(game.world().block(top).unwrap()),
            Some(species)
        );
        assert_eq!(
            log_item(game.world().block(root).unwrap())
                .unwrap()
                .log_material(),
            Some(species.as_material())
        );
        assert_eq!(cutting(game, species), 0);
        action(
            game,
            SurvivalAction::Mine(knife),
            "Block mined - move close to pick up",
        );
        assert!(
            game.survival()
                .unwrap()
                .drops()
                .iter()
                .any(|d| d.stack == Stack::tree_cutting(species, 1))
        );
        advance(game, 16);
        assert_eq!(cutting(game, species), 1, "pickup at {top:?}");
        println!("cut {species:?} from {top:?}");
        gather_supports(game, [x, y, z]);
    }
}

fn plant(game: &mut Game, species: WoodSpecies, root: BlockPosition) {
    let recipe = engine_core::guide::entries(true, None)
        .into_iter()
        .filter(|entry| entry.gets(species.sapling()))
        .find_map(|e| e.transfer_for(CraftingStation::Player))
        .unwrap();
    let inventory = |action| SurvivalAction::Inventory {
        station: CraftingStation::Player,
        action,
    };
    let take = inventory(SlotAction::Quick(InventorySlot::Result));
    assert_eq!(cutting(game, species), 1);
    action(game, inventory(SlotAction::FillRecipe(recipe)), "");
    action(game, take, "Workbench order started");
    assert_eq!(count(game, species.sapling()), 0);
    advance(game, 61);
    action(game, take, "Workbench output taken");
    assert_eq!(count(game, species.sapling()), 1);
    assert_eq!(cutting(game, species), 0);
    aim_at(game, root.checked_offset([0, -1, 0]).unwrap().0);
    assert_eq!(game.aim().unwrap().face, [0, 1, 0]);
    action(
        game,
        SurvivalAction::Place(slot(game, species.sapling())),
        "Block placed",
    );
    assert_eq!(game.world().block(root), species.sapling().block());
}

fn fell(game: &mut Game, species: WoodSpecies, root: BlockPosition) {
    let item = log_item(game.world().block(root).unwrap()).unwrap();
    assert_eq!(item.log_material(), Some(species.as_material()));
    let height = (0..9)
        .find(|&dy| game.world().block(root.checked_offset([0, dy, 0]).unwrap()) != item.block())
        .unwrap();
    let minimum = match species {
        WoodSpecies::Oak => 4,
        WoodSpecies::Apple | WoodSpecies::Acacia => 3,
        _ => 6,
    };
    assert!((minimum..=minimum + 2).contains(&height));
    let axe = slot(game, Item::StoneAxe);
    let durability = |g: &Game| {
        g.survival().unwrap().inventory().slots()[axe]
            .unwrap()
            .remaining_durability()
            .unwrap()
    };
    let before = durability(game);
    let logs = count(game, item);
    // Crouch under the low skirt of a three-log acacia and aim at the root.
    let [x, y, z] = root.0.map(|v| v as f32);
    let mut scene = game.snapshot();
    scene.player.feet = [x + 0.5, y, z + 4.4];
    scene.player.vertical_speed = 0.;
    scene.player.yaw = 0.;
    scene.player.pitch = -0.335;
    scene.player.crouched = true;
    *game = Game::restore(scene).unwrap();
    assert_eq!(game.aim().map(|hit| hit.block), Some(root));
    action(game, SurvivalAction::Mine(axe), "Tree felled");
    assert_eq!(before - durability(game), height as u16);
    assert_eq!(game.world().block(root), Some(AIR));
    collect_ground(
        game,
        root.0,
        Item::TreeCutting,
        count(game, Item::TreeCutting),
    );
    advance(game, 30);
    assert_eq!(cutting(game, species), 1);
    assert_eq!(count(game, item) - logs, height as u16);
    println!("felled {species:?} {height} logs at {root:?}");
}

#[test]
fn wild_cuttings_sustain_six_species_for_two_rotations() {
    let mut game = Game::stone_age_world(1122);
    take_wild_cuttings(&mut game);
    tool(&mut game, Item::StoneAxe);
    assert_eq!(count(&game, Item::Stick), 12);
    assert_eq!(count(&game, Item::GrassFiber), 12);
    // Only the soil plot and the two tools are fixtures. Keep everything gathered
    // in the streamed world. Both rotations run at normal tick speed in summer.
    let mut scene = game.snapshot();
    scene.stream = None;
    scene.sections.clear();
    scene.tick = 8 * WORLD_DAY_TICKS;
    for z in 0..2 {
        let mut blocks = vec![AIR; SECTION_BLOCKS];
        blocks[..256].fill(DIRT);
        scene
            .sections
            .insert(SectionPosition::new([0, 0, z]).unwrap(), blocks);
    }
    scene.player.feet = [8., 1., 9.];
    scene.player.vertical_speed = 0.;
    let mut state = serde_json::to_value(scene.survival.take().unwrap()).unwrap();
    state["vitals"]["spawn"] = serde_json::json!([8, 1, 9]);
    scene.survival = Some(serde_json::from_value(state).unwrap());
    game = Game::restore(scene).unwrap();
    let orchard = [
        (WoodSpecies::Apple, BlockPosition([4, 1, 4])),
        (WoodSpecies::Oak, BlockPosition([11, 1, 4])),
        (WoodSpecies::Birch, BlockPosition([4, 1, 11])),
        (WoodSpecies::Spruce, BlockPosition([11, 1, 11])),
        (WoodSpecies::Poplar, BlockPosition([4, 1, 18])),
        (WoodSpecies::Acacia, BlockPosition([11, 1, 18])),
    ];
    let file = Scratch::new();
    let mut store = WorldStore::open(&file.0).unwrap();
    for cycle in 0..2 {
        for (species, root) in orchard {
            plant(&mut game, species, root);
        }
        let mut pose = game.snapshot();
        pose.player.feet = [7.5, 1.0, 22.5];
        pose.player.yaw = 0.;
        pose.player.pitch = 0.1;
        game = Game::restore(pose).unwrap();
        let mature_at = game.tick() + 2 * WORLD_DAY_TICKS + 20;
        advance(&mut game, 24000);
        store.save(&game).unwrap();
        game = store.load().unwrap().unwrap();
        for (species, root) in orchard {
            assert_eq!(game.world().block(root), species.sapling().block());
        }
        while game.tick() < mature_at {
            game.step(Motion::default(), &[]);
        }
        let seconds = game.tick() / 20;
        println!("rotation {cycle} grown at {seconds}s");
        for (species, root) in orchard {
            fell(&mut game, species, root);
        }
        advance(&mut game, 120);
        assert_eq!(count(&game, Item::TreeCutting), 6);
        assert_eq!(count(&game, Item::Stick), 6 * (1 - cycle));
        assert_eq!(count(&game, Item::GrassFiber), 6 * (1 - cycle));
        for page in game.world().section_positions() {
            assert!(
                game.world()
                    .section_states(page)
                    .unwrap()
                    .all(|b| WoodSpecies::from_leaves(b).is_none())
            );
        }
    }
}

fn face_apple(game: &mut Game, side: i32, pitch: f32) {
    game.review_pose(
        [69.5 + side as f32 * 4.5, 55.0, -191.5],
        -std::f32::consts::FRAC_PI_2 * side as f32,
        pitch,
    )
    .unwrap();
}

fn time_at(game: &mut Game, tick: u64) {
    // Sample seasonal boundaries without running a full year of unrelated systems.
    let mut scene = game.snapshot();
    scene.tick = tick;
    *game = Game::restore(scene).unwrap();
}

fn set_obstruction(game: &mut Game, at: BlockPosition, state: u32) {
    assert_eq!(
        game.step(
            Motion::default(),
            &[Action::Control(ControlAction::EditTerrain(
                TerrainEdit::Set(BlockEdit {
                    position: at,
                    state
                })
            ))]
        )
        .outcomes,
        [Outcome::Control(Ok("Terrain edited"))]
    );
}

#[test]
fn short_wild_apple_has_two_independent_fruit_targets_and_one_day_regrowth() {
    use engine_core::forestry::{HANGING_APPLE_BOUNDS, apple_can_hang};
    let mut game = Game::stone_age_world(1122);
    let sites = [BlockPosition([67, 57, -192]), BlockPosition([71, 57, -192])];
    let ripe = 8 * WORLD_DAY_TICKS + 200;
    let sightline = (2.0_f32 - 3. / 16. - 1.54).atan2(2.5);
    face_apple(&mut game, -1, sightline);
    assert_eq!(game.world().block(BlockPosition([69, 57, -192])), Some(LOG));
    assert_eq!(
        game.world().block(BlockPosition([69, 58, -192])),
        Some(engine_core::content::APPLE_LEAVES)
    );
    assert_eq!(Season::at(game.tick()), Season::Spring);
    assert!(game.target_hanging_apple().is_none());
    time_at(&mut game, ripe);
    for (site, side) in sites.into_iter().zip([-1, 1]) {
        face_apple(&mut game, side, sightline);
        assert_eq!(game.world().block(site), Some(APPLE_FRUIT_SITE));
        assert!(
            apple_can_hang(game.world(), site),
            "obstructed fruit site {site:?}"
        );
        let fruit = game.target_hanging_apple().expect("exposed fruit");
        assert_eq!(fruit.block, site);
        assert_eq!(fruit.selection, HANGING_APPLE_BOUNDS);
        assert_ne!(game.aim().map(|hit| hit.block), Some(site));
        face_apple(&mut game, side, 0.37);
        assert_eq!(game.aim().map(|hit| hit.block), Some(site));
        assert!(game.target_hanging_apple().is_none());
    }

    let [west, east] = sites;
    face_apple(&mut game, 1, sightline);
    for (dx, attached) in [(1, true), (0, false)] {
        let at = east.checked_offset([dx, -1, 0]).unwrap();
        assert_eq!(game.world().block(at), Some(AIR));
        set_obstruction(&mut game, at, STONE);
        assert_eq!(apple_can_hang(game.world(), east), attached);
        assert!(game.target_hanging_apple().is_none());
        set_obstruction(&mut game, at, AIR);
        assert_eq!(game.target_hanging_apple().unwrap().block, east);
    }
    let picked = game.tick();
    let take = Action::Survival(SurvivalAction::Load(BAG_SIZE - 1));
    let step = game.step(Motion::default(), &[take, take]);
    assert_eq!(
        step.outcomes[0],
        Outcome::SurvivalMessage("已摘下苹果，可拾取")
    );
    assert!(game.target_hanging_apple().is_none());
    assert_eq!(game.world().block(east), Some(APPLE_FRUIT_SITE));
    // The clicked site stays in the canopy, while the apple becomes a single drop.
    let fruit_count = |g: &Game| {
        count(g, Item::Apple)
            + g.survival()
                .unwrap()
                .drops()
                .iter()
                .filter(|d| d.stack.item == Item::Apple)
                .map(|d| d.stack.count)
                .sum::<u16>()
    };
    assert_eq!(fruit_count(&game), 1);
    let file = Scratch::new();
    WorldStore::open(&file.0).unwrap().save(&game).unwrap();
    game = WorldStore::open(&file.0).unwrap().load().unwrap().unwrap();
    assert!(game.target_hanging_apple().is_none());
    assert_eq!(fruit_count(&game), 1);
    face_apple(&mut game, -1, sightline);
    assert_eq!(game.target_hanging_apple().unwrap().block, west);
    face_apple(&mut game, 1, sightline);
    time_at(&mut game, picked + WORLD_DAY_TICKS - 1);
    assert!(game.target_hanging_apple().is_none());
    advance(&mut game, 1);
    assert_eq!(game.target_hanging_apple().unwrap().block, east);
    time_at(&mut game, 16 * WORLD_DAY_TICKS);
    assert_eq!(game.target_hanging_apple().unwrap().block, east);
    tool(&mut game, Item::StoneKnife);
    face_apple(&mut game, 1, 0.37);
    let apples = fruit_count(&game);
    let knife = slot(&game, Item::StoneKnife);
    action(
        &mut game,
        SurvivalAction::Mine(knife),
        "Block mined - move close to pick up",
    );
    assert_eq!(fruit_count(&game), apples);
    assert_eq!(game.world().block(east), Some(AIR));
    face_apple(&mut game, -1, sightline);
    assert_eq!(game.target_hanging_apple().unwrap().block, west);
    time_at(&mut game, 24 * WORLD_DAY_TICKS);
    assert!(game.target_hanging_apple().is_none());
}
