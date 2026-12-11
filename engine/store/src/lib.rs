use std::{
    collections::BTreeMap,
    path::Path,
    time::{Duration, Instant},
};

use engine_core::{
    AIR, BlockPosition, BlockState, FiniteWaterSnapshot, FluidState, Game, GameSnapshot, Player,
    SectionPosition, StreamState, Survival, block_name, block_state,
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, TransactionBehavior, params};
use serde::{Deserialize, Serialize};

type StoreResult<T> = Result<T, Box<dyn std::error::Error>>;
const SECTION_SCHEMA_VERSION: i64 = 2;
const FINITE_WATER_SCHEMA_VERSION: i64 = 3;
const SCHEMA_VERSION: i64 = 4;
const CURRENT_REVISION: &str = "SELECT revision FROM world WHERE singleton=1";

#[derive(Serialize, Deserialize)]
struct Metadata {
    tick: u64,
    feet: [f32; 3],
    yaw: f32,
    pitch: f32,
    vertical_speed: f32,
    #[serde(default)]
    horizontal_motion: [f32; 2],
    #[serde(default)]
    ice_inertia: bool,
    #[serde(default)]
    jump_cooldown: u8,
    #[serde(default)]
    crouched: bool,
    #[serde(default)]
    swimming: bool,
    relay_enabled: bool,
    relays: Vec<([i32; 3], u64)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    survival: Option<Survival>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stream: Option<StreamState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    finite_water: Option<FiniteWaterSnapshot>,
}

#[derive(Serialize, Deserialize)]
struct SectionData {
    palette: Vec<String>,
    cells: Vec<u8>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    liquid_palette: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    liquids: Vec<(u16, u8)>,
}

pub const MAP_TILE_BYTES: usize = 16 * 16 * 4;
pub type MapTile = [u8; MAP_TILE_BYTES];

pub const MAP_MARKER_NAME_LEN: usize = 48;
pub const MAP_MARKER_NOTE_LEN: usize = 96;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MapMarker {
    pub name: String,
    pub note: String,
}

impl MapMarker {
    fn valid(&self, [x, z]: [i32; 2]) -> bool {
        SectionPosition::new([x.div_euclid(16), 0, z.div_euclid(16)]).is_some()
            && !self.name.trim().is_empty()
            && self.name.chars().count() <= MAP_MARKER_NAME_LEN
            && self.note.chars().count() <= MAP_MARKER_NOTE_LEN
            && !self
                .name
                .chars()
                .chain(self.note.chars())
                .any(char::is_control)
    }
}

#[derive(Default)]
pub struct MapArchive {
    pub tiles: BTreeMap<[i32; 2], MapTile>,
    pub pin: Option<[i32; 2]>,
    pub markers: BTreeMap<[i32; 2], MapMarker>,
}

pub struct MapMarkerChanges<'a> {
    pub markers: &'a BTreeMap<[i32; 2], MapMarker>,
    pub selected: Option<[i32; 2]>,
}

pub struct WorldStore {
    connection: Connection,
    revision: Option<i64>,
    last_save: Option<SaveStats>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize)]
pub struct SaveStats {
    pub encoded_sections: usize,
    pub encoded_section_bytes: usize,
    pub changed_section_rows: usize,
    pub deleted_section_rows: usize,
    pub snapshot_us: u64,
    pub encode_us: u64,
    pub commit_us: u64,
    pub elapsed_us: u64,
}

pub const WORLD_NAME_LIMIT: usize = 48;

fn write_world_name(connection: &mut Connection, name: &str) -> StoreResult<()> {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > WORLD_NAME_LIMIT
        || name.chars().any(char::is_control)
    {
        return Err("invalid world name".into());
    }
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    transaction.execute_batch(
        "CREATE TABLE IF NOT EXISTS world_name (
            singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
            name TEXT NOT NULL
        );",
    )?;
    transaction.execute(
        "INSERT INTO world_name VALUES (1, ?1)
         ON CONFLICT (singleton) DO UPDATE SET name=excluded.name",
        [name],
    )?;
    transaction.commit()?;
    Ok(())
}

impl WorldStore {
    pub fn display_name(path: &Path) -> StoreResult<Option<String>> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let has_name: bool = connection.query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_schema WHERE type='table' AND name='world_name')",
            [],
            |row| row.get(0),
        )?;
        if !has_name {
            return Ok(None);
        }
        Ok(connection
            .query_row("SELECT name FROM world_name WHERE singleton=1", [], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_display_name(&mut self, name: &str) -> StoreResult<()> {
        write_world_name(&mut self.connection, name)
    }

    pub fn rename(path: &Path, name: &str) -> StoreResult<()> {
        let mut connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.busy_timeout(Duration::from_millis(300))?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if !(1..=SCHEMA_VERSION).contains(&version) {
            return Err("file is not a supported Native Sandbox world".into());
        }
        write_world_name(&mut connection, name)
    }

    /// Close out the SQLite journal before deleting a save.
    pub fn prepare_delete(path: &Path) -> StoreResult<()> {
        let connection = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        connection.busy_timeout(Duration::from_millis(300))?;
        let journal: String =
            connection.query_row("PRAGMA journal_mode=DELETE", [], |row| row.get(0))?;
        if journal != "delete" {
            return Err("the world is busy".into());
        }
        connection.close().map_err(|(_, error)| error)?;
        Ok(())
    }

    pub fn open(path: &Path) -> StoreResult<Self> {
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(Duration::from_secs(3))?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        if version == 0 {
            let transaction =
                connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
            let objects: i64 = transaction.query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name NOT LIKE 'sqlite_%'",
                [],
                |row| row.get(0),
            )?;
            let current: i64 =
                transaction.pragma_query_value(None, "user_version", |row| row.get(0))?;
            if current == 0 && objects == 0 {
                transaction.execute_batch(
                    "CREATE TABLE world (
                        singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
                        revision INTEGER NOT NULL,
                        metadata TEXT NOT NULL
                    );
                    CREATE TABLE section (
                        x INTEGER NOT NULL, y INTEGER NOT NULL, z INTEGER NOT NULL, data TEXT NOT NULL,
                        PRIMARY KEY (x, y, z)
                    );
                    PRAGMA user_version=2;",
                )?;
            } else if !(1..=SCHEMA_VERSION).contains(&current) {
                return Err("file is not a supported Native Sandbox world".into());
            }
            transaction.commit()?;
        } else if !(1..=SCHEMA_VERSION).contains(&version) {
            return Err(format!("unsupported world schema {version}").into());
        }
        let journal: String =
            connection.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
        if journal != "wal" {
            return Err(format!("SQLite did not activate WAL: {journal}").into());
        }
        connection.pragma_update(None, "synchronous", "FULL")?;
        connection.execute_batch(
            "CREATE TABLE IF NOT EXISTS map_tile (
                x INTEGER NOT NULL, z INTEGER NOT NULL, rgba BLOB NOT NULL CHECK (length(rgba) = 1024),
                PRIMARY KEY (x, z)
            ) WITHOUT ROWID;
            CREATE TABLE IF NOT EXISTS map_pin (
                singleton INTEGER PRIMARY KEY CHECK (singleton = 1), x INTEGER NOT NULL, z INTEGER NOT NULL
            );
            CREATE TABLE IF NOT EXISTS map_marker (
                x INTEGER NOT NULL, z INTEGER NOT NULL, name TEXT NOT NULL, note TEXT NOT NULL,
                PRIMARY KEY (x, z)
            ) WITHOUT ROWID;",
        )?;
        let revision = connection
            .query_row(CURRENT_REVISION, [], |row| row.get(0))
            .optional()?;
        Ok(Self {
            connection,
            revision,
            last_save: None,
        })
    }

    pub fn load(&mut self) -> StoreResult<Option<Game>> {
        let tx = self.connection.transaction()?;
        let metadata = tx
            .query_row(
                "SELECT revision, metadata FROM world WHERE singleton=1",
                [],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()?;
        let Some((revision, document)) = metadata else {
            tx.commit()?;
            self.revision = None;
            return Ok(None);
        };
        let data: Metadata = serde_json::from_str(&document)?;
        let mut sections = BTreeMap::new();
        {
            let mut statement = tx.prepare("SELECT x, y, z, data FROM section ORDER BY x, y, z")?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let position = SectionPosition::new([row.get(0)?, row.get(1)?, row.get(2)?])
                    .ok_or("section outside coordinate bounds")?;
                sections.insert(position, decode_section(&row.get::<_, String>(3)?)?);
            }
        }
        let mut relays = BTreeMap::new();
        for (position, count) in data.relays {
            if relays.insert(BlockPosition(position), count).is_some() {
                return Err("duplicate saved relay position".into());
            }
        }
        let game = Game::restore(GameSnapshot {
            tick: data.tick,
            relay_enabled: data.relay_enabled,
            survival: data.survival,
            stream: data.stream,
            finite_water: data.finite_water,
            sections,
            relays,
            player: Player {
                feet: data.feet,
                yaw: data.yaw,
                pitch: data.pitch,
                vertical_speed: data.vertical_speed,
                horizontal_motion: data.horizontal_motion,
                ice_inertia: data.ice_inertia,
                jump_cooldown: data.jump_cooldown,
                crouched: data.crouched,
                swimming: data.swimming,
            },
        })?;
        tx.commit()?;
        self.revision = Some(revision);
        Ok(Some(game))
    }

    pub fn save(&mut self, game: &Game) -> StoreResult<i64> {
        self.save_transaction(game, std::iter::empty(), None, None, || {})
    }

    pub fn load_map(&self) -> StoreResult<MapArchive> {
        let mut archive = MapArchive::default();
        let tx = self.connection.unchecked_transaction()?;
        {
            let mut statement = tx.prepare("SELECT x, z, rgba FROM map_tile")?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let [x, z] = [row.get(0)?, row.get(1)?];
                let data: Vec<u8> = row.get(2)?;
                let tile = data.try_into().map_err(|_| "invalid world map tile size")?;
                if SectionPosition::new([x, 0, z]).is_none() {
                    return Err("invalid world map tile coordinates".into());
                }
                archive.tiles.insert([x, z], tile);
            }
        }
        {
            let mut statement = tx.prepare("SELECT x, z, name, note FROM map_marker")?;
            let mut rows = statement.query([])?;
            while let Some(row) = rows.next()? {
                let position = [row.get(0)?, row.get(1)?];
                let marker = MapMarker {
                    name: row.get(2)?,
                    note: row.get(3)?,
                };
                if !marker.valid(position) {
                    return Err("invalid world map marker".into());
                }
                archive.markers.insert(position, marker);
            }
        }
        archive.pin = tx
            .query_row("SELECT x, z FROM map_pin WHERE singleton=1", [], |row| {
                Ok([row.get(0)?, row.get(1)?])
            })
            .optional()?;
        if let Some(pin) = archive.pin {
            archive.markers.entry(pin).or_insert_with(|| MapMarker {
                name: "Waypoint".into(),
                note: String::new(),
            });
        }
        tx.commit()?;
        Ok(archive)
    }

    pub fn save_with_map<'a>(
        &mut self,
        game: &Game,
        tiles: impl Iterator<Item = ([i32; 2], &'a MapTile)>,
        pin_change: Option<Option<[i32; 2]>>,
    ) -> StoreResult<i64> {
        self.save_transaction(game, tiles, pin_change, None, || {})
    }

    pub fn save_with_map_markers<'a>(
        &mut self,
        game: &Game,
        tiles: impl Iterator<Item = ([i32; 2], &'a MapTile)>,
        marker_change: Option<MapMarkerChanges<'_>>,
    ) -> StoreResult<i64> {
        if let Some(change) = &marker_change
            && (change
                .selected
                .is_some_and(|position| !change.markers.contains_key(&position))
                || change
                    .markers
                    .iter()
                    .any(|(&position, marker)| !marker.valid(position)))
        {
            return Err("invalid world map marker changes".into());
        }
        let pin = marker_change.as_ref().map(|change| change.selected);
        self.save_transaction(
            game,
            tiles,
            pin,
            marker_change.map(|change| change.markers),
            || {},
        )
    }

    pub fn last_save(&self) -> Option<SaveStats> {
        self.last_save
    }

    #[cfg(test)]
    fn save_before_commit(
        &mut self,
        game: &Game,
        before_commit: impl FnOnce(),
    ) -> StoreResult<i64> {
        self.save_transaction(game, std::iter::empty(), None, None, before_commit)
    }

    fn save_transaction<'a>(
        &mut self,
        game: &Game,
        mut tiles: impl Iterator<Item = ([i32; 2], &'a MapTile)>,
        pin_change: Option<Option<[i32; 2]>>,
        marker_change: Option<&BTreeMap<[i32; 2], MapMarker>>,
        before_commit: impl FnOnce(),
    ) -> StoreResult<i64> {
        let start = Instant::now();
        let snapshot = game.snapshot();
        let schema = match &snapshot.finite_water {
            Some(liquids) if liquids.lava.is_some() => SCHEMA_VERSION,
            Some(_) => FINITE_WATER_SCHEMA_VERSION,
            None => SECTION_SCHEMA_VERSION,
        };
        let snapshot_us = start.elapsed().as_micros() as u64;
        let metadata_start = Instant::now();
        let metadata = serde_json::to_string(&Metadata {
            tick: snapshot.tick,
            feet: snapshot.player.feet,
            yaw: snapshot.player.yaw,
            pitch: snapshot.player.pitch,
            vertical_speed: snapshot.player.vertical_speed,
            horizontal_motion: snapshot.player.horizontal_motion,
            ice_inertia: snapshot.player.ice_inertia,
            jump_cooldown: snapshot.player.jump_cooldown,
            crouched: snapshot.player.crouched,
            swimming: snapshot.player.swimming,
            relay_enabled: snapshot.relay_enabled,
            survival: snapshot.survival,
            stream: snapshot.stream,
            finite_water: snapshot.finite_water,
            relays: snapshot
                .relays
                .into_iter()
                .map(|(position, count)| (position.0, count))
                .collect(),
        })?;
        let mut encode = metadata_start.elapsed();
        let tx = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let current: Option<i64> = tx
            .query_row(CURRENT_REVISION, [], |row| row.get(0))
            .optional()?;
        if current != self.revision {
            return Err("world was saved by another session; reload before writing".into());
        }
        tx.pragma_update(None, "user_version", schema)?;
        let revision = current
            .unwrap_or(0)
            .checked_add(1)
            .ok_or("save revision exhausted")?;
        tx.execute(
            "INSERT INTO world VALUES (1, ?1, ?2) ON CONFLICT (singleton)
             DO UPDATE SET revision=excluded.revision, metadata=excluded.metadata",
            params![revision, metadata],
        )?;
        let removed = {
            let mut existing = tx.prepare("SELECT x, y, z FROM section")?;
            let rows = existing.query_map([], |row| Ok([row.get(0)?, row.get(1)?, row.get(2)?]))?;
            let mut removed = Vec::new();
            // The snapshot includes the complete set of sections in the save.
            for row in rows {
                let coordinates = row?;
                if SectionPosition::new(coordinates)
                    .is_none_or(|position| !snapshot.sections.contains_key(&position))
                {
                    removed.push(coordinates);
                }
            }
            removed
        };
        let mut stats = SaveStats {
            encoded_sections: snapshot.sections.len(),
            encoded_section_bytes: 0,
            changed_section_rows: 0,
            deleted_section_rows: 0,
            snapshot_us,
            encode_us: 0,
            commit_us: 0,
            elapsed_us: 0,
        };
        {
            let mut delete = tx.prepare("DELETE FROM section WHERE x=?1 AND y=?2 AND z=?3")?;
            for [x, y, z] in removed {
                stats.deleted_section_rows += delete.execute(params![x, y, z])?;
            }
            let mut upsert = tx.prepare(
                "INSERT INTO section VALUES (?1, ?2, ?3, ?4) ON CONFLICT (x, y, z)
                 DO UPDATE SET data=excluded.data WHERE section.data <> excluded.data",
            )?;
            for (position, states) in &snapshot.sections {
                let [x, y, z] = position.coordinates();
                let encode_start = Instant::now();
                let encoded = encode_section(states)?;
                encode += encode_start.elapsed();
                stats.encoded_section_bytes += encoded.len();
                stats.changed_section_rows += upsert.execute(params![x, y, z, encoded])?;
            }
        }
        if let Some(first) = tiles.next() {
            let mut upsert = tx.prepare(
                "INSERT INTO map_tile VALUES (?1, ?2, ?3) ON CONFLICT(x, z)
                 DO UPDATE SET rgba=excluded.rgba WHERE map_tile.rgba <> excluded.rgba",
            )?;
            for ([x, z], tile) in std::iter::once(first).chain(tiles) {
                upsert.execute(params![x, z, tile.as_slice()])?;
            }
        }
        if let Some(markers) = marker_change {
            tx.execute("DELETE FROM map_marker", [])?;
            let mut insert =
                tx.prepare("INSERT INTO map_marker (x, z, name, note) VALUES (?1, ?2, ?3, ?4)")?;
            for ([x, z], marker) in markers {
                insert.execute(params![x, z, marker.name, marker.note])?;
            }
        }
        if let Some(pin) = pin_change {
            match pin {
                Some([x, z]) => tx.execute(
                    "INSERT INTO map_pin VALUES (1, ?1, ?2) ON CONFLICT(singleton)
                     DO UPDATE SET x=excluded.x, z=excluded.z",
                    params![x, z],
                )?,
                None => tx.execute("DELETE FROM map_pin WHERE singleton=1", [])?,
            };
        }
        before_commit();
        let commit_start = Instant::now();
        tx.commit()?;
        stats.commit_us = commit_start.elapsed().as_micros() as u64;
        stats.encode_us = encode.as_micros() as u64;
        self.revision = Some(revision);
        stats.elapsed_us = u64::try_from(start.elapsed().as_micros()).unwrap_or(u64::MAX);
        self.last_save = Some(stats);
        Ok(revision)
    }
}

fn encode_section(states: &[BlockState]) -> StoreResult<String> {
    let mut section = SectionData {
        palette: Vec::new(),
        cells: Vec::with_capacity(states.len()),
        liquid_palette: Vec::new(),
        liquids: Vec::new(),
    };
    let mut terrain_indices = BTreeMap::new();
    let mut liquid_indices = BTreeMap::new();
    for (offset, &state) in states.iter().enumerate() {
        let (terrain, liquid) = FluidState::split_block(state);
        section.cells.push(palette_index(
            terrain,
            &mut section.palette,
            &mut terrain_indices,
        )?);
        if let Some(liquid) = liquid {
            let index = palette_index(
                liquid.project(AIR),
                &mut section.liquid_palette,
                &mut liquid_indices,
            )?;
            section.liquids.push((u16::try_from(offset)?, index));
        }
    }
    Ok(serde_json::to_string(&section)?)
}

fn palette_index(
    state: BlockState,
    palette: &mut Vec<String>,
    indices: &mut BTreeMap<BlockState, u8>,
) -> StoreResult<u8> {
    if let Some(&index) = indices.get(&state) {
        return Ok(index);
    }
    let index = u8::try_from(palette.len())?;
    palette.push(
        block_name(state)
            .ok_or("unknown state when saving")?
            .to_owned(),
    );
    indices.insert(state, index);
    Ok(index)
}

fn decode_section(data: &str) -> StoreResult<Vec<BlockState>> {
    let section: SectionData = serde_json::from_str(data)?;
    let palette = section
        .palette
        .iter()
        .map(|name| block_state(name).ok_or("unknown saved block ID"))
        .collect::<Result<Vec<_>, _>>()?;
    let mut states: Vec<_> = section
        .cells
        .into_iter()
        .map(|cell| {
            palette
                .get(usize::from(cell))
                .copied()
                .ok_or_else(|| "invalid saved palette index".into())
        })
        .collect::<Result<_, Box<dyn std::error::Error>>>()?;
    let mut seen = std::collections::BTreeSet::new();
    for (offset, index) in section.liquids {
        let terrain = states
            .get_mut(usize::from(offset))
            .ok_or("invalid liquid cell index")?;
        let name = section
            .liquid_palette
            .get(usize::from(index))
            .ok_or("invalid liquid palette index")?;
        let state = block_state(name).ok_or("unknown saved liquid ID")?;
        let (AIR, Some(liquid)) = FluidState::split_block(state) else {
            return Err("invalid liquid palette state".into());
        };
        let combined = liquid.project(*terrain);
        if !seen.insert(offset) || FluidState::split_block(combined) != (*terrain, Some(liquid)) {
            return Err("invalid overlap of terrain and liquid layers".into());
        }
        *terrain = combined;
    }
    Ok(states)
}

#[cfg(test)]
mod tests;
