//! The annihilation plane (AnnihilationPlanePart): items lying in front of it go into the network, and the block in
//! front is broken into it (a fluid source picked up as a bucket's worth), only when the network has room for all of
//! it. Its enchantments (Fortune, Silk Touch, Efficiency, Unbreaking...) are kept from its item and used as Java does,
//! on a diamond pickaxe it breaks with (`createBreakingTool`), and in the power it takes. Upstream's `annihilate`
//! (`../ae2-horizon/mixins/ae2/me.rs`) on the fork's `destroy_block` / `block_drops` with a tool and `entities_in`.

use crate::core::{Actionable, KeyCounter};
use crate::grid::MeStorage;
use crate::storage::Scope;
use crate::util::*;
use mod_api::*;

/// Where a plane keeps its item's components (its enchantments).
const ENCH: &str = "hz_item_components";

/// A plane's item components from its nbt: the port's own copy (a hosted part, or a block placed before Sunrise kept
/// them), else the block entity's `components`, which Sunrise fills from the placed item (BlockItem's
/// applyComponentsFromItemStack), as Java keeps them on the block entity.
fn plane_components(nbt: &Compound) -> Option<&Compound> {
    for key in [ENCH, "components"] {
        if let Some(Tag::Compound(c)) = nbt.get(&java(key)) {
            return Some(c);
        }
    }
    None
}

/// Where a plane keeps the UUID of the player who placed it (its grid node's owning player), as two longs.
const OWNER: &str = "hz_owner";

/// A plane placed by a player: its owner (IGridConnectedBlockEntity.setOwner) and, for an annihilation plane, its
/// item's components onto its block entity (a hosted part's are written by `bus::place`).
pub(crate) fn placed(host: &mut dyn ServerHost, event: &EntityPlaceEvent) {
    let Some(placer) = event.placer else { return };
    let Some(level) = here(&*host) else { return };
    let pos = [event.pos.x, event.pos.y, event.pos.z];
    let block = crate::net::block_id(&*host, level, pos);
    // The spatial IO port keeps its placer too: the plots it fills name it as their owner (SpatialStoragePlot.owner).
    let base = crate::api::hosts::base_of(&block);
    if base != "ae2:annihilation_plane" && base != "ae2:formation_plane" && base != "ae2:spatial_io_port" {
        return;
    }
    let owner = placer.uuid(host);
    let living = LivingRef::new(placer);
    let held = [Hand::Main, Hand::Off].into_iter().filter_map(|h| living.hand_item_owned(&*host, h)).find(|s| crate::cells::sid(s) == block);
    let components = if block == "ae2:annihilation_plane" { held.as_ref().and_then(|s| components_of(&*host, s)) } else { None };
    let Some(be) = host.block_entity(level, pos) else { return };
    let mut nbt = be.data(&*host).unwrap_or_default();
    if let Some(c) = components {
        nbt.insert(java(ENCH), Tag::Compound(c));
    }
    if let Some(u) = owner {
        set_owner(&mut nbt, u);
    }
    let _ = be.replace_data(host, nbt);
}

/// Notes `uuid` as the plane's owner in its nbt.
pub(crate) fn set_owner(nbt: &mut Compound, uuid: u128) {
    nbt.insert(java(OWNER), Tag::LongArray(vec![(uuid >> 64) as i64, uuid as i64]));
}

/// The owner noted in a block's nbt, if any.
pub(crate) fn owner_in(nbt: &Compound) -> Option<u128> {
    match nbt.get(&java(OWNER)) {
        Some(Tag::LongArray(v)) if v.len() == 2 => Some((u128::from(v[0] as u64) << 64) | u128::from(v[1] as u64)),
        _ => None,
    }
}

/// The UUID the plane's fake player acts as (GridNode.getOwningPlayerProfileId): its owner's, else AE2's
/// `FakePlayer.DEFAULT_UUID` (Platform.getFakePlayer with null), for a plane placed with no player.
fn owner_of(nbt: Option<&Compound>) -> u128 {
    match nbt.and_then(|n| n.get(&java(OWNER))) {
        Some(Tag::LongArray(v)) if v.len() == 2 => (u128::from(v[0] as u64) << 64) | u128::from(v[1] as u64),
        _ => FAKE_UUID,
    }
}

/// A plane's item's component patch (`minecraft:enchantments` among them).
pub(crate) fn components_of(host: &dyn Host, stack: &ItemStack) -> Option<Compound> {
    match stack.to_nbt(host)?.get(&java("components")) {
        Some(Tag::Compound(c)) if !c.is_empty() => Some(c.clone()),
        _ => None,
    }
}

/// AnnihilationPlanePart.exportSettings(DISMANTLE_ITEM) with AEBasePart's: a plane's item, dismantled or broken,
/// keeps the enchantments it was placed with (EnchantmentUtil.setEnchantments) and its custom name (CustomNameUtil),
/// from `nbt`, its block entity's or its hosted part's.
pub(crate) fn keep_components(stack: &mut ItemStack, nbt: &Compound) {
    let Some(c) = plane_components(nbt) else { return };
    let mut patch = Compound::new();
    for k in ["minecraft:enchantments", "minecraft:custom_name"] {
        if let Some(v) = c.get(&java(k)) {
            patch.insert(java(k), v.clone());
        }
    }
    if !patch.is_empty() {
        let _ = stack.set_components(patch);
    }
}

/// The block form's item components by level and position, for its drops (the drops hook is told no block entity
/// data while the entity is still in place): noted at each tick.
static PLACED_WITH: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<(&'static str, Pos), Compound>>> = std::sync::LazyLock::new(Default::default);

fn note_placed_with(dim: &'static str, pos: Pos, nbt: &Compound) {
    let mut m = PLACED_WITH.lock().unwrap_or_else(|e| e.into_inner());
    match plane_components(nbt) {
        Some(c) => {
            let mut only = Compound::new();
            only.insert(java(ENCH), Tag::Compound(c.clone()));
            m.insert((dim, pos), only);
        }
        None => {
            m.remove(&(dim, pos));
        }
    }
}

/// A broken annihilation plane block (by a player, a blast, anything): its item with its enchantments and name.
pub(crate) fn block_drops(dim: &'static str, pos: Pos, block: &str, data: Option<&Compound>, drops: &mut PreparedBlockDrops<'_>) {
    if block != "ae2:annihilation_plane" {
        return;
    }
    let taken = PLACED_WITH.lock().unwrap_or_else(|e| e.into_inner()).remove(&(dim, pos));
    let Some(nbt) = data.cloned().or(taken) else { return };
    for i in 0..drops.len() {
        let Some(mut d) = drops.get_mut(i) else { continue };
        if !d.stack().is_some_and(|s| crate::cells::key_id(s.item()) == block && s.count() == 1) {
            continue;
        }
        if let Some(mut stack) = d.stack().and_then(|s| s.project()) {
            keep_components(&mut stack, &nbt);
            let _ = d.set_stack(stack);
        }
        break;
    }
}

/// The diamond pickaxe a plane breaks with, enchanted as the plane.
fn breaking_tool(host: &dyn Host, fields: &Fields) -> Option<ItemStack> {
    let mut nbt = Compound::new();
    nbt.insert(java("id"), Tag::String(java("minecraft:diamond_pickaxe")));
    nbt.insert(java("count"), Tag::Int(1));
    if let Some(c) = plane_components(&fields.nbt) {
        if let Some(e) = c.get(&java("minecraft:enchantments")) {
            let mut only = Compound::new();
            only.insert(java("minecraft:enchantments"), e.clone());
            nbt.insert(java("components"), Tag::Compound(only));
        }
    }
    ItemStack::from_nbt(host, &nbt)
}

/// The plane's enchantments: (id, level).
fn enchantments(fields: &Fields) -> Vec<(String, i32)> {
    enchantments_of(&fields.nbt)
}

/// polish: the same from a plane's (or hosted plane part's) nbt, for Jade.
pub(crate) fn enchantments_of(nbt: &Compound) -> Vec<(String, i32)> {
    let Some(c) = plane_components(nbt) else { return Vec::new() };
    let Some(Tag::Compound(e)) = c.get(&java("minecraft:enchantments")) else { return Vec::new() };
    // Either `{levels: {id: n}}` or `{id: n}`.
    let map = match e.get(&java("levels")) {
        Some(Tag::Compound(l)) => l,
        _ => e,
    };
    map.iter()
        .filter_map(|(k, v)| {
            let n = match v {
                Tag::Int(n) => *n,
                Tag::Byte(n) => i32::from(*n),
                Tag::Short(n) => i32::from(*n),
                _ => return None,
            };
            Some((k.to_string_lossy(), n))
        })
        .collect()
}

/// What FluidPickupStrategy.tryPickup answers.
enum Pickup {
    PickedUp,
    CantStore,
    CantPickup,
}

/// FluidPickupStrategy.tryPickup: `BucketPickup.pickupBlock` at `t` (`level_pickup_fluid`), kept only when the network
/// takes a block's worth of what came out (`AEFluidKey.AMOUNT_BLOCK`); a fluid in
/// `ae2:blacklisted/annihilation_plane` is left. The pickup sound and game event follow the pickup.
fn pickup_fluid(host: &mut dyn ServerHost, level: LevelRef, t: Pos, scope: Scope) -> Pickup {
    let blacklisted = |host: &mut dyn ServerHost, stack: &FluidStack| {
        let tags = host.tags();
        match (stack.key(), Identifier::parse("ae2:blacklisted/annihilation_plane").ok().and_then(|id| tags.key(&id))) {
            (Some(k), Some(tag)) => tags.fluid_in_tag(k, tag.typed::<FluidKey>()) == Some(true),
            _ => false,
        }
    };
    let picked = host.transaction(|host, tx| {
        let Ok(Some(stack)) = level.pickup_fluid(host, t, None, tx) else { return Err(Pickup::CantPickup) };
        if blacklisted(host, &stack) {
            return Err(Pickup::CantPickup);
        }
        let Some(id) = stack.key().and_then(|k| k.id(&*host).map(str::to_owned)) else { return Err(Pickup::CantPickup) };
        let key = crate::core::AeKey::fluid(&id, "");
        let n = i64::from(stack.amount);
        if crate::storage::simulate(host, scope, None, &key, n, true) < n {
            return Err(Pickup::CantStore);
        }
        Ok((key, n))
    });
    match picked {
        Ok((key, n)) => {
            // Picked up already: what the network answers as not stored (a formation plane on it that refunds) waits
            // in the give-back queue at this plane, never lost.
            let stored = crate::storage::insert(host, scope, None, &key, n).clamp(0, n);
            let (Scope::Grid(at) | Scope::Chest(at)) = scope;
            hold(host.dimension(), at, key, n - stored);
            Pickup::PickedUp
        }
        Err(TransactionError::Aborted(p)) => p,
        Err(_) => Pickup::CantPickup,
    }
}

/// Blocks a plane never breaks (unbreakable ones, and `ae2:blacklisted/annihilation_plane`).
fn unbreakable(host: &dyn Host, block: &str) -> bool {
    if matches!(
        block,
        "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air" | "minecraft:bedrock" | "minecraft:barrier" | "minecraft:end_portal" | "minecraft:end_portal_frame"
            | "minecraft:end_gateway" | "minecraft:nether_portal" | "minecraft:command_block" | "minecraft:chain_command_block" | "minecraft:repeating_command_block"
            | "minecraft:structure_block" | "minecraft:structure_void" | "minecraft:jigsaw" | "minecraft:light" | "minecraft:reinforced_deepslate" | "minecraft:moving_piston"
            | "minecraft:fire" | "minecraft:soul_fire"
    ) {
        return true;
    }
    // (`ae2:blacklisted/annihilation_plane` is empty in AE2; the fork's Host has no block tag test by name.)
    let _ = host;
    false
}

/// The rate (ticks between runs) and due tick of each active formation plane.
type PlaneRates = std::collections::HashMap<(&'static str, Pos), (u64, u64)>;
static PLANE_RATES: std::sync::LazyLock<std::sync::Mutex<PlaneRates>> = std::sync::LazyLock::new(Default::default);

pub(crate) fn forget_all() {
    PLANE_RATES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// An active formation plane's tick: its rate runs 5 to 60 ticks as an export bus's (2 faster after a run that placed
/// something, 1 slower otherwise, the slowest while inactive). The ticks to wait before its next call, None when it
/// has no work (inactive).
#[allow(dead_code)] // Called by parts::tick once the bus lane lands.
pub(crate) fn active_plane_tick(host: &mut dyn ServerHost, pos: Pos, block: &str, fields: &mut Fields, active: bool) -> Option<u32> {
    let (fastest, slowest) = (5u64, 60u64);
    let dim = host.dimension();
    let now = crate::net::with_net(dim, |n| n.tick);
    if !active {
        PLANE_RATES.lock().unwrap_or_else(|e| e.into_inner()).insert((dim, pos), (slowest, now + slowest));
        return None;
    }
    let (rate, due) = *PLANE_RATES.lock().unwrap_or_else(|e| e.into_inner()).entry((dim, pos)).or_insert(((fastest + slowest) / 2, now));
    if now < due {
        return Some((due - now - 1) as u32);
    }
    let slower = (rate + 1).min(slowest);
    let placed = place_from_network(host, pos, block, fields);
    let next = if placed { rate.saturating_sub(2).max(fastest) } else { slower };
    PLANE_RATES.lock().unwrap_or_else(|e| e.into_inner()).insert((dim, pos), (next, now + next));
    Some((next - 1) as u32)
}

/// What an active plane takes from the network for `key`: one unit in place mode, else a run's operations at its speed.
fn run_amount(key: &crate::core::AeKey, drop_items: bool, speed: usize) -> i64 {
    if drop_items { [1i64, 8, 32, 64, 96][speed.min(4)] * key.key_type().amount_per_operation().max(1) } else { key.key_type().amount_per_unit().max(1) }
}

/// One run of an active plane: the first of its logic's steps the network can give and the block in front takes.
fn place_from_network(host: &mut dyn ServerHost, pos: Pos, block: &str, fields: &Fields) -> bool {
    let Some(logic) = crate::api::hosts::bus_logic(block) else { return false };
    let Some(level) = here(&*host) else { return false };
    let dim = host.dimension();
    let Some(mut f) = formation_at(&*host, level, dim, pos) else { return false };
    // Place Block on: only into air, as `Formation::open`.
    if !f.drop_items && !f.open {
        return false;
    }
    let scope = Scope::Grid(pos);
    let net = if logic.wants_network() { crate::storage::contents(host, scope, None) } else { Vec::new() };
    let view = crate::api::hosts::part_view(block, fields);
    let Some(steps) = logic.export_steps(&*host, &view, &net) else { return false };
    let speed = view.cards("ae2:speed_card").min(4);
    for step in steps {
        let crate::api::hosts::ExportStep::Key(key) = step else { continue };
        let got = crate::storage::extract(host, scope, None, &key, run_amount(&key, f.drop_items, speed));
        if got <= 0 {
            continue;
        }
        let taken = f.insert(&key, got, Actionable::Modulate);
        if got > taken {
            crate::storage::insert(host, scope, None, &key, got - taken);
        }
        if taken > 0 {
            close_formation(host, f);
            return true;
        }
    }
    false
}

/// AnnihilationPlanePart's tick: TickRates.AnnihilationPlane (2 to 120 ticks: back to 2 after work, slower without).
pub(crate) fn annihilation_tick(host: &mut dyn ServerHost, pos: Pos, fields: &mut Fields) {
    let dim = host.dimension();
    if !is_hosted(pos) {
        note_placed_with(dim, pos, &fields.nbt);
    }
    if !crate::net::device_state(dim, pos).2 {
        return;
    }
    let wait = match fields.nbt.get(&java("hz_wait")) {
        Some(Tag::Int(n)) => *n,
        _ => 0,
    };
    if wait > 0 {
        fields.nbt.insert(java("hz_wait"), Tag::Int(wait - 1));
        return;
    }
    let (fastest, slowest) = crate::config::config().tick_rate("AnnihilationPlane");
    let rate = match fields.nbt.get(&java("hz_rate")) {
        Some(Tag::Int(n)) => *n,
        _ => fastest,
    };
    let worked = annihilate(host, pos, fields);
    let next = if worked { fastest } else { (rate + 1).min(slowest) };
    fields.nbt.insert(java("hz_rate"), Tag::Int(next));
    fields.nbt.insert(java("hz_wait"), Tag::Int(next - 1));
}

fn annihilate(host: &mut dyn ServerHost, pos: Pos, fields: &Fields) -> bool {
    let Some(level) = here(&*host) else { return false };
    let f = facing_dir(crate::bus::prop(&*host, level, pos, "facing").as_deref());
    let t = add(real(pos), f);
    let scope = Scope::Grid(pos);
    let mut worked = false;
    // Items lying in its block space (onEntityCollision): as much of each as fits.
    let lo = [f64::from(t[0]), f64::from(t[1]), f64::from(t[2])];
    for e in level.entities_in_owned(&*host, lo, [lo[0] + 1.0, lo[1] + 1.0, lo[2] + 1.0]).unwrap_or_default() {
        if !e.kind(&*host).is_some_and(crate::util::is_item_entity) {
            continue;
        }
        let ie = ItemEntityRef::new(e);
        let Some(stack) = ie.stack_owned(&*host) else { continue };
        let key = crate::cells::key_of(&*host, &stack);
        let stored = crate::storage::insert(host, scope, None, &key, i64::from(stack.count()));
        if stored > 0 {
            worked = true;
            match crate::cells::with_count(&stack, stack.count() - stored as u32) {
                Some(left) => {
                    let _ = ie.set_stack(host, Some(left));
                }
                None => {
                    let _ = e.discard(host);
                }
            }
        }
    }
    let name = crate::net::block_id(&*host, level, t);
    // FluidPickupStrategy.tryPickup: a fluid source (a waterlogged block's water, a bubble column's, a mod's) taken
    // as a bucket takes it, when the network has room for a block's worth; with no room, nothing is broken either.
    match pickup_fluid(host, level, t, scope) {
        Pickup::PickedUp => return true,
        Pickup::CantStore => return worked,
        Pickup::CantPickup => {}
    }
    if unbreakable(&*host, &name) || crate::bus::is_cell_block(&name) && is_hosted(pos) && real(pos) == t {
        return worked;
    }
    let tool = breaking_tool(&*host, fields);
    // ItemPickupStrategy.obtainBlockDrops: rolled with the owner's fake player as the breaker; everything it would
    // drop must fit, else nothing is broken.
    let breaker = fake_for(host, level, owner_of(Some(&fields.nbt))).map(|p| p.entity());
    let Ok(Some(drops)) = level.block_drops(host, t, tool.as_ref(), breaker) else { return worked };
    let keys: Vec<(crate::core::AeKey, i64)> = drops.iter().map(|d| (crate::cells::key_of(&*host, d), i64::from(d.count()))).collect();
    if keys.iter().any(|(k, n)| crate::storage::simulate(host, scope, None, k, *n, true) < *n) {
        return worked;
    }
    // calculateEnergyUsage: 1 + the block's hardness + the items, times 8 a level of the other enchantments and
    // 0.85 a level of Efficiency; Unbreaking makes it free but one time in (level + 1).
    let enchants = enchantments(fields);
    let lvl = |id: &str| enchants.iter().find(|(e, _)| e == id).map_or(0, |(_, l)| *l);
    let hardness = level.block_state(&*host, t).and_then(|st| host.block_states().destroy_speed(st)).unwrap_or(0.0).max(0.0);
    let dropped: i64 = keys.iter().map(|(_, n)| *n).sum();
    let mut power = 1.0 + f64::from(hardness) + dropped as f64;
    let mut use_power = true;
    if !enchants.is_empty() {
        let efficiency = lvl("minecraft:efficiency");
        let unbreaking = lvl("minecraft:unbreaking");
        if unbreaking > 0 {
            use_power = (crate::world::rand() * f64::from(unbreaking + 1)) < 1.0;
        }
        let others: i32 = enchants.iter().map(|(_, l)| *l).sum::<i32>() - efficiency - unbreaking;
        power *= f64::from(if others > 0 { 8 * others } else { 1 }) * 0.85f64.powi(efficiency);
    }
    let dim = host.dimension();
    if use_power {
        let stored = crate::net::grid_power(dim, pos).map_or(0.0, |(e, _)| e);
        if stored < power {
            return worked;
        }
        crate::net::extract_power(dim, pos, power);
    }
    // Broken with the tool, its drops (rolled with that tool) into the network, the rest at the block.
    if !matches!(level.destroy_block(host, t, false, tool.as_ref(), None, false), Ok(Some(_))) {
        return worked;
    }
    for d in drops {
        let key = crate::cells::key_of(&*host, &d);
        let n = i64::from(d.count());
        let stored = crate::storage::insert(host, scope, None, &key, n);
        if stored < n
            && let Some(rest) = crate::cells::with_count(&d, (n - stored) as u32)
        {
            let _ = level.spawn_item(host, lo[0] + 0.5, lo[1] + 0.5, lo[2] + 0.5, rest, 10);
        }
    }
    debug(&format!("plane: broke {name} at {t:?} ({} enchantments, drops {dropped}, power {power:.2}, hardness {hardness})", enchants.len()));
    true
}

// ---- The formation plane (FormationPlanePart): a storage the network puts into, which uses items on the block in
// front of it (or throws them out, with Place Block off) and places fluids there, by its config (a storage bus's:
// filter, fuzzy and inverter cards).

/// A formation plane mounted for one storage call: what it would place or throw, done when it's closed.
pub(crate) struct Formation {
    pos: Pos,
    target: Pos,
    /// The block in front can be replaced (`BlockState.canBeReplaced`: air, plants, snow layers...).
    open: bool,
    /// Items whose use on the block in front placed nothing, while that block stays as it is.
    refused: std::collections::HashSet<crate::core::AeKey>,
    filter: crate::parts::BusFilter,
    /// Fewer than `formationPlaneEntityLimit` items lie in front.
    can_throw: bool,
    /// Settings.PLACE_BLOCK off: blocks are dropped as items.
    drop_items: bool,
    placed: Option<crate::core::AeKey>,
    /// The item used on the block in front (Place Block on): one taken, used by the plane's fake player at close.
    used: Option<crate::core::AeKey>,
    thrown: Vec<(crate::core::AeKey, i64)>,
    /// The UUID its fake player acts as (`owner_of`).
    owner: u128,
    /// A use it took an item for is still waiting for its level's tick (`PENDING`): nothing more is taken until
    /// that use has run (Java's use ran at once and blocked the plane while the block in front can't be replaced).
    pending: bool,
}

impl MeStorage for Formation {
    fn insert(&mut self, what: &crate::core::AeKey, amount: i64, mode: Actionable) -> i64 {
        if !self.filter.allows(what) || amount < 1 || self.pending {
            return 0;
        }
        if what.key_type() == crate::core::KeyType::Fluids {
            // FluidPlacementStrategy.placeInWorld: a whole bucket a block, never thrown, no fluid with components, none
            // it failed to place while the block in front stays.
            if self.drop_items || amount < 1000 || !what.components().is_empty() || self.placed.is_some() || self.used.is_some() || self.refused.contains(what) {
                return 0;
            }
            if mode == Actionable::Modulate {
                self.placed = Some(what.clone());
            }
            return 1000;
        }
        // ItemPlacementStrategy.placeInWorld: nothing while the block in front can't be replaced.
        if !self.open {
            return 0;
        }
        if self.drop_items {
            // Place Block off: thrown, `min(amount, maxStackSize)` a call, while fewer than formationPlaneEntityLimit
            // entities are within 8 blocks.
            if !self.can_throw || !self.thrown.is_empty() {
                return 0;
            }
            let n = amount.min(crate::parts::max_stack_of(what));
            if mode == Actionable::Modulate {
                self.thrown.push((what.clone(), n));
            }
            return n;
        }
        // Place Block on: any item is used on the block in front (`item.useOn` by the plane's fake player), one a
        // call; an item whose use placed nothing there is refused until that block changes (Java's useOn returns 0).
        if self.used.is_some() || self.placed.is_some() || self.refused.contains(what) {
            return 0;
        }
        if mode == Actionable::Modulate {
            debug(&format!("plane: {:?} takes 1 {} to use on {:?}", self.pos, what.id(), self.target));
            self.used = Some(what.clone());
        }
        1
    }
    fn extract(&mut self, _: &crate::core::AeKey, _: i64, _: Actionable) -> i64 {
        0
    }
    fn available_stacks(&self, _: &mut KeyCounter) {}
    fn is_preferred_for(&self, what: &crate::core::AeKey) -> bool {
        !self.filter.inverted && !self.filter.keys.is_empty() && self.filter.allows(what)
    }
    fn as_any(&mut self) -> &mut dyn std::any::Any {
        self
    }
}

/// The grid's active formation planes, as storages (with their priority).
pub(crate) fn open_formations(host: &mut dyn ServerHost, dim: &'static str, devices: &[(Pos, String)]) -> Vec<(i32, Formation)> {
    let Some(level) = here(&*host) else { return Vec::new() };
    // Raw id on purpose: an active formation plane is no storage (upstream's has no IStorageProvider), so only AE2's own plane is mounted.
    devices.iter().filter(|(_, block)| block == "ae2:formation_plane").filter_map(|(pos, _)| Some((crate::parts::filter_of(dim, *pos).unwrap_or_default().1, formation_at(&*host, level, dim, *pos)?))).collect()
}

/// The formation plane at `pos` as a storage; None while it is off.
fn formation_at(host: &dyn Host, level: LevelRef, dim: &'static str, pos: Pos) -> Option<Formation> {
    if !crate::net::device_state(dim, pos).2 {
        return None;
    }
    let filter = crate::parts::filter_of(dim, pos).unwrap_or_default().0;
    let f = facing_dir(crate::bus::prop(host, level, pos, "facing").as_deref());
    let target = add(real(pos), f);
    let open = level.block_state(host, target).and_then(|st| host.block_states().replaceable(st)).unwrap_or(false);
    // countEntitesAround: every entity in the block's box grown by 8.
    let lo = [f64::from(target[0]) - 8.0, f64::from(target[1]) - 8.0, f64::from(target[2]) - 8.0];
    let around = level.entities_in_owned(host, lo, [lo[0] + 17.0, lo[1] + 17.0, lo[2] + 17.0]).unwrap_or_default().len();
    let can_throw = (around as i64) < i64::from(crate::config::config().formation_plane_entity_limit);
    let refused = refused_at(host, level, dim, pos, target);
    let nbt = crate::bus::nbt_at(host, level, pos);
    let drop_items = nbt.as_ref().is_some_and(|n| nbt_i64(n, "drop_items") != 0);
    let owner = owner_of(nbt.as_ref());
    let pending = is_pending(dim, pos);
    Some(Formation { pos, target, open, refused, filter, can_throw, drop_items, placed: None, used: None, thrown: Vec::new(), owner, pending })
}

/// The items each plane's use refused, with the block state in front they were refused at.
type Refusals = std::collections::HashMap<(&'static str, Pos), (Option<BlockState>, std::collections::HashSet<crate::core::AeKey>)>;
static REFUSED: std::sync::LazyLock<std::sync::Mutex<Refusals>> = std::sync::LazyLock::new(Default::default);

/// What the plane at `pos` refuses while the block in front is the one it refused them at.
fn refused_at(host: &dyn Host, level: LevelRef, dim: &'static str, pos: Pos, target: Pos) -> std::collections::HashSet<crate::core::AeKey> {
    let now = level.block_state(host, target);
    let mut m = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    match m.get(&(dim, pos)) {
        Some((at, keys)) if *at == now => keys.clone(),
        Some(_) => {
            m.remove(&(dim, pos));
            Default::default()
        }
        None => Default::default(),
    }
}

/// The plane at `pos` refuses `key` while the block in front is `at`.
fn refuse(dim: &'static str, pos: Pos, at: Option<BlockState>, key: &crate::core::AeKey) {
    let mut m = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    let e = m.entry((dim, pos)).or_insert_with(|| (at, Default::default()));
    if e.0 != at {
        *e = (at, Default::default());
    }
    e.1.insert(key.clone());
}

/// AE2's `FakePlayer.DEFAULT_UUID` (60C173A5-E1E6-4B87-85B1-272CE424521D): the fake player of a plane with no owner
/// (Platform.getFakePlayer with null). Every plane's fake player has the `[AE2]` profile name.
const FAKE_UUID: u128 = 0x60C1_73A5_E1E6_4B87_85B1_272C_E424_521D;

/// Platform.getFakePlayer(level, owner): the plane's fake player, with its owner's UUID. Java's FakePlayer takes the
/// owner's profile whether they are on or not; Sunrise makes no fake with the UUID of a player who is on (nor the single
/// player world's own player), so then AE2's default fake player acts instead, as for a plane placed with no player.
/// None while a player's turn runs (Sunrise hands out no fake player then).
fn fake_for(host: &mut dyn ServerHost, level: LevelRef, owner: u128) -> Option<PlayerRef> {
    host.fake_player(level, owner, "[AE2]").or_else(|| if owner == FAKE_UUID { None } else { host.fake_player(level, FAKE_UUID, "[AE2]") })
}

/// Platform.configurePlayer(player, facing, plane): the fake player's eye, yaw and pitch for a plane at `at` facing
/// `step`. Java's yaw (EAST -90, NORTH 180, SOUTH 0, WEST 90) and its look DOWN for up and down; sideways it looks
/// DOWN too (pitch 90), as PlaneDirectionalPlaceContext's getNearestLookingDirection answers DOWN, and up and down turn
/// NORTH, its getHorizontalDirection for them. The eye is where its standing body (1.8 tall, its eye 1.62 up) stays
/// clear of the block in front (Java's FakePlayer is in no level and is in nothing's way): over the plane's centre,
/// raised by the eye height sideways and down.
fn fake_pose(at: Pos, step: Pos) -> ([f64; 3], f32, f32) {
    let yaw = match step {
        [1, 0, 0] => -90.0,
        [-1, 0, 0] => 90.0,
        [0, 0, 1] => 0.0,
        _ => 180.0,
    };
    let (cx, cz) = (f64::from(at[0]) + 0.5, f64::from(at[2]) + 0.5);
    let eye_y = match step[1] {
        1 => f64::from(at[1]) + 0.8,
        -1 => f64::from(at[1]) + 1.62,
        _ => f64::from(at[1]) + 0.5 + 1.62,
    };
    ([cx, eye_y, cz], yaw, 90.0)
}

/// What became of a plane's use of an item on the block in front.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Use {
    /// The item was used up (Java's `is` shrank).
    Used,
    /// The use ran and took nothing (Java's placeInWorld answers 0): refused while that block stays.
    Refused,
    /// The fake player can't act here: Sunrise hands out no fake player during a player's turn, and refuses its action
    /// as `Busy` then and inside an open transaction. The use waits for the level's tick (`PENDING`).
    Later,
}

/// `maxStorage - is.getCount()` for the one item a plane uses: used when the hand is empty afterwards or holds another
/// item (a use that shrank the stack and handed back its result).
fn used_up(before: &str, held: Option<(&str, u32)>) -> bool {
    match held {
        None => true,
        Some((id, n)) => id != before || n == 0,
    }
}

/// An action Sunrise refused before running it: `Busy` and `Stale` (a player's turn, an open transaction, a fake gone
/// since) wait for the level's tick; out of reach, protected, or an invalid target, setup or stack is a use that took
/// nothing.
fn refused_action(e: &ActionRefused) -> Use {
    match e {
        ActionRefused::Busy | ActionRefused::Stale => Use::Later,
        _ => Use::Refused,
    }
}

/// ItemPlacementStrategy.placeInWorld with Place Block on: the plane's fake player, at the plane and turned as
/// Platform.configurePlayer turns it (`fake_pose`), uses `stack` on the block in front as PlaneDirectionalPlaceContext
/// describes the click: that block clicked (it can be replaced, so a block item places there), the hit at its bottom
/// centre on the face towards the plane, no secondary use.
fn use_on_front(host: &mut dyn ServerHost, level: LevelRef, owner: u128, at: Pos, step: Pos, target: Pos, stack: ItemStack) -> Use {
    let Some(fake) = fake_for(host, level, owner) else {
        debug(&format!("plane: no fake player for {owner:032x} at {at:?} now"));
        return Use::Later;
    };
    let (eye, yaw, pitch) = fake_pose(at, step);
    let hit = BlockHit::new([f64::from(target[0]) + 0.5, f64::from(target[1]), f64::from(target[2]) + 0.5], [-step[0], -step[1], -step[2]], false);
    let before = crate::cells::sid(&stack);
    let setup = PlayerActionSetup::new(Some(stack), eye, yaw, pitch, false);
    match fake.perform_action_scoped(host, PlayerAction::UseOn { hand: Hand::Main, pos: target, hit }, setup) {
        Ok(r) => {
            let used = used_up(before, r.held.as_ref().map(|h| (crate::cells::sid(h), h.count())));
            debug(&format!("plane: {before} used on {target:?}: {:?}, used {used}", r.outcome));
            if used { Use::Used } else { Use::Refused }
        }
        Err(e) => {
            debug(&format!("plane: {before} on {target:?} refused: {e:?}"));
            refused_action(&e)
        }
    }
}

/// A closed formation plane: the block (or fluid) it took goes in front, the items it took are thrown out.
pub(crate) fn close_formation(host: &mut dyn ServerHost, f: Formation) {
    let Some(level) = here(&*host) else { return };
    let dim = host.dimension();
    // FluidPlacementStrategy: BucketItem.emptyContents (`level_place_fluid`): the source into air or a block it
    // replaces, into a block that takes it (waterlogging), or hissing away where water evaporates. Not where the same
    // fluid's source already is (canPlace). A fluid it can't place goes back and is refused while the block stays.
    if let Some(key) = &f.placed {
        let before = level.block_state(&*host, f.target);
        let same = host.fluid_key(key.id()).is_some_and(|k| {
            let states = host.block_states();
            before.and_then(|st| st.fluid_state(&states)).is_some_and(|fs| fs.fluid == k && host.fluid_states().legacy_block(fs) == before)
        });
        let placed = !same
            && host.fluid_key(key.id()).is_some_and(|k| matches!(host.transaction(|host, tx| level.place_fluid(host, f.target, k, None, false, tx).map_err(|_| ())), Ok(true)));
        if !placed {
            refuse(dim, f.pos, before, key);
            refund(Refund { dim, pos: f.pos, key: key.clone(), amount: 1000, source: None });
        }
    }
    if let Some(key) = &f.used {
        // Who put it in, if a player's action did (a terminal's shift-click): where a use that waited and took nothing
        // gives it back (Java left it in their inventory).
        let acting = host.players().acting_player();
        let source = acting.and_then(|p| p.entity().uuid(host));
        let back = Refund { dim, pos: f.pos, key: key.clone(), amount: 1, source };
        let at = real(f.pos);
        let step = [f.target[0] - at[0], f.target[1] - at[1], f.target[2] - at[2]];
        let before = level.block_state(&*host, f.target);
        match crate::cells::stack_of(&*host, key, 1) {
            // An item the host can't make a stack of is never used: back where it came from.
            None => refund(back),
            Some(stack) => match use_on_front(host, level, f.owner, at, step, f.target, stack) {
                Use::Used => {}
                Use::Refused => {
                    refuse(dim, f.pos, before, key);
                    refund(back);
                }
                Use::Later => {
                    debug(&format!("plane: {:?} use of {} deferred to the level tick (source {:?})", f.pos, key.id(), back.source.map(|p| format!("{p:032x}"))));
                    PENDING.lock().unwrap_or_else(|e| e.into_inner()).push(PendingUse { owner: f.owner, target: f.target, back });
                }
            },
        }
    }
    // ItemPlacementStrategy.spawnItemEntity: from the plane's own block, just past its face along its facing (0.525 and
    // half the item's width), anywhere across it the item fits (RANDOM_OFFSET), on the floor of a sideways face (an up
    // face's item at the next block's floor, a down face's under the plane), moving 0.1 a tick outward; no pickup delay.
    let at = real(f.pos);
    let step = [f.target[0] - at[0], f.target[1] - at[1], f.target[2] - at[2]];
    // EntityType.ITEM's size: 0.25 by 0.25.
    let (width, height) = (0.25f64, 0.25f64);
    let across = (1.0 - width).max(0.0);
    let up = (1.0 - height).max(0.0);
    for (key, n) in f.thrown {
        let Some(stack) = crate::cells::stack_of(&*host, &key, n as u32) else { continue };
        let along = |s: i32| f64::from(s) * (0.525 + width / 2.0);
        let ox = if step[0] == 0 { crate::world::rand() * across - across / 2.0 } else { along(step[0]) };
        let oz = if step[2] == 0 { crate::world::rand() * across - across / 2.0 } else { along(step[2]) };
        let oy = if step[1] == 0 { crate::world::rand() * up } else { f64::from(step[1]) + if step[1] == -1 { 1.0 - height } else { 0.0 } };
        let x = f64::from(at[0]) + 0.5 + ox;
        let y = f64::from(at[1]) + oy;
        let z = f64::from(at[2]) + 0.5 + oz;
        let motion = [f64::from(step[0]) * 0.1, f64::from(step[1]) * 0.1, f64::from(step[2]) * 0.1];
        let _ = level.spawn_item_with_motion(host, x, y, z, stack, motion, 0);
    }
}

/// An item (or fluid) a plane took and gives back: its plane, and the player whose action put it in, if one did.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Refund {
    dim: &'static str,
    pos: Pos,
    key: crate::core::AeKey,
    amount: i64,
    source: Option<u128>,
}

/// A use a plane took an item for where its fake player couldn't act (`Use::Later`), run at its level's tick.
struct PendingUse {
    owner: u128,
    target: Pos,
    back: Refund,
}

static PENDING: std::sync::LazyLock<std::sync::Mutex<Vec<PendingUse>>> = std::sync::LazyLock::new(Default::default);

/// Whether the plane at `pos` has a use waiting for its level's tick.
fn is_pending(dim: &'static str, pos: Pos) -> bool {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|u| u.back.dim == dim && u.back.pos == pos)
}

/// The formation planes' uses that waited for this level's tick (`level_tick_post`, where Sunrise lets a fake player
/// act), each run as it would have when its item was taken. One that takes nothing is refused while the block in front
/// stays, and its item goes back (`give_back`); one whose block in front can no longer be replaced (Java's plane would
/// have been blocked and taken nothing), or whose fake player still can't act, goes back unrefused.
pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = host.dimension();
    let mine: Vec<PendingUse> = {
        let mut q = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if q.is_empty() {
            return;
        }
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *q).into_iter().partition(|u| u.back.dim == dim);
        *q = rest;
        mine
    };
    for u in mine {
        debug(&format!("plane: {:?} runs its deferred use of {} on {:?}", u.back.pos, u.back.key.id(), u.target));
        let before = level.block_state(&*host, u.target);
        let open = before.and_then(|st| host.block_states().replaceable(st)).unwrap_or(false);
        let at = real(u.back.pos);
        let step = [u.target[0] - at[0], u.target[1] - at[1], u.target[2] - at[2]];
        let used = match crate::cells::stack_of(&*host, &u.back.key, 1) {
            Some(stack) if open => use_on_front(host, level, u.owner, at, step, u.target, stack),
            _ => Use::Later,
        };
        match used {
            Use::Used => {}
            Use::Refused => {
                refuse(dim, u.back.pos, before, &u.back.key);
                give_back(host, u.back);
            }
            Use::Later => give_back(host, u.back),
        }
    }
}

thread_local! {
    /// The storage calls open now, innermost last, each with what its planes gave back (`RefundFrame`).
    static REFUNDS: std::cell::RefCell<Vec<Vec<Refund>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A storage call's collection of what its formation planes give back as they close (`storage::with_storage_in`):
/// `storage::insert` answers it as never taken, so it stays where it came from, as Java's placeInWorld answering 0
/// left it. What a call doesn't answer goes back through `give_back` at the plane's tick, also if the call unwinds.
pub(crate) struct RefundFrame {
    depth: usize,
    open: bool,
}

impl RefundFrame {
    pub(crate) fn open() -> Self {
        let depth = REFUNDS.with_borrow_mut(|f| {
            f.push(Vec::new());
            f.len() - 1
        });
        Self { depth, open: true }
    }

    /// What the planes gave back while it was the innermost call.
    pub(crate) fn close(mut self) -> Vec<Refund> {
        self.open = false;
        Self::pop(self.depth)
    }

    fn pop(depth: usize) -> Vec<Refund> {
        REFUNDS.with_borrow_mut(|f| if f.len() > depth { f.drain(depth..).flatten().collect() } else { Vec::new() })
    }
}

impl Drop for RefundFrame {
    fn drop(&mut self) {
        if self.open {
            queue_back(Self::pop(self.depth));
        }
    }
}

/// A plane gives `r` back: to the storage call closing it, else at its next tick.
fn refund(r: Refund) {
    debug(&format!("plane: {:?} refunds {} {} ({})", r.pos, r.amount, r.key.id(), if REFUNDS.with_borrow(Vec::is_empty) { "no call open: give-back queue" } else { "to the call that took it" }));
    let left = REFUNDS.with_borrow_mut(|f| match f.last_mut() {
        Some(top) => {
            top.push(r);
            None
        }
        None => Some(r),
    });
    if let Some(r) = left {
        queue_back(vec![r]);
    }
}

/// Of the `done` of `key` a storage call stored, how much its planes gave back (never taken: the caller keeps it); the
/// rest of what they gave back (another key, or more than the call stored) goes back at their next tick.
pub(crate) fn settle_refunds(refunds: Vec<Refund>, key: &crate::core::AeKey, done: i64) -> i64 {
    let mut back = 0;
    let mut rest = Vec::new();
    for mut r in refunds {
        if r.key == *key && back < done {
            let n = r.amount.min(done - back);
            back += n;
            r.amount -= n;
        }
        if r.amount > 0 {
            rest.push(r);
        }
    }
    if back > 0 || !rest.is_empty() {
        debug(&format!("plane: a call that stored {done} {} answers {back} as never stored; {} refund(s) to the give-back queue", key.id(), rest.len()));
    }
    queue_back(rest);
    back
}

/// What no `RefundFrame` answered: given back at the planes' ticks (`give_back_tick`).
pub(crate) fn queue_back(refunds: Vec<Refund>) {
    if !refunds.is_empty() {
        GIVE_BACK.lock().unwrap_or_else(|e| e.into_inner()).extend(refunds);
        // A sleeping device (`ticks`) gives it back on its next tick.
        crate::ticks::wake_all();
    }
}

/// Items and fluids planes took and give back after the storage call that took them closed.
static GIVE_BACK: std::sync::LazyLock<std::sync::Mutex<Vec<Refund>>> = std::sync::LazyLock::new(Default::default);

/// An item or fluid a plane gives back, nearest first to where Java left it (Java never took it): an item into the
/// inventory of the player who put it in, when it fits there whole; else into the plane's network. What fits neither
/// waits in `GIVE_BACK` and is tried again at the plane's ticks: nothing a use took nothing of goes on the floor.
fn give_back(host: &mut dyn ServerHost, mut r: Refund) {
    let (want, to) = (r.amount, r.source);
    if r.key.key_type() != crate::core::KeyType::Fluids
        && let Some(player) = r.source
        && let Some(stack) = crate::cells::stack_of(&*host, &r.key, r.amount as u32)
        && crate::storage::inventory_room(host, player, &stack) >= stack.count()
    {
        r.amount = i64::from(crate::storage::add_to_inventory(host, player, &stack));
        if r.amount <= 0 {
            debug(&format!("plane: {:?} gives back {want} {} to player {player:032x}'s inventory", r.pos, r.key.id()));
            return;
        }
    }
    r.amount -= crate::storage::insert(host, Scope::Grid(r.pos), None, &r.key, r.amount);
    debug(&format!("plane: {:?} gives back {want} {} (player {:?}): {} left waiting", r.pos, r.key.id(), to.map(|p| format!("{p:032x}")), r.amount.max(0)));
    if r.amount > 0 {
        queue_back(vec![r]);
    }
}

/// `amount` of `key` a device at `pos` took out of the world or its network and could not store or put anywhere: it
/// waits in the give-back queue and goes into the device's network at its next ticks (`give_back_tick`).
pub(crate) fn hold(dim: &'static str, pos: Pos, key: crate::core::AeKey, amount: i64) {
    if amount > 0 {
        debug(&format!("hold: {amount} {} at {pos:?} waits to go back into the network", key.id()));
        queue_back(vec![Refund { dim, pos, key, amount, source: None }]);
    }
}

/// A device's tick (`devices::run_device`): what the give-back queue holds for it (`give_back`): a formation plane's
/// refunds once the storage call that took them has closed, and what any device `hold`s.
pub(crate) fn give_back_tick(host: &mut dyn ServerHost, pos: Pos) {
    let dim = host.dimension();
    let mine: Vec<Refund> = {
        let mut q = GIVE_BACK.lock().unwrap_or_else(|e| e.into_inner());
        if q.is_empty() {
            return;
        }
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *q).into_iter().partition(|r| r.dim == dim && r.pos == pos);
        *q = rest;
        mine
    };
    for r in mine {
        give_back(host, r);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::AeKey;

    fn seeds() -> AeKey {
        AeKey::item("minecraft:wheat_seeds", "", 0, 0)
    }

    fn back(pos: Pos, key: AeKey, amount: i64) -> Refund {
        Refund { dim: "test:planes", pos, key, amount, source: None }
    }

    fn queued(pos: Pos) -> Vec<Refund> {
        GIVE_BACK.lock().unwrap().iter().filter(|r| r.pos == pos).cloned().collect()
    }

    fn formation(pos: Pos) -> Formation {
        Formation {
            pos,
            target: add(pos, [1, 0, 0]),
            open: true,
            refused: Default::default(),
            filter: Default::default(),
            can_throw: true,
            drop_items: false,
            placed: None,
            used: None,
            thrown: Vec::new(),
            owner: FAKE_UUID,
            pending: false,
        }
    }

    /// Platform.configurePlayer's yaw for each facing (EAST -90, NORTH 180, SOUTH 0, WEST 90), up and down turned
    /// NORTH (PlaneDirectionalPlaceContext.getHorizontalDirection), always looking DOWN, the eye over the plane's centre.
    #[test]
    fn the_fake_player_turns_as_configure_player() {
        let at = [10, 64, -3];
        let (eye, yaw, pitch) = fake_pose(at, [1, 0, 0]);
        assert_eq!((eye, yaw, pitch), ([10.5, 64.5 + 1.62, -2.5], -90.0, 90.0));
        assert_eq!(fake_pose(at, [-1, 0, 0]).1, 90.0);
        assert_eq!(fake_pose(at, [0, 0, 1]).1, 0.0);
        assert_eq!(fake_pose(at, [0, 0, -1]).1, 180.0);
        assert_eq!(fake_pose(at, [0, 1, 0]).1, 180.0);
        assert_eq!(fake_pose(at, [0, -1, 0]).1, 180.0);
        // Its standing body (eye 1.62 up, 1.8 tall) never reaches into the block it uses the item on.
        for step in [[1, 0, 0], [-1, 0, 0], [0, 0, 1], [0, 0, -1], [0, 1, 0], [0, -1, 0]] {
            let (eye, _, _) = fake_pose(at, step);
            let (feet, head) = (eye[1] - 1.62, eye[1] - 1.62 + 1.8);
            let target = add(at, step);
            let (lo, hi) = (f64::from(target[1]), f64::from(target[1]) + 1.0);
            let overlaps_y = feet < hi && head > lo;
            let overlaps_xz = (eye[0] - 0.3 < f64::from(target[0]) + 1.0 && eye[0] + 0.3 > f64::from(target[0]))
                && (eye[2] - 0.3 < f64::from(target[2]) + 1.0 && eye[2] + 0.3 > f64::from(target[2]));
            assert!(!(overlaps_y && overlaps_xz), "facing {step:?}: the body is in the way");
        }
    }

    /// `maxStorage - is.getCount()`: a seed planted leaves an empty hand; one that stays (or comes back the same) took
    /// nothing; a use that handed back another item shrank the stack.
    #[test]
    fn a_use_counts_when_the_item_left_the_hand() {
        assert!(used_up("minecraft:wheat_seeds", None));
        assert!(!used_up("minecraft:wheat_seeds", Some(("minecraft:wheat_seeds", 1))));
        assert!(used_up("minecraft:glass_bottle", Some(("minecraft:potion", 1))));
    }

    /// A use Sunrise wouldn't run in a player's turn or an open transaction waits for the level's tick; one it refused
    /// for the place itself took nothing.
    #[test]
    fn a_busy_fake_player_waits_for_the_level_tick() {
        assert_eq!(refused_action(&ActionRefused::Busy), Use::Later);
        assert_eq!(refused_action(&ActionRefused::Stale), Use::Later);
        assert_eq!(refused_action(&ActionRefused::OutOfReach), Use::Refused);
        assert_eq!(refused_action(&ActionRefused::Protected), Use::Refused);
    }

    /// ItemPlacementStrategy.placeInWorld: one item a call; none of an item refused at this block; none at all while a
    /// use it took an item for still waits.
    #[test]
    fn the_plane_takes_one_item_a_call_and_none_while_a_use_waits() {
        let mut f = formation([0, 64, 0]);
        assert_eq!(f.insert(&seeds(), 8, Actionable::Simulate), 1);
        assert_eq!(f.insert(&seeds(), 8, Actionable::Modulate), 1);
        assert_eq!(f.insert(&seeds(), 8, Actionable::Modulate), 0);
        let mut f = formation([0, 64, 0]);
        f.refused.insert(seeds());
        assert_eq!(f.insert(&seeds(), 8, Actionable::Modulate), 0);
        assert_eq!(f.insert(&AeKey::item("minecraft:torch", "", 0, 0), 8, Actionable::Modulate), 1);
        let mut f = formation([0, 64, 0]);
        f.pending = true;
        assert_eq!(f.insert(&seeds(), 8, Actionable::Modulate), 0);
        assert_eq!(f.insert(&AeKey::fluid("minecraft:water", ""), 1000, Actionable::Modulate), 0);
    }

    /// A refused item given back while the storage call that took it is open is that call's to answer (the caller
    /// keeps it, as Java's placeInWorld answering 0 left it); with no call open it waits for the plane's tick.
    #[test]
    fn a_refused_item_goes_back_to_the_call_that_took_it() {
        let pos = [101, 64, 0];
        let frame = RefundFrame::open();
        refund(back(pos, seeds(), 1));
        let got = frame.close();
        assert_eq!(got, vec![back(pos, seeds(), 1)]);
        assert_eq!(settle_refunds(got, &seeds(), 1), 1);
        assert!(queued(pos).is_empty());

        let pos = [102, 64, 0];
        refund(back(pos, seeds(), 1));
        assert_eq!(queued(pos), vec![back(pos, seeds(), 1)]);
    }

    /// Only the inserted key, and no more than the call stored, is answered; the rest waits for the plane's tick.
    #[test]
    fn a_call_answers_only_what_it_stored() {
        let pos = [103, 64, 0];
        let torch = AeKey::item("minecraft:torch", "", 0, 0);
        let got = vec![back(pos, seeds(), 2), back(pos, torch.clone(), 1)];
        assert_eq!(settle_refunds(got, &seeds(), 1), 1);
        let mut left = queued(pos);
        left.sort_by(|a, b| a.key.id().cmp(b.key.id()));
        assert_eq!(left, vec![back(pos, torch, 1), back(pos, seeds(), 1)]);
    }

    /// A nested storage call collects what its own planes give back; an unwound call's refunds wait for the tick.
    #[test]
    fn nested_calls_collect_their_own_refunds() {
        let (outer_pos, inner_pos, lost_pos) = ([104, 64, 0], [105, 64, 0], [106, 64, 0]);
        let outer = RefundFrame::open();
        let inner = RefundFrame::open();
        refund(back(inner_pos, seeds(), 1));
        assert_eq!(inner.close(), vec![back(inner_pos, seeds(), 1)]);
        refund(back(outer_pos, seeds(), 1));
        {
            let _dropped = RefundFrame::open();
            refund(back(lost_pos, seeds(), 1));
        }
        assert_eq!(queued(lost_pos), vec![back(lost_pos, seeds(), 1)]);
        assert_eq!(outer.close(), vec![back(outer_pos, seeds(), 1)]);
    }

    /// The terminal's shift-click (`storage::quick_move`, then `settle_moves`) of 8 seeds into a network whose only
    /// storage is a formation plane: 1 is accepted (the slot keeps 7) and taken for the use. A use that took nothing at
    /// once is answered to that insert as never stored, so the 1 goes back to the player: all 8 accounted for, none in
    /// the give-back queue. A use deferred to the level tick marks the plane, and the next shift-click accepts nothing.
    #[test]
    fn a_shift_click_into_a_plane_only_network_keeps_every_seed() {
        use crate::grid::NetworkStorage;
        use crate::storage::Cell;
        let pos = [108, 64, 0];
        let net = |f: Formation| {
            let mut n = NetworkStorage::<Cell>::new();
            n.mount_volatile(1, 0, Cell::Formation(f));
            n
        };
        let accept = net(formation(pos)).insert(&seeds(), 8, Actionable::Simulate);
        assert_eq!(accept, 1);
        let in_slot = 8 - accept;
        let frame = RefundFrame::open();
        let mut n = net(formation(pos));
        let took = n.insert(&seeds(), accept, Actionable::Modulate);
        assert_eq!(took, 1);
        let Some(Cell::Formation(f)) = n.unmount(1) else { panic!("the plane was mounted") };
        assert_eq!(f.used, Some(seeds()));
        // close_formation: Use::Refused gives it back to the open call.
        refund(back(pos, seeds(), 1));
        let stored = took - settle_refunds(frame.close(), &seeds(), took);
        assert_eq!(stored, 0);
        assert_eq!(in_slot + (accept - stored), 8);
        assert!(queued(pos).is_empty());
        let mut f = formation(pos);
        f.pending = true;
        assert_eq!(net(f).insert(&seeds(), 8, Actionable::Simulate), 0);
    }

    /// An active plane in place mode takes one unit of a step's key and places one block, leaving nothing to put back;
    /// with Place Block off it takes a run's operations at its speed.
    #[test]
    fn an_active_plane_places_one_block_and_returns_none() {
        let cobble = AeKey::item("minecraft:cobblestone", "", 0, 0);
        assert_eq!(run_amount(&cobble, false, 4), 1);
        let got = run_amount(&cobble, false, 0);
        let mut f = formation([0, 64, 0]);
        let taken = f.insert(&cobble, got, Actionable::Modulate);
        assert_eq!((taken, got - taken), (1, 0));
        assert_eq!(f.used, Some(cobble.clone()));
        assert_eq!(run_amount(&cobble, true, 0), 1);
        assert_eq!(run_amount(&cobble, true, 3), 64);
        assert_eq!(run_amount(&AeKey::fluid("minecraft:water", ""), false, 2), 1000);
    }

    /// An active plane whose block in front can't be replaced takes nothing.
    #[test]
    fn a_blocked_active_plane_takes_nothing() {
        let cobble = AeKey::item("minecraft:cobblestone", "", 0, 0);
        let mut f = formation([0, 64, 0]);
        f.open = false;
        assert_eq!(f.insert(&cobble, 1, Actionable::Modulate), 0);
        assert_eq!(f.used, None);
    }

    /// A plane with a use waiting is pending until its level's tick takes it.
    #[test]
    fn a_waiting_use_marks_its_plane() {
        let pos = [107, 64, 0];
        assert!(!is_pending("test:planes", pos));
        PENDING.lock().unwrap().push(PendingUse { owner: FAKE_UUID, target: add(pos, [1, 0, 0]), back: back(pos, seeds(), 1) });
        assert!(is_pending("test:planes", pos));
        assert!(!is_pending("test:other", pos));
        PENDING.lock().unwrap().retain(|u| u.back.pos != pos);
    }
}
