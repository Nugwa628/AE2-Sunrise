//! The two blocks and their entities: each tick an end claims its frequencies, reports its dense node and its links.

use super::locator;
use super::logic::{self, CARD_SLOTS, ENERGY_CARD, Kind};
use crate::addons::extendedae::machine_kit::interact;
use crate::api::device::{remove_grid_link, report_grid_link};
use crate::api::{ExternalNode, Pos, remove_external_node, report_external_node};
use mod_api::*;

const SETUP_KITS: [&str; 2] = ["extendedae:wireless_tool", "extendedae:wireless_advanced_tool"];
const ALL_SIDES: u8 = 0b11_1111;

pub(super) struct Wireless(pub(super) Kind);

/// The kits act through their own `use_on`, so the block lets their clicks through.
fn is_setup_kit(host: &dyn Host, stack: Option<&ItemStack>) -> bool {
    stack.and_then(|s| s.item().id(host)).is_some_and(|id| SETUP_KITS.contains(&id))
}

#[mod_api::sunrise_part]
impl BlockPart for Wireless {
    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if interact::sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        Some(interact::handled(interact::open_menu(host, event.click)))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Server(host) => {
                if is_setup_kit(&*host, event.click.stack) || interact::sneaking(&*host, event.click.player) {
                    return Some(InteractionResult::Pass);
                }
                Some(interact::handled(interact::open_menu(host, event.click)))
            }
            HostSide::Client(host) => {
                let sneak = host.local_player().is_some_and(|p| {
                    let e = p.entity();
                    e.is_shift_key_down(&*host).unwrap_or(false) || e.is_crouching(&*host).unwrap_or(false)
                });
                Some(if is_setup_kit(&*host, event.click.stack) || sneak { InteractionResult::Pass } else { InteractionResult::Success })
            }
        }
    }

    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        let nbt = host.level(host.dimension()).and_then(|level| host.block_entity(level, event.pos)).and_then(|be| be.data(&*host));
        if let Some(nbt) = nbt {
            leave(host, event.pos, &logic::read_freqs(&nbt, self.0));
        }
        None
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Wireless {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let kind = self.0;
        let Some(saved) = event.subject.with_view(|v| Saved {
            pos: v.position(),
            freqs: logic::read_freqs(v.nbt(), kind),
            color: logic::color_state(v.nbt()),
            cards: (0..CARD_SLOTS).filter_map(|i| v.item_slot(i as u32).and_then(|s| s.to_owned())).collect(),
        }) else {
            return;
        };
        tick(event.subject.host(), &saved);
    }

    fn pre_remove_side_effects(&self, _level: &mut dyn LevelRandomHost, event: &mut PreRemoveSideEffectsEvent<'_>) {
        let freqs = logic::read_freqs(event.entity.nbt(), self.0);
        let pos = [event.pos.x, event.pos.y, event.pos.z];
        locator::with(|l| l.release(pos, &freqs));
    }

    fn on_chunk_unloaded(&self, side: HostSide<'_>, event: &mut OnChunkUnloadedEvent<'_>) {
        if let HostSide::Server(host) = side {
            leave(host, event.pos, &logic::read_freqs(event.entity.nbt(), self.0));
        }
    }
}

/// The end is gone: its node and links leave the grid now.
fn leave(host: &mut dyn ServerHost, pos: Pos, freqs: &[i64]) {
    let dimension = host.dimension();
    let linked = locator::with(|l| {
        l.release(pos, freqs);
        l.forget_block(dimension, pos)
    });
    for other in linked {
        remove_grid_link(host, pos, other);
    }
    remove_external_node(host, pos);
}

struct Saved {
    pos: Pos,
    freqs: Vec<i64>,
    color: &'static str,
    cards: Vec<ItemStack>,
}

fn tick(host: &mut dyn ServerHost, saved: &Saved) {
    let pos = saved.pos;
    let dimension = host.dimension();
    let Some(level) = host.level(dimension) else { return };
    let Some(now) = level.game_time(&*host) else { return };
    let cards = saved.cards.iter().filter(|s| s.item().id(&*host) == Some(ENERGY_CARD)).map(ItemStack::count).sum();

    let partners: Vec<Pos> = locator::with(|l| {
        for (port, &freq) in saved.freqs.iter().enumerate() {
            locator::mark_used(freq);
            l.claim(dimension, pos, port, freq, now);
        }
        (0..saved.freqs.len()).filter_map(|port| l.partner(dimension, pos, port, now)).collect()
    });
    let power = logic::idle_power(partners.iter().map(|&other| logic::distance(pos, other)), cards);
    let mut linked = partners;
    linked.sort_unstable();
    linked.dedup();

    for gone in locator::with(|l| l.publish(dimension, pos, &linked, power)) {
        remove_grid_link(host, pos, gone);
    }
    report_external_node(host, pos, ExternalNode { dense: true, sides: ALL_SIDES, idle_power: power, owner: None });
    // One end reports a link: the lower one.
    for &other in linked.iter().filter(|&&other| pos < other) {
        report_grid_link(host, pos, other);
    }

    let connected = if linked.is_empty() { "false" } else { "true" };
    for (name, want) in [("connected", connected), ("color", saved.color)] {
        if level.block_property(&*host, pos, name) != Some(want) {
            let _ = level.set_block_property(host, pos, name, want, BlockUpdateFlags::from_bits_retain(3));
        }
    }
}
