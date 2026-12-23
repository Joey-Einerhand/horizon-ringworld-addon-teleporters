//! The mod's own advancements tab. The files in `data/ringworld_teleports/advancement/` say how each
//! looks; their criteria are `minecraft:impossible`, and they are granted here.

use mod_api::{
    AttachmentCodec, AttachmentError, AttachmentType, Compound, Holder, Identifier, PlayerRef, ServerHost, Tag,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Earned {
    /// Came near a receiver.
    Found,
    /// Took a disc from one.
    Disc,
    /// Was teleported.
    Travelled,
    /// Was teleported from another dimension.
    LongDistance,
    /// Sent a mob.
    Mob,
    /// Sent an item.
    Item,
    /// Took a disc from every receiver of the ring.
    Every,
}

impl Earned {
    fn path(self) -> &'static str {
        match self {
            Self::Found => "root",
            Self::Disc => "disc",
            Self::Travelled => "travelled",
            Self::LongDistance => "long_distance",
            Self::Mob => "mob",
            Self::Item => "item",
            Self::Every => "every_receiver",
        }
    }
}

pub fn award(host: &mut dyn ServerHost, player: PlayerRef, earned: Earned) {
    if let Ok(id) = Identifier::from_parts(crate::MOD_ID, earned.path()) {
        player.award_advancement(host, &id, None);
    }
}

fn encode(biomes: &Vec<String>) -> Result<Compound, AttachmentError> {
    let list = biomes.iter().map(|b| Tag::String(b.as_str().into())).collect();
    Ok([("biomes".into(), Tag::List(list))].into())
}

fn decode(data: &Compound) -> Result<Vec<String>, AttachmentError> {
    let Some(Tag::List(list)) = data.get(&"biomes".into()) else { return Err(AttachmentError::Decode) };
    let name = |t: &Tag| if let Tag::String(s) = t { s.to_string().map_err(|_| AttachmentError::Decode) } else { Err(AttachmentError::Decode) };
    list.iter().map(name).collect()
}

/// The biomes whose receiver gave the player a disc.
static DISCS: AttachmentType<Vec<String>> = AttachmentType {
    namespace: crate::MOD_ID,
    name: "discs",
    default: Vec::new,
    codec: Some(AttachmentCodec { encode, decode }),
    copy_on_death: true,
    sync: false,
};

/// The player took a disc from `biome`'s receiver, one of `receivers` in this world.
pub fn took_disc(host: &mut dyn ServerHost, player: PlayerRef, biome: &str, receivers: usize) {
    award(host, player, Earned::Disc);
    let holder = Holder::Player(player.uuid());
    let Ok(mut biomes) = DISCS.get(&mut *host, holder) else { return };
    if !biomes.iter().any(|b| b == biome) {
        biomes.push(biome.to_owned());
        let _ = DISCS.set(host, holder, biomes.clone());
    }
    if biomes.len() >= receivers {
        award(host, player, Earned::Every);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_advancement_has_its_file_and_its_words() {
        let words = include_str!("../assets/ringworld_teleports/lang/en_us.json");
        let all = [
            Earned::Found, Earned::Disc, Earned::Travelled, Earned::LongDistance, Earned::Mob, Earned::Item, Earned::Every,
        ];
        for path in all.map(Earned::path) {
            let file = format!("{}/data/ringworld_teleports/advancement/{path}.json", env!("CARGO_MANIFEST_DIR"));
            assert!(std::path::Path::new(&file).is_file(), "{file}");
            for part in ["title", "description"] {
                assert!(words.contains(&format!("\"advancements.ringworld_teleports.{path}.{part}\"")), "{path} {part}");
            }
        }
    }

    #[test]
    fn taken_discs_are_saved() {
        let biomes = vec!["minecraft:plains".to_owned(), "minecraft:lush_caves".to_owned()];
        assert_eq!(decode(&encode(&biomes).unwrap()), Ok(biomes));
    }
}
