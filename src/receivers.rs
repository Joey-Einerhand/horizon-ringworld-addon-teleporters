//! The world's receivers: built when their chunk is loaded, put on the atlas of whoever comes near,
//! and giving discs.

use crate::advancements::{self, Earned};
use crate::disc::{self, Link};
use crate::landmark::{self, CHAMBER_HEIGHT, CHAMBER_REACH, REACH, Run};
use crate::sites::{self, Site};
use mod_api::{
    BlockEdit, BlockRun, BlockState, BlockUpdateFlags, ConfigFileError, ConfigPath, Heightmap, HostBlockStates, Identifier, ItemStack,
    LevelRef, PlayerRef, ServerHost, SoundSource, StateConstraint, Text,
};
use ringworld::api::{self, Marker, Ring, Segment};
use std::collections::BTreeMap;
use std::sync::Mutex;

pub const OVERWORLD: &str = "minecraft:overworld";
const FILE: &str = "receivers.txt";
/// How often to look for chunks to build in and players come near, in ticks.
const CHECK_TICKS: u64 = 20;
/// A receiver is found from this near, in blocks.
const NEAR: f64 = 40.0;
/// Spots looked at in one check.
const SPOTS_PER_CHECK: usize = 8;
/// Between two discs for one player, in ticks.
const DISC_WAIT: u64 = 20;
/// How long a receiver stays lit after an arrival, in ticks.
const LIT: u64 = 30;
/// The steepest ground a platform is put on, from its lowest to its highest block.
const STEEP: i32 = 5;

struct Live {
    open: bool,
    changed: bool,
    tick: u64,
    sites: Vec<Site>,
    segments: Vec<Segment>,
    /// Lit pads and when they go out.
    lit: Vec<([i32; 3], u64)>,
    /// When each player last took a disc.
    took: BTreeMap<u128, u64>,
}

static LIVE: Mutex<Live> = Mutex::new(new());

const fn new() -> Live {
    Live {
        open: false,
        changed: false,
        tick: 0,
        sites: Vec::new(),
        segments: Vec::new(),
        lit: Vec::new(),
        took: BTreeMap::new(),
    }
}

/// The world closed.
pub fn clear() {
    *LIVE.lock().unwrap() = new();
}

pub fn overworld(host: &dyn ServerHost) -> Option<LevelRef> {
    host.level(OVERWORLD)
}

/// Whether a receiver stands at `pad`.
pub fn stands(pad: [i32; 3]) -> bool {
    LIVE.lock().unwrap().sites.iter().any(|s| s.pad == Some(pad))
}

/// The receivers, in the order of the ring's biomes.
pub fn all() -> Vec<Site> {
    LIVE.lock().unwrap().sites.clone()
}

fn open(host: &dyn ServerHost) {
    let segments = api::biome_segments();
    let read = ConfigPath::new(FILE).and_then(|path| host.world_data_files().read(&path));
    let saved = match read {
        Ok(bytes) => sites::decode(&String::from_utf8_lossy(&bytes)),
        Err(ConfigFileError::NotFound) => Ok(Vec::new()),
        Err(e) => Err(format!("{e:?}")),
    };
    let mut live = LIVE.lock().unwrap();
    match saved {
        Ok(saved) => {
            live.sites = sites::merge(saved, sites::plan(&segments));
            live.segments = segments;
        }
        // Without its file a receiver would be built a second time: none are.
        Err(e) => eprintln!("ringworld_teleports: {FILE} not read, no receivers in this world: {e}"),
    }
    live.open = true;
}

/// Saves the receivers with the world, if they changed.
fn save(host: &dyn ServerHost) {
    let text = {
        let mut live = LIVE.lock().unwrap();
        if !std::mem::take(&mut live.changed) {
            return;
        }
        sites::encode(&live.sites)
    };
    let written = ConfigPath::new(FILE).and_then(|path| host.world_data_files().write(&path, text.as_bytes()));
    if let Err(e) = written {
        eprintln!("ringworld_teleports: {FILE} not saved: {e:?}");
        LIVE.lock().unwrap().changed = true;
    }
}

/// The world is closing: no pad is saved lit.
pub fn stopping(host: &mut dyn ServerHost) {
    let lit = std::mem::take(&mut LIVE.lock().unwrap().lit);
    for (pad, _) in lit {
        show(host, pad, "idle");
    }
    save(host);
}

/// The server tick. The lock is never held while the game is asked.
pub fn tick(host: &mut dyn ServerHost) {
    let Some(ring) = api::ring() else { return };
    let (now, opened, out) = {
        let mut live = LIVE.lock().unwrap();
        live.tick += 1;
        let now = live.tick;
        let out: Vec<[i32; 3]> = live.lit.iter().filter(|(_, end)| *end <= now).map(|(pad, _)| *pad).collect();
        live.lit.retain(|(_, end)| *end > now);
        (now, live.open, out)
    };
    if !opened {
        // The biomes are known a moment after the ring is.
        if api::biome_segments().is_empty() {
            return;
        }
        open(host);
    }
    for pad in out {
        show(host, pad, "idle");
    }
    if now % CHECK_TICKS == 0 {
        build(host, &ring);
        find(host, &ring);
        save(host);
    }
}

/// Builds the receivers whose chunk is there.
fn build(host: &mut dyn ServerHost, ring: &Ring) {
    let Some(level) = overworld(host) else { return };
    let (waiting, segments) = {
        let live = LIVE.lock().unwrap();
        let waiting: Vec<(usize, Site)> =
            live.sites.iter().cloned().enumerate().filter(|(_, s)| s.pad.is_none()).collect();
        if waiting.is_empty() {
            return;
        }
        (waiting, live.segments.clone())
    };
    for (i, mut site) in waiting {
        let spots = site.spots(&segments, ring);
        let before = site.tries;
        for _ in 0..SPOTS_PER_CHECK.min(spots.len()) {
            let chunk = spots[site.tries as usize % spots.len()];
            // Once every spot was too steep, steep ones will do.
            let steep = site.tries as usize >= spots.len();
            let Some(plan) = look(host, level, chunk, &site, steep) else { break };
            match plan {
                Ok((runs, pad)) => {
                    match edit(host, &runs) {
                        Ok(()) => site.pad = Some(pad),
                        Err(e) => eprintln!("ringworld_teleports: receiver of {} not built: {e}", site.biome),
                    }
                    break;
                }
                Err(_) => site.tries += 1,
            }
        }
        if site.pad.is_some() || site.tries != before {
            let mut live = LIVE.lock().unwrap();
            live.sites[i] = site;
            live.changed = true;
        }
    }
}

type Plan = (Vec<Run>, [i32; 3]);

/// What to build in `chunk`, or why nothing fits there. `None`: the chunk isn't there to look at.
fn look(
    host: &dyn ServerHost,
    level: LevelRef,
    chunk: [i32; 2],
    site: &Site,
    steep: bool,
) -> Option<Result<Plan, &'static str>> {
    let heights = level.chunk_ref(host, chunk)?.heightmap(host, Heightmap::MotionBlockingNoLeaves)?;
    let [x, z] = [chunk[0] * 16 + 8, chunk[1] * 16 + 8];
    // The highest block that isn't leaves, `dx`, `dz` from the middle.
    let top = |dx: i32, dz: i32| i32::from(heights[(8 + dx + (8 + dz) * 16) as usize]) - 1;
    let name = |pos: [i32; 3]| level.block_state(host, pos).map(|s| s.block().id(host));
    let is = |pos: [i32; 3], id: &str| name(pos).is_some_and(|n| n == id);

    // The chunk but its edges: a village's street or a player's garden next to the spot counts too.
    for dx in -7..=7 {
        for dz in -7..=7 {
            let h = top(dx, dz);
            if (h - 1..=h + 2).any(|y| name([x + dx, y, z + dz]).is_some_and(|n| sites::built(&n))) {
                return Some(Err("something is built there"));
            }
        }
    }
    if site.cave {
        let ground = top(0, -3);
        let here = |y: i32| level.biome_at(host, [x, y, z]).is_some_and(|b| b == site.biome);
        let floors: Vec<i32> = (-58..ground - 16).filter(|y| here(*y) && here(*y + CHAMBER_HEIGHT)).collect();
        let Some(floor) = floors.get(floors.len() / 2).copied() else { return Some(Err("the cave isn't here")) };
        for dx in -CHAMBER_REACH..=CHAMBER_REACH {
            for dz in -CHAMBER_REACH..=CHAMBER_REACH {
                if (floor..=floor + CHAMBER_HEIGHT).any(|y| name([x + dx, y, z + dz]).is_some_and(|n| sites::built(&n))) {
                    return Some(Err("something is built there"));
                }
            }
        }
        return Some(Ok(landmark::chamber([x, z], floor, ground)));
    }
    let round = |dx: &i32, dz: &i32| dx * dx + dz * dz <= 10;
    let mut tops: Vec<i32> = (-REACH..=REACH)
        .flat_map(|dx| (-REACH..=REACH).filter(move |dz| round(&dx, dz)).map(move |dz| (dx, dz)))
        .map(|(dx, dz)| top(dx, dz))
        .collect();
    tops.sort_unstable();
    if !steep && tops[tops.len() - 1] - tops[0] > STEEP {
        return Some(Err("too steep"));
    }
    let middle = tops[tops.len() / 2];
    let afloat = is([x, top(0, 0), z], "minecraft:water");
    // Afloat it lies on the water, not in it.
    Some(Ok(landmark::platform([x, z], if afloat { middle + 1 } else { middle }, afloat)))
}

fn edit(host: &mut dyn ServerHost, runs: &[Run]) -> Result<(), String> {
    let mut edit = BlockEdit::default();
    let mut names: Vec<&str> = Vec::new();
    for run in runs {
        let index = match names.iter().position(|n| *n == run.block) {
            Some(i) => i,
            None => {
                let key = host.block_key(run.block).ok_or_else(|| format!("unknown block {}", run.block))?;
                let facing = [StateConstraint::new("facing", "south")];
                let state = if run.block == landmark::LADDER { &facing[..] } else { &[] };
                let state = BlockState::of(&host.block_states(), key, state);
                edit.palette.push(state.map_err(|e| format!("{}: {e:?}", run.block))?);
                names.push(run.block);
                names.len() - 1
            }
        };
        let Run { x, z, y, height, .. } = *run;
        edit.runs.push(BlockRun { x, z, y, height, surface: None, block: index as u32, only: None });
    }
    host.edit_blocks(OVERWORLD, &edit).map(|_| ())
}

/// Puts receivers on the atlas of players who come near.
fn find(host: &mut dyn ServerHost, ring: &Ring) {
    let standing: Vec<(String, [i32; 3])> =
        LIVE.lock().unwrap().sites.iter().filter_map(|s| s.pad.map(|p| (s.biome.clone(), p))).collect();
    for player in host.players().server_players() {
        if player.dimension(&*host).is_none_or(|d| d.to_string() != OVERWORLD) {
            continue;
        }
        let Some([x, _, z]) = player.entity().position(&*host) else { continue };
        for (biome, pad) in &standing {
            let away = ring.short_way(x, f64::from(pad[0])).hypot(z - f64::from(pad[2]));
            if away <= NEAR {
                mark(host, player, biome, *pad);
            }
        }
    }
}

fn mark(host: &mut dyn ServerHost, player: PlayerRef, biome: &str, pad: [i32; 3]) {
    let name = format!("Receiver: {}", disc::biome_name(biome));
    let key = format!("ringworld_teleports:{biome}");
    let marker = Marker { key: &key, name: &name, pos: pad, icon: "portal", colour: "cyan" };
    if api::add_marker(host, player, marker) {
        advancements::award(host, player, Earned::Found);
    }
}

/// A player used the receiver at `pos`: a disc linked to it.
pub fn give_disc(host: &mut dyn ServerHost, player: PlayerRef, pos: [i32; 3]) {
    let Some(ring) = api::ring() else { return };
    let pad = [ring.wrap_x(pos[0]), pos[1], pos[2]];
    let (site, sites) = {
        let mut live = LIVE.lock().unwrap();
        let now = live.tick;
        if live.took.get(&player.uuid()).is_some_and(|t| now < t + DISC_WAIT) {
            return;
        }
        live.took.insert(player.uuid(), now);
        let site = live.sites.iter().find(|s| s.pad == Some(pad)).cloned();
        (site, live.sites.len())
    };
    let Some(site) = site else {
        let _ = player.action_bar(host, Text::translate("ringworld_teleports.receiver.dead", Vec::new()));
        return;
    };
    let Some(mut stack) = Identifier::parse(disc::PLAYERS)
        .ok()
        .and_then(|id| host.item_key(&id))
        .map(ItemStack::of)
    else {
        return;
    };
    let link = Link { biome: site.biome.clone(), pad };
    if let Err(e) = stack.apply_components(&link.components()) {
        eprintln!("ringworld_teleports: disc not linked: {e:?}");
        return;
    }
    if player.give_stack(host, stack).is_ok() {
        sound(host, "receiver_disc", pos);
        mark(host, player, &site.biome, pad);
        advancements::took_disc(host, player, &site.biome, sites);
    }
}

/// Something arrives at `pad`: it lights up.
pub fn light(host: &mut dyn ServerHost, pad: [i32; 3]) {
    show(host, pad, "arrival");
    let mut live = LIVE.lock().unwrap();
    let end = live.tick + LIT;
    live.lit.retain(|(p, _)| *p != pad);
    live.lit.push((pad, end));
}

fn show(host: &mut dyn ServerHost, pad: [i32; 3], state: &str) {
    if let Some(level) = overworld(host) {
        set_state(host, level, pad, landmark::RECEIVER, state);
    }
}

/// Shows a pad of the kind `block` in another state, if it is there.
pub fn set_state(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], block: &str, state: &str) {
    let Some(now) = level.block_state(&*host, pos) else { return };
    if now.block().id(&*host) != block {
        return;
    }
    let next = now.with(&host.block_states(), "state", state);
    match next {
        Ok(next) if next != now => {
            let _ = level.set_block(host, pos, next, BlockUpdateFlags::CLIENTS);
        }
        Ok(_) => {}
        Err(e) => eprintln!("ringworld_teleports: {block} has no state {state}: {e:?}"),
    }
}

/// One of the mod's sounds at a pad of the Overworld.
pub fn sound(host: &mut dyn ServerHost, name: &str, [x, y, z]: [i32; 3]) {
    if let Some(level) = overworld(host) {
        let at = [f64::from(x) + 0.5, f64::from(y) + 0.2, f64::from(z) + 0.5];
        level.play_sound(host, &format!("ringworld_teleports:{name}"), at, SoundSource::Blocks, 1.0, 1.0);
    }
}
