//! Transmitter pads: what stands on one with a linked disc charges for a moment and is at the disc's
//! receiver. The disc says what goes: players, mobs or items.

use crate::advancements::{self, Earned};
use crate::disc::{ITEMS, Link, MOBS, Mode, PLAYERS};
use crate::receivers::{self, OVERWORLD};
use mod_api::{
    EntityRef, HostBlockStates, ItemStack, LevelRef, ParticleKey, ParticleOptions, PlayerRef, ServerHost, SoundSource, StateCollision, Text,
};
use ringworld::api;
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

pub const BLOCK: &str = "ringworld_teleports:transmitter_pad";
/// How long a passenger stands on the pad before it goes, in ticks.
pub const CHARGE: u64 = 30;
/// How long a passenger can't leave again after arriving, in ticks.
const COOLDOWN: u64 = 60;
/// How often a pad for mobs or items looks for some, in ticks: it goes through every entity.
const LOOK: u64 = 5;
/// The top of a pad's plate, in blocks.
const PLATE: f64 = 0.125;

pub static DUST: OnceLock<ParticleKey> = OnceLock::new();
const AMBER: [f32; 3] = [1.0, 0.62, 0.12];
const CYAN: [f32; 3] = [0.25, 0.9, 1.0];

/// A pad: its dimension and place.
type Pad = (String, [i32; 3]);

/// Who waits on which pad, and who just arrived.
#[derive(Default)]
struct Waiting {
    /// By passenger: since when. Kept only while they stay.
    pads: BTreeMap<Pad, BTreeMap<u128, u64>>,
    /// Until when each who arrived stays.
    arrived: BTreeMap<u128, u64>,
}

impl Waiting {
    /// `here` are on `pad` at `now`. Who of them goes, and whether any is still waiting.
    fn step(&mut self, pad: &Pad, here: &[u128], now: u64) -> (Vec<u128>, bool) {
        self.arrived.retain(|_, until| *until > now);
        let mine = self.pads.entry(pad.clone()).or_default();
        mine.retain(|who, _| here.contains(who));
        let mut go = Vec::new();
        for who in here {
            if self.arrived.contains_key(who) {
                continue;
            }
            if now - *mine.entry(*who).or_insert(now) >= CHARGE {
                mine.remove(who);
                go.push(*who);
            }
        }
        let waits = !mine.is_empty();
        if !waits {
            self.pads.remove(pad);
        }
        (go, waits)
    }
}

static WAITING: Mutex<Option<Waiting>> = Mutex::new(None);
/// Pads to show in another state after the block entities have ticked.
static SHOW: Mutex<Vec<(Pad, &'static str)>> = Mutex::new(Vec::new());

/// The world closed.
pub fn clear() {
    *WAITING.lock().unwrap() = None;
    SHOW.lock().unwrap().clear();
}

/// The server tick: pads whose look changed.
pub fn tick(host: &mut dyn ServerHost) {
    let show = std::mem::take(&mut *SHOW.lock().unwrap());
    for ((dimension, pos), state) in show {
        if let Some(level) = host.level(&dimension) {
            receivers::set_state(host, level, pos, BLOCK, state);
        }
    }
}

/// What a disc is for, and where to.
pub fn read(host: &dyn ServerHost, disc: &ItemStack) -> Option<(Mode, Option<Link>)> {
    Some((Mode::of(&disc.item().id(host))?, Link::of(disc)))
}

/// Whether a stack of `item` fits in a pad.
pub fn takes(item: &str) -> bool {
    [PLAYERS, MOBS, ITEMS].contains(&item)
}

struct Passenger {
    entity: EntityRef,
    player: Option<PlayerRef>,
}

/// Who and what is on the pad at `pos` that a disc of `mode` moves, by UUID.
fn aboard(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], mode: Mode) -> BTreeMap<u128, Passenger> {
    let [x, y, z] = pos.map(f64::from);
    if mode == Mode::Players {
        let on = |p: [f64; 3]| {
            (x..x + 1.0).contains(&p[0]) && (z..z + 1.0).contains(&p[2]) && (y - 0.1..y + 0.9).contains(&p[1])
        };
        let players = level.online_players(&*host).unwrap_or_default();
        return players
            .into_iter()
            .filter(|p| p.is_spectator(&*host) != Some(true) && p.entity().is_alive(&*host) == Some(true))
            .filter(|p| p.entity().position(&*host).is_some_and(on))
            .map(|p| (p.uuid(), Passenger { entity: p.entity(), player: Some(p) }))
            .collect();
    }
    let found = level.entities_in(&*host, [x + 0.1, y, z + 0.1], [x + 0.9, y + 0.9, z + 0.9]).unwrap_or_default();
    let mut out = BTreeMap::new();
    for entity in found {
        let mine = match mode {
            Mode::Items => host.item_entity(entity).is_some(),
            _ => host.mob(entity).is_some() && entity.is_passenger(&*host) != Some(true),
        };
        if mine && let Some(uuid) = entity.uuid(host) {
            out.insert(uuid, Passenger { entity, player: None });
        }
    }
    out
}

/// A tick of the pad at `pos`, holding `disc`.
pub fn run(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], disc: Option<&ItemStack>, now: u64) {
    let pad: Pad = (level.dimension_id().to_owned(), pos);
    let link = disc.and_then(|d| read(&*host, d)).and_then(|(mode, link)| Some((mode, link?)));
    let Some((mode, link)) = link else {
        look(&*host, level, pad, "empty");
        return;
    };
    let busy = WAITING.lock().unwrap().as_ref().is_some_and(|w| w.pads.contains_key(&pad));
    if mode != Mode::Players && !busy && now % LOOK != 0 {
        look(&*host, level, pad, "linked");
        return;
    }
    let aboard = aboard(host, level, pos, mode);
    let here: Vec<u128> = aboard.keys().copied().collect();
    let (go, waits) = WAITING.lock().unwrap().get_or_insert_default().step(&pad, &here, now);
    if waits && !busy {
        play(host, level, "charge", pos);
    }
    if waits && now % 3 == 0 {
        dust(host, level, pos, AMBER, 4);
    }
    if !go.is_empty() {
        dust(host, level, pos, AMBER, 30);
        play(host, level, "send", pos);
    }
    for uuid in go {
        let passenger = &aboard[&uuid];
        let sent = send(host, level, passenger, &link);
        // Without an answer they wait a cooldown as well, rather than be told every tick.
        WAITING.lock().unwrap().get_or_insert_default().arrived.insert(uuid, now + COOLDOWN);
        if sent {
            reward(host, level, pos, passenger, mode);
        } else if let Some(player) = passenger.player {
            let _ = player.action_bar(host, Text::translate("ringworld_teleports.transmitter.no_answer", Vec::new()));
        }
    }
    look(&*host, level, pad, if waits { "charging" } else { "linked" });
}

/// Has the pad show `state` once the block entities have ticked, if it doesn't yet.
fn look(host: &dyn ServerHost, level: LevelRef, pad: Pad, state: &'static str) {
    let now = level.block_state(host, pad.1);
    let states = host.block_states();
    if now.is_some_and(|s| s.property(&states, "state").ok().flatten() != Some(state)) {
        SHOW.lock().unwrap().push((pad, state));
    }
}

fn play(host: &mut dyn ServerHost, level: LevelRef, name: &str, [x, y, z]: [i32; 3]) {
    let at = [f64::from(x) + 0.5, f64::from(y) + 0.2, f64::from(z) + 0.5];
    level.play_sound(host, &format!("ringworld_teleports:{name}"), at, SoundSource::Blocks, 1.0, 1.0);
}

fn dust(host: &mut dyn ServerHost, level: LevelRef, [x, y, z]: [i32; 3], colour: [f32; 3], count: i32) {
    if let Some(key) = DUST.get() {
        let options = ParticleOptions::dust(*key, colour, 0.8);
        let at = [f64::from(x) + 0.5, f64::from(y) + 0.8, f64::from(z) + 0.5];
        level.send_particles(host, &options, None, at, [0.25, 0.45, 0.25], 0.0, count);
    }
}

/// Moves a passenger to the link's receiver. False when it doesn't answer.
fn send(host: &mut dyn ServerHost, from: LevelRef, passenger: &Passenger, link: &Link) -> bool {
    let (Some(ring), Some(to)) = (api::ring(), receivers::overworld(host)) else { return false };
    if !receivers::stands(link.pad) {
        return false;
    }
    let [x, y, z] = link.pad;
    if !to.load_chunk(host, [x >> 4, z >> 4]) {
        return false;
    }
    let free = |pos: [i32; 3]| free(&*host, to, pos);
    let Some([sx, sy, sz]) = safe_spot(link.pad, free) else { return false };
    let height = f64::from(sy) + if [sx, sy, sz] == [x, y, z] { PLATE } else { 0.0 };
    let same = from.dimension_id() == OVERWORLD;
    let entity = passenger.entity;
    let sent = if same {
        // In the traveller's own lap, so nothing jumps for them.
        let own = entity.position(&*host).map_or(0.0, |p| p[0]);
        let at = [f64::from(ring.in_lap_of(own, sx)) + 0.5, height, f64::from(sz) + 0.5];
        entity.teleport_to(host, at, None)
    } else {
        entity.teleport_to_level(host, OVERWORLD, [f64::from(sx) + 0.5, height, f64::from(sz) + 0.5], None)
    };
    if sent {
        receivers::light(host, link.pad);
        play(host, to, "arrive", link.pad);
        dust(host, to, link.pad, CYAN, 30);
    }
    sent
}

/// Whether a body two blocks tall fits with its feet in `pos`. A block whose shape can't be told from
/// its state isn't free.
fn free(host: &dyn ServerHost, level: LevelRef, [x, y, z]: [i32; 3]) -> (bool, bool) {
    let boxes = |y: i32| match level.block_state(host, [x, y, z]).and_then(|s| host.block_states().collision(s)) {
        Some(StateCollision::Fixed(b) | StateCollision::Contextual(b)) => Some(b),
        _ => None,
    };
    let empty = |y: i32| boxes(y).is_some_and(|b| b.is_empty());
    let plate = |y: i32| boxes(y).is_some_and(|b| b.iter().all(|b| b[4] <= PLATE));
    let ground = boxes(y - 1).is_some_and(|b| b.iter().any(|b| b[4] >= 1.0));
    (plate(y) && empty(y + 1), ground)
}

/// The pad, or the nearest spot round it with room to stand. `free` says of a spot whether a body fits
/// there and whether there is ground under it.
fn safe_spot(pad: [i32; 3], free: impl Fn([i32; 3]) -> (bool, bool)) -> Option<[i32; 3]> {
    let mut spots: Vec<(i32, [i32; 3])> = Vec::new();
    for dx in -3..=3i32 {
        for dz in -3..=3i32 {
            for dy in -1..=2i32 {
                let away = dx * dx + dz * dz + 2 * dy * dy;
                spots.push((away, [pad[0] + dx, pad[1] + dy, pad[2] + dz]));
            }
        }
    }
    spots.sort();
    spots.into_iter().map(|(_, s)| s).find(|s| free(*s) == (true, true))
}

fn reward(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], passenger: &Passenger, mode: Mode) {
    if let Some(player) = passenger.player {
        advancements::award(host, player, Earned::Travelled);
        if level.dimension_id() != OVERWORLD {
            advancements::award(host, player, Earned::LongDistance);
        }
        return;
    }
    let earned = if mode == Mode::Mobs { Earned::Mob } else { Earned::Item };
    let near = |p: [f64; 3]| (0..3).map(|i| (p[i] - f64::from(pos[i])).powi(2)).sum::<f64>() <= 16.0 * 16.0;
    for player in level.online_players(&*host).unwrap_or_default() {
        if player.entity().position(&*host).is_some_and(near) {
            advancements::award(host, player, earned);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_passenger_charges_then_goes_once() {
        let (mut w, pad) = (Waiting::default(), (OVERWORLD.to_owned(), [0, 64, 0]));
        assert_eq!(w.step(&pad, &[7], 100), (vec![], true));
        assert_eq!(w.step(&pad, &[7], 100 + CHARGE - 1), (vec![], true));
        assert_eq!(w.step(&pad, &[7], 100 + CHARGE), (vec![7], false));
        // Arrived on another pad: not off again until the cooldown is over.
        w.arrived.insert(7, 130 + COOLDOWN);
        assert_eq!(w.step(&pad, &[7], 131), (vec![], false));
        assert_eq!(w.step(&pad, &[7], 130 + COOLDOWN), (vec![], true));
    }

    #[test]
    fn stepping_off_starts_over() {
        let (mut w, pad) = (Waiting::default(), (OVERWORLD.to_owned(), [0, 64, 0]));
        w.step(&pad, &[7, 8], 0);
        assert_eq!(w.step(&pad, &[8], 10), (vec![], true));
        assert_eq!(w.step(&pad, &[7, 8], CHARGE), (vec![8], true));
        assert_eq!(w.step(&pad, &[], CHARGE + 1), (vec![], false));
    }

    #[test]
    fn a_blocked_receiver_has_a_spot_beside_it() {
        let pad = [10, 70, 10];
        assert_eq!(safe_spot(pad, |_| (true, true)), Some(pad));
        let beside = safe_spot(pad, |s| (s != pad, s[1] == 70)).unwrap();
        assert_eq!((beside[1], (beside[0] - 10).abs() + (beside[2] - 10).abs()), (70, 1));
        assert_eq!(safe_spot(pad, |_| (true, false)), None);
    }
}
