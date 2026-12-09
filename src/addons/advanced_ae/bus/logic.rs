//! The three advanced buses' hosts and logic: ME Stock Export, Import Export and Advanced IO (upstream `StockExportBusPart`, `ImportExportBusPart`, `AdvancedIOBusPart`).

use crate::addons::advanced_ae::crafter::wire::{AIO_BUS, BUS_CARDS, IE_BUS, STOCK_BUS};
use crate::api::AeKey;
use crate::api::hosts::{BusLogic, ExportStep, HostKind, HostSpec, ImportStep, PartView, register_bus_logic, register_host};
use mod_api::{Host, Registrar};

/// The Advanced IO bus's setting: "YES" imports what exceeds the config amounts, "NO" keeps it; unset is YES.
pub(super) const REGULATE_STOCK: &str = "regulate_stock";

/// Upstream's cells: 63 in all, 18 open and nine more for each capacity card.
pub(super) fn grid_cells(capacity: usize) -> (usize, usize) {
    (63, (18 + 9 * capacity).min(63))
}

/// StockExportBusPart.doBusWork: each cell with an amount keeps that much of its key in the container.
pub(super) fn stock_steps(config: &[Option<(AeKey, i64)>]) -> Vec<ExportStep> {
    config.iter().flatten().filter(|(_, target)| *target > 0).map(|(key, target)| ExportStep::Stock { key: key.clone(), target: *target }).collect()
}

/// AdvancedIOBusPart's regulation: each cell with an amount imports what the container holds above it.
pub(super) fn excess_steps(config: &[Option<(AeKey, i64)>]) -> Vec<ImportStep> {
    config.iter().flatten().filter(|(_, keep)| *keep > 0).map(|(key, keep)| ImportStep::Excess { key: key.clone(), keep: *keep }).collect()
}

/// Whether the setting as saved asks for regulation: everything but an explicit NO.
pub(super) fn regulates(setting: Option<&str>) -> bool {
    !setting.is_some_and(|s| s.trim().eq_ignore_ascii_case("no"))
}

/// Which bus a logic serves; one byte, so each static has an address of its own (`register_bus_logic` compares them).
pub(super) enum Variant {
    Stock,
    ImportExport,
    AdvancedIo,
}

impl Variant {
    fn amounts(&self) -> bool {
        !matches!(self, Self::ImportExport)
    }
}

impl BusLogic for Variant {
    fn settings(&self) -> &'static [&'static str] {
        match self {
            Self::AdvancedIo => &[REGULATE_STOCK],
            Self::Stock | Self::ImportExport => &[],
        }
    }

    fn config_cells(&self, capacity: usize) -> Option<(usize, usize)> {
        Some(grid_cells(capacity))
    }

    fn config_amounts(&self) -> bool {
        self.amounts()
    }

    fn export_steps(&self, _host: &dyn Host, part: &PartView<'_>, _network: &[(AeKey, i64)]) -> Option<Vec<ExportStep>> {
        self.amounts().then(|| stock_steps(&part.config()))
    }

    fn import_steps(&self, _host: &dyn Host, part: &PartView<'_>) -> Option<Vec<ImportStep>> {
        match self {
            Self::Stock => None,
            Self::ImportExport => Some(vec![ImportStep::Filter]),
            Self::AdvancedIo => {
                let mut steps = if regulates(part.setting(REGULATE_STOCK).as_deref()) { excess_steps(&part.config()) } else { Vec::new() };
                steps.push(ImportStep::Filter);
                Some(steps)
            }
        }
    }
}

static STOCK_LOGIC: Variant = Variant::Stock;
static IE_LOGIC: Variant = Variant::ImportExport;
static AIO_LOGIC: Variant = Variant::AdvancedIo;

/// One bus: its host id (also its menu), pace, upgrade slots (None: AE2's 5) and logic.
pub(super) struct Bus {
    pub(super) id: &'static str,
    speed: u32,
    card_slots: Option<usize>,
    logic: &'static dyn BusLogic,
}

impl Bus {
    pub(super) fn spec(&self) -> HostSpec {
        let spec = HostSpec::new(self.id, HostKind::ExportBus).with_menu(self.id).with_speed(self.speed).with_extra_cards(&BUS_CARDS);
        self.card_slots.map_or(spec, |n| spec.with_card_slots(n))
    }
}

pub(super) static BUSES: [Bus; 3] = [
    Bus { id: STOCK_BUS, speed: 1, card_slots: Some(6), logic: &STOCK_LOGIC },
    Bus { id: IE_BUS, speed: 1, card_slots: None, logic: &IE_LOGIC },
    Bus { id: AIO_BUS, speed: 8, card_slots: Some(8), logic: &AIO_LOGIC },
];

pub(super) fn register(r: &mut dyn Registrar) {
    for bus in &BUSES {
        if let Err(e) = register_host(r, bus.spec()) {
            panic!("advanced_ae: register_host {}: {e:?}", bus.id);
        }
        if let Err(e) = register_bus_logic(bus.id, bus.logic) {
            panic!("advanced_ae: register_bus_logic {}: {e:?}", bus.id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::hosts::{base_of, bus_logic, card_slots, menu_of, part_view, record_host, setting_declared};
    use mod_api::{JavaString, ModBlockEntity, Tag};

    type Fields = <ModBlockEntity as std::ops::Deref>::Target;

    struct Stub;
    impl Host for Stub {}
    mod_api::impl_host_areas!(Stub);

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn fields(ghosts: &str, regulate: Option<&str>) -> Fields {
        let mut fields = Fields::default();
        fields.nbt.insert(JavaString::from("ghosts"), Tag::String(JavaString::from(ghosts)));
        if let Some(value) = regulate {
            fields.nbt.insert(JavaString::from(format!("x:{REGULATE_STOCK}").as_str()), Tag::String(JavaString::from(value)));
        }
        fields
    }

    const CELLS: &str = "minecraft:cobblestone|0|0| 64;;minecraft:stick|0|0| 0;~minecraft:water|0|0| 4000";

    fn recorded(n: usize) -> &'static str {
        record_host(BUSES[n].spec()).unwrap();
        register_bus_logic(BUSES[n].id, BUSES[n].logic).unwrap();
        BUSES[n].id
    }

    fn stock(id: &str, amount: i64) -> ExportStep {
        ExportStep::Stock { key: item(id), target: amount }
    }

    #[test]
    fn the_three_specs_are_export_buses_with_their_own_menu_pace_and_cards() {
        let ids = BUSES.iter().map(|b| b.id).collect::<Vec<_>>();
        assert_eq!(ids, ["advanced_ae:stock_export_bus_part", "advanced_ae:import_export_bus_part", "advanced_ae:advanced_io_bus_part"]);
        for bus in &BUSES {
            let spec = bus.spec();
            assert_eq!((spec.kind, spec.menu, spec.idle_power), (HostKind::ExportBus, Some(bus.id), None));
            assert_eq!(spec.extra_cards, BUS_CARDS);
        }
        assert_eq!(BUSES.iter().map(|b| b.spec().speed).collect::<Vec<_>>(), [1, 1, 8]);
        assert_eq!(BUSES.iter().map(|b| b.spec().card_slots).collect::<Vec<_>>(), [Some(6), None, Some(8)]);
    }

    #[test]
    fn the_hosts_record_their_upgrade_slots_and_take_their_logic() {
        for n in 0..3 {
            let id = recorded(n);
            assert_eq!(register_bus_logic(id, BUSES[n].logic), Ok(()));
            assert_eq!(register_bus_logic(id, BUSES[n].logic), Ok(()));
            assert_eq!(base_of(id), "ae2:export_bus");
            assert_eq!(menu_of(id), Some(id));
            assert!(bus_logic(id).is_some_and(|l| std::ptr::addr_eq(l, BUSES[n].logic)));
        }
        assert_eq!([STOCK_BUS, IE_BUS, AIO_BUS].map(card_slots), [6, 5, 8]);
    }

    #[test]
    fn the_logics_are_distinct_statics() {
        let addr = |l: &'static dyn BusLogic| (l as *const dyn BusLogic).cast::<u8>() as usize;
        let addrs = BUSES.iter().map(|b| addr(b.logic)).collect::<Vec<_>>();
        assert!(addrs[0] != addrs[1] && addrs[1] != addrs[2] && addrs[0] != addrs[2]);
        assert!(std::mem::size_of::<Variant>() > 0);
        assert!(register_bus_logic(recorded(0), BUSES[1].logic).is_err());
    }

    #[test]
    fn config_cells_open_18_and_nine_a_capacity_card() {
        assert_eq!((0..=5).map(grid_cells).collect::<Vec<_>>(), [(63, 18), (63, 27), (63, 36), (63, 45), (63, 54), (63, 63)]);
        assert_eq!(grid_cells(9), (63, 63));
        for bus in &BUSES {
            assert_eq!([0, 2, 5].map(|c| bus.logic.config_cells(c)), [Some((63, 18)), Some((63, 36)), Some((63, 63))]);
        }
    }

    #[test]
    fn only_the_stock_and_advanced_io_buses_keep_amounts() {
        assert_eq!(BUSES.iter().map(|b| b.logic.config_amounts()).collect::<Vec<_>>(), [true, false, true]);
        assert_eq!(BUSES.iter().map(|b| b.logic.wants_network()).collect::<Vec<_>>(), [false, false, false]);
    }

    #[test]
    fn regulate_stock_is_declared_by_the_advanced_io_bus_only() {
        let ids = [recorded(0), recorded(1), recorded(2)];
        assert_eq!(BUSES.iter().map(|b| b.logic.settings()).collect::<Vec<_>>(), [&[][..], &[][..], &["regulate_stock"][..]]);
        assert_eq!(ids.map(|id| setting_declared(id, "regulate_stock")), [false, false, true]);
    }

    #[test]
    fn regulation_is_on_unless_the_setting_says_no() {
        assert!(regulates(None) && regulates(Some("YES")) && regulates(Some("")) && regulates(Some("garbage")));
        assert!(!regulates(Some("NO")) && !regulates(Some(" no ")));
    }

    #[test]
    fn stock_steps_target_each_cell_with_an_amount() {
        let config = vec![Some((item("minecraft:cobblestone"), 64)), None, Some((item("minecraft:stick"), 0)), Some((AeKey::fluid("minecraft:water", ""), 4000))];
        assert_eq!(stock_steps(&config), [stock("minecraft:cobblestone", 64), ExportStep::Stock { key: AeKey::fluid("minecraft:water", ""), target: 4000 }]);
        assert!(stock_steps(&vec![None; 63]).is_empty());
    }

    #[test]
    fn excess_steps_keep_each_cells_amount() {
        let config = vec![Some((item("minecraft:cobblestone"), 64)), None, Some((item("minecraft:stick"), 0))];
        assert_eq!(excess_steps(&config), [ImportStep::Excess { key: item("minecraft:cobblestone"), keep: 64 }]);
    }

    #[test]
    fn the_stock_and_advanced_io_buses_export_stock_steps_and_the_import_export_bus_runs_ae2s_export() {
        let steps = |n: usize| {
            let id = recorded(n);
            let fields = fields(CELLS, None);
            BUSES[n].logic.export_steps(&Stub, &part_view(id, &fields), &[])
        };
        let expected = Some(vec![stock("minecraft:cobblestone", 64), ExportStep::Stock { key: AeKey::fluid("minecraft:water", ""), target: 4000 }]);
        assert_eq!(steps(0), expected);
        assert_eq!(steps(1), None);
        assert_eq!(steps(2), expected);
    }

    #[test]
    fn only_open_cells_make_steps() {
        let id = recorded(0);
        let many = (0..20).map(|i| format!("minecraft:stick{i}|0|0| 1")).collect::<Vec<_>>().join(";");
        let fields = fields(&many, None);
        let steps = BUSES[0].logic.export_steps(&Stub, &part_view(id, &fields), &[]).unwrap();
        assert_eq!(steps.len(), 18);
    }

    #[test]
    fn import_steps_per_bus() {
        let steps = |n: usize, regulate: Option<&str>| {
            let id = recorded(n);
            let fields = fields(CELLS, regulate);
            BUSES[n].logic.import_steps(&Stub, &part_view(id, &fields))
        };
        assert_eq!(steps(0, None), None);
        assert_eq!(steps(1, None), Some(vec![ImportStep::Filter]));
        assert_eq!(steps(1, Some("YES")), Some(vec![ImportStep::Filter]));
        let excess = ImportStep::Excess { key: item("minecraft:cobblestone"), keep: 64 };
        let water = ImportStep::Excess { key: AeKey::fluid("minecraft:water", ""), keep: 4000 };
        assert_eq!(steps(2, None), Some(vec![excess.clone(), water.clone(), ImportStep::Filter]));
        assert_eq!(steps(2, Some("YES")), Some(vec![excess, water, ImportStep::Filter]));
        assert_eq!(steps(2, Some("NO")), Some(vec![ImportStep::Filter]));
    }

    #[test]
    fn an_empty_config_still_imports_through_the_filter() {
        let id = recorded(2);
        let fields = fields("", Some("YES"));
        assert_eq!(BUSES[2].logic.import_steps(&Stub, &part_view(id, &fields)), Some(vec![ImportStep::Filter]));
    }
}
