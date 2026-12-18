//! `BlockExCharger` and `TileExCharger`'s tick, use and client sync.

use super::items::held;
use super::logic::{self, BUFFER, Change, Held, RATE, SLOTS, Use};
use super::render;
use crate::addons::extendedae::machine_kit::node::{self, Sides};
use crate::addons::extendedae::machine_kit::power::{self, NetGrid};
use crate::addons::extendedae::machine_kit::{eject, interact, orient};
use crate::api::Pos;
use crate::api::machines::{charger_charge_rate, charger_result, set_item_charge};
use crate::api::storage::power_usage_multiplier;
use mod_api::*;
use std::sync::Mutex;

/// The item ids in the four slots, saved because the update tag has no host to name an item by.
pub(super) const VIEW: &str = "view";

static RANDOM: Mutex<Option<LegacyRandomSource>> = Mutex::new(None);

fn roll() -> f32 {
    let mut random = RANDOM.lock().unwrap_or_else(|e| e.into_inner());
    random
        .get_or_insert_with(|| LegacyRandomSource::new(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i64)))
        .next_float()
}

fn new_stack(host: &dyn Host, id: &str) -> Option<ItemStack> {
    ItemStack::new(host.item_key(&Identifier::parse(id).ok()?)?, 1)
}

/// The stack `change` leaves where `stack` was.
fn changed_stack(host: &dyn Host, stack: &ItemStack, change: Change) -> Option<ItemStack> {
    match change {
        Change::Charge(ae) => {
            let mut out = stack.clone();
            set_item_charge(&mut out, ae);
            Some(out)
        }
        Change::Transform => new_stack(host, &charger_result(host, stack.item().id(host)?)?),
    }
}

fn slots(view: &BlockEntityView<'_>) -> [Option<ItemStack>; SLOTS] {
    std::array::from_fn(|i| view.item_slot(i as u32).and_then(|s| s.to_owned()))
}

/// `doWork`; whether anything saved changed.
fn work(scope: &mut BlockEntityScope<'_>, pos: Pos) -> bool {
    let Some((stacks, mut buffer)) = scope.with_view(|v| (slots(&v), power::read(v.nbt(), BUFFER))) else { return false };
    let before = buffer;
    let host: &dyn Host = &*scope.host();
    let kinds = std::array::from_fn(|i| match stacks[i].as_ref() {
        None => Held::Empty,
        Some(stack) => match held(host, stack) {
            Held::Raw if stack.count() != 1 => Held::Other,
            kind => kind,
        },
    });
    let mut grid = NetGrid { host, pos };
    let changes = logic::run(kinds, &mut buffer, charger_charge_rate(), power_usage_multiplier(), &mut grid, &mut roll);
    let writes: Vec<(u32, ItemStack)> = changes
        .into_iter()
        .zip(&stacks)
        .enumerate()
        .filter_map(|(i, (change, stack))| Some((i as u32, changed_stack(host, stack.as_ref()?, change?)?)))
        .collect();
    scope
        .with_view(|mut v| {
            let mut changed = false;
            for (slot, stack) in writes {
                changed |= v.set_item_slot(slot, Some(stack)).unwrap_or(false);
            }
            if buffer != before {
                changed |= v.set_nbt(JavaString::from(power::KEY), Some(Tag::Double(buffer.to_bits())));
            }
            changed
        })
        .unwrap_or(false)
}

fn view_tag(ids: &[String]) -> Tag {
    Tag::List(ids.iter().map(|id| Tag::String(JavaString::from(id.as_str()))).collect())
}

/// Refreshes the saved ids the clients draw; whether they changed.
fn refresh_view(scope: &mut BlockEntityScope<'_>) -> bool {
    let Some(stacks) = scope.with_view(|v| slots(&v)) else { return false };
    let host: &dyn Host = &*scope.host();
    let ids = stacks.map(|s| s.and_then(|s| s.item().id(host).map(str::to_owned)).unwrap_or_default());
    let tag = view_tag(&ids);
    let key = JavaString::from(VIEW);
    scope.with_view(|mut v| v.nbt().get(&key) != Some(&tag) && v.set_nbt(key, Some(tag))).unwrap_or(false)
}

fn set_slot(host: &mut dyn ServerHost, entity: BlockEntityRef, slot: usize, stack: Option<ItemStack>) -> bool {
    host.transaction(|host, tx| entity.set_item_slot(host, tx, slot as u32, stack).map_err(|_| ())).is_ok()
}

/// `activate`: put one of the held item in, or throw the first stored one out of the front.
fn activate(host: &mut dyn ServerHost, click: &BlockClick<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let Some(entity) = host.block_entity(level, click.pos) else { return };
    let stored: [Option<ItemStack>; SLOTS] = std::array::from_fn(|i| entity.item_slot(&*host, i as u32).ok().flatten());
    let in_hand = click.stack.filter(|s| s.count() > 0).cloned();
    let accepted = in_hand.as_ref().is_some_and(|s| held(&*host, s).accepted());
    match logic::activate(std::array::from_fn(|i| stored[i].is_some()), accepted) {
        Use::Insert(slot) => {
            let Some(stack) = in_hand else { return };
            let one = eject::remainder(&stack, stack.count() - 1);
            if set_slot(host, entity, slot, one)
                && let Some(player) = host.player(click.player)
            {
                let _ = LivingRef::new(player.entity()).set_hand_item(host, click.hand, eject::remainder(&stack, 1));
            }
        }
        Use::Eject(slot) => {
            let Some(stack) = stored[slot].clone() else { return };
            if set_slot(host, entity, slot, None) {
                let n = orient::facing_at(&*host, level, click.pos).normal();
                let at = std::array::from_fn::<f64, 3, _>(|i| f64::from(click.pos[i] + n[i]) + 0.5);
                let _ = level.spawn_item(host, at[0], at[1], at[2], stack, 10);
            }
        }
        Use::Nothing => {}
    }
}

/// Every use that is not sneaking is the charger's; answered either way so the block template's own use never runs.
fn use_block(side: HostSide<'_>, click: &BlockClick<'_>) -> InteractionResult {
    let HostSide::Server(host) = side else { return InteractionResult::Success };
    if interact::sneaking(&*host, click.player) {
        return InteractionResult::Pass;
    }
    activate(host, click);
    InteractionResult::SuccessServer
}

pub(super) struct ExCharger;

#[mod_api::sunrise_part]
impl BlockPart for ExCharger {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        Some(Some(orient::placement_full(level, event)?))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        Some(use_block(side, event.click))
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        Some(use_block(side, event.click))
    }

    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        node::remove(host, event.pos);
        None
    }
}

fn update_tag(nbt: &Compound) -> Compound {
    let mut out = Compound::new();
    let key = JavaString::from(VIEW);
    if let Some(view) = nbt.get(&key) {
        out.insert(key, view.clone());
    }
    out
}

#[mod_api::sunrise_part]
impl BlockEntityPart for ExCharger {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(update_tag(event.entity.nbt()))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::submit(host, event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, entity)) = event.subject.with_view(|v| (v.position(), v.handle())) else { return };
        let host = event.subject.host();
        node::report(host, pos, Sides::NotFront, 0.0, false);
        let now = host.level(host.dimension()).and_then(|level| level.game_time(&*host));
        let worked = now.is_some_and(|t| t % RATE == 0) && work(&mut event.subject, pos);
        let seen = refresh_view(&mut event.subject);
        let host = event.subject.host();
        if worked || seen {
            let _ = entity.set_changed(host);
        }
        if seen {
            let _ = entity.sync(host);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_update_tag_carries_only_the_view() {
        let mut nbt = Compound::new();
        let ids = ["ae2:certus_quartz_crystal".to_owned(), String::new(), String::new(), String::new()];
        nbt.insert(JavaString::from(VIEW), view_tag(&ids));
        power::write(&mut nbt, 100.0);
        let tag = update_tag(&nbt);
        assert_eq!(tag.get(&JavaString::from(VIEW)), Some(&view_tag(&ids)));
        assert!(tag.get(&JavaString::from(power::KEY)).is_none());
    }
}
