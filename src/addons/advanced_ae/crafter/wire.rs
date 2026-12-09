//! The ids and formats slice 6's lanes share (Quantum Crafter, terminal, buses, Throughput Monitor); `docs/addons/advanced_ae/slices/aae6.md` §3.

pub(crate) const CRAFTER: &str = "advanced_ae:quantum_crafter";
pub(crate) const CRAFTER_MENU: &str = "advanced_ae:quantum_crafter";
pub(crate) const PATTERN_CONFIG_MENU: &str = "advanced_ae:quantum_crafter_pattern_config";
pub(crate) const TERMINAL: &str = "advanced_ae:quantum_crafter_terminal";
pub(crate) const TERMINAL_MENU: &str = "advanced_ae:quantum_crafter_terminal";
pub(crate) const PATTERN_SLOTS: usize = 9;
pub(crate) const OUTPUT_SLOTS: usize = 18;
pub(crate) const BUFFER_AE: f64 = 8000.0;
pub(crate) const MAX_CRAFT: i64 = 1024;
/// Crafts per run by speed cards installed, 0..=4.
pub(crate) const SPEED: [i64; 5] = [1, 8, 16, 32, 64];
pub(crate) const AE_PER_SPEED: f64 = 10.0;

/// The terminal's `show_quantum_crafters` setting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShowMode {
    Visible = 0,
    NotFull = 1,
    All = 2,
}

// Saved data (the port's own keys) in the block entity's NBT: "enabled" [9 bytes], "invalid" [9 bytes],
// "keep" [9 lists of i64], "limit" [9 i64], "send" [key, amount list], "sides" (relative side bits as slice 1's
// chamber), "me_export", "show", "redstone".

/// One pattern slot's job settings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct JobConfig {
    pub enabled: bool,
    /// Per input: how many to leave in the network.
    pub keep: Vec<i64>,
    /// The most of the output the network may hold, 0 for no limit.
    pub limit: i64,
}

// Payloads (client to server): toggle(i), config(i), set_keep(i, input, amount), set_limit(i, amount),
// terminal_click(crafter_id, slot, action), terminal_toggle(crafter_id, slot), terminal_config(crafter_id, slot).
pub(crate) const NET_CRAFTER: &str = "advanced_ae:quantum_crafter";
/// Server to client: the open pattern config's rows (`crafter::screen::encode_rows`).
pub(crate) const NET_ROWS: &str = "advanced_ae:quantum_crafter_rows";

// Throughput monitor.
pub(crate) const MONITOR: &str = "advanced_ae:throughput_monitor";
pub(crate) const CONFIGURATOR: &str = "advanced_ae:throughput_monitor_configurator";

/// The window the monitor reports a rate over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Routine {
    Tick = 0,
    Second = 1,
    Minute = 2,
    TenMinute = 3,
}

pub(crate) const CACHE_SIZE: usize = 80;

// Buses.
pub(crate) const STOCK_BUS: &str = "advanced_ae:stock_export_bus_part";
pub(crate) const IE_BUS: &str = "advanced_ae:import_export_bus_part";
pub(crate) const AIO_BUS: &str = "advanced_ae:advanced_io_bus_part";
/// The cards every one of the three buses takes beyond AE2's export bus, and how many of each.
pub(crate) const BUS_CARDS: [(&str, usize); 5] =
    [("ae2:speed_card", 4), ("ae2:capacity_card", 5), ("ae2:redstone_card", 1), ("ae2:crafting_card", 1), ("ae2:fuzzy_card", 1)];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_contract_matches_the_spec() {
        assert_eq!(PATTERN_SLOTS, 9);
        assert_eq!(SPEED.len(), 5);
        assert_eq!(ShowMode::NotFull as u8, 1);
        assert_eq!(Routine::TenMinute as u8, 3);
        assert!(BUS_CARDS.iter().all(|(card, n)| card.starts_with("ae2:") && *n > 0));
        assert_eq!(JobConfig::default(), JobConfig { enabled: false, keep: Vec::new(), limit: 0 });
    }
}
