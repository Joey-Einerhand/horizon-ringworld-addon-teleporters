# Ringworld Teleports

A companion mod for [Ringworld](https://github.com/Joey-Einerhand/horizon-ringworld-mod-claude) on Horizon (Minecraft 26.4.1).
Every biome of a Ringworld has a receiver pad somewhere. Take a disc from it, put the disc in a transmitter pad of your
own, and step on.

![A transmitter pad on a meadow](docs/pictures/transmitter.jpg)

## Receivers

Each biome the ring guarantees has one **receiver pad**, with a glowing cyan ring, near the middle of its stretch: level with the floor of a
round platform with four lamps, afloat on the oceans. A cave biome's receiver is in a chamber in the cave; a ladder goes
down to it from two lamps on the surface.

![A receiver with its four lamps](docs/pictures/receiver.jpg)

- Come within 40 blocks and the receiver is on your Atlas, as a cyan portal marker.
- Right-click it for a **teleport disc** linked to it. Take as many as you like.
- It can't be broken, moved or crafted.

In a world you already played, a receiver is only built where nothing was built before. It appears when its chunk loads.

## Transmitters

Craft a **transmitter pad** from 8 diamonds around an Eye of Ender. Any pickaxe mines it.

- Right-click it and put a disc in its slot. The ring on the pad turns from grey to amber.
- Stand on it for a second and a half and you are at the disc's receiver. If something is in the way there, you arrive
  beside it.
- It works from any dimension, always to the ring.
- After arriving, a pad won't take you again for 3 seconds.

## Discs

A disc moves one kind of thing. Craft it with another item to change what; it stays linked.

| Disc | Moves | Craft any disc with |
| --- | --- | --- |
| Players | players | an ender pearl |
| Mobs | animals and monsters | a lead |
| Items | dropped items | a hopper |

## Good to know

- Put `ringworld_teleports-0.1.0.hmod` from the [latest release](https://github.com/Joey-Einerhand/horizon-ringworld-addon-teleporters/releases/latest)
  in `horizon-native-mods`, beside [Ringworld](https://github.com/Joey-Einerhand/horizon-ringworld-mod-claude), on the server and on every client. It does nothing in worlds that aren't a ring.
- `/ringworld_teleports receivers` (operators) lists every receiver and where it is.

## Building

It is a native mod and needs the Ringworld mod beside it. From the Ringworld repository:

```sh
bash tools/test.sh ../ringworld-teleports
bash tools/build.sh "$PWD" ../ringworld-teleports
```

`python tools/assets.py` draws the textures and makes the sounds again. AGPL-3.0, © 2026 Joey Einerhand.
