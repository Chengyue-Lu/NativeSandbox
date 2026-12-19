use std::sync::LazyLock;

use crate::{
    BlockPosition, BlockState, DenseSection, Game, SECTION_EDGE, SectionPosition, TerrainPreview,
    WORLD_DAY_TICKS, Weather, World,
    content::{
        self, FIRE, FROSTED_GLASS, FURNACE, FluidKind, GLASS, GLASS_PANE, HOPPER, ICE, LAMP,
        MODULE_SMELTER, SNOW, STONE_BOUND_CHEST, TORCH, WOOD_SLAB,
    },
};

pub const MAX_LIGHT: u8 = 15;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct LightLevel(u8);

impl LightLevel {
    pub const DARK: Self = Self(0);
    pub const SKY: Self = Self(MAX_LIGHT << 4);

    pub const fn new(sky: u8, block: u8) -> Self {
        Self((sky << 4) | block)
    }

    pub const fn sky(self) -> u8 {
        self.0 >> 4
    }

    pub const fn block(self) -> u8 {
        self.0 & MAX_LIGHT
    }

    pub const fn packed(self) -> u32 {
        self.0 as u32
    }
}

#[inline]
pub fn emission(state: BlockState, lit_furnace: bool) -> u8 {
    if lit_furnace && matches!(state, FURNACE | MODULE_SMELTER) {
        return 13;
    }
    block_optics(state).emission
}

fn intrinsic_emission(state: BlockState) -> u8 {
    match state {
        TORCH => 14,
        content::CLAY_OIL_LAMP_LIT..=content::CLAY_OIL_LAMP_LAST => 10,
        content::FIELD_HEATER_LIT..=content::FIELD_HEATER_LAST => 8,
        LAMP | FIRE => 15,
        content::CHARCOAL_LIT => 5,
        state if let Some((phase, _)) = content::brick_charcoal_pit(state) => match phase {
            content::BRICK_CHARCOAL_PIT_LIT => 5,
            content::BRICK_CHARCOAL_PIT_COVERED => 4,
            content::BRICK_CHARCOAL_PIT_COOLING => 1,
            _ => 0,
        },
        content::BRICK_DRYER_CORE_LIT..=content::BRICK_DRYER_CORE_LIT_LAST => 4,
        content::BRICK_OVEN_LIT..=content::BRICK_OVEN_LAST => 8,
        content::KILN_CORE_LIT..=content::KILN_CORE_LIT_LAST
        | content::LARGE_KILN_CORE_LIT..=content::LARGE_KILN_CORE_LAST => 12,
        state if content::lit_campfire(state) => 15,
        state if FluidKind::at(state) == Some(FluidKind::Lava) => 15,
        _ => 0,
    }
}

fn opacity(state: BlockState) -> u8 {
    match state {
        GLASS
        | FROSTED_GLASS
        | GLASS_PANE
        | STONE_BOUND_CHEST
        | content::WOODEN_BOX
        | HOPPER
        | WOOD_SLAB
        | SNOW
        | content::FARM_TABLE
        | content::STONE_MORTAR
        | content::DRYING_RACK
        | content::WOODEN_WATERWHEEL..=content::SHORT_AXLE_Z
        | content::SHORT_AXLE_Y..=content::DRIVE_LAST
        | content::WOODEN_FLUME..=content::WOODEN_SPRINKLER_WEST
        | content::WIDE_WATER_PIPE..=content::WOODEN_WATER_JUNCTION_WEST
        | content::SIEVE_FRAME
        | content::SIEVE
        | content::WOODEN_BELLOWS..=content::WOODEN_BELLOWS_WEST => 0,
        state if content::is_farmland(state) || content::straw_bed(state).is_some() => 0,
        state if crate::shelter::is_post(state) => 0,
        ICE => 1,
        state if content::is_leaves(state) => 1,
        state if FluidKind::at(crate::FluidState::flow_view(state)).is_some() => 1,
        state if content::is_solid(state) => MAX_LIGHT,
        _ => 0,
    }
}

pub fn blocks_light(state: BlockState) -> bool {
    opacity(state) == MAX_LIGHT
}

fn covers_bottom(state: BlockState) -> bool {
    matches!(state, WOOD_SLAB | SNOW)
        || content::is_farmland(state)
        || content::straw_bed(state).is_some()
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SkyColumn {
    first_clear: i32,
    unknown_below: bool,
}

impl SkyColumn {
    pub const UNKNOWN: Self = Self {
        first_clear: i32::MAX,
        unknown_below: true,
    };

    pub fn exposed(self, y: i32) -> Option<bool> {
        if y >= self.first_clear {
            Some(true)
        } else if self.unknown_below {
            None
        } else {
            Some(false)
        }
    }

    pub fn first_clear(self) -> i32 {
        self.first_clear
    }
}

pub const SKY_COLUMN_COUNT: usize = (SECTION_EDGE * SECTION_EDGE) as usize;

/// Read authoritative pages first. Generated preview pages fill known, unedited space.
pub fn sky_columns(
    world: &World<DenseSection>,
    preview: Option<TerrainPreview<'_>>,
    column: [i32; 2],
) -> [SkyColumn; SKY_COLUMN_COUNT] {
    sky_columns_cached(world, preview, column, None, |_| None)
}

/// Skip known empty generated pages and reuse cached terrain. Live pages and their fluids take precedence.
pub fn sky_columns_cached<'a>(
    world: &World<DenseSection>,
    preview: Option<TerrainPreview<'_>>,
    [sx, sz]: [i32; 2],
    generated_top: Option<i32>,
    cached: impl Fn(SectionPosition) -> Option<&'a DenseSection>,
) -> [SkyColumn; SKY_COLUMN_COUNT] {
    let Some(bounds) = world.bounds() else {
        return [SkyColumn::UNKNOWN; SKY_COLUMN_COUNT];
    };
    let [min, max] = bounds.vertical_range();
    let mut result = [SkyColumn {
        first_clear: min,
        unknown_below: false,
    }; SKY_COLUMN_COUNT];
    let mut open = [true; SKY_COLUMN_COUNT];
    let mut unresolved = SKY_COLUMN_COUNT;
    let width = SECTION_EDGE as usize;
    for sy in (min.div_euclid(SECTION_EDGE)..=max.div_euclid(SECTION_EDGE)).rev() {
        let Some(pos) = SectionPosition::new([sx, sy, sz]) else {
            break;
        };
        let resident = world.section(pos);
        if resident.is_none()
            && (generated_top.is_some_and(|top| sy > top)
                || preview.is_some_and(|source| source.is_empty_above_ground(pos)))
        {
            continue;
        }
        let available = resident.or_else(|| cached(pos));
        let generated = if available.is_none() {
            preview.and_then(|source| source.section(pos))
        } else {
            None
        };
        let y0 = pos.origin().0[1];
        let low = min.max(y0);
        let high = max.min(y0 + SECTION_EDGE - 1);
        let Some(page) = available.or(generated.as_ref()) else {
            for (sample, open) in result.iter_mut().zip(open) {
                if open {
                    *sample = SkyColumn {
                        first_clear: high + 1,
                        unknown_below: true,
                    };
                }
            }
            break;
        };
        let fluids = world.section_fluids(pos);
        if page.is_implicit_air() && fluids.is_none() {
            continue;
        }
        let data = page.states();
        for y in (low..=high).rev() {
            let offset = (y - y0) as usize * SKY_COLUMN_COUNT;
            for z in 0..width {
                for x in 0..width {
                    let index = x + z * width;
                    if !open[index] {
                        continue;
                    }
                    let slot = offset + index;
                    let state = fluids
                        .and_then(|layer| layer[slot])
                        .map_or(data[slot], |fluid| fluid.project(data[slot]));
                    let cutoff = if opacity(state) != 0 {
                        y + 1
                    } else if covers_bottom(state) {
                        y
                    } else {
                        continue;
                    };
                    result[index] = SkyColumn {
                        first_clear: cutoff,
                        unknown_below: false,
                    };
                    open[index] = false;
                    unresolved -= 1;
                }
            }
            if unresolved == 0 {
                return result;
            }
        }
    }
    result
}

#[derive(Clone, Copy)]
pub struct LightCell {
    pub block: Option<BlockState>,
    pub direct_sky: bool,
    pub emission: u8,
}

#[derive(Clone, Copy)]
struct Optics {
    loss: u8,
    lower_face: bool,
}

#[derive(Clone, Copy)]
struct BlockOptics {
    propagation: Optics,
    emission: u8,
}

fn compute_block_optics(state: BlockState) -> BlockOptics {
    BlockOptics {
        propagation: Optics {
            loss: opacity(state).max(1),
            lower_face: covers_bottom(state),
        },
        emission: intrinsic_emission(state),
    }
}

static BLOCK_OPTICS: LazyLock<[BlockOptics; content::LAST_BLOCK as usize + 1]> =
    LazyLock::new(|| std::array::from_fn(|state| compute_block_optics(state as BlockState)));

#[inline]
fn block_optics(state: BlockState) -> BlockOptics {
    BLOCK_OPTICS
        .get(state as usize)
        .copied()
        .unwrap_or_else(|| compute_block_optics(state))
}

/// The samples are laid out X first, then Y, then Z. All values are independent of rendering.
pub fn propagate(edge: usize, mut sample: impl FnMut(usize) -> LightCell) -> Vec<LightLevel> {
    let plane = edge * edge;
    let count = edge * plane;
    let mut optics = Vec::with_capacity(count);
    let mut result = Vec::with_capacity(count);
    let mut sources = std::array::from_fn::<_, 16, _>(|_| Vec::new());
    for index in 0..count {
        let cell = sample(index);
        let sky = if cell.direct_sky && cell.block.is_some() {
            MAX_LIGHT
        } else {
            0
        };
        optics.push(cell.block.map_or(
            Optics {
                loss: MAX_LIGHT,
                lower_face: false,
            },
            |state| block_optics(state).propagation,
        ));
        result.push(LightLevel::new(sky, cell.emission));
        if cell.emission > 1 {
            sources[cell.emission as usize].push(index);
        }
    }

    let neighbors = |index: usize| {
        let x = index % edge;
        let y = index / edge % edge;
        let z = index / plane;
        [
            (x > 0).then(|| index - 1),
            (x + 1 < edge).then(|| index + 1),
            (y > 0).then(|| index - edge),
            (y + 1 < edge).then(|| index + edge),
            (z > 0).then(|| index - plane),
            (z + 1 < edge).then(|| index + plane),
        ]
    };
    let allows = |from: usize, into: usize, dir: usize| {
        !(dir == 2 && optics[from].lower_face || dir == 3 && optics[into].lower_face)
    };
    let mut sky_queue = std::array::from_fn::<_, 16, _>(|_| Vec::new());
    // Most outdoor cells are already at 15. Seed only the shaded side of the boundary.
    if result.iter().any(|levels| levels.sky() == MAX_LIGHT) {
        for index in 0..count {
            if result[index].sky() != 0 || optics[index].loss == MAX_LIGHT {
                continue;
            }
            if neighbors(index)
                .into_iter()
                .enumerate()
                .any(|(dir, neighbor)| {
                    neighbor.is_some_and(|from| {
                        result[from].sky() == MAX_LIGHT && allows(from, index, dir ^ 1)
                    })
                })
            {
                let sky = MAX_LIGHT - optics[index].loss;
                result[index] = LightLevel::new(sky, result[index].block());
                if sky > 1 {
                    sky_queue[sky as usize].push(index);
                }
            }
        }
    }
    for (sky, queue) in [(true, &mut sky_queue), (false, &mut sources)] {
        for level in (2..=MAX_LIGHT).rev() {
            while let Some(index) = queue[level as usize].pop() {
                let current = result[index];
                if (if sky { current.sky() } else { current.block() }) != level {
                    continue;
                }
                for (dir, next) in neighbors(index).into_iter().enumerate() {
                    let Some(next) = next else { continue };
                    let next_level = level.saturating_sub(optics[next].loss);
                    let current = result[next];
                    let prior = if sky { current.sky() } else { current.block() };
                    if next_level <= prior || !allows(index, next, dir) {
                        continue;
                    }
                    result[next] = if sky {
                        LightLevel::new(next_level, current.block())
                    } else {
                        LightLevel::new(current.sky(), next_level)
                    };
                    if next_level > 1 {
                        queue[next_level as usize].push(next);
                    }
                }
            }
        }
    }
    result
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SolarIrradiance {
    /// Normalized direct daylight on the receiving surface.
    pub direct: f32,
    /// Normalized diffuse daylight from an unobstructed sky.
    pub diffuse: f32,
}

pub fn sun_vector(tick: u64) -> [f32; 3] {
    let angle = ((tick % WORLD_DAY_TICKS) as f32 / WORLD_DAY_TICKS as f32) * std::f32::consts::TAU;
    let (x, y) = angle.sin_cos();
    let length = 1.0_f32.hypot(0.22);
    [x / length, y / length, -0.22 / length]
}

fn irradiance(sun: [f32; 3], weather: Weather, normal: [f32; 3]) -> Option<SolarIrradiance> {
    let length = normal.iter().map(|axis| axis * axis).sum::<f32>().sqrt();
    if !length.is_finite() || length <= f32::EPSILON {
        return None;
    }
    let daylight = sun[1].max(0.0);
    let incidence = sun
        .into_iter()
        .zip(normal)
        .map(|(s, n)| s * n / length)
        .sum::<f32>()
        .max(0.0);
    Some(SolarIrradiance {
        direct: daylight * incidence * (1.0 - 0.85 * weather.cloud_cover),
        diffuse: daylight * (0.15 + 0.20 * weather.cloud_cover) * (0.5 + 0.5 * normal[1] / length),
    })
}

impl Game {
    /// Uses vertical sky exposure. The result is in relative units for gameplay calculations.
    pub fn solar_irradiance(
        &self,
        position: BlockPosition,
        normal: [f32; 3],
    ) -> Option<SolarIrradiance> {
        let world = self.world();
        if !world.bounds()?.contains(position) {
            return None;
        }
        let (page, index) = position.split();
        let [sx, _, sz] = page.coordinates();
        let [x, _, z] = index.coordinates();
        let column = sky_columns(world, self.terrain_preview(), [sx, sz]);
        let exposed = column[(x + z * SECTION_EDGE) as usize].exposed(position.0[1])?;
        let mut result = irradiance(sun_vector(self.tick()), self.weather(), normal)?;
        if !exposed {
            result = SolarIrradiance::default();
        }
        Some(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AIR, BlockEdit,
        content::{GLASS, STONE, TINTED_GLASS},
    };

    #[test]
    fn stacked_half_height_wooden_boxes_leave_their_column_lit() {
        let section = SectionPosition::new([0, 0, 0]).unwrap();
        let mut world = World::new([section]);
        let top = BlockPosition([4, 4, 4]);
        world
            .apply(&[
                BlockEdit {
                    position: BlockPosition([4, 3, 4]),
                    state: content::WOODEN_BOX,
                },
                BlockEdit {
                    position: top,
                    state: content::WOODEN_BOX,
                },
            ])
            .unwrap();
        let column = 4 + 4 * SECTION_EDGE as usize;
        assert_eq!(
            sky_columns(&world, None, [0, 0])[column].exposed(3),
            Some(true)
        );
        world
            .apply(&[BlockEdit {
                position: top,
                state: STONE,
            }])
            .unwrap();
        assert_eq!(
            sky_columns(&world, None, [0, 0])[column].exposed(3),
            Some(false)
        );
    }

    #[test]
    fn covered_room_matches_reference_light_levels_across_a_section_boundary() {
        let mut world = World::new([
            SectionPosition::new([0, 0, 0]).unwrap(),
            SectionPosition::new([1, 0, 0]).unwrap(),
        ]);
        let mut room = Vec::new();
        for x in 12..=19 {
            for y in 3..=8 {
                for z in 4..=10 {
                    if matches!(x, 12 | 19) || matches!(y, 3 | 8) || matches!(z, 4 | 10) {
                        room.push(BlockEdit {
                            position: BlockPosition([x, y, z]),
                            state: STONE,
                        });
                    }
                }
            }
        }
        world.apply(&room).unwrap();
        let observe = |world: &World<DenseSection>| {
            let sky = [
                sky_columns(world, None, [0, 0]),
                sky_columns(world, None, [1, 0]),
            ];
            let result = propagate(32, |index| {
                let x = index % 32;
                let y = index / 32 % 32;
                let z = index / 1024;
                let block = world.block(BlockPosition([x as i32, y as i32, z as i32]));
                let direct_sky =
                    z < 16 && sky[x / 16][x % 16 + 16 * z].exposed(y as i32) == Some(true);
                LightCell {
                    block,
                    direct_sky,
                    emission: block.map_or(0, |state| emission(state, false)),
                }
            });
            [15, 16, 17].map(|x| result[x + 5 * 32 + 7 * 1024])
        };
        let samples = |sky: [u8; 3], block: [u8; 3]| {
            std::array::from_fn(|i| LightLevel::new(sky[i], block[i]))
        };
        let roof = BlockPosition([15, 8, 7]);
        for (state, levels) in [
            (STONE, [0; 3]),
            (AIR, [15, 14, 13]),
            (GLASS, [15, 14, 13]),
            (TINTED_GLASS, [0; 3]),
            (STONE, [0; 3]),
        ] {
            world
                .apply(&[BlockEdit {
                    position: roof,
                    state,
                }])
                .unwrap();
            assert_eq!(observe(&world), samples(levels, [0; 3]));
        }
        let near = BlockPosition([15, 5, 7]);
        let far = BlockPosition([17, 5, 7]);
        world
            .apply(&[BlockEdit {
                position: near,
                state: TORCH,
            }])
            .unwrap();
        assert_eq!(observe(&world), samples([0; 3], [14, 13, 12]));
        world
            .apply(&[
                BlockEdit {
                    position: near,
                    state: AIR,
                },
                BlockEdit {
                    position: far,
                    state: TORCH,
                },
            ])
            .unwrap();
        assert_eq!(observe(&world), samples([0; 3], [12, 13, 14]));
        for (state, expected) in [
            (content::CHARCOAL_LIT, [3, 4, 5]),
            (content::CHARCOAL_COVER, [0; 3]),
            (AIR, [0; 3]),
        ] {
            world
                .apply(&[BlockEdit {
                    position: far,
                    state,
                }])
                .unwrap();
            assert_eq!(observe(&world), samples([0; 3], expected));
        }
    }

    #[test]
    fn irradiance_uses_day_weather_and_orientation_independently_of_light_levels() {
        let upward = [0.0, 1.0, 0.0];
        let noon = irradiance(sun_vector(0), Weather::CLEAR, upward).unwrap();
        let night = irradiance(sun_vector(12_000), Weather::CLEAR, upward).unwrap();
        let cloudy = irradiance(
            sun_vector(0),
            Weather {
                cloud_cover: 1.0,
                ..Weather::CLEAR
            },
            upward,
        )
        .unwrap();
        assert_eq!(night, SolarIrradiance::default());
        assert!(noon.direct > cloudy.direct && noon.diffuse < cloudy.diffuse);
        assert_eq!(
            irradiance(sun_vector(0), Weather::CLEAR, [0.0, -1.0, 0.0]).unwrap(),
            SolarIrradiance::default()
        );
    }

    #[test]
    fn solar_exposure_uses_roof_geometry_and_ignores_a_torch() {
        let target = BlockPosition([2, 2, 2]);
        let roof = BlockPosition([2, 3, 2]);
        let mut snapshot = Game::runtime_lab().snapshot();
        let (page, cell) = target.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = TORCH;
        let (page, cell) = roof.split();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = GLASS;
        let up = [0.0, 1.0, 0.0];
        let open = Game::restore(snapshot).unwrap();
        assert!(open.solar_irradiance(target, up).unwrap().direct > 0.0);
        let mut snapshot = open.snapshot();
        snapshot.sections.get_mut(&page).unwrap()[cell.offset()] = TINTED_GLASS;
        let dark = Game::restore(snapshot).unwrap();
        assert_eq!(
            dark.solar_irradiance(target, up),
            Some(SolarIrradiance::default())
        );
    }

    #[test]
    fn vertical_sky_uses_high_roofs_and_does_not_guess_through_missing_pages() {
        let pages = [0, 1, 2].map(|y| SectionPosition::new([0, y, 0]).unwrap());
        let mut world = World::<DenseSection>::new(pages);
        let roof = BlockPosition([3, 35, 4]);
        let column = 3 + 4 * SECTION_EDGE as usize;
        world
            .apply(&[BlockEdit {
                position: roof,
                state: STONE,
            }])
            .unwrap();
        assert_eq!(
            sky_columns(&world, None, [0, 0])[column].exposed(2),
            Some(false)
        );
        world
            .apply(&[BlockEdit {
                position: roof,
                state: AIR,
            }])
            .unwrap();
        assert_eq!(
            sky_columns(&world, None, [0, 0])[column].exposed(2),
            Some(true)
        );

        let missing = World::<DenseSection>::new([pages[0], pages[2]]);
        let sky = sky_columns(&missing, None, [0, 0])[column];
        assert_eq!(sky.exposed(2), None);
        assert_eq!(sky.exposed(32), Some(true));
    }
}
