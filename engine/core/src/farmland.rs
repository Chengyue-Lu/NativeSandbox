use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    BlockEdit, BlockPosition, DenseSection, SectionPosition, SectionStorage, TerrainPreview,
    WORLD_DAY_TICKS, World,
    content::{
        FluidKind, farmland_moisture, farmland_state, is_degraded_farmland, is_farmland, is_leaves,
        is_solid,
    },
    crop::is_cultivated_crop,
    soil::{Fertility, NATURAL},
    weather::{Season, Weather, WeatherKind, precipitation_kind},
};

const HOUR: u64 = WORLD_DAY_TICKS / 24;
const WET_STEP_TICKS: u64 = 100;
pub(crate) const SURFACE_WATER_LIMIT: u8 = 5;

fn dry_step_ticks(level: u8) -> u64 {
    match level {
        6.. => 200,
        4..=5 => 600,
        _ => 1_800,
    }
}
const PASSIVE_WATER_TARGETS: [u8; 4] = [4, 2, 1, 1];
const WATER_REACH: i32 = PASSIVE_WATER_TARGETS.len() as i32;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct NearbyWater {
    distance: Option<usize>,
    uncertain: bool,
}

impl NearbyWater {
    fn target(self) -> (u8, u64) {
        match self.distance {
            Some(distance) => (
                PASSIVE_WATER_TARGETS[distance - 1],
                distance as u64 * WET_STEP_TICKS,
            ),
            None => (0, WET_STEP_TICKS),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub(crate) struct Farmland {
    plots: Vec<Plot>,
    #[serde(default, skip_serializing_if = "Fertility::is_empty")]
    pub(crate) fertility: Fertility,
    #[serde(skip)]
    water_edits: BTreeSet<BlockPosition>,
    #[serde(skip)]
    sprinklers: BTreeSet<BlockPosition>,
    #[serde(default)]
    storming: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
struct Plot {
    position: BlockPosition,
    next_check: u64,
    last_dry_sample: Option<u64>,
    #[serde(default)]
    drying_ticks: u64,
    #[serde(default)]
    last_wet_sample: Option<u64>,
    #[serde(default)]
    saturated_since: Option<u64>,
    dry_since: Option<u64>,
    wet_fallow_since: Option<u64>,
}

impl Plot {
    fn new(position: BlockPosition) -> Self {
        Self {
            position,
            next_check: 0,
            last_dry_sample: None,
            drying_ticks: 0,
            last_wet_sample: None,
            saturated_since: None,
            dry_since: None,
            wet_fallow_since: None,
        }
    }

    fn pause_drying(&mut self, tick: u64) {
        if let Some(started) = self.last_dry_sample.take() {
            self.drying_ticks = self
                .drying_ticks
                .saturating_add(tick.saturating_sub(started));
        }
    }
}

impl Farmland {
    pub(crate) fn is_empty(&self) -> bool {
        self.plots.is_empty() && self.fertility.is_empty()
    }

    pub(crate) fn rich_count(&self) -> u32 {
        self.fertility
            .rich_positions()
            .filter(|position| {
                self.plots
                    .binary_search_by_key(position, |plot| plot.position)
                    .is_ok()
            })
            .count() as u32
    }

    pub(crate) fn receives_sprinkler(&self, position: BlockPosition) -> bool {
        self.sprinklers.contains(&position)
    }

    pub(crate) fn update_sprinklers(&mut self, coverage: &BTreeSet<BlockPosition>) {
        for soil in self.sprinklers.symmetric_difference(coverage) {
            if let Ok(index) = self.plots.binary_search_by_key(soil, |plot| plot.position) {
                self.plots[index].next_check = 0;
            }
        }
        self.sprinklers.clone_from(coverage);
    }

    pub(crate) fn hand_water(&mut self, position: BlockPosition, tick: u64) {
        if let Ok(index) = self
            .plots
            .binary_search_by_key(&position, |plot| plot.position)
        {
            let plot = &mut self.plots[index];
            plot.next_check = 0;
            plot.last_dry_sample = Some(tick);
            plot.drying_ticks = 0;
            plot.last_wet_sample = None;
            plot.saturated_since = None;
            plot.dry_since = None;
        }
    }

    pub(crate) fn notice_water_presence(&mut self, changed: &[BlockPosition]) {
        if !self.plots.is_empty() {
            self.water_edits.extend(changed.iter().copied());
        }
    }

    pub(crate) fn restore(&mut self, blocks: &BTreeSet<BlockPosition>) -> Result<(), &'static str> {
        if !self.fertility.valid()
            || self
                .plots
                .windows(2)
                .any(|pair| pair[0].position >= pair[1].position)
            || self
                .plots
                .iter()
                .any(|plot| !blocks.contains(&plot.position))
        {
            return Err("invalid farmland positions");
        }
        for &position in blocks {
            if let Err(index) = self
                .plots
                .binary_search_by_key(&position, |plot| plot.position)
            {
                self.plots.insert(index, Plot::new(position));
            }
        }
        Ok(())
    }

    pub(crate) fn notice(&mut self, world: &World<DenseSection>, edits: &[BlockEdit]) {
        if self.plots.is_empty() && !edits.iter().any(|edit| is_farmland(edit.state)) {
            return;
        }
        for &BlockEdit { position, state } in edits {
            let Some(before) = world.block(position) else {
                continue;
            };
            match (is_farmland(before), is_farmland(state)) {
                (false, true) => {
                    if let Err(index) = self
                        .plots
                        .binary_search_by_key(&position, |plot| plot.position)
                    {
                        self.plots.insert(index, Plot::new(position));
                    }
                }
                (true, false) => {
                    if is_degraded_farmland(before) {
                        self.fertility.set(position, 0);
                    }
                    if let Ok(index) = self
                        .plots
                        .binary_search_by_key(&position, |plot| plot.position)
                    {
                        self.plots.remove(index);
                    }
                }
                _ => {}
            }
            if !self.plots.is_empty()
                && world.finite_water().is_none()
                && (world.water_presence(position) == Some(true))
                    != (FluidKind::at(state) == Some(FluidKind::Water))
            {
                self.water_edits.insert(position);
            }
            if is_cultivated_crop(before) != is_cultivated_crop(state)
                && let Some(soil) = position.checked_offset([0, -1, 0])
                && let Ok(index) = self.plots.binary_search_by_key(&soil, |plot| plot.position)
            {
                self.plots[index].wet_fallow_since = None;
                self.plots[index].next_check = 0;
            }
        }
    }

    pub(crate) fn tick(
        &mut self,
        world: &World<DenseSection>,
        tick: u64,
        seed: u64,
        rain_terrain: Option<TerrainPreview<'_>>,
    ) -> Vec<BlockEdit> {
        let mut edits = Vec::new();
        if self.plots.is_empty() {
            self.water_edits.clear();
            return edits;
        }
        let storm = rain_terrain.filter(|_| Weather::at(seed, tick).kind == WeatherKind::Overcast);
        let rain_changed = self.storming != storm.is_some();
        self.storming = storm.is_some();
        let mut rain_pages = BTreeMap::new();
        let water_edits = std::mem::take(&mut self.water_edits);
        for plot in &mut self.plots {
            let [x, y, z] = plot.position.0;
            if tick < plot.next_check
                && !rain_changed
                && !water_edits.iter().any(|at| {
                    at.0[1] == y
                        && at.0[0].abs_diff(x).max(at.0[2].abs_diff(z)) <= WATER_REACH as u32
                })
            {
                continue;
            }
            let Some(state) = world.block(plot.position) else {
                plot.last_dry_sample = None;
                plot.last_wet_sample = None;
                plot.saturated_since = None;
                plot.dry_since = None;
                plot.wet_fallow_since = None;
                continue;
            };
            let Some(level) = farmland_moisture(state) else {
                continue;
            };
            let fertility = self.fertility.get(plot.position, state);
            plot.next_check = tick.saturating_add(HOUR);
            let water = water_nearby(world, plot.position);
            let rain = storm.is_some_and(|terrain| {
                precipitation_kind(
                    terrain.geology_surface(x, z).map(|surface| surface.biome),
                    Season::at(tick),
                ) == WeatherKind::Rain
                    && exposed(world, Some(terrain), plot.position, &mut rain_pages)
            });
            let irrigated = self.sprinklers.contains(&plot.position);
            let natural_paddy = water.distance == Some(1)
                && plot
                    .position
                    .checked_offset([0, 1, 0])
                    .and_then(|crop| world.block(crop))
                    .is_some_and(|crop| {
                        matches!(crop, crate::content::RICE_CROP..=crate::content::RIPE_RICE)
                    })
                && crate::survival::has_adjacent_crop_water(world, plot.position);
            let (target, interval) = if irrigated || natural_paddy {
                (7, WET_STEP_TICKS)
            } else if rain {
                (SURFACE_WATER_LIMIT, WET_STEP_TICKS)
            } else {
                water.target()
            };
            let can_dry = !irrigated && !natural_paddy && (rain || !water.uncertain);
            let mut new_level = level;
            if level > target && can_dry {
                plot.last_wet_sample = None;
                plot.saturated_since = None;
                let start = *plot.last_dry_sample.get_or_insert(tick);
                let elapsed = plot.drying_ticks.saturating_add(tick.saturating_sub(start));
                let duration = dry_step_ticks(level);
                if elapsed >= duration {
                    new_level -= 1;
                    plot.drying_ticks = 0;
                    plot.last_dry_sample = (new_level > target).then_some(tick);
                    if new_level > target {
                        plot.next_check = plot
                            .next_check
                            .min(tick.saturating_add(dry_step_ticks(new_level)));
                    }
                } else {
                    plot.next_check = plot.next_check.min(tick.saturating_add(duration - elapsed));
                }
            } else {
                plot.pause_drying(tick);
                if level < target {
                    let sample = *plot.last_wet_sample.get_or_insert(tick);
                    if tick.saturating_sub(sample) >= interval {
                        new_level += 1;
                        plot.drying_ticks = 0;
                        plot.last_wet_sample = (new_level < target).then_some(tick);
                    }
                    if let Some(sample) = plot.last_wet_sample {
                        plot.next_check = plot.next_check.min(sample.saturating_add(interval));
                    }
                } else {
                    plot.last_wet_sample = None;
                }
                // A brief pulse only pauses drying. At full moisture a complete
                // watering step replenishes the remainder of the same band.
                if irrigated && level == 7 && plot.drying_ticks != 0 {
                    let start = *plot.saturated_since.get_or_insert(tick);
                    let replenished = start.saturating_add(WET_STEP_TICKS);
                    if tick >= replenished {
                        plot.drying_ticks = 0;
                        plot.saturated_since = None;
                    } else {
                        plot.next_check = plot.next_check.min(replenished);
                    }
                } else {
                    plot.saturated_since = None;
                }
            }

            let mut reserve = fertility;
            if new_level == 0 && target == 0 && can_dry {
                let dry = *plot.dry_since.get_or_insert(tick);
                let degrade_at = dry.saturating_add(WORLD_DAY_TICKS / 2);
                if tick >= degrade_at {
                    reserve = 0;
                } else {
                    plot.next_check = plot.next_check.min(degrade_at);
                }
            } else {
                plot.dry_since = None;
            }
            let fallow = reserve < NATURAL
                && new_level > 0
                && plot
                    .position
                    .checked_offset([0, 1, 0])
                    .and_then(|at| world.block(at))
                    == Some(crate::AIR);
            if fallow {
                let since = *plot.wet_fallow_since.get_or_insert(tick);
                let recovered_at = since.saturating_add(WORLD_DAY_TICKS);
                if tick < recovered_at {
                    plot.next_check = plot.next_check.min(recovered_at);
                } else {
                    plot.wet_fallow_since = None;
                    reserve = NATURAL;
                }
            } else {
                plot.wet_fallow_since = None;
            }
            if reserve != fertility {
                self.fertility.set(plot.position, reserve);
            }
            let next = farmland_state(new_level, reserve == 0);
            if next != state {
                edits.push(BlockEdit {
                    position: plot.position,
                    state: next,
                });
            }
        }
        edits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AIR, Game, WorldBounds,
        content::{CROP, FARMLAND, GLASS, SPRING},
    };

    fn edit(world: &mut World<DenseSection>, position: BlockPosition, state: crate::BlockState) {
        world.apply(&[BlockEdit { position, state }]).unwrap();
    }

    #[test]
    fn water_search_is_horizontal_and_unloaded_neighbors_are_unknown() {
        let bounds =
            WorldBounds::new(BlockPosition([0, 0, 0]), BlockPosition([31, 15, 15])).unwrap();
        let mut world =
            World::with_bounds(bounds, [SectionPosition::new([0, 0, 0]).unwrap()]).unwrap();
        let plot = BlockPosition([7, 7, 7]);
        for offset in [[5, 0, 0], [0, 1, 1], [0, -1, 1]] {
            edit(&mut world, plot.checked_offset(offset).unwrap(), SPRING);
        }
        assert_eq!(
            water_nearby(&world, plot),
            NearbyWater {
                distance: None,
                uncertain: false
            }
        );
        edit(&mut world, plot.checked_offset([5, 0, 0]).unwrap(), AIR);
        assert_eq!(
            water_nearby(&world, BlockPosition([15, 7, 7])),
            NearbyWater {
                distance: None,
                uncertain: true
            }
        );
        edit(&mut world, plot.checked_offset([4, 0, 4]).unwrap(), SPRING);
        assert_eq!(
            water_nearby(&world, plot),
            NearbyWater {
                distance: Some(4),
                uncertain: false
            }
        );
        assert_eq!(
            water_nearby(&world, BlockPosition([15, 7, 7])),
            NearbyWater {
                distance: Some(4),
                uncertain: true
            }
        );
    }

    #[test]
    fn distance_caps_passive_water_and_sprinklers_top_up_without_instant_drying() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let source = BlockPosition([7, 7, 7]);
        let plots: [BlockPosition; 5] =
            std::array::from_fn(|index| source.checked_offset([index as i32 + 1, 0, 0]).unwrap());
        edit(&mut world, source, SPRING);
        for at in plots {
            edit(&mut world, at, FARMLAND);
        }
        let mut soil = Farmland::default();
        soil.restore(&BTreeSet::from(plots)).unwrap();
        let advance = |soil: &mut Farmland, world: &mut World<DenseSection>, ticks| {
            for tick in ticks {
                let wetness = soil.tick(world, tick, 0, None);
                world.apply(&wetness).unwrap();
            }
        };
        let levels = |world: &World<DenseSection>| {
            plots.map(|at| farmland_moisture(world.block(at).unwrap()).unwrap())
        };
        advance(&mut soil, &mut world, 0..WET_STEP_TICKS);
        assert_eq!(levels(&world), [0; 5]);
        advance(&mut soil, &mut world, WET_STEP_TICKS..800);
        assert_eq!(levels(&world), [4, 2, 1, 1, 0]);
        soil.update_sprinklers(&BTreeSet::from([plots[2]]));
        advance(&mut soil, &mut world, 800..1401);
        assert_eq!(levels(&world), [4, 2, 7, 1, 0]);
        soil.update_sprinklers(&BTreeSet::new());
        advance(&mut soil, &mut world, 1401..1401 + dry_step_ticks(7));
        assert_eq!(levels(&world), [4, 2, 7, 1, 0]);
        advance(&mut soil, &mut world, 1401 + dry_step_ticks(7)..8402);
        assert_eq!(levels(&world), [4, 2, 1, 1, 0]);
    }

    #[test]
    fn rain_wets_open_soil_but_glass_blocks_it() {
        let game = Game::geology_world(1122);
        let mut world = World::new([SectionPosition::new([0, 4, 0]).unwrap()]);
        let open = BlockPosition([6, 70, 6]);
        let covered = BlockPosition([9, 70, 6]);
        edit(&mut world, open, FARMLAND);
        edit(&mut world, covered, FARMLAND);
        edit(
            &mut world,
            covered.checked_offset([0, 3, 0]).unwrap(),
            GLASS,
        );
        let mut soil = Farmland::default();
        soil.restore(&BTreeSet::from([open, covered])).unwrap();
        let storm = (1..32)
            .map(|window| window * 6_000 + 200)
            .find(|&tick| Weather::at(1122, tick).kind == WeatherKind::Overcast)
            .unwrap();
        assert!(
            soil.tick(&world, storm, 1122, game.terrain_preview())
                .is_empty()
        );
        assert_eq!(
            soil.tick(&world, storm + WET_STEP_TICKS, 1122, game.terrain_preview()),
            [BlockEdit {
                position: open,
                state: farmland_state(1, false)
            }]
        );
    }

    #[test]
    fn full_soil_takes_350_seconds_to_dry_and_recovers_after_one_sprinkler_step() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let at = BlockPosition([7, 7, 7]);
        edit(&mut world, at, farmland_state(7, false));
        let mut fields = Farmland::default();
        fields.restore(&BTreeSet::from([at])).unwrap();
        let step = |fields: &mut Farmland, world: &mut World<DenseSection>, tick| {
            world.apply(&fields.tick(world, tick, 0, None)).unwrap();
            world.block(at).unwrap()
        };
        for (seconds, level) in [
            (0, 7),
            (10, 6),
            (20, 5),
            (50, 4),
            (80, 3),
            (170, 2),
            (260, 1),
            (350, 0),
        ] {
            assert_eq!(
                step(&mut fields, &mut world, seconds * 20),
                farmland_state(level, false)
            );
        }
        let running = (fields.clone(), world.block(at));
        assert_eq!(
            step(&mut fields, &mut world, 950 * 20),
            farmland_state(0, true)
        );
        fields = running.0;
        edit(&mut world, at, running.1.unwrap());
        fields.update_sprinklers(&BTreeSet::from([at]));
        for (tick, level) in [(12000, 0), (12099, 0), (12100, 1)] {
            assert_eq!(
                step(&mut fields, &mut world, tick),
                farmland_state(level, false)
            );
        }
    }

    #[test]
    fn brief_sprinkler_pulses_pause_the_same_drying_step() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let at = BlockPosition([7, 7, 7]);
        edit(&mut world, at, farmland_state(7, false));
        let mut fields = Farmland::default();
        fields.restore(&BTreeSet::from([at])).unwrap();
        let pulse = BTreeSet::from([at]);
        let step = |fields: &mut Farmland, world: &mut World<DenseSection>, tick| {
            world.apply(&fields.tick(world, tick, 0, None)).unwrap();
            farmland_moisture(world.block(at).unwrap()).unwrap()
        };
        assert_eq!(step(&mut fields, &mut world, 0), 7);
        for tick in [150, 190] {
            fields.update_sprinklers(&pulse);
            assert_eq!(step(&mut fields, &mut world, tick), 7);
            fields.update_sprinklers(&BTreeSet::new());
            assert_eq!(step(&mut fields, &mut world, tick + 20), 7);
        }
        assert_eq!(step(&mut fields, &mut world, 239), 7);
        assert_eq!(step(&mut fields, &mut world, 240), 6);
    }

    #[test]
    fn rain_allows_excess_sprinkler_water_to_drain_to_its_own_cap() {
        let game = Game::geology_world(1122);
        let mut world = World::new([SectionPosition::new([0, 4, 0]).unwrap()]);
        let at = BlockPosition([6, 70, 6]);
        edit(&mut world, at, farmland_state(7, false));
        let mut fields = Farmland::default();
        fields.restore(&BTreeSet::from([at])).unwrap();
        let storm = (1..32)
            .map(|window| window * 6000 + 200)
            .find(|&tick| Weather::at(1122, tick).kind == WeatherKind::Overcast)
            .unwrap();
        for (delay, level) in [(0, 7), (199, 7), (200, 6), (399, 6), (400, 5), (1400, 5)] {
            let edits = fields.tick(&world, storm + delay, 1122, game.terrain_preview());
            world.apply(&edits).unwrap();
            assert_eq!(world.block(at), Some(farmland_state(level, false)));
        }
    }

    #[test]
    fn prolonged_dryness_degrades_planted_soil_and_wet_fallow_restores_it() {
        let mut world = World::new([SectionPosition::new([0, 0, 0]).unwrap()]);
        let plot = BlockPosition([7, 7, 7]);
        let plant = plot.checked_offset([0, 1, 0]).unwrap();
        let channel = plot.checked_offset([1, 0, 0]).unwrap();
        edit(&mut world, plot, FARMLAND);
        let mut soil = Farmland::default();
        soil.restore(&BTreeSet::from([plot])).unwrap();
        let step = |soil: &mut Farmland, world: &mut World<DenseSection>, tick| {
            let changes = soil.tick(world, tick, 0, None);
            world.apply(&changes).unwrap();
            world.block(plot).unwrap()
        };
        let alter = |soil: &mut Farmland, world: &mut World<DenseSection>, position, state| {
            let edit = BlockEdit { position, state };
            soil.notice(world, &[edit]);
            world.apply(&[edit]).unwrap();
        };
        alter(&mut soil, &mut world, channel, SPRING);
        alter(&mut soil, &mut world, plant, CROP);
        assert_eq!(step(&mut soil, &mut world, 0), FARMLAND);
        for level in 1..=4 {
            assert_eq!(
                step(&mut soil, &mut world, u64::from(level) * WET_STEP_TICKS),
                farmland_state(level, false)
            );
        }
        assert_eq!(world.block(channel), Some(SPRING));
        alter(&mut soil, &mut world, channel, AIR);
        let drained_at = 4 * WET_STEP_TICKS + 1;
        assert_eq!(
            step(&mut soil, &mut world, drained_at),
            farmland_state(4, false)
        );
        for (ticks, level) in [(600, 3), (2400, 2), (4200, 1), (6000, 0)] {
            assert_eq!(
                step(&mut soil, &mut world, drained_at + ticks),
                farmland_state(level, false)
            );
        }
        let degraded = drained_at + 6000 + WORLD_DAY_TICKS / 2;
        assert_eq!(
            step(&mut soil, &mut world, degraded - 1),
            farmland_state(0, false)
        );
        assert_eq!(
            step(&mut soil, &mut world, degraded),
            farmland_state(0, true)
        );
        alter(&mut soil, &mut world, channel, SPRING);
        let rewetted_at = degraded + 1;
        assert_eq!(
            step(&mut soil, &mut world, rewetted_at),
            farmland_state(0, true)
        );
        for level in 1..=4 {
            assert_eq!(
                step(
                    &mut soil,
                    &mut world,
                    rewetted_at + u64::from(level) * WET_STEP_TICKS
                ),
                farmland_state(level, true)
            );
        }
        let still_planted = rewetted_at + WORLD_DAY_TICKS;
        assert_eq!(
            step(&mut soil, &mut world, still_planted),
            farmland_state(4, true)
        );
        alter(&mut soil, &mut world, plant, AIR);
        let empty = still_planted + 1;
        assert_eq!(step(&mut soil, &mut world, empty), farmland_state(4, true));
        assert_eq!(
            step(&mut soil, &mut world, empty + WORLD_DAY_TICKS - HOUR),
            farmland_state(4, true)
        );
        assert_eq!(
            step(&mut soil, &mut world, empty + WORLD_DAY_TICKS),
            farmland_state(4, false)
        );
        assert!(soil.fertility.is_empty());
        for reserve in [1, 2] {
            let start = empty + u64::from(reserve) * WORLD_DAY_TICKS * 2;
            soil.fertility.set(plot, reserve);
            step(&mut soil, &mut world, start);
            step(&mut soil, &mut world, start + WORLD_DAY_TICKS - 1);
            assert_eq!(soil.fertility.get(plot, FARMLAND), reserve);
            step(&mut soil, &mut world, start + WORLD_DAY_TICKS);
            assert!(soil.fertility.is_empty());
        }
    }
}

fn water_nearby(world: &World<DenseSection>, position: BlockPosition) -> NearbyWater {
    let mut uncertain = false;
    for distance in 1..=WATER_REACH {
        let mut ring_unknown = false;
        for dx in -distance..=distance {
            for dz in -distance..=distance {
                if dx.abs().max(dz.abs()) != distance {
                    continue;
                }
                let Some(at) = position.checked_offset([dx, 0, dz]) else {
                    continue;
                };
                match world.water_presence(at) {
                    Some(true) => {
                        return NearbyWater {
                            distance: Some(distance as usize),
                            uncertain,
                        };
                    }
                    None => ring_unknown = true,
                    Some(false) => {}
                }
            }
        }
        // An unloaded cell in the same ring cannot yield a higher cap than known water.
        uncertain |= ring_unknown;
    }
    NearbyWater {
        distance: None,
        uncertain,
    }
}

fn exposed(
    world: &World<DenseSection>,
    terrain: Option<TerrainPreview<'_>>,
    position: BlockPosition,
    generated: &mut BTreeMap<SectionPosition, DenseSection>,
) -> bool {
    let Some(bounds) = world.bounds() else {
        return false;
    };
    let [x, soil_y, z] = position.0;
    let high = bounds.vertical_range()[1];
    let [sx, sy, sz] = position.split().0.coordinates();
    for page_y in sy..=high.div_euclid(16) {
        let Some(section) = SectionPosition::new([sx, page_y, sz]) else {
            return false;
        };
        let resident = world.section(section);
        let page = if let Some(page) = resident {
            page
        } else if let Some(preview) = terrain {
            if preview.is_empty_above_ground(section) {
                continue;
            }
            if !generated.contains_key(&section)
                && let Some(page) = preview.section(section)
            {
                generated.insert(section, page);
            }
            let Some(page) = generated.get(&section) else {
                return false;
            };
            page
        } else {
            return false;
        };
        let y = section.origin().0[1];
        for y in (soil_y + 1).max(y)..=high.min(y + 15) {
            let at = BlockPosition([x, y, z]);
            let state = page.get(at.split().1);
            let liquid = if resident.is_some() {
                world.fluid_at(at).is_some()
            } else {
                FluidKind::at(state).is_some()
            };
            if is_solid(state) || is_leaves(state) || liquid {
                return false;
            }
        }
    }
    true
}
