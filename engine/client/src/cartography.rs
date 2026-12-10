use std::collections::{BTreeMap, BTreeSet};

use engine_core::{AIR, BlockState, Game, Player, content::*};
use engine_store::{MAP_TILE_BYTES, MapArchive, MapTile};

use crate::hud::{self, HudVertex};

pub(crate) const TILE_EDGE: i32 = 16;
const TILE_COLUMNS: usize = 256;
const SURVEY_RADIUS: i32 = 48;

#[derive(Clone, Copy)]
struct Surface {
    state: BlockState,
    y: i32,
}

pub(crate) struct Cartography {
    pub tiles: BTreeMap<[i32; 2], MapTile>,
    pub pin: Option<[i32; 2]>,
    dirty: BTreeSet<[i32; 2]>,
    pin_dirty: bool,
    revision: u64,
    last_survey: Option<(u64, [i32; 2])>,
    resurvey: bool,
}

impl Cartography {
    pub fn new(archive: MapArchive) -> Self {
        Self {
            tiles: archive.tiles,
            pin: archive.pin,
            dirty: BTreeSet::new(),
            pin_dirty: false,
            revision: 0,
            last_survey: None,
            resurvey: false,
        }
    }

    pub fn set_pin(&mut self, position: Option<[i32; 2]>) {
        if self.pin != position {
            self.pin = position;
            self.pin_dirty = true;
            self.revision += 1;
        }
    }

    pub fn dirty_tiles(&self) -> impl Iterator<Item = ([i32; 2], &MapTile)> {
        self.dirty.iter().map(|&tile| (tile, &self.tiles[&tile]))
    }

    pub fn pin_update(&self) -> Option<Option<[i32; 2]>> {
        self.pin_dirty.then_some(self.pin)
    }

    pub fn mark_saved(&mut self) {
        self.dirty.clear();
        self.pin_dirty = false;
    }

    pub fn observe(&mut self, game: &Game, nearby_change: bool) {
        self.resurvey |= nearby_change;
        let center = player_xz(game.player()).map(|coordinate| coordinate.floor() as i32);
        let tick = game.tick();
        if self.last_survey.is_some_and(|(previous_tick, previous)| {
            tick.saturating_sub(previous_tick) < 10
                || (!self.resurvey && (0..2).all(|i| center[i].abs_diff(previous[i]) < 4))
        }) {
            return;
        }
        self.last_survey = Some((tick, center));
        self.resurvey = false;

        let min = center.map(|coordinate| (coordinate - SURVEY_RADIUS - 1).div_euclid(TILE_EDGE));
        let max = center.map(|coordinate| (coordinate + SURVEY_RADIUS + 1).div_euclid(TILE_EDGE));
        let world = game.world();
        let mut columns = BTreeMap::<[i32; 2], Vec<_>>::new();
        for section in world.section_positions() {
            let [x, _, z] = section.coordinates();
            if (min[0]..=max[0]).contains(&x) && (min[1]..=max[1]).contains(&z) {
                columns.entry([x, z]).or_default().push(section);
            }
        }
        let surfaces: BTreeMap<_, _> = columns
            .into_iter()
            .map(|(key, sections)| {
                let mut surface = [None; TILE_COLUMNS];
                let mut missing = TILE_COLUMNS;
                for position in sections.into_iter().rev() {
                    let section = world.section(position).expect("a resident section");
                    let base = position.origin().0[1];
                    for (offset, &state) in section.states().iter().enumerate().rev() {
                        let column = offset % TILE_COLUMNS;
                        if surface[column].is_none()
                            && state != AIR
                            && state != FIRE
                            && !is_plant(state)
                        {
                            surface[column] = Some(Surface {
                                state,
                                y: base + (offset / TILE_COLUMNS) as i32,
                            });
                            missing -= 1;
                        }
                    }
                    if missing == 0 {
                        break;
                    }
                }
                (key, surface)
            })
            .collect();

        let height_at = |x, z| {
            let tile = [x, z].map(|coordinate: i32| coordinate.div_euclid(TILE_EDGE));
            let [sx, sz] = [x, z].map(|coordinate| coordinate.rem_euclid(TILE_EDGE) as usize);
            surfaces.get(&tile)?[sx + sz * TILE_EDGE as usize].map(|surface| surface.y)
        };
        for (&key, surface) in &surfaces {
            let mut tile = self.tiles.get(&key).copied().unwrap_or([0; MAP_TILE_BYTES]);
            let mut changed = false;
            for (i, &column) in surface.iter().enumerate() {
                let Some(column) = column else { continue };
                let [x, z] = [
                    key[0] * TILE_EDGE + i as i32 % TILE_EDGE,
                    key[1] * TILE_EDGE + i as i32 / TILE_EDGE,
                ];
                if (x - center[0]).pow(2) + (z - center[1]).pow(2) > SURVEY_RADIUS.pow(2) {
                    continue;
                }
                let north = height_at(x, z - 1).unwrap_or(column.y);
                let west = height_at(x - 1, z).unwrap_or(column.y);
                let shade =
                    (1.0 + (column.y - north) as f32 * 0.055 + (column.y - west) as f32 * 0.026)
                        .clamp(0.72, 1.19);
                let [r, g, b] =
                    surface_color(column.state).map(|channel| (f32::from(channel) * shade) as u8);
                let pixel = [r, g, b, 255];
                let offset = i * 4;
                if tile[offset..offset + 4] != pixel {
                    tile[offset..offset + 4].copy_from_slice(&pixel);
                    changed = true;
                }
            }
            if changed {
                self.tiles.insert(key, tile);
                self.dirty.insert(key);
                self.revision += 1;
            }
        }
    }
}

fn surface_color(state: BlockState) -> [u8; 3] {
    match FluidKind::at(state) {
        Some(FluidKind::Water) => [45, 110, 147],
        Some(FluidKind::Lava) => [212, 87, 44],
        None => match state {
            LEAVES => [50, 95, 63],
            GRASS => [99, 133, 78],
            SAND => [202, 175, 120],
            DIRT | COARSE_DIRT | PODZOL | FARMLAND | MUD => [126, 95, 68],
            LOG
            | PLANKS
            | WOOD_SLAB
            | CRAFTING_TABLE
            | FARM_TABLE
            | OUTPUT_BIN
            | BARREL
            | CUTTING_BOARD..=CUTTING_BOARD_MUTTON
            | WOOD_FENCE..=GATE_Z_OPEN => [169, 115, 67],
            SNOW | SNOW_BLOCK => [223, 232, 229],
            ICE | GLASS | GLASS_PANE | FROSTED_GLASS | TINTED_GLASS => [115, 171, 182],
            STONE | GRAVEL | ANDESITE | TUFF | COBBLESTONE | CLAY => [131, 135, 130],
            FOUNDATION | OBSIDIAN | COAL_BLOCK => [60, 64, 70],
            _ => [112, 118, 122],
        },
    }
}

pub(crate) fn player_xz(player: Player) -> [f32; 2] {
    [player.feet[0], player.feet[2]]
}

pub(crate) struct MapView {
    pub center: [f32; 2],
    pub scale: f32,
    pub dragging: bool,
    pub return_to_capture: bool,
    frame: Option<([u32; 2], Player, u64)>,
    vertices: Vec<HudVertex>,
}

impl MapView {
    pub fn new(player: Player, return_to_capture: bool) -> Self {
        Self {
            center: player_xz(player),
            scale: 4.5,
            dragging: false,
            return_to_capture,
            frame: None,
            vertices: Vec::new(),
        }
    }

    pub fn recenter(&mut self, player: Player) {
        self.center = player_xz(player);
        self.frame = None;
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        for (axis, delta) in [dx, dy].into_iter().enumerate() {
            self.center[axis] =
                (self.center[axis] - delta / self.scale).clamp(-1_000_000.0, 1_000_000.0);
        }
        self.frame = None;
    }

    pub fn zoom(&mut self, amount: f32, anchor: [f32; 2], viewport: [f32; 2]) {
        if !amount.is_finite() {
            return;
        }
        let before = self.unproject(anchor, viewport);
        self.scale = (self.scale * (amount * 0.25).exp2()).clamp(0.8, 14.0);
        let after = self.unproject(anchor, viewport);
        for i in 0..2 {
            self.center[i] =
                (self.center[i] + before[i] - after[i]).clamp(-1_000_000.0, 1_000_000.0);
        }
        self.frame = None;
    }

    pub fn project(&self, point: [f32; 2], viewport: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| {
            viewport[axis] * 0.5 + (point[axis] - self.center[axis]) * self.scale
        })
    }

    pub fn unproject(&self, point: [f32; 2], viewport: [f32; 2]) -> [f32; 2] {
        std::array::from_fn(|axis| {
            self.center[axis] + (point[axis] - viewport[axis] * 0.5) / self.scale
        })
    }

    pub fn vertices(
        &mut self,
        size: (u32, u32),
        map: &Cartography,
        player: Player,
    ) -> &[HudVertex] {
        let frame = ([size.0, size.1], player, map.revision);
        if self.frame != Some(frame) {
            self.vertices = hud::map_frame(size, self, map, player);
            self.frame = Some(frame);
        }
        &self.vertices
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::{SECTION_BLOCKS, SectionPosition};

    #[test]
    fn survey_keeps_old_terrain_and_only_adds_nearby_columns() {
        let far = SectionPosition::new([-5, 0, 0]).unwrap();
        let mut fixture = Game::runtime_lab().snapshot();
        let mut shoreline = vec![AIR; SECTION_BLOCKS];
        shoreline[..256].fill(SAND);
        fixture.sections.insert(far, shoreline);
        let game = Game::restore(fixture).unwrap();
        let mut map = Cartography::new(MapArchive::default());
        map.observe(&game, false);
        assert!(map.tiles.contains_key(&[0, 0]));
        assert!(!map.tiles.contains_key(&[-5, 0]));

        let mut fixture = game.snapshot();
        fixture.player.feet = [-79.5, 1.0, 0.5];
        fixture.tick = 10;
        let travelled = Game::restore(fixture).unwrap();
        map.observe(&travelled, false);
        assert!(map.tiles.contains_key(&[0, 0]));
        assert_eq!(&map.tiles[&[-5, 0]][..4], &[202, 175, 120, 255]);
    }

    #[test]
    fn zoom_keeps_the_cursor_on_the_same_world_coordinate() {
        let player = Game::runtime_lab().player();
        let mut map = MapView::new(player, true);
        let size = [1200.0, 720.0];
        let cursor = [736.0, 276.0];
        let target = map.unproject(cursor, size);
        map.zoom(3.0, cursor, size);
        let after = map.project(target, size);
        assert!((after[0] - cursor[0]).abs() < 0.001);
        assert!((after[1] - cursor[1]).abs() < 0.001);
    }
}
