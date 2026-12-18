//! The ME Auto Feeding, Auto Stock and Recharging cards (UpgradeCards.autoFeed, autoStock, recharging).

use super::wire::{self, CARDS, CHARGE_RATE, Installed, PIECES, Piece};
use crate::addons::advanced_ae as ids;
use crate::api::storage::{ae_per_fe, item_power, key_of_stack, power_usage_multiplier, set_item_power, stack_of_key};
use crate::api::wireless::{self, LinkedNode};
use crate::api::{Actionable, AeKey};
use mod_api::{
    ActiveEffect, Compound, EnergyHandler, Host, HostTransaction, ITEM_ENERGY, ItemPlace, ItemStack, JavaString,
    PlayerRef, ServerHost, Tag,
};
use std::collections::BTreeMap;

// Inventory numbers of `PlayerRef::with_inventory`: 0..36 main, 36..40 armor feet to head, 40 off hand.
const MAIN: u32 = 36;
const OFF_HAND: u32 = 40;
/// `ItemPlace::PlayerSlot`'s number of the off hand.
const OFF_HAND_PLACE: i32 = -106;

/// Runs the grid cards of the piece worn in `slot` (100..=103) and charges `stack` for those that acted.
pub(crate) fn tick_grid_cards(host: &mut dyn ServerHost, player: PlayerRef, slot: i32, stack: &mut ItemStack) {
    let cards = grid_cards(wire::installed(stack), slot);
    if cards.is_empty() {
        return;
    }
    let Some(node) = wireless::link_of(stack).and_then(|link| wireless::linked_node(&*host, &link)) else { return };
    let creative = player.is_creative(&*host) == Some(true);
    for (card, state) in cards {
        if !wire::powered(stack, card) {
            continue;
        }
        let acted = match CARDS[card].id {
            ids::AUTO_FEEDING_CARD => auto_feed(host, player, node, &state.filter),
            ids::AUTO_STOCK_CARD => auto_stock(host, player, node, slot, &state.filter),
            // Upstream's ability always answers false: the card is never charged.
            ids::RECHARGING_CARD => {
                recharge(host, player, node, slot, stack);
                false
            }
            _ => false,
        };
        if acted {
            wire::charge(stack, f64::from(CARDS[card].cost), creative);
        }
    }
}

/// The switched-on grid cards the piece in `slot` can hold, in `CARDS` order.
fn grid_cards(installed: Vec<(usize, Installed)>, slot: i32) -> Vec<(usize, Installed)> {
    installed
        .into_iter()
        .filter(|(card, state)| {
            let spec = &CARDS[*card];
            state.toggle
                && matches!(spec.id, ids::AUTO_FEEDING_CARD | ids::AUTO_STOCK_CARD | ids::RECHARGING_CARD)
                && spec.pieces.iter().any(|p| p.slot() == slot)
        })
        .collect()
}

// ---- Components

fn field<'a>(c: &'a Compound, key: &str) -> Option<&'a Tag> {
    c.get(&JavaString::from(key))
}

fn number(tag: &Tag) -> Option<f64> {
    match tag {
        Tag::Byte(v) => Some(f64::from(*v)),
        Tag::Short(v) => Some(f64::from(*v)),
        Tag::Int(v) => Some(f64::from(*v)),
        Tag::Long(v) => Some(*v as f64),
        Tag::Float(v) => Some(f64::from(f32::from_bits(*v))),
        Tag::Double(v) => Some(f64::from_bits(*v)),
        _ => None,
    }
}

/// ItemStack.get: the stack's own value or removal, else the item's default.
fn component(host: &dyn Host, stack: &ItemStack, id: &str) -> Option<Tag> {
    if let Some(patch) = stack.components().map(|c| c.as_nbt()) {
        if field(patch, &format!("!{id}")).is_some() {
            return None;
        }
        if let Some(value) = field(patch, id) {
            return Some(value.clone());
        }
    }
    host.item_default_component(stack.item(), id)
}

fn max_stack(host: &dyn Host, stack: &ItemStack) -> u32 {
    component(host, stack, "minecraft:max_stack_size")
        .as_ref()
        .and_then(number)
        .map(|n| n as u32)
        .or_else(|| host.max_stack_size(stack.item()))
        .unwrap_or(1)
}

fn with_count(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    if count == 0 {
        return None;
    }
    let mut out = stack.clone();
    out.set_count(count).ok()?;
    Some(out)
}

// ---- ME Auto Feeding

#[derive(Debug, PartialEq)]
struct Food {
    nutrition: i32,
    saturation: f32,
}

impl Food {
    fn read(tag: &Tag) -> Option<Self> {
        let Tag::Compound(c) = tag else { return None };
        Some(Self {
            nutrition: number(field(c, "nutrition")?)? as i32,
            saturation: number(field(c, "saturation")?)? as f32,
        })
    }

    /// `PlayerRef::feed` adds `nutrition * modifier * 2` saturation; the component holds the sum itself.
    fn saturation_modifier(&self) -> f32 {
        if self.nutrition == 0 { 0.0 } else { self.saturation / (self.nutrition as f32 * 2.0) }
    }
}

/// Eats the first filtered food the grid holds; what is left of it goes back.
fn auto_feed(host: &mut dyn ServerHost, player: PlayerRef, node: LinkedNode, filter: &[(AeKey, i64)]) -> bool {
    if player.needs_food(&*host) != Some(true) {
        return false;
    }
    for (key, _) in filter {
        if wireless::linked_extract(host, node, key, 1, Actionable::Simulate) <= 0 {
            continue;
        }
        let Some(stack) = stack_of_key(&*host, key, 1) else { continue };
        let Some(food) = component(&*host, &stack, "minecraft:food").as_ref().and_then(Food::read) else { continue };
        if wireless::linked_extract(host, node, key, 1, Actionable::Modulate) <= 0 {
            continue;
        }
        eat(host, player, &stack, &food);
        let left = if player.has_infinite_materials(&*host) == Some(true) {
            Some(stack)
        } else {
            match component(&*host, &stack, "minecraft:use_remainder") {
                Some(Tag::Compound(remainder)) => ItemStack::from_nbt(&*host, &remainder),
                _ => None,
            }
        };
        if let Some(left) = left {
            give_back(host, player, node, left);
        }
        return true;
    }
    false
}

/// ItemStack.finishUsingItem's effect on the eater: the food, its consume effects and a stew's.
fn eat(host: &mut dyn ServerHost, player: PlayerRef, stack: &ItemStack, food: &Food) {
    player.feed(host, food.nutrition, food.saturation_modifier());
    let Some(living) = host.living(player.entity()) else { return };
    if let Some(Tag::Compound(consumable)) = component(&*host, stack, "minecraft:consumable")
        && let Some(Tag::List(effects)) = field(&consumable, "on_consume_effects")
    {
        for index in 0..effects.len() {
            let _ = living.apply_consume_effect(host, stack, index);
        }
    }
    let Some(Tag::List(stew)) = component(&*host, stack, "minecraft:suspicious_stew_effects") else { return };
    for entry in stew.iter() {
        let Tag::Compound(entry) = entry else { continue };
        let Some(Tag::String(id)) = field(entry, "id") else { continue };
        let Some(effect) = host.effect_key(&id.to_string_lossy()) else { continue };
        // SuspiciousStewEffects' default duration.
        let duration = field(entry, "duration").and_then(number).map_or(160, |d| d as i32);
        living.add_effect(host, &ActiveEffect::new(effect, duration, 0, false, true, true));
    }
}

/// Into the grid; what the grid cannot take goes to the player instead of being lost.
fn give_back(host: &mut dyn ServerHost, player: PlayerRef, node: LinkedNode, stack: ItemStack) {
    let key = key_of_stack(&*host, &stack);
    let put = wireless::linked_insert(host, node, &key, i64::from(stack.count()), Actionable::Modulate);
    if let Some(rest) = with_count(&stack, stack.count().saturating_sub(put as u32)) {
        let _ = player.give_stack(host, rest);
    }
}

// ---- ME Auto Stock

fn inventory(host: &dyn Host, player: PlayerRef) -> Option<BTreeMap<u32, ItemStack>> {
    player.with_inventory(host, |view| {
        view.iter().filter(|(i, _)| *i <= OFF_HAND).filter_map(|(i, s)| Some((i, s.project()?))).collect()
    })
}

/// (slot, added) in Inventory.add's order; `held` is each occupied slot's (count, whether the item merges).
fn room_plan(held: &BTreeMap<u32, (u32, bool)>, selected: u32, max: u32, need: u32) -> Vec<(u32, u32)> {
    let merges = [selected, OFF_HAND]
        .into_iter()
        .chain((0..MAIN).filter(|i| *i != selected))
        .filter_map(|i| held.get(&i).filter(|(_, same)| *same).map(|(count, _)| (i, max.saturating_sub(*count))));
    let empty = (0..MAIN).filter(|i| !held.contains_key(i)).map(|i| (i, max));
    let mut need = need;
    let mut plan = Vec::new();
    for (slot, room) in merges.chain(empty) {
        let added = room.min(need);
        if added > 0 {
            plan.push((slot, added));
            need -= added;
        }
    }
    plan
}

/// Moves `surplus` out of `slots` (slot, count), the last first, leaving `keep` alone; `push` answers how many left.
fn push_surplus(slots: &[(u32, u32)], keep: u32, surplus: i64, mut push: impl FnMut(u32, u32) -> u32) -> i64 {
    let mut left = surplus;
    for &(slot, count) in slots.iter().rev() {
        if left <= 0 {
            break;
        }
        if slot != keep {
            left -= i64::from(push(slot, i64::from(count).min(left) as u32));
        }
    }
    surplus - left
}

/// Keeps each filtered item at its amount, counted by item over the whole inventory as upstream does.
fn auto_stock(host: &mut dyn ServerHost, player: PlayerRef, node: LinkedNode, worn: i32, filter: &[(AeKey, i64)]) -> bool {
    if player.container_menu(&*host).and_then(|menu| menu.carried(&*host)).flatten().is_some() {
        return false;
    }
    // The ticking piece is the caller's to write back, so it is counted but never moved.
    let keep = MAIN + (worn - Piece::Feet.slot()) as u32;
    let mut acted = false;
    for (key, desired) in filter {
        let Some(wanted) = stack_of_key(&*host, key, 1) else { continue };
        let Some(held) = inventory(&*host, player) else { break };
        let slots: Vec<(u32, u32)> =
            held.iter().filter(|(_, s)| s.item() == wanted.item()).map(|(i, s)| (*i, s.count())).collect();
        let have: i64 = slots.iter().map(|(_, count)| i64::from(*count)).sum();
        if have < *desired {
            let merge: BTreeMap<u32, (u32, bool)> =
                held.iter().map(|(i, s)| (*i, (s.count(), key_of_stack(&*host, s) == *key))).collect();
            let selected = player.selected_slot(&*host).unwrap_or(0) as u32;
            let need = (*desired - have).min(i64::from(u32::MAX)) as u32;
            let plan = room_plan(&merge, selected, max_stack(&*host, &wanted), need);
            let room: i64 = plan.iter().map(|(_, added)| i64::from(*added)).sum();
            let got = wireless::linked_extract(host, node, key, room, Actionable::Modulate);
            let mut left = got.max(0) as u32;
            for (slot, added) in plan {
                let added = added.min(left);
                if added == 0 {
                    break;
                }
                left -= added;
                let count = merge.get(&slot).map_or(0, |(count, _)| *count) + added;
                if player.set_inventory_slot(host, slot, with_count(&wanted, count)).is_err() {
                    wireless::linked_insert(host, node, key, i64::from(added), Actionable::Modulate);
                }
            }
            acted |= got > 0;
        } else if have > *desired {
            let moved = push_surplus(&slots, keep, have - *desired, |slot, count| {
                let Some(stack) = held.get(&slot) else { return 0 };
                // Under its own key, so a damaged or enchanted stack stays what it is.
                let own = key_of_stack(&*host, stack);
                let put = wireless::linked_insert(host, node, &own, i64::from(count), Actionable::Modulate);
                if put <= 0 {
                    return 0;
                }
                let rest = with_count(stack, stack.count().saturating_sub(put as u32));
                if player.set_inventory_slot(host, slot, rest).is_err() {
                    wireless::linked_extract(host, node, &own, put, Actionable::Modulate);
                    return 0;
                }
                put as u32
            });
            acted |= moved > 0;
        }
    }
    acted
}

// ---- ME Recharging

/// IEnergyService.extractAEPower with PowerMultiplier.CONFIG: the grid pays `ae` times the usage multiplier.
fn draw(host: &dyn Host, node: LinkedNode, ae: f64) -> f64 {
    let multiplier = power_usage_multiplier();
    wireless::linked_extract_energy(host, node, ae * multiplier, Actionable::Modulate) / multiplier
}

/// Fills the piece from the grid; the chestplate fills the inventory's and off hand's FE items too.
fn recharge(host: &mut dyn ServerHost, player: PlayerRef, node: LinkedNode, slot: i32, stack: &mut ItemStack) {
    let Some(&(_, piece, capacity)) = PIECES.iter().find(|(_, p, _)| p.slot() == slot) else { return };
    let have = item_power(stack);
    let got = draw(&*host, node, CHARGE_RATE.min(capacity - have));
    if got > 0.0 {
        set_item_power(stack, have + got);
    }
    if piece != Piece::Chest {
        return;
    }
    for slot in (0..MAIN as i32).chain([OFF_HAND_PLACE]) {
        recharge_item(host, node, &ItemPlace::PlayerSlot { player: player.uuid(), slot });
    }
}

fn recharge_item(host: &mut dyn ServerHost, node: LinkedNode, place: &ItemPlace) {
    let Some(energy) = place.capability(host, &ITEM_ENERGY) else { return };
    if energy.amount(host) >= energy.capacity(host) {
        return;
    }
    let got = draw(&*host, node, CHARGE_RATE);
    if got <= 0.0 {
        return;
    }
    // Converted, unlike upstream's AE-number-as-FE: at this port's ratio that would store twice what the grid paid.
    let offer = (got / ae_per_fe()) as u32;
    let taken = host.transaction(|host, tx| Ok::<u32, ()>(energy.insert(host, tx, offer).unwrap_or(0))).unwrap_or(0);
    wireless::linked_inject_energy(&*host, node, refund(got, taken), Actionable::Modulate);
}

/// What the grid gets back of a `drawn` that put `taken` FE into an item.
fn refund(drawn: f64, taken: u32) -> f64 {
    (drawn - f64::from(taken) * ae_per_fe()).max(0.0) * power_usage_multiplier()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn index(id: &str) -> usize {
        CARDS.iter().position(|c| c.id == id).unwrap()
    }

    fn on(id: &str) -> (usize, Installed) {
        (index(id), Installed::fresh(index(id)))
    }

    #[test]
    fn each_piece_runs_only_its_switched_on_grid_cards() {
        let all = vec![on(ids::AUTO_FEEDING_CARD), on(ids::AUTO_STOCK_CARD), on(ids::MAGNET_CARD), on(ids::RECHARGING_CARD)];
        let run = |slot| grid_cards(all.clone(), slot).iter().map(|(card, _)| CARDS[*card].id).collect::<Vec<_>>();
        assert_eq!(run(Piece::Head.slot()), [ids::AUTO_FEEDING_CARD, ids::AUTO_STOCK_CARD, ids::RECHARGING_CARD]);
        assert_eq!(run(Piece::Chest.slot()), [ids::RECHARGING_CARD]);
        assert_eq!(run(0), [""; 0]);
        let mut off = on(ids::AUTO_STOCK_CARD);
        off.1.toggle = false;
        assert!(grid_cards(vec![off], Piece::Head.slot()).is_empty());
    }

    #[test]
    fn food_feeds_the_components_saturation() {
        let mut c = Compound::new();
        c.insert(JavaString::from("nutrition"), Tag::Int(6));
        assert_eq!(Food::read(&Tag::Compound(c.clone())), None);
        c.insert(JavaString::from("saturation"), Tag::Double(7.2f64.to_bits()));
        let stew = Food::read(&Tag::Compound(c)).unwrap();
        assert_eq!(stew, Food { nutrition: 6, saturation: 7.2 });
        assert!((6.0 * stew.saturation_modifier() * 2.0 - 7.2).abs() < 1e-5);
        assert_eq!(Food { nutrition: 0, saturation: 1.0 }.saturation_modifier(), 0.0);
    }

    #[test]
    fn the_grid_pays_only_for_the_fe_an_item_took() {
        assert_eq!(refund(CHARGE_RATE, 10_000), 0.0);
        assert_eq!(refund(CHARGE_RATE, 4_000), 12_000.0);
        assert_eq!(refund(CHARGE_RATE, 0), CHARGE_RATE);
    }

    #[test]
    fn stocking_merges_before_it_takes_empty_slots() {
        let mut held: BTreeMap<u32, (u32, bool)> = (0..MAIN).map(|i| (i, (64, false))).collect();
        held.insert(2, (60, true));
        held.insert(5, (63, true));
        held.insert(OFF_HAND, (50, true));
        held.remove(&7);
        held.remove(&9);
        assert_eq!(room_plan(&held, 5, 64, 100), [(5, 1), (OFF_HAND, 14), (2, 4), (7, 64), (9, 17)]);
        assert_eq!(room_plan(&held, 5, 64, 3), [(5, 1), (OFF_HAND, 2)]);
        held.insert(7, (64, false));
        held.insert(9, (64, false));
        assert_eq!(room_plan(&held, 0, 64, 100), [(OFF_HAND, 14), (2, 4), (5, 1)]);
    }

    #[test]
    fn surplus_leaves_the_last_slots_first_and_spares_the_ticking_piece() {
        let slots = [(0, 64), (3, 10), (39, 1), (OFF_HAND, 5)];
        let mut taken = Vec::new();
        let moved = push_surplus(&slots, 39, 20, |slot, count| {
            taken.push((slot, count));
            count
        });
        assert_eq!((moved, taken), (20, vec![(OFF_HAND, 5), (3, 10), (0, 5)]));
    }

    #[test]
    fn what_the_grid_refuses_is_taken_from_an_earlier_slot() {
        let mut asked = Vec::new();
        let moved = push_surplus(&[(0, 8), (1, 8)], 39, 6, |slot, count| {
            asked.push((slot, count));
            if slot == 1 { 2 } else { count }
        });
        assert_eq!((moved, asked), (6, vec![(1, 6), (0, 4)]));
        assert_eq!(push_surplus(&[(0, 8)], 39, 4, |_, _| 0), 0);
    }
}
