//! The in-place upgrades (upstream `ItemUpgrade`): sneak-use turns an AE2 host into its ExtendedAE variant.

use crate::addons::extendedae::{
    EX_DRIVE, EX_EXPORT_BUS_PART, EX_IMPORT_BUS_PART, EX_INTERFACE_BLOCK, EX_PATTERN_ACCESS_PART, EX_PATTERN_PROVIDER_BLOCK,
};
use mod_api::{
    BlockClick, Host, HostSide, HostTransaction, InteractionResult, ItemPart, ItemPlace, ItemResource, ItemStack,
    OnItemUseFirstEvent, Registrar, RegistrationContext, ServerHost,
};

pub(crate) const PATTERN_PROVIDER_UPGRADE: &str = "extendedae:pattern_provider_upgrade";
pub(crate) const INTERFACE_UPGRADE: &str = "extendedae:interface_upgrade";
pub(crate) const IO_BUS_UPGRADE: &str = "extendedae:io_bus_upgrade";
pub(crate) const PATTERN_TERMINAL_UPGRADE: &str = "extendedae:pattern_terminal_upgrade";
pub(crate) const DRIVE_UPGRADE: &str = "extendedae:drive_upgrade";

const UPGRADES: [&str; 5] = [PATTERN_PROVIDER_UPGRADE, INTERFACE_UPGRADE, IO_BUS_UPGRADE, PATTERN_TERMINAL_UPGRADE, DRIVE_UPGRADE];

/// What `item` turns `current` into; `side` is the cable bus side of a part, None for a block.
fn target(item: &str, current: &str, side: Option<usize>) -> Option<&'static str> {
    match (item, current) {
        (PATTERN_PROVIDER_UPGRADE, "ae2:pattern_provider") => Some(EX_PATTERN_PROVIDER_BLOCK),
        (INTERFACE_UPGRADE, "ae2:interface") => Some(EX_INTERFACE_BLOCK),
        // The extended buses have no flat block form, so a flat AE2 bus stays one.
        (IO_BUS_UPGRADE, "ae2:import_bus") if side.is_some() => Some(EX_IMPORT_BUS_PART),
        (IO_BUS_UPGRADE, "ae2:export_bus") if side.is_some() => Some(EX_EXPORT_BUS_PART),
        (PATTERN_TERMINAL_UPGRADE, "ae2:pattern_access_terminal") => Some(EX_PATTERN_ACCESS_PART),
        (DRIVE_UPGRADE, "ae2:drive") if side.is_none() => Some(EX_DRIVE),
        _ => None,
    }
}

fn sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player).is_some_and(|p| {
        let e = p.entity();
        e.is_shift_key_down(host).unwrap_or(false) || e.is_crouching(host).unwrap_or(false)
    })
}

fn upgrade(host: &mut dyn ServerHost, item: &str, stack: &ItemStack, click: &BlockClick<'_>) -> Option<InteractionResult> {
    if !sneaking(&*host, click.player) {
        return None;
    }
    let (side, current) = crate::api::hosts::aimed_host(&*host, click)?;
    let to = target(item, &current, side)?;
    if !crate::api::hosts::upgrade_host(host, click.pos, side, to) {
        return None;
    }
    let creative = host.player(click.player).and_then(|p| p.is_creative(&*host)).unwrap_or(false);
    if !creative {
        let resource = ItemResource::of(stack);
        let hand = ItemPlace::PlayerHand { player: click.player, hand: click.hand };
        let _ = host.transaction(|host, tx| match hand.extract(host, tx, &resource, 1) {
            Ok(1) => Ok(()),
            _ => Err(()),
        });
    }
    Some(InteractionResult::SuccessServer)
}

/// One upgrade item's Part, by its id.
struct UpgradeItem(&'static str);

#[mod_api::sunrise_part]
impl ItemPart for UpgradeItem {
    fn on_item_use_first(&self, side: HostSide<'_>, event: &mut OnItemUseFirstEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None };
        upgrade(host, self.0, event.stack, event.click)
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    for item in UPGRADES {
        let key = r.item_key(item);
        r.item_part(key, UpgradeItem(item));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLOCK: Option<usize> = None;
    const PART: Option<usize> = Some(2);

    #[test]
    fn each_upgrade_has_its_targets() {
        assert_eq!(target(PATTERN_PROVIDER_UPGRADE, "ae2:pattern_provider", BLOCK), Some(EX_PATTERN_PROVIDER_BLOCK));
        assert_eq!(target(INTERFACE_UPGRADE, "ae2:interface", BLOCK), Some(EX_INTERFACE_BLOCK));
        assert_eq!(target(IO_BUS_UPGRADE, "ae2:import_bus", PART), Some(EX_IMPORT_BUS_PART));
        assert_eq!(target(IO_BUS_UPGRADE, "ae2:export_bus", PART), Some(EX_EXPORT_BUS_PART));
        for side in [BLOCK, PART] {
            assert_eq!(target(PATTERN_TERMINAL_UPGRADE, "ae2:pattern_access_terminal", side), Some(EX_PATTERN_ACCESS_PART));
        }
    }

    #[test]
    fn drive_upgrade_turns_only_a_drive_block() {
        assert_eq!(target(DRIVE_UPGRADE, "ae2:drive", BLOCK), Some("extendedae:ex_drive"));
        assert_eq!(target(DRIVE_UPGRADE, "ae2:drive", PART), None);
        assert_eq!(target(DRIVE_UPGRADE, "ae2:chest", BLOCK), None);
        assert_eq!(target(INTERFACE_UPGRADE, "ae2:drive", BLOCK), None);
    }

    #[test]
    fn flat_buses_and_provider_and_interface_parts_have_no_target() {
        assert_eq!(target(IO_BUS_UPGRADE, "ae2:import_bus", BLOCK), None);
        assert_eq!(target(IO_BUS_UPGRADE, "ae2:export_bus", BLOCK), None);
        assert_eq!(target(PATTERN_PROVIDER_UPGRADE, "ae2:cable_pattern_provider", PART), None);
        assert_eq!(target(INTERFACE_UPGRADE, "ae2:cable_interface", PART), None);
    }

    #[test]
    fn ex_ids_and_other_ids_have_no_target() {
        let others = [
            EX_PATTERN_PROVIDER_BLOCK,
            EX_INTERFACE_BLOCK,
            EX_IMPORT_BUS_PART,
            EX_EXPORT_BUS_PART,
            EX_PATTERN_ACCESS_PART,
            EX_DRIVE,
            "merequester:requester_terminal",
            "ae2:storage_bus",
            "ae2:terminal",
            "ae2:cable_bus",
            "minecraft:stone",
        ];
        for item in UPGRADES {
            for current in others {
                for side in [BLOCK, PART] {
                    assert_eq!(target(item, current, side), None, "{item} on {current}");
                }
            }
        }
    }

    #[test]
    fn an_upgrade_leaves_another_upgrades_host() {
        assert_eq!(target(PATTERN_PROVIDER_UPGRADE, "ae2:interface", BLOCK), None);
        assert_eq!(target(INTERFACE_UPGRADE, "ae2:pattern_provider", BLOCK), None);
        assert_eq!(target(IO_BUS_UPGRADE, "ae2:pattern_access_terminal", PART), None);
        assert_eq!(target(PATTERN_TERMINAL_UPGRADE, "ae2:import_bus", PART), None);
    }
}
