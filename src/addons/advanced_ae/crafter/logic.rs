//! The Quantum Crafter's rules with no host in them (`QuantumCrafterEntity`): craft limits, crafting, power, saved state.

use super::wire::{AE_PER_SPEED, JobConfig, MAX_CRAFT, OUTPUT_SLOTS, PATTERN_SLOTS, SPEED};
use crate::addons::advanced_ae::wire::RELATIVE;
use crate::addons::extendedae::machine_kit::{orient, power};
use crate::api::AeKey;
use crate::api::crafting::{PatternInputView, PatternView};
use crate::api::storage::{key_from_string, key_to_string};
use mod_api::{Compound, Direction, JavaString, Tag};
use std::ops::Range;

pub(crate) type Stack = (AeKey, i64);

pub(crate) const PATTERN_ITEM: &str = "ae2:crafting_pattern";
pub(crate) const SPEED_CARD: &str = "ae2:speed_card";
pub(crate) const REDSTONE_CARD: &str = "ae2:redstone_card";
pub(crate) const PATTERNS: Range<usize> = 0..PATTERN_SLOTS;
pub(crate) const OUTPUTS: Range<usize> = PATTERN_SLOTS..PATTERN_SLOTS + OUTPUT_SLOTS;
pub(crate) const UPGRADES: Range<usize> = OUTPUTS.end..OUTPUTS.end + 5;
pub(crate) const SLOTS: usize = UPGRADES.end;
pub(crate) const MAX_SPEED_CARDS: usize = 4;
pub(crate) const MAX_REDSTONE_CARDS: usize = 1;

/// The menu's data slots.
pub(crate) const D_ENABLED: usize = 0;
pub(crate) const D_INVALID: usize = 1;
/// Bit 0 `me_export`, bit 1 show on the terminal, bit 2 a redstone card installed.
pub(crate) const D_FLAGS: usize = 2;
pub(crate) const D_REDSTONE: usize = 3;
/// Allowed output sides, bit i for `RELATIVE[i]`.
pub(crate) const D_SIDES: usize = 4;
pub(crate) const D_SPEED: usize = 5;
pub(crate) const DATA_SLOTS: usize = 6;

const K_ENABLED: &str = "enabled";
const K_INVALID: &str = "invalid";
const K_KEEP: &str = "keep";
const K_LIMIT: &str = "limit";
const K_SEND: &str = "send";
const K_SIDES: &str = "sides";
const K_EXPORT: &str = "me_export";
const K_SHOW: &str = "show";
const K_REDSTONE: &str = "redstone";
const K_SIGS: &str = "sigs";

fn js(s: &str) -> JavaString {
    JavaString::from(s)
}

/// The crafts one run does at `cards` speed cards (`speedFactor`).
pub(crate) fn speed_factor(cards: usize) -> i64 {
    SPEED[cards.min(MAX_SPEED_CARDS)]
}

/// The AE a working run costs before AE2's power multiplier.
pub(crate) fn power_cost(cards: usize) -> f64 {
    AE_PER_SPEED * speed_factor(cards) as f64
}

// ---- Settings

/// `REDSTONE_CONTROLLED`; LOW and HIGH count only with a redstone card installed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Redstone {
    #[default]
    Ignore = 0,
    Low = 1,
    High = 2,
}

impl Redstone {
    pub(crate) fn from_ordinal(n: i64) -> Self {
        match n {
            1 => Self::Low,
            2 => Self::High,
            _ => Self::Ignore,
        }
    }

    pub(crate) fn next(self) -> Self {
        match self {
            Self::Ignore => Self::Low,
            Self::Low => Self::High,
            Self::High => Self::Ignore,
        }
    }

    /// Whether the crafter may work with `powered` redstone at it.
    pub(crate) fn allows(self, has_card: bool, powered: bool) -> bool {
        match self {
            _ if !has_card => true,
            Self::Ignore => true,
            Self::Low => !powered,
            Self::High => powered,
        }
    }
}

/// What the entity keeps in its saved compound beside its items and internal power (`power::KEY`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Saved {
    pub(crate) jobs: Vec<JobConfig>,
    pub(crate) invalid: [bool; PATTERN_SLOTS],
    /// What no one took yet: the grid refused it or the output slots had no room.
    pub(crate) send: Vec<Stack>,
    /// Bit i is `RELATIVE[i]`.
    pub(crate) sides: [bool; 6],
    pub(crate) me_export: bool,
    pub(crate) show: bool,
    pub(crate) redstone: Redstone,
    /// Each pattern slot's key, to tell when a different pattern came in and its job settings no longer apply.
    pub(crate) sigs: Vec<String>,
}

impl Default for Saved {
    fn default() -> Self {
        Self {
            jobs: vec![JobConfig::default(); PATTERN_SLOTS],
            invalid: [false; PATTERN_SLOTS],
            send: Vec::new(),
            sides: [false; 6],
            me_export: true,
            show: true,
            redstone: Redstone::Ignore,
            sigs: vec![String::new(); PATTERN_SLOTS],
        }
    }
}

fn long_of(tag: &Tag) -> Option<i64> {
    match tag {
        Tag::Long(v) => Some(*v),
        Tag::Int(v) => Some(i64::from(*v)),
        Tag::Short(v) => Some(i64::from(*v)),
        Tag::Byte(v) => Some(i64::from(*v)),
        _ => None,
    }
}

fn flag(nbt: &Compound, key: &str, default: bool) -> bool {
    nbt.get(&js(key)).and_then(long_of).map_or(default, |v| v != 0)
}

fn longs(tag: &Tag) -> Vec<i64> {
    match tag {
        Tag::LongArray(v) => v.clone(),
        Tag::List(l) => l.iter().filter_map(long_of).collect(),
        _ => Vec::new(),
    }
}

impl Saved {
    pub(crate) fn from_nbt(nbt: &Compound) -> Self {
        let mut s = Self::default();
        let bytes = |key: &str| match nbt.get(&js(key)) {
            Some(Tag::ByteArray(b)) => b.clone(),
            _ => Vec::new(),
        };
        for (i, on) in bytes(K_ENABLED).into_iter().take(PATTERN_SLOTS).enumerate() {
            s.jobs[i].enabled = on != 0;
        }
        for (i, on) in bytes(K_INVALID).into_iter().take(PATTERN_SLOTS).enumerate() {
            s.invalid[i] = on != 0;
        }
        if let Some(Tag::List(lists)) = nbt.get(&js(K_KEEP)) {
            for (job, list) in s.jobs.iter_mut().zip(lists) {
                job.keep = longs(list).into_iter().map(|n| n.max(0)).collect();
            }
        }
        for (job, n) in s.jobs.iter_mut().zip(nbt.get(&js(K_LIMIT)).map(longs).unwrap_or_default()) {
            job.limit = n.max(0);
        }
        if let Some(Tag::List(list)) = nbt.get(&js(K_SEND)) {
            for tag in list {
                let Tag::Compound(c) = tag else { continue };
                let key = match c.get(&js("key")) {
                    Some(Tag::String(k)) => key_from_string(&k.to_string_lossy()),
                    _ => None,
                };
                let amount = c.get(&js("amount")).and_then(long_of).unwrap_or(0);
                if let Some(key) = key.filter(|_| amount > 0) {
                    s.send.push((key, amount));
                }
            }
        }
        let bits = nbt.get(&js(K_SIDES)).and_then(long_of).unwrap_or(0);
        s.sides = std::array::from_fn(|i| bits & (1 << i) != 0);
        s.me_export = flag(nbt, K_EXPORT, true);
        s.show = flag(nbt, K_SHOW, true);
        s.redstone = Redstone::from_ordinal(nbt.get(&js(K_REDSTONE)).and_then(long_of).unwrap_or(0));
        if let Some(Tag::List(list)) = nbt.get(&js(K_SIGS)) {
            for (sig, tag) in s.sigs.iter_mut().zip(list) {
                if let Tag::String(v) = tag {
                    *sig = v.to_string_lossy();
                }
            }
        }
        s
    }

    pub(crate) fn write(&self, nbt: &mut Compound) {
        let bytes = |on: &mut dyn Iterator<Item = bool>| Tag::ByteArray(on.map(u8::from).collect());
        nbt.insert(js(K_ENABLED), bytes(&mut self.jobs.iter().map(|j| j.enabled)));
        nbt.insert(js(K_INVALID), bytes(&mut self.invalid.iter().copied()));
        nbt.insert(js(K_KEEP), Tag::List(self.jobs.iter().map(|j| Tag::LongArray(j.keep.clone())).collect()));
        nbt.insert(js(K_LIMIT), Tag::LongArray(self.jobs.iter().map(|j| j.limit).collect()));
        let send = self
            .send
            .iter()
            .map(|(key, amount)| {
                let mut c = Compound::new();
                c.insert(js("key"), Tag::String(js(&key_to_string(key))));
                c.insert(js("amount"), Tag::Long(*amount));
                Tag::Compound(c)
            })
            .collect();
        nbt.insert(js(K_SEND), Tag::List(send));
        nbt.insert(js(K_SIDES), Tag::Int(self.side_bits()));
        nbt.insert(js(K_EXPORT), Tag::Byte(i8::from(self.me_export)));
        nbt.insert(js(K_SHOW), Tag::Byte(i8::from(self.show)));
        nbt.insert(js(K_REDSTONE), Tag::Int(self.redstone as i32));
        nbt.insert(js(K_SIGS), Tag::List(self.sigs.iter().map(|s| Tag::String(js(s))).collect()));
    }

    pub(crate) fn side_bits(&self) -> i32 {
        (0..RELATIVE.len()).filter(|i| self.sides[*i]).fold(0, |bits, i| bits | 1 << i)
    }

    /// Forgets the job of every slot whose pattern is not the one it was set for; true when any was.
    pub(crate) fn sync_patterns(&mut self, now: &[String]) -> bool {
        let mut changed = false;
        for (i, sig) in now.iter().enumerate().take(PATTERN_SLOTS) {
            if self.sigs[i] != *sig {
                self.jobs[i] = JobConfig::default();
                self.invalid[i] = false;
                self.sigs[i] = sig.clone();
                changed = true;
            }
        }
        changed
    }

    /// The menu's data: enabled and invalid masks, flags, redstone mode, sides and speed cards.
    pub(crate) fn data(&self, speed_cards: usize, redstone_card: bool) -> [i32; DATA_SLOTS] {
        let mask = |on: &mut dyn Iterator<Item = bool>| on.enumerate().fold(0, |m, (i, on)| m | i32::from(on) << i);
        let mut d = [0; DATA_SLOTS];
        d[D_ENABLED] = mask(&mut self.jobs.iter().map(|j| j.enabled));
        d[D_INVALID] = mask(&mut self.invalid.iter().copied());
        d[D_FLAGS] = i32::from(self.me_export) | i32::from(self.show) << 1 | i32::from(redstone_card) << 2;
        d[D_REDSTONE] = self.redstone as i32;
        d[D_SIDES] = self.side_bits();
        d[D_SPEED] = speed_cards.min(MAX_SPEED_CARDS) as i32;
        d
    }
}

// ---- The grid

/// The network as the crafter asks it; `modulate` false asks what would come.
pub(crate) trait Grid {
    fn extract(&mut self, key: &AeKey, amount: i64, modulate: bool) -> i64;
    fn insert(&mut self, key: &AeKey, amount: i64) -> i64;
    fn stored(&mut self, key: &AeKey) -> i64;
}

// ---- What a pattern needs

/// One key a pattern takes from the grid, all inputs that share it added.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Need {
    pub(crate) key: AeKey,
    pub(crate) consumed: bool,
    /// Per craft when consumed; once, returned afterwards, when not.
    pub(crate) amount: i64,
    pub(crate) keep: i64,
    /// What each consumed unit leaves behind.
    pub(crate) leaves: Vec<AeKey>,
}

/// What one craft takes of the input's key number `chosen` (`getMultiplier` times its amount).
pub(crate) fn required_total(input: &PatternInputView, chosen: usize) -> i64 {
    input.possible.get(chosen).map_or(0, |(_, amount)| amount.saturating_mul(input.multiplier.max(1)).max(0))
}

/// `isInputConsumed`: false for a tool that comes back unchanged or an input the outputs hold again.
pub(crate) fn is_consumed(input: &PatternInputView, chosen: usize, outputs: &[Stack]) -> bool {
    let Some((key, amount)) = input.possible.get(chosen) else { return false };
    if input.remainders.iter().any(|(from, left)| from == key && left == key) {
        return false;
    }
    !outputs.iter().any(|(out, n)| out == key && n >= amount)
}

/// Whether a recipe damages a tool (its remainder is the input's item with other data).
pub(crate) fn consumes_durability(view: &PatternView) -> bool {
    view.inputs.iter().any(|i| i.remainders.iter().any(|(from, left)| from != left && from.id() == left.id()))
}

/// For each input the first key the grid can supply (`requiredInputTotal` plus the keep when consumed), merged by key.
pub(crate) fn needs(view: &PatternView, keep: &[i64], grid: &mut dyn Grid) -> Option<Vec<Need>> {
    let mut out: Vec<Need> = Vec::new();
    for (i, input) in view.inputs.iter().enumerate() {
        let tries = if input.substitute { input.possible.len() } else { input.possible.len().min(1) };
        let kept = keep.get(i).copied().unwrap_or(0).max(0);
        let (chosen, consumed) = (0..tries).find_map(|k| {
            let consumed = is_consumed(input, k, &view.outputs);
            let want = required_total(input, k) + if consumed { kept } else { 0 };
            (required_total(input, k) > 0 && grid.extract(&input.possible[k].0, want, false) >= want).then_some((k, consumed))
        })?;
        let key = input.possible[chosen].0.clone();
        let amount = required_total(input, chosen);
        let leaves: Vec<AeKey> = input.remainders.iter().filter(|(from, left)| *from == key && *left != key).map(|(_, left)| left.clone()).collect();
        match out.iter_mut().find(|n| n.key == key && n.consumed == consumed) {
            Some(n) if consumed => {
                n.amount += amount;
                n.keep = n.keep.max(kept);
                n.leaves.extend(leaves);
            }
            Some(n) => n.amount = n.amount.max(amount),
            None => out.push(Need { key, consumed, amount, keep: if consumed { kept } else { 0 }, leaves }),
        }
    }
    Some(out)
}

/// `maximumCraftableAmount`, at most `MAX_CRAFT`; `in_slots` is how much of the output the output slots hold.
pub(crate) fn max_craftable(view: &PatternView, job: &JobConfig, grid: &mut dyn Grid, in_slots: i64) -> i64 {
    let Some(needs) = needs(view, &job.keep, grid) else { return 0 };
    let mut crafts = MAX_CRAFT;
    for need in needs.iter().filter(|n| n.consumed && n.amount > 0) {
        let ask = need.amount.saturating_mul(MAX_CRAFT).saturating_add(need.keep);
        let have = grid.extract(&need.key, ask, false);
        crafts = crafts.min((have - need.keep).max(0) / need.amount);
    }
    let Some((out, per)) = view.outputs.first().filter(|(_, n)| *n > 0) else { return 0 };
    if job.limit > 0 {
        let in_grid = grid.stored(out);
        // Upstream returns what the grid holds over the limit as the amount to craft (kept: F-7).
        if in_grid > job.limit {
            return in_grid / per;
        }
        crafts = crafts.min((job.limit - in_grid - in_slots).max(0) / per);
    }
    crafts.max(0)
}

// ---- The outputs

/// The output slots and the send list as the tick works on them.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bench {
    pub(crate) out: Vec<Option<Stack>>,
    pub(crate) send: Vec<Stack>,
}

impl Bench {
    pub(crate) fn new(out: Vec<Option<Stack>>, send: Vec<Stack>) -> Self {
        Self { out, send }
    }

    pub(crate) fn count(&self, key: &AeKey) -> i64 {
        self.out.iter().flatten().filter(|(k, _)| k == key).map(|(_, n)| n).sum()
    }

    /// Puts up to `n` into the slots (a stack of the same key first), at most `limit` in each; what went in.
    pub(crate) fn place(&mut self, key: &AeKey, n: i64, limit: i64) -> i64 {
        let mut left = n;
        let same = |s: &Option<Stack>| s.as_ref().is_some_and(|(k, _)| k == key);
        let order: Vec<usize> = (0..self.out.len()).filter(|i| same(&self.out[*i])).chain((0..self.out.len()).filter(|i| self.out[*i].is_none())).collect();
        for i in order {
            if left <= 0 {
                break;
            }
            let held = self.out[i].as_ref().map_or(0, |(_, h)| *h);
            let add = left.min((limit - held).max(0));
            if add > 0 {
                self.out[i] = Some((key.clone(), held + add));
                left -= add;
            }
        }
        n - left
    }

    pub(crate) fn queue(&mut self, key: &AeKey, n: i64) {
        match self.send.iter_mut().find(|(k, _)| k == key) {
            Some((_, held)) => *held += n,
            None => self.send.push((key.clone(), n)),
        }
    }

    /// Whether the slots take the whole of `stacks`.
    fn holds(&self, stacks: &[Stack], limit_of: &dyn Fn(&AeKey) -> i64) -> bool {
        let mut trial = self.clone();
        stacks.iter().all(|(k, n)| trial.place(k, *n, limit_of(k)) == *n)
    }
}

/// Whether one more craft of `view` has somewhere to go: the send list empty with `me_export`, else the slots.
pub(crate) fn has_room(view: &PatternView, me_export: bool, bench: &Bench, limit_of: &dyn Fn(&AeKey) -> i64) -> bool {
    if me_export { bench.send.is_empty() } else { bench.holds(&view.outputs, limit_of) }
}

// ---- Crafting

/// `performCraft`: takes the inputs from the grid, makes up to `want` crafts and returns what was not used; the crafts made.
pub(crate) fn perform(view: &PatternView, job: &JobConfig, want: i64, grid: &mut dyn Grid, bench: &mut Bench, me_export: bool, limit_of: &dyn Fn(&AeKey) -> i64) -> i64 {
    if want <= 0 {
        return 0;
    }
    let Some(needs) = needs(view, &job.keep, grid) else { return 0 };
    let taken: Vec<i64> = needs.iter().map(|n| grid.extract(&n.key, if n.consumed { n.amount * want } else { n.amount }, true)).collect();
    let consumed = || needs.iter().zip(&taken).filter(|(n, _)| n.consumed && n.amount > 0);
    let done = consumed().map(|(n, got)| got / n.amount).min().map_or(want, |c| c.min(want));
    if done > 0 {
        for (key, n) in &view.outputs {
            let made = n * done;
            if me_export {
                bench.queue(key, made);
            } else {
                let put = bench.place(key, made, limit_of(key));
                if put < made {
                    bench.queue(key, made - put);
                }
            }
        }
        let inputs: Vec<&AeKey> = view.inputs.iter().flat_map(|i| i.possible.iter().map(|(k, _)| k)).collect();
        for need in needs.iter().filter(|n| n.consumed) {
            for left in need.leaves.iter().filter(|l| !inputs.contains(l)) {
                let n = need.amount * done / need.leaves.len().max(1) as i64;
                let put = bench.place(left, n, limit_of(left));
                if put < n {
                    bench.queue(left, n - put);
                }
            }
        }
    }
    for (need, got) in needs.iter().zip(taken) {
        let back = got - if need.consumed { need.amount * done } else { 0 };
        if back > 0 {
            let put = grid.insert(&need.key, back);
            if put < back {
                bench.queue(&need.key, back - put);
            }
        }
    }
    done
}

/// One tick's crafting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Work {
    /// Some enabled pattern could craft.
    pub(crate) busy: bool,
    /// The power was paid and the crafts made.
    pub(crate) crafted: bool,
}

/// `tickingRequest`'s craft step: pays `10 × speed` AE from the buffer, then the grid, and every enabled job crafts.
#[allow(clippy::too_many_arguments)]
pub(crate) fn work<N: Grid + power::Grid>(
    saved: &mut Saved,
    bench: &mut Bench,
    patterns: &[Option<PatternView>],
    cards: usize,
    buffer: &mut f64,
    mult: f64,
    net: &mut N,
    limit_of: &dyn Fn(&AeKey) -> i64,
) -> Work {
    for (i, view) in patterns.iter().enumerate().take(PATTERN_SLOTS) {
        saved.invalid[i] = view.as_ref().is_some_and(consumes_durability);
    }
    let runnable = |saved: &Saved, i: usize| patterns.get(i).and_then(Option::as_ref).filter(|_| saved.jobs[i].enabled && !saved.invalid[i]);
    let busy = (0..PATTERN_SLOTS).any(|i| {
        runnable(saved, i).is_some_and(|view| {
            let held = view.outputs.first().map_or(0, |(k, _)| bench.count(k));
            has_room(view, saved.me_export, bench, limit_of) && max_craftable(view, &saved.jobs[i], net, held) > 0
        })
    });
    if !busy {
        return Work::default();
    }
    let cost = power_cost(cards);
    let mut trial = *buffer;
    if power::draw(&mut trial, cost, mult, net, false) < cost {
        return Work { busy: true, crafted: false };
    }
    power::draw(buffer, cost, mult, net, true);
    let speed = speed_factor(cards);
    for i in 0..PATTERN_SLOTS {
        let Some(view) = runnable(saved, i) else { continue };
        let held = view.outputs.first().map_or(0, |(k, _)| bench.count(k));
        if !has_room(view, saved.me_export, bench, limit_of) {
            continue;
        }
        let crafts = max_craftable(view, &saved.jobs[i], net, held).min(speed);
        perform(view, &saved.jobs[i], crafts, net, bench, saved.me_export, limit_of);
    }
    Work { busy: true, crafted: true }
}

/// `pushOutResult` into the grid: the send list, and with `me_export` the output slots.
pub(crate) fn push_to_grid(bench: &mut Bench, me_export: bool, grid: &mut dyn Grid) -> bool {
    let mut moved = false;
    for (key, n) in &mut bench.send {
        let put = grid.insert(key, *n);
        *n -= put;
        moved |= put > 0;
    }
    bench.send.retain(|(_, n)| *n > 0);
    if me_export {
        for slot in &mut bench.out {
            let Some((key, n)) = slot else { continue };
            let put = grid.insert(key, *n);
            moved |= put > 0;
            *slot = (put < *n).then(|| (key.clone(), *n - put));
        }
    }
    moved
}

/// The world direction of `RELATIVE[side]` for a block at `facing` and `spin`.
pub(crate) fn world_side(facing: Direction, spin: u8, side: usize) -> Direction {
    let top = orient::top(facing, spin);
    let (f, u) = (facing.normal(), top.normal());
    let right = [f[1] * u[2] - f[2] * u[1], f[2] * u[0] - f[0] * u[2], f[0] * u[1] - f[1] * u[0]];
    let dir = |v: [i32; 3]| Direction::ALL.into_iter().find(|d| d.normal() == v).unwrap_or(facing);
    match side {
        0 => facing,
        1 => facing.opposite(),
        2 => top,
        3 => top.opposite(),
        4 => dir([-right[0], -right[1], -right[2]]),
        _ => dir(right),
    }
}

/// The world sides the output may leave by, in `RELATIVE` order.
pub(crate) fn output_sides(saved: &Saved, facing: Direction, spin: u8) -> Vec<Direction> {
    (0..RELATIVE.len()).filter(|i| saved.sides[*i]).map(|i| world_side(facing, spin, i)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::crafting::PatternInputView;
    use std::collections::HashMap;

    fn item(id: &str) -> AeKey {
        AeKey::item(id, "", 0, 0)
    }

    fn input(possible: &[(&str, i64)], multiplier: i64) -> PatternInputView {
        PatternInputView { possible: possible.iter().map(|(k, n)| (item(k), *n)).collect(), multiplier, remainders: Vec::new(), substitute: possible.len() > 1 }
    }

    /// Two planks make four sticks.
    fn sticks() -> PatternView {
        PatternView { definition: item("ae2:crafting_pattern"), crafting: true, inputs: vec![input(&[("p", 1)], 1), input(&[("p", 1)], 1)], outputs: vec![(item("stick"), 4)] }
    }

    #[derive(Default)]
    struct Net {
        items: HashMap<AeKey, i64>,
        ae: f64,
        full: bool,
    }

    impl Net {
        fn with(items: &[(&str, i64)]) -> Self {
            Self { items: items.iter().map(|(k, n)| (item(k), *n)).collect(), ae: 100_000.0, full: false }
        }

        fn has(&self, k: &str) -> i64 {
            self.items.get(&item(k)).copied().unwrap_or(0)
        }
    }

    impl Grid for Net {
        fn extract(&mut self, key: &AeKey, amount: i64, modulate: bool) -> i64 {
            let held = self.items.entry(key.clone()).or_insert(0);
            let got = amount.min(*held).max(0);
            if modulate {
                *held -= got;
            }
            got
        }

        fn insert(&mut self, key: &AeKey, amount: i64) -> i64 {
            if self.full {
                return 0;
            }
            *self.items.entry(key.clone()).or_insert(0) += amount;
            amount
        }

        fn stored(&mut self, key: &AeKey) -> i64 {
            self.items.get(key).copied().unwrap_or(0)
        }
    }

    impl power::Grid for Net {
        fn extract(&mut self, ae: f64, modulate: bool) -> f64 {
            let got = ae.min(self.ae);
            if modulate {
                self.ae -= got;
            }
            got
        }
    }

    fn limit(_: &AeKey) -> i64 {
        64
    }

    fn job() -> JobConfig {
        JobConfig { enabled: true, keep: Vec::new(), limit: 0 }
    }

    #[test]
    fn the_spec_numbers() {
        assert_eq!([0, 1, 2, 3, 4, 9].map(speed_factor), [1, 8, 16, 32, 64, 64]);
        assert_eq!([0, 1, 4].map(power_cost), [10.0, 80.0, 640.0]);
        assert_eq!((crate::addons::advanced_ae::crafter::wire::BUFFER_AE, MAX_CRAFT), (8000.0, 1024));
        assert_eq!((PATTERNS.len(), OUTPUTS.len(), UPGRADES.len(), SLOTS), (9, 18, 5, 32));
    }

    #[test]
    fn required_total_is_the_amount_times_the_multiplier() {
        assert_eq!(required_total(&input(&[("p", 3)], 2), 0), 6);
        assert_eq!(required_total(&input(&[("p", 3)], 0), 0), 3);
        assert_eq!(required_total(&input(&[("p", 3)], 1), 5), 0);
    }

    #[test]
    fn a_tool_that_comes_back_or_reappears_is_not_consumed() {
        let mut hammer = input(&[("hammer", 1)], 1);
        assert!(is_consumed(&hammer, 0, &[]));
        hammer.remainders.push((item("hammer"), item("hammer")));
        assert!(!is_consumed(&hammer, 0, &[]));
        let mut milk = input(&[("milk", 1)], 1);
        milk.remainders.push((item("milk"), item("bucket")));
        assert!(is_consumed(&milk, 0, &[(item("cake"), 1)]));
        assert!(!is_consumed(&input(&[("jar", 1)], 1), 0, &[(item("jar"), 1), (item("jam"), 1)]));
    }

    #[test]
    fn damaging_a_tool_makes_the_pattern_invalid() {
        let mut view = sticks();
        assert!(!consumes_durability(&view));
        view.inputs[0].remainders.push((item("axe"), AeKey::item("axe", "damaged", 1, 100)));
        assert!(consumes_durability(&view));
    }

    #[test]
    fn max_craftable_counts_what_the_grid_holds() {
        let mut net = Net::with(&[("p", 101)]);
        assert_eq!(max_craftable(&sticks(), &job(), &mut net, 0), 50);
        assert_eq!(max_craftable(&sticks(), &job(), &mut Net::with(&[("p", 1)]), 0), 0);
        assert_eq!(max_craftable(&sticks(), &job(), &mut Net::with(&[("p", 100_000)]), 0), 1024);
    }

    #[test]
    fn keep_leaves_that_many_in_the_network() {
        let mut j = job();
        j.keep = vec![32, 32];
        assert_eq!(max_craftable(&sticks(), &j, &mut Net::with(&[("p", 100)]), 0), 34);
        assert_eq!(max_craftable(&sticks(), &j, &mut Net::with(&[("p", 33)]), 0), 0);
    }

    #[test]
    fn the_output_limit_counts_the_grid_and_the_slots() {
        let mut j = job();
        j.limit = 100;
        let mut net = Net::with(&[("p", 1000), ("stick", 40)]);
        assert_eq!(max_craftable(&sticks(), &j, &mut net, 8), 13);
        assert_eq!(max_craftable(&sticks(), &j, &mut Net::with(&[("p", 1000), ("stick", 96)]), 4), 0);
    }

    #[test]
    fn over_the_limit_upstream_returns_what_the_grid_holds() {
        let mut j = job();
        j.limit = 100;
        assert_eq!(max_craftable(&sticks(), &j, &mut Net::with(&[("p", 1000), ("stick", 150)]), 0), 37);
    }

    #[test]
    fn a_substitute_stands_in_when_the_first_key_is_missing() {
        let view = PatternView { definition: item("ae2:crafting_pattern"), crafting: true, inputs: vec![input(&[("oak", 1), ("birch", 1)], 1)], outputs: vec![(item("plank"), 4)] };
        assert_eq!(max_craftable(&view, &job(), &mut Net::with(&[("birch", 5)]), 0), 5);
        let mut net = Net::with(&[("oak", 2), ("birch", 5)]);
        assert_eq!(perform(&view, &job(), 2, &mut net, &mut Bench::new(vec![None; 18], Vec::new()), true, &limit), 2);
        assert_eq!((net.has("oak"), net.has("birch")), (0, 5));
    }

    #[test]
    fn perform_takes_inputs_and_queues_the_outputs_with_me_export() {
        let mut net = Net::with(&[("p", 20)]);
        let mut bench = Bench::new(vec![None; 18], Vec::new());
        assert_eq!(perform(&sticks(), &job(), 5, &mut net, &mut bench, true, &limit), 5);
        assert_eq!(net.has("p"), 10);
        assert_eq!(bench.send, vec![(item("stick"), 20)]);
        assert_eq!(bench.count(&item("stick")), 0);
    }

    #[test]
    fn perform_without_me_export_fills_the_slots_and_spills_into_the_send_list() {
        let mut net = Net::with(&[("p", 1000)]);
        let mut bench = Bench::new(vec![None; 2], Vec::new());
        assert_eq!(perform(&sticks(), &job(), 40, &mut net, &mut bench, false, &limit), 40);
        assert_eq!(bench.out, vec![Some((item("stick"), 64)), Some((item("stick"), 64))]);
        assert_eq!(bench.send, vec![(item("stick"), 32)]);
        assert_eq!(net.has("p"), 920);
    }

    #[test]
    fn a_short_extraction_crafts_fewer_and_returns_the_rest() {
        struct Stingy(Net);
        impl Grid for Stingy {
            fn extract(&mut self, key: &AeKey, amount: i64, modulate: bool) -> i64 {
                Grid::extract(&mut self.0, key, amount.min(7), modulate)
            }
            fn insert(&mut self, key: &AeKey, amount: i64) -> i64 {
                self.0.insert(key, amount)
            }
            fn stored(&mut self, key: &AeKey) -> i64 {
                self.0.stored(key)
            }
        }
        let mut net = Stingy(Net::with(&[("p", 100)]));
        let mut bench = Bench::new(vec![None; 18], Vec::new());
        assert_eq!(perform(&sticks(), &job(), 10, &mut net, &mut bench, true, &limit), 3);
        assert_eq!(net.0.has("p"), 94);
        assert_eq!(bench.send, vec![(item("stick"), 12)]);
    }

    #[test]
    fn a_tool_is_taken_once_and_given_back() {
        let mut hammer = input(&[("hammer", 1)], 1);
        hammer.remainders.push((item("hammer"), item("hammer")));
        let view = PatternView { definition: item("ae2:crafting_pattern"), crafting: true, inputs: vec![hammer, input(&[("ingot", 1)], 1)], outputs: vec![(item("plate"), 1)] };
        let mut net = Net::with(&[("hammer", 1), ("ingot", 10)]);
        assert_eq!(max_craftable(&view, &job(), &mut net, 0), 10);
        let mut bench = Bench::new(vec![None; 18], Vec::new());
        assert_eq!(perform(&view, &job(), 8, &mut net, &mut bench, true, &limit), 8);
        assert_eq!((net.has("hammer"), net.has("ingot")), (1, 2));
        assert_eq!(bench.send, vec![(item("plate"), 8)]);
        assert_eq!(max_craftable(&view, &job(), &mut Net::with(&[("ingot", 10)]), 0), 0);
    }

    #[test]
    fn a_milk_bucket_leaves_its_bucket_in_the_slots() {
        let mut milk = input(&[("milk", 1)], 1);
        milk.remainders.push((item("milk"), item("bucket")));
        let view = PatternView { definition: item("ae2:crafting_pattern"), crafting: true, inputs: vec![milk, input(&[("egg", 1)], 1)], outputs: vec![(item("cake"), 1)] };
        let mut net = Net::with(&[("milk", 3), ("egg", 3)]);
        let mut bench = Bench::new(vec![None; 18], Vec::new());
        assert_eq!(perform(&view, &job(), 3, &mut net, &mut bench, true, &limit), 3);
        assert_eq!(bench.out[0], Some((item("bucket"), 3)));
        assert_eq!(bench.send, vec![(item("cake"), 3)]);
    }

    #[test]
    fn what_the_grid_refuses_stays_in_the_send_list() {
        let mut net = Net::with(&[("p", 20)]);
        net.full = true;
        let mut bench = Bench::new(vec![None; 18], Vec::new());
        perform(&sticks(), &job(), 1, &mut net, &mut bench, true, &limit);
        assert!(!push_to_grid(&mut bench, true, &mut net));
        assert_eq!(bench.send, vec![(item("stick"), 4)]);
        net.full = false;
        assert!(push_to_grid(&mut bench, true, &mut net));
        assert_eq!((bench.send.len(), net.has("stick")), (0, 4));
    }

    #[test]
    fn push_to_grid_empties_the_slots_only_with_me_export() {
        let slots = || Bench::new(vec![Some((item("stick"), 5)), None], Vec::new());
        let mut net = Net::default();
        let mut kept = slots();
        assert!(!push_to_grid(&mut kept, false, &mut net));
        assert_eq!(kept, slots());
        let mut sent = slots();
        assert!(push_to_grid(&mut sent, true, &mut net));
        assert_eq!((sent.out, net.has("stick")), (vec![None, None], 5));
    }

    fn saved_with(jobs: &[usize]) -> Saved {
        let mut saved = Saved::default();
        for i in jobs {
            saved.jobs[*i].enabled = true;
        }
        saved
    }

    #[test]
    fn work_crafts_the_speed_factor_and_pays_ten_ae_per_craft_step() {
        let patterns = vec![Some(sticks()), None, None, None, None, None, None, None, None];
        for (cards, crafts) in [(0, 1), (1, 8), (4, 64)] {
            let mut net = Net::with(&[("p", 1000)]);
            let (mut saved, mut buffer) = (saved_with(&[0]), 0.0);
            let mut bench = Bench::new(vec![None; 18], Vec::new());
            let done = work(&mut saved, &mut bench, &patterns, cards, &mut buffer, 1.0, &mut net, &limit);
            assert_eq!(done, Work { busy: true, crafted: true });
            assert_eq!(net.has("p"), 1000 - 2 * crafts, "{cards} cards");
            assert_eq!(net.ae, 100_000.0 - 10.0 * crafts as f64);
        }
    }

    #[test]
    fn the_buffer_pays_before_the_grid() {
        let patterns = vec![Some(sticks()), None, None, None, None, None, None, None, None];
        let mut net = Net::with(&[("p", 10)]);
        let (mut saved, mut buffer) = (saved_with(&[0]), 8000.0);
        let mut bench = Bench::new(vec![None; 18], Vec::new());
        work(&mut saved, &mut bench, &patterns, 0, &mut buffer, 2.0, &mut net, &limit);
        assert_eq!((buffer, net.ae), (7980.0, 100_000.0));
    }

    #[test]
    fn work_idles_for_a_disabled_pattern_and_without_power() {
        let patterns = vec![Some(sticks()), None, None, None, None, None, None, None, None];
        let mut net = Net::with(&[("p", 1000)]);
        let mut bench = Bench::new(vec![None; 18], Vec::new());
        assert_eq!(work(&mut saved_with(&[]), &mut bench, &patterns, 0, &mut 0.0, 1.0, &mut net, &limit), Work::default());
        net.ae = 5.0;
        let unpaid = work(&mut saved_with(&[0]), &mut bench, &patterns, 0, &mut 0.0, 1.0, &mut net, &limit);
        assert_eq!(unpaid, Work { busy: true, crafted: false });
        assert_eq!(net.has("p"), 1000);
    }

    #[test]
    fn a_full_send_list_stops_me_export_crafting() {
        let patterns = vec![Some(sticks()), None, None, None, None, None, None, None, None];
        let mut net = Net::with(&[("p", 1000)]);
        let mut bench = Bench::new(vec![None; 18], vec![(item("stick"), 1)]);
        assert_eq!(work(&mut saved_with(&[0]), &mut bench, &patterns, 0, &mut 0.0, 1.0, &mut net, &limit), Work::default());
    }

    #[test]
    fn work_marks_a_tool_damaging_pattern_invalid_and_skips_it() {
        let mut view = sticks();
        view.inputs[0].remainders.push((item("p"), AeKey::item("p", "damaged", 1, 100)));
        let patterns = vec![Some(view), None, None, None, None, None, None, None, None];
        let mut saved = saved_with(&[0]);
        let done = work(&mut saved, &mut Bench::new(vec![None; 18], Vec::new()), &patterns, 0, &mut 0.0, 1.0, &mut Net::with(&[("p", 9)]), &limit);
        assert_eq!((done, saved.invalid[0]), (Work::default(), true));
    }

    #[test]
    fn saved_state_round_trips() {
        let mut saved = Saved::default();
        saved.jobs[2] = JobConfig { enabled: true, keep: vec![32, 0], limit: 100 };
        saved.invalid[4] = true;
        saved.send = vec![(item("stick"), 12)];
        saved.sides = [true, false, false, true, false, true];
        saved.me_export = false;
        saved.show = false;
        saved.redstone = Redstone::High;
        saved.sigs[2] = "sig".to_owned();
        let mut nbt = Compound::new();
        saved.write(&mut nbt);
        assert_eq!(Saved::from_nbt(&nbt), saved);
        assert_eq!(Saved::from_nbt(&Compound::new()), Saved::default());
    }

    #[test]
    fn a_pattern_that_changed_forgets_its_job() {
        let mut saved = saved_with(&[0, 1]);
        saved.jobs[0].limit = 5;
        saved.sigs[0] = "a".to_owned();
        saved.sigs[1] = "b".to_owned();
        let mut now = vec![String::new(); PATTERN_SLOTS];
        now[0] = "a".to_owned();
        assert!(saved.sync_patterns(&now));
        assert_eq!((saved.jobs[0].limit, saved.jobs[1].enabled, saved.sigs[1].as_str()), (5, false, ""));
        assert!(!saved.sync_patterns(&now));
    }

    #[test]
    fn the_menu_data_packs_masks_flags_and_cards() {
        let mut saved = saved_with(&[0, 8]);
        saved.invalid[1] = true;
        saved.sides[2] = true;
        saved.redstone = Redstone::Low;
        assert_eq!(saved.data(3, true), [0b1_0000_0001, 0b10, 0b111, 1, 0b100, 3]);
        saved.me_export = false;
        assert_eq!(saved.data(9, false)[D_FLAGS], 0b010);
        assert_eq!(saved.data(9, false)[D_SPEED], 4);
    }

    #[test]
    fn redstone_modes_count_only_with_a_card() {
        for powered in [false, true] {
            assert!(Redstone::Low.allows(false, powered) && Redstone::High.allows(false, powered));
            assert!(Redstone::Ignore.allows(true, powered));
        }
        assert!(Redstone::Low.allows(true, false) && !Redstone::Low.allows(true, true));
        assert!(Redstone::High.allows(true, true) && !Redstone::High.allows(true, false));
        assert_eq!([Redstone::Ignore, Redstone::Low, Redstone::High].map(Redstone::next), [Redstone::Low, Redstone::High, Redstone::Ignore]);
    }

    #[test]
    fn world_sides_follow_facing_and_spin() {
        use Direction::{Down, East, North, South, Up, West};
        let sides = |facing, spin| [0, 1, 2, 3, 4, 5].map(|i| world_side(facing, spin, i));
        assert_eq!(sides(North, 0), [North, South, Up, Down, West, East]);
        assert_eq!(sides(South, 0), [South, North, Up, Down, East, West]);
        assert_eq!(sides(East, 0), [East, West, Up, Down, North, South]);
        assert_eq!(sides(West, 0), [West, East, Up, Down, South, North]);
        for facing in Direction::ALL {
            for spin in 0..4 {
                let mut all = sides(facing, spin).to_vec();
                all.sort_by_key(|d| d.normal());
                all.dedup();
                assert_eq!(all.len(), 6, "{facing:?} {spin}");
            }
        }
    }

    #[test]
    fn output_sides_are_the_allowed_ones_in_order() {
        let mut saved = Saved::default();
        saved.sides = [true, false, true, false, false, true];
        assert_eq!(output_sides(&saved, Direction::North, 0), [Direction::North, Direction::Up, Direction::East]);
    }
}
