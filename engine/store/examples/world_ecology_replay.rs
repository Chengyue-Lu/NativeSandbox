use std::{
    collections::BTreeMap,
    env,
    f32::consts::{FRAC_PI_2, PI},
    fs,
    path::Path,
};

use engine_core::{
    Action, Animal, AnimalKind, AnimalSound, BlockPosition, ControlAction, CropKind, Game,
    Landform, Motion, Outcome, Season, SectionIndex, SectionPosition, SoundCue, SurfaceBiome,
    SurvivalAction, TerrainSurface, WORLD_DAY_TICKS, WeatherKind,
    content::{Item, RIPE_SOYBEAN, WILD_SOYBEAN, is_farmland, recipe_entries},
    crop_stage_for_block, is_wild_crop,
};
use engine_store::WorldStore;
use serde_json::{Value, json};

const SEED: u64 = 1122;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = env::args_os().nth(1).ok_or("expected output directory")?;
    let directory = Path::new(&directory);
    fs::create_dir_all(directory)?;
    let mut game = Game::geology_world(SEED);
    let sites = sites(&game)?;
    let mut observations = BTreeMap::new();
    let mut store = WorldStore::open(&directory.join("ecology.sqlite3"))?;

    for (name, &(x, z, surface)) in &sites {
        visit(&mut game, x, z, surface.height)?;
        for _ in 0..24 {
            game.step(Motion::default(), &[]);
        }
        observations.insert(
            name.to_string(),
            json!({"x": x, "z": z, "y": surface.height,
            "biome": format!("{:?}",surface.biome), "landform": format!("{:?}",surface.landform)}),
        );
        save_frame(&game, directory, name)?;
        store.save(&game)?;
        game = store.load()?.ok_or("missing world after visit")?;
    }

    for (site, yaw) in [("peak", -2.0), ("snow_peak", 0.2)] {
        let (x, z, surface) = sites[site];
        game.review_pose(
            [x as f32 + 0.5, (surface.height + 16) as f32, z as f32 + 0.5],
            yaw,
            -0.35,
        )?;
        save_frame(&game, directory, &format!("{site}_panorama"))?;
    }

    let (x, z, forest) = sites["temperate"];
    visit(&mut game, x, z, forest.height)?;
    let forest_camera = game.player().feet;
    let mut timeline = Vec::new();
    for (index, season) in [
        Season::Spring,
        Season::Summer,
        Season::Autumn,
        Season::Winter,
    ]
    .into_iter()
    .enumerate()
    {
        // A storm can start and end between two daily samples.
        for half_day in 0..16 {
            let mut snapshot = game.snapshot();
            snapshot.tick = (index as u64 * 16 + half_day) * (WORLD_DAY_TICKS / 2) + 1_600;
            game = Game::restore(snapshot)?;
            if season != Season::Winter || game.weather().kind == WeatherKind::Snow {
                break;
            }
        }
        assert_eq!(game.weather().season, Some(season));
        if season == Season::Winter {
            assert_eq!(game.weather().kind, WeatherKind::Snow);
            for _ in 0..1_280 {
                game.step(Motion::default(), &[]);
            }
            assert!(game.survival().unwrap().seasonal_snow_count() > 0);
            game.review_pose(forest_camera, 1.0, -0.18)?;
        }
        let name = format!("season_{}", season.label().to_lowercase());
        save_frame(&game, directory, &name)?;
        timeline.push(json!({"name": name, "tick": game.tick(), "weather": game.weather(), "feet": forest_camera,
            "snow": game.survival().unwrap().seasonal_snow_count()}));
        store.save(&game)?;
        game = store.load()?.ok_or("missing world after season")?;
    }

    let snow_before = game.survival().unwrap().seasonal_snow_count();
    let mut snapshot = game.snapshot();
    snapshot.tick = 32 * WORLD_DAY_TICKS + 1_600;
    game = Game::restore(snapshot)?;
    for _ in 0..3_200 {
        game.step(Motion::default(), &[]);
    }
    let snow_after = game.survival().unwrap().seasonal_snow_count();
    assert_eq!(game.weather().season, Some(Season::Spring));
    assert!(snow_after < snow_before);
    game.review_pose(forest_camera, 1.0, -0.18)?;
    save_frame(&game, directory, "spring_melt")?;

    let mut species = BTreeMap::new();
    for (x, z) in survey_points(&sites) {
        let Some(surface) = game
            .terrain_preview()
            .and_then(|preview| preview.geology_surface(x, z))
        else {
            continue;
        };
        if surface.wet || visit(&mut game, x, z, surface.height).is_err() {
            continue;
        }
        for _ in 0..21 {
            game.step(Motion::default(), &[]);
        }
        for animal in game.survival().unwrap().animals() {
            species
                .entry(animal.kind.label())
                .or_insert(animal.position.0);
        }
        if species.len() == 5 {
            break;
        }
    }
    for kind in [
        AnimalKind::Cow,
        AnimalKind::Sheep,
        AnimalKind::Pig,
        AnimalKind::Chicken,
        AnimalKind::Fish,
    ] {
        assert!(
            species.contains_key(kind.label()),
            "did not observe {}",
            kind.label()
        );
    }
    let animal_products = replay_animals(&mut game, directory)?;
    let seed_sources = replay_seed_sources(&sites, directory)?;
    let wild = natural_soybean(&game, &sites)?;
    let planted = replay_farm(&mut game, wild, directory)?;
    store.save(&game)?;
    let restored = store.load()?.ok_or("missing completed replay")?;
    assert_eq!(restored.snapshot(), game.snapshot());

    let report = json!({"seed": SEED, "sites": observations, "seasons": timeline,
        "spring_melt": {"before": snow_before, "after": snow_after}, "wildlife": species,
        "animal_products": animal_products,
        "seed_sources": seed_sources, "farm": planted, "tick": restored.tick()});
    fs::write(
        directory.join("verified.json"),
        serde_json::to_vec_pretty(&report)?,
    )?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    Ok(())
}

fn sites(game: &Game) -> Result<BTreeMap<&'static str, (i32, i32, TerrainSurface)>, &'static str> {
    let preview = game.terrain_preview().ok_or("missing preview")?;
    let mut sites = BTreeMap::new();
    for x in (-4032..=4032).step_by(16) {
        for z in (-4032..=4032).step_by(16) {
            let surface = preview.geology_surface(x, z).unwrap();
            let name = match surface.biome {
                SurfaceBiome::Woodland if surface.height <= 66 => "temperate",
                SurfaceBiome::Desert => "desert",
                SurfaceBiome::Snowfield if surface.height < 45 => "snowfield",
                SurfaceBiome::Snowfield if surface.height >= 112 => "snow_peak",
                SurfaceBiome::ColdForest => "cold_forest",
                SurfaceBiome::Scrub => "scrub",
                SurfaceBiome::AlpineMeadow if surface.landform == Landform::Mountain => "mountain",
                SurfaceBiome::RockPeak => "peak",
                SurfaceBiome::Riverside if surface.height <= 22 => "river",
                _ => continue,
            };
            if surface.wet {
                continue;
            }
            if sites
                .get(name)
                .is_none_or(|(old_x, old_z, _): &(i32, i32, TerrainSurface)| {
                    x.abs() + z.abs() < old_x.abs() + old_z.abs()
                })
            {
                sites.insert(name, (x, z, surface));
            }
        }
    }
    for name in [
        "temperate",
        "desert",
        "snowfield",
        "snow_peak",
        "cold_forest",
        "scrub",
        "mountain",
        "peak",
        "river",
    ] {
        assert!(
            sites.contains_key(name),
            "the fixed seed has no review site for {name}"
        );
    }
    Ok(sites)
}

fn survey_points<'a>(
    sites: &'a BTreeMap<&'static str, (i32, i32, TerrainSurface)>,
) -> impl Iterator<Item = (i32, i32)> + 'a {
    ["river", "temperate"].into_iter().flat_map(|name| {
        let (x, z, _) = sites[name];
        (-5..=5).flat_map(move |dx| (-5..=5).map(move |dz| (x + dx * 32, z + dz * 32)))
    })
}

fn visit(game: &mut Game, x: i32, z: i32, y: i32) -> Result<(), &'static str> {
    for offset in [1, 2, 4, 7, 11] {
        if game
            .review_pose(
                [x as f32 + 0.5, (y + offset) as f32, z as f32 + 0.5],
                1.0,
                -0.18,
            )
            .is_ok()
        {
            return Ok(());
        }
    }
    Err("no safe review camera")
}

fn save_frame(game: &Game, root: &Path, name: &str) -> Result<(), Box<dyn std::error::Error>> {
    WorldStore::open(&root.join(format!("{name}.sqlite3")))?.save(game)?;
    Ok(())
}

fn grant(item: Item) -> Action {
    Action::Control(ControlAction::GiveCatalogItem {
        item,
        count: 1,
        remaining_durability: None,
    })
}

fn bag_slot(game: &Game, item: Item) -> usize {
    game.survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == item))
        .unwrap_or_else(|| panic!("item missing from bag: {item:?}"))
}

fn aim_animal(game: &mut Game, kind: AnimalKind) -> Result<Animal, String> {
    let animals = game.survival().unwrap().animals().to_vec();
    for animal in animals
        .into_iter()
        .filter(|animal| animal.kind == kind && !animal.young())
    {
        let [x, y, z] = animal.center_at(game.tick());
        let (sin, cos) = animal.pose(game.tick(), 0.0).heading.sin_cos();
        for dy in [0.0_f32, -0.6, 0.7] {
            for (dx, dz) in [
                (2.2 * cos + sin, -2.2 * sin + cos),
                (2.2 * cos - sin, -2.2 * sin - cos),
                (0.0, 2.4),
                (2.4, 0.0),
                (0.0, -2.4),
                (-2.4, 0.0),
            ] {
                let yaw = (-dx).atan2(dz);
                let pitch = (-1.62 - dy).atan2(dx.hypot(dz));
                if game
                    .review_pose([x + dx, y + dy, z + dz], yaw, pitch)
                    .is_ok()
                    && game
                        .target_animal()
                        .is_some_and(|target| target.id == animal.id)
                {
                    return Ok(animal);
                }
            }
        }
    }
    Err(format!("could not aim at {}", kind.label()))
}

fn replay_animals(game: &mut Game, directory: &Path) -> Result<Value, Box<dyn std::error::Error>> {
    game.step(Motion::default(), &[grant(Item::Cup), grant(Item::Shears)]);
    let cow = aim_animal(game, AnimalKind::Cow)?;
    save_frame(game, directory, "cow")?;
    let slot = bag_slot(game, Item::Cup);
    let action = |animal: Animal, slot| {
        Action::Survival(SurvivalAction::UseAnimal {
            id: animal.id,
            slot,
        })
    };
    let milk = game.step(Motion::default(), &[action(cow, slot)]);
    assert_eq!(milk.outcomes, [Outcome::SurvivalMessage("Milk collected")]);
    assert!(
        milk.sounds
            .iter()
            .any(|sound| sound.cue == SoundCue::Animal(AnimalKind::Cow, AnimalSound::Milk))
    );
    let sheep = aim_animal(game, AnimalKind::Sheep)?;
    save_frame(game, directory, "sheep")?;
    let slot = bag_slot(game, Item::Shears);
    let wool = game.step(Motion::default(), &[action(sheep, slot)]);
    assert_eq!(wool.outcomes, [Outcome::SurvivalMessage("Wool trimmed")]);
    assert!(
        wool.sounds
            .iter()
            .any(|sound| sound.cue == SoundCue::Animal(AnimalKind::Sheep, AnimalSound::Shear))
    );
    save_frame(game, directory, "sheep-shorn")?;
    let fish = aim_animal(game, AnimalKind::Fish)?;
    save_frame(game, directory, "fish")?;
    let caught = game.step(
        Motion::default(),
        &[Action::Survival(SurvivalAction::StrikeAnimal(fish.id))],
    );
    assert_eq!(
        caught.outcomes,
        [Outcome::SurvivalMessage("Animal harvested")]
    );
    assert!(
        caught
            .sounds
            .iter()
            .any(|sound| sound.cue == SoundCue::Animal(AnimalKind::Fish, AnimalSound::Death))
    );
    assert!(
        game.survival()
            .unwrap()
            .drops()
            .iter()
            .any(|drop| drop.stack.item == Item::Fish)
    );
    let recovery = replay_fish_recovery(game, fish, directory)?;
    let chicken = aim_animal(game, AnimalKind::Chicken)?;
    save_frame(game, directory, "chicken")?;
    let mut heard_egg = false;
    for _ in 0..(WORLD_DAY_TICKS / 8 + 20) {
        let step = game.step(Motion::default(), &[]);
        heard_egg |= step
            .sounds
            .iter()
            .any(|sound| sound.cue == SoundCue::Animal(AnimalKind::Chicken, AnimalSound::Egg));
    }
    let laid_egg = game
        .survival()
        .unwrap()
        .drops()
        .iter()
        .any(|drop| drop.stack.item == Item::Egg)
        || game.survival().unwrap().inventory().count(Item::Egg) > 0;
    assert!(laid_egg && heard_egg);
    aim_animal(game, AnimalKind::Pig)?;
    save_frame(game, directory, "pig")?;
    Ok(
        json!({"milk": cow.id, "wool": sheep.id, "fish": fish.id, "egg": chicken.id, "fish_recovery": recovery,
        "sound_events": ["entity.cow.milk", "entity.sheep.shear", "entity.salmon.death", "entity.chicken.egg"]}),
    )
}

fn replay_fish_recovery(
    game: &Game,
    fish: Animal,
    directory: &Path,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut store = WorldStore::open(&directory.join("fish-depleted.sqlite3"))?;
    store.save(game)?;
    let mut review = store.load()?.ok_or("missing save after fishing")?;
    assert_eq!(review.snapshot(), game.snapshot());
    let [x, _, z] = fish.position.0;
    let mut shore = None;
    for (x, z) in [(x + 35, z), (x - 35, z), (x, z + 35), (x, z - 35)] {
        let Some(surface) = review
            .terrain_preview()
            .and_then(|preview| preview.geology_surface(x, z))
        else {
            continue;
        };
        if !surface.wet && visit(&mut review, x, z, surface.height).is_ok() {
            shore = Some([x, z]);
            break;
        }
    }
    let shore = shore.ok_or("missing dry shore for fish recovery")?;
    for _ in 0..41 {
        review.step(Motion::default(), &[]);
    }
    let ids = |world: &Game| {
        world
            .survival()
            .unwrap()
            .animals()
            .iter()
            .filter(|animal| animal.kind == AnimalKind::Fish)
            .map(|animal| animal.id)
            .collect::<std::collections::BTreeSet<_>>()
    };
    let before = ids(&review);
    assert!(!before.contains(&fish.id));
    let mut observations = Vec::new();
    for (day, expected) in [(1, 0), (3, 1)] {
        let mut snapshot = review.snapshot();
        snapshot.tick = game.tick() + day * WORLD_DAY_TICKS + 60;
        review = Game::restore(snapshot)?;
        let prior = ids(&review);
        for _ in 0..41 {
            review.step(Motion::default(), &[]);
        }
        let added = ids(&review).difference(&prior).count();
        assert_eq!(added, expected, "fish recovery on day {day}");
        observations.push(json!({"day": day, "added": added}));
    }
    let after = ids(&review);
    let mut store = WorldStore::open(&directory.join("fish-recovered.sqlite3"))?;
    store.save(&review)?;
    review = store.load()?.ok_or("missing save after fish recovery")?;
    for _ in 0..41 {
        review.step(Motion::default(), &[]);
    }
    assert_eq!(ids(&review), after);
    Ok(
        json!({"shore": shore, "removed_id": fish.id, "checks": observations, "new_ids": after.difference(&before).collect::<Vec<_>>() }),
    )
}

fn natural_soybean(
    game: &Game,
    sites: &BTreeMap<&'static str, (i32, i32, TerrainSurface)>,
) -> Result<BlockPosition, &'static str> {
    let preview = game.terrain_preview().ok_or("missing preview")?;
    let mut surveyed = std::collections::BTreeSet::new();
    for (x, z) in survey_points(sites) {
        for dx in [0, -16, 16] {
            for dz in [0, -16, 16] {
                let (x, z) = (x + dx, z + dz);
                let Some(surface) = preview.geology_surface(x, z) else {
                    continue;
                };
                let section = BlockPosition([x, surface.height + 1, z]).split().0;
                if surveyed.insert(section)
                    && let Some(soybean) = soybean_in_section(preview, section)
                {
                    return Ok(soybean);
                }
            }
        }
    }
    Err("no naturally generated soybean found")
}

fn soybean_in_section(
    preview: engine_core::TerrainPreview<'_>,
    position: SectionPosition,
) -> Option<BlockPosition> {
    let section = preview.section(position)?;
    let index =
        SectionIndex::all().find(|index| section.states()[index.offset()] == WILD_SOYBEAN)?;
    position.origin().checked_offset(index.coordinates())
}

fn main_seed_habitat(crop: CropKind) -> SurfaceBiome {
    match crop {
        CropKind::Wheat | CropKind::Bean | CropKind::Strawberry => SurfaceBiome::Meadow,
        CropKind::Onion | CropKind::WhiteMushroom => SurfaceBiome::Woodland,
        CropKind::Tomato | CropKind::Peanut | CropKind::Cotton => SurfaceBiome::Scrub,
        CropKind::Rice
        | CropKind::Soybean
        | CropKind::Cucumber
        | CropKind::Watermelon
        | CropKind::SugarCane => SurfaceBiome::Riverside,
        CropKind::Potato => SurfaceBiome::ColdForest,
        CropKind::Carrot | CropKind::Cabbage => SurfaceBiome::AlpineMeadow,
        CropKind::Ginger => SurfaceBiome::Riverside,
        CropKind::Chili | CropKind::Cumin => SurfaceBiome::Scrub,
        CropKind::SichuanPepper | CropKind::StarAnise | CropKind::Garlic => SurfaceBiome::Woodland,
        CropKind::SpringOnion => SurfaceBiome::Meadow,
    }
}

fn replay_seed_sources(
    sites: &BTreeMap<&'static str, (i32, i32, TerrainSurface)>,
    directory: &Path,
) -> Result<Value, Box<dyn std::error::Error>> {
    let mut game = Game::geology_world(SEED);
    assert_eq!(
        game.survival()
            .unwrap()
            .inventory()
            .count(Item::EmergencyRation),
        1
    );
    // This replay documents the older geology profile. The Farmstead seed routes run
    // through the T0 survival tests.
    let crops: Vec<_> = CropKind::ALL
        .into_iter()
        .filter(|crop| !matches!(crop, CropKind::Cotton | CropKind::SugarCane))
        .collect();
    let preview = game
        .terrain_preview()
        .ok_or("missing seed review terrain")?;
    let mut sources: BTreeMap<&str, Vec<BlockPosition>> = BTreeMap::new();
    let mut surveyed = std::collections::BTreeSet::new();
    'survey: for ring in 0_i32..=24 {
        for name in [
            "river",
            "temperate",
            "scrub",
            "desert",
            "cold_forest",
            "mountain",
        ] {
            let (x0, z0, _) = sites[name];
            for (dx, dz) in (-ring..=ring)
                .flat_map(|x| (-ring..=ring).map(move |z| (x, z)))
                .filter(|&(x, z)| x.abs().max(z.abs()) == ring)
            {
                let (x, z) = (x0 + dx * 16, z0 + dz * 16);
                let Some(surface) = preview.geology_surface(x, z) else {
                    continue;
                };
                let position = BlockPosition([x, surface.height + 1, z]).split().0;
                if !surveyed.insert(position) {
                    continue;
                }
                let Some(section) = preview.section(position) else {
                    continue;
                };
                for (index, &state) in SectionIndex::all().zip(section.states()) {
                    if !is_wild_crop(state) {
                        continue;
                    }
                    let (crop, _) = crop_stage_for_block(state).unwrap();
                    let block = position
                        .origin()
                        .checked_offset(index.coordinates())
                        .unwrap();
                    let [x, _, z] = block.0;
                    let surface = preview.geology_surface(x, z).unwrap();
                    if surface.biome == main_seed_habitat(crop) {
                        let candidates = sources.entry(crop.label()).or_default();
                        if candidates.len() < 6 {
                            candidates.push(block);
                        }
                    }
                }
                if sources.len() == crops.len() && sources.values().all(|points| points.len() >= 3)
                {
                    break 'survey;
                }
            }
        }
    }
    let count = |game: &Game, crop| {
        game.survival()
            .unwrap()
            .inventory()
            .slots()
            .iter()
            .flatten()
            .filter(|stack| stack.seed_line().is_some_and(|line| line.crop == crop))
            .map(|stack| stack.count)
            .sum::<u16>()
    };
    let mut report = BTreeMap::new();
    for crop in crops {
        let points = sources
            .get(crop.label())
            .ok_or_else(|| format!("missing main habitat seed source for {}", crop.label()))?;
        let block = points
            .iter()
            .copied()
            .find(|&block| aim_at(&mut game, block).is_ok())
            .ok_or_else(|| format!("no reachable sample for {}", crop.label()))?;
        let before = count(&game, crop);
        game.step(
            Motion::default(),
            &[Action::Survival(SurvivalAction::Mine(8))],
        );
        let seed = game
            .survival()
            .unwrap()
            .drops()
            .iter()
            .find(|drop| drop.stack.seed_line().is_some_and(|line| line.crop == crop))
            .ok_or_else(|| format!("harvest did not drop {} seeds", crop.label()))?;
        let [x, y, z] = seed.center();
        game.review_pose([x, y + 0.1, z], 0.0, 0.0)?;
        for _ in 0..40 {
            game.step(Motion::default(), &[]);
        }
        assert_eq!(
            count(&game, crop),
            before + 1,
            "pickup failed for {}",
            crop.label()
        );
        report.insert(
            crop.label(),
            json!({"block": block, "biome": format!("{:?}", main_seed_habitat(crop))}),
        );
    }
    let mut store = WorldStore::open(&directory.join("seed-collection.sqlite3"))?;
    store.save(&game)?;
    let restored = store.load()?.ok_or("missing seed collection save")?;
    assert_eq!(game.snapshot(), restored.snapshot());
    assert_eq!(
        restored
            .survival()
            .unwrap()
            .inventory()
            .count(Item::EmergencyRation),
        1
    );
    Ok(json!(report))
}

fn aim_at(game: &mut Game, block: BlockPosition) -> Result<(), &'static str> {
    let [x, y, z] = block.0.map(|coord| coord as f32);
    for height in [0.0, 1.0, -1.0, 2.0] {
        for distance in [2.5_f32, 1.6, 3.5] {
            for (dx, dz, yaw) in [
                (0.0, 1.0, 0.0),
                (1.0, 0.0, -FRAC_PI_2),
                (0.0, -1.0, PI),
                (-1.0, 0.0, FRAC_PI_2),
            ] {
                let feet = [x + 0.5 + dx * distance, y + height, z + 0.5 + dz * distance];
                let pitch = (0.40 - height - 1.62).atan2(distance);
                if game.review_pose(feet, yaw, pitch).is_ok()
                    && game.aim().is_some_and(|hit| hit.block == block)
                {
                    return Ok(());
                }
            }
        }
    }
    Err("could not aim at the block")
}

fn fill_cup(game: &mut Game, near: BlockPosition) -> Result<BlockPosition, &'static str> {
    let slot = bag_slot(game, Item::Cup);
    let [x, _, z] = near.0;
    for dx in -18..=18 {
        for dz in -18..=18 {
            let [x, z] = [x + dx, z + dz];
            let Some(surface) = game
                .terrain_preview()
                .and_then(|preview| preview.geology_surface(x, z))
                .filter(|s| s.wet)
            else {
                continue;
            };
            let feet = [x as f32 + 0.5, (surface.height + 5) as f32, z as f32 + 0.7];
            if game.review_pose(feet, 0.0, -1.50).is_ok()
                && let Some(source) = game.water_target()
            {
                let filled = game.step(
                    Motion::default(),
                    &[Action::Survival(SurvivalAction::Load(slot))],
                );
                assert_eq!(filled.outcomes, [Outcome::SurvivalMessage("Cup filled")]);
                return Ok(source);
            }
        }
    }
    Err("could not fill a cup from the natural water near the field")
}

fn replay_farm(
    game: &mut Game,
    wild: BlockPosition,
    directory: &Path,
) -> Result<Value, Box<dyn std::error::Error>> {
    let soil = wild.checked_offset([0, -1, 0]).unwrap();
    let plant = wild;
    let click = |action| Action::Survival(action);
    aim_at(game, wild)?;
    game.step(
        Motion::default(),
        &[click(SurvivalAction::Mine(8)), grant(Item::Hoe)],
    );
    for _ in 0..23 {
        game.step(Motion::default(), &[]);
    }
    let seed = game
        .survival()
        .unwrap()
        .drops()
        .iter()
        .find(|drop| {
            drop.stack
                .seed_line()
                .is_some_and(|line| line.crop == CropKind::Soybean)
        })
        .ok_or("wild soybean did not produce seeds")?;
    let center = seed.center();
    game.review_pose(
        [
            wild.0[0] as f32 + 0.5,
            center[1] + 0.1,
            wild.0[2] as f32 + 0.5,
        ],
        0.0,
        0.0,
    )
    .map_err(|error| format!("soybean seed pickup at {wild:?}: {error}"))?;
    for _ in 0..32 {
        game.step(Motion::default(), &[]);
    }
    let slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| {
            stack.is_some_and(|stack| {
                stack
                    .seed_line()
                    .is_some_and(|line| line.crop == CropKind::Soybean)
            })
        })
        .ok_or("could not pick up soybean seeds")?;
    aim_at(game, soil)?;
    let hoe = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::Hoe))
        .unwrap();
    let tilled = game.step(Motion::default(), &[click(SurvivalAction::Till(hoe))]);
    assert!(
        game.world().block(soil).is_some_and(is_farmland),
        "{:?}",
        tilled.outcomes
    );
    let placed = game.step(Motion::default(), &[click(SurvivalAction::Sow(slot))]);
    assert!(matches!(
        placed.outcomes.as_slice(),
        [Outcome::SurvivalMessage("Seeds planted")]
    ));
    for _ in 0..14_000 {
        if game.world().block(plant) == Some(RIPE_SOYBEAN) {
            break;
        }
        game.step(Motion::default(), &[]);
    }
    assert_eq!(game.world().block(plant), Some(RIPE_SOYBEAN));
    aim_at(game, plant)?;
    save_frame(game, directory, "farm")?;
    let soy_before = game.survival().unwrap().inventory().count(Item::Soybean);
    game.step(Motion::default(), &[click(SurvivalAction::Mine(8))]);
    let all_drops = game.survival().unwrap().drops();
    assert!(
        all_drops
            .iter()
            .any(|drop| drop.stack.item == Item::Soybean)
    );
    assert!(all_drops.iter().any(|drop| {
        drop.stack
            .seed_line()
            .is_some_and(|line| line.crop == CropKind::Soybean)
    }));
    for _ in 0..23 {
        game.step(Motion::default(), &[]);
    }
    if let Some(center) = game
        .survival()
        .unwrap()
        .drops()
        .iter()
        .find(|drop| drop.stack.item == Item::Soybean)
        .map(|drop| drop.center())
    {
        game.review_pose(
            [
                plant.0[0] as f32 + 0.5,
                center[1] + 0.1,
                plant.0[2] as f32 + 0.5,
            ],
            0.0,
            0.0,
        )
        .map_err(|error| format!("soybean produce pickup at {plant:?}: {error}"))?;
        for _ in 0..32 {
            game.step(Motion::default(), &[]);
        }
    }
    assert!(game.survival().unwrap().inventory().count(Item::Soybean) > soy_before);
    game.step(Motion::default(), &[grant(Item::Wheat), grant(Item::Cup)]);
    let water_source = fill_cup(game, soil)?;
    let (recipe, _) = recipe_entries(Some(Item::SoyPorridge)).next().unwrap();
    game.step(Motion::default(), &[click(SurvivalAction::Craft(recipe))]);
    let slot = game
        .survival()
        .unwrap()
        .inventory()
        .slots()
        .iter()
        .position(|stack| stack.is_some_and(|stack| stack.item == Item::SoyPorridge))
        .ok_or("meal not crafted")?;
    let before = game.survival().unwrap().nutrition();
    game.step(Motion::default(), &[click(SurvivalAction::Eat(slot))]);
    let after_meal = game.survival().unwrap().nutrition();
    assert_ne!(before, after_meal);
    let hydration_before = game.survival().unwrap().hydration();
    fill_cup(game, soil)?;
    let water_slot = bag_slot(game, Item::WaterCup);
    game.step(Motion::default(), &[click(SurvivalAction::Eat(water_slot))]);
    let mode = game.survival().unwrap();
    assert!(mode.hydration() > hydration_before);
    assert_eq!(mode.nutrition(), after_meal);
    Ok(
        json!({"soil": soil.0, "crop": "soybean", "before": before, "after": after_meal,
            "water_source": water_source.0, "hydration_before_drinking": hydration_before,
            "hydration": mode.hydration(), "food": mode.food()}),
    )
}
