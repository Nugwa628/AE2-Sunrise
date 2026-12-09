//! Applied Energistics 2 15.4.12 (TeamAppliedEnergistics, LGPL-3.0) for the arismoko/horizon fork's mod API.
//! Hooks and Parts only, no mixins and no `[[inject]]`, so it builds against the fork's prebuilt SDK.
//!
//! The logic is the upstream port's (`../ae2-horizon/mixins/ae2`), moved onto the fork's APIs:
//! - `core`, `crafting`, `execution`, `grid`: AE2's storage keys and cells, the crafting calculator, the crafting
//!   CPU and the grid (channels, power, network storage). Pure Rust, unchanged from upstream (`cargo test`);
//! - `devices`: AE2's blocks with a block entity, their declared block entity types and Parts;
//! - `net`: the ME network (cables, channels, power); `cells`, `storage`, `screens`: drives, cells, the ME chest and
//!   the terminals (stage 3).
//!
//! Content (blocks, items, recipes, models, the W guide's pages) is in `assets/` and `data/`, written by
//! `tools/make_fork_content.py` from the upstream content mod.

#![allow(dead_code)]

mod commands_menu;
mod perf;
mod ticks;
mod autocraft;
mod planner;
// ETA (agent eta): AE2's API for other mods (`register_machine`) and `/ae2debug eta`.
pub mod api;
mod addons;
mod ae2debug;
mod blocks_gen;
mod bus;
mod capdefer;
// fixB: plain smart cables' channel lights per side.
mod cable_lights;
mod cells;
mod config;
mod craft_screens;
mod core;
mod crafting;
mod devices;
mod execution;
mod grid;
mod mathexpr;
mod net;
mod part_screens;
mod parts;
mod screens;
mod storage;
// AE2's sub-menus (CraftAmountMenu, CraftConfirmMenu, PriorityMenu, SetStockAmountMenu) as real menus.
mod submenu;
mod term_ui;
mod util;
mod spatial;
mod world;
mod tool;
mod transfer;
mod planes;
mod meteor;
mod generators;
mod priority;
mod sky_chest;
mod me_chest;
mod comparator;
mod machines;
mod inscriber;
mod io_port;
mod condenser;
mod craft_cards;
mod iface_fluids;
mod wrench;
mod cell_tools;
mod powered;
mod wireless;
mod portable;
mod toolbox;
// enc: the encoder's panel, the pattern access terminal, JEI's "+" on the crafting terminal.
mod encoder;
mod access_term;
mod matrix;
mod ct_transfer;
// jeix: JEI's "+" on the wireless crafting terminal, and the facades JEI lists.
mod wct_transfer;
mod jei_facades;
// [tools] The matter cannon, colour applicator, paint, charged staff, entropy manipulator, compass, knife.
mod applicator;
mod cannon;
mod handtools;
mod knife;
mod paint;
mod tool_cells;
// [blocks] Gap-list item 8.
mod monitors;
mod links;
mod misc_blocks;
mod qnb;
mod ext_cache; // fixA: the storage bus's cached container
mod xlink; // fixA: quantum bridges across levels
mod anchor;
mod tiny_tnt;
// F15: AE2's developer tools and test commands.
mod dev_tools;
mod testworld;
// polish: visuals and sounds, commands, advancements, JEI extras.
mod effects;
mod commands;
mod advancements;
mod rules;
mod cell_icons;
#[cfg(feature = "jei")]
mod jei_extra;
#[cfg(feature = "jade")]
mod jade;
#[cfg(test)]
mod mp_tests;

use mod_api::*;

#[derive(Default)]
pub(crate) struct Mod;

/// Every payload registrar's version: bump it when any payload grammar, menu `extra` or `ModMenuOpen.data` changes.
pub const PROTOCOL: &str = "ae2-mp-1";

/// The item tint source of the storage cells' status light (BasicStorageCell's item colour, index 1).
const CELL_TINT: &str = "ae2:cell_status";

/// Channels that may change any device's settings; the aim stream and tools don't, and `parts` wakes what it changes.
fn wakes_all(channel: &str) -> bool {
    channel == autocraft::NET_CRAFT || channel == wireless::NET_WIRELESS
}

/// A serverbound channel: the sender is the connection's player, never one named in the bytes.
struct FromClient(&'static str);
impl IPayloadHandler for FromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let player = player.uuid();
        let Ok(host) = cx.server_host() else { return Ok(()) };
        let data = &payload.0;
        if wakes_all(self.0) {
            ticks::wake_all();
        }
        if self.0 == bus::NET_BUS {
            // A level typed into an emitter's screen, and the bus's other requests.
            bus::from_client(host, player, data);
        } else if self.0 == parts::NET_PART {
            parts::from_client(host, player, data);
        } else if self.0 == autocraft::NET_CRAFT {
            autocraft::from_client(host, player, data);
        } else if self.0 == wireless::NET_WIRELESS {
            wireless::from_client(host, player, data);
        } else if self.0 == handtools::NET_TOOLS {
            handtools::from_client(host, player, data);
        }
        Ok(())
    }
}

/// A clientbound channel, dispatched as the fork's `net_from_server` was.
struct FromServer(&'static str);
impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(host) = cx.client_host() else { return Ok(()) };
        let (channel, data) = (self.0, &payload.0[..]);
        if channel == matrix::NET_MTX {
            matrix::from_server(&String::from_utf8_lossy(data));
            return Ok(());
        }
        if config::from_server(channel, data) || submenu::from_server(channel, data) || priority::from_server(channel, data) || bus::from_server(channel, data) || tool::from_server(host, channel, data) || wireless::from_server(host, channel, data) || handtools::from_server(host, channel, data) || craft_screens::from_server(host, channel, data) {
            return Ok(());
        }
        if !part_screens::from_server(channel, data) {
            screens::from_server(&*host, channel, data);
        }
        Ok(())
    }
}

pub(crate) fn declare_storage_for(r: &mut dyn Registrar, block: &str) {
    let (energy, container, fluids) = (Mod::energy_of(block), Mod::container_of(block), Mod::fluids_of(block));
    if energy.is_none() && container.is_none() && fluids.is_none() {
        return;
    }
    let key = r.block_key(block);
    if let Some(e) = energy {
        r.block_energy(&key, e);
    }
    if let Some(c) = container {
        r.block_container(&key, c);
    }
    if let Some(f) = fluids {
        r.block_fluids(&key, f);
    }
}

/// The block entities' storage, declared once per block at registration (the fork asked hooks for these; each answer
/// depends on the block alone).
impl Mod {
    fn declare_storage(r: &mut dyn Registrar) {
        for blocks in devices::kinds().into_values() {
            for block in blocks {
                declare_storage_for(r, &block);
            }
        }
    }

    /// AEBasePoweredBlockEntity's energy storage on the acceptor and the controller: an insert-only FE buffer, which
    /// the fork's ENERGY capability answers for every mod; each tick it goes into the network as AE.
    fn energy_of(block: &str) -> Option<ModEnergyBuffer> {
        if let Some(e) = machines::energy_of(block) {
            return Some(e);
        }
        // A cable bus's buffer is its acceptors' (the other sides answer nothing: `bus::energy`).
        (net::takes_fe(block) || bus::is_cell_block(block)).then(|| ModEnergyBuffer {
            capacity: net::FE_BUFFER,
            max_insert: net::FE_BUFFER,
            max_extract: 0,
            insert_faces: [true; 6],
            extract_faces: [false; 6],
        })
    }

    /// The menus of stage 3: the drive's ten cells, the ME chest's one, a terminal's insert slot (never shown) and
    /// five view cells, the crafting terminal's grid (slot 10, its result, is no slot: the server crafts on a click).
    /// Hoppers reach none of them.
    fn container_of(block: &str) -> Option<ModContainer> {
        // F15: the item generator's endless slots.
        if let Some(c) = dev_tools::container_of(block) {
            return Some(c);
        }
        // The inscriber, IO port and condenser (`machines`).
        if let Some(c) = machines::container_of(block) {
            return Some(c);
        }
        // The wireless access point's boosters and link slots.
        if let Some(c) = wireless::container_of(block) {
            return Some(c);
        }
        // [blocks] The spatial anchor's menu (its statistics; no slot shown).
        if let Some(c) = anchor::container_of(block) {
            return Some(c);
        }
        // [blocks] The quantum link chamber's singularity.
        if let Some(c) = qnb::container_of(block) {
            return Some(c);
        }
        // A cable bus: each side's part's slots (its own menu's, at `side * SLOTS`); the open part's are shown.
        if bus::is_cell_block(block) {
            // No face of its own reaches them: each side's part answers ITEMS (`bus::items`), over these.
            return Some(ModContainer {
                slots: 6 * bus::SLOTS,
                faces: std::array::from_fn(|_| Vec::new()),
                inputs: (0..6 * bus::SLOTS).collect(),
                outputs: (0..6 * bus::SLOTS).collect(),
                insert_rules: Vec::new(),
                menu: Some(bus::MENU.to_owned()),
            });
        }
        // The assembler matrix: a pattern core's slots; every member's menu.
        if let Some(c) = matrix::container_of(block) {
            return Some(c);
        }
        // Stage 4's parts and the cell workbench: their cards (and an interface's nine stored stacks, which hoppers and
        // pipes reach: its ITEMS provider in `parts` keeps each to its config).
        // The charger's one slot (no menu: a use puts in and takes out); hoppers reach it from every side.
        if block == "ae2:charger" {
            return Some(ModContainer { slots: 1, faces: std::array::from_fn(|_| vec![0]), inputs: vec![0], outputs: vec![0], insert_rules: Vec::new(), menu: None });
        }
        // The vibration chamber's fuel and three cards (hoppers reach the fuel only: `generators::vibration_items`);
        // the sky stone chests' 36 slots.
        if generators::is_vibration(block) {
            return Some(ModContainer {
                slots: generators::VIB_SLOTS,
                faces: std::array::from_fn(|_| vec![0]),
                inputs: vec![0],
                outputs: vec![0],
                insert_rules: Vec::new(),
                menu: Some(generators::VIBRATION.to_owned()),
            });
        }
        if let Some(c) = sky_chest::container(block) {
            return Some(c);
        }
        if let Some((menu, slots)) = parts::menu_of(block) {
            let reach: Vec<usize> = if parts::kind(block) == Some(parts::Kind::Interface) { (0..crate::api::hosts::interface_slots(block)).collect() } else { Vec::new() };
            return Some(ModContainer {
                slots,
                faces: std::array::from_fn(|_| reach.clone()),
                inputs: reach.clone(),
                outputs: reach,
                insert_rules: Vec::new(),
                menu: Some(crate::api::hosts::menu_of(block).unwrap_or(menu).to_owned()),
            });
        }
        // Stage 5: a provider's nine patterns and nine return slots (machines and hoppers put into those from any
        // side); a crafting CPU's status (no slots shown); the pattern encoding terminal's insert slot, blank and
        // encoded pattern, view cells.
        if autocraft::is_provider(block) {
            let n = crate::api::hosts::provider_slots(block);
            let ret: Vec<usize> = (n..n + 9).collect();
            return Some(ModContainer {
                slots: n + 9,
                faces: std::array::from_fn(|_| ret.clone()),
                inputs: ret,
                outputs: Vec::new(),
                insert_rules: Vec::new(),
                menu: Some(crate::api::hosts::menu_of(block).unwrap_or("ae2:pattern_provider").to_owned()),
            });
        }
        if crate::api::hosts::base_of(block) == "ae2:molecular_assembler" {
            // The pattern slot, five acceleration cards, the grid and the output (shown only: crafts are worked out).
            return Some(ModContainer {
                slots: 16,
                faces: std::array::from_fn(|_| Vec::new()),
                // Main's Container.canPlaceItem / canTakeItem read these: the menu's clicks need every slot; with no
                // faces, hoppers and pipes still reach none.
                inputs: (0..16).collect(),
                outputs: (0..16).collect(),
                insert_rules: Vec::new(),
                menu: Some(crate::api::hosts::menu_of(block).unwrap_or("ae2:molecular_assembler").to_owned()),
            });
        }
        if autocraft::is_access_terminal(block) {
            return Some(ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| Vec::new()),
                // Main's Container.canPlaceItem / canTakeItem read these: the menu's clicks need every slot; with no
                // faces, hoppers and pipes still reach none.
                inputs: (0..1).collect(),
                outputs: (0..1).collect(),
                insert_rules: Vec::new(),
                menu: Some(crate::api::hosts::menu_of(block).unwrap_or("ae2:pattern_access_terminal").to_owned()),
            });
        }
        if net::is_crafting(block) {
            return Some(ModContainer {
                slots: 1,
                faces: std::array::from_fn(|_| Vec::new()),
                // Main's Container.canPlaceItem / canTakeItem read these: the menu's clicks need every slot; with no
                // faces, hoppers and pipes still reach none.
                inputs: (0..1).collect(),
                outputs: (0..1).collect(),
                insert_rules: Vec::new(),
                menu: Some("ae2:crafting_cpu".to_owned()),
            });
        }
        if block == "ae2:spatial_io_port" {
            // Cell in at 0, used cell out at 1: hoppers and pipes put in and take out as Java's sided inventory.
            return Some(ModContainer {
                slots: 2,
                faces: std::array::from_fn(|_| vec![0, 1]),
                inputs: vec![0],
                outputs: vec![1],
                insert_rules: Vec::new(),
                menu: Some("ae2:spatial_io_port".to_owned()),
            });
        }
        let drive = crate::api::hosts::base_of(block) == "ae2:drive";
        let slots = match crate::api::hosts::base_of(block) {
            "ae2:drive" => crate::api::hosts::drive_slots(block) as usize,
            "ae2:chest" => 1,
            "ae2:terminal" => 1 + storage::VIEW_CELLS,
            "ae2:crafting_terminal" => 11 + storage::VIEW_CELLS,
            "ae2:pattern_encoding_terminal" => 3 + storage::VIEW_CELLS,
            _ => return None,
        };
        Some(ModContainer {
            slots,
            // The drive's cells face every side, as Java's AEBaseInvBlockEntity.getExposedInventoryForSide gives its
            // whole internal inventory (DriveBlockEntity's CellValidInventoryFilter: cells only, `can_place_item`).
            // The ME chest's sides are its own ITEMS provider (`me_chest`); terminals show no inventory.
            faces: std::array::from_fn(|_| if drive { (0..slots).collect() } else { Vec::new() }),
            // Main's Container.canPlaceItem / canTakeItem read these: the menu's clicks need every slot; with no
            // faces, hoppers and pipes still reach none.
            inputs: (0..slots).collect(),
            outputs: (0..slots).collect(),
            insert_rules: Vec::new(),
            menu: Some(crate::api::hosts::menu_of(block).unwrap_or(crate::api::hosts::base_of(block)).to_owned()),
        })
    }

    /// A pattern provider's return tanks (PatternProviderReturnInventory's fluid slots): machines and pipes fill them
    /// from any side; its tick moves them into the network.
    fn fluids_of(block: &str) -> Option<ModFluidTanks> {
        if let Some(t) = machines::fluids_of(block) {
            return Some(t);
        }
        // A cable bus keeps each side's provider's nine return tanks; its sides answer through `bus::fluids`.
        if bus::is_cell_block(block) {
            let mut t = ModFluidTanks::default();
            t.tanks = vec![16_000; 6 * bus::TANKS];
            t.faces = std::array::from_fn(|_| Vec::new());
            t.inputs = (0..6 * bus::TANKS).collect();
            return Some(t);
        }
        if let Some(t) = sky_chest::fluids(block) {
            return Some(t);
        }
        // The interface's fluid stock (`iface_fluids`): nine tanks of four buckets (or `interface_slots` for variants).
        if matches!(crate::api::hosts::base_of(block), "ae2:interface" | "ae2:cable_interface") {
            let tanks = crate::api::hosts::interface_slots(block);
            let mut t = ModFluidTanks::default();
            t.tanks = vec![iface_fluids::TANK_MB as i32; tanks];
            t.faces = std::array::from_fn(|_| (0..tanks).collect());
            t.inputs = (0..tanks).collect();
            t.outputs = (0..tanks).collect();
            return Some(t);
        }
        autocraft::is_provider(block).then(|| {
            let mut t = ModFluidTanks::default();
            t.tanks = vec![16_000; 9];
            t.faces = std::array::from_fn(|_| (0..9).collect());
            t.inputs = (0..9).collect();
            t
        })
    }

}

#[mod_api::sunrise_mod]
impl Hooks for Mod {
    /// The cables' pieces (`hz_cable/*`), which a cable bus cell draws one by one (bus.rs, CableBusBakedModel).
    fn standalone_models(&self, _cx: &RegistrationContext, event: &mut StandaloneModelsEvent<'_>) {
        // fixE: the cell's quartz fiber rods (bus::part_model_ids); fixB: the plain smart cables' lit overlays (cable_lights).
        for id in bus::cable_model_ids().into_iter().chain(bus::part_model_ids()).chain(cable_lights::model_ids()) {
            event.register_model(id);
        }
    }

    fn model_baking_completed(&self, host: &mut dyn ClientHost, _event: &mut ModelBakingCompletedEvent) {
        bus::resolve_cable_models(host);
        cable_lights::resolve_models(host); // fixB
    }

    fn register(&self, r: &mut dyn Registrar, cx: &RegistrationContext) {
        // `/<ns>` commands menu: the client's side of its channel.
        commands_menu::register_payload(r);
        // AE2's machine recipes, read with `recipes_of_type`: Sunrise refuses a recipe file whose serializer no mod
        // registered, so each type and its serializer (the files' `type`, the same id) are declared here.
        // [tools] `ae2:matter_cannon`: the matter cannon's ammo (a data pack's; AE2's own are in `tool_cells`).
        for kind in ["ae2:charger", "ae2:entropy", "ae2:inscriber", "ae2:transform", "ae2:matter_cannon"] {
            r.register_recipe_type(kind);
            r.register_raw_recipe_serializer(kind, kind);
        }
        devices::register(r);
        cable_lights::register(r); // fixB
        Self::declare_storage(r);
        let _ = util::ITEM_ENTITY.set(r.entity_type_key("minecraft:item"));
        // The fork's raw channels, as Sunrise payloads with the same bytes.
        {
            use std::sync::Arc;
            let mut payloads = r.payload_handlers();
            let mut reg = payloads.registrar(PROTOCOL);
            for ch in [bus::NET_BUS, parts::NET_PART, wireless::NET_WIRELESS, handtools::NET_TOOLS] {
                reg.play_bidirectional(PayloadId(ch.into()), Arc::new(FromClient(ch)), Some(Arc::new(FromServer(ch))));
            }
            reg.play_to_server(PayloadId(autocraft::NET_CRAFT.into()), Arc::new(FromClient(autocraft::NET_CRAFT)));
            for ch in [
                autocraft::NET_PLAN,
                autocraft::NET_CPU,
                autocraft::NET_ENC,
                autocraft::NET_PAT,
                autocraft::NET_ASM,
                matrix::NET_MTX,
                storage::NET_ITEMS,
                storage::NET_EXTRAS,
                tool::NET_STATUS,
                priority::NET_PRIORITY,
                submenu::NET_SUB,
                config::NET_CONFIG,
            ] {
                reg.play_to_client(PayloadId(ch.into()), Some(Arc::new(FromServer(ch))));
            }
        }
        spatial::register(r);
        world::register(r);
        powered::register(r);
        wireless::register(r);
        submenu::register(r);
        meteor::register(r);
        handtools::register(r);
        anchor::register(r);
        tiny_tnt::register(r);
        effects::register(r); // polish
        rules::register(r); // polish
        cell_icons::register(r); // polish
        dev_tools::register(r); // F15
        addons::register(r, cx);
    }

    /// F15: the developer tools in AE2's tab while `unsupportedDeveloperTools` is on (both sides build it).
    fn build_creative_mode_tab_contents(&self, host: HostSide, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
        match host {
            HostSide::Server(h) => dev_tools::creative_tab(&*h, event),
            HostSide::Client(h) => dev_tools::creative_tab(&*h, event),
        }
    }

    /// The storage cells' tooltip icons (cell_icons.rs, StorageCellTooltipComponent).
    fn register_client_tooltip_component_factories(&self, _context: &RegistrationContext, event: &mut RegisterClientTooltipComponentFactoriesEvent<'_>) {
        cell_icons::register_factories(event);
    }

    fn register_villager_professions(&self, _context: &RegistrationContext, event: &mut RegisterVillagerProfessionsEvent<'_>) {
        world::professions(event);
    }

    /// fixF: the cells other levels wrote for this level's drives and chests go onto them before anything here uses
    /// them (`storage::flush_held`).
    fn level_tick_pre(&self, host: HostSide, event: &mut LevelTickPreEvent) {
        let _perf = crate::perf::span(crate::perf::K::LevelPre);
        if let HostSide::Server(host) = host {
            storage::flush_held(host, event.level);
        }
    }

    fn level_tick_post(&self, host: HostSide, event: &mut LevelTickPostEvent) {
        let _perf = crate::perf::span(crate::perf::K::LevelPost);
        if let HostSide::Server(host) = host {
            // polish: `/ae2 tickmonitor` times AE2's level tick.
            let timer = commands::monitoring().then(std::time::Instant::now);
            { let _s = crate::perf::sub("thread_here"); screens::server_thread_here(); }
            { let _s = crate::perf::sub("cells_ids"); cells::ids(&*host); }
            { let _s = crate::perf::sub("net"); net::level_tick(host, event.level); }
            { let _s = crate::perf::sub("bus"); bus::level_tick(host, event.level); }
            { let _s = crate::perf::sub("storage"); storage::level_tick(host, event.level); }
            // The formation planes' uses that couldn't run where their items were taken (a player's turn).
            { let _s = crate::perf::sub("planes"); planes::level_tick(host, event.level); }
            let dim = host.dimension();
            let tick = net::with_net(dim, |n| n.tick);
            { let _s = crate::perf::sub("world"); world::transform_scan(host, event.level, dim, tick); }
            { let _s = crate::perf::sub("parts"); parts::level_tick(host, event.level); }
            { let _s = crate::perf::sub("spatial"); spatial::level_tick(host, event.level); }
            { let _s = crate::perf::sub("autocraft"); autocraft::level_tick(host, event.level); }
            { let _s = crate::perf::sub("planner"); planner::level_tick(dim); }
            { let _s = crate::perf::sub("meteor"); meteor::level_tick(host, event.level); }
            { let _s = crate::perf::sub("comparator"); comparator::level_tick(host, event.level); }
            { let _s = crate::perf::sub("inscriber"); inscriber::export_pending(host, event.level); }
            { let _s = crate::perf::sub("craft_cards"); craft_cards::level_tick(host, event.level); }
            { let _s = crate::perf::sub("paint"); paint::level_tick(host, event.level); }
            { let _s = crate::perf::sub("handtools"); handtools::level_tick(host, tick); }
            { let _s = crate::perf::sub("misc_blocks"); misc_blocks::level_tick(host, event.level); }
            { let _s = crate::perf::sub("anchor"); anchor::level_tick(host, event.level); }
            { let _s = crate::perf::sub("tiny_tnt"); tiny_tnt::level_tick(host, event.level); }
            { let _s = crate::perf::sub("advancements"); advancements::level_tick(host, event.level); } // polish
            { let _s = crate::perf::sub("dev_tools"); dev_tools::level_tick(host, event.level); } // F15
            if let Some(t) = timer {
                commands::tick_timed(t.elapsed().as_nanos() as u64);
            }
            if dim == "minecraft:overworld" {
                // After the span: the timing's own log line isn't AE2's tick.
                drop(_perf);
                crate::perf::tick();
            }
        }
    }

    /// polish: sky stone breaks faster with a good tool (SkyStoneBreakSpeed).
    fn player_break_speed(&self, host: HostSide, event: &mut PlayerBreakSpeedEvent) -> Flow {
        let h: &dyn Host = match &host {
            HostSide::Server(h) => &**h,
            HostSide::Client(h) => &**h,
        };
        rules::break_speed(h, event);
        api::player::dispatch_break_speed(h, event);
        if event.cancelled { Flow::Cancel } else { Flow::Continue }
    }

    // ---- The addons' global hooks (api::player); AE2 itself does nothing in them.

    fn player_tick_pre(&self, host: HostSide, event: &mut PlayerTickPreEvent) {
        api::player::dispatch_player_tick_pre(host, event.player);
    }

    fn movement_input_update(&self, host: &dyn ClientHost, event: &mut MovementInputUpdateEvent<'_>) {
        api::player::dispatch_movement_input(host, event);
    }

    fn item_attribute_modifier(&self, event: &mut ItemAttributeModifierEvent<'_>) {
        api::player::dispatch_attribute_modifiers(event);
    }

    fn living_travel(&self, context: &dyn LoopContext, event: &mut LivingTravelEvent<'_>) -> Flow {
        api::player::dispatch_travel(context, event);
        if event.cancelled { Flow::Cancel } else { Flow::Continue }
    }

    fn living_jump_power(&self, context: &dyn LoopContext, event: &mut LivingJumpPowerEvent<'_>) {
        api::player::dispatch_jump_power(context, event);
    }

    fn living_fall(&self, context: &dyn LoopContext, event: &mut LivingFallEvent<'_>) -> Flow {
        api::player::dispatch_fall(context, event);
        if event.cancelled { Flow::Cancel } else { Flow::Continue }
    }

    fn living_incoming_damage(&self, level: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) -> Flow {
        api::player::dispatch_incoming_damage(level, event);
        if event.cancelled { Flow::Cancel } else { Flow::Continue }
    }

    fn living_damage_pre(&self, level: &mut dyn HitHost, event: &mut LivingDamagePreEvent<'_>) {
        api::player::dispatch_damage_pre(level, event);
    }

    fn living_breathe(&self, host: &mut dyn ServerHost, event: &mut LivingBreatheEvent) {
        api::player::dispatch_breathe(host, event);
    }

    fn register_entity_layers(&self, _context: &RegistrationContext, event: &mut RegisterEntityLayersEvent<'_>) {
        api::player::dispatch_entity_layers(event);
    }

    fn register_client_item_extensions(&self, _context: &RegistrationContext, event: &mut RegisterClientItemExtensionsEvent<'_>) {
        api::player::dispatch_client_item_extensions(event);
    }

    // ---- polish: AE2's commands (`/ae2`, `/ae2debug`) and the chunk logger.

    fn register_commands(&self, host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        // F15: the test commands follow `unsupportedDeveloperTools`, which the files may not have been read for yet.
        config::load(&*host);
        commands::add_debug("plan", autocraft::debug_plan);
        commands::add_debug("plans", autocraft::debug_plans);
        commands::add_debug("cpus", autocraft::debug_cpus);
        commands::register(event);
        testworld::register_commands(event); // F15: `/ae2 compass`, `/ae2 setuptestworld`
        event.commands.push(commands_menu::command());
        // ETA (agent eta): `/ae2debug eta`.
        ae2debug::register(event);
    }

    fn chunk_load(&self, host: &mut dyn ServerHost, event: &mut ChunkLoadEvent<'_>) {
        commands::chunk_logged(event.dimension, event.chunk, true);
        meteor::chunk_loaded(&*host, event.dimension, event.chunk); // fixA: older meteorites for the compass
        // W1: a chunk saved before the single cable bus: its old cable blocks are converted (`bus::migrate`).
        if !event.new {
            bus::note_chunk(event.dimension, event.chunk);
        }
    }

    /// The overworld opens before its spawn chunks: the meteorites' biome table for the worldgen workers.
    fn level_load(&self, host: &mut dyn ServerHost, event: &mut LevelLoadEvent<'_>) {
        screens::server_thread_here();
        crate::api::keys::seal();
        meteor::level_load(&*host, event.dimension);
    }

    /// A `/reload`: the meteorites' biome table is built again on the overworld's next tick.
    fn tags_updated(&self, _context: &dyn ReloadContext, event: &mut TagsUpdatedEvent) {
        tool_cells::STALE.store(true, std::sync::atomic::Ordering::Relaxed);
        addons::tags_reloaded();
        if matches!(event.cause, TagsUpdateCause::ServerDataLoad { reload: true }) {
            meteor::tags_reloaded();
        }
    }

    fn chunk_unload(&self, _host: &mut dyn ServerHost, event: &mut ChunkUnloadEvent<'_>) {
        commands::chunk_logged(event.dimension, event.chunk, false);
    }

    /// A network block placed, broken or changed: its level's grids are worked out again at the end of the tick.
    fn block_changed(&self, level: &dyn LevelHost, event: &mut BlockChangedEvent) {
        let ae2 = |s: BlockState| level.state_block(s).is_some_and(|b| b.starts_with("ae2:"));
        if ae2(event.old) || ae2(event.new) {
            let dim = event.dimension.key().id();
            net::mark_dirty(dim);
            let (old, new) = (level.state_block(event.old).map(|b| b.to_string()).unwrap_or_default(), level.state_block(event.new).map(|b| b.to_string()).unwrap_or_default());
            bus::note_changed(dim, [event.pos.x, event.pos.y, event.pos.z], &old, &new);
            // [tools] The meteorite compass's mysterious cubes.
            handtools::block_changed(dim, [event.pos.x, event.pos.y, event.pos.z], &old, &new);
            anchor::note_changed(dim, [event.pos.x, event.pos.y, event.pos.z], &old, &new);
            dev_tools::note_changed(dim, [event.pos.x, event.pos.y, event.pos.z], &old, &new); // F15
            if bus::is_cell_block(&old) && !bus::is_cell_block(&new) {
                misc_blocks::note_cell(false, dim, [event.pos.x, event.pos.y, event.pos.z], &Default::default());
            }
        }
    }

    /// CableBusBlock.onDestroyedByPlayer: a cell loses what the crosshair is on, a part or a facade; the cable takes
    /// the rest with it.
    fn break_block(&self, host: &mut dyn ServerHost, event: &mut BreakBlockEvent<'_>) -> Flow {
        let cell = host.level(host.dimension()).and_then(|l| l.block(&*host, event.pos)).is_some_and(|b| bus::is_cell_block(b.id(&*host).unwrap_or_default()));
        if cell && bus::break_cell(host, event.pos) {
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// [blocks] A punch on a conversion monitor takes a stack out (BlockAttackHook); the monitor isn't dug.
    fn left_click_block(&self, host: &mut dyn ServerHost, event: &mut LeftClickBlockEvent) -> Flow {
        let pos = event.pos;
        let cell = host.level(host.dimension()).and_then(|l| l.block(&*host, pos)).is_some_and(|b| bus::is_cell_block(b.id(&*host).unwrap_or_default()));
        if cell && monitors::punch(host, pos, event.face) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// [blocks] A blast's items: AE2's explosion transforms (entangled singularities).
    fn explosion_detonate(&self, host: &mut dyn ServerHost, event: &mut ExplosionDetonateEvent<'_>) {
        world::explosion_transform(host, event.entities);
        tiny_tnt::blasted(host, event.blocks);
    }

    /// [blocks] A primed tiny TNT blows with AE2's own small blast.
    fn explosion_start(&self, host: &mut dyn ServerHost, event: &mut ExplosionStartEvent<'_>) -> Flow {
        if tiny_tnt::explosion_start(host, event.explosion) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// No game outline on a cable bus: the aimed part's own is drawn (`render_level_stage`).
    fn block_highlight(&self, host: &dyn ClientHost, event: &mut BlockHighlightEvent) -> Flow {
        if bus::is_drawn_cell(host.dimension(), event.pos) { Flow::Cancel } else { Flow::Continue }
    }

    fn submit_custom_geometry(&self, host: &dyn ClientHost, event: &mut SubmitCustomGeometryEvent<'_>) {
        {
            let _perf = crate::perf::span(crate::perf::K::Geometry);
            bus::draw_outline(host, event.draw);
            bus::draw_placement_preview(host, event.draw);
            // [blocks] The spatial anchors' overlay.
            anchor::draw_overlay(host, event.draw);
            api::menu::dispatch_world_overlays(host, event.draw);
        }
        // After the span: the timing's own log line isn't AE2's frame.
        crate::perf::frame();
    }

    /// PlayerContainerEvent.Close (AE2's menus' `removed`): a block's menu (a terminal, a drive, a hosted part's) ends
    /// its record by its block, a menu a mod opened with no block by its window. AE2's clearGridOnClose (a terminal
    /// setting the player's client told the server): the crafting grid back into the network.
    fn player_container_close(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerCloseEvent<'_>) {
        ticks::wake_all();
        let player = event.player.uuid();
        sky_chest::closed(host, player);
        util::debug(&format!("container close: {:?} at {:?} window {:?}", event.menu_type, event.pos, event.menu.and_then(|m| m.container_id(&*host))));
        // A sub-menu's own close is its `menu_removed`'s (`submenu`); the host's menu closing as a sub-menu opens
        // keeps its record (the sub-menu's host, which it returns to).
        if submenu::is_sub_menu(event.menu_type) || submenu::keeps_host(player) {
            return;
        }
        let closed = match event.pos {
            Some(pos) => storage::container_closed(player, host.dimension(), pos),
            None => event.menu.and_then(|m| m.container_id(&*host)).and_then(|w| storage::menu_closed(player, w)),
        };
        if let Some((dim, pos, block)) = closed
            && api::hosts::base_of(&block) == "ae2:crafting_terminal"
            && autocraft::clears_grid(player)
        {
            storage::clear_grid_on_close(host, dim, pos);
        }
    }

    /// A sub-menu installed (its window, for the messages from its screen).
    fn player_container_open(&self, host: &mut dyn ServerHost, event: &mut PlayerContainerOpenEvent<'_>) {
        ticks::wake_all();
        let window = event.menu.and_then(|m| m.container_id(&*host));
        util::debug(&format!("container open: {:?} window {window:?}, {:?} slots", event.menu_type, event.menu.and_then(|m| m.slot_count(&*host))));
        submenu::container_open(event.player, event.menu_type, window);
    }

    fn player_tick_post(&self, host: HostSide, event: &mut PlayerTickPostEvent) {
        let _perf = crate::perf::span(crate::perf::K::PlayerTick);
        if let HostSide::Server(host) = host
            && let Some(player) = event.player.entity().uuid(host)
        {
            storage::player_tick(host, player);
            wireless::player_tick(host, player);
            submenu::player_tick(host, player);
            access_term::player_tick(host, player);
            matrix::player_tick(host, player);
            api::menu::dispatch_server_tick(host, player);
            ct_transfer::player_tick(host, player);
            let tick = net::with_net(host.dimension(), |n| n.tick);
            handtools::player_tick(host, player, tick);
        }
    }

    fn player_logged_in(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedInEvent<'_>) {
        config::send_rules(host, event.player);
    }

    fn player_logged_out(&self, host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        sky_chest::closed(host, event.player);
        wireless::logged_out(event.player);
        submenu::logged_out(event.player);
        handtools::logged_out(event.player);
        autocraft::logged_out(event.player);
        bus::logged_out(event.player);
        encoder::logged_out(event.player);
        ct_transfer::logged_out(event.player);
        addons::player_logout(event.player);
    }

    fn server_starting(&self, host: &mut dyn ServerHost, _event: &mut ServerStartingEvent) {
        config::load(&*host);
        cells::ids(&*host);
        mod_api::if_installed!(host, jade, {
            crate::jade::register();
        });
    }

    /// client.json (and common.json) for the client's own options (config files aren't readable during Setup).
    fn client_player_logging_in(&self, host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingInEvent) {
        config::load(&*host);
    }

    fn client_player_logging_out(&self, _host: &mut dyn ClientHost, _event: &mut ClientPlayerLoggingOutEvent) {
        bus::client_forget();
        screens::client_forget();
        craft_screens::client_forget();
        part_screens::client_forget();
        encoder::client_forget();
        access_term::client_forget();
        matrix::client_forget();
        wireless::client_forget();
        ct_transfer::client_forget();
        sky_chest::client_forget();
        anchor::client_forget();
        misc_blocks::client_forget();
        handtools::client_forget();
        addons::client_forget();
    }

    #[cfg(feature = "jei")]
    #[subscribe]
    fn on_jei_plugins(&self, host: &mut dyn ClientHost, event: &mut jei::RegisterJeiPluginsEvent) {
        event.register(std::sync::Arc::new(jei_extra::Plugin::new(host)));
    }

    fn world_save_start(&self, host: &mut dyn ServerHost, _event: &mut WorldSaveStartEvent) {
        autocraft::save_cpus(host);
    }

    fn server_stopped(&self, _host: &mut dyn ServerHost, _event: &mut ServerStoppedEvent) {
        planner::forget_all();
        ticks::forget_all();
        net::forget_all();
        bus::forget_all();
        storage::forget_all();
        parts::forget_all();
        planes::forget_all();
        autocraft::forget_all();
        world::forget_all();
        generators::forget_all();
        sky_chest::forget_all();
        comparator::forget_all();
        machines::forget_all();
        craft_cards::forget_all();
        wrench::forget_all();
        wireless::forget_all();
        submenu::forget_all();
        access_term::forget_all();
        matrix::forget_all();
        ct_transfer::forget_all();
        handtools::forget_all();
        links::forget_all();
        misc_blocks::forget_all();
        anchor::forget_all();
        tiny_tnt::forget_all();
        advancements::forget_all(); // polish
        dev_tools::forget_all(); // F15
        addons::forget_all();
    }

    /// An annihilation plane placed: its item's enchantments onto it.
    fn entity_place(&self, host: &mut dyn ServerHost, event: &mut EntityPlaceEvent) -> Flow {
        planes::placed(host, event);
        wrench::placed(host, event);
        Flow::Continue
    }

    /// Items lying in water (AE2's in-world transformation).
    /// Told after each entity's own tick.
    fn entity_tick_post(&self, host: HostSide, event: &mut EntityTickPostEvent<'_>) {
        let HostSide::Server(host) = host else { return };
        world::POST_TICKS.store(true, std::sync::atomic::Ordering::Relaxed);
        if event.kind == "minecraft:tnt" {
            let _perf = crate::perf::span(crate::perf::K::EntityTick);
            tiny_tnt::tnt_ticked(host, event.dimension, event.entity);
        }
        if event.kind == "minecraft:item" || event.kind == "item" {
            let _perf = crate::perf::span(crate::perf::K::EntityTick);
            world::item_entity_tick(host, event.dimension, event.entity, 1);
        }
    }

    // ---- Client

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let _perf = crate::perf::span(crate::perf::K::ClientTick);
        cells::ids(&*host);
        wireless::client_tick(host);
        screens::client_tick(host);
        term_ui::open_pending(host);
        part_screens::client_tick(host);
        bus::client_tick(host);
        craft_screens::client_tick(host);
        ct_transfer::client_tick(host);
        api::menu::dispatch_screen_tick(host);
        api::player::dispatch_client_tick(host);
        // JEI's search text, for the terminal's "Use JEI", "Sync with JEI search" and "Clear JEI search on open".
        mod_api::if_installed!(host, jei, {
            jei_extra::sync_search();
        });
    }

    fn render_gui_post(&self, host: &dyn ClientHost, event: &mut RenderGuiPostEvent<'_>) {
        let _perf = crate::perf::span(crate::perf::K::Gui);
        screens::gui_size(event.draw.size());
        // FinishedJobToast (not under F1).
        if host.hud_mode() == HudMode::AllVisible {
            term_ui::hud(host, event.draw);
        }
    }

    fn right_click_block(&self, host: HostSide, event: &mut RightClickBlockEvent<'_>) -> Flow {
        if let HostSide::Client(host) = host {
            screens::clicked_block(&*host, event.click.pos, event.click.hit.face);
        }
        Flow::Continue
    }

    /// AE2's block uses claimed at the block's phase of the click, on the server (the client predicts them through
    /// `devices::predict_use`): the charger, tank, WAP, quantum link, tiny TNT, crank and controller.
    fn use_item_on_block(&self, host: HostSide, event: &mut UseItemOnBlockEvent<'_>) -> Flow {
        let HostSide::Server(host) = host else { return Flow::Continue };
        let Some(level) = util::here(&*host) else { return Flow::Continue };
        // [tools] A block placed into a face covered by paint takes the paint's place.
        paint::clear_for_place(host, event.click);
        // The sky stone tank: a bucket fills from it or empties into it (the block's phase: not while sneaking).
        if event.phase == UsePhase::Block
            && let Some(answer) = sky_chest::tank_use(host, event.click)
        {
            *event.cancellation_result = answer;
            return Flow::Cancel;
        }
        // The wireless access point's screen (a beacon template too).
        if event.phase == UsePhase::Block
            && let Some(answer) = wireless::wap_use(host, event.click)
        {
            *event.cancellation_result = answer;
            return Flow::Cancel;
        }
        // [blocks] The quantum link chamber's screen (a beacon template too).
        if event.phase == UsePhase::Block
            && let Some(answer) = qnb::link_use(host, event.click)
        {
            *event.cancellation_result = answer;
            return Flow::Cancel;
        }
        // [blocks] Flint and steel on tiny TNT (a beacon template too).
        if event.phase == UsePhase::Block
            && let Some(answer) = tiny_tnt::block_use(host, event.click)
        {
            *event.cancellation_result = answer;
            return Flow::Cancel;
        }
        // [blocks] The crank (a beacon template too).
        if let Some(answer) = misc_blocks::crank_use(host, event.click) {
            *event.cancellation_result = answer;
            return Flow::Cancel;
        }
        // polish: the controller's network status.
        if event.phase == UsePhase::Block
            && let Some(answer) = tool::controller_use(host, event.click)
        {
            *event.cancellation_result = answer;
            return Flow::Cancel;
        }
        // The charger's (ChargerBlock.onActivated) in the block's phase: the held item's own first use (a wrench, a
        // memory card) comes before it, as onItemUseFirst does in Java.
        if event.phase != UsePhase::Block || net::block_id(&*host, level, event.click.pos) != "ae2:charger" {
            return Flow::Continue;
        }
        util::debug(&format!("charger: use_item_on_block {:?}", event.phase));
        match world::charger_use(host, event.click) {
            Some(answer) => {
                *event.cancellation_result = answer;
                Flow::Cancel
            }
            None => Flow::Continue,
        }
    }

    /// The crafting overlays (amount, plan) take the clicks while open; a click on a craftable entry opens them.
    fn screen_mouse_button_pressed_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if event.screen.menu.is_some_and(|m| m.starts_with("ae2:")) {
            let menu = host.local_player().and_then(|p| p.container_menu(host));
            let window = menu.and_then(|m| m.container_id(host));
            util::debug(&format!(
                "client: press {} on {:?} (window {window:?}, menu slots {:?}) of {} slots at {:?}",
                event.button,
                event.screen.menu,
                menu.and_then(|m| m.slot_count(host)),
                event.screen.slots,
                event.screen.mouse
            ));
        }
        if tool::is_open(host) {
            if tool::pressed(host, event.screen, event.button) {
                event.cancelled = true;
                return Flow::Cancel;
            }
            return Flow::Continue;
        }
        // The upgrade toolbelt beside a machine's screen.
        if let Some(msg) = toolbox::belt_pressed(host, event.screen, event.button) {
            if !msg.is_empty() {
                wireless::queue(msg);
            }
            event.cancelled = true;
            return Flow::Cancel;
        }
        if term_ui::pressed(host, event.screen, event.button) || wireless::portable_middle(event.screen, event.button) || craft_screens::pressed(host, event.screen, event.button) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        let _perf = crate::perf::span(crate::perf::K::Screen);
        if tool::is_open(host) {
            tool::draw(host, event.draw, event.screen);
            return;
        }
        craft_screens::render_post(host, event.draw, event.screen);
        term_ui::render_post(host, event.draw, event.screen);
        toolbox::belt_draw(host, event.draw, event.screen);
        mod_api::if_installed!(host, jei, {
            jei_extra::inscriber_tooltip(host, event.draw, event.screen);
        });
        screens::panels_frame_end();
    }

    /// The upgrade and view cell panels beside AE2's screens, kept clear by recipe viewers' item panels.
    fn screen_exclusion_areas(&self, host: &dyn ClientHost, event: &mut ScreenExclusionAreasEvent<'_>) {
        event.areas.extend(screens::extra_areas(host, event.screen));
    }

    fn screen_mouse_scrolled_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if tool::is_open(host) {
            tool::scrolled(event.scroll[1]);
            return Flow::Cancel;
        }
        if submenu::scrolled(event.screen, event.scroll[1]) || term_ui::takes_input(event.screen) || access_term::scrolled(host, event.screen, event.scroll[1]) || craft_screens::scrolled(event.screen, event.scroll[1]) || part_screens::scrolled(event.screen, event.scroll[1]) || screens::scrolled(host, event.screen, event.scroll[1]) || api::menu::dispatch_screen_scroll(host, event.screen, event.scroll[1]) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_mouse_dragged_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if access_term::dragged(host, event.screen) || screens::dragged(event.screen) || api::menu::dispatch_screen_drag(host, event.screen) {
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn screen_mouse_button_released_pre(&self, _host: &mut dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        screens::released();
        access_term::released();
        encoder::released();
        api::menu::dispatch_screen_release();
        Flow::Continue
    }

    fn screen_key_pressed_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if knife::is_open(host) && knife::key(host, event.key) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if submenu::key(host, event.screen, event.key) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if term_ui::key(host, event.screen, event.key) || access_term::key(event.screen, event.key) || craft_screens::key(host, event.screen, event.key) || part_screens::key(event.screen, event.key) || screens::key(event.screen, event.key) || api::menu::dispatch_screen_key(host, event.screen, event.key) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        // jeix: JEI's R and U over an item menu's terminal entries (its slots are JEI's own).
        if wireless::is_item_menu(event.screen.menu) {
            #[allow(unused_mut)]
            let mut shown = false;
            mod_api::if_installed!(host, jei, {
                shown = crate::jei_extra::lookup(host, event.screen, event.key, event.modifiers);
            });
            if shown {
                event.cancelled = true;
                return Flow::Cancel;
            }
        }
        Flow::Continue
    }

    fn screen_char_typed_pre(&self, host: &mut dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if overlay_screen(event.screen.id) {
            return Flow::Continue;
        }
        if knife::is_open(host) && knife::typed(host, event.c) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if submenu::typed(event.screen, event.c) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        if term_ui::takes_input(event.screen) || access_term::typed(event.screen, event.c) || craft_screens::typed(event.screen, event.c) || part_screens::typed(event.screen, event.c) || screens::typed(event.screen, event.c) || api::menu::dispatch_screen_char(host, event.screen, event.c) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    fn screen_init_post(&self, _host: &dyn ClientHost, event: &mut ScreenInitPostEvent<'_>) {
        craft_screens::confirm_visible(event.screen.menu == Some(submenu::CRAFT_CONFIRM));
    }

    fn screen_closing(&self, _host: &dyn ClientHost, event: &mut ScreenClosingEvent<'_>) {
        if event.screen.mod_screen == Some(craft_screens::ERROR_SCREEN) {
            craft_screens::close_error();
            return;
        }
        if event.screen.menu == Some(submenu::CRAFT_CONFIRM) {
            craft_screens::confirm_visible(false);
        }
        if event.screen.mod_screen == Some(term_ui::SETTINGS_SCREEN) {
            term_ui::closing();
            return;
        }
        if event.screen.mod_screen == Some(encoder::AMOUNT_SCREEN) {
            encoder::close_dialog();
            return;
        }
        screens::closing();
        craft_screens::closing();
        encoder::closing();
        access_term::closing();
        term_ui::closing();
        part_screens::closing();
        screens::panels_clear();
    }

    /// The addons' world fluid models (api::fluids).
    fn register_fluid_models(&self, _context: &RegistrationContext, event: &mut RegisterFluidModelsEvent<'_>) {
        for model in crate::api::fluids::fluid_models() {
            event.register(model);
        }
    }

    /// CellState.getStateColor on the cell's light (StorageCellItem's colour handler).
    fn register_item_tint_sources(&self, _context: &RegistrationContext, event: &mut RegisterItemTintSourcesEvent<'_>) {
        let Ok(id) = Identifier::parse(CELL_TINT) else { return };
        event.register(id, |_config| {
            Ok(|host: &dyn ClientHost, input: &ItemTintInput<'_>| {
                cells::ids(host);
                let status = cells::cell_status(input.stack).clamp(0, 4) as usize;
                0xFF00_0000 | cells::STATUS_COLORS[status]
            })
        });
    }

    fn item_tooltip(&self, host: &dyn ClientHost, event: &mut ItemTooltipEvent<'_>) {
        cells::ids(host);
        let Some(stack) = event.stack.project() else { return };
        let stack = &stack;
        for line in api::hosts::pattern_item(cells::sid(stack)).is_none().then(|| autocraft::pattern_tooltip(host, stack)).into_iter().flatten() {
            let _ = event.lines.push(Text::literal(line), 0xFFAA_AAAA);
        }
        for line in cells::cell_tooltip(stack) {
            let _ = event.lines.push(Text::literal(line.trim_start_matches("§7")), 0xFFAA_AAAA);
        }
        // AE2's powered items: "Stored Energy" (Tooltips.energyStorageComponent).
        if let Some(line) = powered::tooltip(host, stack) {
            let _ = event.lines.push(Text::literal(line), 0xFFAA_AAAA);
        }
        // [tools] Energy cells' stored energy, the name press's name, the applicator's colour.
        for line in handtools::tooltip(host, stack).into_iter().chain(applicator::tooltip(host, stack)) {
            let _ = event.lines.push(Text::literal(line), 0xFFAA_AAAA);
        }
    }

    // ---- [tools] The hand tools' hooks

    /// The colour applicator's wheel while sneaking (MouseWheelScrolled).
    fn mouse_scrolling(&self, host: &mut dyn ClientHost, event: &mut MouseScrollingEvent) -> Flow {
        if applicator::client_wheel(host, event.scroll[1]) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// Picking a coloured block with the colour applicator selects its colour (ColorApplicatorPickColorHook).
    fn player_pick_item(&self, host: &mut dyn ServerHost, event: &mut PlayerPickItemEvent<'_>) -> Flow {
        if !event.from_entity && applicator::pick(host, event.player, event.pos) {
            event.cancelled = true;
            return Flow::Cancel;
        }
        Flow::Continue
    }

    /// An energy cell drops with its charge (EnergyCellBlockEntity's DISMANTLE_ITEM settings), an annihilation plane
    /// with its enchantments.
    fn block_drops(&self, level: &dyn LevelHost, event: &mut BlockDropsEvent<'_>) -> Flow {
        if let Some(block) = level.state_block(event.state) {
            let (dim, pos) = (event.dimension.key().id(), [event.pos.x, event.pos.y, event.pos.z]);
            handtools::block_drops(dim, pos, block, &mut event.drops);
            planes::block_drops(dim, pos, block, event.block_entity_data, &mut event.drops);
            parts::block_drops(pos, block, event.block_entity_data, &mut event.drops);
        }
        Flow::Continue
    }

    /// The meteorite compass's needle (MeteoriteCompassBakedModel).
    fn register_range_select_item_model_property(&self, _context: &RegistrationContext, event: &mut RegisterRangeSelectItemModelPropertyEvent<'_>) {
        let Ok(id) = Identifier::parse(handtools::COMPASS_PROPERTY) else { return };
        event.register(id, |_config| {
            Ok(|host: &dyn ClientHost, _input: &ItemModelPropertyInput<'_>| handtools::compass_property(host))
        });
    }
}

/// The closure's own error of an aborted transaction (Sunrise f8aa80e's `TransactionError::Aborted`); the scope
/// refusals answer as the old API's transaction did not run (`None`).
pub(crate) fn aborted<E>(error: TransactionError<E>) -> Option<E> {
    match error {
        TransactionError::Aborted(e) => Some(e),
        _ => None,
    }
}

/// The overlays and prompts the screen input Pre hooks reach since Sunrise f8aa80e (hook versions 2 and 3) and did not
/// before; AE2's screen input stays off them, as on 7cfdf81.
fn overlay_screen(id: &str) -> bool {
    matches!(
        id,
        "command_prompt" | "link_prompt" | "code_of_conduct" | "server_pack_prompt" | "dialog" | "book_view" | "book_edit" | "book_sign" | "lectern" | "sign_editor"
    )
}

#[cfg(test)]
mod s6_tests {
    use super::*;

    #[test]
    fn the_protocol_is_versioned_and_every_registrar_uses_it() {
        assert_ne!(PROTOCOL, "1");
        for source in [include_str!("lib.rs"), include_str!("commands_menu.rs"), include_str!("addons/merequester/ui/mod.rs")] {
            assert!(source.contains("PROTOCOL)"));
            assert!(!source.contains(concat!("registrar", "(\"")));
        }
    }

    #[test]
    fn built_in_interfaces_reach_nine_slots() {
        for block in ["ae2:interface", "ae2:cable_interface"] {
            assert_eq!(crate::api::hosts::interface_slots(block), 9);
            if let Some(c) = Mod::container_of(block) {
                assert_eq!(c.inputs, (0..9).collect::<Vec<_>>());
                assert!(c.faces.iter().all(|f| *f == c.inputs));
            }
        }
    }

    #[test]
    fn only_rate_limited_channels_wake_everything() {
        assert!(wakes_all(autocraft::NET_CRAFT) && wakes_all(wireless::NET_WIRELESS));
        assert!(!wakes_all(bus::NET_BUS) && !wakes_all(parts::NET_PART) && !wakes_all(handtools::NET_TOOLS));
    }
}
