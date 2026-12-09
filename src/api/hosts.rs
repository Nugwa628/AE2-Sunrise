//! Host registration (lane s0-seam-hosts; docs/addon-api.md, seam 4).
//!
//! An addon's own blocks and items that AE2 runs as variants of its own hosts: a pattern provider or interface with
//! N slots (ExtendedAE's extended ones, AdvancedAE's), a bus part that moves faster or takes other cards, a storage
//! cell AE2 doesn't make (an infinity cell), crafting CPU blocks (AdvancedAE's quantum computer parts), and a
//! processing pattern that carries more than AE2's (AdvancedAE's directional pattern). The addon registers its blocks
//! and items itself (models, loot, recipes, names); these calls, made from the addon's `register` hook with its own
//! `Registrar`, give them AE2's block entity Part, storage, capabilities and part placement, and tell AE2's code what
//! each one is a variant of. AE2's code then runs them as its own: the same network node, ticks, screens and saves.
//!
//! A variant's menu: with AE2's slot count (9) it opens AE2's own screen; with another count the addon names its own
//! menu and draws it with `menu`'s helpers (AE2's button ids and slot layout stay the same).
//!
//! Mirrors: `appeng.helpers.patternprovider.PatternProviderLogicHost` and `PatternProviderLogic(IManagedGridNode,
//! host, patternInventorySize)`, `appeng.helpers.InterfaceLogicHost`, `appeng.api.parts.PartModels` /
//! `appeng.items.parts.PartItem`, `appeng.api.upgrades.Upgrades.add`, `appeng.api.storage.cells.ICellHandler` /
//! `StorageCells.addCellHandler` / `StorageCell`, `appeng.blockentity.crafting.CraftingBlockEntity` /
//! `ICraftingUnitType` (getStorageBytes, getAcceleratorThreads), `appeng.me.cluster.implementations.CraftingCPUCalculator`
//! (the cluster rule), `appeng.api.crafting.PatternDetailsHelper.registerDecoder` / `IPatternDetailsDecoder`
//! (a pattern item AE2 decodes), `appeng.api.crafting.IPatternDetails.pushInputsToExternalInventory` (where inputs go),
//! `appeng.me.cluster.IAEMultiBlock` / `appeng.me.cluster.MBCalculator` / `appeng.api.networking.GridFlags.MULTIBLOCK`
//! (a multiblock on one channel) and `appeng.api.networking.crafting.ICraftingProvider` (an assembler matrix's cores).
//! Amendment aae3's mirrors are in docs/addon-api.md §12.
//! API 1.6: `appeng.parts.reporting.CraftingTerminalPart`, `appeng.items.tools.powered.WirelessTerminalItem`.

use super::{Actionable, AeKey, ApiError, Pos};
use crate::core::{BasicCellInventory, CellState, CellType, KeyCounter};
use mod_api::{BlockClick, BlockKey, ClientHost, Compound, Direction, Host, ItemStack, LevelRef, Registrar, ServerHost};
use std::sync::Mutex;

static HOSTS: Mutex<Vec<HostSpec>> = Mutex::new(Vec::new());
static PART_USES: Mutex<Vec<(&'static str, PartUseFn)>> = Mutex::new(Vec::new());
static ADVANCED_BLOCKS: Mutex<Vec<(BlockKey, &'static str)>> = Mutex::new(Vec::new());
static CPU_BLOCKS: Mutex<Vec<(&'static str, CpuRole)>> = Mutex::new(Vec::new());
static CELL_HANDLERS: Mutex<Vec<&'static dyn CellHandler>> = Mutex::new(Vec::new());
static MATRIX_BLOCKS: Mutex<Vec<(&'static str, MatrixRole, f64)>> = Mutex::new(Vec::new());
static MATRIX_RULES: Mutex<Vec<&'static dyn MatrixRule>> = Mutex::new(Vec::new());
static CLUSTER_RULES: Mutex<Vec<&'static dyn ClusterRule>> = Mutex::new(Vec::new());
static PATTERN_EXTS: Mutex<Vec<&'static dyn PatternExtension>> = Mutex::new(Vec::new());
static BUS_LOGICS: Mutex<Vec<(&'static str, &'static dyn BusLogic)>> = Mutex::new(Vec::new());
static MONITOR_LOGICS: Mutex<Vec<(&'static str, &'static dyn MonitorLogic)>> = Mutex::new(Vec::new());
static CRAFTING_MACHINES: Mutex<Vec<(&'static str, &'static dyn CraftingMachine)>> = Mutex::new(Vec::new());
static CRANK_TARGETS: Mutex<Vec<(&'static str, f64)>> = Mutex::new(Vec::new());
static TERMINAL_MODES: Mutex<Vec<(&'static str, &'static dyn TerminalModes)>> = Mutex::new(Vec::new());
static ITEM_HOSTS: Mutex<Vec<ItemHostSpec>> = Mutex::new(Vec::new());

/// The part settings a terminal with modes takes beyond AE2's.
const TERMINAL_SETTINGS: [&str; 3] = ["craftingMode", "stonecuttingRecipe", "itemName"];

/// AE2's IO port items a tick by acceleration cards installed, 0..=5.
const AE2_IO_BUDGET: [i64; 6] = [256, 512, 1024, 2048, 2048, 2048];
const AE2_IO_CARD_SLOTS: usize = 3;
const AE2_DRIVE_SLOTS: usize = 10;
const AE2_BUS_CARD_SLOTS: usize = 5;
const MAX_CARD_SLOTS: usize = 8;

const BUILTIN_CELLS: &[&str] = &[
    "ae2:item_storage_cell_1k",
    "ae2:item_storage_cell_4k",
    "ae2:item_storage_cell_16k",
    "ae2:item_storage_cell_64k",
    "ae2:item_storage_cell_256k",
    "ae2:fluid_storage_cell_1k",
    "ae2:fluid_storage_cell_4k",
    "ae2:fluid_storage_cell_16k",
    "ae2:fluid_storage_cell_64k",
    "ae2:fluid_storage_cell_256k",
    "ae2:creative_item_cell",
    "ae2:creative_fluid_cell",
    "ae2:portable_item_cell_1k",
    "ae2:portable_item_cell_4k",
    "ae2:portable_item_cell_16k",
    "ae2:portable_item_cell_64k",
    "ae2:portable_item_cell_256k",
    "ae2:portable_fluid_cell_1k",
    "ae2:portable_fluid_cell_4k",
    "ae2:portable_fluid_cell_16k",
    "ae2:portable_fluid_cell_64k",
    "ae2:portable_fluid_cell_256k",
    "ae2:matter_cannon",
    "ae2:color_applicator",
];

pub(crate) const BUILTIN_PATTERNS: &[&str] = &[
    "ae2:crafting_pattern",
    "ae2:processing_pattern",
    "ae2:smithing_table_pattern",
    "ae2:stonecutting_pattern",
];

impl HostKind {
    fn base_id(self) -> &'static str {
        match self {
            Self::PatternProvider { .. } => "ae2:pattern_provider",
            Self::PatternProviderPart { .. } => "ae2:cable_pattern_provider",
            Self::Interface { .. } => "ae2:interface",
            Self::InterfacePart { .. } => "ae2:cable_interface",
            Self::ImportBus => "ae2:import_bus",
            Self::ExportBus => "ae2:export_bus",
            Self::TerminalPart | Self::PatternAccessTerminal => "ae2:pattern_access_terminal",
            Self::StorageBus => "ae2:storage_bus",
            Self::LevelEmitter => "ae2:level_emitter",
            Self::FormationPlane => "ae2:formation_plane",
            Self::Drive { .. } => "ae2:drive",
            Self::IoPort { .. } => "ae2:io_port",
            Self::MolecularAssembler { .. } => "ae2:molecular_assembler",
            Self::CraftingTerminal => "ae2:crafting_terminal",
            Self::StorageMonitor => "ae2:storage_monitor",
        }
    }

    fn base_menu(self) -> &'static str {
        match self {
            Self::PatternProvider { .. } | Self::PatternProviderPart { .. } => "ae2:pattern_provider",
            Self::Interface { .. } | Self::InterfacePart { .. } => "ae2:interface",
            Self::ImportBus => "ae2:import_bus",
            Self::ExportBus => "ae2:export_bus",
            Self::TerminalPart | Self::PatternAccessTerminal => "ae2:pattern_access_terminal",
            Self::StorageBus | Self::FormationPlane => "ae2:storage_bus",
            Self::LevelEmitter => "ae2:level_emitter",
            Self::Drive { .. } => "ae2:drive",
            Self::IoPort { .. } => "ae2:io_port",
            Self::MolecularAssembler { .. } => "ae2:molecular_assembler",
            Self::CraftingTerminal => "ae2:crafting_terminal",
            Self::StorageMonitor => "ae2:storage_monitor",
        }
    }

    fn is_part(self) -> bool {
        matches!(
            self,
            Self::PatternProviderPart { .. } | Self::InterfacePart { .. } | Self::ImportBus
                | Self::ExportBus
                | Self::TerminalPart
                | Self::PatternAccessTerminal
                | Self::StorageBus
                | Self::LevelEmitter
                | Self::FormationPlane
                | Self::CraftingTerminal
                | Self::StorageMonitor
        )
    }

    /// Whether it stands as a block of its own: a block variant, or a terminal part's flat form.
    fn has_block(self) -> bool {
        !self.is_part() || matches!(self, Self::TerminalPart | Self::PatternAccessTerminal | Self::CraftingTerminal)
    }

    fn slots(self) -> Option<usize> {
        match self {
            Self::PatternProvider { slots }
            | Self::PatternProviderPart { slots }
            | Self::Interface { slots }
            | Self::InterfacePart { slots }
            | Self::Drive { slots } => Some(slots),
            Self::ImportBus
            | Self::ExportBus
            | Self::TerminalPart
            | Self::PatternAccessTerminal
            | Self::StorageBus
            | Self::LevelEmitter
            | Self::FormationPlane
            | Self::IoPort { .. }
            | Self::MolecularAssembler { .. }
            | Self::CraftingTerminal
            | Self::StorageMonitor => None,
        }
    }
}

fn validate_host_spec(spec: &HostSpec) -> Result<(), ApiError> {
    if spec.id.is_empty() {
        return Err(ApiError::Invalid("host id must not be empty".to_owned()));
    }
    if spec.speed == 0 {
        return Err(ApiError::Invalid(format!("host {} speed must be at least 1", spec.id)));
    }
    if let Some(p) = spec.idle_power
        && (!p.is_finite() || p < 0.0)
    {
        return Err(ApiError::Invalid(format!("host {} idle_power must be finite and non-negative", spec.id)));
    }
    if spec.advanced && !matches!(spec.kind, HostKind::PatternProvider { .. } | HostKind::PatternProviderPart { .. }) {
        return Err(ApiError::Invalid(format!("host {} has the advanced logic but is no pattern provider", spec.id)));
    }
    if spec.stack_multiplier == 0 || (spec.stack_multiplier != 1 && !matches!(spec.kind, HostKind::Interface { .. })) {
        return Err(ApiError::Invalid(format!("host {}: a stack multiplier is at least 1 and only for an interface block", spec.id)));
    }
    if let Some(n) = spec.card_slots {
        let bus = matches!(spec.kind, HostKind::ImportBus | HostKind::ExportBus | HostKind::StorageBus | HostKind::FormationPlane);
        if !bus || !(1..=MAX_CARD_SLOTS).contains(&n) {
            return Err(ApiError::Invalid(format!("host {}: card slots are 1..={MAX_CARD_SLOTS} and only for a bus", spec.id)));
        }
        if n != AE2_BUS_CARD_SLOTS && spec.menu.is_none() {
            return Err(ApiError::Invalid(format!("host {} with {n} card slots requires a custom menu", spec.id)));
        }
    }
    match spec.kind {
        HostKind::PatternProviderPart { slots } | HostKind::InterfacePart { slots } => {
            if slots == 0 || slots > 9 {
                return Err(ApiError::Invalid(format!("part host {} slots must be in 1..=9", spec.id)));
            }
            if slots != 9 && spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("host {} with {slots} slots requires a custom menu", spec.id)));
            }
        }
        HostKind::PatternProvider { slots } | HostKind::Interface { slots } => {
            if slots == 0 {
                return Err(ApiError::Invalid(format!("host {} slots must be at least 1", spec.id)));
            }
            if slots != 9 && spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("host {} with {slots} slots requires a custom menu", spec.id)));
            }
        }
        HostKind::ImportBus
        | HostKind::ExportBus
        | HostKind::StorageBus
        | HostKind::LevelEmitter
        | HostKind::FormationPlane
        | HostKind::CraftingTerminal => {}
        HostKind::StorageMonitor => {
            if spec.menu.is_some() {
                return Err(ApiError::Invalid(format!("storage monitor {} has no menu: AE2's use configures it", spec.id)));
            }
        }
        HostKind::TerminalPart => {
            if spec.menu.is_some() {
                return Err(ApiError::Invalid(format!("terminal part {} opens its own menu through register_part_use", spec.id)));
            }
        }
        HostKind::PatternAccessTerminal => {
            if spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("pattern access terminal {} requires a custom menu", spec.id)));
            }
        }
        HostKind::Drive { slots } => {
            if slots % 10 != 0 || !(AE2_DRIVE_SLOTS..=20).contains(&slots) {
                return Err(ApiError::Invalid(format!("drive host {} slots must be 10 or 20", spec.id)));
            }
            if slots != AE2_DRIVE_SLOTS && spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("host {} with {slots} slots requires a custom menu", spec.id)));
            }
        }
        HostKind::IoPort { card_slots, budget } => {
            if !(1..=5).contains(&card_slots) {
                return Err(ApiError::Invalid(format!("io port host {} card_slots must be in 1..=5", spec.id)));
            }
            if budget[0] <= 0 || budget.windows(2).any(|w| w[1] < w[0]) {
                return Err(ApiError::Invalid(format!("io port host {} budget must be positive and non-decreasing", spec.id)));
            }
            if (card_slots != AE2_IO_CARD_SLOTS || budget != AE2_IO_BUDGET) && spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("host {} with other than AE2's cards and budget requires a custom menu", spec.id)));
            }
        }
        HostKind::MolecularAssembler { threads, speed } => {
            if !(1..=8).contains(&threads) || speed == 0 {
                return Err(ApiError::Invalid(format!("assembler host {} threads must be in 1..=8 and speed at least 1", spec.id)));
            }
            if (threads != 1 || speed != 1) && spec.menu.is_none() {
                return Err(ApiError::Invalid(format!("host {} with other than AE2's threads and speed requires a custom menu", spec.id)));
            }
        }
    }
    Ok(())
}

pub(crate) fn record_host(spec: HostSpec) -> Result<bool, ApiError> {
    validate_host_spec(&spec)?;
    if CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(id, _)| *id == spec.id) || matrix_registered(spec.id) {
        return Err(ApiError::AlreadyRegistered(spec.id.to_owned()));
    }
    let mut hosts = HOSTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = hosts.iter().find(|h| h.id == spec.id) {
        if *existing == spec {
            return Ok(false);
        }
        return Err(ApiError::AlreadyRegistered(spec.id.to_owned()));
    }
    hosts.push(spec);
    Ok(true)
}

pub(crate) fn record_cpu_block(block: &'static str, role: CpuRole) -> Result<bool, ApiError> {
    if block.is_empty() {
        return Err(ApiError::Invalid("cpu block id must not be empty".to_owned()));
    }
    match role {
        CpuRole::Storage { bytes } if bytes <= 0 => {
            return Err(ApiError::Invalid(format!("cpu storage block {block} bytes must be positive")));
        }
        CpuRole::Accelerator { threads } if threads <= 0 => {
            return Err(ApiError::Invalid(format!("cpu accelerator block {block} threads must be positive")));
        }
        _ => {}
    }
    if HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == block) || matrix_registered(block) {
        return Err(ApiError::AlreadyRegistered(block.to_owned()));
    }
    let mut cpus = CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = cpus.iter().find(|(id, _)| *id == block) {
        if *existing == role {
            return Ok(false);
        }
        return Err(ApiError::AlreadyRegistered(block.to_owned()));
    }
    cpus.push((block, role));
    Ok(true)
}

struct BasicCellAdapter {
    inv: BasicCellInventory,
    idle_drain: f64,
}

impl CellInventory for BasicCellAdapter {
    fn insert(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
        self.inv.insert(key, amount, mode)
    }

    fn extract(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64 {
        self.inv.extract(key, amount, mode)
    }

    fn list(&self) -> Vec<(AeKey, i64)> {
        let mut out = KeyCounter::new();
        self.inv.available_stacks(&mut out);
        out.iter().map(|(k, a)| (k.clone(), a)).collect()
    }

    fn status(&self) -> CellStatus {
        match self.inv.status() {
            CellState::Absent | CellState::Empty => CellStatus::Empty,
            CellState::NotEmpty => CellStatus::NotEmpty,
            CellState::TypesFull => CellStatus::TypesFull,
            CellState::Full => CellStatus::Full,
        }
    }

    fn idle_drain(&self) -> f64 {
        self.idle_drain
    }

    fn persist(&mut self, stack: &mut ItemStack) -> bool {
        if let Some(contents) = self.inv.persist() {
            crate::cells::write_cell(stack, &contents);
            true
        } else {
            false
        }
    }
}

/// What an addon block or part item is a variant of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum HostKind {
    /// A pattern provider block (`ae2:pattern_provider`) with `slots` pattern slots (9 in AE2; any count).
    PatternProvider { slots: usize },
    /// A pattern provider part (`ae2:cable_pattern_provider`): at most 9 slots (a cable bus side holds 18: nine
    /// patterns and nine returns; see docs/addon-api.md, the cable bus limit).
    PatternProviderPart { slots: usize },
    /// An interface block (`ae2:interface`) with `slots` config and storage slots (9 in AE2).
    Interface { slots: usize },
    /// An interface part (`ae2:cable_interface`): at most 9 slots, as the provider part.
    InterfacePart { slots: usize },
    /// An import bus part (`ae2:import_bus`).
    ImportBus,
    /// An export bus part (`ae2:export_bus`).
    ExportBus,
    /// A display part (`ae2:pattern_access_terminal`'s node) with no AE2 menu: it opens through `register_part_use`.
    TerminalPart,
    /// A pattern access terminal part (`ae2:pattern_access_terminal`) with a menu of its own; AE2's server side
    /// serves it (its flat block form and cable bus placement, as `TerminalPart`).
    PatternAccessTerminal,
    /// A storage bus part (`ae2:storage_bus`): AE2's mount, container cache, priority and menu data.
    StorageBus,
    /// A storage level emitter part (`ae2:level_emitter`).
    LevelEmitter,
    /// A formation plane part (`ae2:formation_plane`); with a `BusLogic` it works from its own tick, not as storage.
    FormationPlane,
    /// An ME drive block (`ae2:drive`) with `slots` cell slots (10 in AE2; a multiple of 10, at most 20).
    Drive { slots: usize },
    /// An ME IO port block (`ae2:io_port`): `card_slots` card slots (3 in AE2), `budget` items a tick by speed cards.
    IoPort { card_slots: usize, budget: [i64; 6] },
    /// A molecular assembler block (`ae2:molecular_assembler`): `threads` jobs at once, each at `speed` times AE2's pace.
    MolecularAssembler { threads: usize, speed: u32 },
    /// AE2's crafting terminal part (`ae2:crafting_terminal`), flat block and cable bus; takes `register_terminal_modes`.
    CraftingTerminal,
    /// A storage monitor part (`ae2:storage_monitor`): AE2's configure, lock, amount and face drawing; no menu.
    StorageMonitor,
}

/// An addon block or part item and what it is.
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct HostSpec {
    /// The addon's block id (a block variant) or part item id (a part variant).
    pub id: &'static str,
    pub kind: HostKind,
    /// The menu it opens; None: AE2's own (only with AE2's slot count).
    pub menu: Option<&'static str>,
    /// AE per tick it draws on its grid; None: as AE2's host.
    pub idle_power: Option<f64>,
    /// A bus's items (or buckets) a run, times AE2's for the same cards (ImportBusPart/ExportBusPart's
    /// getOperationsPerTick); 1 for AE2's pace. Buses only.
    pub speed: u32,
    /// Cards it takes beyond AE2's host's, and how many of each (Upgrades.add).
    pub extra_cards: &'static [(&'static str, usize)],
    /// AdvPatternProviderLogic (input faces, Filtered Import); pattern provider blocks and parts only.
    pub advanced: bool,
    /// What each storage slot of an interface block holds, times AE2's; 1 for AE2's. `Interface` only.
    pub stack_multiplier: u32,
    /// A bus's upgrade slots (UpgradeablePart.getUpgradeSlots); None: AE2's 5. Bus kinds only.
    pub card_slots: Option<usize>,
}

impl HostSpec {
    /// `id` as a `kind`, with AE2's menu (only valid with 9 slots), idle power and pace, and no extra cards.
    pub fn new(id: &'static str, kind: HostKind) -> Self {
        Self { id, kind, menu: None, idle_power: None, speed: 1, extra_cards: &[], advanced: false, stack_multiplier: 1, card_slots: None }
    }

    /// Interface block only: each storage slot holds `m` times AE2's (an item's max stack, four buckets of fluid).
    pub fn with_stack_multiplier(self, m: u32) -> Self {
        Self { stack_multiplier: m, ..self }
    }

    pub fn with_menu(self, menu: &'static str) -> Self {
        Self { menu: Some(menu), ..self }
    }

    pub fn with_idle_power(self, ae: f64) -> Self {
        Self { idle_power: Some(ae), ..self }
    }

    pub fn with_speed(self, speed: u32) -> Self {
        Self { speed, ..self }
    }

    pub fn with_extra_cards(self, cards: &'static [(&'static str, usize)]) -> Self {
        Self { extra_cards: cards, ..self }
    }

    pub fn with_advanced_logic(self) -> Self {
        Self { advanced: true, ..self }
    }

    /// Bus kinds (import, export, storage, formation plane) only: the upgrade slot count, 1..=8 (AE2's buses have 5).
    pub fn with_card_slots(self, n: usize) -> Self {
        Self { card_slots: Some(n), ..self }
    }
}

/// Makes `spec.id` an AE2 host of its kind: for a block, AE2's block entity Part, storage (container, tanks, FE) and
/// capabilities on a block entity type of the addon's (`r`); for a part item, AE2's cable bus placement; for a
/// terminal part, both its flat block's Part and cable bus placement. Call it from the addon's `register` hook, after
/// registering the block or item. Refused for a taken id, a part with more than 9 slots, a slot count other than 9
/// without a menu, a terminal part with a menu, a speed of 0, or the advanced logic on anything but a provider.
pub fn register_host(r: &mut dyn Registrar, spec: HostSpec) -> Result<(), ApiError> {
    if !record_host(spec)? {
        return Ok(());
    }
    if spec.kind.has_block() {
        let kind = spec.id.split_once(':').map_or(spec.id, |(_, path)| path);
        crate::devices::register_device_blocks(r, kind, &[spec.id]);
        if spec.advanced {
            ADVANCED_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).push((r.block_key(spec.id), spec.id));
        }
    }
    if spec.kind.is_part() {
        crate::devices::register_part_items(r, &[spec.id]);
    }
    if !spec.kind.is_part() || matches!(spec.kind, HostKind::PatternAccessTerminal | HostKind::CraftingTerminal) {
        crate::declare_storage_for(r, spec.id);
    }
    if let Some(menu) = spec.menu {
        crate::devices::register_menu(r, menu);
        if spec.kind == HostKind::CraftingTerminal {
            if let Err(e) = r.register_menu_screen(menu, std::sync::Arc::new(crate::devices::menu_screen)) {
                crate::util::debug(&format!("hosts: {menu} screen: {e}"));
            }
        }
    }
    Ok(())
}

/// The pattern slots of a provider (AE2's or a variant's), the config slots of an interface; None for anything else.
pub fn host_slots(block: &str) -> Option<usize> {
    if let Some(spec) = HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == block) {
        return spec.kind.slots().filter(|_| !matches!(spec.kind, HostKind::Drive { .. }));
    }
    match block {
        "ae2:pattern_provider" | "ae2:cable_pattern_provider" | "ae2:interface" | "ae2:cable_interface" => Some(9),
        _ => None,
    }
}

// ---- Part use (IPart.onUseWithoutItem)

/// A terminal part's use: `node` is its grid node, `anchor` the block used; true takes the use, false passes it.
pub type PartUseFn = fn(host: &mut dyn ServerHost, player: u128, node: Pos, anchor: Pos) -> bool;

/// Lets a registered `TerminalPart` take a player's use: one function an id, registering it again is a no-op.
pub fn register_part_use(id: &'static str, f: PartUseFn) -> Result<(), ApiError> {
    if !HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == id && h.kind == HostKind::TerminalPart) {
        return Err(ApiError::Invalid(format!("{id} is not registered as a terminal part")));
    }
    let mut uses = PART_USES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = uses.iter().find(|(i, _)| *i == id) {
        if *existing as usize == f as usize {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(id.to_owned()));
    }
    uses.push((id, f));
    Ok(())
}

// ---- Specialized buses (API 1.3; docs/addon-api.md §11)

/// A part's state as its tick sees it, read only.
pub struct PartView<'a> {
    pub(crate) block: &'a str,
    pub(crate) fields: &'a crate::util::Fields,
}

impl PartView<'_> {
    pub fn block(&self) -> &str {
        self.block
    }

    /// A declared setting (`BusLogic::settings`) as last written; None when never set.
    pub fn setting(&self, key: &str) -> Option<String> {
        match self.fields.nbt.get(&crate::util::java(&format!("x:{key}"))) {
            Some(mod_api::Tag::String(s)) => Some(s.to_string_lossy()),
            _ => None,
        }
    }

    /// The open config cells (capacity cards counted): key and amount.
    pub fn config(&self) -> Vec<Option<(AeKey, i64)>> {
        let (cells, open) = crate::parts::config_cells(self.block, self.fields);
        crate::parts::ghosts(&self.fields.nbt, cells).into_iter().take(open).collect()
    }

    /// The cards of `card` that count: installed, up to what the part takes.
    pub fn cards(&self, card: &str) -> usize {
        let (from, n) = crate::parts::upgrade_slots(self.block);
        let have: usize =
            self.fields.items.iter().skip(from).take(n).flatten().filter(|s| crate::cells::sid(s) == card).map(|s| s.count() as usize).sum();
        have.min(crate::parts::card_limit(self.block, card))
    }

    /// An AE2 part setting by its NBT name ("redstone", "schedule", "fuzzy", "access", "below", "drop_items", ...); 0 when unset.
    pub fn flag(&self, key: &str) -> i64 {
        crate::util::nbt_i64(&self.fields.nbt, key)
    }
}

/// One step of a specialized export run (ExportBusPart.doBusWork), taken in order until the run's operations are spent.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ExportStep {
    /// AE2's move of `key`: up to the run's remaining operations of `amount_per_operation` units each, no fuzzy.
    Key(AeKey),
    /// PartPreciseExportBus: whole multiples of `batch` only, one batch or with `many` as many as the run, network and
    /// target allow; with a Crafting Card, a batch that did not move is requested.
    Batch { key: AeKey, batch: i64, many: bool },
    /// StockExportBusPart: moves up to `target` minus what the container in front holds of `key` (items, fluids and
    /// registered key types), at most the run's operations. With a Crafting Card and nothing moved it requests that
    /// deficit, capped by what the container takes; "craft only" only requests.
    Stock { key: AeKey, target: i64 },
}

/// One step of the import pass that follows an export bus's run in the same tick, taken in order.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum ImportStep {
    /// AE2's import (ImportBusPart.doBusWork) through the part's config filter, Fuzzy and Inverter cards as AE2's,
    /// with a fresh full budget of operations (AdvancedIOBusPart).
    Filter,
    /// Imports only `key` (fuzzy per the part's card), at most what the container in front holds of it above `keep`,
    /// within the pass's remaining operations; what it moves is spent.
    Excess { key: AeKey, keep: i64 },
}

/// A storage bus's compiled filter (IPartitionList and PreciseInventory), rebuilt from its settings each tick.
pub trait KeyRule: Send + Sync {
    /// IPartitionList.isEmpty: an empty rule passes every key, as AE2's empty config does.
    fn is_empty(&self) -> bool;
    /// IPartitionList.isListed; AE2's code applies the inverter card, not the rule.
    fn allows(&self, host: &dyn Host, key: &AeKey) -> bool;
    /// MEInventoryHandler.isPreferredStorageFor.
    fn prefers(&self, _host: &dyn Host, _key: &AeKey) -> bool {
        false
    }
    /// PreciseInventory.insert: the most of `key` it takes while the container holds `stored`.
    fn insert_cap(&self, _key: &AeKey, _stored: i64) -> i64 {
        i64::MAX
    }
    /// PreciseInventory.extract and getAvailableStacks: whether `key` is extractable and listed while `stored` is held.
    fn shows(&self, _key: &AeKey, _stored: i64) -> bool {
        true
    }
}

/// What a specialized part does differently from its AE2 base; every default is AE2's behaviour.
pub trait BusLogic: Send + Sync {
    /// The setting names `menu::send_part_setting` may write.
    fn settings(&self) -> &'static [&'static str] {
        &[]
    }
    /// The (total, open) config cells for `capacity` capacity cards; None: AE2's.
    fn config_cells(&self, _capacity: usize) -> Option<(usize, usize)> {
        None
    }
    /// Whether config cells keep amounts as an interface's do.
    fn config_amounts(&self) -> bool {
        false
    }
    /// Storage bus: the rule replacing AE2's config filter; the inverter, void card, access and filter-on-extract still apply.
    fn storage_rule(&self, _host: &dyn Host, _part: &PartView<'_>) -> Option<std::sync::Arc<dyn KeyRule>> {
        None
    }
    /// Whether `export_steps` needs the network's contents, built only then.
    fn wants_network(&self) -> bool {
        false
    }
    /// Export bus and active formation plane: the run's steps from the part and the network's contents; None: AE2's run.
    fn export_steps(&self, _host: &dyn Host, _part: &PartView<'_>, _network: &[(AeKey, i64)]) -> Option<Vec<ExportStep>> {
        None
    }
    /// Export bus: the import pass after the export run (ImportExportBusPart, AdvancedIOBusPart), its steps taken in
    /// order within the run's operations; None: no import pass. `Excess` steps spend operations, a `Filter` step has its own.
    fn import_steps(&self, _host: &dyn Host, _part: &PartView<'_>) -> Option<Vec<ImportStep>> {
        None
    }
    /// Level emitter: whether it emits, from what the network holds and whether it emitted last; None: AE2's level rule.
    fn emits(&self, _part: &PartView<'_>, _held: i64, _was_on: bool) -> Option<bool> {
        None
    }
}

/// Gives a registered host of kind StorageBus, ExportBus, LevelEmitter or FormationPlane its logic. Refused for any
/// other id or kind, and for a second, different logic; the same logic again is Ok.
pub fn register_bus_logic(id: &'static str, logic: &'static dyn BusLogic) -> Result<(), ApiError> {
    let kind = HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == id).map(|h| h.kind);
    match kind {
        Some(HostKind::StorageBus | HostKind::ExportBus | HostKind::LevelEmitter | HostKind::FormationPlane) => {}
        Some(_) => return Err(ApiError::Invalid(format!("host {id} is not a storage bus, export bus, level emitter or formation plane"))),
        None => return Err(ApiError::Invalid(format!("{id} is not a registered host"))),
    }
    let mut logics = BUS_LOGICS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = logics.iter().find(|(i, _)| *i == id) {
        if std::ptr::addr_eq(*existing, logic) {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(id.to_owned()));
    }
    logics.push((id, logic));
    Ok(())
}

// ---- Storage monitors (API 1.7; docs/addon-api.md §15)

/// A storage monitor's state as its tick sees it, read only.
pub struct MonitorView<'a> {
    /// The shown key; None when none is configured.
    pub key: Option<&'a AeKey>,
    /// What the network holds of it (0 when inactive or none shown).
    pub amount: i64,
    /// Whether the network can craft it.
    pub craftable: bool,
    /// Whether the monitor has its channel (AbstractMonitorPart.isActive).
    pub active: bool,
    /// The grid's tick count.
    pub game_tick: u64,
}

/// What a registered `StorageMonitor` does beyond AE2's; every default is AE2's behaviour. The logic's own data is a
/// compound the part saves and syncs to clients.
pub trait MonitorLogic: Send + Sync {
    /// Server, every 10 ticks after AE2's amount read, also while inactive; `own` is the part's addon data.
    fn tick(&self, _view: &MonitorView<'_>, _own: &mut Compound) {}
    /// Server: a use holding `held` (an item id, empty for an empty hand), before AE2's handling; true takes the use.
    fn use_with(&self, _held: &str, _own: &mut Compound) -> bool {
        false
    }
    /// Client: a second line under the amount and its ARGB colour; None draws AE2's face alone.
    fn line(&self, _host: &dyn ClientHost, _own: &Compound) -> Option<(String, u32)> {
        None
    }
}

/// Gives a registered `StorageMonitor` host its logic. Refused for any other id or kind, and for a second, different
/// logic; the same logic again is Ok.
pub fn register_monitor_logic(id: &'static str, logic: &'static dyn MonitorLogic) -> Result<(), ApiError> {
    let kind = HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == id).map(|h| h.kind);
    match kind {
        Some(HostKind::StorageMonitor) => {}
        Some(_) => return Err(ApiError::Invalid(format!("host {id} is not a storage monitor"))),
        None => return Err(ApiError::Invalid(format!("{id} is not a registered host"))),
    }
    let mut logics = MONITOR_LOGICS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = logics.iter().find(|(i, _)| *i == id) {
        if std::ptr::addr_eq(*existing, logic) {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(id.to_owned()));
    }
    logics.push((id, logic));
    Ok(())
}

// ---- Storage cells (ICellHandler)

/// How full a cell is, for a drive's light (CellState).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CellStatus {
    Empty,
    NotEmpty,
    TypesFull,
    Full,
}

/// A mounted cell's contents (StorageCell): what a drive or ME chest slot is to the network while mounted. AE2 asks
/// `persist` when the network closes it after a change and writes the stack back into the slot.
pub trait CellInventory: Send {
    fn insert(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64;
    fn extract(&mut self, key: &AeKey, amount: i64, mode: Actionable) -> i64;
    /// Everything it holds (an infinity cell: its key at i32::MAX, as AE2's creative cell).
    fn list(&self) -> Vec<(AeKey, i64)>;
    fn status(&self) -> CellStatus;
    /// AE per tick it draws while mounted (StorageCell.getIdleDrain).
    fn idle_drain(&self) -> f64;
    /// Writes its changes into its item (StorageCell.persist); whether the stack changed.
    fn persist(&mut self, stack: &mut ItemStack) -> bool;
    /// MEStorage.isPreferredStorageFor: whether the network fills this cell before the others for `key`.
    fn is_preferred_for(&self, _key: &AeKey) -> bool {
        false
    }
}

/// A kind of cell item AE2 doesn't make (ICellHandler).
pub trait CellHandler: Send + Sync {
    /// Whether `item` (an item id) is one of its cells (ICellHandler.isCell).
    fn is_cell(&self, item: &str) -> bool;
    /// The mounted contents of a stack of its cell (ICellHandler.getCellInventory); None: not mountable now.
    fn open(&self, host: &dyn Host, stack: &ItemStack) -> Option<Box<dyn CellInventory>>;
    /// The cell's status read from its item alone, for a drive's light while unmounted.
    fn status(&self, stack: &ItemStack) -> CellStatus;
    /// Its idle drain read from its item alone.
    fn idle_drain(&self, stack: &ItemStack) -> f64;
    /// StorageCellModels.registerModel: the block-atlas sprite drawn for this cell in a drive or ME chest slot (a
    /// 16×16 texture in AE2's drive-cell layout). Default None: AE2's `default_cell`.
    fn drive_sprite(&self, _stack: &ItemStack) -> Option<&'static str> {
        None
    }
}

/// A basic storage cell of any key type, saved on its item as AE2's own cells are (BasicCellInventory over a
/// BasicStorageCell of `kind`): what an addon's handler opens for a cell that is AE2's cell for another key type
/// (Applied Mekanistics' chemical cells). `total_types` at most 63, as AE2's.
pub fn basic_cell(host: &dyn Host, stack: &ItemStack, kind: super::KeyType, total_bytes: i64, total_types: i32, idle_drain: f64) -> Box<dyn CellInventory> {
    let _ = crate::cells::ids(host);
    let cell = CellType {
        key_type: kind,
        total_bytes,
        bytes_per_type: (total_bytes / 128).max(1),
        total_types: total_types.clamp(1, 63),
        idle_drain,
        storable_in_storage_cell: false,
    };
    let inv = crate::cells::cell_inventory(stack, cell);
    Box::new(BasicCellAdapter { inv, idle_drain })
}

/// StorageCells.addCellHandler: drives and ME chests take this handler's cells. A handler claiming an AE2 cell id is
/// refused (AE2's cells stay AE2's).
pub fn register_cell_handler(handler: &'static dyn CellHandler) -> Result<(), ApiError> {
    for &builtin in BUILTIN_CELLS {
        if handler.is_cell(builtin) {
            return Err(ApiError::Invalid(format!("cell handler claims AE2 cell {builtin}")));
        }
    }
    let mut handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner());
    if handlers.iter().any(|h| std::ptr::eq(*h, handler)) {
        return Ok(());
    }
    handlers.push(handler);
    Ok(())
}

// ---- Upgrading a host in place (ItemUpgrade.useOn)

/// Replaces the AE2 host (or registered variant) at `pos` with `to`, keeping its data: the block, or with `side` the
/// cable bus part on that side (0 down, 1 up, 2 north, 3 south, 4 west, 5 east). The block entity data, item slots,
/// block-state properties `to` also has, part nbt and part slots, network node and owner stay. Refused (false, world
/// untouched) unless `to` is registered with `register_host`, `base_of(current) == base_of(to)`, and `current != to`.
/// Drops nothing and updates no neighbour beyond the swap.
pub fn upgrade_host(host: &mut dyn ServerHost, pos: Pos, side: Option<usize>, to: &'static str) -> bool {
    let Some(level) = crate::util::here(&*host) else { return false };
    let current = match side {
        Some(s) if s < 6 => crate::bus::part_at(&*host, level, crate::util::hosted(pos, s)),
        Some(_) => None,
        None => level.block(&*host, pos).and_then(|b| b.id(&*host).map(str::to_owned)),
    };
    let Some(current) = current else { return false };
    if !upgrade_allowed(&current, to, side) {
        return false;
    }
    match side {
        Some(s) => crate::bus::swap_part(host, level, pos, s, to),
        None => crate::devices::swap_block(host, level, pos, to),
    }
}

fn upgrade_allowed(current: &str, to: &str, side: Option<usize>) -> bool {
    if current == to || base_of(current) != base_of(to) {
        return false;
    }
    let hosts = HOSTS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(target) = hosts.iter().find(|h| h.id == to) else { return false };
    let form_ok = match side {
        Some(_) => target.kind.is_part(),
        None => target.kind.has_block(),
    };
    if !form_ok {
        return false;
    }
    let cur_is_term = hosts.iter().any(|h| h.id == current && h.kind == HostKind::TerminalPart);
    let dst_is_term = target.kind == HostKind::TerminalPart;
    cur_is_term == dst_is_term
}

/// IPartHost.selectPartLocal: the cable bus side and id of the part a click is on, else None and the clicked block's id.
pub fn aimed_host(host: &dyn Host, click: &BlockClick<'_>) -> Option<(Option<usize>, String)> {
    let level = crate::util::here(host)?;
    if let Some(node) = crate::bus::aimed_node(host, level, click) {
        return Some((Some(crate::util::host_cell(node).1), crate::bus::part_at(host, level, node)?));
    }
    let block = level.block(host, click.pos)?.id(host)?;
    Some((None, block.to_owned()))
}

// ---- Crafting CPU blocks

/// What a crafting CPU block is to its cluster (ICraftingUnitType).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum CpuRole {
    /// A plain unit (ae2:crafting_unit).
    Unit,
    /// Storage: bytes it adds (ICraftingUnitType.getStorageBytes).
    Storage { bytes: i64 },
    /// A co-processor: threads it adds (ICraftingUnitType.getAcceleratorThreads).
    Accelerator { threads: i32 },
    /// A monitor (shows the job's output).
    Monitor,
}

/// What a formed cluster offers (ICraftingCPU.getAvailableStorage, getCoProcessors), when its rule works it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CpuCapacity {
    pub bytes: i64,
    pub co_processors: i32,
}

impl CpuCapacity {
    pub fn new(bytes: i64, co_processors: i32) -> Self {
        Self { bytes, co_processors }
    }
}

/// An addon multiblock's rule in place of AE2's CraftingCPUCalculator; its blocks cluster only with each other.
pub trait ClusterRule: Send + Sync {
    /// Whether `block` is one of this rule's blocks.
    fn owns(&self, block: &str) -> bool;
    /// Whether the connected blocks form a working CPU.
    fn valid(&self, blocks: &[(Pos, &str)]) -> bool;
    /// A `valid` cluster's bytes and co-processors; None: AE2 sums its blocks' roles.
    fn capacity(&self, blocks: &[(Pos, &str)]) -> Option<CpuCapacity> {
        let _ = blocks;
        None
    }
}

/// Makes `block` a crafting CPU block with `role`, AE2's block entity Part and CPU screen; call it from `register`.
pub fn register_cpu_block(r: &mut dyn Registrar, block: &'static str, role: CpuRole) -> Result<(), ApiError> {
    if !record_cpu_block(block, role)? {
        return Ok(());
    }
    let kind = block.split_once(':').map_or(block, |(_, path)| path);
    crate::devices::register_device_blocks(r, kind, &[block]);
    // After the record: Mod::container_of gives the CPU menu to what is already a crafting block.
    crate::declare_storage_for(r, block);
    Ok(())
}

/// Adds a cluster rule (the quantum computer's shape). Without one an addon's CPU blocks join AE2's cuboid rule.
pub fn register_cluster_rule(rule: &'static dyn ClusterRule) -> Result<(), ApiError> {
    let mut rules = CLUSTER_RULES.lock().unwrap_or_else(|e| e.into_inner());
    if rules.iter().any(|r| std::ptr::eq(*r, rule)) {
        return Ok(());
    }
    rules.push(rule);
    Ok(())
}

// ---- Assembler matrix blocks (API 1.5; docs/addon-api.md §13)

/// What a block is to an assembler matrix (ExtendedAE's TileAssemblerMatrix* roles).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum MatrixRole {
    /// Frame, wall or glass: shape only (which one goes where is the rule's business).
    Casing,
    /// A pattern core: `slots` pattern slots of crafting-type patterns (TileAssemblerMatrixPattern.INV_SIZE).
    Pattern { slots: usize },
    /// A craft core: `threads` crafting jobs at once (TileAssemblerMatrixCrafter.MAX_THREAD).
    Crafter { threads: usize },
    /// A speed core: counted by the rule's `pace`.
    Speed,
}

/// The shape and pace of an assembler matrix (CalculatorAssemblerMatrix, ClusterAssemblerMatrix.addSpeedCore).
pub trait MatrixRule: Send + Sync {
    /// Whether `block` is one of this rule's blocks.
    fn owns(&self, block: &str) -> bool;
    /// Whether these face-connected blocks (all owned) form a working matrix.
    fn valid(&self, blocks: &[(Pos, &str)]) -> bool;
    /// The longest edge a matrix may have; the flood fill gives up past it (ExtendedAE: 7).
    fn max_edge(&self) -> i32;
    /// AE2 acceleration cards (0..=5) and pace multiplier for `speed_cores` speed cores (ExtendedAE: (min(n,5), 2)).
    fn pace(&self, speed_cores: usize) -> (usize, u32);
    /// The menu every formed block opens.
    fn menu(&self) -> &'static str;
}

fn matrix_registered(block: &str) -> bool {
    MATRIX_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(b, _, _)| *b == block)
}

fn record_matrix_block(block: &'static str, role: MatrixRole, idle_power: f64) -> Result<bool, ApiError> {
    if block.is_empty() || block.starts_with("ae2:") {
        return Err(ApiError::Invalid(format!("{block} is not an addon block")));
    }
    match role {
        MatrixRole::Pattern { slots } if !(1..=36).contains(&slots) => {
            return Err(ApiError::Invalid(format!("matrix pattern core {block} slots must be in 1..=36")));
        }
        MatrixRole::Crafter { threads } if !(1..=8).contains(&threads) => {
            return Err(ApiError::Invalid(format!("matrix craft core {block} threads must be in 1..=8")));
        }
        _ => {}
    }
    if !idle_power.is_finite() || idle_power < 0.0 {
        return Err(ApiError::Invalid(format!("matrix block {block} idle power must be finite and not negative")));
    }
    let rules = MATRIX_RULES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if rules.iter().filter(|r| r.owns(block)).count() > 1 {
        return Err(ApiError::Invalid(format!("matrix block {block} is owned by two rules")));
    }
    if HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == block)
        || CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(b, _)| *b == block)
    {
        return Err(ApiError::AlreadyRegistered(block.to_owned()));
    }
    let mut blocks = MATRIX_BLOCKS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing, power)) = blocks.iter().find(|(b, _, _)| *b == block) {
        if *existing == role && *power == idle_power {
            return Ok(false);
        }
        return Err(ApiError::AlreadyRegistered(block.to_owned()));
    }
    blocks.push((block, role, idle_power));
    Ok(true)
}

/// Makes `block` a matrix block with `role`, drawing `idle_power` AE a tick (AE2's block entity Part on the addon's
/// type; a pattern core also gets its slots). Refused: an empty or `ae2:` id, an id already a host or CPU block,
/// `Pattern { slots }` outside 1..=36, `Crafter { threads }` outside 1..=8, an idle power not finite and >= 0, a
/// second different role. The same call again is Ok.
///
/// Mirrors `appeng.me.cluster.IAEMultiBlock`, `appeng.me.cluster.MBCalculator`,
/// `appeng.api.networking.GridFlags.MULTIBLOCK` and `appeng.api.networking.crafting.ICraftingProvider`.
pub fn register_matrix_block(r: &mut dyn Registrar, block: &'static str, role: MatrixRole, idle_power: f64) -> Result<(), ApiError> {
    if !record_matrix_block(block, role, idle_power)? {
        return Ok(());
    }
    let kind = block.split_once(':').map_or(block, |(_, path)| path);
    crate::devices::register_device_blocks(r, kind, &[block]);
    crate::declare_storage_for(r, block);
    Ok(())
}

fn record_matrix_rule(rule: &'static dyn MatrixRule) -> Result<bool, ApiError> {
    if !(3..=17).contains(&rule.max_edge()) {
        return Err(ApiError::Invalid("matrix rule max_edge must be in 3..=17".to_owned()));
    }
    if rule.menu().is_empty() {
        return Err(ApiError::Invalid("matrix rule menu must not be empty".to_owned()));
    }
    for n in 0..=4096 {
        let (cards, speed) = rule.pace(n);
        if cards > 5 || !(1..=8).contains(&speed) {
            return Err(ApiError::Invalid(format!("matrix rule pace({n}) must give at most 5 cards and a speed in 1..=8")));
        }
    }
    let mut rules = MATRIX_RULES.lock().unwrap_or_else(|e| e.into_inner());
    if rules.iter().any(|r| std::ptr::addr_eq(*r, rule)) {
        return Ok(false);
    }
    let taken = MATRIX_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(b, _, _)| rule.owns(b) && rules.iter().any(|r| r.owns(b)));
    if taken {
        return Err(ApiError::AlreadyRegistered("a matrix block another rule owns".to_owned()));
    }
    rules.push(rule);
    Ok(true)
}

/// Adds a matrix rule and registers its menu. Refused: `max_edge` outside 3..=17; a `pace(n)` for n in 0..=4096
/// with cards > 5 or speed outside 1..=8 (probed once here); a second rule owning a block another rule owns.
pub fn register_matrix_rule(r: &mut dyn Registrar, rule: &'static dyn MatrixRule) -> Result<(), ApiError> {
    if record_matrix_rule(rule)? {
        crate::devices::register_menu(r, rule.menu());
    }
    Ok(())
}

// ---- Processing-pattern extensions

/// A pattern item AE2 decodes as one of its own, with data of its own (AdvancedAE's directional processing pattern:
/// each input's side). IPatternDetailsDecoder plus IPatternDetails.pushInputsToExternalInventory's targeting.
pub trait PatternExtension: Send + Sync {
    /// The pattern item it serves (`advanced_ae:advanced_processing_pattern`).
    fn item(&self) -> &'static str;
    /// Whether its patterns are processing patterns (pushed to machines) rather than crafting ones (assemblers).
    fn processing(&self) -> bool;
    /// The face of the machine input `input` (its index in the pattern; `key` what goes) goes into; `default` is the
    /// face AE2 would use. `definition` is the pattern's key: its components carry the extension's data.
    fn input_face(&self, definition: &AeKey, input: usize, key: &AeKey, default: Direction) -> Direction;
    /// The terminal re-encodes over `previous` (this extension's item): the new item, or None for AE2's `encoded`.
    fn reencode(&self, _host: &dyn Host, _previous: &ItemStack, _encoded: &ItemStack) -> Option<ItemStack> {
        None
    }
}

/// PatternDetailsHelper.registerDecoder: providers take and push this extension's pattern items.
pub fn register_pattern_extension(ext: &'static dyn PatternExtension) -> Result<(), ApiError> {
    let item = ext.item();
    if item.is_empty() || BUILTIN_PATTERNS.contains(&item) {
        return Err(ApiError::Invalid(format!("invalid pattern extension item {item}")));
    }
    let mut exts = PATTERN_EXTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = exts.iter().find(|e| e.item() == item) {
        if std::ptr::eq(*existing, ext) {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(item.to_owned()));
    }
    exts.push(ext);
    Ok(())
}

/// A decodable pattern's inputs and outputs, merged by key in the order written; None for any other item.
pub fn pattern_lists(stack: &ItemStack) -> Option<(Vec<(AeKey, i64)>, Vec<(AeKey, i64)>)> {
    let (inputs, outputs, _) = crate::autocraft::pattern_lists(stack)?;
    Some((crate::encoder::condense(inputs), crate::encoder::condense(outputs)))
}

/// `stack` as processing pattern item `to`, with AE2's encoded data only; None unless both are processing patterns.
pub fn retag_pattern(host: &dyn Host, stack: &ItemStack, to: &str) -> Option<ItemStack> {
    crate::autocraft::retag_pattern(host, stack, to)
}

/// AE2's tooltip lines (outputs, then inputs); AE2 shows them on its own patterns only, so an extension adds them.
pub fn pattern_tooltip(host: &dyn ClientHost, stack: &ItemStack) -> Vec<String> {
    crate::cells::ids(host);
    crate::autocraft::pattern_tooltip(host, stack)
}

/// AE2's encoded pattern look for an extension's `item` (shift shows what it makes). Call it from `register`.
pub fn register_pattern_look(r: &mut dyn Registrar, item: &'static str) {
    crate::encoder::register_look(r, item);
}

// ---- Crafting machines and cranks (API 1.4; docs/addon-api.md §12)

/// A processing pattern as a provider pushes it (`IPatternDetails` with the pushed `KeyCounter[]`).
pub struct PushedPattern<'a> {
    /// The encoded pattern item.
    pub definition: &'a AeKey,
    /// Per input slot, the alternatives as pushed: key and amount.
    pub inputs: &'a [Vec<(AeKey, i64)>],
    /// What the pattern makes, the primary output first.
    pub outputs: &'a [(AeKey, i64)],
}

/// AE2's `ICraftingMachine`: a block a provider pushes a whole processing pattern into, not capability inserts.
pub trait CraftingMachine: Send + Sync {
    /// `acceptsPlans()` and free now: `push` would not refuse for being busy.
    fn accepts(&self, host: &dyn Host, pos: Pos) -> bool;
    /// `pushPattern`: takes the whole pattern or nothing; `from` is the side facing the provider.
    fn push(&self, host: &mut dyn ServerHost, pos: Pos, pattern: &PushedPattern<'_>, from: Direction) -> bool;
}

/// Makes `block` a crafting machine; refused for an `ae2:` or empty id and a second, different machine.
pub fn register_crafting_machine(block: &'static str, m: &'static dyn CraftingMachine) -> Result<(), ApiError> {
    if block.is_empty() || block.starts_with("ae2:") {
        return Err(ApiError::Invalid(format!("{block} is not an addon block")));
    }
    let mut machines = CRAFTING_MACHINES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = machines.iter().find(|(b, _)| *b == block) {
        if std::ptr::addr_eq(*existing, m) {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(block.to_owned()));
    }
    machines.push((block, m));
    Ok(())
}

/// `ICrankable`: a crank fills `block`'s `internalCurrentPower` up to `max`; refused for an `ae2:` id or a bad or second `max`.
pub fn register_crank_target(block: &'static str, max: f64) -> Result<(), ApiError> {
    if block.is_empty() || block.starts_with("ae2:") {
        return Err(ApiError::Invalid(format!("{block} is not an addon block")));
    }
    if !max.is_finite() || max <= 0.0 {
        return Err(ApiError::Invalid(format!("crank target {block} max must be finite and positive")));
    }
    let mut targets = CRANK_TARGETS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = targets.iter().find(|(b, _)| *b == block) {
        if *existing == max {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(block.to_owned()));
    }
    targets.push((block, max));
    Ok(())
}

// ---- Crafting terminal modes (API 1.6; docs/addon-api.md §14)

/// Modes beyond AE2's crafting (mode 0, never asked) over the same grid; `grid` is its nine stacks.
pub trait TerminalModes: Send + Sync {
    /// Mode count including crafting.
    fn modes(&self) -> u8;
    /// The grid slots mode `mode` reads, numbered 1..=9: number `n` is `grid[n - 1]`.
    fn inputs(&self, mode: u8) -> &'static [usize];
    /// The output slot's result (server). `selected` is the part's `stonecuttingRecipe`, `name` its `itemName`.
    #[allow(clippy::too_many_arguments)]
    fn result(&self, host: &dyn Host, level: LevelRef, mode: u8, grid: &[Option<ItemStack>], selected: Option<&str>, name: Option<&str>) -> Option<ItemStack>;
    /// The result is taken: use up the inputs in `grid` and pay the costs. False: refused, nothing changes.
    #[allow(clippy::too_many_arguments)]
    fn take(&self, host: &mut dyn ServerHost, pos: Pos, player: u128, mode: u8, grid: &mut [Option<ItemStack>], selected: Option<&str>, name: Option<&str>) -> bool;
}

/// Modes for a registered `CraftingTerminal` host; a second, different value is refused.
pub fn register_terminal_modes(id: &'static str, modes: &'static dyn TerminalModes) -> Result<(), ApiError> {
    if !HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == id && h.kind == HostKind::CraftingTerminal) {
        return Err(ApiError::Invalid(format!("{id} is not registered as a crafting terminal")));
    }
    let mut all = TERMINAL_MODES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, existing)) = all.iter().find(|(i, _)| *i == id) {
        if std::ptr::addr_eq(*existing, modes) {
            return Ok(());
        }
        return Err(ApiError::AlreadyRegistered(id.to_owned()));
    }
    all.push((id, modes));
    Ok(())
}

// ---- Wireless item hosts (API 1.6)

/// An addon's wireless terminal item (`WirelessTerminalItem`): AE2's link, range, battery, cards and drain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemHostSpec {
    /// The addon's item id.
    pub id: &'static str,
    /// The AE2 item it is a variant of: `ae2:wireless_terminal` or `ae2:wireless_crafting_terminal`.
    pub base: &'static str,
    /// The item menu it opens.
    pub menu: &'static str,
    /// The item's own menu slots before its cards (a crafting grid's nine).
    pub own_slots: usize,
    /// What it shows: a crafting terminal for the crafting base, else `ae2:terminal` or a `PatternAccessTerminal` host.
    pub terminal: &'static str,
}

fn record_item_host(spec: ItemHostSpec) -> Result<bool, ApiError> {
    if spec.id.is_empty() || spec.id.starts_with("ae2:") || spec.menu.is_empty() {
        return Err(ApiError::Invalid(format!("item host {} needs an addon item id and a menu", spec.id)));
    }
    let registered = |kind: HostKind| HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == spec.terminal && h.kind == kind);
    let paired = match spec.base {
        "ae2:wireless_crafting_terminal" => spec.terminal == "ae2:crafting_terminal" || registered(HostKind::CraftingTerminal),
        "ae2:wireless_terminal" => spec.terminal == "ae2:terminal" || registered(HostKind::PatternAccessTerminal),
        _ => return Err(ApiError::Invalid(format!("item host {} base {} is not a wireless terminal", spec.id, spec.base))),
    };
    if !paired {
        return Err(ApiError::Invalid(format!("item host {}: terminal {} does not go with {}", spec.id, spec.terminal, spec.base)));
    }
    let mut items = ITEM_HOSTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = items.iter().find(|i| i.id == spec.id) {
        if *existing == spec {
            return Ok(false);
        }
        return Err(ApiError::AlreadyRegistered(spec.id.to_owned()));
    }
    items.push(spec);
    Ok(true)
}

/// Makes `spec.id` a wireless terminal; register its `terminal` host first (refusals: docs/addon-api.md §14).
pub fn register_item_host(r: &mut dyn Registrar, spec: ItemHostSpec) -> Result<(), ApiError> {
    if record_item_host(spec)? {
        crate::wireless::register_item_host(r, spec);
    }
    Ok(())
}

// ---- Packing a cable bus part (API 1.6)

/// A cable bus part lifted out with its data.
#[derive(Clone, Debug)]
pub struct PackedPart {
    /// The part item id.
    pub id: String,
    pub nbt: Compound,
    /// Its side's own slots, in order.
    pub slots: Vec<Option<ItemStack>>,
}

/// Lifts the part on `side` (0..6, Direction order) of the bus at `pos` out without drops; None leaves the world alone.
pub fn take_part(host: &mut dyn ServerHost, pos: Pos, side: usize) -> Option<PackedPart> {
    if side >= 6 {
        return None;
    }
    crate::bus::take_part(host, pos, side)
}

/// Places `part` on `side` with a fresh grid node; false (world untouched) when it cannot go there.
pub fn put_part(host: &mut dyn ServerHost, pos: Pos, side: usize, part: &PackedPart) -> bool {
    side < 6 && crate::bus::put_part(host, pos, side, part)
}

// ---- Hooks: AE2's own code calls these (s0-seam-hooks puts the calls in). With nothing registered each answers
// exactly what AE2's code answers today.

/// A registered crafting terminal's modes; None: AE2's crafting only.
pub(crate) fn terminal_modes(block: &str) -> Option<&'static dyn TerminalModes> {
    TERMINAL_MODES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == block).map(|(_, m)| *m)
}

/// A registered wireless terminal item; None for AE2's items and everything else.
pub(crate) fn item_host(item: &str) -> Option<ItemHostSpec> {
    ITEM_HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|i| i.id == item).copied()
}

/// An interface's storage slot capacity, times AE2's (1 for AE2's and every other host).
pub(crate) fn stack_multiplier(block: &str) -> u32 {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == block).map_or(1, |h| h.stack_multiplier)
}

/// The AE2 menu `menu` stands in for; `menu` itself when no registered host opens it.
pub(crate) fn base_menu(menu: &str) -> &str {
    menu_base_of(menu).map_or(menu, |(base, _)| base)
}

/// The AE2 id an addon block or part item stands in for (`extendedae:ex_pattern_provider` → `ae2:pattern_provider`);
/// `id` itself for anything not registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn base_of(id: &str) -> &str {
    if let Some(spec) = HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == id) {
        return spec.kind.base_id();
    }
    if CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(b, _)| *b == id) {
        return "ae2:crafting_unit";
    }
    id
}

/// The menu a registered host opens (bus::menu_name); None: AE2's answer stands.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn menu_of(id: &str) -> Option<&'static str> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == id).and_then(|h| h.menu)
}

/// The AE2 menu and slot count a registered host's custom menu stands in for.
pub(crate) fn menu_base_of(menu: &str) -> Option<(&'static str, usize)> {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.menu == Some(menu))
        .map(|h| (h.kind.base_menu(), h.kind.slots().unwrap_or(0)))
}

/// The block a registered host's own menu opens for, so its variant's card limits apply; None for any other menu.
pub(crate) fn block_for_menu(menu_id: &str) -> Option<&'static str> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.menu == Some(menu_id)).map(|h| h.id)
}

/// A registered terminal part's use (bus and devices' uses and predictions); None: AE2's answer stands.
pub(crate) fn part_use(id: &str) -> Option<PartUseFn> {
    PART_USES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == id).map(|(_, f)| *f)
}

/// Whether `id` (a block or part item) is a provider with the advanced logic.
pub(crate) fn is_advanced(id: &str) -> bool {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == id && h.advanced)
}

/// The advanced provider block `block` is, for hooks that have no Host to name it (`can_place_item`).
pub(crate) fn advanced_block(block: BlockKey) -> Option<&'static str> {
    ADVANCED_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == block).map(|(_, id)| *id)
}

/// A provider's pattern slots (9 for AE2's).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn provider_slots(block: &str) -> usize {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::PatternProvider { slots } | HostKind::PatternProviderPart { slots } => Some(slots),
            _ => None,
        })
        .unwrap_or(9)
}

/// An interface's config slots (9 for AE2's).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn interface_slots(block: &str) -> usize {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::Interface { slots } | HostKind::InterfacePart { slots } => Some(slots),
            _ => None,
        })
        .unwrap_or(9)
}

/// A bus's moves a run for AE2's `base` (its speed cards'): `base` for AE2's buses.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn bus_per_run(block: &str, base: i64) -> i64 {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::ImportBus | HostKind::ExportBus => Some(base.saturating_mul(i64::from(h.speed))),
            _ => None,
        })
        .unwrap_or(base)
}

/// A drive's cell slots: a registered `Drive` variant's, else AE2's 10.
pub(crate) fn drive_slots(block: &str) -> u32 {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::Drive { slots } => Some(slots),
            _ => None,
        })
        .unwrap_or(AE2_DRIVE_SLOTS) as u32
}

/// An IO port's card slots and its items a tick by speed cards installed (AE2's own by default).
pub(crate) fn io_port_spec(block: &str) -> (usize, [i64; 6]) {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::IoPort { card_slots, budget } => Some((card_slots, budget)),
            _ => None,
        })
        .unwrap_or((AE2_IO_CARD_SLOTS, AE2_IO_BUDGET))
}

/// A molecular assembler's threads and speed (AE2's: 1 and 1).
pub(crate) fn assembler_spec(block: &str) -> (usize, u32) {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| match h.kind {
            HostKind::MolecularAssembler { threads, speed } => Some((threads, speed)),
            _ => None,
        })
        .unwrap_or((1, 1))
}

/// A registered crafting machine's push (autocraft's processing pushes); None: capability inserts as AE2's.
pub(crate) fn crafting_machine(block: &str) -> Option<&'static dyn CraftingMachine> {
    CRAFTING_MACHINES.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(b, _)| *b == block).map(|(_, m)| *m)
}

/// The buffer a crank fills on a registered crank target; None: not one (AE2's own crankables keep `CRANK_MAX`).
pub(crate) fn crank_max(block: &str) -> Option<f64> {
    CRANK_TARGETS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(b, _)| *b == block).map(|(_, m)| *m)
}

/// A registered host's limit for `card` beyond AE2's (parts::card_limit); None: AE2's answer stands.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn extra_card_limit(block: &str, card: &str) -> Option<usize> {
    HOSTS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|h| h.id == block)
        .and_then(|h| h.extra_cards.iter().find(|(c, _)| *c == card).map(|(_, n)| *n))
}

/// A registered host's idle power (net::node_kind); None: AE2's answer stands.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn idle_power(block: &str) -> Option<f64> {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == block).and_then(|h| h.idle_power)
}

/// Whether a registered handler takes `item` as a cell (cells::is_cell_item).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn is_addon_cell(item: &str) -> bool {
    let handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    handlers.iter().any(|h| h.is_cell(item))
}

/// A registered handler's mounted cell (storage::open's mount); None with nothing registered.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn open_cell(host: &dyn Host, stack: &ItemStack) -> Option<Box<dyn CellInventory>> {
    let item = crate::cells::sid(stack);
    let handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    handlers.iter().find(|h| h.is_cell(item)).and_then(|h| h.open(host, stack))
}

/// A registered handler's cell's status and idle drain read from its item (cells::cell_status, cells::idle_drain).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn cell_item_state(stack: &ItemStack) -> Option<(CellStatus, f64)> {
    let item = crate::cells::sid(stack);
    let handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    handlers.iter().find(|h| h.is_cell(item)).map(|h| (h.status(stack), h.idle_drain(stack)))
}

/// A registered handler's drive sprite for `stack` (cells::cell_look); None with nothing registered.
pub(crate) fn drive_sprite_of(stack: &ItemStack) -> Option<&'static str> {
    let item = crate::cells::sid(stack);
    let handlers = CELL_HANDLERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    handlers.iter().find(|h| h.is_cell(item)).and_then(|h| h.drive_sprite(stack))
}

/// What a registered CPU block is (net::is_crafting, autocraft's storage bytes and accelerator count).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn cpu_role(block: &str) -> Option<CpuRole> {
    CPU_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(b, _)| *b == block).map(|(_, role)| *role)
}

/// What a registered matrix block is, and the AE a tick it draws (net's device kind, formation and roles); None
/// for anything else.
pub(crate) fn matrix_role(block: &str) -> Option<(MatrixRole, f64)> {
    MATRIX_BLOCKS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(b, _, _)| *b == block).map(|(_, role, power)| (*role, *power))
}

/// The rule that owns `block`; None for anything not a matrix block.
pub(crate) fn matrix_rule(block: &str) -> Option<&'static dyn MatrixRule> {
    matrix_role(block)?;
    let rules = MATRIX_RULES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    rules.into_iter().find(|r| r.owns(block))
}

/// The first registered rule owning one of `blocks`.
fn rule_of(blocks: &[(Pos, &str)]) -> Option<&'static dyn ClusterRule> {
    let rules = CLUSTER_RULES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    rules.into_iter().find(|r| blocks.iter().any(|(_, b)| r.owns(b)))
}

/// A registered rule's verdict on a cluster (net::crafting_clusters); None: AE2's cuboid rule judges it.
pub(crate) fn cluster_valid(blocks: &[(Pos, &str)]) -> Option<bool> {
    rule_of(blocks).map(|r| r.valid(blocks))
}

/// The capacity of a cluster's rule (autocraft::refresh_cpus); None: AE2's sum.
pub(crate) fn cluster_capacity(blocks: &[(Pos, &str)]) -> Option<CpuCapacity> {
    rule_of(blocks).and_then(|r| r.capacity(blocks))
}

/// The block's cluster family: its rule's index, None for AE2's own (MBCalculator.isValidBlockEntity).
pub(crate) fn cluster_family(block: &str) -> Option<usize> {
    let rules = CLUSTER_RULES.lock().unwrap_or_else(|e| e.into_inner()).clone();
    rules.iter().position(|r| r.owns(block))
}

/// A registered pattern item: whether it is processing (autocraft::is_pattern, autocraft::decode).
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn pattern_item(item: &str) -> Option<bool> {
    let exts = PATTERN_EXTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    exts.iter().find(|e| e.item() == item).map(|e| e.processing())
}

/// An input's face (autocraft's push): `default` for AE2's patterns and providers without the advanced logic.
pub(crate) fn input_face(provider: &str, definition: &AeKey, input: usize, key: &AeKey, default: Direction) -> Direction {
    if !is_advanced(provider) {
        return default;
    }
    let exts = PATTERN_EXTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    exts.iter()
        .find(|e| e.item() == definition.id())
        .map_or(default, |e| e.input_face(definition, input, key, default))
}

/// A bus's upgrade slots (UpgradeablePart.getUpgradeSlots): AE2's 5 unless its host spec says otherwise.
pub(crate) fn card_slots(block: &str) -> usize {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|h| h.id == block).and_then(|h| h.card_slots).unwrap_or(AE2_BUS_CARD_SLOTS)
}

/// A registered part's logic; None for AE2's own parts.
pub(crate) fn bus_logic(block: &str) -> Option<&'static dyn BusLogic> {
    BUS_LOGICS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == block).map(|(_, l)| *l)
}

/// Whether `id` is a registered storage monitor part.
pub(crate) fn is_storage_monitor(id: &str) -> bool {
    HOSTS.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|h| h.id == id && h.kind == HostKind::StorageMonitor)
}

/// A registered monitor's logic; None for AE2's own monitors and logic-less addon ones.
pub(crate) fn monitor_logic(id: &str) -> Option<&'static dyn MonitorLogic> {
    MONITOR_LOGICS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(i, _)| *i == id).map(|(_, l)| *l)
}

pub(crate) fn part_view<'a>(block: &'a str, fields: &'a crate::util::Fields) -> PartView<'a> {
    PartView { block, fields }
}

/// Whether `block`'s logic or terminal modes declare setting `key` (the server's check before it writes a setting).
pub(crate) fn setting_declared(block: &str, key: &str) -> bool {
    bus_logic(block).is_some_and(|l| l.settings().contains(&key)) || (TERMINAL_SETTINGS.contains(&key) && terminal_modes(block).is_some())
}

/// The item the extension of `previous` makes of the encoding terminal's newly `encoded` processing pattern.
pub(crate) fn reencode(host: &dyn Host, previous: &ItemStack, encoded: &ItemStack) -> Option<ItemStack> {
    let exts = PATTERN_EXTS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let item = crate::cells::sid(previous);
    exts.iter().find(|e| e.item() == item).and_then(|e| e.reencode(host, previous, encoded))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_registry_returns_builtin_answers() {
        assert_eq!(base_of("ae2:pattern_provider"), "ae2:pattern_provider");
        assert_eq!(base_of("unreg:block"), "unreg:block");
        assert_eq!(menu_of("ae2:pattern_provider"), None);
        assert_eq!(menu_of("unreg:block"), None);
        assert_eq!(provider_slots("ae2:pattern_provider"), 9);
        assert_eq!(provider_slots("unreg:block"), 9);
        assert_eq!(interface_slots("ae2:interface"), 9);
        assert_eq!(interface_slots("unreg:block"), 9);
        assert_eq!(bus_per_run("ae2:import_bus", 32), 32);
        assert_eq!(bus_per_run("unreg:bus", 32), 32);
        assert_eq!(extra_card_limit("ae2:import_bus", "ae2:speed_card"), None);
        assert_eq!(idle_power("ae2:pattern_provider"), None);
        assert!(!is_addon_cell("ae2:item_storage_cell_1k"));
        assert!(!is_addon_cell("unreg:cell"));
        assert_eq!(cpu_role("ae2:crafting_unit"), None);
        assert_eq!(cpu_role("unreg:cpu"), None);
        assert_eq!(cluster_valid(&[([0, 0, 0], "ae2:crafting_unit")]), None);
        assert_eq!(cluster_capacity(&[([0, 0, 0], "ae2:crafting_unit")]), None);
        assert_eq!(cluster_family("ae2:crafting_unit"), None);
        assert_eq!(pattern_item("ae2:processing_pattern"), None);
        assert_eq!(pattern_item("unreg:pattern"), None);
        let def = AeKey::item("ae2:processing_pattern", "", 0, 0);
        let ing = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        assert_eq!(input_face("ae2:pattern_provider", &def, 0, &ing, Direction::Up), Direction::Up);
        assert!(!is_advanced("ae2:pattern_provider"));
        assert!(!is_advanced("ae2:cable_pattern_provider"));
        assert_eq!(host_slots("ae2:pattern_provider"), Some(9));
        assert_eq!(host_slots("ae2:cable_pattern_provider"), Some(9));
        assert_eq!(host_slots("ae2:interface"), Some(9));
        assert_eq!(host_slots("ae2:cable_interface"), Some(9));
        assert_eq!(host_slots("ae2:drive"), None);
        assert!(part_use("ae2:pattern_access_terminal").is_none());
        assert!(part_use("unreg:terminal").is_none());
    }

    #[test]
    fn empty_registry_keeps_ae2_machine_answers() {
        assert_eq!(drive_slots("ae2:drive"), 10);
        assert_eq!(io_port_spec("ae2:io_port"), (3, [256, 512, 1024, 2048, 2048, 2048]));
        assert_eq!(assembler_spec("ae2:molecular_assembler"), (1, 1));
        assert!(crafting_machine("ae2:molecular_assembler").is_none());
        assert_eq!(crank_max("ae2:charger"), None);
        assert_eq!(crank_max("ae2:inscriber"), None);
        assert!(!crate::misc_blocks::takes_crank("unreg:block", None, [0, 0, 1]));
        assert!(crate::misc_blocks::takes_crank("ae2:charger", None, [0, 0, 1]));
        assert!(!crate::misc_blocks::takes_crank("ae2:charger", Some([0, 0, 1]), [0, 0, 1]));
    }

    #[test]
    fn machine_variants_validate_their_limits() {
        let ex_budget = [2048, 4096, 16384, 65536, 262144, 1048576];
        for slots in [0, 5, 15, 30] {
            assert!(matches!(validate_host_spec(&HostSpec::new("t:d", HostKind::Drive { slots }).with_menu("t:m")), Err(ApiError::Invalid(_))), "{slots}");
        }
        assert!(matches!(validate_host_spec(&HostSpec::new("t:d", HostKind::Drive { slots: 20 })), Err(ApiError::Invalid(_))));
        assert!(validate_host_spec(&HostSpec::new("t:d", HostKind::Drive { slots: 20 }).with_menu("t:m")).is_ok());
        assert!(validate_host_spec(&HostSpec::new("t:d", HostKind::Drive { slots: 10 })).is_ok());

        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:io", HostKind::IoPort { card_slots: 0, budget: ex_budget }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:io", HostKind::IoPort { card_slots: 6, budget: ex_budget }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:io", HostKind::IoPort { card_slots: 5, budget: [2048, 1024, 4096, 4096, 4096, 4096] }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:io", HostKind::IoPort { card_slots: 5, budget: [0, 1, 2, 3, 4, 5] }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:io", HostKind::IoPort { card_slots: 5, budget: ex_budget })),
            Err(ApiError::Invalid(_))
        ));
        assert!(validate_host_spec(&HostSpec::new("t:io", HostKind::IoPort { card_slots: 5, budget: ex_budget }).with_menu("t:m")).is_ok());
        assert!(validate_host_spec(&HostSpec::new("t:io", HostKind::IoPort { card_slots: 3, budget: AE2_IO_BUDGET })).is_ok());

        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:asm", HostKind::MolecularAssembler { threads: 9, speed: 2 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:asm", HostKind::MolecularAssembler { threads: 0, speed: 2 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:asm", HostKind::MolecularAssembler { threads: 8, speed: 0 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:asm", HostKind::MolecularAssembler { threads: 8, speed: 2 })),
            Err(ApiError::Invalid(_))
        ));
        assert!(validate_host_spec(&HostSpec::new("t:asm", HostKind::MolecularAssembler { threads: 8, speed: 2 }).with_menu("t:m")).is_ok());
    }

    #[test]
    fn drive_io_port_and_assembler_variants_are_hosts_of_their_ae2_base() {
        let ex_budget = [2048, 4096, 16384, 65536, 262144, 1048576];
        assert_eq!(record_host(HostSpec::new("thost:ex_drive", HostKind::Drive { slots: 20 }).with_menu("thost:ex_drive_menu")), Ok(true));
        assert_eq!(
            record_host(HostSpec::new("thost:ex_io", HostKind::IoPort { card_slots: 5, budget: ex_budget }).with_menu("thost:ex_io_menu")),
            Ok(true)
        );
        assert_eq!(
            record_host(HostSpec::new("thost:ex_asm", HostKind::MolecularAssembler { threads: 8, speed: 2 }).with_menu("thost:ex_asm_menu")),
            Ok(true)
        );
        assert_eq!(base_of("thost:ex_drive"), "ae2:drive");
        assert_eq!(base_of("thost:ex_io"), "ae2:io_port");
        assert_eq!(base_of("thost:ex_asm"), "ae2:molecular_assembler");
        assert_eq!(menu_base_of("thost:ex_drive_menu"), Some(("ae2:drive", 20)));
        assert_eq!(menu_base_of("thost:ex_io_menu"), Some(("ae2:io_port", 0)));
        assert_eq!(menu_base_of("thost:ex_asm_menu"), Some(("ae2:molecular_assembler", 0)));
        assert_eq!(drive_slots("thost:ex_drive"), 20);
        assert_eq!(io_port_spec("thost:ex_io"), (5, ex_budget));
        assert_eq!(assembler_spec("thost:ex_asm"), (8, 2));
        assert_eq!(host_slots("thost:ex_drive"), None);
        assert!(HostKind::Drive { slots: 20 }.has_block() && !HostKind::IoPort { card_slots: 5, budget: ex_budget }.is_part());
        assert_eq!(drive_slots("thost:ex_io"), 10);
        assert_eq!(io_port_spec("thost:ex_drive"), (3, AE2_IO_BUDGET));
        assert_eq!(assembler_spec("thost:ex_drive"), (1, 1));
        assert!(crate::storage::is_holder("thost:ex_drive"));
        assert_eq!(crate::storage::holder_slots("thost:ex_drive"), 20);
        assert_eq!(crate::storage::holder_slots("ae2:drive"), 10);
        assert_eq!(crate::storage::holder_slots("ae2:chest"), 1);
        assert_eq!(crate::comparator::slots_of("thost:ex_drive").map(|(s, n)| (s.len(), n)), Some((20, 20)));
        assert_eq!(crate::comparator::slots_of("ae2:drive").map(|(s, n)| (s.len(), n)), Some((10, 10)));
        assert_eq!(crate::wrench::card_slots("thost:ex_io"), Some((12, 5)));
        assert_eq!(crate::wrench::card_slots("ae2:io_port"), Some((12, 3)));
        assert_eq!(crate::wrench::card_max("thost:ex_io", "ae2:speed_card"), 5);
        assert_eq!(crate::wrench::card_max("ae2:io_port", "ae2:speed_card"), 3);
        assert_eq!(crate::wrench::card_max("thost:ex_asm", "ae2:speed_card"), 5);
        assert!(crate::effects::client_ticks("thost:ex_asm"));
        assert!(upgrade_allowed("ae2:drive", "thost:ex_drive", None));
        assert!(!upgrade_allowed("ae2:drive", "thost:ex_drive", Some(1)));
        assert!(!upgrade_allowed("ae2:io_port", "thost:ex_drive", None));
        let conflict = HostSpec::new("thost:ex_drive", HostKind::Drive { slots: 10 });
        assert!(matches!(record_host(conflict), Err(ApiError::AlreadyRegistered(_))));
    }

    struct TestMachine(#[allow(dead_code)] u8);
    impl CraftingMachine for TestMachine {
        fn accepts(&self, _: &dyn Host, _: Pos) -> bool {
            true
        }
        fn push(&self, _: &mut dyn ServerHost, _: Pos, _: &PushedPattern<'_>, _: Direction) -> bool {
            true
        }
    }
    static MACHINE_A: TestMachine = TestMachine(1);
    static MACHINE_B: TestMachine = TestMachine(2);

    #[test]
    fn crafting_machine_registration_refuses_ae2_ids_and_a_second_machine() {
        assert!(matches!(register_crafting_machine("ae2:molecular_assembler", &MACHINE_A), Err(ApiError::Invalid(_))));
        assert!(matches!(register_crafting_machine("", &MACHINE_A), Err(ApiError::Invalid(_))));
        assert!(crafting_machine("thost:caner").is_none());
        assert_eq!(register_crafting_machine("thost:caner", &MACHINE_A), Ok(()));
        assert_eq!(register_crafting_machine("thost:caner", &MACHINE_A), Ok(()));
        assert!(matches!(register_crafting_machine("thost:caner", &MACHINE_B), Err(ApiError::AlreadyRegistered(_))));
        assert!(crafting_machine("thost:caner").is_some_and(|m| std::ptr::addr_eq(m, &MACHINE_A as &dyn CraftingMachine)));
        assert_eq!(CRAFTING_MACHINES.lock().unwrap().iter().filter(|(b, _)| *b == "thost:caner").count(), 1);
    }

    #[test]
    fn crank_target_registration_refuses_ae2_ids_and_a_second_max() {
        assert!(matches!(register_crank_target("ae2:charger", 3200.0), Err(ApiError::Invalid(_))));
        assert!(matches!(register_crank_target("thost:crank_bad", 0.0), Err(ApiError::Invalid(_))));
        assert!(matches!(register_crank_target("thost:crank_bad", f64::NAN), Err(ApiError::Invalid(_))));
        assert_eq!(crank_max("thost:ex_charger"), None);
        assert_eq!(register_crank_target("thost:ex_charger", 3200.0), Ok(()));
        assert_eq!(register_crank_target("thost:ex_charger", 3200.0), Ok(()));
        assert!(matches!(register_crank_target("thost:ex_charger", 1600.0), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(crank_max("thost:ex_charger"), Some(3200.0));
        assert_eq!(crank_max("ae2:charger"), None);
    }

    #[test]
    fn terminal_part_is_a_display_part_in_both_forms() {
        let spec = HostSpec::new("thost:terminal", HostKind::TerminalPart);
        assert!(matches!(validate_host_spec(&spec.with_menu("thost:m")), Err(ApiError::Invalid(_))));
        assert_eq!(record_host(spec), Ok(true));
        assert_eq!(base_of("thost:terminal"), "ae2:pattern_access_terminal");
        assert!(spec.kind.is_part() && spec.kind.has_block());
        assert!(!HostKind::ImportBus.has_block() && HostKind::Interface { slots: 9 }.has_block());
        assert_eq!(host_slots("thost:terminal"), None);
        assert_eq!(menu_of("thost:terminal"), None);
        assert!(crate::net::is_part("thost:terminal"));
        assert!(!crate::devices::has_screen("thost:terminal"));
    }

    #[test]
    fn pattern_access_terminal_needs_a_menu_and_has_a_flat_block() {
        let spec = HostSpec::new("thost:ex_terminal", HostKind::PatternAccessTerminal);
        assert!(matches!(validate_host_spec(&spec), Err(ApiError::Invalid(_))));
        let spec = spec.with_menu("thost:ex_terminal_menu");
        assert!(validate_host_spec(&spec).is_ok());
        assert_eq!(record_host(spec), Ok(true));
        assert_eq!(base_of("thost:ex_terminal"), "ae2:pattern_access_terminal");
        assert_eq!(menu_of("thost:ex_terminal"), Some("thost:ex_terminal_menu"));
        assert_eq!(menu_base_of("thost:ex_terminal_menu"), Some(("ae2:pattern_access_terminal", 0)));
        assert!(spec.kind.is_part() && spec.kind.has_block());
        assert_eq!(host_slots("thost:ex_terminal"), None);
        assert!(matches!(register_part_use("thost:ex_terminal", |_, _, _, _| true), Err(ApiError::Invalid(_))));
    }

    #[test]
    fn upgrades_are_refused_unless_a_registered_variant_of_the_same_base() {
        assert_eq!(record_host(HostSpec::new("thost:up_provider", HostKind::PatternProvider { slots: 9 })), Ok(true));
        assert_eq!(record_host(HostSpec::new("thost:up_interface", HostKind::Interface { slots: 9 })), Ok(true));
        assert_eq!(record_host(HostSpec::new("thost:up_bus", HostKind::ImportBus)), Ok(true));
        assert_eq!(record_host(HostSpec::new("thost:up_req_term", HostKind::TerminalPart)), Ok(true));
        assert_eq!(
            record_host(HostSpec::new("thost:up_pat_term", HostKind::PatternAccessTerminal).with_menu("thost:up_pat_menu")),
            Ok(true)
        );
        assert!(upgrade_allowed("ae2:pattern_provider", "thost:up_provider", None));
        assert!(upgrade_allowed("ae2:import_bus", "thost:up_bus", Some(4)));
        assert!(upgrade_allowed("ae2:pattern_access_terminal", "thost:up_pat_term", None));
        assert!(upgrade_allowed("ae2:pattern_access_terminal", "thost:up_pat_term", Some(1)));
        // Form mismatch (block host on a cable-bus side, or part-only host on a block).
        assert!(!upgrade_allowed("ae2:pattern_provider", "thost:up_provider", Some(1)));
        assert!(!upgrade_allowed("ae2:import_bus", "thost:up_bus", None));
        // TerminalPart and PatternAccessTerminal share base_id but must not cross-upgrade.
        assert!(!upgrade_allowed("thost:up_req_term", "thost:up_pat_term", Some(1)));
        assert!(!upgrade_allowed("thost:up_req_term", "thost:up_pat_term", None));
        assert!(!upgrade_allowed("ae2:pattern_access_terminal", "thost:up_req_term", Some(1)));
        // `to` not registered.
        assert!(!upgrade_allowed("ae2:pattern_provider", "thost:unregistered", None));
        assert!(!upgrade_allowed("ae2:pattern_provider", "ae2:pattern_provider", None));
        // A different base.
        assert!(!upgrade_allowed("ae2:interface", "thost:up_provider", None));
        assert!(!upgrade_allowed("ae2:pattern_provider", "thost:up_interface", None));
        assert!(!upgrade_allowed("ae2:export_bus", "thost:up_bus", Some(4)));
        // Already `to`.
        assert!(!upgrade_allowed("thost:up_provider", "thost:up_provider", None));
    }

    #[test]
    fn part_use_registration() {
        fn first(_: &mut dyn ServerHost, _: u128, _: Pos, _: Pos) -> bool {
            true
        }
        fn second(_: &mut dyn ServerHost, _: u128, _: Pos, _: Pos) -> bool {
            false
        }
        assert!(matches!(register_part_use("thost:unknown_terminal", first), Err(ApiError::Invalid(_))));
        assert_eq!(record_host(HostSpec::new("thost:not_a_terminal", HostKind::ImportBus)), Ok(true));
        assert!(matches!(register_part_use("thost:not_a_terminal", first), Err(ApiError::Invalid(_))));

        assert_eq!(record_host(HostSpec::new("thost:used_terminal", HostKind::TerminalPart)), Ok(true));
        assert!(part_use("thost:used_terminal").is_none());
        assert_eq!(register_part_use("thost:used_terminal", first), Ok(()));
        assert_eq!(register_part_use("thost:used_terminal", first), Ok(()));
        assert!(matches!(register_part_use("thost:used_terminal", second), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(part_use("thost:used_terminal").map(|f| f as usize), Some(first as PartUseFn as usize));
        assert_eq!(PART_USES.lock().unwrap().iter().filter(|(i, _)| *i == "thost:used_terminal").count(), 1);
    }

    #[test]
    fn host_spec_validation_enforces_limits() {
        assert!(matches!(validate_host_spec(&HostSpec::new("", HostKind::ImportBus)), Err(ApiError::Invalid(_))));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:bus", HostKind::ExportBus).with_speed(0)),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 9 }).with_idle_power(-1.0)),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProviderPart { slots: 10 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:i", HostKind::InterfacePart { slots: 36 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 36 })),
            Err(ApiError::Invalid(_))
        ));
        assert!(matches!(
            validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 0 }).with_menu("t:m")),
            Err(ApiError::Invalid(_))
        ));
        assert!(validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 9 })).is_ok());
        assert!(validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProvider { slots: 36 }).with_menu("t:m")).is_ok());
        assert!(validate_host_spec(&HostSpec::new("t:p", HostKind::PatternProviderPart { slots: 9 })).is_ok());
    }

    #[test]
    fn host_registration_idempotent_and_hooks() {
        static CARDS: &[(&str, usize)] = &[("ae2:speed_card", 6)];
        let spec = HostSpec::new("thost:ex_provider", HostKind::PatternProvider { slots: 36 })
            .with_menu("thost:ex_provider_menu")
            .with_idle_power(2.5)
            .with_extra_cards(CARDS);
        assert_eq!(record_host(spec), Ok(true));
        assert_eq!(record_host(spec), Ok(false));
        let conflict = HostSpec::new("thost:ex_provider", HostKind::PatternProvider { slots: 18 }).with_menu("thost:m2");
        assert!(matches!(record_host(conflict), Err(ApiError::AlreadyRegistered(_))));

        assert_eq!(base_of("thost:ex_provider"), "ae2:pattern_provider");
        assert_eq!(menu_of("thost:ex_provider"), Some("thost:ex_provider_menu"));
        assert_eq!(menu_base_of("thost:ex_provider_menu"), Some(("ae2:pattern_provider", 36)));
        assert_eq!(provider_slots("thost:ex_provider"), 36);
        assert_eq!(host_slots("thost:ex_provider"), Some(36));
        assert_eq!(idle_power("thost:ex_provider"), Some(2.5));
        assert_eq!(extra_card_limit("thost:ex_provider", "ae2:speed_card"), Some(6));
        assert_eq!(extra_card_limit("thost:ex_provider", "ae2:fuzzy_card"), None);
    }

    #[test]
    fn bus_speed_and_interface_variants() {
        let bus = HostSpec::new("thost:fast_export", HostKind::ExportBus).with_speed(4);
        assert_eq!(record_host(bus), Ok(true));
        assert_eq!(base_of("thost:fast_export"), "ae2:export_bus");
        assert_eq!(bus_per_run("thost:fast_export", 8), 32);
        assert_eq!(host_slots("thost:fast_export"), None);

        let iface = HostSpec::new("thost:ex_interface", HostKind::Interface { slots: 18 }).with_menu("thost:ex_iface_menu");
        assert_eq!(record_host(iface), Ok(true));
        assert_eq!(base_of("thost:ex_interface"), "ae2:interface");
        assert_eq!(interface_slots("thost:ex_interface"), 18);
        assert_eq!(host_slots("thost:ex_interface"), Some(18));
    }

    #[test]
    fn cell_handler_registration_and_builtin_guard() {
        struct BadHandler;
        impl CellHandler for BadHandler {
            fn is_cell(&self, item: &str) -> bool {
                item == "ae2:item_storage_cell_1k"
            }
            fn open(&self, _: &dyn Host, _: &ItemStack) -> Option<Box<dyn CellInventory>> {
                None
            }
            fn status(&self, _: &ItemStack) -> CellStatus {
                CellStatus::Empty
            }
            fn idle_drain(&self, _: &ItemStack) -> f64 {
                0.0
            }
        }
        static BAD: BadHandler = BadHandler;
        assert!(matches!(register_cell_handler(&BAD), Err(ApiError::Invalid(_))));

        struct GoodHandler;
        impl CellHandler for GoodHandler {
            fn is_cell(&self, item: &str) -> bool {
                item == "thost:infinity_cell"
            }
            fn open(&self, _: &dyn Host, _: &ItemStack) -> Option<Box<dyn CellInventory>> {
                None
            }
            fn status(&self, _: &ItemStack) -> CellStatus {
                CellStatus::NotEmpty
            }
            fn idle_drain(&self, _: &ItemStack) -> f64 {
                8.0
            }
        }
        static GOOD: GoodHandler = GoodHandler;
        assert_eq!(register_cell_handler(&GOOD), Ok(()));
        assert_eq!(register_cell_handler(&GOOD), Ok(()));
        assert!(is_addon_cell("thost:infinity_cell"));
        assert!(!is_addon_cell("thost:other_cell"));
    }

    #[test]
    fn cpu_block_and_cluster_rule_hooks() {
        assert!(matches!(record_cpu_block("thost:bad_cpu", CpuRole::Storage { bytes: 0 }), Err(ApiError::Invalid(_))));
        assert!(matches!(record_cpu_block("thost:bad_acc", CpuRole::Accelerator { threads: 0 }), Err(ApiError::Invalid(_))));

        assert_eq!(record_cpu_block("thost:qc_storage", CpuRole::Storage { bytes: 1_048_576 }), Ok(true));
        assert_eq!(record_cpu_block("thost:qc_storage", CpuRole::Storage { bytes: 1_048_576 }), Ok(false));
        assert!(matches!(record_cpu_block("thost:qc_storage", CpuRole::Unit), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(base_of("thost:qc_storage"), "ae2:crafting_unit");
        assert_eq!(cpu_role("thost:qc_storage"), Some(CpuRole::Storage { bytes: 1_048_576 }));

        struct TestRule;
        impl ClusterRule for TestRule {
            fn owns(&self, block: &str) -> bool {
                block == "thost:qc_storage"
            }
            fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
                blocks.len() >= 2
            }
        }
        static RULE: TestRule = TestRule;
        assert_eq!(register_cluster_rule(&RULE), Ok(()));
        assert_eq!(register_cluster_rule(&RULE), Ok(()));
        assert_eq!(cluster_valid(&[([0, 0, 0], "thost:qc_storage")]), Some(false));
        assert_eq!(cluster_valid(&[([0, 0, 0], "thost:qc_storage"), ([1, 0, 0], "ae2:crafting_unit")]), Some(true));
        assert_eq!(cluster_capacity(&[([0, 0, 0], "thost:qc_storage")]), None);

        struct SizedRule;
        impl ClusterRule for SizedRule {
            fn owns(&self, block: &str) -> bool {
                block == "thost:sized_core"
            }
            fn valid(&self, _: &[(Pos, &str)]) -> bool {
                true
            }
            fn capacity(&self, blocks: &[(Pos, &str)]) -> Option<CpuCapacity> {
                Some(CpuCapacity::new(1000 * blocks.len() as i64, 3))
            }
        }
        static SIZED: SizedRule = SizedRule;
        assert_eq!(register_cluster_rule(&SIZED), Ok(()));
        let sized = [([0, 0, 0], "thost:sized_core"), ([1, 0, 0], "thost:sized_core")];
        assert_eq!(cluster_capacity(&sized), Some(CpuCapacity::new(2000, 3)));
        assert!(cluster_family("thost:sized_core").is_some());
        assert!(cluster_family("thost:qc_storage").is_some());
        assert_ne!(cluster_family("thost:sized_core"), cluster_family("thost:qc_storage"));
    }

    #[test]
    fn a_recorded_cpu_block_opens_the_cpu_screen() {
        assert!(crate::Mod::container_of("thost:menu_cpu").is_none());
        assert_eq!(record_cpu_block("thost:menu_cpu", CpuRole::Unit), Ok(true));
        let container = crate::Mod::container_of("thost:menu_cpu").expect("a CPU block has a container");
        assert_eq!(container.menu.as_deref(), Some("ae2:crafting_cpu"));
    }

    struct TestMatrixRule {
        prefix: &'static str,
        edge: i32,
        cards: fn(usize) -> usize,
        speed: u32,
    }
    impl MatrixRule for TestMatrixRule {
        fn owns(&self, block: &str) -> bool {
            block.starts_with(self.prefix)
        }
        fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
            !blocks.is_empty()
        }
        fn max_edge(&self) -> i32 {
            self.edge
        }
        fn pace(&self, n: usize) -> (usize, u32) {
            ((self.cards)(n), self.speed)
        }
        fn menu(&self) -> &'static str {
            "tmtx:menu"
        }
    }

    #[test]
    fn matrix_hooks_answer_not_a_matrix_for_ae2_blocks() {
        for block in ["ae2:crafting_unit", "ae2:pattern_provider", "ae2:molecular_assembler", "unreg:block"] {
            assert_eq!(matrix_role(block), None, "{block}");
            assert!(matrix_rule(block).is_none(), "{block}");
        }
    }

    #[test]
    fn matrix_block_registration_is_checked() {
        let bad = |block, role, idle| matches!(record_matrix_block(block, role, idle), Err(ApiError::Invalid(_)));
        assert!(bad("", MatrixRole::Casing, 0.5));
        assert!(bad("ae2:crafting_unit", MatrixRole::Casing, 0.5));
        assert!(bad("tmtx:p0", MatrixRole::Pattern { slots: 0 }, 1.0));
        assert!(bad("tmtx:p37", MatrixRole::Pattern { slots: 37 }, 1.0));
        assert!(bad("tmtx:c0", MatrixRole::Crafter { threads: 0 }, 1.0));
        assert!(bad("tmtx:c9", MatrixRole::Crafter { threads: 9 }, 1.0));
        assert!(bad("tmtx:nan", MatrixRole::Casing, f64::NAN));
        assert!(bad("tmtx:neg", MatrixRole::Casing, -0.5));
        assert!(bad("tmtx:inf", MatrixRole::Casing, f64::INFINITY));
        for block in ["tmtx:p0", "tmtx:p37", "tmtx:c0", "tmtx:c9", "tmtx:nan", "tmtx:neg", "tmtx:inf"] {
            assert_eq!(matrix_role(block), None, "{block} was refused");
        }

        let specs = [
            ("tmtx:frame", MatrixRole::Casing, 0.5),
            ("tmtx:wall", MatrixRole::Casing, 0.5),
            ("tmtx:glass", MatrixRole::Casing, 0.5),
            ("tmtx:pattern", MatrixRole::Pattern { slots: 36 }, 1.0),
            ("tmtx:crafter", MatrixRole::Crafter { threads: 8 }, 1.0),
            ("tmtx:speed", MatrixRole::Speed, 1.0),
        ];
        for (block, role, idle) in specs {
            assert_eq!(record_matrix_block(block, role, idle), Ok(true), "{block}");
            assert_eq!(record_matrix_block(block, role, idle), Ok(false), "{block} again");
            assert_eq!(matrix_role(block), Some((role, idle)));
        }
        assert!(matches!(record_matrix_block("tmtx:speed", MatrixRole::Casing, 1.0), Err(ApiError::AlreadyRegistered(_))));
        assert!(matches!(record_matrix_block("tmtx:speed", MatrixRole::Speed, 2.0), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(base_of("tmtx:pattern"), "tmtx:pattern");
    }

    #[test]
    fn matrix_block_never_also_a_cpu_or_host_block() {
        assert_eq!(record_cpu_block("tmtx:was_cpu", CpuRole::Unit), Ok(true));
        assert!(matches!(record_matrix_block("tmtx:was_cpu", MatrixRole::Casing, 0.5), Err(ApiError::AlreadyRegistered(_))));
        let host = HostSpec::new("tmtx:was_host", HostKind::PatternProvider { slots: 9 });
        assert_eq!(record_host(host), Ok(true));
        assert!(matches!(record_matrix_block("tmtx:was_host", MatrixRole::Casing, 0.5), Err(ApiError::AlreadyRegistered(_))));

        assert_eq!(record_matrix_block("tmtx:was_matrix", MatrixRole::Casing, 0.5), Ok(true));
        assert!(matches!(record_cpu_block("tmtx:was_matrix", CpuRole::Unit), Err(ApiError::AlreadyRegistered(_))));
        let host = HostSpec::new("tmtx:was_matrix", HostKind::PatternProvider { slots: 9 });
        assert!(matches!(record_host(host), Err(ApiError::AlreadyRegistered(_))));
    }

    #[test]
    fn matrix_rule_registration_is_checked() {
        static SMALL: TestMatrixRule = TestMatrixRule { prefix: "tmtxr:", edge: 2, cards: |n| n.min(5), speed: 2 };
        static BIG: TestMatrixRule = TestMatrixRule { prefix: "tmtxr:", edge: 18, cards: |n| n.min(5), speed: 2 };
        static SIX_CARDS: TestMatrixRule = TestMatrixRule { prefix: "tmtxr:", edge: 7, cards: |n| n.min(6), speed: 2 };
        static NO_SPEED: TestMatrixRule = TestMatrixRule { prefix: "tmtxr:", edge: 7, cards: |n| n.min(5), speed: 0 };
        static FAST: TestMatrixRule = TestMatrixRule { prefix: "tmtxr:", edge: 7, cards: |n| n.min(5), speed: 9 };
        static LATE_BAD: TestMatrixRule = TestMatrixRule { prefix: "tmtxr:", edge: 7, cards: |n| if n > 4000 { 6 } else { n.min(5) }, speed: 2 };
        for rule in [&SMALL, &BIG, &SIX_CARDS, &NO_SPEED, &FAST, &LATE_BAD] {
            assert!(matches!(record_matrix_rule(rule), Err(ApiError::Invalid(_))));
        }

        static GOOD: TestMatrixRule = TestMatrixRule { prefix: "tmtxr:", edge: 7, cards: |n| n.min(5), speed: 2 };
        static OTHER: TestMatrixRule = TestMatrixRule { prefix: "tmtxr:", edge: 7, cards: |n| n.min(5), speed: 2 };
        assert_eq!(record_matrix_rule(&GOOD), Ok(true));
        assert_eq!(record_matrix_rule(&GOOD), Ok(false));
        assert_eq!(record_matrix_block("tmtxr:core", MatrixRole::Speed, 1.0), Ok(true));
        assert!(matrix_rule("tmtxr:core").is_some_and(|r| r.max_edge() == 7 && r.pace(9) == (5, 2)));
        assert!(matrix_rule("tmtxr:unregistered").is_none());
        assert!(matches!(record_matrix_rule(&OTHER), Err(ApiError::AlreadyRegistered(_))));
        assert!(matrix_rule("ae2:crafting_unit").is_none());
    }

    #[test]
    fn pattern_extension_hooks() {
        struct BadExt;
        impl PatternExtension for BadExt {
            fn item(&self) -> &'static str {
                "ae2:processing_pattern"
            }
            fn processing(&self) -> bool {
                true
            }
            fn input_face(&self, _: &AeKey, _: usize, _: &AeKey, default: Direction) -> Direction {
                default
            }
        }
        static BAD: BadExt = BadExt;
        assert!(matches!(register_pattern_extension(&BAD), Err(ApiError::Invalid(_))));

        struct DirExt;
        impl PatternExtension for DirExt {
            fn item(&self) -> &'static str {
                "thost:dir_pattern"
            }
            fn processing(&self) -> bool {
                true
            }
            fn input_face(&self, _: &AeKey, input: usize, _: &AeKey, default: Direction) -> Direction {
                if input == 0 { Direction::North } else { default }
            }
        }
        struct DupExt;
        impl PatternExtension for DupExt {
            fn item(&self) -> &'static str {
                "thost:dir_pattern"
            }
            fn processing(&self) -> bool {
                true
            }
            fn input_face(&self, _: &AeKey, _: usize, _: &AeKey, default: Direction) -> Direction {
                default
            }
        }
        static DIR: DirExt = DirExt;
        static DUP: DupExt = DupExt;
        assert_eq!(register_pattern_extension(&DIR), Ok(()));
        assert_eq!(register_pattern_extension(&DIR), Ok(()));
        assert!(matches!(register_pattern_extension(&DUP), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(pattern_item("thost:dir_pattern"), Some(true));

        let def = AeKey::item("thost:dir_pattern", "", 0, 0);
        let ing = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        let advanced = HostSpec::new("thost:dir_provider", HostKind::PatternProvider { slots: 9 }).with_advanced_logic();
        assert_eq!(record_host(advanced), Ok(true));
        assert_eq!(input_face("thost:dir_provider", &def, 0, &ing, Direction::Up), Direction::North);
        assert_eq!(input_face("thost:dir_provider", &def, 1, &ing, Direction::Up), Direction::Up);
        assert_eq!(input_face("ae2:pattern_provider", &def, 0, &ing, Direction::Up), Direction::Up);
    }

    #[test]
    fn advanced_logic_is_for_pattern_providers_only() {
        for kind in [HostKind::Interface { slots: 9 }, HostKind::InterfacePart { slots: 9 }, HostKind::ImportBus, HostKind::ExportBus, HostKind::TerminalPart] {
            let spec = HostSpec::new("thost:not_advanced", kind).with_advanced_logic();
            assert!(matches!(validate_host_spec(&spec), Err(ApiError::Invalid(_))), "{kind:?}");
        }
        for kind in [HostKind::PatternProvider { slots: 9 }, HostKind::PatternProviderPart { slots: 9 }] {
            assert!(validate_host_spec(&HostSpec::new("thost:adv", kind).with_advanced_logic()).is_ok());
        }
        let plain = HostSpec::new("thost:plain_provider", HostKind::PatternProvider { slots: 9 });
        assert_eq!(record_host(plain), Ok(true));
        assert!(!is_advanced("thost:plain_provider"));
        assert!(matches!(record_host(plain.with_advanced_logic()), Err(ApiError::AlreadyRegistered(_))));
    }

    struct TestLogic(&'static [&'static str]);
    impl BusLogic for TestLogic {
        fn settings(&self) -> &'static [&'static str] {
            self.0
        }
    }

    struct TestModes(u8);
    impl TerminalModes for TestModes {
        fn modes(&self) -> u8 {
            self.0
        }
        fn inputs(&self, _: u8) -> &'static [usize] {
            &[1]
        }
        fn result(&self, _: &dyn Host, _: LevelRef, _: u8, _: &[Option<ItemStack>], _: Option<&str>, _: Option<&str>) -> Option<ItemStack> {
            None
        }
        fn take(&self, _: &mut dyn ServerHost, _: Pos, _: u128, _: u8, _: &mut [Option<ItemStack>], _: Option<&str>, _: Option<&str>) -> bool {
            false
        }
    }

    #[test]
    fn eae3d_empty_registry_keeps_ae2_answers() {
        assert!(terminal_modes("ae2:crafting_terminal").is_none());
        assert_eq!(item_host("ae2:wireless_terminal"), None);
        assert_eq!(item_host("ae2:wireless_crafting_terminal"), None);
        assert_eq!(stack_multiplier("ae2:interface"), 1);
        assert_eq!(stack_multiplier("ae2:cable_interface"), 1);
        assert_eq!(stack_multiplier("unreg:block"), 1);
        assert_eq!(base_menu("ae2:crafting_terminal"), "ae2:crafting_terminal");
        assert!(!setting_declared("ae2:crafting_terminal", "craftingMode"));
    }

    #[test]
    fn crafting_terminal_variant_stands_in_for_ae2s() {
        let kind = HostKind::CraftingTerminal;
        assert!(kind.is_part() && kind.has_block());
        assert_eq!(kind.slots(), None);
        assert!(validate_host_spec(&HostSpec::new("thost:ct_plain", kind)).is_ok());
        assert_eq!(record_host(HostSpec::new("thost:ct", kind).with_menu("thost:ct_menu")), Ok(true));
        assert_eq!(base_of("thost:ct"), "ae2:crafting_terminal");
        assert_eq!(menu_of("thost:ct"), Some("thost:ct_menu"));
        assert_eq!(menu_base_of("thost:ct_menu"), Some(("ae2:crafting_terminal", 0)));
        assert_eq!(base_menu("thost:ct_menu"), "ae2:crafting_terminal");
        assert!(crate::storage::is_terminal("thost:ct"));
        assert_eq!(crate::storage::view_cell_range("thost:ct"), crate::storage::view_cell_range("ae2:crafting_terminal"));
        assert_eq!(crate::bus::own_slots("thost:ct"), 16);
        assert!(crate::devices::has_screen("thost:ct"));
    }

    #[test]
    fn register_terminal_modes_refuses_what_it_cannot_serve() {
        static MODES: TestModes = TestModes(2);
        static OTHER: TestModes = TestModes(1);
        assert!(matches!(register_terminal_modes("thost:modes_unregistered", &MODES), Err(ApiError::Invalid(_))));
        assert!(matches!(register_terminal_modes("ae2:crafting_terminal", &MODES), Err(ApiError::Invalid(_))));
        assert!(record_host(HostSpec::new("thost:modes_bus", HostKind::StorageBus)).is_ok());
        assert!(matches!(register_terminal_modes("thost:modes_bus", &MODES), Err(ApiError::Invalid(_))));

        assert!(record_host(HostSpec::new("thost:modes_ct", HostKind::CraftingTerminal)).is_ok());
        assert_eq!(register_terminal_modes("thost:modes_ct", &MODES), Ok(()));
        assert_eq!(register_terminal_modes("thost:modes_ct", &MODES), Ok(()));
        assert!(matches!(register_terminal_modes("thost:modes_ct", &OTHER), Err(ApiError::AlreadyRegistered(_))));
        assert!(terminal_modes("thost:modes_ct").is_some_and(|m| std::ptr::addr_eq(m, &MODES)));
        for key in TERMINAL_SETTINGS {
            assert!(setting_declared("thost:modes_ct", key), "{key}");
        }
        assert!(!setting_declared("thost:modes_ct", "oreExp"));
    }

    #[test]
    fn register_item_host_checks_base_and_terminal() {
        const WT: &str = "ae2:wireless_terminal";
        const WCT: &str = "ae2:wireless_crafting_terminal";
        let spec = |id, base, terminal| ItemHostSpec { id, base, menu: "thost:item_menu", own_slots: 0, terminal };
        assert!(record_host(HostSpec::new("thost:item_ct", HostKind::CraftingTerminal)).is_ok());
        assert!(record_host(HostSpec::new("thost:item_pat", HostKind::PatternAccessTerminal).with_menu("thost:item_pat_menu")).is_ok());
        assert!(record_host(HostSpec::new("thost:item_display", HostKind::TerminalPart)).is_ok());

        for base in ["ae2:portable_item_cell_1k", "ae2:network_tool", "thost:item_ct"] {
            assert!(matches!(record_item_host(spec("thost:bad_base", base, "ae2:terminal")), Err(ApiError::Invalid(_))), "{base}");
        }
        for (base, terminal) in [(WCT, "ae2:terminal"), (WCT, "thost:item_pat"), (WT, "thost:item_ct"), (WT, "thost:item_display"), (WT, "ae2:pattern_access_terminal")] {
            assert!(matches!(record_item_host(spec("thost:bad_pair", base, terminal)), Err(ApiError::Invalid(_))), "{base} {terminal}");
        }
        assert!(matches!(record_item_host(spec("ae2:wireless_terminal", WT, "ae2:terminal")), Err(ApiError::Invalid(_))));
        assert_eq!(item_host("thost:bad_pair"), None);

        let ex = spec("thost:wireless_ct", WCT, "thost:item_ct");
        assert_eq!(record_item_host(ex), Ok(true));
        assert_eq!(record_item_host(ex), Ok(false));
        assert!(matches!(record_item_host(ItemHostSpec { own_slots: 9, ..ex }), Err(ApiError::AlreadyRegistered(_))));
        assert_eq!(item_host("thost:wireless_ct"), Some(ex));
        assert_eq!(record_item_host(spec("thost:wireless_pat", WT, "thost:item_pat")), Ok(true));
        assert_eq!(record_item_host(spec("thost:wireless_plain", WT, "ae2:terminal")), Ok(true));
    }

    #[test]
    fn stack_multiplier_is_for_interface_blocks() {
        let spec = |id, kind| HostSpec::new(id, kind).with_menu("thost:over_menu");
        for kind in [HostKind::InterfacePart { slots: 9 }, HostKind::PatternProvider { slots: 36 }, HostKind::StorageBus, HostKind::CraftingTerminal] {
            assert!(matches!(validate_host_spec(&spec("thost:over_bad", kind).with_stack_multiplier(16)), Err(ApiError::Invalid(_))), "{kind:?}");
        }
        let iface = spec("thost:over_iface", HostKind::Interface { slots: 36 });
        assert!(matches!(validate_host_spec(&iface.with_stack_multiplier(0)), Err(ApiError::Invalid(_))));
        assert_eq!(record_host(iface.with_stack_multiplier(16)), Ok(true));
        assert_eq!(stack_multiplier("thost:over_iface"), 16);
    }

    #[test]
    fn empty_registry_has_no_bus_logic() {
        assert!(bus_logic("ae2:storage_bus").is_none());
        assert!(bus_logic("unreg:bus").is_none());
        assert!(!setting_declared("ae2:storage_bus", "oreExp"));
        assert!(!setting_declared("unreg:bus", "oreExp"));
    }

    #[test]
    fn bus_kinds_stand_in_for_their_ae2_parts() {
        let cases = [
            (HostKind::StorageBus, "ae2:storage_bus", "ae2:storage_bus"),
            (HostKind::LevelEmitter, "ae2:level_emitter", "ae2:level_emitter"),
            (HostKind::FormationPlane, "ae2:formation_plane", "ae2:storage_bus"),
        ];
        for (i, (kind, base, menu_base)) in cases.into_iter().enumerate() {
            let id: &'static str = ["thost:kind_storage", "thost:kind_emitter", "thost:kind_plane"][i];
            let menu: &'static str = ["thost:kind_storage_menu", "thost:kind_emitter_menu", "thost:kind_plane_menu"][i];
            assert!(kind.is_part() && !kind.has_block());
            assert_eq!(kind.slots(), None);
            let spec = HostSpec::new(id, kind).with_menu(menu);
            assert!(validate_host_spec(&spec).is_ok());
            assert_eq!(record_host(spec), Ok(true));
            assert_eq!(base_of(id), base);
            assert_eq!(menu_of(id), Some(menu));
            assert_eq!(menu_base_of(menu), Some((menu_base, 0)));
            assert_eq!(host_slots(id), None);
            assert_eq!(bus_per_run(id, 32), 32);
        }
        assert_eq!(crate::parts::kind("thost:kind_storage"), Some(crate::parts::Kind::StorageBus));
        assert_eq!(crate::parts::kind("thost:kind_emitter"), Some(crate::parts::Kind::LevelEmitter));
        assert_eq!(crate::parts::kind("thost:kind_plane"), Some(crate::parts::Kind::StorageBus));
    }

    #[test]
    fn register_bus_logic_refuses_what_it_cannot_serve() {
        static LOGIC: TestLogic = TestLogic(&["oreExp"]);
        static OTHER: TestLogic = TestLogic(&["modid"]);
        assert!(matches!(register_bus_logic("thost:logic_unregistered", &LOGIC), Err(ApiError::Invalid(_))));
        assert!(record_host(HostSpec::new("thost:logic_import", HostKind::ImportBus)).is_ok());
        assert!(matches!(register_bus_logic("thost:logic_import", &LOGIC), Err(ApiError::Invalid(_))));
        assert!(matches!(register_bus_logic("ae2:storage_bus", &LOGIC), Err(ApiError::Invalid(_))));

        assert!(record_host(HostSpec::new("thost:logic_bus", HostKind::StorageBus)).is_ok());
        assert_eq!(register_bus_logic("thost:logic_bus", &LOGIC), Ok(()));
        assert_eq!(register_bus_logic("thost:logic_bus", &LOGIC), Ok(()));
        assert!(matches!(register_bus_logic("thost:logic_bus", &OTHER), Err(ApiError::AlreadyRegistered(_))));
        assert!(bus_logic("thost:logic_bus").is_some_and(|l| std::ptr::addr_eq(l, &LOGIC)));
        assert!(setting_declared("thost:logic_bus", "oreExp"));
        assert!(!setting_declared("thost:logic_bus", "modid"));
        assert!(!setting_declared("thost:logic_import", "oreExp"));
    }

    #[test]
    fn bus_logic_defaults_are_ae2s_answers() {
        let logic = TestLogic(&[]);
        let fields = crate::util::Fields::default();
        let view = part_view("ae2:storage_bus", &fields);
        assert!(logic.settings().is_empty());
        assert_eq!(logic.config_cells(2), None);
        assert!(!logic.config_amounts());
        assert!(!logic.wants_network());
        assert!(logic.emits(&view, 5, false).is_none());
        struct Rule;
        impl KeyRule for Rule {
            fn is_empty(&self) -> bool {
                true
            }
            fn allows(&self, _: &dyn Host, _: &AeKey) -> bool {
                true
            }
        }
        let key = AeKey::item("minecraft:stick", "", 0, 0);
        assert_eq!(Rule.insert_cap(&key, 7), i64::MAX);
        assert!(Rule.shows(&key, 7));
    }

    #[test]
    fn part_view_reads_settings_ghosts_and_flags() {
        use crate::util::{java, set_nbt_i64};
        let mut fields = crate::util::Fields::default();
        let iron = AeKey::item("minecraft:iron_ingot", "", 0, 0);
        let mut cells = vec![None; 63];
        cells[1] = Some((iron.clone(), 10));
        crate::parts::set_ghosts(&mut fields.nbt, &cells);
        fields.nbt.insert(java("x:oreExp"), mod_api::Tag::String(java("c:ingots")));
        fields.nbt.insert(java("x:wrongType"), mod_api::Tag::Long(3));
        set_nbt_i64(&mut fields.nbt, "schedule", 2);

        let view = part_view("ae2:storage_bus", &fields);
        assert_eq!(view.block(), "ae2:storage_bus");
        assert_eq!(view.setting("oreExp").as_deref(), Some("c:ingots"));
        assert_eq!(view.setting("oreExp2"), None);
        assert_eq!(view.setting("wrongType"), None);
        assert_eq!(view.flag("schedule"), 2);
        assert_eq!(view.flag("fuzzy"), 0);
        let config = view.config();
        assert_eq!(config.len(), 18);
        assert_eq!(config[1], Some((iron, 10)));
        assert_eq!(config[0], None);
        assert_eq!(view.cards("ae2:capacity_card"), 0);
        assert_eq!(part_view("ae2:import_bus", &fields).config().len(), 1);
    }

    // ---- API 1.7 (docs/addon-api.md §15)

    #[test]
    fn card_slots_default_to_ae2s_and_validate() {
        assert_eq!(card_slots("ae2:export_bus"), 5);
        assert_eq!(card_slots("unreg:bus"), 5);
        let bus = |id: &'static str, n: usize| HostSpec::new(id, HostKind::ExportBus).with_menu("thost:cards_menu").with_card_slots(n);
        assert_eq!(bus("thost:cards8", 8).card_slots, Some(8));
        assert!(record_host(bus("thost:cards8", 8)).is_ok());
        assert_eq!(card_slots("thost:cards8"), 8);
        assert!(record_host(bus("thost:cards6", 6)).is_ok());
        assert_eq!(card_slots("thost:cards6"), 6);
        for n in [0, 9, 100] {
            assert!(matches!(record_host(bus("thost:cards_bad", n)), Err(ApiError::Invalid(_))), "{n}");
        }
        assert!(matches!(record_host(HostSpec::new("thost:cards_noui", HostKind::ExportBus).with_card_slots(6)), Err(ApiError::Invalid(_))));
        assert!(record_host(HostSpec::new("thost:cards_ae2s", HostKind::ImportBus).with_card_slots(5)).is_ok());
        for kind in [HostKind::LevelEmitter, HostKind::CraftingTerminal, HostKind::StorageMonitor, HostKind::Drive { slots: 10 }] {
            let spec = HostSpec::new("thost:cards_kind", kind).with_menu("thost:cards_menu").with_card_slots(6);
            assert!(matches!(record_host(spec), Err(ApiError::Invalid(_))), "{kind:?}");
        }
        assert_eq!(HostSpec::new("thost:plain", HostKind::ExportBus).card_slots, None);
    }

    #[test]
    fn export_steps_compare_and_unregistered_blocks_have_no_logic() {
        let key = AeKey::item("a:b", "", 0, 0);
        assert_eq!(ExportStep::Stock { key: key.clone(), target: 3 }.clone(), ExportStep::Stock { key: key.clone(), target: 3 });
        assert_ne!(ExportStep::Stock { key: key.clone(), target: 3 }, ExportStep::Key(key.clone()));
        assert_eq!(ImportStep::Excess { key: key.clone(), keep: 1 }.clone(), ImportStep::Excess { key, keep: 1 });
        assert_ne!(ImportStep::Filter, ImportStep::Excess { key: AeKey::item("a:b", "", 0, 0), keep: 0 });
        assert!(bus_logic("thost:never_registered_bus").is_none());
        assert!(bus_logic("ae2:export_bus").is_none());
    }

    struct Silent(#[allow(dead_code)] u8);
    impl MonitorLogic for Silent {}
    struct Counting(#[allow(dead_code)] u8);
    static SILENT: Silent = Silent(0);
    static COUNTING: Counting = Counting(1);
    impl MonitorLogic for Counting {
        fn use_with(&self, held: &str, own: &mut Compound) -> bool {
            own.insert(crate::util::java("n"), mod_api::Tag::Long(1));
            held == "thost:configurator"
        }
    }

    #[test]
    fn monitor_logic_registers_for_monitors_only() {
        assert!(!is_storage_monitor("ae2:storage_monitor"));
        assert!(monitor_logic("thost:never_registered_monitor").is_none());
        assert!(matches!(register_monitor_logic("thost:never_registered_monitor", &SILENT), Err(ApiError::Invalid(_))));
        record_host(HostSpec::new("thost:monitor", HostKind::StorageMonitor)).expect("record monitor");
        assert!(is_storage_monitor("thost:monitor"));
        assert_eq!(base_of("thost:monitor"), "ae2:storage_monitor");
        assert_eq!(host_slots("thost:monitor"), None);
        assert!(monitor_logic("thost:monitor").is_none());
        assert_eq!(register_monitor_logic("thost:monitor", &SILENT), Ok(()));
        assert_eq!(register_monitor_logic("thost:monitor", &SILENT), Ok(()));
        assert_eq!(register_monitor_logic("thost:monitor", &COUNTING), Err(ApiError::AlreadyRegistered("thost:monitor".to_owned())));
        assert!(monitor_logic("thost:monitor").is_some());
        record_host(HostSpec::new("thost:monitor_bus", HostKind::ExportBus)).expect("record bus");
        assert!(matches!(register_monitor_logic("thost:monitor_bus", &SILENT), Err(ApiError::Invalid(_))));
        assert!(matches!(record_host(HostSpec::new("thost:monitor_menu", HostKind::StorageMonitor).with_menu("thost:m")), Err(ApiError::Invalid(_))));
    }

    #[test]
    fn monitor_logic_defaults_leave_ae2s_monitor_alone() {
        let mut own = Compound::new();
        assert!(!Silent(0).use_with("minecraft:stick", &mut own));
        Silent(0).tick(&MonitorView { key: None, amount: 0, craftable: false, active: false, game_tick: 0 }, &mut own);
        assert!(own.is_empty());
        assert!(Counting(1).use_with("thost:configurator", &mut own));
        assert!(!Counting(1).use_with("", &mut own));
    }
}
