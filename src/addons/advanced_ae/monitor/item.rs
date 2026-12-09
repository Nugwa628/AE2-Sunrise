//! Registers the Throughput Monitor and its Configurator. The monitor is AE2's storage monitor with a logic; the
//! Configurator is a plain item that the logic recognises by id on a use (`ThroughputMonitorPart.onPartActivate`).

use super::logic::LOGIC;
use crate::addons::advanced_ae::crafter::wire::MONITOR;
use crate::api::hosts::{HostKind, HostSpec, register_host, register_monitor_logic};
use mod_api::{Registrar, RegistrationContext};

fn spec() -> HostSpec {
    HostSpec::new(MONITOR, HostKind::StorageMonitor)
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    if let Err(e) = register_host(r, spec()) {
        panic!("advanced_ae: register_host {MONITOR}: {e:?}");
    }
    if let Err(e) = register_monitor_logic(MONITOR, &LOGIC) {
        panic!("advanced_ae: register_monitor_logic {MONITOR}: {e:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::hosts::{is_storage_monitor, record_host};

    #[test]
    fn the_monitor_is_a_menuless_storage_monitor() {
        let spec = spec();
        assert_eq!(spec.id, "advanced_ae:throughput_monitor");
        assert_eq!(spec.kind, HostKind::StorageMonitor);
        assert_eq!(spec.menu, None);
    }

    #[test]
    fn the_logic_registers_once_for_the_recorded_monitor() {
        record_host(spec()).expect("record the monitor host");
        assert!(is_storage_monitor(MONITOR));
        assert_eq!(register_monitor_logic(MONITOR, &LOGIC), Ok(()));
        assert_eq!(register_monitor_logic(MONITOR, &LOGIC), Ok(()));
    }
}
