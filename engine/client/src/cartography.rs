use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

use engine_core::{AIR, BlockState, DenseSection, Game, Player, SectionPosition, content::*};
use engine_store::{
    MAP_MARKER_NAME_LEN, MAP_MARKER_NOTE_LEN, MAP_TILE_BYTES, MapArchive, MapMarker,
    MapMarkerChanges, MapTile,
};
use winit::{
    dpi::PhysicalPosition,
    event::Ime,
    keyboard::{KeyCode, ModifiersState},
};

use crate::{
    catalog::Edit,
    hud::{self, HudVertex, MapLayout},
};

pub(crate) const TILE_EDGE: i32 = 16;
const TILE_COLUMNS: usize = 256;
const SURVEY_RADIUS: i32 = 48;

#[derive(Clone, Copy)]
struct Surface {
    state: BlockState,
    y: i32,
    preview: bool,
}

pub(crate) struct Cartography {
    pub tiles: BTreeMap<[i32; 2], MapTile>,
    pub pin: Option<[i32; 2]>,
    pub markers: BTreeMap<[i32; 2], MapMarker>,
    dirty: BTreeSet<[i32; 2]>,
    markers_dirty: bool,
    revision: u64,
    last_survey: Option<(u64, [i32; 2])>,
    resurvey: bool,
}

impl Cartography {
    pub fn new(archive: MapArchive) -> Self {
        Self {
            tiles: archive.tiles,
            pin: archive.pin,
            markers: archive.markers,
            dirty: BTreeSet::new(),
            markers_dirty: false,
            revision: 0,
            last_survey: None,
            resurvey: false,
        }
    }

    pub fn pixel(&self, [x, z]: [i32; 2]) -> [u8; 4] {
        let tile = [x.div_euclid(TILE_EDGE), z.div_euclid(TILE_EDGE)];
        let column = (x.rem_euclid(TILE_EDGE) + z.rem_euclid(TILE_EDGE) * TILE_EDGE) as usize * 4;
        self.tiles
            .get(&tile)
            .map_or([0; 4], |pixels| std::array::from_fn(|i| pixels[column + i]))
    }

    pub fn explored(&self, position: [i32; 2]) -> bool {
        self.pixel(position)[3] != 0
    }

    pub fn marker_near(&self, [x, z]: [i32; 2]) -> Option<[i32; 2]> {
        self.markers
            .keys()
            .filter_map(|&position @ [mx, mz]| {
                let distance = x.abs_diff(mx) + z.abs_diff(mz);
                (distance <= 3).then_some((distance, position))
            })
            .min()
            .map(|(_, position)| position)
    }

    fn select(&mut self, position: Option<[i32; 2]>) {
        if self.pin != position {
            self.pin = position;
            self.markers_dirty = true;
            self.revision += 1;
        }
    }

    fn put_marker(&mut self, position: [i32; 2], marker: MapMarker) {
        self.markers.insert(position, marker);
        self.select(Some(position));
        self.markers_dirty = true;
        self.revision += 1;
    }

    fn remove_selected(&mut self) {
        if let Some(position) = self.pin {
            self.markers.remove(&position);
            self.select(None);
        }
    }

    pub fn dirty_tiles(&self) -> impl Iterator<Item = ([i32; 2], &MapTile)> {
        self.dirty.iter().map(|&tile| (tile, &self.tiles[&tile]))
    }

    pub fn marker_update(&self) -> Option<MapMarkerChanges<'_>> {
        self.markers_dirty.then_some(MapMarkerChanges {
            markers: &self.markers,
            selected: self.pin,
        })
    }

    pub fn mark_saved(&mut self) {
        self.dirty.clear();
        self.markers_dirty = false;
    }

    pub fn observe(
        &mut self,
        game: &Game,
        preview_pages: &BTreeMap<SectionPosition, DenseSection>,
        nearby_change: bool,
    ) {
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
        let inside = |position: SectionPosition| {
            let [x, _, z] = position.coordinates();
            (min[0]..=max[0]).contains(&x) && (min[1]..=max[1]).contains(&z)
        };
        for position in world
            .section_positions()
            .filter(|&position| inside(position))
        {
            let [x, _, z] = position.coordinates();
            let section = world.section(position).expect("a resident section");
            columns
                .entry([x, z])
                .or_default()
                .push((position, section, false));
        }
        for (&position, page) in preview_pages {
            if inside(position) && world.section(position).is_none() {
                let [x, _, z] = position.coordinates();
                columns
                    .entry([x, z])
                    .or_default()
                    .push((position, page, true));
            }
        }
        let surfaces: BTreeMap<_, _> = columns
            .into_iter()
            .map(|(key, mut sections)| {
                sections.sort_unstable_by_key(|&(position, _, _)| position.coordinates()[1]);
                let mut surface = [None; TILE_COLUMNS];
                let mut missing = TILE_COLUMNS;
                for (position, section, preview) in sections.into_iter().rev() {
                    let base = position.origin().0[1];
                    let fluids = if preview {
                        None
                    } else {
                        world.section_fluids(position)
                    };
                    for (offset, &terrain) in section.states().iter().enumerate().rev() {
                        let column = offset % TILE_COLUMNS;
                        if surface[column].is_some() {
                            continue;
                        }
                        let state = fluids
                            .and_then(|cells| cells[offset])
                            .map_or(terrain, |fluid| fluid.project(terrain));
                        if state != AIR
                            && state != FIRE
                            && (!is_plant(state) || FluidKind::at(state).is_some())
                        {
                            surface[column] = Some(Surface {
                                state,
                                y: base + (offset / TILE_COLUMNS) as i32,
                                preview,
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
                let offset = i * 4;
                // Keep surveyed edits until the live column is available again.
                if column.preview && tile[offset + 3] != 0 {
                    continue;
                }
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
            POPLAR_ORANGE_LEAVES => [190, 115, 48],
            POPLAR_RED_LEAVES => [153, 71, 48],
            state if let Some(species) = WoodSpecies::from_leaves(state) => match species {
                WoodSpecies::Oak => [50, 95, 63],
                WoodSpecies::Birch => [83, 123, 67],
                WoodSpecies::Spruce => [42, 80, 65],
                WoodSpecies::Poplar => [88, 115, 60],
                WoodSpecies::Apple => [59, 103, 57],
                WoodSpecies::Acacia => [108, 119, 65],
            },
            GRASS => [99, 133, 78],
            SAND => [202, 175, 120],
            DIRT | COARSE_DIRT | PODZOL | MUD => [126, 95, 68],
            state if is_farmland(state) => [126, 95, 68],
            state
                if log_item(state).is_some() || WoodSpecies::from_lumber_block(state).is_some() =>
            {
                [115, 80, 48]
            }
            WOOD_SLAB
            | CRAFTING_TABLE
            | FARM_TABLE
            | STONE_BOUND_CHEST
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

pub(crate) struct MarkerEditor {
    pub position: [i32; 2],
    pub fields: [Edit; 2],
    pub focus: usize,
    pub composition: String,
    pub name_required: bool,
}

impl MarkerEditor {
    fn new(position: [i32; 2], name: String, note: String) -> Self {
        let mut fields = [Edit::default(), Edit::default()];
        fields[0].set(name);
        fields[1].set(note);
        fields[0].all_selected = true;
        Self {
            position,
            fields,
            focus: 0,
            composition: String::new(),
            name_required: false,
        }
    }

    fn insert(&mut self, text: &str) {
        let limit = if self.focus == 0 {
            MAP_MARKER_NAME_LEN
        } else {
            MAP_MARKER_NOTE_LEN
        };
        self.fields[self.focus].insert_text(text, limit);
        self.name_required = false;
    }
}

pub(crate) struct MapView {
    pub center: [f32; 2],
    pub scale: f32,
    pub dragging: bool,
    pub return_to_capture: bool,
    pub first_row: usize,
    pub editor: Option<MarkerEditor>,
    pub message: Option<&'static str>,
    frame: Option<([u32; 2], Player, u64, u64)>,
    vertices: Vec<HudVertex>,
    animal_layer: Range<usize>,
    animal_tick: Option<u64>,
}

impl MapView {
    pub fn new(player: Player, return_to_capture: bool) -> Self {
        Self {
            center: player_xz(player),
            scale: 4.5,
            dragging: false,
            return_to_capture,
            first_row: 0,
            editor: None,
            message: None,
            frame: None,
            vertices: Vec::new(),
            animal_layer: 0..0,
            animal_tick: None,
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

    fn begin_edit(&mut self, map: &Cartography, position: [i32; 2]) {
        let (name, note) = map.markers.get(&position).map_or_else(
            || (format!("Waypoint {}", map.markers.len() + 1), String::new()),
            |marker| (marker.name.clone(), marker.note.clone()),
        );
        self.dragging = false;
        self.editor = Some(MarkerEditor::new(position, name, note));
        self.message = None;
        self.frame = None;
    }

    pub fn locate(&mut self, map: &mut Cartography, position: [i32; 2], visible_rows: usize) {
        if let Some(index) = map.markers.keys().position(|&key| key == position) {
            map.select(Some(position));
            self.center = position.map(|coordinate| coordinate as f32 + 0.5);
            if index < self.first_row || index >= self.first_row.saturating_add(visible_rows) {
                self.first_row = index.saturating_sub(visible_rows.saturating_sub(1));
            }
            self.message = None;
            self.frame = None;
        }
    }

    pub fn mouse_down(
        &mut self,
        map: &mut Cartography,
        layout: MapLayout,
        position: PhysicalPosition<f64>,
        right: bool,
    ) {
        if let Some(edit) = &mut self.editor {
            if let Some(field) = layout.editor_target(position) {
                edit.focus = field;
                edit.composition.clear();
                self.frame = None;
            }
            return;
        }
        if let Some(row) = layout.marker_row(position) {
            if let Some(&key) = map.markers.keys().nth(self.first_row + row) {
                self.locate(map, key, layout.rows);
                if right {
                    self.begin_edit(map, key);
                }
            }
            return;
        }
        if !layout.contains_map(position) {
            return;
        }
        let point = [position.x as f32, position.y as f32];
        let viewport = layout.projection();
        let range = 10.0 * layout.scale;
        let hit = map
            .markers
            .keys()
            .filter_map(|&key| {
                let screen = self.project(key.map(|value| value as f32 + 0.5), viewport);
                let distance = (screen[0] - point[0]).hypot(screen[1] - point[1]);
                (distance <= range).then_some((key, distance))
            })
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map(|(key, _)| key);
        if let Some(key) = hit {
            map.select(Some(key));
            self.message = None;
            self.frame = None;
            if right {
                self.begin_edit(map, key);
            }
        } else if right {
            let key = self
                .unproject(point, viewport)
                .map(|value| value.floor() as i32);
            if map.explored(key) {
                self.begin_edit(map, key);
            } else {
                self.message = Some("Explore this location before marking it.");
                self.frame = None;
            }
        } else {
            self.dragging = true;
        }
    }

    pub fn marker_scroll(&mut self, map: &Cartography, rows: usize, steps: f32) {
        if !steps.is_finite() || steps == 0.0 {
            return;
        }
        let rows_to_move = steps.abs().ceil() as usize;
        let limit = map.markers.len().saturating_sub(rows);
        self.first_row = if steps > 0.0 {
            self.first_row.saturating_sub(rows_to_move)
        } else {
            self.first_row.saturating_add(rows_to_move).min(limit)
        };
        self.frame = None;
    }

    pub fn key(
        &mut self,
        map: &mut Cartography,
        player: Player,
        rows: usize,
        key: KeyCode,
        text: Option<&str>,
        modifiers: ModifiersState,
    ) -> bool {
        if let Some(editor) = &mut self.editor {
            self.frame = None;
            if !editor.composition.is_empty() {
                if key == KeyCode::Escape {
                    editor.composition.clear();
                }
                return false;
            }
            match key {
                KeyCode::Escape => self.editor = None,
                KeyCode::Tab if !modifiers.control_key() => editor.focus = 1 - editor.focus,
                KeyCode::Enter | KeyCode::NumpadEnter => {
                    let name = editor.fields[0].text.trim();
                    if name.is_empty() {
                        editor.focus = 0;
                        editor.name_required = true;
                    } else {
                        let position = editor.position;
                        map.put_marker(
                            position,
                            MapMarker {
                                name: name.to_owned(),
                                note: editor.fields[1].text.trim().to_owned(),
                            },
                        );
                        self.editor = None;
                        if let Some(index) = map.markers.keys().position(|&key| key == position) {
                            self.first_row = index.saturating_sub(rows.saturating_sub(1));
                        }
                    }
                }
                KeyCode::KeyA if modifiers.control_key() => {
                    editor.fields[editor.focus].all_selected = true
                }
                KeyCode::KeyV if modifiers.control_key() => {
                    #[cfg(windows)]
                    if let Ok(text) =
                        clipboard_win::get_clipboard::<String, _>(clipboard_win::formats::Unicode)
                    {
                        editor.insert(&text);
                    }
                }
                key if matches!(
                    key,
                    KeyCode::ArrowLeft
                        | KeyCode::ArrowRight
                        | KeyCode::Home
                        | KeyCode::End
                        | KeyCode::Backspace
                        | KeyCode::Delete
                ) =>
                {
                    editor.fields[editor.focus].key(key);
                }
                _ if !modifiers.control_key() && !modifiers.alt_key() && !modifiers.super_key() => {
                    if let Some(text) = text {
                        editor.insert(text);
                    }
                }
                _ => {}
            }
            return false;
        }
        if modifiers.control_key() {
            return false;
        }
        match key {
            KeyCode::Escape => return true,
            KeyCode::KeyR => self.recenter(player),
            KeyCode::Delete => {
                map.remove_selected();
                self.first_row = self.first_row.min(map.markers.len().saturating_sub(rows));
            }
            KeyCode::KeyE => {
                if let Some(position) = map.pin {
                    self.begin_edit(map, position);
                }
            }
            KeyCode::Enter | KeyCode::NumpadEnter => {
                if let Some(position) = map.pin {
                    self.locate(map, position, rows);
                }
            }
            _ => {}
        }
        false
    }

    pub fn ime(&mut self, event: Ime) {
        let Some(edit) = &mut self.editor else { return };
        match event {
            Ime::Preedit(text, _) => {
                edit.composition = text.chars().take(MAP_MARKER_NOTE_LEN).collect()
            }
            Ime::Commit(text) => {
                edit.composition.clear();
                edit.insert(&text);
            }
            Ime::Disabled => edit.composition.clear(),
            Ime::Enabled => {}
        }
        self.frame = None;
    }

    pub fn vertices(
        &mut self,
        size: (u32, u32),
        map: &Cartography,
        game: &Game,
        glyph_generation: u64,
    ) -> &[HudVertex] {
        let frame = (
            [size.0, size.1],
            game.player(),
            map.revision,
            glyph_generation,
        );
        if self.frame != Some(frame) {
            self.first_row = self
                .first_row
                .min(map.markers.len().saturating_sub(MapLayout::new(size).rows));
            let (vertices, layer_start) = hud::map_frame(size, self, map, game);
            self.vertices = vertices;
            self.animal_layer = layer_start..layer_start;
            self.animal_tick = None;
            self.frame = Some(frame);
        }
        if self.animal_tick != Some(game.tick()) {
            let animals = hud::world_map_animals(size, self, map, game);
            let length = animals.len();
            self.vertices.splice(self.animal_layer.clone(), animals);
            self.animal_layer.end = self.animal_layer.start + length;
            self.animal_tick = Some(game.tick());
        }
        &self.vertices
    }
}

#[derive(Default)]
pub(crate) struct Minimap {
    frame: Option<((u32, u32), [i32; 2], u64)>,
    vertices: Vec<HudVertex>,
}

impl Minimap {
    pub fn append(
        &mut self,
        size: (u32, u32),
        map: &Cartography,
        player: Player,
        game: &Game,
        blend: f32,
        overlay: &mut Vec<HudVertex>,
    ) {
        let center = player_xz(player).map(|coordinate| (coordinate / 3.0).floor() as i32 * 3);
        let key = (size, center, map.revision);
        if self.frame != Some(key) {
            self.vertices = hud::minimap_terrain(size, map, center);
            self.frame = Some(key);
        }
        overlay.extend_from_slice(&self.vertices);
        hud::minimap_overlay(size, player, center, map, game, blend, overlay);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_core::{SECTION_BLOCKS, SectionIndex, SectionStorage};

    #[test]
    fn every_registered_tree_canopy_has_a_green_map_color() {
        let colors = [
            LEAVES,
            BIRCH_LEAVES,
            SPRUCE_LEAVES,
            POPLAR_LEAVES,
            APPLE_LEAVES,
            ACACIA_LEAVES,
        ]
        .map(surface_color);
        assert!(
            colors
                .into_iter()
                .all(|[red, green, blue]| green > red && green > blue)
        );
        assert_eq!(colors.into_iter().collect::<BTreeSet<_>>().len(), 6);
        assert_eq!(surface_color(BIRCH_LOG), surface_color(LOG));
    }

    #[test]
    fn survey_keeps_old_terrain_and_only_adds_nearby_columns() {
        let far = SectionPosition::new([-5, 0, 0]).unwrap();
        let mut fixture = Game::runtime_lab().snapshot();
        let mut shoreline = vec![AIR; SECTION_BLOCKS];
        shoreline[..256].fill(SAND);
        fixture.sections.insert(far, shoreline);
        let game = Game::restore(fixture).unwrap();
        let mut map = Cartography::new(MapArchive::default());
        map.observe(&game, &BTreeMap::new(), false);
        assert!(map.tiles.contains_key(&[0, 0]));
        assert!(!map.tiles.contains_key(&[-5, 0]));

        let mut fixture = game.snapshot();
        fixture.player.feet = [-79.5, 1.0, 0.5];
        fixture.tick = 10;
        let travelled = Game::restore(fixture).unwrap();
        map.observe(&travelled, &BTreeMap::new(), false);
        assert!(map.tiles.contains_key(&[0, 0]));
        assert_eq!(&map.tiles[&[-5, 0]][..4], &[202, 175, 120, 255]);
    }

    #[test]
    fn preview_fills_unloaded_map_cells_without_overwriting_known_or_live_terrain() {
        let game = Game::runtime_lab();
        let mut initial = game.snapshot();
        initial.player.feet = [0.5, 1.0, 0.5];
        let live = SectionPosition::new([1, 0, 0]).unwrap();
        let unloaded = SectionPosition::new([2, 0, 0]).unwrap();
        let mut ground = vec![AIR; SECTION_BLOCKS];
        ground[..TILE_COLUMNS].fill(SAND);
        initial.sections.insert(live, ground);
        initial.sections.remove(&unloaded);
        let game = Game::restore(initial).unwrap();

        let mut preview = DenseSection::default();
        let mut other = DenseSection::default();
        for index in SectionIndex::all().take(TILE_COLUMNS) {
            preview.set(index, GRASS);
            other.set(index, GRASS);
        }
        let pages = BTreeMap::from([(live, preview), (unloaded, other)]);
        let mut archive = MapArchive::default();
        let mut stored = [0; MAP_TILE_BYTES];
        stored[..4].copy_from_slice(&[1, 2, 3, 255]);
        archive.tiles.insert([2, 0], stored);
        let mut map = Cartography::new(archive);
        map.observe(&game, &pages, true);
        assert_eq!(map.pixel([17, 1]), [202, 175, 120, 255]);
        assert_eq!(map.pixel([32, 0]), [1, 2, 3, 255]);
        assert_eq!(map.pixel([33, 0]), [99, 133, 78, 255]);
        assert_eq!(map.pixel([47, 15]), [0; 4]);
    }

    #[test]
    fn a_live_river_keeps_the_color_of_its_terrain_preview() {
        let mut fixture = Game::runtime_lab().snapshot();
        fixture.survival = None;
        fixture.sections.clear();
        let mut ground = vec![AIR; SECTION_BLOCKS];
        ground[..TILE_COLUMNS].fill(STONE);
        fixture
            .sections
            .insert(SectionPosition::new([0, 0, 0]).unwrap(), ground);
        fixture.player.feet = [0.5, 1.0, 0.5];
        let lower = SectionPosition::new([2, 0, 0]).unwrap();
        let upper = SectionPosition::new([2, 1, 0]).unwrap();
        let mut bed = vec![AIR; SECTION_BLOCKS];
        bed[SECTION_BLOCKS - TILE_COLUMNS..].fill(SAND);
        fixture.sections.insert(lower, bed);
        let mut water = DenseSection::default();
        for index in SectionIndex::all().take(TILE_COLUMNS) {
            water.set(index, SPRING);
        }
        let water_states = water.states().to_vec();
        let preview = BTreeMap::from([(upper, water)]);
        let game = Game::restore(fixture).unwrap();
        let mut map = Cartography::new(MapArchive::default());
        map.observe(&game, &preview, true);
        assert_eq!(map.pixel([33, 1]), [45, 110, 147, 255]);

        let mut fixture = game.snapshot();
        fixture.sections.insert(upper, water_states);
        fixture.tick += 10;
        let live = Game::restore(fixture).unwrap();
        map.observe(&live, &BTreeMap::new(), true);
        assert_eq!(map.pixel([33, 1]), [45, 110, 147, 255]);
    }

    #[test]
    fn named_markers_use_explored_cells_and_keep_pending_ime_text_out_of_the_save() {
        let game = Game::runtime_lab();
        let player = game.player();
        let mut map = Cartography::new(MapArchive::default());
        // The observed tile on the left of X=0 uses negative world coordinates.
        let mut observed = [0; MAP_TILE_BYTES];
        observed[4 * (11 + 5 * TILE_EDGE as usize) + 3] = 255;
        observed[4 * (15 + 5 * TILE_EDGE as usize) + 3] = 255;
        map.tiles.insert([-1, 0], observed);
        let mut view = MapView::new(player, false);
        let layout = MapLayout::new((760, 520));
        view.center = [-3.0, 5.0];
        let click = |view: &MapView, pos: [i32; 2]| {
            let [x, y] = view.project(
                pos.map(|coordinate| coordinate as f32 + 0.5),
                layout.projection(),
            );
            PhysicalPosition::new(f64::from(x), f64::from(y))
        };
        view.mouse_down(&mut map, layout, click(&view, [-7, 5]), true);
        assert!(view.editor.is_none());
        assert!(view.message.is_some());
        view.mouse_down(&mut map, layout, click(&view, [-5, 5]), true);
        view.ime(Ime::Preedit("hebian".into(), Some((6, 6))));
        view.key(
            &mut map,
            player,
            layout.rows,
            KeyCode::Enter,
            None,
            ModifiersState::empty(),
        );
        assert!(map.markers.is_empty());
        view.ime(Ime::Commit("河边营地".into()));
        view.key(
            &mut map,
            player,
            layout.rows,
            KeyCode::Tab,
            None,
            ModifiersState::empty(),
        );
        view.ime(Ime::Commit("窑口旁".into()));
        view.key(
            &mut map,
            player,
            layout.rows,
            KeyCode::Enter,
            None,
            ModifiersState::empty(),
        );
        assert_eq!(map.markers[&[-5, 5]].name, "河边营地");
        assert_eq!(map.markers[&[-5, 5]].note, "窑口旁");
        assert_eq!(map.pin, Some([-5, 5]));

        view.mouse_down(&mut map, layout, click(&view, [-1, 5]), true);
        view.ime(Ime::Commit("种源".into()));
        view.key(
            &mut map,
            player,
            layout.rows,
            KeyCode::Enter,
            None,
            ModifiersState::empty(),
        );
        assert_eq!(map.markers.len(), 2);
        view.locate(&mut map, [-5, 5], layout.rows);
        assert_eq!(view.center, [-4.5, 5.5]);
        assert_eq!(game.player(), player);
        view.key(
            &mut map,
            player,
            layout.rows,
            KeyCode::KeyE,
            None,
            ModifiersState::empty(),
        );
        view.ime(Ime::Commit("取消修改".into()));
        view.key(
            &mut map,
            player,
            layout.rows,
            KeyCode::Escape,
            None,
            ModifiersState::empty(),
        );
        assert_eq!(map.markers[&[-5, 5]].name, "河边营地");
        view.key(
            &mut map,
            player,
            layout.rows,
            KeyCode::Delete,
            None,
            ModifiersState::empty(),
        );
        assert_eq!(map.marker_update().unwrap().selected, None);
        assert_eq!(map.markers[&[-1, 5]].name, "种源");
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
