//! The chamber's block (`ReactionChamberBlock`) and its block entity's tick (`ReactionChamberEntity.tickingRequest`).

use super::host::{self, Neighbours, NetGrid, bench_of, js, snapshot};
use super::logic::{self, State};
use super::render;
use crate::addons::advanced_ae::recipes;
use crate::addons::advanced_ae::wire::TANK_OUT;
use crate::api::Pos;
use crate::api::device::{DeviceNode, device_status, remove_device_node, report_device_node};
use crate::api::storage::{ae_per_fe, power_usage_multiplier};
use mod_api::*;

const ALL_SIDES: u8 = 0b11_1111;

pub(super) struct Chamber;

fn sneaking(host: &dyn ServerHost, player: u128) -> bool {
    host.player(player).is_some_and(|p| {
        let e = p.entity();
        e.is_shift_key_down(host).unwrap_or(false) || e.is_crouching(host).unwrap_or(false)
    })
}

/// `FluidUtil.interactWithFluidHandler`: a bucket (or any fluid container) in hand against the chamber's tanks.
fn bucket(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    if click.stack.is_none() {
        return false;
    }
    let Some(player) = host.player(click.player) else { return false };
    let Some(level) = player.level(&*host) else { return false };
    let side = Direction::ALL.into_iter().find(|d| d.normal() == click.hit.face);
    if !fluid_util::interact_with_fluid_handler(host, player, click.hand, level, click.pos, side) {
        return false;
    }
    if let Some(be) = host.block_entity(level, click.pos) {
        let _ = be.sync(host);
    }
    true
}

fn open_menu(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> bool {
    let Some(level) = host.level(host.dimension()) else { return false };
    let (Some(player), Some(entity)) = (host.player(click.player), host.block_entity(level, click.pos)) else { return false };
    matches!(player.open_menu(host, entity), Ok(true))
}

fn result(done: bool) -> Option<InteractionResult> {
    Some(if done { InteractionResult::SuccessServer } else { InteractionResult::Pass })
}

/// `OrientationStrategies.horizontalFacing`: the front back at the placer.
pub(super) fn facing_for(source: &PlacementSource) -> &'static str {
    let yaw = match source {
        PlacementSource::Player { yaw, .. } => f64::from(*yaw),
        PlacementSource::Directional { direction } => match direction {
            Direction::West => 90.0,
            Direction::East => -90.0,
            Direction::South => 0.0,
            _ => 180.0,
        },
        #[allow(unreachable_patterns)]
        _ => 0.0,
    };
    // Direction.fromYRot, opposite: yaw 0 looks south, so the block faces north.
    match ((yaw / 90.0 + 0.5).floor() as i64).rem_euclid(4) {
        0 => "north",
        1 => "east",
        2 => "south",
        _ => "west",
    }
}

#[mod_api::sunrise_part]
impl BlockPart for Chamber {
    fn state_for_placement(&self, level: LevelSide<'_>, event: &mut StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
        let LevelSide::Server(level) = level else { return None };
        let facing = facing_for(&event.context.source);
        Some(Some(level.state_with_property(event.state, "facing", facing)?))
    }

    fn use_without_item(&self, side: HostSide<'_>, event: &mut UseWithoutItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        let opened = open_menu(host, event.click);
        result(opened)
    }

    fn use_item_on(&self, side: HostSide<'_>, event: &mut UseItemOnEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        if sneaking(&*host, event.click.player) {
            return Some(InteractionResult::Pass);
        }
        if bucket(host, event.click) {
            return Some(InteractionResult::SuccessServer);
        }
        let opened = open_menu(host, event.click);
        result(opened)
    }

    fn on_destroyed_by_player(&self, host: &mut dyn ServerHost, event: &mut OnDestroyedByPlayerEvent<'_>) -> Option<bool> {
        remove_device_node(host, event.pos);
        None
    }
}

/// What the clients are sent (`writeToStream`): the input slots' ids (`view`) and the tanks.
fn update_tag(nbt: &Compound) -> Compound {
    let mut out = Compound::new();
    for key in ["fluids", host::VIEW] {
        if let Some(t) = nbt.get(&js(key)) {
            out.insert(js(key), t.clone());
        }
    }
    out
}

#[mod_api::sunrise_part]
impl BlockEntityPart for Chamber {
    fn block_entity_on_load(&self, event: &mut BlockEntityOnLoadEvent<'_>) {
        if let BlockEntitySideScope::Server(scope) = &mut event.subject {
            scope.with_view(|mut v| {
                let state = State::from_nbt(v.nbt()).after_reload();
                host::write_state(&mut v, &state);
            });
        }
    }

    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        Some(update_tag(event.entity.nbt()))
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        render::submit(host, event);
    }

    fn block_entity_tick(&self, event: &mut BlockEntityTickEvent<'_>) {
        let Some((pos, handle, snap)) = event.subject.with_view(|v| (v.position(), v.handle(), snapshot(&v))) else { return };
        tick(&mut event.subject, pos, handle, snap);
    }
}

fn tick(scope: &mut BlockEntityScope<'_>, pos: Pos, handle: BlockEntityRef, snap: host::Snapshot) {
    let host = scope.host();
    let Some(level) = host.level(host.dimension()) else { return };
    let facing = level.block_property(&*host, pos, "facing").map(str::to_owned).unwrap_or_else(|| "north".to_owned());
    report_device_node(host, pos, DeviceNode::new(ALL_SIDES, 0.0).without_channel());

    let before = State::from_nbt(&snap.nbt);
    let mut state = before.clone();
    let fe = host::held_fe(&snap.nbt);
    let fe_left = host::fe_into_buffer(fe, &mut state, ae_per_fe());
    let mut bench = bench_of(&*host, &snap);
    let tanks_before = bench.tanks.clone();
    let bench_before = bench.clone();

    // Upstream works from the grid's tick manager: a chamber off any grid never ticks.
    if device_status(&*host, pos).is_some() {
        let all = recipes::all(&*host);
        let mult = power_usage_multiplier();
        let limit = |id: &str| host::max_stack(&*host, id);
        let mut grid = NetGrid { host: &*host, pos };
        logic::craft_tick(&mut state, &mut bench, &all, mult, &limit, &mut grid);
    }

    let slot_writes = host::slot_changes(&*host, &snap.items, &bench);
    let want = if state.working { "true" } else { "false" };
    if level.block_property(&*host, pos, "working") != Some(want) {
        let _ = level.set_block_property(host, pos, "working", want, BlockUpdateFlags::from_bits_retain(3));
    }

    let data = host::data_slots(&state, &bench.tanks);
    let sync = bench.tanks != tanks_before || view_of(&bench) != view_of(&bench_before);
    let (changed, synced_nbt) = scope
        .with_view(|mut v| {
            let mut changed = false;
            for (slot, stack) in slot_writes {
                changed |= v.set_item_slot(slot as u32, stack).unwrap_or(false);
            }
            changed |= host::write_state(&mut v, &state) && state != before;
            let tanks_written = host::write_tanks(&mut v, &bench.tanks);
            let view_written = host::write_view(&mut v, &bench);
            changed |= tanks_written || view_written;
            if fe_left != fe {
                changed |= v.set_nbt(js("energy"), Some(Tag::Int(fe_left)));
            }
            v.set_data_slots(&data);
            (changed, tanks_written || view_written)
        })
        .unwrap_or((false, false));
    let host = scope.host();
    if changed {
        let _ = handle.set_changed(host);
    }
    if sync || synced_nbt {
        let _ = handle.sync(host);
    }

    export(scope, pos, &facing, &state);
}

/// The ids the in-world render shows: the nine inputs.
fn view_of(bench: &logic::Bench) -> Vec<Option<String>> {
    bench.inputs.iter().map(|s| s.as_ref().map(|(id, _)| id.clone())).collect()
}

/// `pushOutResult`, on the entity as the tick left it.
fn export(scope: &mut BlockEntityScope<'_>, pos: Pos, facing: &str, state: &State) {
    if !state.auto_export || !state.sides.iter().any(|s| *s) {
        return;
    }
    let Some(snap) = scope.with_view(|v| snapshot(&v)) else { return };
    let bench = bench_of(&*scope.host(), &snap);
    if bench.output.is_none() && bench.tanks[TANK_OUT].is_none() {
        return;
    }
    let mut sink = Neighbours { scope, pos };
    logic::push_out(state, facing, &bench, &mut sink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placement_faces_the_player() {
        let from = |yaw: f32| facing_for(&PlacementSource::Player { yaw, pitch: 0.0, sneaking: false });
        // A player looking south (yaw 0) gets a block facing north, back at them.
        assert_eq!([0.0, 90.0, 180.0, 270.0, -90.0].map(from), ["north", "east", "south", "west", "west"]);
        assert_eq!(from(-45.0), "north");
        assert_eq!(facing_for(&PlacementSource::Directional { direction: Direction::North }), "south");
        assert_eq!(facing_for(&PlacementSource::Directional { direction: Direction::East }), "west");
    }

    #[test]
    fn the_update_tag_carries_tanks_and_inputs() {
        let mut nbt = Compound::new();
        nbt.insert(js("fluids"), Tag::List(Vec::new()));
        nbt.insert(js(host::VIEW), Tag::List(vec![Tag::String(js("ae2:printed_silicon")), Tag::String(js(""))]));
        nbt.insert(js("energy"), Tag::Int(5));
        let tag = update_tag(&nbt);
        let Some(Tag::List(view)) = tag.get(&js(host::VIEW)) else { panic!("view") };
        assert_eq!(view.len(), 2);
        assert!(tag.get(&js("fluids")).is_some());
        assert!(tag.get(&js("energy")).is_none());
    }
}
