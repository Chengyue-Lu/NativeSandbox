use super::{RIVER_LEVEL, RiverTerrain, hash, smooth_noise};

const REGION: i32 = 416;

fn distance_to_channel(seed: u64, x: i32, z: i32) -> i32 {
    let warp = |salt| {
        smooth_noise(seed ^ salt, x, z, 520, 321) - 160
            + smooth_noise(seed ^ salt ^ 0x3181, x, z, 132, 81)
            - 40
    };
    let [px, pz] = [
        (2 * x + z) * 115 / 256 + warp(0xa01d),
        (2 * z - x) * 115 / 256 + warp(0x6a35),
    ];
    let gz = pz.div_euclid(REGION);
    let mut distances = [i32::MAX; 3];
    for cz in gz - 1..=gz + 1 {
        let stagger = cz.rem_euclid(2) * REGION / 2;
        let gx = (px - stagger).div_euclid(REGION);
        for cx in gx - 1..=gx + 1 {
            let site = hash(seed ^ 0x72a1, cx, cz);
            let offset = |bits: u64| REGION / 4 + (bits % (REGION / 2) as u64) as i32;
            let dx = px - (cx * REGION + stagger + offset(site));
            let dz = pz - (cz * REGION + offset(site >> 32));
            let group = match site >> 60 {
                0..=6 => 0,
                7..=13 => 1,
                _ => 2,
            };
            distances[group] = distances[group].min(dx * dx + dz * dz);
        }
    }
    distances.sort_unstable();
    // Neighboring sites of the same group share dry land. Only distinct regions form channels.
    (((distances[1] as f32).sqrt() - (distances[0] as f32).sqrt()) * 0.5) as i32
}

pub(super) fn channel(seed: u64, x: i32, z: i32, upland: i32) -> RiverTerrain {
    let distance = distance_to_channel(seed, x, z);
    let erosion = smooth_noise(seed ^ 0x49b4, x, z, 290, 41);
    let width = 5 + smooth_noise(seed ^ 0xd338, x, z, 128, 9) + (erosion - 25).max(0);
    let from_shore = distance - width;
    let rise = upland - RIVER_LEVEL;
    let floodplain_weight = (erosion + 13 - rise / 2).clamp(0, 16);
    let broad_bank = floodplain_weight >= 8;
    let bench = 1 + (1 + erosion / 7) * floodplain_weight / 16;
    let slope_run = 10 + rise / 2 + (6 + rise * 3 / 2) * floodplain_weight / 16;
    let top = if from_shore < 0 {
        let depth = (2 + width / 3).clamp(3, 9);
        let across = (-from_shore - 1).min(width - 1);
        RIVER_LEVEL - 1 - (depth - 1) * across / (width - 1)
    } else {
        let slope = (from_shore - bench).clamp(0, slope_run);
        let t = slope * 100 / slope_run;
        RIVER_LEVEL + rise * t * t * (300 - 2 * t) / 1_000_000
    };
    let floodplain = broad_bank && from_shore <= bench + 7;
    let near_bank = from_shore <= bench + 6;
    RiverTerrain {
        top,
        distance,
        floodplain,
        near_bank,
        valley: !broad_bank && from_shore <= slope_run / 2,
        bank_slope: from_shore > bench && from_shore < slope_run * 3 / 4,
        steep_bank: !broad_bank,
        sediment_reach: from_shore <= bench + 6,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::{HashSet, VecDeque};

    use super::*;

    #[test]
    fn two_dimensional_channel_connects_perpendicular_edges_with_shallow_shores() {
        let radius = 240;
        let sample = |x, z| channel(1122, x, z, 42).top;
        let mut wet = HashSet::new();
        let mut shallow_landings = 0;
        for z in -radius..=radius {
            for x in -radius..=radius {
                let top = sample(x, z);
                if top < RIVER_LEVEL {
                    wet.insert([x, z]);
                    shallow_landings +=
                        usize::from(top == RIVER_LEVEL - 1 && sample(x + 1, z) == RIVER_LEVEL);
                }
            }
        }
        assert!(shallow_landings > 50);
        let mut reaches_perpendicular_edges = false;
        while let Some(&first) = wet.iter().next() {
            wet.remove(&first);
            let mut pending = VecDeque::from([first]);
            let (mut crosses_x, mut crosses_z) = (false, false);
            while let Some([x, z]) = pending.pop_front() {
                crosses_x |= x.abs() == radius;
                crosses_z |= z.abs() == radius;
                for point in [[x - 1, z], [x + 1, z], [x, z - 1], [x, z + 1]] {
                    if wet.remove(&point) {
                        pending.push_back(point);
                    }
                }
            }
            reaches_perpendicular_edges |= crosses_x && crosses_z;
        }
        assert!(reaches_perpendicular_edges);
    }
}
