use std::time::Instant;

use engine_core::{
    AIR, BlockPosition, Game, GameSnapshot, Motion, SECTION_BLOCKS, SectionPosition, Survival,
    content::{FURNACE, GRASS, HOPPER, Item, LEAVES, LOG, SPRING, STONE, STONE_BOUND_CHEST, Stack},
};
use serde_json::{Value, json};

use super::{Result, put};

#[derive(Clone, Copy)]
pub struct Load {
    hoppers: usize,
    furnaces: usize,
    drops: usize,
    staggered: bool,
    fluid: bool,
    pile: bool,
    terrain_churn: bool,
    boxes: usize,
    flow_area: usize,
}

impl Load {
    pub fn parse(load: &str, count: &str, timing: &str) -> Result<Self> {
        let count = match count {
            "0" | "500" | "1000" => count.parse()?,
            _ => return Err("target count must be 0, 500 or 1000".into()),
        };
        let staggered = match timing {
            "sync" => false,
            "stagger" => true,
            _ => return Err("target timing must be sync or stagger".into()),
        };
        if !matches!(
            load,
            "hopper" | "furnace" | "drops" | "mixed" | "animated" | "pile" | "churn" | "chests"
        ) {
            return Err(
                "target workload must be hopper, furnace, drops, mixed, animated, pile, churn or chests"
                    .into(),
            );
        }
        let mixed = matches!(load, "mixed" | "animated" | "pile" | "churn" | "chests");
        Ok(Self {
            hoppers: if load == "hopper" || mixed { count } else { 0 },
            furnaces: if load == "furnace" || mixed { count } else { 0 },
            drops: if load == "drops" || mixed { count } else { 0 },
            staggered,
            fluid: load == "animated",
            pile: load == "pile",
            terrain_churn: matches!(load, "churn" | "chests"),
            boxes: 0,
            flow_area: 0,
        })
    }

    pub fn scaled(mut self, kind: &str, quantity: usize) -> Result<Self> {
        if !(self.furnaces..=100_000).contains(&quantity) || quantity == 0 {
            return Err(
                "quantity must be positive, at least the baseline count, and at most 100000".into(),
            );
        }
        match kind {
            "boxes" => self.boxes = quantity,
            "hoppers" if quantity.is_multiple_of(4) => self.hoppers = quantity,
            "hoppers" => return Err("hopper quantity must be a multiple of four".into()),
            "drops" => self.drops = quantity,
            "fluid" => self.flow_area = quantity,
            _ => return Err("stress type must be boxes, hoppers, drops or fluid".into()),
        }
        Ok(self)
    }
}

fn machine(index: usize) -> BlockPosition {
    BlockPosition([
        -80 + (index % 48) as i32 * 4,
        1,
        12 + (index / 48) as i32 * 3,
    ])
}

fn stress_site(index: usize, columns: usize, spacing: i32) -> BlockPosition {
    let row = (index / columns) as i32;
    BlockPosition([
        -92 + (index % columns) as i32 * spacing,
        2 + row / 38,
        -48 - row * spacing,
    ])
}

fn clear_site(snapshot: &mut GameSnapshot, position: BlockPosition) {
    put(
        snapshot,
        position.checked_offset([0, -1, 0]).unwrap(),
        STONE,
    );
    for dy in 0..=3 {
        put(snapshot, position.checked_offset([0, dy, 0]).unwrap(), AIR);
    }
}

fn chambers(count: usize) -> impl Iterator<Item = BlockPosition> {
    let count = (count * 128 / 1000).max(32) as i32;
    (0..count).map(|index| BlockPosition([-48 + index % 16 * 12, 1, -5 - index / 16 * 5]))
}

fn build_chambers(snapshot: &mut GameSnapshot, count: usize) {
    for origin in chambers(count) {
        for x in -1..=10 {
            for z in -1..=1 {
                for y in -1..=6 {
                    let wall = y == 0 && (z != 0 || matches!(x, -1 | 6 | 8 | 10));
                    let state = if y == -1 || wall { STONE } else { AIR };
                    put(snapshot, origin.checked_offset([x, y, z]).unwrap(), state);
                }
            }
        }
    }
}

pub fn terrain_script(through_tick: u64, count: usize, lids: bool, flow_area: usize) -> Value {
    let mut events = Vec::new();
    for cycle in (320..through_tick).step_by(192) {
        for (index, origin) in chambers(count).enumerate() {
            let start = cycle + (index % 8) as u64 * 8;
            let mut emit = |offset, x, y, edit| {
                let tick = start + offset;
                if tick < through_tick {
                    events.push(json!([
                        tick,
                        origin.checked_offset([x, y, 0]).unwrap().0,
                        edit
                    ]));
                }
            };
            emit(0, 2, 0, "sandbox:dirt");
            emit(0, 5, 0, "sandbox:lava_source");
            emit(0, 9, 1, "sandbox:dirt");
            emit(63, 0, 0, "sandbox:spring");
            emit(72, 2, 0, "harvest");
            emit(75, 9, 0, "sandbox:lava_source");
            emit(75, 9, 1, "harvest");
            emit(89, 3, 0, "harvest");
            emit(94, 0, 0, "sandbox:air");
            for x in [0, 1, 2, 3, 4, 5, 9] {
                emit(141, x, 0, "sandbox:air");
            }
        }
    }
    if lids {
        for (wave, start) in (320..through_tick).step_by(40).enumerate() {
            let shards = if wave.is_multiple_of(2) { 1 } else { 8 };
            for shard in 0..shards {
                let tick = start + shard * 2;
                if tick < through_tick {
                    events.push(json!([tick, [shard, shards], "bins-open"]));
                }
                if tick + 18 < through_tick {
                    events.push(json!([tick + 18, [shard, shards], "bins-close"]));
                }
            }
        }
        for (wave, cycle) in (324..through_tick).step_by(192).enumerate() {
            for lane in 0..16 {
                let x = -48 + lane * 7;
                let start = cycle + (lane % 4) as u64 * 4;
                let mut emit = |offset, dx, y, state| {
                    let tick = start + offset;
                    if tick < through_tick {
                        events.push(json!([tick, [x + dx, y, 9], state]));
                    }
                };
                for dx in 1..=3 {
                    emit(0, dx, 1, "sandbox:planks");
                }
                emit(4, 0, 1, "sandbox:fire");
                if (wave + lane as usize).is_multiple_of(2) {
                    emit(21, 0, 2, "sandbox:spring");
                    emit(42, 0, 2, "sandbox:air");
                }
            }
        }
    }
    if flow_area > 0 {
        let basin = FloodBasin::new(flow_area);
        for (row, point, source) in basin.sources() {
            // Feed from the top of each basin, then move the supply line downhill.
            let tick = 328 + (basin.size - 2 - row) as u64 * 2;
            for (at, operation) in [(tick, source), (tick + 660, "sandbox:air")] {
                if at < through_tick {
                    events.push(json!([at, point.0, operation]));
                }
            }
        }
    }
    json!(events)
}

struct FloodBasin {
    size: i32,
}

impl FloodBasin {
    const Z0: i32 = -48;

    fn new(area: usize) -> Self {
        Self {
            size: (area as f64).sqrt().ceil() as i32,
        }
    }

    fn x0(&self) -> i32 {
        -(self.size / 2)
    }

    fn floor(row: i32) -> i32 {
        1 + row / 48
    }

    fn sources(&self) -> impl Iterator<Item = (i32, BlockPosition, &'static str)> + '_ {
        let split = self.size * 3 / 4;
        [
            (2..split - 1, 4, "sandbox:spring"),
            (split + 1..self.size - 1, 3, "sandbox:lava_source"),
        ]
        .into_iter()
        .flat_map(move |(columns, spacing, source)| {
            (1..self.size - 1).step_by(spacing).flat_map(move |row| {
                columns.clone().step_by(spacing).map(move |col| {
                    (
                        row,
                        BlockPosition([self.x0() + col, Self::floor(row) + 1, Self::Z0 - row]),
                        source,
                    )
                })
            })
        })
    }

    fn build(&self, snapshot: &mut GameSnapshot) {
        let split = self.size * 3 / 4;
        for row in 0..self.size {
            for col in 0..self.size {
                let wall = row == 0
                    || row == self.size - 1
                    || col == 0
                    || col == split
                    || col == self.size - 1;
                let floor = Self::floor(row);
                for y in 0..=11 {
                    let state = if wall || y <= floor { STONE } else { AIR };
                    put(
                        snapshot,
                        BlockPosition([self.x0() + col, y, Self::Z0 - row]),
                        state,
                    );
                }
            }
        }
    }
}

pub fn fixture(load: Load, wide: bool) -> Result<Game> {
    let mut snapshot = Game::courtyard().snapshot();
    snapshot.sections.clear();
    snapshot.relays.clear();
    snapshot.player.feet = [0.5, 1.0, 0.5];
    snapshot.player.yaw = std::f32::consts::FRAC_PI_2;
    snapshot.player.pitch = -0.12;
    let (xs, zs) = if wide {
        (-34..=41, -34..=34)
    } else if load.terrain_churn {
        (-6..=9, -3..=11)
    } else {
        (-6..=8, -2..=11)
    };
    for x in xs {
        for z in zs.clone() {
            let section = SectionPosition::new([x, 0, z]).unwrap();
            let mut cells = vec![AIR; SECTION_BLOCKS];
            for dz in 0..16 {
                for dx in 0..16 {
                    let world_x = x * 16 + dx;
                    let world_z = z * 16 + dz;
                    let i = (dx + dz * 16) as usize;
                    if (-18..=164).contains(&world_z) && (-101..=140).contains(&world_x) {
                        cells[i] = if world_z.abs() <= 2 { STONE } else { GRASS };
                        continue;
                    }
                    let height =
                        (x * x + z * z + (world_x / 8) + world_z / 7).rem_euclid(5) as usize;
                    for y in 0..height {
                        cells[i + 256 * y] = STONE;
                    }
                    cells[i + 256 * height] = GRASS;
                    if (world_x * 13 + world_z * 19).rem_euclid(211) == 0 {
                        cells[i + 256 * (height + 1)] = LOG;
                        cells[i + 256 * (height + 2)] = LEAVES;
                    }
                }
            }
            snapshot.sections.insert(section, cells);
        }
    }
    if load.terrain_churn {
        build_chambers(&mut snapshot, load.furnaces);
    }
    if load.flow_area > 0 {
        FloodBasin::new(load.flow_area).build(&mut snapshot);
    }
    if load.hoppers + load.furnaces + load.drops == 0 && !load.fluid && !load.terrain_churn {
        return Ok(Game::restore(snapshot)?);
    }
    let links = (load.hoppers.min(load.furnaces) / 8) * 4;
    let mut furnaces = Vec::new();
    let mut hoppers = Vec::new();
    let mut bins = Vec::new();
    let hopper = |position, outlet, stack: Stack, phase| {
        let slots = [Some(stack), None, None, None, None];
        json!({"position":position, "outlet":outlet, "slots":slots,
               "cooldown":if load.staggered { phase % 8 } else { 0 }})
    };
    for index in 0..load.furnaces {
        let position = machine(index);
        let bin = position.checked_offset([1, 0, 0]).unwrap();
        put(&mut snapshot, position, FURNACE);
        put(&mut snapshot, bin, STONE_BOUND_CHEST);
        bins.push(json!({"position":bin, "ingots":0, "cooldown":if load.staggered { index % 8 } else { 0 }}));
        let progress = if load.staggered && index >= links {
            index % 40
        } else {
            0
        };
        furnaces.push(json!({
            "position":position, "input":if index < links { 0 } else { 64 },
            "fuel":Stack::new(Item::Coal, 12), "output":0, "progress":progress,
            "heat_left":if progress > 0 { 1600 - progress } else { 0 }
        }));
        if index < links {
            let above = position.checked_offset([0, 1, 0]).unwrap();
            put(&mut snapshot, above, HOPPER);
            hoppers.push(hopper(
                above,
                [0, -1, 0],
                Stack::new(Item::IronOre, 64),
                index,
            ));
        }
    }
    for index in 0..load.boxes.saturating_sub(load.furnaces) {
        let bin = stress_site(index, 400, 1);
        clear_site(&mut snapshot, bin);
        put(&mut snapshot, bin, STONE_BOUND_CHEST);
        bins.push(json!({"position":bin, "ingots":0, "cooldown":0}));
    }
    for group in 0..(load.hoppers - links) / 4 {
        let baseline_groups = (load.furnaces - links) / 4;
        let scaled = load.hoppers > 1000 && group >= baseline_groups;
        let origin = if scaled {
            stress_site(group - baseline_groups, 160, 2)
        } else {
            BlockPosition([
                -80 + (group % 48) as i32 * 4,
                1,
                95 + (group / 48) as i32 * 4,
            ])
        };
        for (slot, (dx, dz, outlet)) in [
            (0, 0, [1, 0, 0]),
            (1, 0, [0, 0, 1]),
            (1, 1, [-1, 0, 0]),
            (0, 1, [0, 0, -1]),
        ]
        .into_iter()
        .enumerate()
        {
            let position = origin.checked_offset([dx, 0, dz]).unwrap();
            if scaled {
                clear_site(&mut snapshot, position);
            }
            put(&mut snapshot, position, HOPPER);
            let stack = Stack::new(Item::Stone, if slot == 0 { 32 } else { 16 });
            hoppers.push(hopper(position, outlet, stack, group + slot));
        }
    }
    let drops: Vec<_> = (0..load.drops)
        .map(|index| {
            let shuffled = (index * 617 + 977) % 2_000;
            let z = (shuffled / 125) as i32;
            let (x, z) = if load.pile {
                (12 + (index % 4) as i32 * 30 + (shuffled % 3) as i32,
                 4 + (shuffled % 2) as i32)
            } else {
                (-24 + (shuffled % 125) as i32, if z < 8 { 4 + z } else { 4 - z })
            };
            let item = [Item::Log, Item::Stone, Item::Lumber, Item::Sand][index % 4];
            let scatter = ((index as u16).wrapping_mul(0x9e37).rotate_left(5) & 0x7f7f) + 0x4040;
            let age = if load.terrain_churn && index < 1000 && index.is_multiple_of(4) {
                6_000 - (340 + shuffled % 950)
            } else { 0 };
            let position = if index >= 1000 {
                let site = stress_site(index - 1000, 400, 1);
                clear_site(&mut snapshot, site);
                site
            } else {
                BlockPosition([x, 1, z])
            };
            json!({"position":position, "stack":Stack::new(item, 1), "lockout":0, "age":age, "scatter":scatter})
        })
        .collect();
    let mut mode = serde_json::to_value(Survival::new(1122))?;
    mode["inventory"]["slots"][0] = json!(Stack::new(Item::Bread, 64));
    mode["furnaces"] = json!(furnaces);
    mode["bins"] = json!(bins);
    mode["hoppers"] = json!(hoppers);
    mode["drops"] = json!(drops);
    if load.fluid {
        let mut queue = Vec::new();
        for i in 0..256 {
            let spring = BlockPosition([-64 + 8 * (i % 16), 6, 58 + 8 * (i / 16)]);
            put(&mut snapshot, spring, SPRING);
            queue.push(spring.checked_offset([0, -1, 0]).unwrap());
        }
        mode["fluid"]["queued"] = json!(queue);
    }
    snapshot.survival = Some(serde_json::from_value(mode)?);
    Ok(Game::restore(snapshot)?)
}

pub fn simulate(load: Load) -> Result<Value> {
    let mut game = fixture(load, false)?;
    let mut phases = Vec::with_capacity(1_500);
    let mut samples_ns = Vec::with_capacity(1_200);
    for tick in 0..1_500 {
        let start = Instant::now();
        let step = game.step(Motion::default(), &[]);
        let elapsed = start.elapsed();
        phases.push(step.hopper_moves);
        if tick >= 300 {
            samples_ns.push(elapsed.as_nanos() as u64);
        }
    }
    let mode = game
        .survival()
        .ok_or("target simulation needs a nonempty workload")?;
    assert_eq!(mode.hoppers().len(), load.hoppers);
    assert_eq!(mode.drops().len(), load.drops);
    let mut iron = 0;
    let mut ore = 0;
    for index in 0..load.furnaces {
        let position = machine(index);
        let furnace = mode.furnace(position).unwrap();
        let bin = mode
            .output_bin(position.checked_offset([1, 0, 0]).unwrap())
            .unwrap();
        ore += usize::from(furnace.input_count());
        iron += usize::from(furnace.output + bin.ingots());
    }
    let mut circulating = 0;
    for hopper in mode.hoppers() {
        for stack in hopper.slots().iter().flatten() {
            match stack.item {
                Item::IronOre => ore += usize::from(stack.count),
                Item::Stone => circulating += usize::from(stack.count),
                _ => panic!("unexpected target workload item"),
            }
        }
    }
    assert_eq!(ore + iron, load.furnaces * 64);
    assert_eq!(
        circulating,
        (load.hoppers - (load.hoppers.min(load.furnaces) / 8) * 4) / 4 * 80
    );
    Ok(
        json!({"iron":iron, "ore":ore, "drops":load.drops, "circulating":circulating,
        "hopper_moves":phases, "tick_ns":samples_ns}),
    )
}
