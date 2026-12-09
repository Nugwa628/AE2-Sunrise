//! AE2's parts and the cell workbench on the server (stage 4): import, export and storage buses, interfaces (the block
//! and the cable part), P2P tunnels (ME, item, fluid, FE, redstone, light), level emitters and the cell workbench.
//!
//! The logic is the upstream port's (`ae2-horizon/mixins/ae2/me.rs`: `bus_tick`/`run_buses`, `ExternalFluids`, the
//! interface's stocking, `p2p_click`/`p2p_input_tick`, the level emitter in `block_entity_tick`, `workbench_tick`), on
//! the fork's APIs:
//! - every bus, the storage bus and the P2P tunnels reach any mod's inventory through the fork's `ITEMS`, `FLUIDS` and
//!   `ENERGY` capabilities (`LevelRef::capability`, `ResourceHandler` inserts and extractions in `host.transaction`),
//!   not side-slot tables;
//! - an interface's slots, and a tunnel's front, answer `ITEMS`/`FLUIDS`/`ENERGY` to other mods through providers asked
//!   before the game's (`block_entity_capability_before_game`): an input hands what comes in to its outputs' fronts, an
//!   output reaches what is in front of its input (CapabilityP2PTunnelPart);
//! - redstone goes out through `BlockPart::block_signal` and `update_neighbors`; a light tunnel's output lights by its
//!   block state (`state_light`);
//! - a storage bus's container is mounted into the grid's `NetworkStorage` for one call (`storage::with_storage`): what
//!   it held when mounted, its changes written back through the face when unmounted (upstream storage_open/close).
//!
//! Multiplayer rules (upstream PLAN.md Round 24): a part's buttons act only for a player whose menu it is, in this level
//! and within 8 blocks, rate limited (`storage::viewer_for_button`, `rate_ok`); a level typed on the client is checked
//! and clamped on the server.

use crate::api::hosts::{base_of, bus_logic, ExportStep, ImportStep, KeyRule};
use crate::cells::*;
use crate::core::{Actionable, AeKey, FuzzyMode, KeyCounter, KeyType};
use crate::storage::{self, Scope};
use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

pub(crate) const NET_PART: &str = "ae2:part";

// ---- Menu buttons (the part screens' left toolbars and ghost cells)

pub(crate) const BTN_REDSTONE: i32 = 1;
pub(crate) const BTN_SCHEDULE: i32 = 2;
pub(crate) const BTN_CRAFT_ONLY: i32 = 3;
pub(crate) const BTN_FUZZY: i32 = 4;
pub(crate) const BTN_CLEAR: i32 = 5;
pub(crate) const BTN_PARTITION: i32 = 6;
pub(crate) const BTN_REPORT: i32 = 7;
pub(crate) const BTN_EXTRACT_FILTER: i32 = 8;
pub(crate) const BTN_ACCESS: i32 = 9;
pub(crate) const BTN_EMIT_MODE: i32 = 11;
/// The level emitter's Settings.CRAFT_VIA_REDSTONE (with a Crafting Card, in the redstone mode's place).
pub(crate) const BTN_CRAFT_RS: i32 = 12;
pub(crate) const BTN_WB_COPY: i32 = 15;
/// The formation plane's Block Placement (Settings.PLACE_BLOCK): `drop_items` 0 places, 1 drops as items.
pub(crate) const BTN_PLACE: i32 = 20;
/// A right-click on a toolbar button: the setting before (SettingToggleButton).
pub(crate) const BACK: i32 = 1 << 8;
/// A ghost cell: `GHOST | cell << 3 | action` (0 left, 1 right, 2 wheel up, 3 wheel down).
pub(crate) const GHOST: i32 = 1 << 20;
/// A stored cell of an interface with a stack multiplier: `STORAGE_CELL | cell << 3 | flags` (bit 0 right-click, bit 1
/// shift). Acted on by `iface_fluids::menu_button`, which holds the player's cursor.
pub(crate) const STORAGE_CELL: i32 = 1 << 18;
/// The bits of a `STORAGE_CELL` button that name its cell and click.
pub(crate) const STORAGE_MASK: i32 = STORAGE_CELL - 1;

/// The redstone card's modes (RedstoneMode): ignore, active with signal, without, once per pulse.
pub(crate) const REDSTONE_MODES: [&str; 3] = ["Active with signal", "Active without signal", "Active once per pulse"];

// ---- Kinds

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Import,
    Export,
    StorageBus,
    Interface,
    LevelEmitter,
    EnergyEmitter,
    P2p,
    Workbench,
}

pub(crate) fn kind(block: &str) -> Option<Kind> {
    Some(match crate::api::hosts::base_of(block) {
        "ae2:import_bus" => Kind::Import,
        "ae2:export_bus" => Kind::Export,
        // The formation plane: a storage bus's filter, cards and screen (FormationPlaneMenu has the same config).
        "ae2:storage_bus" | "ae2:formation_plane" => Kind::StorageBus,
        "ae2:interface" | "ae2:cable_interface" => Kind::Interface,
        "ae2:level_emitter" => Kind::LevelEmitter,
        "ae2:energy_level_emitter" => Kind::EnergyEmitter,
        "ae2:cell_workbench" => Kind::Workbench,
        b if is_p2p(b) => Kind::P2p,
        _ => return None,
    })
}

pub(crate) const P2P_KINDS: [&str; 6] =
    ["ae2:me_p2p_tunnel", "ae2:item_p2p_tunnel", "ae2:fluid_p2p_tunnel", "ae2:redstone_p2p_tunnel", "ae2:light_p2p_tunnel", "ae2:fe_p2p_tunnel"];

pub(crate) fn is_p2p(block: &str) -> bool {
    P2P_KINDS.contains(&block)
}

/// Blocks with a part screen (a menu of their own).
pub(crate) fn has_screen(block: &str) -> bool {
    kind(block).is_some_and(|k| k != Kind::P2p)
}

/// The content menu type of a part's container (`data/ae2/sunrise/menu/*.json`) and its slots.
pub(crate) fn menu_of(block: &str) -> Option<(&'static str, usize)> {
    Some(match kind(block)? {
        Kind::Import | Kind::Export => ("ae2:io_bus", crate::api::hosts::card_slots(block)),
        Kind::StorageBus => ("ae2:storage_bus", crate::api::hosts::card_slots(block)),
        Kind::Interface => (crate::api::hosts::menu_of(block).unwrap_or("ae2:interface"), crate::api::hosts::interface_slots(block) + 1),
        Kind::LevelEmitter => ("ae2:level_emitter", 2),
        Kind::EnergyEmitter => ("ae2:energy_level_emitter", 1),
        Kind::Workbench => ("ae2:cell_workbench", 5),
        Kind::P2p => return None,
    })
}

/// Where a part's upgrade cards start in its container, and how many slots.
pub(crate) fn upgrade_slots(block: &str) -> (usize, usize) {
    match kind(block) {
        Some(Kind::Import | Kind::Export | Kind::StorageBus) => (0, crate::api::hosts::card_slots(block)),
        Some(Kind::Interface) => (crate::api::hosts::interface_slots(block), 1),
        Some(Kind::LevelEmitter) => (1, 1),
        Some(Kind::Workbench) => (1, 4),
        _ => (0, 0),
    }
}

/// The cards a part takes, and how many of each (Upgrades.getMaxInstallable, the parts' `upgrades` in AE2's
/// UpgradesInit).
pub(crate) fn card_limit(block: &str, card: &str) -> usize {
    if let Some(n) = crate::api::hosts::extra_card_limit(block, card) {
        return n;
    }
    let k = kind(block);
    match (k, card) {
        (Some(Kind::Import | Kind::Export), "ae2:capacity_card") => 2,
        (Some(Kind::Import | Kind::Export), "ae2:speed_card") => 4,
        (Some(Kind::Import | Kind::Export), "ae2:fuzzy_card" | "ae2:redstone_card") => 1,
        (Some(Kind::Import), "ae2:inverter_card") => 1,
        (Some(Kind::Export), "ae2:crafting_card") => 1,
        (Some(Kind::StorageBus), "ae2:capacity_card") => 5,
        (Some(Kind::StorageBus), "ae2:fuzzy_card" | "ae2:inverter_card" | "ae2:void_card") => 1,
        (Some(Kind::Interface), "ae2:fuzzy_card" | "ae2:crafting_card") => 1,
        (Some(Kind::LevelEmitter), "ae2:fuzzy_card" | "ae2:crafting_card") => 1,
        _ => 0,
    }
}

pub(crate) fn is_card(id: &str) -> bool {
    id.starts_with("ae2:") && id.ends_with("_card") && id != "ae2:basic_card" && id != "ae2:advanced_card"
}

/// The cards of `card` that count (no more than the part takes).
fn cards(block: &str, fields: &Fields, card: &str) -> usize {
    let (from, n) = upgrade_slots(block);
    let have: usize = fields.items.iter().skip(from).take(n).flatten().filter(|s| sid(s) == card).map(|s| s.count() as usize).sum();
    have.min(card_limit(block, card))
}

/// `menu_slot_rules`: cards in the upgrade slots (one a slot), cells in the workbench's cell slot.
pub(crate) fn slot_rules(menu: &str, slot: usize, stack: &ItemStack, may_place: &mut bool, max_stack: &mut u32) {
    slot_rules_id(menu, slot, sid(stack), may_place, max_stack);
}

fn slot_rules_id(menu: &str, slot: usize, id: &str, may_place: &mut bool, max_stack: &mut u32) {
    let host = crate::api::hosts::block_for_menu(menu);
    let (menu, custom_slots) = crate::api::menu::menu_base(menu).unwrap_or((menu, 0));
    let base = match menu {
        "ae2:io_bus" | "ae2:import_bus" => "ae2:import_bus",
        "ae2:export_bus" => "ae2:export_bus",
        "ae2:storage_bus" => "ae2:storage_bus",
        "ae2:formation_plane" => "ae2:formation_plane",
        "ae2:interface" => "ae2:interface",
        "ae2:level_emitter" => "ae2:level_emitter",
        "ae2:cell_workbench" => "ae2:cell_workbench",
        _ => return,
    };
    let block = host.unwrap_or(base);
    if menu == "ae2:interface" && is_oversize(block) && slot < crate::api::hosts::interface_slots(block) {
        *may_place = false;
        return;
    }
    if menu == "ae2:cell_workbench" && slot == 0 {
        // [tools] Portable cells, the matter cannon and the colour applicator too (ICellWorkbenchItem).
        *may_place = is_cell_item(id) || id == "ae2:view_cell" || crate::tool_cells::workbench_takes(id);
        *max_stack = 1;
        return;
    }
    let (from, n) = if menu == "ae2:interface" && custom_slots > 0 { (custom_slots, 1) } else { upgrade_slots(block) };
    if slot >= from && slot < from + n {
        let any_bus = menu == "ae2:io_bus" && (card_limit("ae2:import_bus", id) > 0 || card_limit("ae2:export_bus", id) > 0);
        *may_place = if menu == "ae2:cell_workbench" { is_cell_card(id) } else { any_bus || card_limit(block, id) > 0 };
        *max_stack = 1;
    } else if menu == "ae2:level_emitter" && slot == 0 {
        *may_place = false;
    }
}

// ---- Sides

pub(crate) fn dir_of(d: Pos) -> Direction {
    match d {
        [0, -1, 0] => Direction::Down,
        [0, 1, 0] => Direction::Up,
        [0, 0, -1] => Direction::North,
        [0, 0, 1] => Direction::South,
        [-1, 0, 0] => Direction::West,
        _ => Direction::East,
    }
}

pub(crate) fn neg(d: Pos) -> Pos {
    [-d[0], -d[1], -d[2]]
}

fn facing(host: &dyn Host, level: LevelRef, pos: Pos) -> Pos {
    facing_dir(crate::bus::prop(host, level, pos, "facing").as_deref())
}

// ---- Ghost cells (a part's config: keys, and for the interface, amounts)

/// The config cells as saved: `key amount;key amount;...` (`ghosts`, as upstream; a key is `cells::key_to_string`).
pub(crate) fn ghosts(nbt: &Compound, n: usize) -> Vec<Option<(AeKey, i64)>> {
    let saved = match nbt.get(&java("ghosts")) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    let mut cells: Vec<Option<(AeKey, i64)>> = saved
        .split(';')
        .map(|c| {
            let (k, a) = c.rsplit_once(' ')?;
            Some((key_from_string(k)?, a.parse().ok()?))
        })
        .collect();
    cells.resize(n, None);
    cells.truncate(n);
    cells
}

pub(crate) fn set_ghosts(nbt: &mut Compound, cells: &[Option<(AeKey, i64)>]) {
    let text: Vec<String> = cells.iter().map(|c| c.as_ref().map_or(String::new(), |(k, n)| format!("{} {n}", key_to_string(k)))).collect();
    nbt.insert(java("ghosts"), Tag::String(java(&text.join(";"))));
}

/// How many config cells a part has, and how many are open (capacity cards).
pub(crate) fn config_cells(block: &str, fields: &Fields) -> (usize, usize) {
    if let Some(c) = bus_logic(block).and_then(|l| l.config_cells(cards(block, fields, "ae2:capacity_card"))) {
        return c;
    }
    match kind(block) {
        Some(Kind::Import | Kind::Export) => (9, [1, 5, 9][cards(block, fields, "ae2:capacity_card").min(2)]),
        Some(Kind::StorageBus) => (63, (18 + 9 * cards(block, fields, "ae2:capacity_card")).min(63)),
        Some(Kind::Interface) => {
            let n = crate::api::hosts::interface_slots(block);
            (n, n)
        }
        Some(Kind::LevelEmitter) => (1, 1),
        Some(Kind::Workbench) => (63, 63),
        _ => (0, 0),
    }
}

// ---- Filters

/// A bus's filter (AE2's config with its cards).
#[derive(Clone, Default)]
pub(crate) struct BusFilter {
    pub(crate) keys: Vec<AeKey>,
    pub(crate) fuzzy: bool,
    pub(crate) inverted: bool,
    pub(crate) mode: FuzzyMode,
    /// Settings.ACCESS: 0 both ways, 1 extract only, 2 insert only.
    pub(crate) access: i64,
    pub(crate) no_extract_filter: bool,
    pub(crate) report_all: bool,
    /// fixA: a Void Card (StorageBusPart: MEInventoryHandler.setVoidOverflow).
    pub(crate) void: bool,
    /// A specialized storage bus's rule, replacing `keys` (`BusLogic::storage_rule`).
    pub(crate) rule: Option<Arc<dyn KeyRule>>,
}

impl BusFilter {
    /// `MEInventoryHandler.isPreferredStorageFor`: a whitelist naming it.
    pub(crate) fn prefers(&self, what: &AeKey) -> bool {
        if let Some(rule) = &self.rule {
            return !self.inverted && !rule.is_empty() && crate::ext_cache::host_do(|h| rule.prefers(&*h, what)).unwrap_or(false);
        }
        !self.inverted && !self.keys.is_empty() && self.allows(what)
    }

    /// PreciseInventory.insert: the most of `key` a rule takes while the container holds `held`.
    pub(crate) fn insert_cap(&self, key: &AeKey, held: i64) -> i64 {
        self.rule.as_ref().map_or(i64::MAX, |r| r.insert_cap(key, held))
    }

    /// PreciseInventory.extract and getAvailableStacks: whether a rule lets `key` out and lists it while `held` is held.
    pub(crate) fn shows(&self, key: &AeKey, held: i64) -> bool {
        self.rule.as_ref().is_none_or(|r| r.shows(key, held))
    }

    pub(crate) fn allows(&self, key: &AeKey) -> bool {
        if let Some(rule) = &self.rule {
            // Its rule asks the host: outside a storage call (no host) no move happens.
            return rule.is_empty() || crate::ext_cache::host_do(|h| rule.allows(&*h, key)).unwrap_or(false) != self.inverted;
        }
        if self.keys.is_empty() {
            return true;
        }
        let hit = self.keys.iter().any(|k| k == key || (self.fuzzy && k.fuzzy_equals(key, self.mode)));
        hit != self.inverted
    }
}

fn fuzzy_mode(nbt: &Compound) -> FuzzyMode {
    FuzzyMode::VALUES[nbt_i64(nbt, "fuzzy").clamp(0, 4) as usize]
}

fn bus_filter(host: &dyn Host, block: &str, fields: &Fields) -> BusFilter {
    let (n, open) = config_cells(block, fields);
    let rule = if kind(block) == Some(Kind::StorageBus) { bus_logic(block).and_then(|l| l.storage_rule(host, &crate::api::hosts::part_view(block, fields))) } else { None };
    BusFilter {
        rule,
        keys: ghosts(&fields.nbt, n).into_iter().take(open).flatten().map(|(k, _)| k).collect(),
        fuzzy: cards(block, fields, "ae2:fuzzy_card") > 0,
        inverted: cards(block, fields, "ae2:inverter_card") > 0,
        mode: fuzzy_mode(&fields.nbt),
        access: nbt_i64(&fields.nbt, "access"),
        no_extract_filter: nbt_i64(&fields.nbt, "no_extract_filter") != 0,
        report_all: nbt_i64(&fields.nbt, "report_all") != 0,
        void: cards(block, fields, "ae2:void_card") > 0, // fixA
    }
}

// ---- Server state

#[derive(Default)]
pub(crate) struct PartState {
    /// Each import and export bus's tick rate and next tick (TickRates, TickTracker).
    rates: HashMap<(&'static str, Pos), (u64, u64)>,
    /// Which bus each `rates` (and `bursts`) entry is of (its block entity's `tick_token`): a bus placed where another
    /// stood starts at TickRates' first rate, as a new part's TickTracker does, not where the last one left off.
    rate_owners: HashMap<(&'static str, Pos), i64>,
    // ETA (agent eta): each import bus's runs in a row that took something (the run of them now, the last whole run
    // of them) and its target, for a job's time left (upstream's BUS_BURSTS; `import_buses`).
    bursts: HashMap<(&'static str, Pos), (u32, u32, Pos)>,
    /// Storage buses as their last tick saw them: filter and priority.
    storage_buses: HashMap<(&'static str, Pos), (BusFilter, i32)>,
    /// What a storage bus put in that its container didn't take after all: back into the network.
    leftovers: Vec<(&'static str, Pos, AeKey, i64)>,
    /// Redstone out of level emitters and redstone tunnel outputs, by level and position.
    signals: HashMap<(&'static str, Pos), i32>,
    /// Redstone into tunnel inputs (their strongest neighbour), and light at their fronts.
    signal_in: HashMap<(&'static str, Pos), i32>,
    light_in: HashMap<(&'static str, Pos), i32>,
    /// Blocks whose neighbours hear them again at the tick's end.
    updates: Vec<(&'static str, Pos)>,
    /// Tunnels' settings to write at their next tick (a memory card, an attunement): frequency, output.
    p2p_pending: HashMap<(&'static str, Pos), (i64, bool)>,
    /// Levels typed into emitters' screens, for their next tick.
    levels: HashMap<(&'static str, Pos), i64>,
    /// Settings typed into specialized parts' screens (`set <key>`), for their next tick: key and value.
    settings: HashMap<(&'static str, Pos), Vec<(String, String)>>,
    /// Each viewer's part screen as last sent.
    sent: HashMap<u128, u64>,
    /// Item stack limits by id (a storage bus fills an empty slot up to it).
    max_stacks: HashMap<String, i64>,
}

static STATE: Mutex<Option<PartState>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut PartState) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(PartState::default))
}

pub(crate) fn forget_all() {
    *BUS_CACHES.lock().unwrap_or_else(|e| e.into_inner()) = None; // fixA
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *SHADOWS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(crate) fn note_max_stack(host: &dyn Host, key: &AeKey) {
    if key.key_type() != KeyType::Items || with_state(|s| s.max_stacks.contains_key(key.id())) {
        return;
    }
    if let Some(stack) = stack_of(host, key, 1) {
        let most = i64::from(max_stack(host, &stack));
        with_state(|s| s.max_stacks.insert(key.id().to_owned(), most));
    }
}

pub(crate) fn max_stack_of(key: &AeKey) -> i64 {
    if key.key_type() == KeyType::Fluids {
        return i64::MAX;
    }
    with_state(|s| s.max_stacks.get(key.id()).copied()).unwrap_or(64)
}

fn net_tick(dim: &'static str) -> u64 {
    crate::net::with_net(dim, |n| n.tick)
}

// ---- Resources

pub(crate) fn item_resource(host: &dyn Host, key: &AeKey) -> Option<ItemResource> {
    stack_of(host, key, 1).map(|s| ItemResource::of(&s))
}

pub(crate) fn fluid_resource(host: &dyn Host, key: &AeKey) -> Option<FluidResource> {
    let k = host.fluid_key(key.id())?;
    Some(FluidResource::of(&FluidStack::new(k, 1000)))
}

pub(crate) fn fluid_id(host: &dyn Host, r: &FluidResource) -> Option<String> {
    match r.fluid() {
        FluidIdentity::Resolved(k) => k.id(host).map(str::to_owned),
        _ => None,
    }
}

// ---- The block entity's tick

/// A part's (or the workbench's) block entity tick, its fields out of the world.
pub(crate) fn tick(host: &mut dyn ServerHost, pos: Pos, block: &str, fields: &mut Fields) {
    let Some(k) = kind(block) else { return };
    let dim = host.dimension();
    let Some(level) = here(&*host) else { return };
    // Settings typed into the screen (`from_client`), before anything reads them.
    apply_settings(dim, pos, fields);
    let (_, online, active) = crate::net::device_state(dim, pos);
    match k {
        Kind::Import | Kind::Export | Kind::StorageBus => {
            bus_data(host, level, pos, block, fields);
            if k == Kind::StorageBus {
                let filter = bus_filter(&*host, block, fields);
                let priority = nbt_i64(&fields.nbt, "priority") as i32;
                with_state(|s| s.storage_buses.insert((dim, pos), (filter, priority)));
                // An active formation plane is no storage: its own tick (`planes`) takes the storage bus's place.
                let wait = if base_of(block) == "ae2:formation_plane" && bus_logic(block).is_some() {
                    crate::planes::active_plane_tick(host, pos, block, fields, active)
                } else {
                    // fixA: the cached container. `ticks`: asleep until its sweep's wait is over.
                    storage_bus_tick(host, level, dim, pos, active)
                };
                match wait {
                    Some(wait) => crate::ticks::request(crate::ticks::now() + u64::from(wait) + 1),
                    None => crate::ticks::request(crate::ticks::now() + crate::ticks::IDLE),
                }
            } else if active {
                io_bus(host, level, dim, pos, block, fields, k == Kind::Import);
                // `ticks`: asleep until its TickRates due tick (`io_bus` keeps it).
                let due = with_state(|s| s.rates.get(&(dim, pos)).map(|r| r.1));
                crate::ticks::request(due.unwrap_or(crate::ticks::now() + 1));
            } else {
                crate::ticks::request(crate::ticks::now() + crate::ticks::IDLE);
            }
        }
        Kind::Interface => {
            fields.data.resize(2, 0);
            fields.data[0] = i32::from(active);
            fields.data[1] = if cards(block, fields, "ae2:fuzzy_card") > 0 { nbt_i64(&fields.nbt, "fuzzy") as i32 } else { -1 };
            let now = net_tick(dim);
            if active && now % 5 == 0 {
                if multiplier(block) > 1 {
                    oversize_stock(host, pos, block, fields);
                } else {
                    interface_stock(host, pos, block, fields);
                    crate::iface_fluids::tick(host, pos, block, fields);
                }
            }
            // `ticks`: asleep until its next stocking tick (TickRates.Interface's fastest, as it ran before).
            crate::ticks::request(if active { now + 5 - now % 5 } else { now + crate::ticks::IDLE });
        }
        Kind::LevelEmitter | Kind::EnergyEmitter => emitter_tick(host, dim, pos, block, fields, active),
        Kind::P2p => p2p_tick(host, level, dim, pos, block, fields),
        Kind::Workbench => workbench_tick(host, fields),
    }
    let _ = online;
}

/// IOBusMenu's and StorageBusMenu's data (the screen's toolbar), and the redstone card's signal.
fn bus_data(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, block: &str, fields: &mut Fields) {
    let (_, open) = config_cells(block, fields);
    let rs_card = cards(block, fields, "ae2:redstone_card") > 0;
    let data = {
    let card = |c: &str| cards(block, fields, c) > 0;
    let n = |k: &str| nbt_i64(&fields.nbt, k) as i32;
    [
        open as i32,
        if card("ae2:redstone_card") { n("redstone") } else { -1 },
        n("schedule"),
        i32::from(card("ae2:inverter_card")),
        if card("ae2:crafting_card") { n("craft_only") } else { -1 },
        if card("ae2:fuzzy_card") { n("fuzzy") } else { -1 },
        // The formation plane's Settings.PLACE_BLOCK in the access slot (it has no access mode).
        if base_of(block) == "ae2:formation_plane" { n("drop_items") } else { n("access") },
        n("no_extract_filter"),
        n("report_all"),
    ]
    };
    if fields.data.len() != 9 || fields.data[..] != data[..] {
        fields.data = data.to_vec();
    }
    if rs_card {
        let on = level.has_neighbor_signal(&*host, real(pos));
        let was = nbt_i64(&fields.nbt, "rs") != 0;
        if on && !was {
            set_nbt_i64(&mut fields.nbt, "pulse", 1);
        }
        if on != was {
            set_nbt_i64(&mut fields.nbt, "rs", i64::from(on));
        }
    }
}

/// Whether the bus works this time (its redstone card's mode), using up a pulse.
fn bus_enabled(block: &str, fields: &mut Fields) -> bool {
    if cards(block, fields, "ae2:redstone_card") == 0 {
        return true;
    }
    let on = nbt_i64(&fields.nbt, "rs") != 0;
    match nbt_i64(&fields.nbt, "redstone") {
        1 => !on,
        2 => {
            let pulse = nbt_i64(&fields.nbt, "pulse") != 0;
            if pulse {
                set_nbt_i64(&mut fields.nbt, "pulse", 0);
            }
            pulse
        }
        _ => on,
    }
}

// ---- Import and export buses

/// ImportBusPart / ExportBusPart: items (and fluids, a bucket for each item a run may move) through the face the bus
/// touches, at TickRates' pace (5 to 40 ticks import, 5 to 60 export; 2 faster for each run that moved something, 1
/// slower for each that didn't), as many a run as its speed cards allow (1, 8, 32, 64, 96).
fn io_bus(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str, pos: Pos, block: &str, fields: &mut Fields, import: bool) {
    let now = net_tick(dim);
    let (fastest, slowest) = if import { (5u64, 40u64) } else { (5u64, 60u64) };
    let mut token = nbt_i64(&fields.nbt, "tick_token");
    if token == 0 {
        token = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as i64) & 0x7FFF_FFFF_FFFF_FFFF) | 1;
        set_nbt_i64(&mut fields.nbt, "tick_token", token);
    }
    with_state(|s| {
        if s.rate_owners.insert((dim, pos), token) != Some(token) {
            s.rates.remove(&(dim, pos));
            s.bursts.remove(&(dim, pos));
        }
    });
    let (rate, due) = with_state(|s| *s.rates.entry((dim, pos)).or_insert(((fastest + slowest) / 2, now)));
    if now < due {
        return;
    }
    let slower = (rate + 1).min(slowest);
    with_state(|s| s.rates.insert((dim, pos), (slower, now + slower)));
    if !bus_enabled(block, fields) {
        with_state(|s| s.rates.insert((dim, pos), (slowest, now + slowest)));
        return;
    }
    let f = facing(&*host, level, pos);
    let target = add(pos, f);
    let face = dir_of(neg(f));
    // AE2's own blocks are no containers to a bus, but the interface (and a tunnel, and its machines).
    let tb = crate::net::block_id(&*host, level, target);
    if tb.starts_with("ae2:") && kind(&tb) != Some(Kind::Interface) && !is_p2p(&tb) && !crate::autocraft::is_provider(&tb) && crate::net::is_device(&tb) && !matches!(crate::api::hosts::base_of(&tb), "ae2:inscriber" | "ae2:charger" | "ae2:molecular_assembler") {
        return;
    }
    let filter = bus_filter(&*host, block, fields);
    let per = crate::api::hosts::bus_per_run(block, [1i64, 8, 32, 64, 96][cards(block, fields, "ae2:speed_card").min(4)]);
    let scope = Scope::Grid(pos);
    let moved = if import {
        import_filtered(host, level, pos, target, face, &filter, per)
    } else {
        let turn = nbt_i64(&fields.nbt, "turn");
        set_nbt_i64(&mut fields.nbt, "turn", turn + 1);
        // The Crafting Card (`craft_cards`): what doesn't go out is asked for; "craft only" exports only what was made.
        let crafting = cards(block, fields, "ae2:crafting_card") > 0;
        let craft_only = crafting && nbt_i64(&fields.nbt, "craft_only") != 0;
        if !craft_only {
            crate::craft_cards::forget_credit(dim, pos);
        }
        let net = bus_logic(block).filter(|l| l.wants_network()).map_or_else(Vec::new, |_| storage::contents(host, scope, None));
        let logic_steps = bus_logic(block).and_then(|l| l.export_steps(&*host, &crate::api::hosts::part_view(block, fields), &net));
        let from_logic = logic_steps.is_some();
        let mut steps = logic_steps.unwrap_or_else(|| filter.keys.iter().cloned().map(ExportStep::Key).collect());
        if !steps.is_empty() {
            match nbt_i64(&fields.nbt, "schedule") {
                1 => {
                    let n = steps.len() as i64;
                    steps.rotate_left(turn.rem_euclid(n) as usize);
                }
                2 => {
                    let r = (now as usize).wrapping_mul(2_654_435_761) % steps.len();
                    steps.rotate_left(r);
                }
                _ => {}
            }
        }
        // ExportBusPart's fuzzy search is AE2's run only: a logic's steps name their keys.
        let run = ExportRun { level, dim, pos, target, face, mode: filter.mode, fuzzy: filter.fuzzy && !from_logic, crafting, craft_only };
        let mut moved = 0;
        for step in steps {
            if moved >= per {
                break;
            }
            moved += match step {
                ExportStep::Key(key) => export_key(host, &run, key, per - moved),
                ExportStep::Batch { key, batch, many } => export_batch(host, &run, &key, batch, many, per - moved),
                ExportStep::Stock { key, target } => export_stock(host, &run, &key, target, per - moved),
            };
        }
        moved + import_after_export(host, &run, block, fields, &filter, per)
    };
    if moved > 0 {
        let faster = rate.saturating_sub(2).max(fastest);
        with_state(|s| s.rates.insert((dim, pos), (faster, now + faster)));
    }
    // ETA (agent eta): how many runs in a row an import bus takes something (a machine making more than one stack a
    // craft keeps its bus at work for more than one run).
    if import {
        with_state(|s| {
            let b = s.bursts.entry((dim, pos)).or_insert((0, 0, target));
            let (run, last) = next_burst(b.0, b.1, moved > 0);
            *b = (run, last, target);
        });
    }
}

/// One export run's fixed parts: where it goes and how its keys are handled.
struct ExportRun {
    level: LevelRef,
    dim: &'static str,
    pos: Pos,
    target: Pos,
    face: Direction,
    mode: FuzzyMode,
    /// A Fuzzy Card on AE2's run.
    fuzzy: bool,
    crafting: bool,
    craft_only: bool,
}

/// What one operation of `key` moves: a bucket of a fluid (in mB), the key type's `amount_per_operation`, or one item.
fn export_unit(key: &AeKey) -> i64 {
    if key.key_type() == KeyType::Fluids {
        1000
    } else if key.key_type().index() >= 2 {
        key.key_type().amount_per_operation().max(1)
    } else {
        1
    }
}

/// Up to `want` of `key` out of the network into the container in front: how much went.
fn export_amount(host: &mut dyn ServerHost, run: &ExportRun, key: &AeKey, want: i64) -> i64 {
    let ExportRun { level, pos, target, face, .. } = *run;
    if key.key_type() == KeyType::Fluids {
        export_fluid_mb(host, level, pos, target, face, key, want)
    } else if key.key_type().index() >= 2 {
        export_registered(host, level, pos, target, face, key, want)
    } else {
        export_items(host, level, pos, target, face, key, want)
    }
}

/// AE2's move of one key (ExportBusPart.doBusWork) with up to `ops` operations left: the operations used.
fn export_key(host: &mut dyn ServerHost, run: &ExportRun, key: AeKey, ops: i64) -> i64 {
    let ExportRun { level, dim, pos, target, face, .. } = *run;
    let fluid = key.key_type() == KeyType::Fluids;
    let registered = key.key_type().index() >= 2;
    // ExportBusPart: with a Fuzzy Card, the first of what matches its config in the network.
    let key = if run.fuzzy && !fluid && !registered && !run.craft_only {
        storage::with_storage(host, Scope::Grid(pos), None, |st| st.contents().find_fuzzy(&key, run.mode)).unwrap_or_default().into_iter().find(|(_, n)| *n > 0).map_or(key, |(k, _)| k)
    } else {
        key
    };
    // A run moves `ops` items, or that many buckets of a fluid (in mB), or `amount_per_operation` for registered types.
    let unit = export_unit(&key);
    let want = ops * unit;
    let allowed = if run.craft_only { crate::craft_cards::credit(dim, pos, &key).min(want) } else { want };
    let went = if allowed <= 0 { 0 } else { export_amount(host, run, &key, allowed) };
    if run.craft_only {
        crate::craft_cards::spend(dim, pos, &key, went);
    }
    if went == 0 && run.crafting {
        crate::craft_cards::export_bus(host, level, pos, target, face, &key, want, run.craft_only);
    }
    (went + unit - 1) / unit
}

/// How much a batch step moves: whole multiples of `batch` only, one batch or with `many` all that `limit` (what the run,
/// the credit and the network may give), `room` (what the target takes) allow.
fn batch_amount(batch: i64, many: bool, limit: i64, room: i64) -> i64 {
    if batch <= 0 {
        return 0;
    }
    let fits = limit.min(room) / batch * batch;
    if many { fits } else { fits.min(batch) }
}

/// PartPreciseExportBus: a step that moves whole batches of `key`, with up to `ops` operations left: the operations used.
fn export_batch(host: &mut dyn ServerHost, run: &ExportRun, key: &AeKey, batch: i64, many: bool, ops: i64) -> i64 {
    let ExportRun { level, dim, pos, target, face, .. } = *run;
    let unit = export_unit(key);
    let mut limit = ops * unit;
    if run.craft_only {
        limit = limit.min(crate::craft_cards::credit(dim, pos, key));
    }
    let scope = Scope::Grid(pos);
    // What the network gives and the target takes, simulated first so only whole batches move.
    let have = if limit >= batch.max(1) { storage::simulate(host, scope, None, key, limit, false) } else { 0 };
    let room = if have >= batch.max(1) { export_room(host, level, target, face, key, have) } else { 0 };
    let n = batch_amount(batch, many, have, room);
    let went = if n > 0 { export_amount(host, run, key, n) } else { 0 };
    if run.craft_only {
        crate::craft_cards::spend(dim, pos, key, went);
    }
    if went < batch && limit >= batch && run.crafting {
        crate::craft_cards::export_bus(host, level, pos, target, face, key, batch, run.craft_only);
    }
    if went > 0 { (went / unit).max(1) } else { 0 }
}

/// What a stock step moves: the deficit under `goal` while `held` is in the container, within `ops` operations of `unit`.
fn stock_want(goal: i64, held: i64, ops: i64, unit: i64) -> i64 {
    (goal - held).max(0).min(ops.saturating_mul(unit))
}

/// What an excess step takes: the part of `held` above `keep`, within `ops` operations of `unit`.
fn excess_want(held: i64, keep: i64, ops: i64, unit: i64) -> i64 {
    (held - keep.max(0)).max(0).min(ops.saturating_mul(unit))
}

/// How much of `key` the container in front holds (items, fluids and registered key types read as their own).
fn target_stock(host: &mut dyn ServerHost, level: LevelRef, target: Pos, face: Direction, key: &AeKey) -> i64 {
    if key.key_type() == KeyType::Fluids {
        let Some(h) = level.capability(host, &FLUIDS, target, Some(face)) else { return 0 };
        let mut held = 0;
        for i in 0..h.size(host) {
            let Some(res) = h.resource(host, i) else { continue };
            if fluid_id(&*host, &res).as_deref() == Some(key.id()) {
                held += i64::from(h.amount(host, i));
            }
        }
        held
    } else if key.key_type().index() >= 2 {
        crate::api::keys::list_at(host, level, target, face).into_iter().filter(|(k, _)| k == key).map(|(_, n)| n).sum()
    } else {
        let Some(h) = level.capability(host, &ITEMS, target, Some(face)) else { return 0 };
        let mut held = 0;
        for i in 0..h.size(host) {
            let Some(res) = h.resource(host, i) else { continue };
            if key_of(&*host, res.as_stack()) == *key {
                held += i64::from(h.amount(host, i));
            }
        }
        held
    }
}

/// StockExportBusPart: moves `key` up to `goal` of it in the container in front (with a Crafting Card and nothing moved,
/// asks for the deficit the container takes), within `ops` operations: the operations used.
fn export_stock(host: &mut dyn ServerHost, run: &ExportRun, key: &AeKey, goal: i64, ops: i64) -> i64 {
    let ExportRun { level, dim, pos, target, face, .. } = *run;
    let unit = export_unit(key);
    let want = stock_want(goal, target_stock(host, level, target, face, key), ops, unit);
    if want <= 0 {
        return 0;
    }
    let allowed = if run.craft_only { crate::craft_cards::credit(dim, pos, key).min(want) } else { want };
    let went = if allowed <= 0 { 0 } else { export_amount(host, run, key, allowed) };
    if run.craft_only {
        crate::craft_cards::spend(dim, pos, key, went);
    }
    if went == 0 && run.crafting {
        let ask = want.min(export_room(host, level, target, face, key, want));
        crate::craft_cards::export_bus(host, level, pos, target, face, key, ask, run.craft_only);
    }
    (went + unit - 1) / unit
}

/// How much of `key` the container in front takes (up to `want`), nothing moved.
fn export_room(host: &mut dyn ServerHost, level: LevelRef, target: Pos, face: Direction, key: &AeKey, want: i64) -> i64 {
    if key.key_type() == KeyType::Fluids {
        let (Some(h), Some(res)) = (level.capability(host, &FLUIDS, target, Some(face)), fluid_resource(&*host, key)) else { return 0 };
        i64::from(fits(host, &h, &res, want.min(i64::from(u32::MAX)) as u32))
    } else if key.key_type().index() >= 2 {
        crate::api::keys::insert_at(host, level, target, face, key, want, Actionable::Simulate)
    } else {
        let (Some(h), Some(res)) = (level.capability(host, &ITEMS, target, Some(face)), item_resource(&*host, key)) else { return 0 };
        i64::from(fits(host, &h, &res, want.min(i64::from(u32::MAX)) as u32))
    }
}

/// ETA (agent eta): an import bus's (run now, last whole run) after a run that did or didn't take something.
pub(crate) fn next_burst(now: u32, last: u32, worked: bool) -> (u32, u32) {
    if worked {
        (now.saturating_add(1), last)
    } else if now > 0 {
        (0, now)
    } else {
        (now, last)
    }
}

/// ETA (agent eta): the import buses of `dim` as their last run left them: (bus, target, interval, ticks to the next run
/// (below 0: due), run now, last whole run). The positions of buses since removed may linger; check they're on the grid.
pub(crate) fn import_buses(dim: &'static str) -> Vec<(Pos, Pos, u64, i64, u32, u32)> {
    let now = net_tick(dim) as i64;
    with_state(|s| {
        s.bursts
            .iter()
            .filter(|((d, _), _)| *d == dim)
            .map(|((_, bus), (run, last, target))| {
                let (rate, due) = s.rates.get(&(dim, *bus)).copied().unwrap_or((22, now as u64));
                (*bus, *target, rate, due as i64 - now, *run, *last)
            })
            .collect()
    })
}

/// AE2's import of what `filter` lets through (ImportBusPart.doBusWork), `per` operations of each kind: the operations used.
fn import_filtered(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, target: Pos, face: Direction, filter: &BusFilter, per: i64) -> i64 {
    import_items(host, level, pos, target, face, filter, per, i64::MAX)
        + import_fluids(host, level, pos, target, face, filter, per, i64::MAX)
        + import_registered(host, level, pos, target, face, filter, per, i64::MAX)
}

/// The import pass of a logic's `import_steps` after the export run: the operations used. `Excess` steps share the run's
/// `per` operations; a `Filter` step runs only while `spent < per`, uses the inverted bus filter (so it imports
/// everything not exported, or everything when the filter is empty), and has `per` operations of its own.
fn import_after_export(host: &mut dyn ServerHost, run: &ExportRun, block: &str, fields: &Fields, filter: &BusFilter, per: i64) -> i64 {
    let Some(steps) = bus_logic(block).and_then(|l| l.import_steps(&*host, &crate::api::hosts::part_view(block, fields))) else { return 0 };
    let ExportRun { level, pos, target, face, .. } = *run;
    let (mut moved, mut spent) = (0, 0);
    for step in steps {
        moved += match step {
            ImportStep::Filter => {
                if spent >= per {
                    continue;
                }
                let excluded = BusFilter { inverted: !filter.inverted, ..filter.clone() };
                import_filtered(host, level, pos, target, face, &excluded, per)
            }
            ImportStep::Excess { key, keep } => {
                let unit = export_unit(&key);
                let cap = excess_want(target_stock(host, level, target, face, &key), keep, per - spent, unit);
                if cap <= 0 {
                    continue;
                }
                let one = BusFilter { keys: vec![key.clone()], fuzzy: filter.fuzzy, mode: filter.mode, ..BusFilter::default() };
                let used = if key.key_type() == KeyType::Fluids {
                    import_fluids(host, level, pos, target, face, &one, per - spent, cap)
                } else if key.key_type().index() >= 2 {
                    import_registered(host, level, pos, target, face, &one, per - spent, cap)
                } else {
                    import_items(host, level, pos, target, face, &one, per - spent, cap)
                };
                spent += used;
                used
            }
        };
    }
    moved
}

/// Items out of the container in front into the network, at most `cap` of them: how many.
#[allow(clippy::too_many_arguments)]
fn import_items(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, target: Pos, face: Direction, filter: &BusFilter, per: i64, cap: i64) -> i64 {
    let per = per.min(cap);
    let Some(h) = level.capability(host, &ITEMS, target, Some(face)) else {
        debug(&format!("import {pos:?}: no ITEMS at {target:?} {face:?}"));
        return 0;
    };
    let scope = Scope::Grid(pos);
    let mut moved = 0;
    debug(&format!("import {pos:?}: {} slots at {target:?}", h.size(host)));
    for i in 0..h.size(host) {
        if moved >= per {
            break;
        }
        let Some(res) = h.resource(host, i) else { continue };
        let have = i64::from(h.amount(host, i));
        if have == 0 {
            continue;
        }
        let key = key_of(&*host, res.as_stack());
        if !filter.allows(&key) {
            continue;
        }
        let want = (per - moved).min(have);
        let room = storage::power_allows(host.dimension(), pos, &key, storage::simulate(host, scope, None, &key, want, true));
        if room <= 0 {
            continue;
        }
        let got = host.transaction(|host, tx| Ok::<u32, ()>(h.extract_at(host, tx, i, &res, room as u32).unwrap_or(0))).unwrap_or(0);
        debug(&format!("  slot {i}: {} x{have}, room {room}, got {got}", key.id()));
        if got == 0 {
            continue;
        }
        let stored = storage::insert(host, scope, None, &key, i64::from(got));
        if stored < i64::from(got) {
            let back = got - stored.max(0) as u32;
            let put = host.transaction(|host, tx| Ok::<u32, ()>(h.insert_at(host, tx, i, &res, back).unwrap_or(0))).unwrap_or(0);
            // What the container no longer takes back waits at the bus to go into the network: never lost.
            crate::planes::hold(host.dimension(), pos, key.clone(), i64::from(back.saturating_sub(put)));
        }
        moved += stored;
    }
    moved
}

/// Fluids out of the tanks in front, at most `cap` mB: a bucket for each item a run may move. In items moved (a bucket each).
#[allow(clippy::too_many_arguments)]
fn import_fluids(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, target: Pos, face: Direction, filter: &BusFilter, per: i64, cap: i64) -> i64 {
    let Some(h) = level.capability(host, &FLUIDS, target, Some(face)) else { return 0 };
    let scope = Scope::Grid(pos);
    let mut moved_mb = 0i64;
    let most = (per * 1000).min(cap);
    for i in 0..h.size(host) {
        if moved_mb >= most {
            break;
        }
        let Some(res) = h.resource(host, i) else { continue };
        let have = i64::from(h.amount(host, i));
        let Some(id) = fluid_id(&*host, &res) else { continue };
        if have == 0 {
            continue;
        }
        let key = AeKey::fluid(&id, "");
        if !filter.allows(&key) {
            continue;
        }
        let want = (most - moved_mb).min(have);
        let room = storage::power_allows(host.dimension(), pos, &key, storage::simulate(host, scope, None, &key, want, true));
        if room <= 0 {
            continue;
        }
        let got = host.transaction(|host, tx| Ok::<u32, ()>(h.extract_at(host, tx, i, &res, room as u32).unwrap_or(0))).unwrap_or(0);
        debug(&format!("  slot {i}: {} x{have}, room {room}, got {got}", key.id()));
        if got == 0 {
            continue;
        }
        let stored = storage::insert(host, scope, None, &key, i64::from(got));
        if stored < i64::from(got) {
            let back = got - stored.max(0) as u32;
            let put = host.transaction(|host, tx| Ok::<u32, ()>(h.insert_at(host, tx, i, &res, back).unwrap_or(0))).unwrap_or(0);
            // What the container no longer takes back waits at the bus to go into the network: never lost.
            crate::planes::hold(host.dimension(), pos, key.clone(), i64::from(back.saturating_sub(put)));
        }
        moved_mb += stored;
    }
    (moved_mb + 999) / 1000
}

#[allow(clippy::too_many_arguments)]
fn import_registered(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, target: Pos, face: Direction, filter: &BusFilter, per: i64, cap: i64) -> i64 {
    let scope = Scope::Grid(pos);
    let (mut moved, mut taken) = (0i64, 0i64);
    for (key, held) in crate::api::keys::list_at(host, level, target, face) {
        if moved >= per || taken >= cap {
            break;
        }
        if held <= 0 || !filter.allows(&key) {
            continue;
        }
        let unit = key.key_type().amount_per_operation().max(1);
        let want = ((per - moved) * unit).min(held).min(cap - taken);
        let avail = crate::api::keys::extract_at(host, level, target, face, &key, want, Actionable::Simulate);
        if avail <= 0 {
            continue;
        }
        let room = storage::power_allows(host.dimension(), pos, &key, storage::simulate(host, scope, None, &key, avail, true));
        if room <= 0 {
            continue;
        }
        let got = crate::api::keys::extract_at(host, level, target, face, &key, room, Actionable::Modulate);
        if got <= 0 {
            continue;
        }
        let stored = storage::insert(host, scope, None, &key, got);
        if stored < got {
            let back = got - stored.max(0);
            let put = crate::api::keys::insert_at(host, level, target, face, &key, back, Actionable::Modulate);
            crate::planes::hold(host.dimension(), pos, key, back.saturating_sub(put));
        }
        moved += (stored + unit - 1) / unit;
        taken += stored;
    }
    moved
}

/// How much of `res` the handler takes: an insert in a transaction that is then undone.
fn fits<R>(host: &mut dyn ServerHost, h: &Capability<dyn ResourceHandler<R>>, res: &R, amount: u32) -> u32 {
    host.transaction(|host, tx| Err::<(), u32>(h.insert(host, tx, res, amount).unwrap_or(0))).err().and_then(crate::aborted).unwrap_or(0)
}

fn export_items(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, target: Pos, face: Direction, key: &AeKey, want: i64) -> i64 {
    let Some(h) = level.capability(host, &ITEMS, target, Some(face)) else { return 0 };
    let Some(res) = item_resource(&*host, key) else { return 0 };
    let scope = Scope::Grid(pos);
    let have = storage::simulate(host, scope, None, key, want, false);
    if have <= 0 {
        return 0;
    }
    let room = i64::from(fits(host, &h, &res, have as u32)).min(have);
    if room <= 0 {
        return 0;
    }
    let got = storage::extract(host, scope, None, key, room);
    if got <= 0 {
        return 0;
    }
    let went = host.transaction(|host, tx| h.insert(host, tx, &res, got as u32).map_err(|_| ())).unwrap_or(0);
    if i64::from(went) < got {
        // Back into the network; what it answers as not stored (a formation plane that refunds) waits at the bus.
        let left = got - i64::from(went);
        let back = storage::insert(host, scope, None, key, left).clamp(0, left);
        crate::planes::hold(host.dimension(), pos, key.clone(), left - back);
    }
    i64::from(went)
}

/// Up to `want_mb` of a fluid out of the network into what the bus faces: the millibuckets that went.
fn export_fluid_mb(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, target: Pos, face: Direction, key: &AeKey, want_mb: i64) -> i64 {
    let Some(h) = level.capability(host, &FLUIDS, target, Some(face)) else { return 0 };
    let Some(res) = fluid_resource(&*host, key) else { return 0 };
    let scope = Scope::Grid(pos);
    let have = storage::simulate(host, scope, None, key, want_mb, false);
    if have <= 0 {
        return 0;
    }
    let room = i64::from(fits(host, &h, &res, have.min(i64::from(u32::MAX)) as u32)).min(have);
    if room <= 0 {
        return 0;
    }
    let got = storage::extract(host, scope, None, key, room);
    if got <= 0 {
        return 0;
    }
    let went = host.transaction(|host, tx| h.insert(host, tx, &res, got as u32).map_err(|_| ())).unwrap_or(0);
    if i64::from(went) < got {
        let left = got - i64::from(went);
        let back = storage::insert(host, scope, None, key, left).clamp(0, left);
        crate::planes::hold(host.dimension(), pos, key.clone(), left - back);
    }
    i64::from(went)
}

fn export_registered(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, target: Pos, face: Direction, key: &AeKey, want: i64) -> i64 {
    let scope = Scope::Grid(pos);
    let have = storage::simulate(host, scope, None, key, want, false);
    if have <= 0 {
        return 0;
    }
    let room = crate::api::keys::insert_at(host, level, target, face, key, have, Actionable::Simulate).min(have);
    if room <= 0 {
        return 0;
    }
    let got = storage::extract(host, scope, None, key, room);
    if got <= 0 {
        return 0;
    }
    let went = crate::api::keys::insert_at(host, level, target, face, key, got, Actionable::Modulate);
    if went < got {
        let left = got - went.max(0);
        let back = storage::insert(host, scope, None, key, left).clamp(0, left);
        crate::planes::hold(host.dimension(), pos, key.clone(), left - back);
    }
    went
}

// ---- The storage bus (fixA: a cached view of its container, `ext_cache`; or an ME interface's network)

/// A storage bus's cached container: its items and tanks as last seen, and the block entity they were read from.
#[derive(Default)]
pub(crate) struct BusCache {
    target: Option<(Pos, Option<BlockEntityRef>)>,
    items: crate::ext_cache::SlotCache<ItemResource>,
    fluids: crate::ext_cache::SlotCache<FluidResource>,
}

static BUS_CACHES: Mutex<Option<HashMap<(&'static str, Pos), BusCache>>> = Mutex::new(None);

fn with_caches<R>(f: impl FnOnce(&mut HashMap<(&'static str, Pos), BusCache>) -> R) -> R {
    let mut g = BUS_CACHES.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// One transaction's (or a sweep's) view of an item handler (`ext_cache::Slots`).
struct LiveItems<'a> {
    h: &'a Capability<dyn ResourceHandler<ItemResource>>,
    host: &'a mut dyn ServerHost,
    tx: Option<&'a TransactionContext>,
}

impl crate::ext_cache::Slots<ItemResource> for LiveItems<'_> {
    fn size(&mut self) -> usize {
        self.h.size(self.host)
    }
    fn amount(&mut self, i: usize) -> i64 {
        i64::from(self.h.amount(self.host, i))
    }
    fn resource(&mut self, i: usize) -> Option<ItemResource> {
        self.h.resource(self.host, i)
    }
    fn capacity(&mut self, i: usize, r: &ItemResource) -> i64 {
        i64::from(self.h.capacity(self.host, i, Some(r)))
    }
    fn empty_capacity(&mut self, _i: usize) -> i64 {
        0
    }
    fn insert(&mut self, i: usize, r: &ItemResource, n: i64) -> i64 {
        let Some(tx) = self.tx else { return 0 };
        i64::from(self.h.insert_at(self.host, tx, i, r, n.clamp(0, i64::from(u32::MAX)) as u32).unwrap_or(0))
    }
    fn extract(&mut self, i: usize, r: &ItemResource, n: i64) -> i64 {
        let Some(tx) = self.tx else { return 0 };
        i64::from(self.h.extract_at(self.host, tx, i, r, n.clamp(0, i64::from(u32::MAX)) as u32).unwrap_or(0))
    }
    fn can_extract(&mut self, i: usize, r: &ItemResource, n: i64) -> bool {
        // fixG: StorageAdapter's probe for EXTRACTABLE_ONLY: 1, then the whole amount, in a transaction always aborted.
        let h = self.h;
        let n = n.clamp(1, i64::from(u32::MAX)) as u32;
        self.host.transaction(|host, tx| Err::<(), bool>(h.extract_at(host, tx, i, r, 1).unwrap_or(0) > 0 || h.extract_at(host, tx, i, r, n).unwrap_or(0) > 0)).err().and_then(crate::aborted).unwrap_or(false)
    }
    fn key_of(&mut self, r: &ItemResource) -> AeKey {
        key_of(&*self.host, r.as_stack())
    }
    fn resource_of(&mut self, key: &AeKey) -> Option<ItemResource> {
        item_resource(&*self.host, key)
    }
}

/// The same for a fluid handler (amounts in millibuckets, as the bus always counted them).
struct LiveFluids<'a> {
    h: &'a Capability<dyn ResourceHandler<FluidResource>>,
    host: &'a mut dyn ServerHost,
    tx: Option<&'a TransactionContext>,
}

impl crate::ext_cache::Slots<FluidResource> for LiveFluids<'_> {
    fn size(&mut self) -> usize {
        self.h.size(self.host)
    }
    fn amount(&mut self, i: usize) -> i64 {
        i64::from(self.h.amount(self.host, i))
    }
    fn resource(&mut self, i: usize) -> Option<FluidResource> {
        self.h.resource(self.host, i)
    }
    fn capacity(&mut self, i: usize, r: &FluidResource) -> i64 {
        i64::from(self.h.capacity(self.host, i, Some(r)))
    }
    fn empty_capacity(&mut self, i: usize) -> i64 {
        let probe = self.host.fluid_key("minecraft:water").map(|k| FluidResource::of(&FluidStack::new(k, 1000)));
        probe.map_or(0, |p| i64::from(self.h.capacity(self.host, i, Some(&p))))
    }
    fn insert(&mut self, i: usize, r: &FluidResource, n: i64) -> i64 {
        let Some(tx) = self.tx else { return 0 };
        i64::from(self.h.insert_at(self.host, tx, i, r, n.clamp(0, i64::from(u32::MAX)) as u32).unwrap_or(0))
    }
    fn extract(&mut self, i: usize, r: &FluidResource, n: i64) -> i64 {
        let Some(tx) = self.tx else { return 0 };
        i64::from(self.h.extract_at(self.host, tx, i, r, n.clamp(0, i64::from(u32::MAX)) as u32).unwrap_or(0))
    }
    fn can_extract(&mut self, i: usize, r: &FluidResource, n: i64) -> bool {
        // fixG: as for items (1 mB, then the whole amount; aborted).
        let h = self.h;
        let n = n.clamp(1, i64::from(u32::MAX)) as u32;
        self.host.transaction(|host, tx| Err::<(), bool>(h.extract_at(host, tx, i, r, 1).unwrap_or(0) > 0 || h.extract_at(host, tx, i, r, n).unwrap_or(0) > 0)).err().and_then(crate::aborted).unwrap_or(false)
    }
    fn key_of(&mut self, r: &FluidResource) -> AeKey {
        AeKey::fluid(&fluid_id(&*self.host, r).unwrap_or_default(), "")
    }
    fn resource_of(&mut self, key: &AeKey) -> Option<FluidResource> {
        fluid_resource(&*self.host, key)
    }
}

/// What is in front of the bus at `bus` (a part's cell's neighbour), and the face it is reached through.
fn bus_target(host: &dyn Host, level: LevelRef, bus: Pos) -> (Pos, Direction, Pos) {
    let f = facing(host, level, bus);
    (add(real(bus), f), dir_of(neg(f)), f)
}

/// An ME interface the bus faces (the block, or the part on the facing side of a cable bus there), as a network node;
/// with whether it has config (InterfaceLogic.hasConfig: then only its slots are seen).
fn facing_interface(host: &dyn Host, level: LevelRef, target: Pos, f: Pos) -> Option<(Pos, bool)> {
    let tb = crate::net::block_id(host, level, target);
    let node = if kind(&tb) == Some(Kind::Interface) {
        target
    } else if crate::bus::is_cell_block(&level.block(host, target).and_then(|b| b.id(host).map(str::to_owned)).unwrap_or_default()) {
        let side = SIDES.iter().position(|d| *d == neg(f))?;
        let p = hosted(target, side);
        let pb = crate::net::block_id(host, level, p);
        (kind(&pb) == Some(Kind::Interface)).then_some(p)?
    } else {
        return None;
    };
    let slots = crate::api::hosts::interface_slots(&crate::net::block_id(host, level, node));
    let configured = crate::bus::nbt_at(host, level, node).is_some_and(|n| ghosts(&n, slots).iter().any(Option::is_some));
    Some((node, configured))
}

/// The storage bus's tick (StorageBusPart.tickingRequest): a step of the sweep over its container, at its pace; a
/// change from outside lists the terminals again.
/// The bus's sweep step; the ticks until its next (`None`: no container to sweep, or not active).
fn storage_bus_tick(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str, pos: Pos, active: bool) -> Option<u32> {
    if !active {
        return None;
    }
    let (target, face, f) = bus_target(&*host, level, pos);
    if facing_interface(&*host, level, target, f).is_some_and(|(_, configured)| !configured) {
        with_caches(|c| c.remove(&(dim, pos)));
        return None;
    }
    let mut cache = with_caches(|c| c.remove(&(dim, pos))).unwrap_or_default();
    // `ticks`: the ticks it slept count down its sweeps' wait, as one call a tick did.
    let slept = crate::ticks::elapsed().saturating_sub(1).min(u64::from(u32::MAX)) as u32;
    cache.items.slept(slept);
    cache.fluids.slept(slept);
    let be = host.block_entity(level, target);
    if cache.target != Some((target, be)) {
        cache = BusCache { target: Some((target, be)), ..BusCache::default() };
    }
    let mut changed = false;
    let mut found = false;
    match level.capability(host, &ITEMS, target, Some(face)) {
        Some(h) => {
            found = true;
            changed |= cache.items.tick(&mut LiveItems { h: &h, host, tx: None });
        }
        None if cache.items.len() > 0 => {
            cache.items = Default::default();
            changed = true;
        }
        None => {}
    }
    match level.capability(host, &FLUIDS, target, Some(face)) {
        Some(h) => {
            found = true;
            changed |= cache.fluids.tick(&mut LiveFluids { h: &h, host, tx: None });
        }
        None if cache.fluids.len() > 0 => {
            cache.fluids = Default::default();
            changed = true;
        }
        None => {}
    }
    if changed {
        storage::bump_generation(dim);
    }
    // Nothing to sweep (no container in front): idle until one is placed (a neighbour change wakes it).
    let wait = found.then(|| cache.items.wait().min(cache.fluids.wait()));
    with_caches(|c| c.insert((dim, pos), cache));
    wait
}

/// A storage bus's container as mounted for one storage call: the cache (taken out of the bus's keeping) and the
/// handlers, moved through live (`ext_cache::host_do`).
pub(crate) struct ExtStore {
    dim: &'static str,
    bus: Pos,
    filter: BusFilter,
    /// Where its handlers are found (looked up for each live move: a handler can't be kept in the store).
    level: LevelRef,
    target: Pos,
    face: Direction,
    cache: BusCache,
    changed_outside: bool,
}

impl ExtStore {
    fn is_fluid(key: &AeKey) -> bool {
        key.key_type() == KeyType::Fluids
    }

    /// What the container holds of `key` as last cached.
    fn held(&self, key: &AeKey) -> i64 {
        if Self::is_fluid(key) { self.cache.fluids.total(key) } else { self.cache.items.total(key) }
    }
}

impl crate::grid::MeStorage for ExtStore {
    fn insert(&mut self, what: &AeKey, amount: i64, mode: Actionable) -> i64 {
        if amount <= 0 || self.filter.access == 1 || !self.filter.allows(what) {
            return 0;
        }
        // A rule's insert cap (PreciseInventory.insert); a Void Card still takes what is over it.
        let take = amount.min(self.filter.insert_cap(what, self.held(what)));
        let most = max_stack_of(what);
        let went = if take <= 0 {
            0
        } else if mode == Actionable::Simulate {
            if Self::is_fluid(what) { self.cache.fluids.insert(None, what, take, most) } else { self.cache.items.insert(None, what, take, most) }
        } else if Self::is_fluid(what) {
            let (level, target, face, cache) = (self.level, self.target, self.face, &mut self.cache.fluids);
            crate::ext_cache::host_do(|host| {
                let Some(h) = level.capability(host, &FLUIDS, target, Some(face)) else { return 0 };
                host.transaction(|host, tx| Ok::<i64, ()>(cache.insert(Some(&mut LiveFluids { h: &h, host, tx: Some(tx) }), what, take, most))).unwrap_or(0)
            })
            .unwrap_or(0)
        } else {
            let (level, target, face, cache) = (self.level, self.target, self.face, &mut self.cache.items);
            crate::ext_cache::host_do(|host| {
                let Some(h) = level.capability(host, &ITEMS, target, Some(face)) else { return 0 };
                host.transaction(|host, tx| Ok::<i64, ()>(cache.insert(Some(&mut LiveItems { h: &h, host, tx: Some(tx) }), what, take, most))).unwrap_or(0)
            })
            .unwrap_or(0)
        };
        // A Void Card takes what doesn't fit (MEInventoryHandler.voidOverflow).
        if self.filter.void { amount } else { went }
    }

    fn extract(&mut self, what: &AeKey, amount: i64, mode: Actionable) -> i64 {
        if amount <= 0 || self.filter.access == 2 || !(self.filter.no_extract_filter || self.filter.allows(what)) {
            return 0;
        }
        if !self.filter.shows(what, self.held(what)) {
            return 0;
        }
        if mode == Actionable::Simulate {
            return if Self::is_fluid(what) { self.cache.fluids.extract(None, what, amount) } else { self.cache.items.extract(None, what, amount) };
        }
        let (level, target, face) = (self.level, self.target, self.face);
        if Self::is_fluid(what) {
            let cache = &mut self.cache.fluids;
            crate::ext_cache::host_do(|host| {
                let Some(h) = level.capability(host, &FLUIDS, target, Some(face)) else { return 0 };
                host.transaction(|host, tx| Ok::<i64, ()>(cache.extract(Some(&mut LiveFluids { h: &h, host, tx: Some(tx) }), what, amount))).unwrap_or(0)
            })
            .unwrap_or(0)
        } else {
            let cache = &mut self.cache.items;
            crate::ext_cache::host_do(|host| {
                let Some(h) = level.capability(host, &ITEMS, target, Some(face)) else { return 0 };
                host.transaction(|host, tx| Ok::<i64, ()>(cache.extract(Some(&mut LiveItems { h: &h, host, tx: Some(tx) }), what, amount))).unwrap_or(0)
            })
            .unwrap_or(0)
        }
    }

    fn available_stacks(&self, out: &mut KeyCounter) {
        // fixG: STORAGE_FILTER as AE2 has it. Extractable only (`!report_all`): the container's adapter lists only what
        // its probe could extract (StorageAdapter.extractableOnly, the slots' cached probes); with Filter On Extract
        // too, MEInventoryHandler lists nothing through an insert-only bus and only the filter's keys otherwise.
        let f = &self.filter;
        let ext_only = !f.report_all;
        let filter_listed = ext_only && !f.no_extract_filter;
        if filter_listed && f.access == 2 {
            return;
        }
        let listed = |k: &AeKey, held: i64| (!filter_listed || f.allows(k)) && f.shows(k, held);
        self.cache.items.available(out, ext_only, |k| listed(k, self.cache.items.total(k)));
        self.cache.fluids.available(out, ext_only, |k| listed(k, self.cache.fluids.total(k)));
    }

    fn is_preferred_for(&self, what: &AeKey) -> bool {
        self.filter.prefers(what) || self.cache.items.holds(what) || self.cache.fluids.holds(what)
    }

    fn as_any(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// A storage bus's or formation plane's filter and priority, as its last tick saw them.
pub(crate) fn filter_of(dim: &'static str, pos: Pos) -> Option<(BusFilter, i32)> {
    with_state(|s| s.storage_buses.get(&(dim, pos)).cloned())
}

/// What a storage bus mounts: its container (cached), or an unconfigured interface's network (by level and node).
pub(crate) enum ExtOpen {
    Store(ExtStore),
    Interface { filter: BusFilter, dim: &'static str, iface: Pos },
}

/// The grid's storage buses (in every level it reaches), for `storage::open`: priority and what each mounts.
pub(crate) fn open_externals(host: &mut dyn ServerHost, devices: &[(&'static str, Pos, String)]) -> Vec<(i32, ExtOpen)> {
    let mut out = Vec::new();
    for (dim, bus, block) in devices {
        if base_of(block) != "ae2:storage_bus" {
            continue;
        }
        let (dim, bus) = (*dim, *bus);
        let (_, _, active) = crate::net::device_state(dim, bus);
        if !active {
            continue;
        }
        let Some(level) = host.level(dim) else { continue };
        let Some((filter, priority)) = with_state(|s| s.storage_buses.get(&(dim, bus)).cloned()) else { continue };
        let (target, face, f) = bus_target(&*host, level, bus);
        let tb = crate::net::block_id(&*host, level, target);
        let iface = facing_interface(&*host, level, target, f);
        if iface.is_none() && tb.starts_with("ae2:") && !is_p2p(&tb) {
            continue;
        }
        if let Some((node, configured)) = iface {
            // polish: StorageBusPart's RECURSIVE advancement, on an interface.
            crate::advancements::due(dim, bus, crate::advancements::RECURSIVE);
            if !configured {
                // InterfaceLogic.getInventory without config: the interface's whole network.
                out.push((priority, ExtOpen::Interface { filter, dim, iface: node }));
                continue;
            }
        }
        // The cache the bus's ticks keep (taken while mounted; a bus that hasn't ticked yet starts empty).
        let Some(mut cache) = with_caches(|c| c.remove(&(dim, bus))) else { continue };
        let changed_outside = cache.items.take_changed() | cache.fluids.take_changed();
        out.push((priority, ExtOpen::Store(ExtStore { dim, bus, filter, level, target, face, cache, changed_outside })));
    }
    out
}

/// A storage bus's container unmounted: its cache back in the bus's keeping. Whether it changed from outside since
/// last mounted (terminals list again); the network's own moves were made live and listed by the store.
pub(crate) fn close_external(_host: &mut dyn ServerHost, ext: ExtStore) -> bool {
    let ExtStore { dim, bus, cache, changed_outside, .. } = ext;
    with_caches(|c| c.insert((dim, bus), cache));
    changed_outside
}

// ---- Interfaces

/// InterfaceLogic.updateStorage: each configured slot stocked to its amount from the network (fuzzy with a Fuzzy
/// Card), what is over it or not wanted (an unconfigured slot's) back into the network.
fn interface_stock(host: &mut dyn ServerHost, pos: Pos, block: &str, fields: &mut Fields) {
    let slots = crate::api::hosts::interface_slots(block);
    if fields.items.len() < slots + 1 {
        fields.items.resize(slots + 1, None);
    }
    let config = ghosts(&fields.nbt, slots);
    let scope = Scope::Grid(pos);
    let crafting = cards(block, fields, "ae2:crafting_card") > 0;
    for (i, want) in config.iter().enumerate() {
        let held = fields.items[i].clone();
        // What doesn't belong in the slot goes back first.
        if let Some(stack) = &held {
            let key = key_of(&*host, stack);
            let keep = match want {
                Some((k, n)) if *k == key => i64::from(stack.count()).min(*n),
                _ => 0,
            };
            let over = i64::from(stack.count()) - keep;
            if over > 0 {
                let stored = storage::insert(host, scope, None, &key, over);
                fields.items[i] = with_count(stack, stack.count() - stored as u32);
            }
        }
        let Some((key, amount)) = want else { continue };
        if key.key_type() != KeyType::Items {
            continue;
        }
        let have = fields.items[i].as_ref().map_or(0, |s| i64::from(s.count()));
        let Some(one) = stack_of(&*host, key, 1) else { continue };
        let target = (*amount).min(i64::from(max_stack(&*host, &one)));
        if have < target && (have == 0 || fields.items[i].as_ref().is_some_and(|s| key_of(&*host, s) == *key)) {
            let got = storage::extract(host, scope, None, key, target - have);
            if got > 0 {
                fields.items[i] = match fields.items[i].take() {
                    Some(s) => with_count(&s, s.count() + got as u32),
                    None => stack_of(&*host, key, got as u32),
                };
            }
            // InterfaceLogic.handleCrafting: with a Crafting Card, what the network didn't have is asked for.
            if crafting && have + got < target {
                crate::craft_cards::want(host.dimension(), pos, key, target - have - got, crate::craft_cards::Who::Interface);
            }
        }
    }
}

/// The interface's slots to other mods (InterfaceLogic's exposed inventory): the nine storage slots, each taking
/// only its configured item when it has one.
pub(crate) struct InterfaceItems {
    inner: Box<dyn ResourceHandler<ItemResource>>,
    config: Vec<Option<ItemResource>>,
}

impl ResourceHandler<ItemResource> for InterfaceItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.inner.size(host).min(self.config.len())
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.inner.resource(host, index)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.inner.amount(host, index)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&ItemResource>) -> u32 {
        self.inner.capacity(host, index, resource)
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> bool {
        match self.config.get(index) {
            Some(Some(want)) => want == resource,
            _ => self.inner.is_valid(host, index, resource),
        }
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index >= self.config.len() || !self.is_valid(host, index, resource) {
            return Ok(0);
        }
        self.inner.insert_at(host, tx, index, resource, amount).map(|n| n.min(amount))
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &ItemResource, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index >= self.config.len() {
            return Ok(0);
        }
        self.inner.extract_at(host, tx, index, resource, amount).map(|n| n.min(amount))
    }
}

/// ITEMS for an interface, asked before the game's (which, asked with no side, gives the slots themselves).
pub(crate) fn interface_items(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    at.side?;
    let inner = at.level.capability(host, &ITEMS, at.pos, None)?;
    interface_over(host, at.level, at.pos, Box::new(crate::bus::Slice { inner, base: 0, len: usize::MAX }))
}

/// An interface's exposed slots over `inner` (its own block's, or its side's run of a cable bus's).
pub(crate) fn interface_over(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, inner: Box<dyn ResourceHandler<ItemResource>>) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    let nbt = crate::bus::nbt_at(&*host, level, pos)?;
    let block = crate::net::block_id(&*host, level, pos);
    if is_oversize(&block) {
        return Some(Box::new(OversizeStock::<ItemResource>::new(&*host, level, pos, &block, &nbt)));
    }
    let slots = crate::api::hosts::interface_slots(&block);
    let config = ghosts(&nbt, slots).into_iter().map(|c| c.and_then(|(k, _)| item_resource(&*host, &k))).collect();
    Some(Box::new(InterfaceItems { inner, config }))
}

// ---- Oversize interfaces (`HostSpec::with_stack_multiplier` above 1)

/// An interface block's stack multiplier: 1 for AE2's, whose stock stays in the game's container and mod tanks.
pub(crate) fn multiplier(block: &str) -> u32 {
    crate::api::hosts::stack_multiplier(block)
}

/// Whether `block` is an interface keeping its stock in generic NBT stacks (`nbt["oversize"]`).
pub(crate) fn is_oversize(block: &str) -> bool {
    kind(block) == Some(Kind::Interface) && multiplier(block) > 1
}

/// The saved stock: per slot `{key, amount}`, items and fluids alike (GenericStackInv).
const OVERSIZE: &str = "oversize";
/// An item slot's limit before its item's own is known.
const ITEM_BASE: i64 = 64;

/// What one oversize slot holds: its key and amount.
pub(crate) type Stock = Option<(AeKey, i64)>;

/// A slot's capacity of `key` at `mult`: an item's stack limit (`item_max`) or four buckets, times `mult`, saturating.
pub(crate) fn slot_cap(key: &AeKey, item_max: i64, mult: u32) -> i64 {
    let base = if key.key_type() == KeyType::Fluids { crate::iface_fluids::TANK_MB } else { item_max.max(1) };
    base.saturating_mul(i64::from(mult.max(1)))
}

fn cap_of(host: &dyn Host, key: &AeKey, mult: u32) -> i64 {
    note_max_stack(host, key);
    slot_cap(key, max_stack_of(key), mult)
}

/// The most a config cell of interface `block` may ask of `key` (what its slot holds).
pub(crate) fn stock_limit(host: &dyn Host, block: &str, key: &AeKey) -> i64 {
    cap_of(host, key, multiplier(block))
}

pub(crate) fn read_stock(nbt: &Compound, n: usize) -> Vec<Stock> {
    let mut out = vec![None; n];
    if let Some(Tag::List(list)) = nbt.get(&java(OVERSIZE)) {
        for (slot, t) in out.iter_mut().zip(list) {
            let Tag::Compound(c) = t else { continue };
            let key = match c.get(&java("key")) {
                Some(Tag::String(k)) => key_from_string(&k.to_string_lossy()),
                _ => None,
            };
            let amount = match c.get(&java("amount")) {
                Some(Tag::Long(a)) => *a,
                Some(Tag::Int(a)) => i64::from(*a),
                _ => 0,
            };
            *slot = key.filter(|_| amount > 0).map(|k| (k, amount));
        }
    }
    out
}

/// Writes the stock back; an empty stock leaves no tag.
pub(crate) fn write_stock(nbt: &mut Compound, cells: &[Stock]) {
    if cells.iter().all(Option::is_none) {
        nbt.remove(&java(OVERSIZE));
        return;
    }
    let list = cells
        .iter()
        .map(|cell| {
            let mut c = Compound::new();
            if let Some((key, amount)) = cell {
                c.insert(java("key"), Tag::String(java(&key_to_string(key))));
                c.insert(java("amount"), Tag::Long(*amount));
            }
            Tag::Compound(c)
        })
        .collect();
    nbt.insert(java(OVERSIZE), Tag::List(list));
}

/// The stock lines of an interface's screen stream (`parts::stream`): `o <cell> <amount> <key>`.
pub(crate) fn stock_lines(nbt: &Compound, n: usize) -> String {
    let mut out = String::new();
    for (i, cell) in read_stock(nbt, n).iter().enumerate() {
        if let Some((key, amount)) = cell {
            out.push_str(&format!("o {i} {amount} {}\n", key_to_string(key)));
        }
    }
    out
}

/// What a slot should give back to the network, and what it should take from it, to hold what its config cell asks
/// (at most `cap`): all of a key it isn't set to, what is over the amount.
pub(crate) fn settle(held: &Stock, want: &Stock, cap: i64) -> (i64, i64) {
    let target = want.as_ref().map_or(0, |(_, a)| (*a).clamp(0, cap.max(0)));
    match (held, want) {
        (Some((h, n)), Some((w, _))) if h == w => ((n - target).max(0), (target - n).max(0)),
        (Some((_, n)), _) => (*n, 0),
        (None, Some(_)) => (0, target),
        (None, None) => (0, 0),
    }
}

/// How much of `amount` of `key` a slot holding `held` takes, up to `cap`: none while it holds another key.
pub(crate) fn takes(held: &Stock, key: &AeKey, amount: u32, cap: i64) -> i64 {
    let have = match held {
        Some((k, n)) if k == key => *n,
        Some(_) => return 0,
        None => 0,
    };
    (cap - have).clamp(0, i64::from(amount))
}

/// How much of `amount` of `key` a slot holding `held` gives: none of another key.
pub(crate) fn gives(held: &Stock, key: &AeKey, amount: u32) -> i64 {
    match held {
        Some((k, n)) if k == key => (*n).clamp(0, i64::from(amount)),
        _ => 0,
    }
}

/// An oversize interface broken: its stock drops beside the block's own item, whole stacks of at most their limit.
pub(crate) fn block_drops(pos: Pos, block: &str, data: Option<&Compound>, drops: &mut PreparedBlockDrops<'_>) {
    let Some(nbt) = data.filter(|_| is_oversize(block)) else { return };
    let at = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let max_of = |key: &AeKey| u32::try_from(max_stack_of(key)).unwrap_or(u32::MAX);
    for (key, count) in oversize_drops(nbt, crate::api::hosts::interface_slots(block), &max_of) {
        let Some(stack) = known_stack_of(&key, count) else { continue };
        if drops.push(ItemDrop::new(stack, at, [0.0; 3], 10)).is_err() {
            crate::util::debug(&format!("parts: oversize drop of {} not kept", key.id()));
        }
    }
}

/// A broken oversize interface's items as whole stacks of at most `max_of(key)` (fluids drop nothing, as AE2's).
pub(crate) fn oversize_drops(nbt: &Compound, n: usize, max_of: &dyn Fn(&AeKey) -> u32) -> Vec<(AeKey, u32)> {
    let mut out = Vec::new();
    for (key, amount) in read_stock(nbt, n).into_iter().flatten() {
        if key.key_type() != KeyType::Items {
            continue;
        }
        let per = i64::from(max_of(&key).max(1));
        let mut left = amount;
        while left > 0 {
            let take = left.min(per);
            out.push((key.clone(), take as u32));
            left -= take;
        }
    }
    out
}

/// InterfaceLogic.updateStorage with a stack multiplier: each configured slot stocked to its amount (at most its
/// capacity) from the network, what is over it or not wanted back; with a Crafting Card what the network lacks is asked
/// for. A stack in the game's container slots, where nothing may be placed, goes back too.
fn oversize_stock(host: &mut dyn ServerHost, pos: Pos, block: &str, fields: &mut Fields) {
    let slots = crate::api::hosts::interface_slots(block);
    let mult = multiplier(block);
    if fields.items.len() < slots + 1 {
        fields.items.resize(slots + 1, None);
    }
    let scope = Scope::Grid(pos);
    let crafting = cards(block, fields, "ae2:crafting_card") > 0;
    for i in 0..slots {
        let Some(stack) = fields.items[i].clone() else { continue };
        let key = key_of(&*host, &stack);
        let stored = storage::insert(host, scope, None, &key, i64::from(stack.count())).clamp(0, i64::from(stack.count()));
        fields.items[i] = with_count(&stack, stack.count() - stored as u32);
    }
    let config = ghosts(&fields.nbt, slots);
    let mut stock = read_stock(&fields.nbt, slots);
    let before = stock.clone();
    for i in 0..slots {
        let want = config[i].clone().filter(|(k, _)| matches!(k.key_type(), KeyType::Items | KeyType::Fluids));
        let cap = want.as_ref().map_or(0, |(k, _)| cap_of(&*host, k, mult));
        let (back, _) = settle(&stock[i], &want, cap);
        if back > 0
            && let Some((key, n)) = stock[i].clone()
        {
            let stored = storage::insert(host, scope, None, &key, back).clamp(0, back);
            stock[i] = (n > stored).then(|| (key, n - stored));
        }
        let (_, need) = settle(&stock[i], &want, cap);
        let Some((key, _)) = want else { continue };
        if need <= 0 {
            continue;
        }
        let got = storage::extract(host, scope, None, &key, need).clamp(0, need);
        if got > 0 {
            let have = stock[i].as_ref().map_or(0, |(_, n)| *n);
            stock[i] = Some((key.clone(), have.saturating_add(got)));
        }
        // InterfaceLogic.handleCrafting: with a Crafting Card, what the network didn't have is asked for.
        if crafting && got < need {
            crate::craft_cards::want(host.dimension(), pos, &key, need - got, crate::craft_cards::Who::Interface);
        }
    }
    if stock != before {
        write_stock(&mut fields.nbt, &stock);
    }
}

/// The stock a transaction has changed and not yet committed (none outside one).
#[derive(Default)]
struct Pending(Mutex<Option<Vec<Stock>>>);

impl Pending {
    fn cells(&self) -> std::sync::MutexGuard<'_, Option<Vec<Stock>>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn snapshot(&self) -> Option<Vec<Stock>> {
        self.cells().clone()
    }

    fn restore(&self, snapshot: Option<Vec<Stock>>) {
        *self.cells() = snapshot;
    }
}

/// An interface's `Pending` stock, which the root commit writes into the block entity's data and an abort drops.
struct Shadow {
    dim: &'static str,
    level: LevelRef,
    pos: Pos,
    pending: Pending,
}

static SHADOWS: Mutex<Option<HashMap<(&'static str, Pos), Arc<Shadow>>>> = Mutex::new(None);

fn with_shadows<R>(f: impl FnOnce(&mut HashMap<(&'static str, Pos), Arc<Shadow>>) -> R) -> R {
    let mut g = SHADOWS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

impl SnapshotJournal for Shadow {
    type Snapshot = Option<Vec<Stock>>;

    fn create_snapshot(&self) -> Self::Snapshot {
        self.pending.snapshot()
    }

    fn revert_to_snapshot(&self, snapshot: Self::Snapshot) {
        let root_abort = snapshot.is_none();
        self.pending.restore(snapshot);
        if root_abort {
            with_shadows(|m| m.remove(&(self.dim, self.pos)));
        }
    }

    fn on_root_commit(&self, _original: Self::Snapshot, host: &mut dyn ServerHost) {
        with_shadows(|m| m.remove(&(self.dim, self.pos)));
        let Some(cells) = self.pending.cells().take() else { return };
        let Some(mut nbt) = crate::bus::nbt_at(&*host, self.level, self.pos) else { return };
        write_stock(&mut nbt, &cells);
        let _ = crate::bus::set_nbt_at(host, self.level, self.pos, nbt);
    }
}

/// What an oversize interface's slots hold, as one resource type (items or fluids) sees them.
pub(crate) trait Stocked: Sized + 'static {
    const TYPE: KeyType;
    /// A slot's limit of this resource before the multiplier.
    const BASE: i64;
    fn key(host: &dyn Host, resource: &Self) -> Option<AeKey>;
    fn resource(host: &dyn Host, key: &AeKey) -> Option<Self>;
}

impl Stocked for ItemResource {
    const TYPE: KeyType = KeyType::Items;
    const BASE: i64 = ITEM_BASE;
    fn key(host: &dyn Host, resource: &Self) -> Option<AeKey> {
        Some(key_of(host, resource.as_stack()))
    }
    fn resource(host: &dyn Host, key: &AeKey) -> Option<Self> {
        item_resource(host, key)
    }
}

impl Stocked for FluidResource {
    const TYPE: KeyType = KeyType::Fluids;
    const BASE: i64 = crate::iface_fluids::TANK_MB;
    fn key(host: &dyn Host, resource: &Self) -> Option<AeKey> {
        fluid_id(host, resource).map(|id| AeKey::fluid(&id, ""))
    }
    fn resource(host: &dyn Host, key: &AeKey) -> Option<Self> {
        fluid_resource(host, key)
    }
}

/// An oversize interface's slots to other mods: `R`'s side of the stock in `nbt["oversize"]`, each slot taking only
/// its configured key (any while it has none), up to its capacity. A transaction's changes sit in a `Shadow` that
/// the root commit writes into the block entity and an abort drops.
pub(crate) struct OversizeStock<R> {
    dim: &'static str,
    level: LevelRef,
    pos: Pos,
    mult: u32,
    config: Vec<Option<AeKey>>,
    resource: std::marker::PhantomData<fn() -> R>,
}

impl<R: Stocked> OversizeStock<R> {
    pub(crate) fn new(host: &dyn Host, level: LevelRef, pos: Pos, block: &str, nbt: &Compound) -> Self {
        let config = ghosts(nbt, crate::api::hosts::interface_slots(block)).into_iter().map(|c| c.map(|(k, _)| k)).collect();
        Self { dim: host.dimension(), level, pos, mult: multiplier(block), config, resource: std::marker::PhantomData }
    }

    fn slots(&self) -> usize {
        self.config.len()
    }

    /// The slots as they stand, a transaction's uncommitted changes included.
    fn cells(&self, host: &dyn Host) -> Vec<Stock> {
        let pending = with_shadows(|m| m.get(&(self.dim, self.pos)).cloned()).and_then(|s| s.pending.cells().clone());
        match pending {
            Some(mut cells) => {
                cells.resize(self.slots(), None);
                cells
            }
            None => read_stock(&crate::bus::nbt_at(host, self.level, self.pos).unwrap_or_default(), self.slots()),
        }
    }

    fn edit(&self, host: &mut dyn ServerHost, tx: &TransactionContext, change: impl FnOnce(&mut [Stock])) -> Result<(), TransactionError<Overanswered>> {
        let shadow = with_shadows(|m| m.entry((self.dim, self.pos)).or_insert_with(|| Arc::new(Shadow { dim: self.dim, level: self.level, pos: self.pos, pending: Pending::default() })).clone());
        shadow.update_snapshots(host, tx)?;
        let mut cells = self.cells(&*host);
        change(&mut cells);
        *shadow.pending.cells() = Some(cells);
        Ok(())
    }

    fn held(&self, host: &dyn Host, index: usize) -> Stock {
        self.cells(host).get(index).cloned().flatten().filter(|(k, _)| k.key_type() == R::TYPE)
    }

    fn allows(&self, index: usize, key: &AeKey) -> bool {
        key.key_type() == R::TYPE && self.config.get(index).is_some_and(|want| want.as_ref().is_none_or(|w| w == key))
    }
}

impl<R: Stocked> ResourceHandler<R> for OversizeStock<R> {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        self.slots()
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<R> {
        let (key, _) = self.held(&*host, index)?;
        R::resource(&*host, &key)
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.held(&*host, index).map_or(0, |(_, n)| n.clamp(0, i64::from(u32::MAX)) as u32)
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&R>) -> u32 {
        if index >= self.slots() {
            return 0;
        }
        let key = resource
            .and_then(|r| R::key(&*host, r))
            .or_else(|| self.held(&*host, index).map(|(k, _)| k))
            .or_else(|| self.config[index].clone().filter(|k| k.key_type() == R::TYPE));
        let cap = match key {
            Some(key) => cap_of(&*host, &key, self.mult),
            None => R::BASE.saturating_mul(i64::from(self.mult)),
        };
        cap.clamp(0, i64::from(u32::MAX)) as u32
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> bool {
        R::key(&*host, resource).is_some_and(|key| self.allows(index, &key))
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(key) = R::key(&*host, resource).filter(|k| self.allows(index, k)) else { return Ok(0) };
        // A slot holding the other resource type (a fluid, for items) is not empty.
        let held = self.cells(&*host)[index].clone();
        let moved = takes(&held, &key, amount, cap_of(&*host, &key, self.mult));
        if moved > 0 {
            let have = held.map_or(0, |(_, n)| n);
            self.edit(host, tx, |cells| cells[index] = Some((key, have + moved)))?;
        }
        Ok(moved as u32)
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        let Some(key) = R::key(&*host, resource) else { return Ok(0) };
        let Some(held) = self.cells(&*host).get(index).cloned() else { return Ok(0) };
        let moved = gives(&held, &key, amount);
        if moved > 0 {
            let have = held.map_or(0, |(_, n)| n);
            self.edit(host, tx, |cells| cells[index] = (have > moved).then(|| (key, have - moved)))?;
        }
        Ok(moved as u32)
    }
}

// ---- Level emitters

/// StorageLevelEmitterPart / EnergyLevelEmitterPart: on while the network holds at least the level of the
/// configured key (all that fuzzy-matches with a Fuzzy Card; stored AE for the energy emitter), or below it in the
/// other redstone mode; off without a channel. Checked every 10 ticks.
fn emitter_tick(host: &mut dyn ServerHost, dim: &'static str, pos: Pos, block: &str, fields: &mut Fields, active: bool) {
    if let Some(level) = with_state(|s| s.levels.remove(&(dim, pos))) {
        set_nbt_i64(&mut fields.nbt, "level", level);
    }
    let energy = block == "ae2:energy_level_emitter";
    let size = if energy { 2 } else { 5 };
    fields.data.resize(size, 0);
    fields.data[0] = i32::from(active);
    fields.data[1] = nbt_i64(&fields.nbt, "below") as i32;
    if !energy {
        fields.data[2] = i32::from(cards(block, fields, "ae2:crafting_card") > 0);
        fields.data[3] = nbt_i64(&fields.nbt, "craft_redstone") as i32;
        fields.data[4] = if cards(block, fields, "ae2:fuzzy_card") > 0 { nbt_i64(&fields.nbt, "fuzzy") as i32 } else { -1 };
    }
    // The Crafting Card: "emit to craft" offers the configured key to the network's plans (`craft_cards`).
    let carded = !energy && cards(block, fields, "ae2:crafting_card") > 0;
    let configured = if energy { None } else { ghosts(&fields.nbt, 1).into_iter().next().flatten().map(|(k, _)| k) };
    if !energy {
        let emits = if carded && nbt_i64(&fields.nbt, "craft_redstone") != 0 { configured.clone() } else { None };
        crate::craft_cards::note_emitter(dim, pos, emits);
    }
    if net_tick(dim) % 10 != 0 && with_state(|s| s.signals.contains_key(&(dim, pos))) {
        return;
    }
    if carded {
        // StorageLevelEmitterPart.getDirectOutput: on while a CPU of the grid waits for the key (any job with none).
        let on = active && crate::autocraft::grid_waiting(dim, pos, configured.as_ref());
        set_signal(dim, pos, if on { 15 } else { 0 });
        crate::net::with_net(dim, |n| n.prop_sets.push((pos, "powered", on.to_string())));
        return;
    }
    let level = nbt_i64(&fields.nbt, "level");
    let key = configured;
    let logic = bus_logic(block).filter(|_| !energy);
    let held_in_network = |host: &mut dyn ServerHost, fuzzy: Option<FuzzyMode>| -> i64 {
        storage::with_storage(host, Scope::Grid(pos), None, |st| {
            let c = st.contents();
            match (&key, fuzzy) {
                (Some(key), Some(mode)) if key.supports_fuzzy_range_search() => c.find_fuzzy(key, mode).iter().map(|(_, n)| *n).sum(),
                (Some(key), _) => c.get(key),
                // No key: every stack of the network.
                (None, _) => c.iter().map(|(_, n)| n).sum(),
            }
        })
        .unwrap_or(0)
    };
    let fuzzy = (!energy && cards(block, fields, "ae2:fuzzy_card") > 0).then(|| fuzzy_mode(&fields.nbt));
    // A specialized emitter decides itself (and remembers whether it emitted: a hysteresis).
    let custom = logic.and_then(|logic| {
        let held = if active { held_in_network(host, fuzzy) } else { 0 };
        emit_decision(logic, block, fields, held, active)
    });
    let on = match custom {
        Some(on) => on,
        None => {
            let reached = if !active {
                false
            } else if energy {
                crate::net::grid_power(dim, pos).is_some_and(|(e, _)| e >= level as f64)
            } else {
                key.is_some() && held_in_network(host, fuzzy) >= level.max(1)
            };
            // RedstoneMode: emit at or above the level, or below it.
            active && if nbt_i64(&fields.nbt, "below") != 0 { !reached } else { reached }
        }
    };
    set_signal(dim, pos, if on { 15 } else { 0 });
    crate::net::with_net(dim, |n| n.prop_sets.push((pos, "powered", on.to_string())));
}

/// A specialized emitter's answer from what the network holds, and whether it emitted last (`emit_on`, saved again).
fn emit_decision(logic: &dyn crate::api::hosts::BusLogic, block: &str, fields: &mut Fields, held: i64, active: bool) -> Option<bool> {
    let was_on = nbt_i64(&fields.nbt, "emit_on") != 0;
    let answer = if active { logic.emits(&crate::api::hosts::part_view(block, fields), held, was_on) } else { Some(false) };
    set_nbt_i64(&mut fields.nbt, "emit_on", i64::from(answer == Some(true)));
    answer
}

fn set_signal(dim: &'static str, pos: Pos, level: i32) {
    with_state(|s| {
        if s.signals.get(&(dim, pos)).copied() != Some(level) {
            s.signals.insert((dim, pos), level);
            s.updates.push((dim, pos));
        }
    });
}

/// `block_signal`: the level emitters' and redstone tunnel outputs' redstone.
pub(crate) fn signal(dim: &'static str, pos: Pos) -> Option<i32> {
    with_state(|s| s.signals.get(&(dim, pos)).copied())
}

pub(crate) fn is_signal_block(block: &str) -> bool {
    matches!(base_of(block), "ae2:level_emitter" | "ae2:energy_level_emitter" | "ae2:redstone_p2p_tunnel")
}

// ---- P2P tunnels

/// A tunnel's tick: its settings into the level's table (a memory card's waiting first), a redstone input's signal,
/// a light input's light; outputs take theirs from their input.
fn p2p_tick(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str, pos: Pos, block: &str, fields: &mut Fields) {
    if let Some((freq, output)) = with_state(|s| s.p2p_pending.remove(&(dim, pos))) {
        set_nbt_i64(&mut fields.nbt, "freq", freq);
        set_nbt_i64(&mut fields.nbt, "output", i64::from(output));
    }
    let freq = nbt_i64(&fields.nbt, "freq");
    let output = nbt_i64(&fields.nbt, "output") != 0;
    crate::net::report_p2p(dim, pos, block, freq, output);
    let peers = crate::net::p2p_peers(dim, pos);
    match block {
        "ae2:redstone_p2p_tunnel" => {
            if output {
                let level = peers.first().and_then(|i| with_state(|s| s.signal_in.get(&(dim, *i)).copied())).unwrap_or(0);
                set_signal(dim, pos, level);
            } else {
                // RedstoneP2PTunnelPart.setNetworkReady: the input's strongest neighbour, outputs not counted.
                let level_in = SIDES.iter().filter_map(|d| {
                    let q = add(pos, *d);
                    if crate::net::block_id(&*host, level, q) == "ae2:redstone_p2p_tunnel" {
                        return None;
                    }
                    level.signal(&*host, q, dir_of(*d))
                }).max().unwrap_or(0);
                with_state(|s| s.signal_in.insert((dim, pos), level_in));
                set_signal(dim, pos, 0);
            }
        }
        "ae2:light_p2p_tunnel" => {
            if net_tick(dim) % 10 != 0 {
                return;
            }
            let lit = if output {
                peers.first().and_then(|i| with_state(|s| s.light_in.get(&(dim, *i)).copied())).unwrap_or(0)
            } else {
                // LightP2PTunnelPart: the light of the block in front of the input.
                let front = add(pos, facing(&*host, level, pos));
                let block_light = level.brightness(&*host, LightLayer::Block, front).unwrap_or(0);
                let sky = level.brightness(&*host, LightLayer::Sky, front).unwrap_or(0);
                with_state(|s| s.light_in.insert((dim, pos), block_light.max(sky)));
                0
            };
            crate::net::with_net(dim, |n| n.prop_sets.push((pos, "light", lit.clamp(0, 15).to_string())));
        }
        _ => {}
    }
}

/// The tunnel kind an item attunes a tunnel to (AE2's `ae2:p2p_attunements/*` tags, and InitP2PAttunements' items
/// with an energy or fluid storage).
/// Whether `p2p_use` takes a click on tunnel `block` with `stack` (read on either side): a memory card, or an item
/// that attunes it to another kind.
pub(crate) fn p2p_takes(host: &dyn Host, stack: &ItemStack, block: &str) -> bool {
    sid(stack) == "ae2:memory_card" || attunement(host, stack).is_some_and(|kind| kind != block)
}

fn attunement(host: &dyn Host, stack: &ItemStack) -> Option<&'static str> {
    let item = sid(stack);
    for kind in P2P_KINDS {
        let name = kind.trim_start_matches("ae2:");
        let tags = host.tags();
        if let Ok(id) = Identifier::parse(&format!("ae2:p2p_attunements/{name}"))
            && let Some(tag) = tags.key(&id)
            && tags.is_in_tag(stack.item(), tag.typed::<ItemKey>()) == Some(true)
        {
            return Some(kind);
        }
    }
    match item {
        "ae2:entropy_manipulator" | "ae2:color_applicator" | "ae2:matter_cannon" | "ae2:charged_staff" | "ae2:wireless_terminal" | "ae2:wireless_crafting_terminal"
        | "ae2:energy_cell" | "ae2:dense_energy_cell" | "ae2:creative_energy_cell" => Some("ae2:fe_p2p_tunnel"),
        i if i.starts_with("ae2:portable_item_cell_") || i.starts_with("ae2:portable_fluid_cell_") => Some("ae2:fe_p2p_tunnel"),
        "minecraft:bucket" | "minecraft:water_bucket" | "minecraft:lava_bucket" => Some("ae2:fluid_p2p_tunnel"),
        _ => None,
    }
}

/// A tunnel turned into another kind, its facing kept, its settings at its next tick.
fn convert_tunnel(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, to: &str, freq: i64, output: bool) {
    if is_hosted(pos) {
        let dim = host.dimension();
        with_state(|s| s.p2p_pending.insert((dim, pos), (freq, output)));
        crate::bus::retype(host, level, pos, to);
        crate::net::mark_dirty(dim);
        return;
    }
    let f = level.block_property(&*host, pos, "facing").map(str::to_owned).unwrap_or_else(|| "north".to_owned());
    let Some(state) = host.block_state_id(&format!("{to}[facing={f}]")) else { return };
    let dim = host.dimension();
    with_state(|s| s.p2p_pending.insert((dim, pos), (freq, output)));
    let _ = level.set_block(host, pos, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    crate::net::mark_dirty(dim);
}

/// The stack in a player's hand written back (the card's new frequency).
fn replace_held(host: &mut dyn ServerHost, player: u128, old: &ItemStack, new: ItemStack) {
    let Some(slot) = host.player(player).and_then(|p| p.selected_slot(&*host)) else { return };
    let place = ItemPlace::PlayerSlot { player, slot: slot as i32 };
    let _ = host.transaction(|host, tx| {
        if place.extract(host, tx, &ItemResource::of(old), old.count()).unwrap_or(0) != old.count() {
            return Err(());
        }
        if place.insert(host, tx, &ItemResource::of(&new), new.count()).unwrap_or(0) != new.count() {
            return Err(());
        }
        Ok(())
    });
}

/// A use of a tunnel with an item (P2PTunnelPart.onUseItemOn): a memory card (sneaking: this becomes an input and
/// the card takes its frequency; else an output of the card's frequency and kind), or an attunement item. Some when
/// it took the click.
/// The settings a memory card carries between parts (MemoryCardItem / IConfigurableObject, the config inventory and
/// priority): the parts' own keys in their nbt.
const CARD_KEYS: [&str; 12] = ["ghosts", "redstone", "schedule", "craft_only", "craft_redstone", "fuzzy", "access", "no_extract_filter", "report_all", "priority", "level", "below"];

/// MemoryCardItem on a part that isn't a tunnel: sneak-use saves its settings on the card (its kind's name with them);
/// use pastes them onto a part of the same menu kind (an import bus's onto an export bus, as AE2's io buses share).
pub(crate) fn memory_card_use(host: &mut dyn ServerHost, held: &ItemStack, click: &BlockClick<'_>, block: &str, pos: Pos) -> Option<InteractionResult> {
    let stack = held.clone();
    debug(&format!("memory card: on {block} at {pos:?}"));
    if sid(&stack) != "ae2:memory_card" || is_p2p(block) {
        return None;
    }
    let (menu, _) = menu_of(block)?;
    let level = here(&*host)?;
    let player = click.player;
    let e = host.player(player)?.entity();
    let sneaking = e.is_shift_key_down(&*host).unwrap_or(false) || e.is_crouching(&*host).unwrap_or(false);
    // MemoryCardItem.notifyUser: PlayerMessages' line on the action bar.
    let say = |host: &mut dyn ServerHost, key: &str| {
        if let Some(p) = host.player(player) {
            let _ = p.action_bar(host, Text::translate(key, Vec::new()));
        }
    };
    let own = crate::bus::nbt_at(&*host, level, pos).unwrap_or_default();
    if sneaking {
        let mut saved = Compound::new();
        for k in CARD_KEYS {
            if let Some(v) = own.get(&java(k)) {
                saved.insert(java(k), v.clone());
            }
        }
        let mut card = stack.clone();
        edit_custom_data(&mut card, |d| {
            d.insert(java("ae2:settings"), Tag::Compound(saved));
            d.insert(java("ae2:settings_from"), Tag::String(java(menu)));
            d.remove(&java("ae2:p2p_freq"));
        });
        replace_held(host, player, &stack, card);
        say(host, "chat.ae2.SavedSettings");
        debug(&format!("memory card: saved {block} at {pos:?}"));
        return Some(InteractionResult::SuccessServer);
    }
    let data = custom_data(&stack)?;
    let (Some(Tag::Compound(saved)), Some(Tag::String(from))) = (data.get(&java("ae2:settings")).cloned(), data.get(&java("ae2:settings_from")).cloned()) else {
        return None;
    };
    if from.to_string_lossy() != menu {
        say(host, "chat.ae2.InvalidMachine");
        return Some(InteractionResult::SuccessServer);
    }
    let mut out = own;
    for k in CARD_KEYS {
        match saved.get(&java(k)) {
            Some(v) => {
                out.insert(java(k), v.clone());
            }
            None => {
                out.remove(&java(k));
            }
        }
    }
    crate::bus::set_nbt_at(host, level, pos, out);
    say(host, "chat.ae2.LoadedSettings");
    debug(&format!("memory card: loaded onto {block} at {pos:?}"));
    Some(InteractionResult::SuccessServer)
}

pub(crate) fn p2p_use(host: &mut dyn ServerHost, click: &BlockClick<'_>, block: &str, pos: Pos) -> Option<InteractionResult> {
    let stack = click.stack?.clone();
    let level = here(&*host)?;
    let dim = host.dimension();
    let player = click.player;
    let (freq, output) = crate::net::p2p_info(dim, pos).map_or((0, false), |i| (i.freq, i.output));
    // MemoryCardItem.notifyUser: PlayerMessages' line on the action bar.
    let say = |host: &mut dyn ServerHost, key: &str| {
        if let Some(p) = host.player(player) {
            let _ = p.action_bar(host, Text::translate(key, Vec::new()));
        }
    };
    if sid(&stack) == "ae2:memory_card" {
        let e = host.player(player)?.entity();
        let sneaking = e.is_shift_key_down(&*host).unwrap_or(false) || e.is_crouching(&*host).unwrap_or(false);
        if sneaking {
            // P2PTunnelPart.onPartShiftActivate: a new frequency for an output, an unset one, or the one the card
            // already holds (SETTINGS_RESET); else the tunnel's own (SETTINGS_SAVED).
            let stored = custom_data(&stack).and_then(|d| match d.get(&java("ae2:p2p_freq")) {
                Some(Tag::Long(f)) => Some(*f),
                _ => None,
            });
            let renew = output || freq == 0 || stored == Some(freq);
            let freq = if !renew {
                freq
            } else {
                (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as i64) & 0x7FFF_FFFF_FFFF) | 1
            };
            with_state(|s| s.p2p_pending.insert((dim, pos), (freq, false)));
            let mut card = stack.clone();
            edit_custom_data(&mut card, |d| {
                d.insert(java("ae2:p2p_freq"), Tag::Long(freq));
                d.insert(java("ae2:p2p_kind"), Tag::String(java(block)));
            });
            replace_held(host, player, &stack, card);
            say(host, if renew { "chat.ae2.ResetSettings" } else { "chat.ae2.SavedSettings" });
            return Some(InteractionResult::SuccessServer);
        }
        let data = custom_data(&stack);
        let Some(Tag::Long(f)) = data.as_ref().and_then(|d| d.get(&java("ae2:p2p_freq"))).cloned() else {
            // A card holding no tunnel's settings: INVALID_MACHINE.
            say(host, "chat.ae2.InvalidMachine");
            return Some(InteractionResult::SuccessServer);
        };
        let data = data.cloned().unwrap_or_default();
        let kind = match data.get(&java("ae2:p2p_kind")) {
            Some(Tag::String(j)) => j.to_string_lossy(),
            _ => block.to_owned(),
        };
        if kind != block && is_p2p(&kind) {
            convert_tunnel(host, level, pos, &kind, f, true);
        } else {
            with_state(|s| s.p2p_pending.insert((dim, pos), (f, true)));
        }
        say(host, "chat.ae2.LoadedSettings");
        return Some(InteractionResult::SuccessServer);
    }
    match attunement(&*host, &stack) {
        Some(kind) if kind != block => {
            // Attunement says nothing (P2PTunnelPart.onPartActivate).
            convert_tunnel(host, level, pos, kind, freq, output);
            Some(InteractionResult::SuccessServer)
        }
        _ => None,
    }
}

/// Re-entry guard: a tunnel whose output feeds its own input stops there.
static ROUTING: Mutex<u32> = Mutex::new(0);

fn routing<R: Default>(f: impl FnOnce() -> R) -> R {
    {
        let mut depth = ROUTING.lock().unwrap_or_else(|e| e.into_inner());
        if *depth > 0 {
            return R::default();
        }
        *depth += 1;
    }
    let out = f();
    *ROUTING.lock().unwrap_or_else(|e| e.into_inner()) = 0;
    out
}

/// What is in front of the tunnel at `pos`, and the face it is reached through.
pub(crate) fn front_of(host: &dyn Host, level: LevelRef, pos: Pos) -> (Pos, Direction) {
    let f = facing(host, level, pos);
    (add(pos, f), dir_of(neg(f)))
}

/// Whether `at` asks through the tunnel's front (only that face of a tunnel reaches anything).
fn through_front(host: &dyn Host, at: &BlockSide) -> bool {
    let f = facing(host, at.level, at.pos);
    at.side == Some(dir_of(f))
}

/// A tunnel's end of a resource capability (CapabilityP2PTunnelPart): the input hands what comes in to its outputs'
/// fronts, an even share each first (P2PTunnelPart's InputStorage), the rest to whoever takes it; an output reaches
/// what is in front of its input.
pub(crate) struct TunnelEnd<R: 'static> {
    level: LevelRef,
    dim: &'static str,
    pos: Pos,
    output: bool,
    key: &'static CapabilityKey<dyn ResourceHandler<R>>,
}

impl<R: 'static> TunnelEnd<R> {
    /// The handlers in front of the other ends.
    fn ends(&self, host: &mut dyn ServerHost) -> Vec<Capability<dyn ResourceHandler<R>>> {
        crate::net::p2p_peers(self.dim, self.pos)
            .into_iter()
            .filter_map(|p| {
                let (target, face) = front_of(&*host, self.level, p);
                self.level.capability(host, self.key, target, Some(face))
            })
            .collect()
    }
    /// An output's: the input's front.
    fn source(&self, host: &mut dyn ServerHost) -> Option<Capability<dyn ResourceHandler<R>>> {
        if !self.output {
            return None;
        }
        self.ends(host).into_iter().next()
    }
}

impl<R: 'static> ResourceHandler<R> for TunnelEnd<R> {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        if !self.output {
            return 1;
        }
        routing(|| self.source(host).map_or(0, |s| s.size(host)))
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<R> {
        routing(|| self.source(host).and_then(|s| s.resource(host, index)))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        routing(|| self.source(host).map_or(0, |s| s.amount(host, index)))
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&R>) -> u32 {
        if !self.output {
            return u32::MAX;
        }
        routing(|| self.source(host).map_or(0, |s| s.capacity(host, index, resource)))
    }
    fn is_valid(&self, _host: &mut dyn ServerHost, _index: usize, _resource: &R) -> bool {
        true
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if self.output {
            return Ok(routing(|| self.source(host).map_or(0, |s| s.insert_at(host, tx, index, resource, amount).unwrap_or(0).min(amount))));
        }
        Ok(routing(|| {
            let ends = self.ends(host);
            if ends.is_empty() {
                return 0;
            }
            let share = amount / ends.len() as u32;
            let mut went = 0u32;
            for round in [share, amount] {
                for e in &ends {
                    if went >= amount || round == 0 {
                        break;
                    }
                    let give = round.min(amount - went);
                    went += e.insert(host, tx, resource, give).unwrap_or(0).min(give);
                }
            }
            went
        }))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        self.insert_at(host, tx, 0, resource, amount)
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(routing(|| self.source(host).map_or(0, |s| s.extract_at(host, tx, index, resource, amount).unwrap_or(0).min(amount))))
    }
}

fn tunnel_end<R: 'static>(host: &mut dyn ServerHost, at: BlockSide, kind: &str, key: &'static CapabilityKey<dyn ResourceHandler<R>>) -> Option<TunnelEnd<R>> {
    if !through_front(&*host, &at) {
        return None;
    }
    let dim = host.dimension();
    let info = crate::net::p2p_info(dim, at.pos)?;
    (info.kind == kind).then_some(TunnelEnd { level: at.level, dim, pos: at.pos, output: info.output, key })
}

/// Whether a tunnel block's providers answer: only through its front (`through_front`, read from the state). Which
/// kind it is now (`net::p2p_info`) is the server's and is asked as the handler is built: another kind's answers empty.
pub(crate) fn p2p_present(level: &dyn LevelHost, at: &BlockSide, state: BlockState, _: BlockEntityRef) -> bool {
    let f = facing_dir(crate::capdefer::state_facing(level, state).as_deref());
    at.side == Some(dir_of(f))
}

pub(crate) fn p2p_items(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    Some(Box::new(tunnel_end(host, at, "ae2:item_p2p_tunnel", &ITEMS)?))
}

pub(crate) fn p2p_fluids(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    Some(Box::new(tunnel_end(host, at, "ae2:fluid_p2p_tunnel", &FLUIDS)?))
}

/// FEP2PTunnelPart: the input takes FE for its outputs' fronts (an even share each, then whoever takes the rest); an
/// output gives what its input's front gives.
pub(crate) struct TunnelEnergy {
    level: LevelRef,
    dim: &'static str,
    pos: Pos,
    output: bool,
}

impl TunnelEnergy {
    fn ends(&self, host: &mut dyn ServerHost) -> Vec<Capability<dyn EnergyHandler>> {
        crate::net::p2p_peers(self.dim, self.pos)
            .into_iter()
            .filter_map(|p| {
                let (target, face) = front_of(&*host, self.level, p);
                self.level.capability(host, &ENERGY, target, Some(face))
            })
            .collect()
    }
}

impl EnergyHandler for TunnelEnergy {
    fn amount(&self, host: &mut dyn ServerHost) -> u32 {
        if !self.output {
            return 0;
        }
        routing(|| self.ends(host).first().map_or(0, |e| e.amount(host)))
    }
    fn capacity(&self, host: &mut dyn ServerHost) -> u32 {
        routing(|| self.ends(host).iter().map(|e| e.capacity(host)).fold(0u32, u32::saturating_add))
    }
    fn insert(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if self.output {
            return Ok(0);
        }
        Ok(routing(|| {
            let ends = self.ends(host);
            if ends.is_empty() {
                return 0;
            }
            let share = amount / ends.len() as u32;
            let mut went = 0u32;
            for round in [share, amount] {
                for e in &ends {
                    if went >= amount || round == 0 {
                        break;
                    }
                    let give = round.min(amount - went);
                    went += e.insert(host, tx, give).unwrap_or(0).min(give);
                }
            }
            went
        }))
    }
    fn extract(&self, host: &mut dyn ServerHost, tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if !self.output {
            return Ok(0);
        }
        Ok(routing(|| self.ends(host).first().map_or(0, |e| e.extract(host, tx, amount).unwrap_or(0).min(amount))))
    }
}

pub(crate) fn p2p_energy(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn EnergyHandler>> {
    if !through_front(&*host, &at) {
        return None;
    }
    let dim = host.dimension();
    let info = crate::net::p2p_info(dim, at.pos)?;
    (info.kind == "ae2:fe_p2p_tunnel").then(|| Box::new(TunnelEnergy { level: at.level, dim, pos: at.pos, output: info.output }) as Box<dyn EnergyHandler>)
}

// ---- The cell workbench (a cell's partition and cards)

const WB_UPGRADES: usize = 4;

fn is_cell_card(id: &str) -> bool {
    matches!(id, "ae2:energy_card" | "ae2:speed_card" | "ae2:fuzzy_card" | "ae2:inverter_card" | "ae2:equal_distribution_card" | "ae2:void_card")
}

/// [tools] The cards the workbench's item takes, each no more than `Upgrades.add` allows it (`tool_cells::cards_for`).
fn wb_cards_for(cell: &ItemStack, fields: &Fields, room: usize) -> Vec<String> {
    crate::tool_cells::cards_for(sid(cell), &wb_cards(fields), room)
}

/// The upgrade cards a cell takes (BasicStorageCell.getUpgrades: four on an item cell, three on a fluid cell; two
/// on a view cell).
fn cell_upgrade_slots(stack: &ItemStack) -> usize {
    let id = sid(stack);
    if id == "ae2:view_cell" {
        return 2;
    }
    // [tools] Portable cells, the matter cannon, the colour applicator.
    if let Some(n) = crate::tool_cells::upgrade_slots(id) {
        return n;
    }
    match cell_type(id) {
        Some(t) if t.key_type == KeyType::Fluids => 3,
        Some(_) => 4,
        None => 0,
    }
}

fn workbench_item(stack: &ItemStack) -> bool {
    is_cell_item(sid(stack)) || sid(stack) == "ae2:view_cell" || crate::tool_cells::workbench_takes(sid(stack))
}

/// The cell's partition, 63 cells ("" empty).
fn cell_partition(stack: &ItemStack) -> Vec<String> {
    let mut cells = vec![String::new(); 63];
    if let Some(Tag::List(keys)) = custom_data(stack).and_then(|d| d.get(&java("ae2:config"))) {
        for (i, k) in keys.iter().enumerate().take(63) {
            if let Tag::String(s) = k {
                cells[i] = s.to_string_lossy();
            }
        }
    }
    cells
}

/// Writes the partition onto the cell; its id goes, so a drive mounts it again with the new partition.
fn set_cell_partition(stack: &mut ItemStack, cells: &[String]) {
    let mut last = cells.len();
    while last > 0 && cells[last - 1].is_empty() {
        last -= 1;
    }
    edit_custom_data(stack, |d| {
        if last == 0 {
            d.remove(&java("ae2:config"));
        } else {
            d.insert(java("ae2:config"), Tag::List(cells[..last].iter().map(|s| Tag::String(java(s))).collect()));
        }
        d.remove(&java("ae2:cell_id"));
        d.remove(&java("ae2:cell_ver"));
    });
}

fn set_cell_cards(stack: &mut ItemStack, cards: &[String]) {
    edit_custom_data(stack, |d| {
        if cards.is_empty() {
            d.remove(&java("ae2:upgrades"));
        } else {
            d.insert(java("ae2:upgrades"), Tag::List(cards.iter().map(|c| Tag::String(java(c))).collect()));
        }
        d.remove(&java("ae2:cell_id"));
        d.remove(&java("ae2:cell_ver"));
    });
    // [tools] An Energy Card taken off a powered item takes its charge above the new capacity with it.
    if let Some(most) = crate::powered::capacity(stack)
        && crate::world::item_power(stack) > most
    {
        crate::world::set_item_power(stack, most);
    }
}

/// The workbench's own config pane (CellWorkbenchBlockEntity.config).
fn wb_config(nbt: &Compound) -> Vec<String> {
    let mut cells = vec![String::new(); 63];
    if let Some(Tag::List(keys)) = nbt.get(&java("config")) {
        for (i, k) in keys.iter().enumerate().take(63) {
            if let Tag::String(s) = k {
                cells[i] = s.to_string_lossy();
            }
        }
    }
    cells
}

fn set_wb_config(nbt: &mut Compound, cells: &[String]) {
    nbt.insert(java("config"), Tag::List(cells.iter().map(|s| Tag::String(java(s))).collect()));
}

fn wb_cards(fields: &Fields) -> Vec<String> {
    (1..=WB_UPGRADES).map(|i| fields.items.get(i).cloned().flatten().map_or(String::new(), |s| sid(&s).to_owned())).collect()
}

fn wb_on(fields: &Fields, room: usize) -> Vec<String> {
    wb_cards(fields).into_iter().filter(|c| !c.is_empty()).take(room).filter(|c| is_cell_card(c)).collect()
}

fn wb_clear_on(fields: &mut Fields) {
    let mut left = nbt_i64(&fields.nbt, "room");
    for i in 1..=WB_UPGRADES {
        if left <= 0 {
            break;
        }
        if fields.items[i].as_ref().is_some_and(|s| is_cell_card(sid(s))) {
            fields.items[i] = None;
            left -= 1;
        }
    }
}

/// CellWorkbenchBlockEntity.onChangeInventory and its menu's upgrade slots: a cell put in brings its partition (or
/// takes the pane's, when it has none) and its cards; one taken out takes its cards and, in "clear on remove" copy
/// mode, clears the pane; cards put in or taken out while it's there go onto the cell.
pub(crate) fn workbench_tick(host: &dyn Host, fields: &mut Fields) {
    if fields.items.len() < 1 + WB_UPGRADES {
        fields.items.resize(1 + WB_UPGRADES, None);
    }
    let had = nbt_i64(&fields.nbt, "had") != 0;
    let saved = match fields.nbt.get(&java("cards")) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    };
    let cell = fields.items[0].clone().filter(workbench_item);
    let now = wb_cards(fields).join(",");
    match (had, cell) {
        (false, Some(mut cell)) => {
            let own = cell_partition(&cell);
            if own.iter().any(|k| !k.is_empty()) {
                set_wb_config(&mut fields.nbt, &own);
            } else {
                let pane = wb_config(&fields.nbt);
                if pane.iter().any(|k| !k.is_empty()) {
                    set_cell_partition(&mut cell, &pane);
                }
            }
            let mut cards = cell_cards(&cell).into_iter();
            for i in 1..=WB_UPGRADES {
                if fields.items[i].is_none()
                    && let Some(c) = cards.next()
                {
                    fields.items[i] = new_stack(host, &c, 1);
                }
            }
            let room = cell_upgrade_slots(&cell);
            set_nbt_i64(&mut fields.nbt, "room", room as i64);
            let on = wb_cards_for(&cell, fields, room);
            if on != cell_cards(&cell) {
                set_cell_cards(&mut cell, &on);
            }
            fields.items[0] = Some(cell);
            set_nbt_i64(&mut fields.nbt, "had", 1);
            let cards = wb_cards(fields).join(",");
            fields.nbt.insert(java("cards"), Tag::String(java(&cards)));
        }
        (true, None) => {
            if now == saved {
                wb_clear_on(fields);
            }
            if nbt_i64(&fields.nbt, "copy") == 0 {
                set_wb_config(&mut fields.nbt, &vec![String::new(); 63]);
            }
            set_nbt_i64(&mut fields.nbt, "had", 0);
            fields.nbt.insert(java("cards"), Tag::String(java("")));
        }
        (true, Some(mut cell)) if now != saved => {
            let room = cell_upgrade_slots(&cell);
            set_nbt_i64(&mut fields.nbt, "room", room as i64);
            let on = wb_cards_for(&cell, fields, room);
            set_cell_cards(&mut cell, &on);
            fields.items[0] = Some(cell);
            fields.nbt.insert(java("cards"), Tag::String(java(&now)));
        }
        _ => {}
    }
    let cell = fields.items[0].clone();
    let data = [
        nbt_i64(&fields.nbt, "copy") as i32,
        match &cell {
            Some(c) if cell_upgrades(c).fuzzy => FuzzyMode::VALUES.iter().position(|m| *m == cell_fuzzy(c)).unwrap_or(0) as i32,
            _ => -1,
        },
        cell.as_ref().map_or(0, cell_upgrade_slots) as i32,
    ];
    if fields.data.len() != 3 || fields.data[..] != data[..] {
        fields.data = data.to_vec();
    }
}

pub(crate) fn workbench_button(host: &dyn Host, fields: &mut Fields, id: i32, carried: &Option<ItemStack>) {
    if id & !BACK == BTN_WB_COPY {
        let m = nbt_i64(&fields.nbt, "copy");
        set_nbt_i64(&mut fields.nbt, "copy", 1 - m);
        return;
    }
    let cell = fields.items.first().cloned().flatten().filter(workbench_item);
    if id & !BACK == BTN_FUZZY {
        if let Some(mut c) = cell {
            let at = FuzzyMode::VALUES.iter().position(|m| *m == cell_fuzzy(&c)).unwrap_or(0);
            let next = FuzzyMode::VALUES[if id & BACK != 0 { (at + 4) % 5 } else { (at + 1) % 5 }];
            edit_custom_data(&mut c, |d| {
                d.insert(java("ae2:fuzzy"), Tag::String(java(next.java_name())));
                d.remove(&java("ae2:cell_id"));
                d.remove(&java("ae2:cell_ver"));
            });
            fields.items[0] = Some(c);
        }
        return;
    }
    // The pane works without a cell only in "keep on remove" mode (CellWorkbenchMenu.isPartitionSlotEnabled).
    if cell.is_none() && nbt_i64(&fields.nbt, "copy") == 0 {
        return;
    }
    let mut cells = wb_config(&fields.nbt);
    if id >= GHOST {
        let i = ((id - GHOST) >> 3) as usize;
        if i >= 63 {
            return;
        }
        cells[i] = carried.as_ref().map_or(String::new(), |st| key_to_string(&ghost_key(host, st)));
    } else if id & !BACK == BTN_PARTITION {
        // "Partition storage": the config becomes what the cell holds.
        let Some(c) = cell.as_ref() else { return };
        cells = read_cell(c).keys.iter().map(key_to_string).take(63).collect();
        cells.resize(63, String::new());
    } else if id & !BACK == BTN_CLEAR {
        cells = vec![String::new(); 63];
    } else {
        return;
    }
    set_wb_config(&mut fields.nbt, &cells);
    if let Some(mut c) = cell {
        set_cell_partition(&mut c, &cells);
        fields.items[0] = Some(c);
    }
}

/// A ghost cell's key from the cursor's stack: a filled bucket is its fluid (AE2's fake slots read the held
/// fluid container), anything else one of the item.
pub(crate) fn ghost_key(host: &dyn Host, stack: &ItemStack) -> AeKey {
    match bucket_fluid(sid(stack)) {
        Some(fluid) => AeKey::fluid(&fluid, ""),
        None => key_of(host, stack),
    }
}

// ---- View cells (the terminals' filters, set in the workbench)

/// ViewCellItem.createItemFilter: what the view cells with a partition let through (all of it when none has one).
pub(crate) fn view_filter(cells: &[ItemStack], items: Vec<(AeKey, i64)>) -> Vec<(AeKey, i64)> {
    let filters: Vec<BusFilter> = cells
        .iter()
        .filter(|c| sid(c) == "ae2:view_cell")
        .map(|c| {
            let up = cell_upgrades(c);
            BusFilter { keys: cell_config(c), fuzzy: up.fuzzy, inverted: up.inverter, mode: cell_fuzzy(c), ..BusFilter::default() }
        })
        .filter(|f| !f.keys.is_empty())
        .collect();
    if filters.is_empty() {
        return items;
    }
    items.into_iter().filter(|(k, _)| filters.iter().any(|f| f.allows(k))).collect()
}

// ---- Menu buttons

/// A part screen's button (`menu_button`): its toolbar settings and ghost cells.
pub(crate) fn menu_button(host: &mut dyn ServerHost, player: u128, pos: Pos, block: &str, id: i32, fields: &mut Fields, carried: &Option<ItemStack>) {
    if id < 0 || !storage::rate_ok(player) {
        return;
    }
    let Some((at, viewed, _)) = storage::viewer_for_button(&*host, player) else { return };
    if at != pos || viewed != block {
        return;
    }
    let Some(k) = kind(block) else { return };
    if k == Kind::Workbench {
        workbench_button(&*host, fields, id, carried);
        workbench_tick(&*host, fields);
        return;
    }
    if id >= GHOST {
        let cell = ((id - GHOST) >> 3) as usize;
        let action = (id - GHOST) & 7;
        let (n, open) = config_cells(block, fields);
        if cell >= open.min(n) {
            return;
        }
        let mut cells = ghosts(&fields.nbt, n);
        // An interface's config keeps amounts, and a specialized bus's that asks for them.
        let amounts = k == Kind::Interface || bus_logic(block).is_some_and(|l| l.config_amounts());
        match (action, carried) {
            // Wheel over a config with amounts: one more or less.
            (2 | 3, _) if amounts => {
                if let Some((_, a)) = cells[cell].as_mut() {
                    *a = if action == 2 { *a + 1 } else { (*a - 1).max(1) };
                }
            }
            (2 | 3, _) => return,
            (0 | 1, Some(st)) => {
                let key = ghost_key(&*host, st);
                let amount = if !amounts {
                    1
                } else if key.key_type() == KeyType::Fluids {
                    1000
                } else if action == 1 {
                    // A right-click adds one of it (or starts at one).
                    match &cells[cell] {
                        Some((k, a)) if *k == key => a + 1,
                        _ => 1,
                    }
                } else {
                    i64::from(st.count())
                };
                cells[cell] = Some((key, amount));
            }
            (1, None) if amounts => {
                // A right-click with nothing: one less, cleared at none.
                if let Some((_, a)) = cells[cell].as_mut() {
                    *a -= 1;
                }
                if cells[cell].as_ref().is_some_and(|(_, a)| *a <= 0) {
                    cells[cell] = None;
                }
            }
            _ => cells[cell] = None,
        }
        if k == Kind::Interface
            && multiplier(block) > 1
            && let Some((key, a)) = cells[cell].as_mut()
        {
            *a = (*a).min(stock_limit(&*host, block, key));
        }
        crate::util::debug(&format!("part {block}: ghost cell {cell} action {action} -> {:?}", cells[cell].as_ref().map(|(k, a)| (crate::util::pos_text(pos), format!("{k:?}"), *a))));
        set_ghosts(&mut fields.nbt, &cells);
        return;
    }
    let back = id & BACK != 0;
    let cycle = |fields: &mut Fields, key: &str, n: i64| {
        let v = nbt_i64(&fields.nbt, key);
        set_nbt_i64(&mut fields.nbt, key, if back { (v + n - 1) % n } else { (v + 1) % n });
    };
    match id & !BACK {
        BTN_REDSTONE => cycle(fields, "redstone", 3),
        BTN_SCHEDULE => cycle(fields, "schedule", 3),
        BTN_CRAFT_ONLY => cycle(fields, "craft_only", 2),
        BTN_FUZZY => cycle(fields, "fuzzy", 5),
        BTN_REPORT => cycle(fields, "report_all", 2),
        BTN_EXTRACT_FILTER => cycle(fields, "no_extract_filter", 2),
        BTN_ACCESS => cycle(fields, "access", 3),
        BTN_PLACE => cycle(fields, "drop_items", 2),
        BTN_EMIT_MODE => cycle(fields, "below", 2),
        BTN_CRAFT_RS if k == Kind::LevelEmitter && cards(block, fields, "ae2:crafting_card") > 0 => cycle(fields, "craft_redstone", 2),
        BTN_CLEAR => {
            // StorageBusMenu.clear: the config and the settings.
            let (n, _) = config_cells(block, fields);
            set_ghosts(&mut fields.nbt, &vec![None; n]);
            for k in ["access", "no_extract_filter", "report_all", "fuzzy"] {
                fields.nbt.remove(&java(k));
            }
        }
        BTN_PARTITION if k == Kind::StorageBus => {
            // StorageBusMenu.partition: the config becomes what the container holds now.
            let Some(level) = here(&*host) else { return };
            let f = facing(&*host, level, pos);
            let (target, face) = (add(pos, f), dir_of(neg(f)));
            // What the container holds, by key (a precise bus's partition takes the amounts too).
            let mut held: Vec<(AeKey, i64)> = Vec::new();
            let mut add_held = |key: AeKey, n: i64| match held.iter_mut().find(|(k, _)| *k == key) {
                Some((_, total)) => *total += n,
                None => held.push((key, n)),
            };
            if let Some(h) = level.capability(host, &ITEMS, target, Some(face)) {
                for i in 0..h.size(host) {
                    if let Some(r) = h.resource(host, i).filter(|_| h.amount(host, i) > 0) {
                        add_held(key_of(&*host, r.as_stack()), i64::from(h.amount(host, i)));
                    }
                }
            }
            if let Some(h) = level.capability(host, &FLUIDS, target, Some(face)) {
                for i in 0..h.size(host) {
                    if let Some(id) = h.resource(host, i).filter(|_| h.amount(host, i) > 0).and_then(|r| fluid_id(&*host, &r)) {
                        add_held(AeKey::fluid(&id, ""), i64::from(h.amount(host, i)));
                    }
                }
            }
            let amounts = bus_logic(block).is_some_and(|l| l.config_amounts());
            let (n, open) = config_cells(block, fields);
            let mut cells: Vec<Option<(AeKey, i64)>> = held.into_iter().take(open).map(|(k, total)| Some((k, if amounts { total } else { 1 }))).collect();
            cells.resize(n, None);
            set_ghosts(&mut fields.nbt, &cells);
        }
        _ => {}
    }
}

/// The longest `set <key>\n<value>` line, and the longest value (a specialized part's text setting).
const SET_LINE_MAX: usize = 320;
const SET_VALUE_MAX: usize = 256;

/// A message from a client on `ae2:part`: the level typed into an emitter's screen (`level <n>`), or a text setting of
/// a specialized part (`set <key>\n<value>`), for the part the player has open, in reach.
pub(crate) fn from_client(host: &mut dyn ServerHost, player: u128, data: &[u8]) {
    if data.len() > SET_LINE_MAX || !storage::rate_ok(player) {
        return;
    }
    if let Some(rest) = data.strip_prefix(b"set ") {
        return set_setting(host, player, rest);
    }
    if data.len() > 64 {
        return;
    }
    let text = String::from_utf8_lossy(data);
    let Some(n) = text.strip_prefix("level ").and_then(|n| n.trim().parse::<i64>().ok()) else { return };
    let Some((pos, block, _)) = storage::viewer_for_button(&*host, player) else { return };
    if !matches!(kind(&block), Some(Kind::LevelEmitter | Kind::EnergyEmitter)) {
        return;
    }
    let dim = host.dimension();
    with_state(|s| s.levels.insert((dim, pos), n.clamp(0, i64::MAX / 2)));
    // A hosted emitter's block entity is its cable bus.
    crate::ticks::wake(dim, crate::util::real(pos));
}

/// A `set` line's key and value (the line after `set `): a value of at most `SET_VALUE_MAX` bytes with no newline.
fn parse_set(rest: &[u8]) -> Option<(&str, &str)> {
    let (key, value) = std::str::from_utf8(rest).ok()?.split_once('\n')?;
    (value.len() <= SET_VALUE_MAX && !value.contains('\n')).then_some((key, value))
}

/// `set <key>\n<value>`: a declared setting of the part the player has open, written at the part's next tick.
fn set_setting(host: &mut dyn ServerHost, player: u128, rest: &[u8]) {
    let Some((key, value)) = parse_set(rest) else { return };
    let Some((pos, block, _)) = storage::viewer_for_button(&*host, player) else { return };
    if !crate::api::hosts::setting_declared(&block, key) {
        return;
    }
    if crate::storage::remote_setting(player, key, value) {
        return;
    }
    let dim = host.dimension();
    queue_setting(dim, pos, key, value);
    crate::ticks::wake(dim, crate::util::real(pos));
}

fn queue_setting(dim: &'static str, pos: Pos, key: &str, value: &str) {
    with_state(|s| {
        let queue = s.settings.entry((dim, pos)).or_default();
        queue.retain(|(k, _)| k != key);
        queue.push((key.to_owned(), value.to_owned()));
    });
}

/// The settings typed into the part's screen since its last tick, into its nbt (`x:<key>`, as `PartView::setting` reads).
pub(crate) fn apply_settings(dim: &'static str, pos: Pos, fields: &mut Fields) {
    for (key, value) in with_state(|s| s.settings.remove(&(dim, pos))).unwrap_or_default() {
        fields.nbt.insert(java(&format!("x:{key}")), Tag::String(java(&value)));
    }
}

// ---- The level's tick end

pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = host.dimension();
    // What storage buses' containers wouldn't take after all, back into the network.
    let back: Vec<(&'static str, Pos, AeKey, i64)> = with_state(|s| {
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.leftovers).into_iter().partition(|l| l.0 == dim);
        s.leftovers = rest;
        here
    });
    for (_, bus, key, n) in back {
        let stored = storage::insert(host, Scope::Grid(bus), None, &key, n);
        if stored < n {
            // Nowhere for it: at the bus.
            if let Some(s) = stack_of(&*host, &key, (n - stored).min(i64::from(u32::MAX)) as u32) {
                let bus = real(bus);
                let _ = level.spawn_item(host, f64::from(bus[0]) + 0.5, f64::from(bus[1]) + 0.5, f64::from(bus[2]) + 0.5, s, 10);
            }
        }
    }
    // Redstone changed: the neighbours read it again.
    let updates: Vec<Pos> = with_state(|s| {
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.updates).into_iter().partition(|u| u.0 == dim);
        s.updates = rest;
        here.into_iter().map(|u| u.1).collect()
    });
    for p in updates {
        let p = real(p);
        if let Some(state) = level.block_state(&*host, p) {
            let _ = level.update_neighbors(host, p, state, NeighbourUpdate::Neighbours);
        }
    }
    stream(host, level);
}

/// Each part screen's viewer gets its config when it changed (`ae2:part`): `#part`, then `g <cell> <amount> <key>`
/// lines, `level <n>`, `s <key> <value>` (a specialized part's text settings), `target <block>` (what a storage bus is on).
fn stream(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = host.dimension();
    // Sent again every second: a config that reached the client before its screen did (or as the menu's screen
    // reopened, which clears the client's copy) would otherwise never show until it changed.
    if net_tick(dim) % 20 == 0 {
        with_state(|s| s.sent.clear());
    }
    let viewers: Vec<(u128, Pos, String)> =
        storage::with_store(|s| s.viewers.iter().filter(|(_, v)| v.dim == dim && has_screen(&v.block)).map(|(u, v)| (*u, v.pos, v.block.clone())).collect());
    for (player, pos, block) in viewers {
        let Some(nbt) = crate::bus::nbt_at(&*host, level, pos) else {
            debug(&format!("part stream: no nbt for {block} at {pos:?}"));
            continue;
        };
        let mut text = format!("#part {block}\n");
        if block == "ae2:cell_workbench" {
            text.push_str(&workbench_ghost_lines(&nbt));
        } else {
            for (i, c) in ghosts(&nbt, 63).iter().enumerate() {
                if let Some((k, n)) = c {
                    text.push_str(&format!("g {i} {n} {}\n", key_to_string(k)));
                }
            }
        }
        text.push_str(&format!("level {}\n", nbt_i64(&nbt, "level")));
        if let Some(logic) = bus_logic(&block) {
            for key in logic.settings() {
                if let Some(Tag::String(v)) = nbt.get(&java(&format!("x:{key}"))) {
                    text.push_str(&format!("s {key} {}\n", v.to_string_lossy()));
                }
            }
        }
        if base_of(&block) == "ae2:storage_bus" {
            let target = add(pos, facing(&*host, level, pos));
            text.push_str(&format!("target {}\n", crate::net::block_id(&*host, level, target)));
        }
        if is_oversize(&block) {
            text.push_str(&stock_lines(&nbt, crate::api::hosts::interface_slots(&block)));
        } else if kind(&block) == Some(Kind::Interface) {
            text.push_str(&crate::iface_fluids::stream_lines(&*host, level, pos));
        }
        send_config(host, player, &text);
    }
}

fn workbench_ghost_lines(nbt: &Compound) -> String {
    wb_config(nbt).iter().enumerate().filter(|(_, k)| !k.is_empty()).map(|(i, k)| format!("g {i} 1 {k}\n")).collect()
}

/// The portable workbench's pane for its screen, as a block workbench's is streamed.
pub(crate) fn send_workbench_config(host: &mut dyn ServerHost, player: u128, nbt: &Compound) {
    let text = format!("#part ae2:cell_workbench\n{}level 0\n", workbench_ghost_lines(nbt));
    send_config(host, player, &text);
}

/// A `#part` message to `player`'s screen, when it differs from the last one sent.
fn send_config(host: &mut dyn ServerHost, player: u128, text: &str) {
    let hash = {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        text.hash(&mut h);
        h.finish()
    };
    if with_state(|s| s.sent.get(&player) == Some(&hash)) {
        return;
    }
    let sent = crate::util::send_to_player(host, player, NET_PART, text.as_bytes());
    if sent.is_err() {
        debug(&format!("part stream: send to {player:x} failed: {sent:?}"));
    }
    if sent.is_ok() {
        debug(&format!("part stream: {}, {} ghost lines", text.lines().next().unwrap_or(""), text.lines().filter(|l| l.starts_with("g ")).count()));
        with_state(|s| s.sent.insert(player, hash));
    }
}

/// A part screen opened: its config goes again.
pub(crate) fn opened(player: u128) {
    with_state(|s| {
        s.sent.remove(&player);
    });
}

#[cfg(test)]
mod slot_rule_tests {
    use super::*;
    use crate::api::hosts::{HostKind, HostSpec};

    fn takes(menu: &str, slot: usize, card: &str) -> bool {
        let (mut may_place, mut max_stack) = (true, 64);
        slot_rules_id(menu, slot, card, &mut may_place, &mut max_stack);
        may_place
    }

    fn variant(id: &'static str, kind: HostKind, cards: &'static [(&'static str, usize)]) {
        crate::api::hosts::record_host(HostSpec::new(id, kind).with_menu(id).with_extra_cards(cards)).expect("record variant");
    }

    #[test]
    fn variant_menus_enforce_their_own_card_limits() {
        variant("test_ext:slot_rules_plane", HostKind::FormationPlane, &[("ae2:speed_card", 4), ("ae2:capacity_card", 5)]);
        variant("test_ext:slot_rules_tag_bus", HostKind::StorageBus, &[("ae2:inverter_card", 1), ("ae2:capacity_card", 0), ("ae2:fuzzy_card", 0)]);
        variant("test_ext:slot_rules_emitter", HostKind::LevelEmitter, &[("ae2:fuzzy_card", 1), ("ae2:crafting_card", 0)]);
        variant("test_ext:slot_rules_export", HostKind::ExportBus, &[("ae2:speed_card", 4), ("ae2:crafting_card", 0), ("ae2:capacity_card", 0)]);

        assert!(takes("test_ext:slot_rules_plane", 0, "ae2:speed_card"));
        assert!(!takes("ae2:storage_bus", 0, "ae2:speed_card"));
        assert!(!takes("test_ext:slot_rules_tag_bus", 0, "ae2:capacity_card"));
        assert!(takes("test_ext:slot_rules_tag_bus", 0, "ae2:inverter_card"));
        assert!(takes("ae2:storage_bus", 0, "ae2:capacity_card"));
        assert!(takes("test_ext:slot_rules_emitter", 1, "ae2:fuzzy_card"));
        assert!(!takes("test_ext:slot_rules_emitter", 1, "ae2:crafting_card"));
        assert!(takes("ae2:level_emitter", 1, "ae2:crafting_card"));
        assert!(takes("test_ext:slot_rules_export", 0, "ae2:speed_card"));
        assert!(!takes("test_ext:slot_rules_export", 0, "ae2:crafting_card"));
        assert!(!takes("test_ext:slot_rules_export", 0, "ae2:capacity_card"));
    }

    #[test]
    fn custom_interface_menu_enforces_upgrade_slot_rules() {
        let spec = HostSpec::new("test_ext:slot_rules_interface", HostKind::Interface { slots: 36 })
            .with_menu("test_ext:slot_rules_interface");
        crate::api::hosts::record_host(spec).expect("record test interface");

        let (mut may_place, mut max_stack) = (true, 64);
        slot_rules_id("test_ext:slot_rules_interface", 36, "ae2:fuzzy_card", &mut may_place, &mut max_stack);
        assert!(may_place);
        assert_eq!(max_stack, 1);

        let (mut may_place, mut max_stack) = (true, 64);
        slot_rules_id("test_ext:slot_rules_interface", 36, "minecraft:stone", &mut may_place, &mut max_stack);
        assert!(!may_place);
        assert_eq!(max_stack, 1);

        let (mut may_place, mut max_stack) = (true, 64);
        slot_rules_id("test_ext:slot_rules_interface", 35, "minecraft:stone", &mut may_place, &mut max_stack);
        assert!(may_place);
        assert_eq!(max_stack, 64);
    }
}

#[cfg(test)]
mod bus_logic_tests {
    use super::*;
    use crate::api::hosts::{register_bus_logic, BusLogic, HostKind, HostSpec};

    fn register(id: &'static str, kind: HostKind, logic: &'static dyn BusLogic) {
        crate::api::hosts::record_host(HostSpec::new(id, kind)).expect("record test host");
        register_bus_logic(id, logic).expect("register test logic");
    }

    struct Cells;
    impl BusLogic for Cells {
        fn config_cells(&self, capacity: usize) -> Option<(usize, usize)> {
            Some((63, (18 + 9 * capacity).min(63)))
        }
        fn config_amounts(&self) -> bool {
            true
        }
        fn settings(&self) -> &'static [&'static str] {
            &["oreExp"]
        }
    }

    /// Emits from 10 up and stays on until under 5.
    struct Hysteresis;
    impl BusLogic for Hysteresis {
        fn emits(&self, _part: &crate::api::hosts::PartView<'_>, held: i64, was_on: bool) -> Option<bool> {
            Some(if was_on { held >= 5 } else { held >= 10 })
        }
    }

    /// `config - stored` inserts only, and nothing extractable below 3.
    struct Precise(i64);
    impl KeyRule for Precise {
        fn is_empty(&self) -> bool {
            false
        }
        fn allows(&self, _: &dyn Host, _: &AeKey) -> bool {
            true
        }
        fn insert_cap(&self, _: &AeKey, stored: i64) -> i64 {
            (self.0 - stored).max(0)
        }
        fn shows(&self, _: &AeKey, stored: i64) -> bool {
            stored >= 3
        }
    }

    struct Empty;
    impl KeyRule for Empty {
        fn is_empty(&self) -> bool {
            true
        }
        fn allows(&self, _: &dyn Host, _: &AeKey) -> bool {
            false
        }
    }

    fn stick() -> AeKey {
        AeKey::item("minecraft:stick", "", 0, 0)
    }

    #[test]
    fn empty_registry_keeps_ae2s_answers() {
        let fields = Fields::default();
        assert_eq!(config_cells("ae2:storage_bus", &fields), (63, 18));
        assert_eq!(config_cells("ae2:import_bus", &fields), (9, 1));
        assert_eq!(config_cells("ae2:level_emitter", &fields), (1, 1));
        assert!(is_signal_block("ae2:level_emitter") && is_signal_block("ae2:redstone_p2p_tunnel"));
        assert!(!is_signal_block("ae2:storage_bus"));
        let filter = BusFilter { keys: vec![stick()], ..BusFilter::default() };
        assert!(filter.rule.is_none() && filter.allows(&stick()) && !filter.allows(&AeKey::item("minecraft:dirt", "", 0, 0)));
        assert!(filter.prefers(&stick()));
        assert_eq!(filter.insert_cap(&stick(), 7), i64::MAX);
        assert!(filter.shows(&stick(), 0));
        assert!(BusFilter::default().allows(&stick()));
    }

    #[test]
    fn a_logics_config_cells_replace_ae2s() {
        register("test_ext:eae3_cells", HostKind::StorageBus, &Cells);
        let fields = Fields::default();
        assert_eq!(config_cells("test_ext:eae3_cells", &fields), (63, 18));
        assert_eq!(Cells.config_cells(1), Some((63, 27)));
        assert_eq!(Cells.config_cells(5), Some((63, 63)));
        assert_eq!(kind("test_ext:eae3_cells"), Some(Kind::StorageBus));
        assert_eq!(upgrade_slots("test_ext:eae3_cells"), (0, 5));
    }

    #[test]
    fn a_rule_caps_inserts_and_hides_keys() {
        let filter = BusFilter { rule: Some(Arc::new(Precise(10))), ..BusFilter::default() };
        assert_eq!(filter.insert_cap(&stick(), 0), 10);
        assert_eq!(filter.insert_cap(&stick(), 4), 6);
        assert_eq!(filter.insert_cap(&stick(), 10), 0);
        assert!(!filter.shows(&stick(), 2));
        assert!(filter.shows(&stick(), 3));
    }

    #[test]
    fn a_rule_filters_through_the_storage_calls_host_only() {
        // An empty rule passes everything, as AE2's empty config; a rule asks the host, which an idle thread has not.
        let empty = BusFilter { rule: Some(Arc::new(Empty)), ..BusFilter::default() };
        assert!(empty.allows(&stick()));
        assert!(!empty.prefers(&stick()));
        let ruled = BusFilter { rule: Some(Arc::new(Precise(10))), ..BusFilter::default() };
        assert!(!ruled.allows(&stick()));
        assert!(!ruled.prefers(&stick()));
        let inverted = BusFilter { inverted: true, ..ruled };
        assert!(inverted.allows(&stick()));
    }

    #[test]
    fn a_stock_step_moves_the_deficit_within_the_run() {
        assert_eq!(stock_want(64, 64, 8, 1), 0);
        assert_eq!(stock_want(64, 100, 8, 1), 0);
        assert_eq!(stock_want(64, 54, 8, 1), 8);
        assert_eq!(stock_want(64, 54, 64, 1), 10);
        assert_eq!(stock_want(64, 0, 0, 1), 0);
        assert_eq!(stock_want(5000, 1000, 2, 1000), 2000);
        assert_eq!(stock_want(i64::MAX, 0, i64::MAX, 1000), i64::MAX);
    }

    #[test]
    fn an_excess_step_never_takes_the_container_below_keep() {
        assert_eq!(excess_want(64, 64, 8, 1), 0);
        assert_eq!(excess_want(10, 64, 8, 1), 0);
        assert_eq!(excess_want(80, 64, 8, 1), 8);
        assert_eq!(excess_want(70, 64, 64, 1), 6);
        assert_eq!(excess_want(70, -5, 64, 1), 64);
        assert_eq!(excess_want(3000, 1000, 1, 1000), 1000);
    }

    #[test]
    fn card_slots_follow_the_host_spec() {
        use crate::api::hosts::{record_host, HostKind, HostSpec};
        assert_eq!(upgrade_slots("ae2:export_bus"), (0, 5));
        assert_eq!(menu_of("ae2:import_bus"), Some(("ae2:io_bus", 5)));
        record_host(HostSpec::new("tparts:eight_slot_bus", HostKind::ExportBus).with_menu("tparts:eight_slot_bus").with_card_slots(8)).unwrap();
        assert_eq!(upgrade_slots("tparts:eight_slot_bus"), (0, 8));
        assert_eq!(menu_of("tparts:eight_slot_bus"), Some(("ae2:io_bus", 8)));
        record_host(HostSpec::new("tparts:six_slot_storage", HostKind::StorageBus).with_menu("tparts:six_slot_storage").with_card_slots(6)).unwrap();
        assert_eq!(upgrade_slots("tparts:six_slot_storage"), (0, 6));
        let fields = Fields::default();
        assert_eq!(config_cells("tparts:eight_slot_bus", &fields), (9, 1));
    }

    #[test]
    fn a_batch_moves_whole_multiples_only() {
        // Less than one batch fits: nothing.
        assert_eq!(batch_amount(64, false, 40, 1000), 0);
        assert_eq!(batch_amount(64, true, 1000, 63), 0);
        // One batch, however much more is there.
        assert_eq!(batch_amount(64, false, 1000, 1000), 64);
        // 3.5 batches in the network: three.
        assert_eq!(batch_amount(64, true, 224, 1000), 192);
        // The target takes 2.5: two.
        assert_eq!(batch_amount(64, true, 1000, 160), 128);
        assert_eq!(batch_amount(0, true, 1000, 1000), 0);
    }

    #[test]
    fn set_lines_are_checked() {
        assert_eq!(parse_set(b"oreExp\nc:ingots"), Some(("oreExp", "c:ingots")));
        assert_eq!(parse_set(b"oreExp\n"), Some(("oreExp", "")));
        assert_eq!(parse_set(b"oreExp"), None);
        assert_eq!(parse_set(b"oreExp\nc:ingots\nmore"), None);
        let at_limit = format!("oreExp\n{}", "a".repeat(SET_VALUE_MAX));
        assert!(parse_set(at_limit.as_bytes()).is_some());
        let over = format!("oreExp\n{}", "a".repeat(SET_VALUE_MAX + 1));
        assert_eq!(parse_set(over.as_bytes()), None);
        assert_eq!(parse_set(&[b'k', b'\n', 0xFF]), None);
        // Only a declared setting of the open part is queued (`from_client` checks it before `queue_setting`).
        register("test_ext:eae3_settings", HostKind::StorageBus, &Cells);
        assert!(crate::api::hosts::setting_declared("test_ext:eae3_settings", "oreExp"));
        assert!(!crate::api::hosts::setting_declared("test_ext:eae3_settings", "modid"));
        assert!(!crate::api::hosts::setting_declared("ae2:storage_bus", "oreExp"));
    }

    #[test]
    fn queued_settings_land_in_the_nbt() {
        let mut fields = Fields::default();
        let pos = [3, 64, -2];
        queue_setting("test:dim", pos, "oreExp", "c:ingots");
        queue_setting("test:dim", pos, "oreExp", "c:gems");
        queue_setting("test:dim", pos, "oreExp2", "c:dusts");
        apply_settings("test:dim", [0, 0, 0], &mut fields);
        assert_eq!(crate::api::hosts::part_view("ae2:storage_bus", &fields).setting("oreExp"), None);
        apply_settings("test:dim", pos, &mut fields);
        let view = crate::api::hosts::part_view("ae2:storage_bus", &fields);
        assert_eq!(view.setting("oreExp").as_deref(), Some("c:gems"));
        assert_eq!(view.setting("oreExp2").as_deref(), Some("c:dusts"));
        // Written once.
        let mut again = Fields::default();
        apply_settings("test:dim", pos, &mut again);
        assert_eq!(crate::api::hosts::part_view("ae2:storage_bus", &again).setting("oreExp"), None);
    }

    #[test]
    fn emit_on_round_trips() {
        let mut fields = Fields::default();
        let block = "ae2:level_emitter";
        let held_then = |fields: &mut Fields, held: i64, active: bool| emit_decision(&Hysteresis, block, fields, held, active);
        assert_eq!(held_then(&mut fields, 7, true), Some(false));
        assert_eq!(held_then(&mut fields, 10, true), Some(true));
        assert_eq!(nbt_i64(&fields.nbt, "emit_on"), 1);
        // On, it stays on above the lower value.
        assert_eq!(held_then(&mut fields, 7, true), Some(true));
        assert_eq!(held_then(&mut fields, 4, true), Some(false));
        assert_eq!(nbt_i64(&fields.nbt, "emit_on"), 0);
        assert_eq!(held_then(&mut fields, 7, true), Some(false));
        // Without a channel it is off, and remembers that.
        held_then(&mut fields, 10, true);
        assert_eq!(held_then(&mut fields, 10, false), Some(false));
        assert_eq!(nbt_i64(&fields.nbt, "emit_on"), 0);
    }

    #[test]
    fn registered_parts_signal_as_their_base() {
        register("test_ext:eae3_emitter", HostKind::LevelEmitter, &Hysteresis);
        assert!(is_signal_block("test_ext:eae3_emitter"));
        assert_eq!(kind("test_ext:eae3_emitter"), Some(Kind::LevelEmitter));
        assert_eq!(upgrade_slots("test_ext:eae3_emitter"), (1, 1));
    }
}

#[cfg(test)]
mod oversize_tests {
    use super::*;
    use crate::api::hosts::{record_host, HostKind, HostSpec};

    fn cobble() -> AeKey {
        AeKey::item("minecraft:cobblestone", "", 0, 0)
    }

    fn water() -> AeKey {
        AeKey::fluid("minecraft:water", "")
    }

    fn over() -> &'static str {
        let spec = HostSpec::new("test_over:core_iface", HostKind::Interface { slots: 36 }).with_menu("test_over:core_iface").with_stack_multiplier(16);
        record_host(spec).expect("record oversize test interface");
        "test_over:core_iface"
    }

    #[test]
    fn slot_capacity_is_the_base_times_the_multiplier() {
        assert_eq!(slot_cap(&cobble(), 64, 16), 1024);
        assert_eq!(slot_cap(&AeKey::item("minecraft:ender_pearl", "", 0, 0), 16, 16), 256);
        assert_eq!(slot_cap(&water(), i64::MAX, 16), 64_000);
        // AE2's interface: a stack, four buckets.
        assert_eq!(slot_cap(&cobble(), 64, 1), 64);
        assert_eq!(slot_cap(&water(), 64, 1), 4000);
        assert_eq!(slot_cap(&cobble(), 64, 0), 64);
    }

    #[test]
    fn slot_capacity_saturates() {
        assert_eq!(slot_cap(&cobble(), i64::MAX, 16), i64::MAX);
        assert_eq!(slot_cap(&cobble(), 64, u32::MAX), 64 * i64::from(u32::MAX));
        assert_eq!(slot_cap(&water(), 64, u32::MAX), 4000 * i64::from(u32::MAX));
        assert_eq!(slot_cap(&cobble(), 0, 16), 16);
    }

    #[test]
    fn only_a_multiplier_above_one_is_oversize() {
        assert_eq!(multiplier("ae2:interface"), 1);
        assert!(!is_oversize("ae2:interface"));
        assert!(!is_oversize("ae2:cable_interface"));
        assert!(!is_oversize("ae2:import_bus"));
        let block = over();
        assert_eq!(multiplier(block), 16);
        assert!(is_oversize(block));
    }

    #[test]
    fn container_slots_take_nothing_with_a_multiplier() {
        let block = over();
        let (mut may_place, mut max_stack) = (true, 64);
        slot_rules_id(block, 3, "minecraft:stone", &mut may_place, &mut max_stack);
        assert!(!may_place);
        // The card slot after the stored ones still takes its cards.
        let (mut may_place, mut max_stack) = (true, 64);
        slot_rules_id(block, 36, "ae2:fuzzy_card", &mut may_place, &mut max_stack);
        assert!(may_place);
        assert_eq!(max_stack, 1);
        // AE2's own interface keeps its slots as they were.
        let (mut may_place, mut max_stack) = (true, 64);
        slot_rules_id("ae2:interface", 3, "minecraft:stone", &mut may_place, &mut max_stack);
        assert!(may_place);
        assert_eq!(max_stack, 64);
    }

    #[test]
    fn the_stock_round_trips_through_nbt() {
        let mut nbt = Compound::new();
        let mut cells: Vec<Stock> = vec![None; 36];
        cells[0] = Some((cobble(), 1024));
        cells[7] = Some((water(), 64_000));
        cells[35] = Some((AeKey::item("minecraft:stick", "", 0, 0), 3));
        write_stock(&mut nbt, &cells);
        assert_eq!(read_stock(&nbt, 36), cells);
        // Slots past what a block has are not read; ones the save lacks are empty.
        assert_eq!(read_stock(&nbt, 8), cells[..8]);
        assert_eq!(read_stock(&nbt, 40)[36..], vec![None; 4]);
        let Some(Tag::List(list)) = nbt.get(&java("oversize")) else { panic!("no oversize list") };
        assert_eq!(list.len(), 36);
        // An amount past what an int holds is kept whole.
        cells[1] = Some((cobble(), 5_000_000_000));
        write_stock(&mut nbt, &cells);
        assert_eq!(read_stock(&nbt, 36)[1], cells[1]);
    }

    #[test]
    fn an_empty_stock_leaves_no_tag_and_junk_reads_empty() {
        let mut nbt = Compound::new();
        write_stock(&mut nbt, &vec![None; 36]);
        assert!(!nbt.contains_key(&java("oversize")));
        write_stock(&mut nbt, &[Some((cobble(), 5))]);
        assert!(nbt.contains_key(&java("oversize")));
        write_stock(&mut nbt, &[None]);
        assert!(!nbt.contains_key(&java("oversize")));
        let mut junk = Compound::new();
        let mut zero = Compound::new();
        zero.insert(java("key"), Tag::String(java(&key_to_string(&cobble()))));
        zero.insert(java("amount"), Tag::Long(0));
        let mut bad = Compound::new();
        bad.insert(java("key"), Tag::String(java("")));
        bad.insert(java("amount"), Tag::Int(7));
        let mut legacy = Compound::new();
        legacy.insert(java("key"), Tag::String(java(&key_to_string(&water()))));
        legacy.insert(java("amount"), Tag::Int(7));
        junk.insert(java("oversize"), Tag::List(vec![Tag::Compound(zero), Tag::Compound(bad), Tag::Int(3), Tag::Compound(legacy)]));
        assert_eq!(read_stock(&junk, 4), vec![None, None, None, Some((water(), 7))]);
    }

    #[test]
    fn a_multiplier_of_one_never_touches_the_oversize_tag() {
        // AE2's interface saves its stock as the container's slots and `fluids`: the tag is never written for it, and
        // a stock streamed for it is empty.
        let nbt = Compound::new();
        assert!(read_stock(&nbt, 9).iter().all(Option::is_none));
        assert_eq!(stock_lines(&nbt, 9), "");
        assert!(!is_oversize("ae2:interface"));
    }

    #[test]
    fn stock_lines_name_each_filled_cell() {
        let mut nbt = Compound::new();
        let mut cells: Vec<Stock> = vec![None; 36];
        cells[2] = Some((cobble(), 1024));
        cells[30] = Some((water(), 64_000));
        write_stock(&mut nbt, &cells);
        assert_eq!(stock_lines(&nbt, 36), format!("o 2 1024 {}\no 30 64000 {}\n", key_to_string(&cobble()), key_to_string(&water())));
        assert_eq!(stock_lines(&nbt, 10), format!("o 2 1024 {}\n", key_to_string(&cobble())));
    }

    #[test]
    fn restock_fills_to_the_amount_up_to_the_capacity() {
        let cap = slot_cap(&cobble(), 64, 16);
        let want = |n| Some((cobble(), n));
        // An empty slot takes the amount, at most the capacity.
        assert_eq!(settle(&None, &want(500), cap), (0, 500));
        assert_eq!(settle(&None, &want(5000), cap), (0, 1024));
        assert_eq!(settle(&None, &want(1024), cap), (0, 1024));
        // A part-filled one the rest.
        assert_eq!(settle(&Some((cobble(), 1000)), &want(1024), cap), (0, 24));
        // What is over the amount goes back.
        assert_eq!(settle(&Some((cobble(), 1024)), &want(100), cap), (924, 0));
        // The same slot over its capacity (a smaller multiplier saved before) goes back down to it.
        assert_eq!(settle(&Some((cobble(), 2000)), &want(5000), cap), (976, 0));
        // No config: all of it back; nothing comes in.
        assert_eq!(settle(&Some((cobble(), 300)), &None, cap), (300, 0));
        assert_eq!(settle(&None, &None, cap), (0, 0));
    }

    #[test]
    fn restock_returns_another_key_whole_and_stocks_fluids_by_the_bucket_cap() {
        let cap = slot_cap(&water(), 64, 16);
        assert_eq!(settle(&Some((cobble(), 70)), &Some((water(), 64_000)), cap), (70, 0));
        assert_eq!(settle(&None, &Some((water(), 64_000)), cap), (0, 64_000));
        assert_eq!(settle(&None, &Some((water(), 100_000)), cap), (0, 64_000));
        assert_eq!(settle(&Some((water(), 64_000)), &Some((water(), 1000)), cap), (63_000, 0));
        // AE2's four buckets.
        assert_eq!(settle(&None, &Some((water(), 100_000)), slot_cap(&water(), 64, 1)), (0, 4000));
        // A negative amount or capacity asks for nothing.
        assert_eq!(settle(&None, &Some((water(), -5)), cap), (0, 0));
        assert_eq!(settle(&None, &Some((water(), 5)), -1), (0, 0));
    }

    #[test]
    fn breaking_drops_whole_stacks_of_the_items() {
        let mut nbt = Compound::new();
        let mut cells: Vec<Stock> = vec![None; 36];
        cells[0] = Some((cobble(), 1024 + 70));
        cells[1] = Some((water(), 64_000));
        cells[2] = Some((AeKey::item("minecraft:ender_pearl", "", 0, 0), 16 * 16));
        write_stock(&mut nbt, &cells);
        let max = |k: &AeKey| if k.id() == "minecraft:ender_pearl" { 16 } else { 64 };
        let drops = oversize_drops(&nbt, 36, &max);
        let total = |id: &str| drops.iter().filter(|(k, _)| k.id() == id).map(|(_, n)| i64::from(*n)).sum::<i64>();
        assert_eq!(total("minecraft:cobblestone"), 1094);
        assert_eq!(total("minecraft:ender_pearl"), 256);
        assert_eq!(total("minecraft:water"), 0);
        assert!(drops.iter().all(|(k, n)| *n >= 1 && *n <= max(k)));
        assert_eq!(drops.len(), 18 + 16);
        assert!(oversize_drops(&Compound::new(), 36, &max).is_empty());
    }

    #[test]
    fn a_pipe_fills_a_slot_to_its_capacity_and_empties_it() {
        let cap = slot_cap(&cobble(), 64, 16);
        // A hopper's inserts add up to 1,024, then the slot is full.
        assert_eq!(takes(&None, &cobble(), 64, cap), 64);
        assert_eq!(takes(&Some((cobble(), 1000)), &cobble(), 64, cap), 24);
        assert_eq!(takes(&Some((cobble(), 1024)), &cobble(), 64, cap), 0);
        assert_eq!(takes(&Some((cobble(), 5000)), &cobble(), 64, cap), 0);
        assert_eq!(takes(&None, &cobble(), 5000, cap), 1024);
        // Another key in the slot refuses; fluids go to 64,000.
        assert_eq!(takes(&Some((water(), 10)), &cobble(), 64, cap), 0);
        assert_eq!(takes(&Some((water(), 63_000)), &water(), 5000, slot_cap(&water(), 64, 16)), 1000);
        // Extraction takes what is there of that key, at most what was asked.
        assert_eq!(gives(&Some((cobble(), 1024)), &cobble(), 64), 64);
        assert_eq!(gives(&Some((cobble(), 10)), &cobble(), 64), 10);
        assert_eq!(gives(&Some((cobble(), 10)), &water(), 64), 0);
        assert_eq!(gives(&None, &cobble(), 64), 0);
    }

    #[test]
    fn an_aborted_transaction_puts_the_pending_stock_back() {
        let pending = Pending::default();
        assert_eq!(pending.snapshot(), None);
        let first = pending.snapshot();
        *pending.cells() = Some(vec![Some((cobble(), 10))]);
        // A nested frame snapshots what the outer one made, and an abort restores exactly that.
        let outer = pending.snapshot();
        *pending.cells() = Some(vec![Some((cobble(), 99))]);
        pending.restore(outer);
        assert_eq!(pending.snapshot(), Some(vec![Some((cobble(), 10))]));
        pending.restore(first);
        assert_eq!(pending.snapshot(), None);
    }
}
