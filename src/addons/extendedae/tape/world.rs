//! Packing and placing devices: blocks through `mod_api`, cable-bus parts through `api::hosts::{take_part, put_part}`.

use super::data::{self, Packed, PACKAGE, SLOT};
use crate::api::hosts::{PackedPart, aimed_host, put_part, take_part};
use mod_api::*;

const CUSTOM_DATA: &str = "minecraft:custom_data";
const CABLE_BUS: &str = "ae2:cable_bus";
/// A dropped item's pickup delay in ticks.
const PICKUP_DELAY: i32 = 10;

fn key(s: &str) -> JavaString {
    JavaString::from(s)
}

/// The `minecraft:custom_data` compound of a package.
pub(super) fn packed_of(stack: &ItemStack) -> Option<Packed> {
    match stack.components()?.as_nbt().get(&key(CUSTOM_DATA))? {
        Tag::Compound(tag) => Packed::from_tag(tag),
        _ => None,
    }
}

fn package_stack(host: &dyn Host, packed: &Packed) -> Option<ItemStack> {
    let item = host.item_key(&Identifier::parse(PACKAGE).ok()?)?;
    let mut stack = ItemStack::new(item, 1)?;
    let mut patch = Compound::new();
    patch.insert(key(CUSTOM_DATA), Tag::Compound(packed.to_tag()));
    stack.set_components(patch).ok()?;
    Some(stack)
}

fn sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player).is_some_and(|p| {
        let e = p.entity();
        e.is_shift_key_down(host).unwrap_or(false) || e.is_crouching(host).unwrap_or(false)
    })
}

/// One `slots` entry: the stack's own NBT with its slot index.
fn encode_slot(host: &dyn Host, slot: usize, stack: &ItemStack) -> Option<Compound> {
    let mut tag = stack.to_nbt(host)?;
    tag.insert(key(SLOT), Tag::Int(i32::try_from(slot).ok()?));
    Some(tag)
}

fn decode_slots(host: &dyn Host, slots: &[Compound]) -> Option<Vec<Option<ItemStack>>> {
    let mut out: Vec<Option<ItemStack>> = Vec::new();
    for tag in slots {
        let Some(Tag::Int(slot)) = tag.get(&key(SLOT)) else { return None };
        let slot = usize::try_from(*slot).ok()?;
        if out.len() <= slot {
            out.resize(slot + 1, None);
        }
        out[slot] = Some(ItemStack::from_nbt(host, tag)?);
    }
    Some(out)
}

/// The declared container size comes back with an out-of-range read.
fn slot_count(host: &dyn Host, be: BlockEntityRef) -> u32 {
    match be.item_slot(host, u32::MAX) {
        Err(BlockEntityItemError::SlotOutOfBounds { slots, .. }) => slots,
        _ => 0,
    }
}

// ---- The tape

fn read_block(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> Option<Packed> {
    let state = host.block_state_string(level.block_state(host, pos)?)?;
    let block_id = state.split('[').next()?.to_owned();
    if !data::block_allowed(&block_id) {
        return None;
    }
    let be = host.block_entity(level, pos)?;
    let id = be.kind(host)?.id(host)?.to_owned();
    let slots = (0..slot_count(host, be))
        .filter_map(|i| be.item_slot(host, i).ok().flatten().map(|s| (i as usize, s)))
        .map(|(i, s)| encode_slot(host, i, &s))
        .collect::<Option<Vec<_>>>()?;
    Some(Packed::Block { id, block_id, state, ctx: be.data(host)?, slots })
}

/// Lifts the block out without drops, once it has been read.
fn remove_block(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) -> bool {
    let Some(air) = host.block_state_id("minecraft:air") else { return false };
    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::SUPPRESS_DROPS | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS;
    matches!(level.set_block(host, pos, air, flags), Ok(true))
}

/// ItemMEPackingTape.useOn: sneaking, as a GUI block is only reached that way.
pub(super) fn tape_use(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    if !sneaking(&*host, click.player) {
        return None;
    }
    let (side, id) = aimed_host(&*host, click)?;
    let level = host.level(host.dimension())?;
    let package = match side {
        Some(side) if data::part_allowed(&id) => pack_part(host, click.pos, side)?,
        None if data::block_allowed(&id) => {
            let package = package_stack(&*host, &read_block(&*host, level, click.pos)?)?;
            remove_block(host, level, click.pos).then_some(package)?
        }
        _ => return None,
    };
    Some(finish(host, level, click, package))
}

/// Lifts the part out into a package; it goes back where it was when that cannot be made.
fn pack_part(host: &mut dyn ServerHost, pos: [i32; 3], side: usize) -> Option<ItemStack> {
    let part = take_part(host, pos, side)?;
    let slots = part.slots.iter().enumerate().filter_map(|(i, s)| s.as_ref().map(|s| encode_slot(&*host, i, s))).collect::<Option<Vec<_>>>();
    let package = slots.and_then(|slots| package_stack(&*host, &Packed::Part { id: part.id.clone(), ctx: part.nbt.clone(), slots }));
    if package.is_none() {
        put_part(host, pos, side, &part);
    }
    package
}

/// Spawns the package at the device's position and wears the tape by 1.
fn finish(host: &mut dyn ServerHost, level: LevelRef, click: &BlockClick<'_>, package: ItemStack) -> InteractionResult {
    let at = click.pos.map(|c| f64::from(c) + 0.5);
    let _ = level.spawn_item(host, at[0], at[1], at[2], package, PICKUP_DELAY);
    if let (Some(tape), Some(player)) = (click.stack, host.player(click.player)) {
        if let Ok(worn) = tape.hurt_and_break(host, level, 1, Some(player)) {
            let _ = LivingRef::new(player.entity()).set_hand_item(host, click.hand, worn);
        }
    }
    InteractionResult::SuccessServer
}

// ---- The package

fn place_block(host: &mut dyn ServerHost, level: LevelRef, at: [i32; 3], packed: &Packed) -> bool {
    let Packed::Block { state, ctx, slots, .. } = packed else { return false };
    let Some(items) = decode_slots(&*host, slots) else { return false };
    let free = level.block_state(&*host, at).and_then(|s| host.block_states().replaceable(s)).unwrap_or(false);
    let Some(state) = host.block_state_id(state).filter(|_| free) else { return false };
    if !matches!(level.set_block(host, at, state, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::NEIGHBORS), Ok(true)) {
        return false;
    }
    let loaded = host.block_entity(level, at).is_some_and(|be| {
        be.replace_data(host, ctx.clone()).is_ok()
            && host
                .transaction(|host, tx| {
                    for (i, stack) in items.iter().enumerate() {
                        if stack.is_some() {
                            be.set_item_slot(host, tx, i as u32, stack.clone()).map_err(|_| ())?;
                        }
                    }
                    Ok::<(), ()>(())
                })
                .is_ok()
    });
    if !loaded {
        remove_block(host, level, at);
    }
    loaded
}

fn is_cable_bus(host: &dyn Host, level: LevelRef, pos: [i32; 3]) -> bool {
    level.block(host, pos).and_then(|b| b.id(host)) == Some(CABLE_BUS)
}

/// PartPlacement: onto the clicked cable's face, else onto the cable beside it facing back.
fn place_part(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], face: [i32; 3], packed: &Packed) -> bool {
    let (Packed::Part { id, ctx, slots }, Some(side)) = (packed, data::side_of(face)) else { return false };
    let Some(slots) = decode_slots(&*host, slots) else { return false };
    let part = PackedPart { id: id.clone(), nbt: ctx.clone(), slots };
    let beside = [pos[0] + face[0], pos[1] + face[1], pos[2] + face[2]];
    [(pos, side), (beside, side ^ 1)].into_iter().any(|(at, side)| is_cable_bus(&*host, level, at) && put_part(host, at, side, &part))
}

/// ItemPackage.useOn: the device goes where the clicked face looks, the package is used up.
pub(super) fn package_use(host: &mut dyn ServerHost, event: &UseOnEvent<'_>) -> Option<InteractionResult> {
    let packed = packed_of(event.stack)?;
    let level = host.level(host.dimension())?;
    let beside = [event.pos[0] + event.face[0], event.pos[1] + event.face[1], event.pos[2] + event.face[2]];
    let placed = match packed {
        Packed::Block { .. } => place_block(host, level, beside, &packed),
        Packed::Part { .. } => place_part(host, level, event.pos, event.face, &packed),
    };
    if !placed {
        return Some(InteractionResult::Fail);
    }
    let resource = ItemResource::of(event.stack);
    let hand = ItemPlace::PlayerHand { player: event.player, hand: event.hand };
    let _ = host.transaction(|host, tx| match hand.extract(host, tx, &resource, 1) {
        Ok(1) => Ok(()),
        _ => Err(()),
    });
    Some(InteractionResult::SuccessServer)
}
