//! The Crystal Fixer's block and block entity (`BlockCrystalFixer`, `TileCrystalFixer`): fuel by hand, the work tick.

use super::logic::{self, Run, SplitMix};
use super::{FUEL_KEY, PROGRESS};
use crate::addons::extendedae::CRYSTAL_FIXER;
use crate::addons::extendedae::machine_kit::eject::remainder;
use crate::addons::extendedae::machine_kit::interact::{handled, sneaking};
use crate::addons::extendedae::machine_kit::node::{self, Sides};
use crate::addons::extendedae::machine_kit::orient::{facing_at, placement_facing};
use crate::addons::extendedae::machine_kit::power::{self, NetGrid};
use crate::api::Pos;
use crate::api::storage::power_usage_multiplier;
use mod_api::*;

/// The one fuel slot.
const FUEL_SLOT: u32 = 0;

pub(super) struct Fixer;

pub(super) fn register(r: &mut dyn Registrar) {
    let ty = r.block_entity_type(CRYSTAL_FIXER).blocks(&[CRYSTAL_FIXER]).ticker_when(|_, _, _| true).build();
    if let Err(e) = r.block_entity_part(&ty, Fixer) {
        panic!("extendedae: crystal fixer block entity: {e}");
    }
    let key = r.block_key(CRYSTAL_FIXER);
    r.block_container(
        &key,
        ModContainer {
            slots: 1,
            faces: std::array::from_fn(|_| vec![0]),
            inputs: vec![0],
            outputs: vec![0],
            ..Default::default()
        },
    );
}

fn is_fuel(stack: &ItemStack) -> bool {
    FUEL_KEY.get().is_some_and(|key| stack.item() == *key)
}

/// The progress saved in `nbt`, within the run's range.
pub(super) fn read_progress(nbt: &Compound) -> i32 {
    match nbt.get(&JavaString::from(PROGRESS)) {
        Some(Tag::Int(n)) => (*n).clamp(0, logic::DONE - 1),
        _ => 0,
    }
}

fn offset(pos: Pos, side: Direction) -> Pos {
    let n = side.normal();
    [pos[0] + n[0], pos[1] + n[1], pos[2] + n[2]]
}

/// A fuel crystal in hand goes into the slot as far as it fits; the rest stays in the hand.
fn insert_fuel(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(held) = click.stack.filter(|s| s.count() > 0 && is_fuel(s)) else { return false };
    let Some(level) = host.level(host.dimension()) else { return false };
    let (Some(player), Some(be)) = (host.player(click.player), host.block_entity(level, click.pos)) else { return false };
    let current = be.item_slot(&*host, FUEL_SLOT).ok().flatten();
    if current.as_ref().is_some_and(|c| !c.is_stackable_with(held)) {
        return false;
    }
    let have = current.as_ref().map_or(0, ItemStack::count);
    let took = logic::room_for(held.count(), have);
    let mut merged = held.clone();
    if took == 0 || merged.set_count(have + took).is_err() {
        return false;
    }
    if host.transaction(|host, tx| be.set_item_slot(host, tx, FUEL_SLOT, Some(merged)).map_err(|_| ())).is_err() {
        return false;
    }
    let _ = LivingRef::new(player.entity()).set_hand_item(host, click.hand, remainder(held, took));
    let _ = be.set_changed(host);
    true
}

/// An empty hand takes the fuel back into the inventory.
fn take_fuel(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(level) = host.level(host.dimension()) else { return false };
    let (Some(player), Some(be)) = (host.player(click.player), host.block_entity(level, click.pos)) else { return false };
    let Some(stack) = be.item_slot(&*host, FUEL_SLOT).ok().flatten() else { return false };
    if host.transaction(|host, tx| be.set_item_slot(host, tx, FUEL_SLOT, None).map_err(|_| ())).is_err() {
        return false;
    }
    let _ = player.give_stack(host, stack);
    let _ = be.set_changed(host);
    true
}

#[mod_api::sunrise_part]
impl BlockPart for Fixer {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        Some(Some(placement_facing(&*level, event)?))
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if sneaking(&*host, event.click.player) || event.click.stack.is_some_and(|s| s.count() > 0) {
            return Some(InteractionResult::Pass);
        }
        Some(handled(take_fuel(host, event.click)))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else {
            return Some(if event.click.stack.is_some_and(is_fuel) { InteractionResult::Success } else { InteractionResult::Pass });
        };
        if sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        let empty_hand = event.click.stack.is_none_or(|s| s.count() == 0);
        Some(handled(if empty_hand { take_fuel(host, event.click) } else { insert_fuel(host, event.click) }))
    }

    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        node::remove(host, event.pos);
        None
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Fixer {
    fn can_place_item(&self, event: &mut CanPlaceItemEvent<'_>) -> Option<bool> {
        Some(event.slot == FUEL_SLOT as usize && is_fuel(event.stack))
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, handle, nbt, fuel)) = event.subject.with_view(|v| (v.position(), v.handle(), v.nbt().clone(), v.item_slot(FUEL_SLOT).and_then(|s| s.to_owned()))) else { return };
        let host = event.subject.host();
        node::report(host, pos, Sides::BackOnly, 0.0, false);
        let Some(level) = host.level(host.dimension()) else { return };
        let Some(time) = level.game_time(&*host) else { return };
        if time.rem_euclid(i64::from(logic::RUN_TICKS)) != 0 {
            return;
        }
        let front = offset(pos, facing_at(&*host, level, pos));
        let front_id = level.block(&*host, front).and_then(|b| b.id(&*host).map(str::to_owned));
        let progress = read_progress(&nbt);
        let mult = power_usage_multiplier();
        let run = {
            let mut grid = NetGrid { host: &*host, pos };
            let mut buffer = 0.0;
            let mut draw = |ae: f64| power::draw(&mut buffer, ae, mult, &mut grid, true);
            logic::work(progress, front_id.as_deref(), fuel.as_ref().is_some_and(is_fuel), logic::RUN_TICKS, &mut draw, &mut SplitMix::seeded(time, pos))
        };
        apply(&mut event.subject, level, handle, front, fuel, progress, run);
    }
}

/// Writes what the run did: the progress, the burnt crystal, and the block in front one stage up.
fn apply(scope: &mut BlockEntityScope<'_>, level: LevelRef, handle: BlockEntityRef, front: Pos, fuel: Option<ItemStack>, before: i32, run: Run) {
    let burnt = fuel.filter(|_| run.fuel_used).map(|s| remainder(&s, 1));
    if run.progress != before || burnt.is_some() {
        scope.with_view(|mut v| {
            v.set_nbt(JavaString::from(PROGRESS), Some(Tag::Int(run.progress)));
            if let Some(left) = burnt {
                let _ = v.set_item_slot(FUEL_SLOT, left);
            }
        });
        let _ = handle.set_changed(scope.host());
    }
    if let Some(next) = run.grow_to {
        let host = scope.host();
        if let Some(state) = host.block_state_id(next) {
            let _ = level.set_block(host, front, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
        }
    }
}
