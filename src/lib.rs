//! Ringworld Teleports: a receiver pad in every biome of a Ringworld, and transmitter pads that send
//! to them (README.md). Built on the ringworld mod's `api`.

pub mod advancements;
pub mod disc;
pub mod landmark;
pub mod receivers;
pub mod sites;
pub mod transmitter;

use mod_api::{
    BlockEntityPart, BlockEntityTickEvent, BlockEntityTickReply, BlockEntityTicksEvent, BlockPart, ClientHost, Command,
    Flow, Hooks, Host, HostSide, InteractionResult, MenuContainer, MenuPart, MenuSlotRulesEvent, ModContainer, RegisterCommandsEvent, Registrar,
    RegistrationContext, RunModCommandEvent, Screen, ScreenDrawEvent, ScreenEvent, ScreenSlot, ServerHost,
    ServerStoppedEvent, ServerStoppingEvent, ServerTickEvent, ServerTickPhase, Text, UseItemOnBlockEvent, UsePhase, UseWithoutItemEvent,
};

pub const MOD_ID: &str = "ringworld_teleports";
const MENU: &str = "ringworld_teleports:transmitter";
/// Where the disc is on the transmitter's screen.
const DISC_SLOT: [f32; 2] = [80.0, 24.0];

#[derive(Default)]
pub struct Teleports;

struct Receiver;
struct Transmitter;
struct DiscSlot;

#[mod_api::horizon_part]
impl BlockPart for Receiver {
    fn use_without_item(&self, host: &mut dyn ServerHost, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        if let Some(player) = host.player(event.click.player) {
            receivers::give_disc(host, player, event.click.pos);
        }
        Some(InteractionResult::SuccessServer)
    }
}

#[mod_api::horizon_part]
impl BlockPart for Transmitter {}

#[mod_api::horizon_part]
impl BlockEntityPart for Transmitter {
    fn block_entity_ticks(&self, _: &dyn Host, event: &mut BlockEntityTicksEvent<'_>) {
        event.ticks = true;
    }

    fn block_entity_tick(&self, host: &mut dyn ServerHost, event: &mut BlockEntityTickEvent<'_>) {
        *event.reply = BlockEntityTickReply::Unchanged;
        let Some(level) = host.level(host.dimension()) else { return };
        let Some(now) = level.game_time(&*host) else { return };
        let disc = event.entity.data_view().copy_item_slot(0);
        transmitter::run(host, level, event.pos, disc.as_ref(), now as u64);
    }

    fn screen(&self, _: &dyn Host, _: &mut ScreenEvent<'_>) -> Option<Screen> {
        Some(Screen {
            width: 176.0,
            height: 144.0,
            slots: vec![Some(ScreenSlot { position: DISC_SLOT, ..Default::default() })],
            inventory_x: 8.0,
            inventory_y: 62.0,
            ..Default::default()
        })
    }

    fn screen_draw(&self, _: &dyn ClientHost, event: &mut ScreenDrawEvent<'_>) {
        // An amber ring round the disc's slot, as on the pad.
        let [x, y] = [event.origin[0] + DISC_SLOT[0] - 4.0, event.origin[1] + DISC_SLOT[1] - 4.0];
        const AMBER: u32 = 0xFFE8_9A2E;
        for r in [[x, y, 24.0, 1.0], [x, y + 23.0, 24.0, 1.0], [x, y, 1.0, 24.0], [x + 23.0, y, 1.0, 24.0]] {
            event.draw.fill(r, AMBER);
        }
    }
}

#[mod_api::horizon_part]
impl MenuPart for DiscSlot {
    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.slot == 0 && event.container == MenuContainer::Main {
            event.may_place = transmitter::takes(&event.stack.item().id(host));
            event.max_stack = 1;
        }
    }
}

#[mod_api::horizon_mod]
impl Hooks for Teleports {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        let receiver = r.block_key(landmark::RECEIVER);
        r.block_part(receiver, Receiver);
        let pad = r.block_key(transmitter::BLOCK);
        r.block_container(&pad, ModContainer { slots: 1, menu: Some(MENU.into()), ..Default::default() });
        let entity = r.block_entity_type("transmitter_pad").blocks(&["transmitter_pad"]).build();
        r.block_entity_part(&entity, Transmitter).expect("the mod's own block entity type");
        r.menu_part(MENU, DiscSlot);
        let _ = transmitter::DUST.set(r.particle_key("minecraft:dust"));
    }

    /// The client knows too that a click on a receiver is taken: else it draws the block in the hand as placed.
    fn use_item_on_block(&self, host: HostSide, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        let HostSide::Client(host) = host else { return Flow::Continue };
        if event.phase != UsePhase::Block {
            return Flow::Continue;
        }
        let level = host.local_player().and_then(|p| p.entity().level(&*host));
        let block = level.and_then(|l| l.block_state(&*host, event.click.pos)).map(|s| s.block().id(&*host));
        if block.as_deref() != Some(landmark::RECEIVER) {
            return Flow::Continue;
        }
        *event.cancellation_result = InteractionResult::Success;
        Flow::Cancel
    }

    fn server_tick(&self, host: &mut dyn ServerHost, event: &mut ServerTickEvent<'_>) {
        if matches!(event.phase, ServerTickPhase::ServerTickEnd { .. }) {
            receivers::tick(host);
            transmitter::tick(host);
        }
    }

    fn server_stopping(&self, host: &mut dyn ServerHost, _: &mut ServerStoppingEvent) {
        receivers::stopping(host);
    }

    fn server_stopped(&self, _: &mut dyn ServerHost, _: &mut ServerStoppedEvent) {
        receivers::clear();
        transmitter::clear();
    }

    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::op("ringworld_teleports receivers", 2));
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        if event.command.literals != ["ringworld_teleports", "receivers"] {
            return Flow::Continue;
        }
        let sites = receivers::all();
        if sites.is_empty() {
            let _ = host.commands().feedback(Text::literal("This world has no receivers."));
        }
        for site in sites {
            let at = site.pad.map_or("not built yet".to_owned(), |[x, y, z]| format!("{x} {y} {z}"));
            let _ = host.commands().feedback(Text::literal(format!("{}: {at}", disc::biome_name(&site.biome))));
        }
        Flow::Cancel
    }
}
