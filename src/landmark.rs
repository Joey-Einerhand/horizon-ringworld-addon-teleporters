//! What a receiver stands on: a round platform with four lamps, on the ground or afloat; for a cave
//! biome a chamber in the cave, with a ladder up a shaft to a collar on the surface. All of it fits
//! in the chunk whose middle it is built around.

/// A column of one block: from (`x`, `y`, `z`) up. `facing` is for ladders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub x: i32,
    pub z: i32,
    pub y: i32,
    pub height: u32,
    pub block: &'static str,
}

pub const RECEIVER: &str = "ringworld_teleports:receiver_pad";
pub const LADDER: &str = "minecraft:ladder";
const AIR: &str = "minecraft:air";
const FLOOR: &str = "minecraft:deepslate_tiles";
const EDGE: &str = "minecraft:polished_deepslate";
const BASE: &str = "minecraft:tuff_bricks";
const PILLAR: &str = "minecraft:polished_basalt";
const LAMP: &str = "minecraft:sea_lantern";
const CAP: &str = "minecraft:polished_deepslate_slab";
const WALL: &str = "minecraft:deepslate_bricks";
const WINDOW: &str = "minecraft:light_blue_stained_glass";

/// How far the platform reaches from its middle.
pub const REACH: i32 = 3;
/// How far the chamber does, its walls included.
pub const CHAMBER_REACH: i32 = 4;
/// From the chamber's floor to its ceiling.
pub const CHAMBER_HEIGHT: i32 = 6;
/// The shaft's column, from the chamber's middle.
const SHAFT_Z: i32 = -3;

struct Runs {
    at: [i32; 2],
    out: Vec<Run>,
}

impl Runs {
    fn put(&mut self, [dx, dz]: [i32; 2], y: i32, height: i32, block: &'static str) {
        if height > 0 {
            self.out.push(Run { x: self.at[0] + dx, z: self.at[1] + dz, y, height: height as u32, block });
        }
    }
}

/// The platform with its floor at `floor`, and where its pad is.
pub fn platform([x, z]: [i32; 2], floor: i32, afloat: bool) -> (Vec<Run>, [i32; 3]) {
    let mut runs = Runs { at: [x, z], out: Vec::new() };
    for dx in -REACH..=REACH {
        for dz in -REACH..=REACH {
            let away = dx * dx + dz * dz;
            if away > 10 {
                continue;
            }
            // Down to the ground on a slope; a thin hull when afloat.
            let (deep, base) = if afloat { (i32::from(away <= 5), EDGE) } else { (5, BASE) };
            runs.put([dx, dz], floor - deep, deep, base);
            runs.put([dx, dz], floor, 1, if away >= 9 { EDGE } else { FLOOR });
            runs.put([dx, dz], floor + 1, 6, AIR);
        }
    }
    for corner in [[-2, -2], [-2, 2], [2, -2], [2, 2]] {
        runs.put(corner, floor + 1, 2, PILLAR);
        runs.put(corner, floor + 3, 1, LAMP);
        runs.put(corner, floor + 4, 1, CAP);
    }
    // Level with the floor round it.
    runs.put([0, 0], floor, 1, RECEIVER);
    (runs.out, [x, floor, z])
}

/// The chamber with its floor at `floor`, its shaft up to a collar on the ground whose top block is
/// at `ground`, and where its pad is.
pub fn chamber([x, z]: [i32; 2], floor: i32, ground: i32) -> (Vec<Run>, [i32; 3]) {
    let mut runs = Runs { at: [x, z], out: Vec::new() };
    let ceiling = floor + CHAMBER_HEIGHT;
    for dx in -CHAMBER_REACH..=CHAMBER_REACH {
        for dz in -CHAMBER_REACH..=CHAMBER_REACH {
            let wall = dx.abs() == CHAMBER_REACH || dz.abs() == CHAMBER_REACH;
            if wall {
                runs.put([dx, dz], floor, CHAMBER_HEIGHT + 1, WALL);
                // A window in the middle of each wall but the ladder's.
                if (dx.abs() <= 1 || dz.abs() <= 1) && dz != -CHAMBER_REACH {
                    runs.put([dx, dz], floor + 2, 2, WINDOW);
                }
            } else {
                runs.put([dx, dz], floor, 1, if dx.abs() == 3 || dz.abs() == 3 { EDGE } else { FLOOR });
                runs.put([dx, dz], floor + 1, CHAMBER_HEIGHT - 1, AIR);
                runs.put([dx, dz], ceiling, 1, if dx.abs() == 2 && dz.abs() == 2 { LAMP } else { WALL });
            }
        }
    }
    // The shaft: a lined well with a ladder on its north side, a step above the ground.
    let top = ground + 1;
    for dx in -1..=1 {
        for dz in SHAFT_Z - 1..=SHAFT_Z + 1 {
            if [dx, dz] != [0, SHAFT_Z] {
                runs.put([dx, dz], ceiling + 1, top - ceiling, WALL);
            }
        }
    }
    for dx in [-1, 1] {
        runs.put([dx, SHAFT_Z - 1], top + 1, 2, PILLAR);
        runs.put([dx, SHAFT_Z - 1], top + 3, 1, LAMP);
        runs.put([dx, SHAFT_Z - 1], top + 4, 1, CAP);
    }
    runs.put([0, SHAFT_Z], top + 1, 3, AIR);
    runs.put([0, SHAFT_Z], floor + 1, top - floor, LADDER);
    // Level with the floor round it.
    runs.put([0, 0], floor, 1, RECEIVER);
    (runs.out, [x, floor, z])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// The blocks as they end up, later runs over earlier ones.
    fn built(runs: &[Run]) -> HashMap<[i32; 3], &'static str> {
        let blocks = runs.iter().flat_map(|r| (0..r.height as i32).map(move |i| ([r.x, r.y + i, r.z], r.block)));
        blocks.collect()
    }

    fn fits_its_chunk(runs: &[Run]) {
        assert!(runs.iter().all(|r| (32..48).contains(&r.x) && (-16..0).contains(&r.z)));
    }

    #[test]
    fn a_platform_has_a_pad_with_room_over_it() {
        for afloat in [false, true] {
            let (runs, pad) = platform([40, -8], 70, afloat);
            fits_its_chunk(&runs);
            let blocks = built(&runs);
            assert_eq!((pad, blocks[&pad]), ([40, 70, -8], RECEIVER));
            assert_eq!(blocks.values().filter(|b| **b == RECEIVER).count(), 1);
            assert_eq!([71, 72].map(|y| blocks[&[40, y, -8]]), [AIR, AIR]);
            assert_eq!(blocks[&[41, 70, -8]], FLOOR);
            assert_eq!(blocks[&[42, 73, -6]], LAMP);
        }
    }

    #[test]
    fn a_chamber_can_be_climbed_out_of() {
        let (runs, pad) = chamber([40, -8], -20, 66);
        fits_its_chunk(&runs);
        let blocks = built(&runs);
        assert_eq!(blocks[&pad], RECEIVER);
        for y in -19..=67 {
            assert_eq!(blocks[&[40, y, -11]], LADDER, "{y}");
            // What the ladder hangs on.
            assert_ne!(blocks[&[40, y, -12]], AIR, "{y}");
        }
        assert_eq!([68, 69].map(|y| blocks[&[40, y, -11]]), [AIR, AIR]);
        // Closed in all the way down, whatever is around it.
        for y in -13..=67 {
            for side in [[39, y, -11], [41, y, -11], [40, y, -10]] {
                assert!(![AIR, LADDER].contains(&blocks[&side]), "{side:?}");
            }
        }
        // From the ladder to the pad.
        for z in -10..=-9 {
            assert_eq!([-19, -18].map(|y| blocks[&[40, y, z]]), [AIR, AIR]);
        }
    }
}
