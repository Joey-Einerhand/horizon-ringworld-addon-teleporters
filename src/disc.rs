//! Teleport discs: the receiver a disc is linked to, and what it moves. There is an item for each
//! mode; crafting one into another keeps the link (`crafting_transmute`).

use mod_api::{Compound, ItemStack, Tag};

pub const PLAYERS: &str = "ringworld_teleports:teleport_disc";
pub const MOBS: &str = "ringworld_teleports:teleport_disc_mobs";
pub const ITEMS: &str = "ringworld_teleports:teleport_disc_items";
/// The `minecraft:custom_data` key a disc's link is under.
const LINK: &str = "ringworld_teleports";

/// What a disc moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Players,
    Mobs,
    Items,
}

impl Mode {
    pub fn of(item: &str) -> Option<Self> {
        match item {
            PLAYERS => Some(Self::Players),
            MOBS => Some(Self::Mobs),
            ITEMS => Some(Self::Items),
            _ => None,
        }
    }
}

/// The receiver a disc is linked to: its pad, at its stored X, in the Overworld.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub biome: String,
    pub pad: [i32; 3],
}

/// `minecraft:plains` as its translation key.
pub fn biome_key(biome: &str) -> String {
    format!("biome.{}", biome.replace(':', "."))
}

/// `minecraft:old_growth_pine_taiga` as "Old growth pine taiga".
pub fn biome_name(biome: &str) -> String {
    let path = biome.rsplit(':').next().unwrap_or(biome).replace('_', " ");
    let mut letters = path.chars();
    letters.next().map_or_else(String::new, |c| c.to_uppercase().chain(letters).collect())
}

fn string(value: &str) -> Tag {
    Tag::String(value.into())
}

fn grey(mut text: Compound) -> Tag {
    text.insert("color".into(), string("gray"));
    text.insert("italic".into(), Tag::Byte(0));
    Tag::Compound(text)
}

impl Link {
    /// The components that make a disc one of this link's: the link, and two lines that say where to.
    pub fn components(&self) -> Compound {
        let link: Compound = [
            ("biome".into(), string(&self.biome)),
            ("pad".into(), Tag::IntArray(self.pad.to_vec())),
        ]
        .into();
        let to = grey([("translate".into(), string(&biome_key(&self.biome)))].into());
        let [x, y, z] = self.pad;
        let at = grey([("text".into(), string(&format!("{x} {y} {z}")))].into());
        [
            ("minecraft:custom_data".into(), Tag::Compound([(LINK.into(), Tag::Compound(link))].into())),
            ("minecraft:lore".into(), Tag::List(vec![to, at])),
        ]
        .into()
    }

    /// The link in a stack's components.
    pub fn read(components: &Compound) -> Option<Self> {
        let Some(Tag::Compound(data)) = components.get(&"minecraft:custom_data".into()) else { return None };
        let Some(Tag::Compound(link)) = data.get(&LINK.into()) else { return None };
        let Some(Tag::String(biome)) = link.get(&"biome".into()) else { return None };
        let pad = match link.get(&"pad".into())? {
            Tag::IntArray(p) => p.as_slice().try_into().ok()?,
            Tag::List(p) => match p.as_slice() {
                [Tag::Int(x), Tag::Int(y), Tag::Int(z)] => [*x, *y, *z],
                _ => return None,
            },
            _ => return None,
        };
        Some(Self { biome: biome.to_string().ok()?, pad })
    }

    pub fn of(stack: &ItemStack) -> Option<Self> {
        Self::read(stack.components()?.as_nbt())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disc_keeps_its_link() {
        let link = Link { biome: "minecraft:dark_forest".into(), pad: [8100, 71, -12] };
        assert_eq!(Link::read(&link.components()), Some(link));
        assert_eq!(Link::read(&Compound::default()), None);
    }

    #[test]
    fn each_mode_has_its_item() {
        assert_eq!([PLAYERS, MOBS, ITEMS].map(Mode::of), [Some(Mode::Players), Some(Mode::Mobs), Some(Mode::Items)]);
        assert_eq!(Mode::of("minecraft:stone"), None);
    }

    #[test]
    fn biomes_have_names() {
        assert_eq!(biome_name("minecraft:old_growth_pine_taiga"), "Old growth pine taiga");
        assert_eq!(biome_key("minecraft:plains"), "biome.minecraft.plains");
    }
}
