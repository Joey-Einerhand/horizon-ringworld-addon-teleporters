//! Where the receivers stand: one for each biome the ring guarantees, in its widest stretch. The
//! spot is chosen when its chunk is there to look at: the nearest to the stretch's middle where
//! nothing was built and the ground is not too steep. Saved with the world.

use ringworld::api::{Ring, Segment};

/// The first version line of the saved file.
const HEADER: &str = "ringworld_teleports receivers 1";

/// One biome's receiver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    pub biome: String,
    /// A cave biome's receiver is in a chamber under the ground.
    pub cave: bool,
    /// How many of its spots were turned down.
    pub tries: u32,
    /// Its pad, once it stands.
    pub pad: Option<[i32; 3]>,
}

/// A receiver for each biome in `segments`.
pub fn plan(segments: &[Segment]) -> Vec<Site> {
    let mut sites: Vec<Site> = Vec::new();
    let surface = segments.iter().map(|s| (&s.biome, false));
    let caves = segments.iter().filter_map(|s| s.cave.as_ref().map(|c| (c, true)));
    for (biome, cave) in surface.chain(caves) {
        if !sites.iter().any(|s| s.biome == *biome) {
            sites.push(Site { biome: biome.clone(), cave, tries: 0, pad: None });
        }
    }
    sites
}

/// Adds the receivers of `planned` that `saved` lacks (a biome the ring didn't guarantee before).
pub fn merge(saved: Vec<Site>, planned: Vec<Site>) -> Vec<Site> {
    let mut sites = saved;
    for p in planned {
        if !sites.iter().any(|s| s.biome == p.biome) {
            sites.push(p);
        }
    }
    sites
}

impl Site {
    /// The segment this receiver belongs in: the widest of its biome.
    fn segment<'a>(&self, segments: &'a [Segment]) -> Option<&'a Segment> {
        let mine = |s: &&Segment| if self.cave { s.cave.as_ref() == Some(&self.biome) } else { s.biome == self.biome };
        segments.iter().filter(mine).max_by_key(|s| s.sure)
    }

    /// The chunks it may stand in, best first, at their stored X. A cave's chamber keeps clear of the
    /// receiver on the land above: they take turns, chunk by chunk.
    pub fn spots(&self, segments: &[Segment], ring: &Ring) -> Vec<[i32; 2]> {
        let Some(segment) = self.segment(segments) else { return Vec::new() };
        let middle = segment.centre() + if self.cave { 24 } else { -8 };
        // The landmark, up to 4 blocks from its chunk's middle, stays off the walls.
        let [low, high] = [ring.interior[0] + 6, ring.interior[1] - 6];
        let across = (low + high) / 2;
        let reach = segment.sure.max(16);
        let chunk = |v: i32| v.div_euclid(16);
        let mut spots: Vec<(i32, [i32; 2])> = Vec::new();
        for cx in chunk(segment.centre() - reach)..=chunk(segment.centre() + reach) {
            for cz in chunk(low)..=chunk(high) {
                let [x, z] = [cx * 16 + 8, cz * 16 + 8];
                let turn = (cx + cz).rem_euclid(2) == i32::from(self.cave);
                if turn && (x - segment.centre()).abs() <= reach && (low..=high).contains(&z) {
                    let away = (x - middle).pow(2) + (z - across).pow(2);
                    spots.push((away, [cx.rem_euclid(ring.circumference / 16), cz]));
                }
            }
        }
        spots.sort();
        spots.into_iter().map(|(_, c)| c).collect()
    }
}

/// Whether block `id` is something a player, a village or another structure put there. Natural
/// ground, plants and ores are not.
pub fn built(id: &str) -> bool {
    const PARTS: [&str; 40] = [
        "planks", "stairs", "_slab", "fence", "_door", "trapdoor", "bricks", "cobblestone", "chest", "barrel", "torch",
        "lantern", "glass", "wool", "_bed", "rail", "spawner", "concrete", "_wall", "dirt_path", "farmland", "hay_block",
        "campfire", "bookshelf", "polished", "smooth_", "cut_", "chiseled", "tiles", "_sign", "banner", "carpet",
        "ladder", "furnace", "crafting_table", "hopper", "piston", "redstone_wire", "glazed", "_pad",
    ];
    let path = id.rsplit(':').next().unwrap_or(id);
    // Carpets that grow, and the boulders of the old growth taiga.
    !["moss_carpet", "pale_moss_carpet", "mossy_cobblestone"].contains(&path) && PARTS.iter().any(|p| path.contains(p))
}

pub fn encode(sites: &[Site]) -> String {
    let mut out = format!("{HEADER}\n");
    for s in sites {
        let kind = if s.cave { "cave" } else { "land" };
        out += &format!("{} {kind} {}", s.biome, s.tries);
        if let Some([x, y, z]) = s.pad {
            out += &format!(" {x} {y} {z}");
        }
        out.push('\n');
    }
    out
}

pub fn decode(text: &str) -> Result<Vec<Site>, String> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err("not a receivers file of this version".into());
    }
    lines
        .filter(|l| !l.is_empty())
        .map(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            let bad = || format!("bad line: {line}");
            let [biome, kind, tries, pad @ ..] = words.as_slice() else { return Err(bad()) };
            let pad: Vec<i32> = pad.iter().map(|w| w.parse().map_err(|_| bad())).collect::<Result<_, _>>()?;
            Ok(Site {
                biome: (*biome).to_owned(),
                cave: *kind == "cave",
                tries: tries.parse().map_err(|_| bad())?,
                pad: if pad.is_empty() { None } else { Some(pad.try_into().map_err(|_| bad())?) },
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ring() -> Ring {
        Ring { circumference: 8192, band: [-64, 63], interior: [-59, 58], wall_top: 160 }
    }

    fn segment(biome: &str, cave: Option<&str>, start: i32, len: i32) -> Segment {
        Segment { biome: biome.into(), cave: cave.map(str::to_owned), start, len, sure: len / 4 }
    }

    fn belt() -> Vec<Segment> {
        vec![
            segment("minecraft:plains", None, -200, 400),
            segment("minecraft:forest", Some("minecraft:lush_caves"), 200, 300),
            segment("minecraft:plains", None, 500, 800),
            segment("minecraft:ocean", None, 1300, 60),
        ]
    }

    #[test]
    fn each_biome_has_one_receiver() {
        let sites = plan(&belt());
        let names: Vec<(&str, bool)> = sites.iter().map(|s| (s.biome.as_str(), s.cave)).collect();
        let want = [
            ("minecraft:plains", false),
            ("minecraft:forest", false),
            ("minecraft:ocean", false),
            ("minecraft:lush_caves", true),
        ];
        assert_eq!(names, want);
    }

    #[test]
    fn spots_lie_in_the_biome_and_off_the_walls() {
        let (belt, ring) = (belt(), ring());
        for site in plan(&belt) {
            let segment = site.segment(&belt).unwrap();
            let spots = site.spots(&belt, &ring);
            assert!(!spots.is_empty(), "{}", site.biome);
            for [cx, cz] in spots {
                let away = ring.short_way(f64::from(segment.centre()), f64::from(cx * 16 + 8)).abs();
                assert!(away <= f64::from(segment.sure.max(16)), "{}: {away}", site.biome);
                assert!((0..512).contains(&cx));
                assert!(cz * 16 + 4 > ring.interior[0] && cz * 16 + 12 < ring.interior[1]);
            }
        }
        // The widest stretch of plains is the second.
        let plains = &plan(&belt)[0];
        let near = plains.spots(&belt, &ring)[0][0] * 16;
        assert!((800..1000).contains(&near), "{near}");
    }

    #[test]
    fn a_chamber_is_never_under_the_lands_receiver() {
        let (belt, ring) = (belt(), ring());
        let sites = plan(&belt);
        let [forest, caves] = [1, 3].map(|i| sites[i].spots(&belt, &ring));
        assert!(forest.iter().all(|c| !caves.contains(c)));
    }

    #[test]
    fn receivers_are_saved() {
        let mut sites = plan(&belt());
        sites[0].pad = Some([12, 70, -8]);
        sites[1].tries = 4;
        assert_eq!(decode(&encode(&sites)), Ok(sites.clone()));
        assert!(decode("something else").is_err());
        assert!(decode(&format!("{HEADER}\nminecraft:plains land 0 1 2\n")).is_err());
        // Known receivers stay as they are, new biomes come after them.
        let merged = merge(sites[..2].to_vec(), plan(&belt()));
        assert_eq!((merged.len(), merged[0].pad), (4, Some([12, 70, -8])));
    }

    #[test]
    fn buildings_are_told_from_ground() {
        let built_ = ["oak_planks", "cobblestone", "dirt_path", "white_bed", "deepslate_tiles", "chest"];
        assert!(built_.iter().all(|b| built(&format!("minecraft:{b}"))));
        let ground = ["grass_block", "oak_log", "red_terracotta", "moss_carpet", "mossy_cobblestone", "gravel", "water", "deepslate", "short_grass"];
        assert!(ground.iter().all(|b| !built(&format!("minecraft:{b}"))));
    }
}
