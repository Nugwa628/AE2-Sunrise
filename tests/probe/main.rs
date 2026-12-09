use mod_ae2::api::{
    self, Actionable, AeKey, AmountFormat, ApiError, ExternalNode, FuzzyMode, GenericStack,
    KeyType, MachineTime, Pos,
    crafting::{self, CraftingLink, JobState, Requester},
    device::{self, DeviceNode},
    hosts::{
        self, CellHandler, CellInventory, CellStatus, ClusterRule, CpuRole, HostKind, HostSpec,
        MatrixRole, MatrixRule, PatternExtension,
    },
    keys::{self, KeyBridge, KeyTypeSpec},
    menu, player, storage, wireless,
};
use mod_api::{ClientHost, Direction, DrawContext, Host, ItemStack, LevelRef, Registrar, ServerHost};

struct ProbeGasBridge;

impl KeyBridge for ProbeGasBridge {
    fn insert(
        &self,
        _host: &mut dyn ServerHost,
        _level: LevelRef,
        _pos: Pos,
        _face: Direction,
        _key: &AeKey,
        _amount: i64,
        _mode: Actionable,
    ) -> i64 {
        0
    }

    fn extract(
        &self,
        _host: &mut dyn ServerHost,
        _level: LevelRef,
        _pos: Pos,
        _face: Direction,
        _key: &AeKey,
        _amount: i64,
        _mode: Actionable,
    ) -> i64 {
        0
    }

    fn list(&self, _host: &mut dyn ServerHost, _level: LevelRef, _pos: Pos, _face: Direction) -> Vec<(AeKey, i64)> {
        Vec::new()
    }

    fn draw(&self, _host: &dyn ClientHost, _d: &mut dyn DrawContext, _key: &AeKey, _at: [f32; 2]) {}

    fn name(&self, _host: &dyn ClientHost, key: &AeKey) -> String {
        format!("Probe Gas ({})", key.id())
    }
}

struct ProbeInfinityCell {
    key: AeKey,
}

impl CellInventory for ProbeInfinityCell {
    fn insert(&mut self, _key: &AeKey, _amount: i64, _mode: Actionable) -> i64 {
        0
    }

    fn extract(&mut self, key: &AeKey, amount: i64, _mode: Actionable) -> i64 {
        if key == &self.key { amount.max(0) } else { 0 }
    }

    fn list(&self) -> Vec<(AeKey, i64)> {
        vec![(self.key.clone(), i64::MAX / 2)]
    }

    fn status(&self) -> CellStatus {
        CellStatus::NotEmpty
    }

    fn idle_drain(&self) -> f64 {
        1.0
    }

    fn persist(&mut self, _stack: &mut ItemStack) -> bool {
        false
    }
}

struct ProbeCellHandler;

impl CellHandler for ProbeCellHandler {
    fn is_cell(&self, item: &str) -> bool {
        item == "probe:infinity_cell"
    }

    fn open(&self, _host: &dyn Host, _stack: &ItemStack) -> Option<Box<dyn CellInventory>> {
        Some(Box::new(ProbeInfinityCell {
            key: AeKey::item("minecraft:cobblestone", "", 0, 0),
        }))
    }

    fn status(&self, _stack: &ItemStack) -> CellStatus {
        CellStatus::NotEmpty
    }

    fn idle_drain(&self, _stack: &ItemStack) -> f64 {
        1.0
    }
}

struct BadBuiltinCellHandler;

impl CellHandler for BadBuiltinCellHandler {
    fn is_cell(&self, item: &str) -> bool {
        item == "ae2:item_storage_cell_64k"
    }

    fn open(&self, _host: &dyn Host, _stack: &ItemStack) -> Option<Box<dyn CellInventory>> {
        None
    }

    fn status(&self, _stack: &ItemStack) -> CellStatus {
        CellStatus::Empty
    }

    fn idle_drain(&self, _stack: &ItemStack) -> f64 {
        0.0
    }
}

struct ProbeClusterRule;

impl ClusterRule for ProbeClusterRule {
    fn owns(&self, block: &str) -> bool {
        block == "probe:quantum_core"
    }

    fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
        blocks.iter().any(|(_, b)| *b == "probe:quantum_core")
    }
}

struct ProbePatternExtension;

impl PatternExtension for ProbePatternExtension {
    fn item(&self) -> &'static str {
        "probe:directional_pattern"
    }

    fn processing(&self) -> bool {
        true
    }

    fn input_face(&self, _pattern: &AeKey, _input_index: usize, _key: &AeKey, _default: Direction) -> Direction {
        Direction::Up
    }
}

static PROBE_GAS_BRIDGE: ProbeGasBridge = ProbeGasBridge;
static PROBE_CELL_HANDLER: ProbeCellHandler = ProbeCellHandler;
static BAD_CELL_HANDLER: BadBuiltinCellHandler = BadBuiltinCellHandler;
struct ProbeMatrixRule;

impl MatrixRule for ProbeMatrixRule {
    fn owns(&self, block: &str) -> bool {
        block.starts_with("probe:matrix_")
    }

    fn valid(&self, blocks: &[(Pos, &str)]) -> bool {
        blocks.len() > 1
    }

    fn max_edge(&self) -> i32 {
        7
    }

    fn pace(&self, speed_cores: usize) -> (usize, u32) {
        (speed_cores.min(5), 2)
    }

    fn menu(&self) -> &'static str {
        "probe:matrix"
    }
}

static PROBE_MATRIX_RULE: ProbeMatrixRule = ProbeMatrixRule;
static PROBE_CLUSTER_RULE: ProbeClusterRule = ProbeClusterRule;
static PROBE_PATTERN_EXT: ProbePatternExtension = ProbePatternExtension;

#[test]
fn probe_shared_api_surface() {
    assert_eq!(api::api_version(), api::API_VERSION);
    assert_eq!(api::API_VERSION, (1, 7));

    let ext = ExternalNode::cable(true, 0b111111);
    assert!(ext.dense);
    assert_eq!(ext.sides, 0b111111);

    let mt = MachineTime { ticks: 40.0, latency: 80.0, done: Some(10.0) };
    assert_eq!(mt.ticks, 40.0);

    fn probe_machine(
        _: &dyn Host,
        _: LevelRef,
        _: [i32; 3],
        _: &str,
        _: &[(&str, i64)],
    ) -> Option<MachineTime> {
        None
    }
    api::register_machine(probe_machine);

    let stack = GenericStack {
        what: AeKey::item("minecraft:diamond", "", 0, 0),
        amount: 64,
    };
    assert_eq!(stack.amount, 64);
    let _ = (Actionable::Simulate, Actionable::Modulate, AmountFormat::Slot, FuzzyMode::IgnoreAll);
    assert_eq!(ApiError::NotOnGrid.to_string(), "not on a grid");
}

#[test]
fn probe_seam_storage_keys_and_signatures() {
    let item = AeKey::item("minecraft:diamond", "", 0, 0);
    let encoded_item = storage::key_to_string(&item);
    assert_eq!(encoded_item, "minecraft:diamond|0|0|");
    assert_eq!(storage::key_from_string(&encoded_item), Some(item));

    let fluid = AeKey::fluid("minecraft:water", "");
    let encoded_fluid = storage::key_to_string(&fluid);
    assert_eq!(encoded_fluid, "~minecraft:water|0|0|");
    assert_eq!(storage::key_from_string(&encoded_fluid), Some(fluid));

    let _gs: fn(&dyn Host, Pos) -> Option<storage::GridStatus> = storage::grid_status;
    let _list: fn(&mut dyn ServerHost, Pos) -> Vec<(AeKey, i64)> = storage::list;
    let _amt: fn(&mut dyn ServerHost, Pos, &AeKey) -> i64 = storage::amount_of;
    let _ins: fn(&mut dyn ServerHost, Pos, &AeKey, i64, Actionable) -> i64 = storage::insert;
    let _ext: fn(&mut dyn ServerHost, Pos, &AeKey, i64, Actionable) -> i64 = storage::extract;
    let _en: fn(&dyn Host, Pos) -> Option<storage::Energy> = storage::energy;
    let _een: fn(&dyn Host, Pos, f64, Actionable) -> f64 = storage::extract_energy;
    let _ien: fn(&dyn Host, Pos, f64, Actionable) -> f64 = storage::inject_energy;
    let _fe: fn() -> f64 = storage::ae_per_fe;
    let _mult: fn() -> f64 = storage::power_usage_multiplier;
    let _idle: fn(&dyn Host, Pos) -> Option<f64> = storage::idle_power;
    let _kos: fn(&dyn Host, &ItemStack) -> AeKey = storage::key_of_stack;
    let _sok: fn(&dyn Host, &AeKey, u32) -> Option<ItemStack> = storage::stack_of_key;
}

#[test]
fn probe_seam_crafting_links_and_signatures() {
    let link = CraftingLink::from_id(0xDEAD_BEEF_1234_5678);
    assert_eq!(link.id(), 0xDEAD_BEEF_1234_5678);
    assert_eq!(crafting::status(link), JobState::Unknown);

    let requester = Requester {
        dimension: "minecraft:overworld",
        pos: [100, 64, 100],
    };
    assert!(crafting::links_of(requester).is_empty());
    assert!(crafting::take_ended(requester).is_empty());

    let _ic: fn(&dyn Host, Pos, &AeKey) -> bool = crafting::is_craftable;
    let _cs: fn(&dyn Host, Pos) -> Vec<AeKey> = crafting::craftables;
    let _ir: fn(&dyn Host, Pos, Option<&AeKey>) -> bool = crafting::is_requesting;
    let _req: fn(&mut dyn ServerHost, Pos, &AeKey, i64, Requester) -> Result<(CraftingLink, i64), ApiError> =
        crafting::request;
    let _can: fn(&mut dyn ServerHost, CraftingLink) -> bool = crafting::cancel;
}

#[test]
fn probe_seam_keys_registry_and_roundtrip() {
    assert_eq!(keys::key_type("ae2:i"), Some(KeyType::Items));
    assert_eq!(keys::key_type("ae2:f"), Some(KeyType::Fluids));

    let mut spec = KeyTypeSpec::new("probe:gas", "gui.probe.Gas")
        .with_units(1000, 125, 8000, Some("mB"));
    spec.transfer_factor = 1000.0;

    let gas = keys::register_key_type(spec, &PROBE_GAS_BRIDGE).expect("register probe:gas");
    assert!(gas.index() >= 2);
    assert_eq!(keys::register_key_type(spec, &PROBE_GAS_BRIDGE), Ok(gas));
    assert_eq!(keys::key_type("probe:gas"), Some(gas));
    assert!(keys::key_types().contains(&gas));
    assert_eq!(keys::spec_of(gas), spec);

    let conflicting = KeyTypeSpec::new("probe:gas", "gui.probe.GasOther");
    assert!(matches!(
        keys::register_key_type(conflicting, &PROBE_GAS_BRIDGE),
        Err(ApiError::AlreadyRegistered(_))
    ));
    assert!(matches!(
        keys::register_key_type(KeyTypeSpec::new("ae2:i", "x"), &PROBE_GAS_BRIDGE),
        Err(ApiError::AlreadyRegistered(_))
    ));

    let k = keys::key(gas, "probe:oxygen", "");
    assert_eq!(k.key_type(), gas);
    assert_eq!(k.id(), "probe:oxygen");
    let encoded = storage::key_to_string(&k);
    assert_eq!(encoded, "^probe:gas^probe:oxygen|0|0|");
    assert_eq!(storage::key_from_string(&encoded), Some(k));
}

#[test]
fn probe_seam_hosts_registries_and_signatures() {
    let spec_36 = HostSpec::new("probe:extended_provider", HostKind::PatternProvider { slots: 36 })
        .with_menu("probe:extended_provider")
        .with_idle_power(2.0);
    assert_eq!(spec_36.id, "probe:extended_provider");
    assert_eq!(spec_36.menu, Some("probe:extended_provider"));
    assert_eq!(hosts::host_slots("probe:unregistered"), None);

    assert_eq!(hosts::register_cell_handler(&PROBE_CELL_HANDLER), Ok(()));
    assert_eq!(hosts::register_cell_handler(&PROBE_CELL_HANDLER), Ok(()));
    assert!(matches!(
        hosts::register_cell_handler(&BAD_CELL_HANDLER),
        Err(ApiError::Invalid(_))
    ));

    assert_eq!(hosts::register_cluster_rule(&PROBE_CLUSTER_RULE), Ok(()));
    assert_eq!(PROBE_CLUSTER_RULE.capacity(&[]), None);
    let capacity = hosts::CpuCapacity::new(5, 7);
    assert_eq!((capacity.bytes, capacity.co_processors), (5, 7));
    assert_eq!(hosts::register_pattern_extension(&PROBE_PATTERN_EXT), Ok(()));
    assert_eq!(hosts::register_pattern_extension(&PROBE_PATTERN_EXT), Ok(()));

    let _ = CpuRole::Storage { bytes: 1_048_576 };
    let _ = CpuRole::Accelerator { threads: 4 };
    let _rh: fn(&mut dyn Registrar, HostSpec) -> Result<(), ApiError> = hosts::register_host;
    let _rc: fn(&mut dyn Registrar, &'static str, CpuRole) -> Result<(), ApiError> = hosts::register_cpu_block;
    let _bc: fn(&dyn Host, &ItemStack, KeyType, i64, i32, f64) -> Box<dyn CellInventory> = hosts::basic_cell;
    assert!(spec_36.with_advanced_logic().advanced && !spec_36.advanced);
    let _pl: fn(&ItemStack) -> Option<(Vec<(AeKey, i64)>, Vec<(AeKey, i64)>)> = hosts::pattern_lists;
    let _rt: fn(&dyn Host, &ItemStack, &str) -> Option<ItemStack> = hosts::retag_pattern;
    let _pt: fn(&dyn ClientHost, &ItemStack) -> Vec<String> = hosts::pattern_tooltip;
    let _lk: fn(&mut dyn Registrar, &'static str) = hosts::register_pattern_look;
    let _rmb: fn(&mut dyn Registrar, &'static str, MatrixRole, f64) -> Result<(), ApiError> = hosts::register_matrix_block;
    let _rmr: fn(&mut dyn Registrar, &'static dyn MatrixRule) -> Result<(), ApiError> = hosts::register_matrix_rule;
    let _ = [MatrixRole::Casing, MatrixRole::Pattern { slots: 36 }, MatrixRole::Crafter { threads: 8 }, MatrixRole::Speed];
    assert_eq!(PROBE_MATRIX_RULE.pace(9), (5, 2));
}

#[test]
fn probe_seam_device_builders_and_signatures() {
    let node = DeviceNode::new(0b111111, 1.5);
    assert_eq!(node.sides, 0b111111);
    assert_eq!(node.idle_power, 1.5);
    assert!(node.requires_channel);
    assert_eq!(node.owner, None);

    let passive = node.without_channel().owned_by(7);
    assert!(!passive.requires_channel);
    assert_eq!(passive.owner, Some(7));

    let _rep: fn(&mut dyn ServerHost, Pos, DeviceNode) = device::report_device_node;
    let _rem: fn(&mut dyn ServerHost, Pos) = device::remove_device_node;
    let _st: fn(&dyn Host, Pos) -> Option<storage::GridStatus> = device::device_status;
}

#[test]
fn probe_seam_menu_consts_and_signatures() {
    assert_ne!(menu::PROVIDER_BLOCKING, menu::PROVIDER_LOCK);
    assert_ne!(menu::PROVIDER_LOCK, menu::PROVIDER_SHOW_IN_ACCESS_TERMINAL);
    assert_ne!(menu::PROVIDER_SHOW_IN_ACCESS_TERMINAL, menu::PROVIDER_PRIORITY);
    assert_ne!(menu::PROVIDER_FILTERED_IMPORT, menu::PROVIDER_SHOW_IN_ACCESS_TERMINAL);

    let _kn: fn(&dyn ClientHost, &AeKey) -> String = menu::key_name;
    let _dk: fn(&dyn ClientHost, &mut dyn DrawContext, &AeKey, [f32; 2], Option<&str>) = menu::draw_key;
    let _sa: fn(&mut dyn DrawContext, &str, [f32; 2]) = menu::slot_amount;
    let _ft: fn(&dyn DrawContext, &str, f32) -> String = menu::fit_text;
    let _tr: fn(&dyn ClientHost, &str, &str) -> String = menu::translate;
    let _sp: fn(&mut dyn DrawContext, [f32; 2], f32, usize) = menu::side_panel;
    let _sb: fn(&mut dyn DrawContext, [f32; 2], [f32; 2], [f32; 2]) = menu::state_button;
    let _sl: fn(&str, usize, &ItemStack) -> (bool, u32) = menu::slot_accepts;
    let _oh: fn(&mut dyn ServerHost, u128, Pos) -> bool = menu::open_host_screen;

    assert_ne!(menu::MATRIX_CANCEL, menu::MATRIX_SHOW);
    assert_ne!(menu::MATRIX_CANCEL, menu::matrix_slot_button(0, 0, menu::PatternClick::Pickup));
    let _mv: fn() -> Option<menu::MatrixView> = menu::client_matrix_view;
    assert_eq!(menu::client_matrix_view(), None);
}

#[test]
fn probe_armor_seams() {
    struct Listener;
    impl player::PlayerHooks for Listener {}
    player::register_player_hooks(&Listener);
    wireless::register_linkable("probe:linked_armor");

    let _lk: fn(&ItemStack) -> Option<(String, Pos)> = wireless::link_of;
    let _ln: fn(&dyn Host, &(String, Pos)) -> Option<wireless::LinkedNode> = wireless::linked_node;
    let _ll: fn(&mut dyn ServerHost, wireless::LinkedNode) -> Vec<(AeKey, i64)> = wireless::linked_list;
    let _li: fn(&mut dyn ServerHost, wireless::LinkedNode, &AeKey, i64, Actionable) -> i64 = wireless::linked_insert;
    let _le: fn(&mut dyn ServerHost, wireless::LinkedNode, &AeKey, i64, Actionable) -> i64 = wireless::linked_extract;
    let _ie: fn(&dyn Host, wireless::LinkedNode, f64, Actionable) -> f64 = wireless::linked_inject_energy;
    let _ee: fn(&dyn Host, wireless::LinkedNode, f64, Actionable) -> f64 = wireless::linked_extract_energy;
    let _ic: fn(&dyn Host, wireless::LinkedNode, &AeKey) -> bool = wireless::linked_is_craftable;
    let _wb: fn(&mut dyn ServerHost, u128, i32) -> bool = menu::open_item_cell_workbench;
    let _ca: fn(&mut dyn ServerHost, u128, i32, wireless::LinkedNode, &AeKey) -> bool = menu::open_craft_amount;
    let _pi: fn(&mut dyn Registrar, &'static str, f64, f64) = storage::register_powered_item;
    let _ip: fn(&ItemStack) -> f64 = storage::item_power;
    let _sp: fn(&mut ItemStack, f64) = storage::set_item_power;
}

#[test]
fn probe_aae6_seams() {
    use mod_api::{ClientHost, Compound};
    struct ProbeBus;
    impl hosts::BusLogic for ProbeBus {
        fn export_steps(&self, _: &dyn Host, _: &hosts::PartView<'_>, _: &[(AeKey, i64)]) -> Option<Vec<hosts::ExportStep>> {
            Some(vec![hosts::ExportStep::Stock { key: AeKey::item("probe:stick", "", 0, 0), target: 64 }])
        }
        fn import_steps(&self, _: &dyn Host, _: &hosts::PartView<'_>) -> Option<Vec<hosts::ImportStep>> {
            Some(vec![hosts::ImportStep::Excess { key: AeKey::item("probe:stick", "", 0, 0), keep: 64 }, hosts::ImportStep::Filter])
        }
    }
    struct ProbeMonitor;
    impl hosts::MonitorLogic for ProbeMonitor {
        fn tick(&self, view: &hosts::MonitorView<'_>, own: &mut Compound) {
            let _ = (view.key, view.amount, view.craftable, view.active, view.game_tick, own);
        }
        fn use_with(&self, held: &str, _own: &mut Compound) -> bool {
            held == "probe:configurator"
        }
        fn line(&self, _host: &dyn ClientHost, _own: &Compound) -> Option<(String, u32)> {
            Some(("+1/s".to_owned(), 0xFF55_FF55))
        }
    }
    static BUS: ProbeBus = ProbeBus;
    static MONITOR: ProbeMonitor = ProbeMonitor;

    assert_eq!(HostSpec::new("probe:io", HostKind::ExportBus).card_slots, None);
    assert_eq!(HostSpec::new("probe:io", HostKind::ExportBus).with_card_slots(8).card_slots, Some(8));
    assert_eq!(HostSpec::new("probe:monitor", HostKind::StorageMonitor).kind, HostKind::StorageMonitor);
    assert_eq!(hosts::register_monitor_logic("probe:unregistered_monitor", &MONITOR), Err(ApiError::Invalid("probe:unregistered_monitor is not a registered host".to_owned())));
    assert_eq!(hosts::register_bus_logic("probe:unregistered_bus", &BUS), Err(ApiError::Invalid("probe:unregistered_bus is not a registered host".to_owned())));

    let _rm: fn(&'static str, &'static dyn hosts::MonitorLogic) -> Result<(), ApiError> = hosts::register_monitor_logic;
    let _dp: fn(&dyn Host, &ItemStack) -> Option<crafting::PatternView> = crafting::decode_pattern;
    let input = crafting::PatternInputView { possible: vec![], multiplier: 1, remainders: vec![], substitute: false };
    assert_eq!(input.multiplier, 1);

    struct Listener;
    impl player::PlayerHooks for Listener {
        fn client_item_extensions(&self, _event: &mut mod_api::RegisterClientItemExtensionsEvent<'_>) {}
    }
    player::register_player_hooks(&Listener);
}
