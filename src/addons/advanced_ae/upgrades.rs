//! The two Advanced Pattern Provider upgrades (upstream `ItemUpgrade`): sneak-use swaps a provider host in place.

use super::wire::{CAPACITY_UPGRADE, PROVIDER, PROVIDER_UPGRADE, SMALL_PROVIDER, SMALL_PROVIDER_PART};
use crate::addons::extendedae::EX_PATTERN_PROVIDER_BLOCK;
use mod_api::{
    BlockClick, Host, HostSide, HostTransaction, InteractionResult, ItemPart, ItemPlace, ItemResource, ItemStack,
    OnItemUseFirstEvent, Registrar, RegistrationContext, ServerHost,
};

const UPGRADES: [&str; 2] = [PROVIDER_UPGRADE, CAPACITY_UPGRADE];

/// What `item` turns `current` into; `side` is the cable bus side of a part, None for a block.
fn target(item: &str, current: &str, side: Option<usize>) -> Option<&'static str> {
    match (item, current, side) {
        (PROVIDER_UPGRADE, "ae2:pattern_provider", None) => Some(SMALL_PROVIDER),
        (PROVIDER_UPGRADE, "ae2:cable_pattern_provider", Some(_)) => Some(SMALL_PROVIDER_PART),
        (PROVIDER_UPGRADE, EX_PATTERN_PROVIDER_BLOCK, None) => Some(PROVIDER),
        // The extended-size part is not ported, so the small part stays one.
        (CAPACITY_UPGRADE, SMALL_PROVIDER, None) => Some(PROVIDER),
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
    use crate::addons::advanced_ae::{ADV_EX_PATTERN_PROVIDER_PART, ADV_PATTERN_PROVIDER_PART};

    const BLOCK: Option<usize> = None;
    const PART: Option<usize> = Some(2);

    #[test]
    fn provider_upgrade_has_its_three_targets() {
        assert_eq!(target(PROVIDER_UPGRADE, "ae2:pattern_provider", BLOCK), Some(SMALL_PROVIDER));
        assert_eq!(target(PROVIDER_UPGRADE, "ae2:cable_pattern_provider", PART), Some(SMALL_PROVIDER_PART));
        assert_eq!(target(PROVIDER_UPGRADE, EX_PATTERN_PROVIDER_BLOCK, BLOCK), Some(PROVIDER));
    }

    #[test]
    fn capacity_upgrade_grows_the_small_block_only() {
        assert_eq!(target(CAPACITY_UPGRADE, SMALL_PROVIDER, BLOCK), Some(PROVIDER));
        assert_eq!(target(CAPACITY_UPGRADE, SMALL_PROVIDER_PART, PART), None);
        assert_eq!(target(CAPACITY_UPGRADE, ADV_PATTERN_PROVIDER_PART, PART), None);
    }

    #[test]
    fn wrong_side_form_has_no_target() {
        assert_eq!(target(PROVIDER_UPGRADE, "ae2:pattern_provider", PART), None);
        assert_eq!(target(PROVIDER_UPGRADE, "ae2:cable_pattern_provider", BLOCK), None);
        assert_eq!(target(PROVIDER_UPGRADE, EX_PATTERN_PROVIDER_BLOCK, PART), None);
        assert_eq!(target(CAPACITY_UPGRADE, SMALL_PROVIDER, PART), None);
    }

    #[test]
    fn other_ids_have_no_target() {
        let others = [
            PROVIDER,
            SMALL_PROVIDER_PART,
            ADV_EX_PATTERN_PROVIDER_PART,
            "extendedae:ex_pattern_provider_part",
            "ae2:interface",
            "ae2:cable_interface",
            "ae2:import_bus",
            "ae2:pattern_access_terminal",
            "merequester:requester_terminal",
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
    fn an_upgrade_leaves_the_other_upgrades_hosts() {
        assert_eq!(target(CAPACITY_UPGRADE, "ae2:pattern_provider", BLOCK), None);
        assert_eq!(target(CAPACITY_UPGRADE, "ae2:cable_pattern_provider", PART), None);
        assert_eq!(target(CAPACITY_UPGRADE, EX_PATTERN_PROVIDER_BLOCK, BLOCK), None);
        assert_eq!(target(PROVIDER_UPGRADE, SMALL_PROVIDER, BLOCK), None);
        assert_eq!(target(PROVIDER_UPGRADE, SMALL_PROVIDER_PART, PART), None);
    }
}
