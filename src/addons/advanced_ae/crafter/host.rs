//! The crafter's entity as the host holds it, and what the terminal reaches it by: slots, settings, the crafters on a grid.

use super::logic::{self, Bench, PATTERNS, PATTERN_ITEM, REDSTONE_CARD, Saved, SPEED_CARD, Stack, UPGRADES};
use super::wire::{PATTERN_SLOTS, ShowMode};
use crate::addons::extendedae::machine_kit::power;
use crate::api::crafting::{PatternView, decode_pattern};
use crate::api::device::{node_block, same_grid};
use crate::api::storage::{self, extract_energy, key_of_stack, key_to_string, stack_of_key};
use crate::api::{Actionable, AeKey, Pos};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

type Dim = &'static str;

static REGISTRY: Mutex<Option<HashSet<(Dim, Pos)>>> = Mutex::new(None);

fn registry() -> std::sync::MutexGuard<'static, Option<HashSet<(Dim, Pos)>>> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn forget() {
    *registry() = None;
}

pub(super) fn note(dim: Dim, pos: Pos) {
    registry().get_or_insert_with(HashSet::new).insert((dim, pos));
}

pub(super) fn drop_pos(dim: Dim, pos: Pos) {
    if let Some(set) = registry().as_mut() {
        set.remove(&(dim, pos));
    }
}

pub(super) fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

// ---- Items

pub(super) fn stack_key(host: &dyn Host, stack: &ItemStack) -> Stack {
    (key_of_stack(host, stack), i64::from(stack.count()))
}

pub(super) fn stack_from(host: &dyn Host, key: &AeKey, n: i64) -> Option<ItemStack> {
    stack_of_key(host, key, u32::try_from(n).ok().filter(|n| *n > 0)?)
}

/// The most of `key` one slot holds.
pub(super) fn max_stack(host: &dyn Host, key: &AeKey) -> i64 {
    stack_of_key(host, key, 1).and_then(|s| host.max_stack_size(s.item())).map_or(64, i64::from).max(1)
}

/// The slot limit of every key the patterns can put in the output slots.
pub(super) fn stack_limits(host: &dyn Host, patterns: &[Option<PatternView>]) -> HashMap<AeKey, i64> {
    let keys = patterns.iter().flatten().flat_map(|v| {
        let leaves = v.inputs.iter().flat_map(|i| i.remainders.iter().map(|(_, left)| left));
        v.outputs.iter().map(|(k, _)| k).chain(leaves)
    });
    keys.map(|k| (k.clone(), max_stack(host, k))).collect()
}

pub(super) fn id_of(host: &dyn Host, stack: &ItemStack) -> Option<String> {
    stack.item().id(host).map(str::to_owned)
}

// ---- The entity's slots and saved compound

pub(super) struct Snapshot {
    pub(super) nbt: Compound,
    pub(super) items: Vec<Option<ItemStack>>,
}

pub(super) fn snapshot(v: &BlockEntityView<'_>) -> Snapshot {
    Snapshot { nbt: v.nbt().clone(), items: (0..logic::SLOTS).map(|i| v.item_slot(i as u32).and_then(|s| s.to_owned())).collect() }
}

pub(super) fn snapshot_of(host: &dyn Host, entity: BlockEntityRef) -> Option<Snapshot> {
    let nbt = entity.data(host)?;
    Some(Snapshot { nbt, items: (0..logic::SLOTS).map(|i| entity.item_slot(host, i as u32).ok().flatten()).collect() })
}

pub(super) fn patterns_of(host: &dyn Host, s: &Snapshot) -> Vec<Option<PatternView>> {
    PATTERNS.map(|i| s.items.get(i).and_then(Option::as_ref).and_then(|st| decode_pattern(host, st))).collect()
}

pub(super) fn sigs_of(host: &dyn Host, s: &Snapshot) -> Vec<String> {
    PATTERNS.map(|i| s.items.get(i).and_then(Option::as_ref).map_or_else(String::new, |st| key_to_string(&key_of_stack(host, st)))).collect()
}

/// The speed cards and the redstone cards installed, within the slots' limits.
pub(super) fn cards_of(host: &dyn Host, s: &Snapshot) -> (usize, usize) {
    let count = |card: &str| UPGRADES.filter_map(|i| s.items.get(i)?.as_ref()).filter(|st| id_of(host, st).as_deref() == Some(card)).count();
    (count(SPEED_CARD).min(logic::MAX_SPEED_CARDS), count(REDSTONE_CARD).min(logic::MAX_REDSTONE_CARDS))
}

pub(super) fn bench_of(host: &dyn Host, s: &Snapshot, saved: &Saved) -> Bench {
    let out = logic::OUTPUTS.map(|i| s.items.get(i).and_then(Option::as_ref).map(|st| stack_key(host, st))).collect();
    Bench::new(out, saved.send.clone())
}

/// Every output slot `bench` holds differently from `old`, as the stacks to put there.
pub(super) fn slot_changes(host: &dyn Host, old: &Snapshot, bench: &Bench) -> Vec<(usize, Option<ItemStack>)> {
    let mut out = Vec::new();
    for (i, want) in logic::OUTPUTS.zip(&bench.out) {
        let was = old.items.get(i).and_then(Option::as_ref).map(|st| stack_key(host, st));
        if was != *want {
            out.push((i, want.as_ref().and_then(|(k, n)| stack_from(host, k, *n))));
        }
    }
    out
}

pub(super) fn write_saved(v: &mut BlockEntityView<'_>, saved: &Saved) -> bool {
    let mut tmp = Compound::new();
    saved.write(&mut tmp);
    let mut changed = false;
    for (k, t) in tmp.iter() {
        if v.nbt().get(k) != Some(t) {
            changed |= v.set_nbt(k.clone(), Some(t.clone()));
        }
    }
    changed
}

/// The FE a block took in, into the AE buffer as far as it has room; the FE left.
pub(super) fn fe_into_buffer(held: i32, buffer: &mut f64, ratio: f64) -> i32 {
    if held <= 0 || !(ratio.is_finite() && ratio > 0.0) {
        return held.max(0);
    }
    let room = ((super::wire::BUFFER_AE - *buffer).max(0.0) / ratio).floor();
    let fe = f64::from(held).min(room) as i32;
    *buffer += f64::from(fe) * ratio;
    held - fe
}

pub(super) fn held_fe(nbt: &Compound) -> i32 {
    match nbt.get(&js("energy")) {
        Some(Tag::Int(n)) => *n,
        _ => 0,
    }
}

pub(super) fn buffer_of(nbt: &Compound) -> f64 {
    power::read(nbt, super::wire::BUFFER_AE)
}

// ---- The grid

pub(super) struct NetGrid<'a> {
    pub(super) host: &'a mut dyn ServerHost,
    pub(super) pos: Pos,
}

impl logic::Grid for NetGrid<'_> {
    fn extract(&mut self, key: &AeKey, amount: i64, modulate: bool) -> i64 {
        storage::extract(self.host, self.pos, key, amount, if modulate { Actionable::Modulate } else { Actionable::Simulate })
    }

    fn insert(&mut self, key: &AeKey, amount: i64) -> i64 {
        storage::insert(self.host, self.pos, key, amount, Actionable::Modulate)
    }

    fn stored(&mut self, key: &AeKey) -> i64 {
        storage::amount_of(self.host, self.pos, key)
    }
}

impl power::Grid for NetGrid<'_> {
    fn extract(&mut self, ae: f64, modulate: bool) -> f64 {
        extract_energy(&*self.host, self.pos, ae, if modulate { Actionable::Modulate } else { Actionable::Simulate })
    }
}

// ---- Redstone

pub(super) fn powered(host: &dyn Host, level: LevelRef, pos: Pos) -> bool {
    level.has_neighbor_signal(host, pos)
}

// ---- What the terminal reaches

/// A crafter on a grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CrafterRef {
    pub(crate) pos: Pos,
    pub(crate) entity: BlockEntityRef,
}

/// A crafter's pattern slots as the terminal lists them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CrafterView {
    pub(crate) patterns: Vec<Option<ItemStack>>,
    pub(crate) enabled: [bool; PATTERN_SLOTS],
    pub(crate) invalid: [bool; PATTERN_SLOTS],
    /// Show on the terminal.
    pub(crate) show: bool,
}

/// Every Quantum Crafter on the grid of `node`, in position order.
pub(crate) fn crafters_on(host: &dyn Host, node: Pos) -> Vec<CrafterRef> {
    let mut all: Vec<Pos> = registry().as_ref().map(|set| set.iter().filter(|(d, _)| *d == host.dimension()).map(|(_, p)| *p).collect()).unwrap_or_default();
    all.sort_unstable();
    let Some(level) = host.level(host.dimension()) else { return Vec::new() };
    all.into_iter()
        .filter(|pos| same_grid(host, node, *pos) && node_block(host, *pos).as_deref() == Some(super::wire::CRAFTER))
        .filter_map(|pos| Some(CrafterRef { pos, entity: host.block_entity(level, pos)? }))
        .collect()
}

pub(crate) fn view(host: &dyn Host, c: &CrafterRef) -> Option<CrafterView> {
    let snap = snapshot_of(host, c.entity)?;
    let saved = Saved::from_nbt(&snap.nbt);
    Some(CrafterView {
        patterns: PATTERNS.map(|i| snap.items[i].clone()).collect(),
        enabled: std::array::from_fn(|i| saved.jobs[i].enabled),
        invalid: saved.invalid,
        show: saved.show,
    })
}

/// Whether the terminal lists a crafter in `mode` (`QuantumCrafterTermMenu`'s filter).
pub(crate) fn listed(view: &CrafterView, mode: ShowMode) -> bool {
    match mode {
        ShowMode::All => true,
        ShowMode::Visible => view.show,
        ShowMode::NotFull => view.show && view.patterns.iter().any(Option::is_none),
    }
}

/// Whether a pattern slot takes `stack`.
pub(crate) fn accepts_pattern(host: &dyn Host, stack: &ItemStack) -> bool {
    id_of(host, stack).as_deref() == Some(PATTERN_ITEM)
}

/// Puts `stack` (None empties it) in pattern slot `slot`; false when the slot refuses it.
pub(crate) fn set_pattern(host: &mut dyn ServerHost, c: &CrafterRef, slot: usize, stack: Option<ItemStack>) -> bool {
    if slot >= PATTERN_SLOTS || stack.as_ref().is_some_and(|s| s.count() != 1 || !accepts_pattern(&*host, s)) {
        return false;
    }
    let done = host.transaction(|host, tx| c.entity.set_item_slot(host, tx, slot as u32, stack).map_err(|_| ())).is_ok();
    if done {
        let _ = c.entity.set_changed(host);
    }
    done
}

/// `toggleEnablePattern`: false when the slot holds no pattern.
pub(crate) fn toggle(host: &mut dyn ServerHost, c: &CrafterRef, slot: usize) -> bool {
    edit(host, c.entity, |saved, snap, _| {
        let has = snap.items.get(slot).is_some_and(Option::is_some);
        if slot < PATTERN_SLOTS && has {
            saved.jobs[slot].enabled = !saved.jobs[slot].enabled;
        }
        slot < PATTERN_SLOTS && has
    })
}

/// Reads the settings, lets `f` change them and stores the result with the menu's data; what `f` answers.
pub(super) fn edit(host: &mut dyn ServerHost, entity: BlockEntityRef, f: impl FnOnce(&mut Saved, &Snapshot, &dyn Host) -> bool) -> bool {
    let Some(snap) = snapshot_of(&*host, entity) else { return false };
    let mut saved = Saved::from_nbt(&snap.nbt);
    let sigs = sigs_of(&*host, &snap);
    saved.sync_patterns(&sigs);
    if !f(&mut saved, &snap, &*host) {
        return false;
    }
    let mut data = Compound::new();
    saved.write(&mut data);
    let (speed, redstone) = cards_of(&*host, &snap);
    let _ = entity.merge_data_quiet(host, data);
    let _ = entity.set_data_slots(host, saved.data(speed, redstone > 0).to_vec());
    let _ = entity.set_changed(host);
    true
}
