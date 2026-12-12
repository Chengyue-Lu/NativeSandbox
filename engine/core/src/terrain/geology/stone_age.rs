use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use crate::{
    AIR, BlockPosition, BlockState, DenseSection, Player, SectionPosition, SectionStorage,
    content::{
        CLAY, COARSE_DIRT, DIRT, FERN, GRASS, GRAVEL, SAND, SNOW, SPRING, WILD_GRASS, is_leaves,
        is_plant, is_solid,
    },
    crop_stage_for_block, is_wild_crop,
};

use super::{Column, Profile, RIVER_LEVEL, column, player_at, section, spawn};

const WALK_LIMIT: u16 = 64;
const CLAY_SWIM_LIMIT: u8 = 14;
const NEIGHBORS: [[i32; 2]; 4] = [[1, 0], [-1, 0], [0, 1], [0, -1]];

pub(crate) fn stone_age_spawn(seed: u64, profile: Profile) -> Player {
    let original = spawn(seed, profile);
    let [x, _, z] = original.feet.map(|v| v.floor() as i32);
    let mut survey = Survey::new(seed, profile);
    let camp = if survey.close_to_water([x, z]) {
        survey.supplied_from([x, z]).map(|bank| ([x, z], bank))
    } else {
        None
    }
    .or_else(|| survey.find_camp([x, z]));
    let Some((site, bank)) = camp else {
        return original;
    };
    let ([x, z], bank) = if profile.has_river_network() {
        survey.camp_near_leather(site).unwrap_or((site, bank))
    } else {
        (site, bank)
    };
    player_at(seed, profile, x, z, survey.column([x, z]).top, Some(bank))
}

struct Survey {
    seed: u64,
    profile: Profile,
    columns: HashMap<[i32; 2], Column>,
    pages: BTreeMap<SectionPosition, DenseSection>,
}

fn neighbors([x, z]: [i32; 2]) -> impl Iterator<Item = [i32; 2]> {
    NEIGHBORS.map(|[dx, dz]| [x + dx, z + dz]).into_iter()
}

impl Survey {
    fn new(seed: u64, profile: Profile) -> Self {
        Self {
            seed,
            profile,
            columns: HashMap::new(),
            pages: BTreeMap::new(),
        }
    }

    fn column(&mut self, at: [i32; 2]) -> Column {
        *self
            .columns
            .entry(at)
            .or_insert_with(|| column(self.seed, self.profile, at[0], at[1]))
    }

    fn block(&mut self, [x, z]: [i32; 2], y: i32) -> BlockState {
        let (page, index) = BlockPosition([x, y, z]).split();
        self.pages
            .entry(page)
            .or_insert_with(|| section(self.seed, self.profile, page, false))
            .get(index)
    }

    fn close_to_water(&mut self, [x, z]: [i32; 2]) -> bool {
        (-64..=64).step_by(8).any(|dz| {
            (-64..=64)
                .step_by(8)
                .any(|dx| self.column([x + dx, z + dz]).wet())
        })
    }

    fn find_camp(&mut self, [x, z]: [i32; 2]) -> Option<([i32; 2], [i32; 2])> {
        // Test the closest promising shelf first. The coarse search only proposes start cells.
        let network = self.profile.has_river_network();
        let spacing = if network { 8 } else { 16 };
        let per_region = if network { 5 } else { 3 };
        let mut candidates = Vec::new();
        for dz in (-768..=768).step_by(spacing) {
            for dx in (-768..=768).step_by(spacing) {
                let site = [x + dx, z + dz];
                let local = self.column(site);
                if (RIVER_LEVEL..=RIVER_LEVEL + 8).contains(&local.top)
                    && matches!(local.block(local.top), GRASS | SAND | GRAVEL)
                {
                    candidates.push((dx * dx + dz * dz, site));
                }
            }
        }
        candidates.sort_unstable();
        let mut tested = HashMap::<_, u8>::new();
        let distinct_banks = candidates.into_iter().filter(|&(_, [x, z])| {
            let count = tested
                .entry([x.div_euclid(64), z.div_euclid(64)])
                .or_default();
            if *count == per_region {
                return false;
            }
            *count += 1;
            true
        });
        distinct_banks
            .take(if network { 144 } else { 72 })
            .find_map(|(_, site)| self.supplied_from(site).map(|bank| (site, bank)))
    }

    fn camp_near_leather(&mut self, [x, z]: [i32; 2]) -> Option<([i32; 2], [i32; 2])> {
        if self.has_leather_habitat([x, z]) {
            return None;
        }
        // Prefer naturally occurring herds before sending players further from water and clay.
        let mut nearby: Vec<_> = (-96..=96)
            .step_by(16)
            .flat_map(|dx| {
                (-96..=96)
                    .step_by(16)
                    .map(move |dz| (dx * dx + dz * dz, [x + dx, z + dz]))
            })
            .collect();
        nearby.sort_unstable();
        let mut checked = 0;
        for (_, site) in nearby {
            let local = self.column(site);
            if !local.wet() && self.has_leather_habitat(site) && self.close_to_water(site) {
                checked += 1;
                if let Some(bank) = self.supplied_from(site) {
                    return Some((site, bank));
                }
                if checked == 12 {
                    break;
                }
            }
        }
        None
    }

    fn has_leather_habitat(&mut self, site: [i32; 2]) -> bool {
        crate::wildlife::leather_habitat_near(self.seed, site, |at| {
            let local = self.column(at);
            let y = local.top;
            if local.wet() || !matches!(local.block(y), GRASS | COARSE_DIRT) {
                return None;
            }
            let feet = self.block(at, y + 1);
            (matches!(self.block(at, y), GRASS | COARSE_DIRT)
                && (feet == AIR || is_plant(feet))
                && self.block(at, y + 2) == AIR)
                .then(|| local.beds.unwrap().biome)
        })
    }

    fn walkable(&mut self, at: [i32; 2], height: i32) -> bool {
        height >= RIVER_LEVEL
            && is_solid(self.block(at, height))
            && (1..=2).all(|up| {
                let state = self.block(at, height + up);
                state == SNOW || !is_solid(state)
            })
    }

    fn supplied_from(&mut self, start: [i32; 2]) -> Option<[i32; 2]> {
        let height = self.column(start).top;
        if !self.walkable(start, height) {
            return None;
        }
        let mut visited = HashSet::from([start]);
        let mut queue = VecDeque::from([(start, height, 0)]);
        let mut fibers = 0;
        let mut leaves = HashSet::new();
        let mut timber = false;
        let mut pebbles = 0;
        let mut sand = false;
        let mut edible = false;
        let mut seeds = false;
        let mut soil = false;
        let mut bank = None;
        let mut checked_water = HashSet::new();
        while let Some((at, y, distance)) = queue.pop_front() {
            let ground = self.block(at, y);
            let surface = self.block(at, y + 1);
            fibers += usize::from(matches!(surface, WILD_GRASS | FERN));
            sand |= ground == SAND || (self.profile.has_river_network() && ground == COARSE_DIRT);
            pebbles += if ground == GRAVEL {
                5
            } else if ground == SAND {
                3
            } else {
                0
            };
            soil |= matches!(ground, DIRT | GRASS) && surface == AIR;
            if is_wild_crop(surface)
                && let Some((crop, _)) = crop_stage_for_block(surface)
            {
                // Rice needs its own irrigated plot; verify a dry-land option around camp.
                seeds |= !crop.requires_adjacent_water();
                edible |= crop.produce().is_food();
            }
            if !timber || leaves.len() < 6 {
                for near in neighbors(at).chain([at]) {
                    for offset in 1..=4 {
                        let state = self.block(near, y + offset);
                        timber |= offset <= 2
                            && crate::content::log_item(state)
                                .is_some_and(crate::content::Item::is_raw_log);
                        if is_leaves(state) {
                            leaves.insert((near, y + offset));
                        }
                    }
                }
            }
            for next in neighbors(at) {
                let next_y = self.column(next).top;
                // A flush shoreline can be stepped onto from the water during ascent.
                if bank.is_none()
                    && y == RIVER_LEVEL
                    && next_y == RIVER_LEVEL - 1
                    && self.block(next, RIVER_LEVEL) == SPRING
                    && checked_water.insert(next)
                    && self.clay_from(next)
                {
                    bank = Some(at);
                }
                if distance < WALK_LIMIT
                    && y.abs_diff(next_y) <= 1
                    && !visited.contains(&next)
                    && self.walkable(next, next_y)
                {
                    visited.insert(next);
                    queue.push_back((next, next_y, distance + 1));
                }
            }
            if fibers >= 4
                && leaves.len() >= 6
                && timber
                && pebbles >= 60
                && sand
                && edible
                && (seeds || self.profile.has_river_network())
                && soil
                && bank.is_some()
            {
                return bank;
            }
        }
        None
    }

    fn clay_from(&mut self, shallows: [i32; 2]) -> bool {
        let mut visited = HashSet::from([shallows]);
        let mut water = VecDeque::from([(shallows, 0)]);
        while let Some((at, distance)) = water.pop_front() {
            let local = self.column(at);
            if local.block(local.top) == CLAY && self.block(at, local.top) == CLAY {
                return true;
            }
            if distance < CLAY_SWIM_LIMIT {
                for next in neighbors(at) {
                    let next_y = self.column(next).top;
                    if (RIVER_LEVEL - 8..RIVER_LEVEL).contains(&next_y)
                        && visited.insert(next)
                        && self.block(next, RIVER_LEVEL) == SPRING
                    {
                        water.push_back((next, distance + 1));
                    }
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CropKind;

    #[test]
    fn river_network_openings_keep_walkable_stone_age_materials() {
        let profile = Profile::RiverNetwork;
        let mut unsupplied = Vec::new();
        for seed in (0..=16).chain([20, 42, 1122]) {
            let player = stone_age_spawn(seed, profile);
            let [x, _, z] = player.feet.map(|coord| coord.floor() as i32);
            let mut survey = Survey::new(seed, profile);
            if survey.supplied_from([x, z]).is_none() {
                unsupplied.push((seed, x, z));
            }
        }
        assert!(unsupplied.is_empty(), "unsupplied openings: {unsupplied:?}");
    }

    #[test]
    fn farmstead_places_cotton_on_dry_ground_and_cane_beside_same_level_water() {
        let mut survey = Survey::new(1122, Profile::Farmstead);
        let start = stone_age_spawn(1122, Profile::Farmstead);
        let [x, _, z] = start.feet.map(|coordinate| coordinate.floor() as i32);
        let [mut cotton, mut cane] = [0, 0];
        for dx in -64..=64 {
            for dz in -64..=64 {
                let at = [x + dx, z + dz];
                let ground = survey.column(at).top;
                match survey.block(at, ground + 1) {
                    crate::content::WILD_COTTON => {
                        assert!(matches!(survey.block(at, ground), GRASS | COARSE_DIRT));
                        cotton += 1;
                    }
                    crate::content::WILD_SUGAR_CANE => {
                        assert!(matches!(survey.block(at, ground), GRASS | SAND));
                        assert!(
                            neighbors(at).any(|neighbor| survey.block(neighbor, ground) == SPRING)
                        );
                        cane += 1;
                    }
                    _ => {}
                }
            }
        }
        eprintln!("wild cotton: {cotton}; wild cane: {cane}");
        assert!(cotton > 0 && cane > 0);
    }

    #[test]
    fn farmstead_openings_reach_a_wild_wheat_patch_on_dry_land() {
        let profile = Profile::Farmstead;
        let mut distances = Vec::new();
        for seed in (0..=16).chain([20, 42, 1122, 8675309]) {
            let player = stone_age_spawn(seed, profile);
            let [x, _, z] = player.feet.map(|coord| coord.floor() as i32);
            let mut survey = Survey::new(seed, profile);
            let height = survey.column([x, z]).top;
            let mut visited = HashSet::from([[x, z]]);
            let mut queue = VecDeque::from([([x, z], height, 0)]);
            let mut wheat = None;
            while let Some((at, y, distance)) = queue.pop_front() {
                if survey.block(at, y + 1) == CropKind::Wheat.blocks()[0] {
                    wheat = Some(distance);
                    break;
                }
                for next in neighbors(at) {
                    let next_y = survey.column(next).top;
                    if distance < WALK_LIMIT
                        && y.abs_diff(next_y) <= 1
                        && visited.insert(next)
                        && survey.walkable(next, next_y)
                    {
                        queue.push_back((next, next_y, distance + 1));
                    }
                }
            }
            distances.push((seed, wheat));
        }
        eprintln!("path lengths to wheat: {distances:?}");
        assert!(distances.iter().all(|(_, wheat)| wheat.is_some()));
    }

    #[test]
    fn stone_age_moves_snowfield_openings_to_supplied_walkable_camps() {
        let profile = Profile::CropPatches;
        for seed in [9, 15] {
            let uphill = spawn(seed, profile).feet;
            let mut survey = Survey::new(seed, profile);
            let [old_x, _, old_z] = uphill.map(|coord| coord.floor() as i32);
            assert!(survey.supplied_from([old_x, old_z]).is_none());

            let player = stone_age_spawn(seed, profile);
            assert_ne!(player.feet, uphill);
            let [x, y, z] = player.feet.map(|coord| coord.floor() as i32);
            assert_eq!(survey.column([x, z]).top + 1, y);
            let bank = survey
                .supplied_from([x, z])
                .expect("walkable camp with materials");
            assert_eq!(survey.column(bank).top, RIVER_LEVEL);
            assert!(neighbors(bank).any(|water| {
                survey.block(water, RIVER_LEVEL) == SPRING
                    && survey.column(water).top == RIVER_LEVEL - 1
                    && survey.clay_from(water)
            }));
        }
    }
}
