//! The Quantum Crafter's block and entity tick (`QuantumCrafterBlock`, `QuantumCrafterEntity.tickingRequest`).

use super::host::{self, NetGrid, snapshot};
use super::logic::{self, Saved};
use super::wire::{BUFFER_AE, CRAFTER, CRAFTER_MENU};
use crate::addons::extendedae::machine_kit::{eject, interact, node, orient, power};
use crate::api::Pos;
use crate::api::device::device_status;
use crate::api::storage::{ae_per_fe, power_usage_multiplier};
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// The FE the block's face holds: `BUFFER_AE` at AE2's default 2 AE per FE.
const FE_BUFFER: i32 = 4000;
/// Ticks between runs while there was nothing to do.
const IDLE_TICKS: i64 = 10;

static NEXT: Mutex<Option<HashMap<(&'static str, Pos), i64>>> = Mutex::new(None);

pub(crate) fn forget() {
    *NEXT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn due(dim: &'static str, pos: Pos, now: i64) -> bool {
    NEXT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&(dim, pos))).is_none_or(|next| now >= *next)
}

fn sleep_until(dim: &'static str, pos: Pos, next: i64) {
    NEXT.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert((dim, pos), next);
}

/// Runs the entity's next tick now.
pub(crate) fn wake(dim: &'static str, pos: Pos) {
    if let Some(map) = NEXT.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        map.remove(&(dim, pos));
    }
}

struct Crafter;

#[mod_api::sunrise_part]
impl BlockPart for Crafter {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        Some(Some(orient::placement_full(level, event)?))
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if interact::sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        Some(interact::handled(interact::open_menu(host, event.click)))
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if interact::sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        Some(interact::handled(interact::open_menu(host, event.click)))
    }

    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        node::remove(host, event.pos);
        host::drop_pos(host.dimension(), event.pos);
        None
    }
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Crafter {
    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        tick(&mut event.subject);
    }
}

/// Registers the block entity with its container, FE face and menu; `crafter::register` calls it.
pub(crate) fn register(r: &mut dyn Registrar) {
    let ty = r.block_entity_type(CRAFTER).blocks(&[CRAFTER]).ticker_when(|_, _, _| true).build();
    if let Err(e) = r.block_entity_part(&ty, Crafter) {
        panic!("advanced_ae: quantum crafter block entity: {e}");
    }
    let key = r.block_key(CRAFTER);
    r.block_container(
        &key,
        ModContainer {
            slots: logic::SLOTS,
            faces: std::array::from_fn(|_| logic::PATTERNS.chain(logic::OUTPUTS).collect()),
            inputs: logic::PATTERNS.collect(),
            outputs: logic::OUTPUTS.collect(),
            insert_rules: Vec::new(),
            menu: Some(CRAFTER_MENU.to_owned()),
        },
    );
    r.block_energy(
        &key,
        ModEnergyBuffer { capacity: FE_BUFFER, max_insert: FE_BUFFER, max_extract: 0, insert_faces: [true; 6], extract_faces: [false; 6] },
    );
}

fn tick(scope: &mut BlockEntityScope<'_>) {
    let Some((pos, handle, snap)) = scope.with_view(|v| (v.position(), v.handle(), snapshot(&v))) else { return };
    let host = scope.host();
    let dim = host.dimension();
    let Some(level) = host.level(dim) else { return };
    node::report(host, pos, node::Sides::All, 0.0, true);
    host::note(dim, pos);
    let now = level.game_time(&*host).unwrap_or(0);
    let active = device_status(&*host, pos).is_some_and(|s| s.active);
    if !active {
        set_working(host, level, pos, false);
        return;
    }
    if !due(dim, pos, now) {
        return;
    }
    let facing = orient::facing_at(&*host, level, pos);
    let spin = orient::spin_at(&*host, level, pos);
    let powered = host::powered(&*host, level, pos);
    let (before, mut saved) = (Saved::from_nbt(&snap.nbt), Saved::from_nbt(&snap.nbt));
    saved.sync_patterns(&host::sigs_of(&*host, &snap));
    let (speed, redstone) = host::cards_of(&*host, &snap);
    let mut buffer = host::buffer_of(&snap.nbt);
    let fe = host::held_fe(&snap.nbt);
    let fe_left = host::fe_into_buffer(fe, &mut buffer, ae_per_fe());
    let buffer_before = buffer;
    let mut bench = host::bench_of(&*host, &snap, &saved);
    let patterns = host::patterns_of(&*host, &snap);
    let stacks = host::stack_limits(&*host, &patterns);
    let limit_of = |k: &crate::api::AeKey| stacks.get(k).copied().unwrap_or(64);
    let mut work = logic::Work::default();
    if saved.redstone.allows(redstone > 0, powered) {
        let mut net = NetGrid { host: &mut *host, pos };
        work = logic::work(&mut saved, &mut bench, &patterns, speed, &mut buffer, power_usage_multiplier(), &mut net, &limit_of);
    }
    let mut net = NetGrid { host: &mut *host, pos };
    logic::push_to_grid(&mut bench, saved.me_export, &mut net);
    saved.send = bench.send.clone();
    sleep_until(dim, pos, now + if work.busy { 1 } else { IDLE_TICKS });

    let slot_writes = host::slot_changes(&*host, &snap, &bench);
    let data = saved.data(speed, redstone > 0);
    let changed = scope
        .with_view(|mut v| {
            let mut changed = false;
            for (slot, stack) in slot_writes {
                changed |= v.set_item_slot(slot as u32, stack).unwrap_or(false);
            }
            if saved != before {
                changed |= host::write_saved(&mut v, &saved);
            }
            if buffer != buffer_before || fe_left != fe {
                let mut tmp = Compound::new();
                power::write(&mut tmp, buffer.min(BUFFER_AE));
                for (k, t) in tmp.iter() {
                    changed |= v.set_nbt(k.clone(), Some(t.clone()));
                }
                changed |= v.set_nbt(host::js("energy"), Some(Tag::Int(fe_left)));
            }
            v.set_data_slots(&data);
            changed
        })
        .unwrap_or(false);
    let host = scope.host();
    if changed {
        let _ = handle.set_changed(host);
    }
    set_working(host, level, pos, work.crafted);
    if !saved.me_export {
        export(scope, pos, &saved, facing, spin);
    }
}

fn set_working(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, working: bool) {
    let want = if working { "true" } else { "false" };
    if level.block_property(&*host, pos, "working") != Some(want) {
        let _ = level.set_block_property(host, pos, "working", want, BlockUpdateFlags::from_bits_retain(3));
    }
}

/// `pushOutResult` with `me_export` off: each output slot into the neighbours on the allowed sides.
fn export(scope: &mut BlockEntityScope<'_>, pos: Pos, saved: &Saved, facing: Direction, spin: u8) {
    let sides = logic::output_sides(saved, facing, spin);
    if sides.is_empty() {
        return;
    }
    for slot in logic::OUTPUTS {
        let Some(count) = scope.with_view(|v| v.item_slot(slot as u32).map(|s| s.count())).flatten() else { continue };
        eject::spread(&sides, count, &mut |side, n| eject::item_slot_to(scope, pos, slot as u32, side, n));
    }
}
