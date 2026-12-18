//! The cable bus (CableBusBlock, CableBusBlockEntity, CableBusContainer): Java's single `ae2:cable_bus` block, whose
//! block entity holds the cable, up to six parts and the facades. A plain cable is a cell with only its cable.
//! Upstream's design (`../ae2-horizon/PLAN.md`, Rounds 21 and 22) on Sunrise's APIs:
//! - the block is `ae2:cable_bus[light_level, waterlogged]`, as Java's (CableBusBlock.LIGHT_LEVEL, WATERLOGGED); its block
//!   entity publishes its shapes (`BlockEntityRef::set_shapes`, CableBusContainer.getShape / getCollisionShape), and
//!   item entities get Java's thinner facades (`collision_shape`, `forItemEntity`);
//! - the cable's pieces are meshed with the chunk (`set_block_extra_models`, as Java's baked model reads its model
//!   data); a smart cable's lights, the parts, the facades and the monitors' screens are drawn by `submit`;
//! - each part is a network node of its own at a position past the world's top (`util::hosted`); its block entity
//!   fields are the cell's: its nbt under `p<side>`, its slots `side * SLOTS ..`, its data `side * DATA ..`. Its
//!   logic is the part's own (`devices::run_device`), and `util::add` steps from the cell, so its target is the
//!   cell's real neighbour;
//! - the cell's block entity is each part's menu holder (`ae2:cable_bus`, six parts' slots, the open part's shown);
//! - aiming, the outline and breaking are each part's own shape (AE2's part boxes), drawn and picked by the mod;
//! - worlds saved before W1 (plain cable blocks, the `hz_fcb*`/`hz_fcl*` shape and light twins, `hz_fcable_*`) are
//!   converted after their chunk loads (`migrate`).

use crate::util::*;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

/// Each side's slots in the cell's container (the pattern provider's 18 is the most a hosted part has).
pub(crate) const SLOTS: usize = 18;
/// Each side's menu data (the buses' 9 is the most).
pub(crate) const DATA: usize = 9;
/// Each side's tanks (a hosted pattern provider's nine return tanks).
pub(crate) const TANKS: usize = 9;
pub(crate) const MENU: &str = "ae2:cable_bus";
pub(crate) const NET_BUS: &str = "ae2:bus";

/// A cell: its cable (`ae2:fluix_glass_cable`), the part on each side and each side's facade (a block id).
#[derive(Clone, Default, Debug, PartialEq)]
pub(crate) struct Cell {
    pub(crate) cable: String,
    pub(crate) parts: [Option<String>; 6],
    pub(crate) facades: [Option<String>; 6],
}

/// Java's cable bus block.
pub(crate) const CABLE_BUS: &str = "ae2:cable_bus";

/// The cable bus's block key, once a host has named it (`collision_shape` gets no host).
static CABLE_BUS_KEY: std::sync::OnceLock<BlockKey> = std::sync::OnceLock::new();

fn note_bus_key(host: &dyn Host) {
    if CABLE_BUS_KEY.get().is_none()
        && let Some(s) = host.block_state_id(CABLE_BUS)
    {
        let _ = CABLE_BUS_KEY.set(s.block());
    }
}

/// Every cable item (ColoredPartItem<CablePart>: 5 kinds in 17 colours), which places a cable bus.
pub(crate) fn cable_items() -> Vec<String> {
    let mut out = Vec::new();
    for color in CABLE_COLORS {
        for kind in ["glass_cable", "covered_cable", "smart_cable", "covered_dense_cable", "smart_dense_cable"] {
            out.push(format!("ae2:{color}_{kind}"));
        }
    }
    out
}

/// A cell: the cable bus, or one of the twins a world saved before W1 has until its chunk's conversion (`migrate`).
pub(crate) fn is_cell_block(id: &str) -> bool {
    id == CABLE_BUS || is_legacy_cell(id)
}

/// The shape (`hz_fcb<core>_<n>`) and light (`hz_fcl<plates>_<n>`) twins the cable bus was before W1.
pub(crate) fn is_legacy_cell(id: &str) -> bool {
    id.starts_with("ae2:hz_fcb") || id.starts_with("ae2:hz_fcl")
}

fn str_of(t: Option<&Tag>) -> Option<String> {
    match t {
        Some(Tag::String(s)) => Some(s.to_string_lossy().to_string()).filter(|s| !s.is_empty()),
        _ => None,
    }
}

fn part_key(side: usize) -> String {
    format!("p{side}")
}

pub(crate) fn read_cell(nbt: &Compound) -> Cell {
    let mut c = Cell { cable: str_of(nbt.get(&java("cable"))).unwrap_or_default(), ..Cell::default() };
    for s in 0..6 {
        if let Some(Tag::Compound(p)) = nbt.get(&java(&part_key(s))) {
            c.parts[s] = str_of(p.get(&java("id")));
        }
        c.facades[s] = str_of(nbt.get(&java(&format!("f{s}"))));
    }
    c
}

fn write_cell(nbt: &mut Compound, c: &Cell) {
    nbt.insert(java("cable"), Tag::String(java(&c.cable)));
    for s in 0..6 {
        match &c.parts[s] {
            Some(id) => {
                let mut p = match nbt.get(&java(&part_key(s))) {
                    Some(Tag::Compound(p)) => p.clone(),
                    _ => Compound::new(),
                };
                p.insert(java("id"), Tag::String(java(id)));
                nbt.insert(java(&part_key(s)), Tag::Compound(p));
            }
            None => {
                nbt.remove(&java(&part_key(s)));
            }
        }
        match &c.facades[s] {
            Some(f) => {
                nbt.insert(java(&format!("f{s}")), Tag::String(java(f)));
            }
            None => {
                nbt.remove(&java(&format!("f{s}")));
            }
        }
    }
}

static CELLS: Mutex<Option<HashMap<(&'static str, Pos), Cell>>> = Mutex::new(None);

fn with_cells<R>(f: impl FnOnce(&mut HashMap<(&'static str, Pos), Cell>) -> R) -> R {
    let mut g = CELLS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

pub(crate) fn forget_all() {
    *CELLS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *OPEN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RESYNC.lock().unwrap_or_else(|e| e.into_inner()).clear();
    drop_item_shapes(false);
}

pub(crate) fn logged_out(player: u128) {
    with_open(|o| o.players.remove(&player));
    if let Some(t) = LAST_OPEN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        t.remove(&player);
    }
    if let Some(t) = AIMS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        t.remove(&player);
    }
}

pub(crate) fn client_forget() {
    with_open(|o| o.client = None);
    *DRAWN.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *EXTRA_SET.lock().unwrap_or_else(|e| e.into_inner()) = None;
    EXTRA_QUEUE.lock().unwrap_or_else(|e| e.into_inner()).clear();
    *AIM_LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *AIM_OUT.lock().unwrap_or_else(|e| e.into_inner()) = None;
    drop_item_shapes(true);
}

/// The cell at `pos` (a real position), if one is there.
pub(crate) fn cell(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Cell> {
    let id = level.block(host, pos).and_then(|b| b.id(host).map(str::to_owned))?;
    if !is_cell_block(&id) {
        return None;
    }
    cell_from(crate::screens::on_server_thread(), host.dimension(), pos, || host.block_entity(level, pos)?.data(host))
}

/// Only the server keeps `CELLS`; a client answers from what it draws (its data is `update_tag`'s) and caches nothing.
fn cell_from(server: bool, dim: &'static str, pos: Pos, data: impl FnOnce() -> Option<Compound>) -> Option<Cell> {
    if !server {
        return drawn_at(dim, pos).map(|d| d.cell).or_else(|| Some(drawn_of(&data()?).cell));
    }
    if let Some(c) = with_cells(|t| t.get(&(dim, pos)).cloned()) {
        return Some(c);
    }
    let c = read_cell(&data()?);
    with_cells(|t| t.insert((dim, pos), c.clone()));
    Some(c)
}

/// The part a hosted node is.
pub(crate) fn part_at(host: &dyn Host, level: LevelRef, p: Pos) -> Option<String> {
    let (c, side) = host_cell(p);
    cell(host, level, c)?.parts[side].clone()
}

pub(crate) fn cable_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<String> {
    Some(cell(host, level, pos)?.cable).filter(|c| !c.is_empty())
}

/// A block property as the network reads it: a hosted part faces out of its side.
pub(crate) fn prop(host: &dyn Host, level: LevelRef, pos: Pos, key: &str) -> Option<String> {
    if is_hosted(pos) {
        return (key == "facing").then(|| SIDE_NAMES[host_cell(pos).1].to_owned());
    }
    level.block_property(host, pos, key).map(str::to_owned)
}

fn side_of(d: Pos) -> Option<usize> {
    SIDES.iter().position(|s| *s == d)
}

/// Whether the cell at `p` (if it is one) is closed toward its neighbour `q`: a part or a facade on that side.
pub(crate) fn blocked(host: &dyn Host, level: LevelRef, p: Pos, q: Pos) -> bool {
    let Some(side) = side_of([q[0] - p[0], q[1] - p[1], q[2] - p[2]]) else { return false };
    cell(host, level, p).is_some_and(|c| c.parts[side].is_some() || c.facades[side].is_some())
}

/// What the network walk tries from `p`: a hosted part only its cell; a cell its neighbours and its parts.
pub(crate) fn edges(host: &dyn Host, level: LevelRef, p: Pos) -> Vec<Pos> {
    if is_hosted(p) {
        return vec![host_cell(p).0];
    }
    let mut out: Vec<Pos> = SIDES.iter().map(|d| add(p, *d)).collect();
    if let Some(c) = cell(host, level, p) {
        out.extend((0..6).filter(|s| c.parts[*s].is_some()).map(|s| hosted(p, s)));
    }
    out
}

/// A hosted part's own nbt (else the block entity's).
pub(crate) fn nbt_at(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Compound> {
    if !is_hosted(pos) {
        return host.block_entity(level, pos)?.data(host);
    }
    let (c, side) = host_cell(pos);
    match host.block_entity(level, c)?.data(host)?.get(&java(&part_key(side))) {
        Some(Tag::Compound(p)) => match p.get(&java("nbt")) {
            Some(Tag::Compound(n)) => Some(n.clone()),
            _ => Some(Compound::new()),
        },
        _ => None,
    }
}

/// Writes a hosted part's own nbt (else the block entity's), as `nbt_at` reads it.
pub(crate) fn set_nbt_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, own: Compound) -> bool {
    if !is_hosted(pos) {
        let Some(be) = host.block_entity(level, pos) else { return false };
        return be.replace_data(host, own).is_ok();
    }
    let (c, side) = host_cell(pos);
    let Some(be) = host.block_entity(level, c) else { return false };
    let mut nbt = be.data(&*host).unwrap_or_default();
    let Some(Tag::Compound(mut p)) = nbt.get(&java(&part_key(side))).cloned() else { return false };
    p.insert(java("nbt"), Tag::Compound(own));
    nbt.insert(java(&part_key(side)), Tag::Compound(p));
    be.replace_data(host, nbt).is_ok()
}

/// A hosted part's slot (else the block entity's).
pub(crate) fn item_slot(host: &dyn Host, level: LevelRef, pos: Pos, slot: usize) -> Option<ItemStack> {
    if !is_hosted(pos) {
        return host.block_entity(level, pos)?.item_slot(host, slot as u32).ok().flatten();
    }
    if slot >= SLOTS {
        return None;
    }
    let (c, side) = host_cell(pos);
    host.block_entity(level, c)?.item_slot(host, (side * SLOTS + slot) as u32).ok().flatten()
}

// ---- A side's fields: the part's block entity, as its logic sees it

pub(crate) fn side_fields(cell: &Fields, side: usize) -> Fields {
    let nbt = match cell.nbt.get(&java(&part_key(side))) {
        Some(Tag::Compound(p)) => match p.get(&java("nbt")) {
            Some(Tag::Compound(n)) => n.clone(),
            _ => Compound::new(),
        },
        _ => Compound::new(),
    };
    let mut nbt = nbt;
    if let Some(Tag::List(t)) = cell.nbt.get(&java("fluids")) {
        nbt.insert(java("fluids"), Tag::List(t.iter().skip(side * TANKS).take(TANKS).cloned().collect()));
    }
    if let Some(e) = cell.nbt.get(&java("energy")) {
        nbt.insert(java("energy"), e.clone());
    }
    let items = (0..SLOTS).map(|i| cell.items.get(side * SLOTS + i).cloned().flatten()).collect();
    let data = (0..DATA).map(|i| cell.data.get(side * DATA + i).copied().unwrap_or(0)).collect();
    Fields { nbt, items, data }
}

/// Writes a side's fields back where they changed.
pub(crate) fn put_side(cell: &mut Fields, side: usize, mut f: Fields) {
    if let Some(Tag::List(mine)) = f.nbt.remove(&java("fluids")) {
        // A side's tanks written before the cell had any saved (an interface's fluid stock): the cell's list first.
        let mut all = match cell.nbt.get(&java("fluids")) {
            Some(Tag::List(all)) => all.clone(),
            _ => Vec::new(),
        };
        while all.len() < 6 * TANKS {
            all.push(empty_tank());
        }
        for (i, t) in mine.into_iter().enumerate().take(TANKS) {
            if let Some(slot) = all.get_mut(side * TANKS + i) {
                *slot = t;
            }
        }
        if cell.nbt.get(&java("fluids")) != Some(&Tag::List(all.clone())) {
            cell.nbt.insert(java("fluids"), Tag::List(all));
        }
    }
    if let Some(e) = f.nbt.remove(&java("energy"))
        && cell.nbt.get(&java("energy")) != Some(&e)
    {
        cell.nbt.insert(java("energy"), e);
    }
    let key = java(&part_key(side));
    if let Some(Tag::Compound(p)) = cell.nbt.get(&key)
        && p.get(&java("nbt")) != Some(&Tag::Compound(f.nbt.clone()))
    {
        let mut p = p.clone();
        p.insert(java("nbt"), Tag::Compound(f.nbt));
        cell.nbt.insert(key, Tag::Compound(p));
    }
    if cell.items.len() < 6 * SLOTS {
        cell.items.resize(6 * SLOTS, None);
    }
    for (i, it) in f.items.into_iter().take(SLOTS).enumerate() {
        if cell.items[side * SLOTS + i] != it {
            cell.items[side * SLOTS + i] = it;
        }
    }
    if cell.data.len() < 6 * DATA {
        cell.data.resize(6 * DATA, 0);
    }
    for (i, v) in f.data.into_iter().take(DATA).enumerate() {
        if cell.data[side * DATA + i] != v {
            cell.data[side * DATA + i] = v;
        }
    }
}

// ---- What a cell may host

/// The parts a cable bus hosts (all of AE2's parts but the pattern provider's, whose return tanks are a block's).
pub(crate) fn hostable(id: &str) -> bool {
    crate::net::is_part(id) && !id.starts_with("ae2:hz_")
}

/// The cable's core: glass 0, covered and smart 1, dense 2 (CablePart.getBoxes: 6..10, 5..11, 3..13).
fn core_of(cable: &str) -> usize {
    match crate::net::cable(cable) {
        Some((_, true)) => 2,
        _ if cable.contains("glass") => 0,
        _ => 1,
    }
}

const CORE: [[f64; 2]; 3] = [[6.0, 10.0], [5.0, 11.0], [3.0, 13.0]];

/// AE2's part boxes (each part's `getBoxes`), facing south (z 16 is the outer face), in pixels.
fn part_boxes_local(id: &str) -> &'static [[f64; 6]] {
    match crate::net::ae2_name(id).unwrap_or("") {
        "import_bus" => &[[6.0, 6.0, 11.0, 10.0, 10.0, 13.0], [5.0, 5.0, 13.0, 11.0, 11.0, 14.0], [4.0, 4.0, 14.0, 12.0, 12.0, 16.0]],
        "export_bus" => &[[4.0, 4.0, 12.0, 12.0, 12.0, 14.0], [5.0, 5.0, 14.0, 11.0, 11.0, 15.0], [6.0, 6.0, 15.0, 10.0, 10.0, 16.0], [6.0, 6.0, 11.0, 10.0, 10.0, 12.0]],
        "storage_bus" => &[[3.0, 3.0, 15.0, 13.0, 13.0, 16.0], [2.0, 2.0, 14.0, 14.0, 14.0, 15.0], [5.0, 5.0, 12.0, 11.0, 11.0, 14.0]],
        "level_emitter" | "energy_level_emitter" => &[[7.0, 7.0, 11.0, 9.0, 9.0, 16.0]],
        "quartz_fiber" => &[[6.0, 6.0, 10.0, 10.0, 10.0, 16.0]],
        "toggle_bus" | "inverted_toggle_bus" => &[[6.0, 6.0, 11.0, 10.0, 10.0, 16.0]],
        "cable_anchor" => &[[7.0, 7.0, 10.0, 9.0, 9.0, 16.0]],
        "annihilation_plane" | "formation_plane" => &[[1.0, 1.0, 15.0, 15.0, 15.0, 16.0], [5.0, 5.0, 14.0, 11.0, 11.0, 15.0]],
        "interface" | "energy_acceptor" => &[[2.0, 2.0, 14.0, 14.0, 14.0, 16.0], [5.0, 5.0, 12.0, 11.0, 11.0, 14.0]],
        n if n.ends_with("_p2p_tunnel") => &[[5.0, 5.0, 12.0, 11.0, 11.0, 13.0], [3.0, 3.0, 13.0, 13.0, 13.0, 14.0], [2.0, 2.0, 14.0, 14.0, 14.0, 16.0]],
        // Terminals, panels and monitors (AbstractDisplayPart).
        _ => &[[2.0, 2.0, 14.0, 14.0, 14.0, 16.0], [4.0, 4.0, 13.0, 12.0, 12.0, 14.0]],
    }
}

/// A south-facing local box on `side`, in blocks.
fn on_side(b: &[f64; 6], side: usize) -> [f64; 6] {
    let (a0, b0, u0, a1, b1, u1) = (b[0], b[1], b[2], b[3], b[4], b[5]);
    let (u0, u1) = if side % 2 == 1 { (u0, u1) } else { (16.0 - u1, 16.0 - u0) };
    let r = match side {
        0 | 1 => [a0, u0, b0, a1, u1, b1],
        2 | 3 => [a0, b0, u0, a1, b1, u1],
        _ => [u0, b0, a0, u1, b1, a1],
    };
    r.map(|v| v / 16.0)
}

pub(crate) fn part_boxes(id: &str, side: usize) -> Vec<[f64; 6]> {
    part_boxes_local(id).iter().map(|b| on_side(b, side)).collect()
}

pub(crate) fn facade_box(side: usize) -> [f64; 6] {
    on_side(&[0.0, 0.0, 14.0, 16.0, 16.0, 16.0], side)
}

/// The cable's core and its arms, in blocks.
pub(crate) fn cable_boxes(core: usize, arms: u32) -> Vec<[f64; 6]> {
    let [lo, hi] = CORE[core.min(2)];
    let mut out = vec![[lo, lo, lo, hi, hi, hi].map(|v| v / 16.0)];
    for s in 0..6 {
        if arms >> s & 1 == 1 {
            out.push(on_side(&[lo, lo, hi, hi, hi, 16.0], s));
        }
    }
    out
}

/// What a point (block-relative) is on: a part's side, else a facade's (`6 + side`), else the cable (12).
fn pick_point(c: &Cell, at: [f64; 3]) -> Option<usize> {
    const E: f64 = 1.0 / 512.0;
    let inside = |b: &[f64; 6]| (0..3).all(|i| at[i] >= b[i] - E && at[i] <= b[i + 3] + E);
    for s in 0..6 {
        if let Some(id) = &c.parts[s]
            && part_boxes(id, s).iter().any(inside)
        {
            return Some(s);
        }
    }
    // fixE: a thin rod (the quartz fiber, a level emitter, the anchor) has no cable arm under it (`cable_look`): a hit
    // where its side's arm would be, past the core, is the rod's.
    let [lo, hi] = CORE[core_of(&c.cable).min(2)];
    for s in 0..6 {
        if let Some(id) = &c.parts[s]
            && is_rod_without_arm(id)
            && inside(&on_side(&[lo, lo, hi, hi, hi, 16.0], s))
        {
            return Some(s);
        }
    }
    for s in 0..6 {
        if c.facades[s].is_some() && inside(&facade_box(s)) {
            return Some(6 + s);
        }
    }
    // A plate bit stands for a part too: its side's whole face.
    for s in 0..6 {
        if c.parts[s].is_some() && inside(&facade_box(s)) {
            return Some(s);
        }
    }
    Some(12)
}

/// fixE: the parts drawn with no cable arm to them (`submit`'s `core_parts` only): a hit on their side's arm is theirs.
fn is_rod_without_arm(id: &str) -> bool {
    matches!(crate::net::ae2_name(id), Some("level_emitter" | "energy_level_emitter" | "quartz_fiber" | "cable_anchor"))
}

/// A click's point relative to its cell (`BlockHit::point` is in world coordinates); a point that is already
/// relative (inside the unit block where the world one isn't) is taken as it is.
fn rel_point(pos: Pos, point: [f64; 3]) -> [f64; 3] {
    let rel = [0, 1, 2].map(|i| point[i] - f64::from(pos[i]));
    let near = |p: &[f64; 3]| p.iter().all(|v| (-0.1..=1.1).contains(v));
    if !near(&rel) && near(&point) {
        point
    } else {
        rel
    }
}

/// The axis (0 x, 1 y, 2 z) side `side` (down, up, north, south, west, east) is out along.
fn side_axis(side: usize) -> usize {
    [1, 1, 2, 2, 0, 0][side % 6]
}

/// What a click on a cell is on (AE2's SelectedPart): the hit point's pick when it is a part; else the part a ray
/// from the eye (block-relative) through the point meets first; else, for a point on the clicked face's outer
/// plane (`face`, its normal), that side's part; else the point's pick (a facade's `6 + side`, the cable 12).
fn pick_click(c: &Cell, at: [f64; 3], face: Pos, eye: Option<[f64; 3]>) -> Option<usize> {
    let first = pick_point(c, at);
    if first.is_some_and(|s| s < 6) {
        return first;
    }
    if let Some(o) = eye {
        let d = [at[0] - o[0], at[1] - o[1], at[2] - o[2]];
        let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        if len > 1e-6
            && let Some(s) = pick_ray(c, 0, o, d.map(|v| v / len)).filter(|s| *s < 6)
        {
            return Some(s);
        }
    }
    if let Some(side) = side_of(face)
        && c.parts[side].is_some()
    {
        // The outer plane of that side: 0 or 1 on its axis.
        let axis = side_axis(side);
        let edge = if side % 2 == 1 { 1.0 } else { 0.0 };
        if (at[axis] - edge).abs() <= 1.0 / 64.0 {
            return Some(side);
        }
    }
    first
}

/// The nearest box a ray (block-relative) meets: the same answers as `pick_point`.
fn pick_ray(c: &Cell, arms: u32, o: [f64; 3], d: [f64; 3]) -> Option<usize> {
    let hit = |b: &[f64; 6]| -> Option<f64> {
        let (mut t0, mut t1) = (0.0f64, 8.0f64);
        for i in 0..3 {
            if d[i].abs() < 1e-9 {
                if o[i] < b[i] || o[i] > b[i + 3] {
                    return None;
                }
                continue;
            }
            let (mut a, mut z) = ((b[i] - o[i]) / d[i], (b[i + 3] - o[i]) / d[i]);
            if a > z {
                std::mem::swap(&mut a, &mut z);
            }
            t0 = t0.max(a);
            t1 = t1.min(z);
            if t0 > t1 {
                return None;
            }
        }
        Some(t0)
    };
    let mut best: Option<(f64, usize)> = None;
    let mut try_box = |b: &[f64; 6], what: usize| {
        if let Some(t) = hit(b)
            && best.is_none_or(|(bt, _)| t < bt - 1e-9)
        {
            best = Some((t, what));
        }
    };
    for s in 0..6 {
        if let Some(id) = &c.parts[s] {
            for b in part_boxes(id, s) {
                try_box(&b, s);
            }
        }
    }
    for s in 0..6 {
        if c.facades[s].is_some() {
            try_box(&facade_box(s), 6 + s);
        }
    }
    for b in cable_boxes(core_of(&c.cable), arms) {
        try_box(&b, 12);
    }
    best.map(|(_, w)| w)
}

// ---- The cell's arms, shapes and light (CablePart.updateConnections, CableBusContainer.getShape,
// getCollisionShape, getLightValue)

/// The arms a cell's cable has toward its neighbours (CablePart's connections): a neighbour it joins, as a cable's,
/// another mod's grid node open toward it (`net::EXT`, its arm as toward a cable), or a neighbour cell's toggle bus or
/// quartz fiber facing this side. A side with a part or a facade has none.
fn arms_at(host: &dyn Host, level: LevelRef, pos: Pos, c: &Cell) -> u32 {
    let mut arms = 0u32;
    for (s, d) in SIDES.iter().enumerate() {
        if c.parts[s].is_some() || c.facades[s].is_some() {
            continue;
        }
        let q = add(pos, *d);
        let other = crate::net::node_block(host, level, q);
        // [blocks] Or a neighbour cell's toggle bus or quartz fiber facing this side (`links`).
        if crate::net::is_network_block(&other) && crate::net::links(host, level, pos, &c.cable, q, &other) || crate::links::faces_outer(host, level, q, pos) {
            arms |= 1 << s;
        }
    }
    arms
}

/// CableBusBakedModel / CableBusRenderState: the sides the cable is drawn out to (its arms toward neighbours, and an
/// arm to each part that has one) and whether its core is drawn (a part keeps the core: no straight run).
/// - a part's side has no arm to a neighbour (its part decides);
/// - the anchor wants no cable at all; the level emitters and the quartz fiber keep the core but get no arm;
/// - a dense cable draws no arm to a part (buildCableModel's attachment switch has no dense case): its core reaches it.
pub(crate) fn cable_look(c: &Cell, arms: u32) -> (u32, bool) {
    let (arm_parts, core_parts) = (0..6).fold((0u32, false), |(m, core), s| match c.parts[s].as_deref().map(|id| crate::net::ae2_name(id).unwrap_or("")) {
        Some("cable_anchor") => (m, core),
        Some("level_emitter" | "energy_level_emitter" | "quartz_fiber") => (m, true),
        Some(_) => (m | 1 << s, true),
        None => (m, core),
    });
    let arm_parts = if cable_kind(&c.cable).is_some_and(|(k, _)| k.starts_with("dense")) { 0 } else { arm_parts };
    (((arms & !part_mask(c)) | arm_parts) & 63, core_parts)
}

/// FacadePart.getBoxes: a facade's collision box, one pixel thick (to 15.9 for an item entity, so an annihilation
/// plane behind it still meets the items).
fn facade_collision_box(side: usize, item_entity: bool) -> [f64; 6] {
    on_side(&[0.0, 0.0, 15.0, 16.0, 16.0, if item_entity { 15.9 } else { 16.0 }], side)
}

/// CableBusContainer.createShape: the cable (its core and the arms it is drawn with), each part's boxes and each
/// facade's: the outline (what is picked and outlined; a facade as its whole plate, as the port draws and picks it)
/// and the collision (Java's facade boxes; `item_entity` for an item entity's query).
pub(crate) fn shapes_of(c: &Cell, arms: u32, item_entity: bool) -> BlockEntityShapes {
    let (on, _) = cable_look(c, arms);
    let mut solid = cable_boxes(core_of(&c.cable), on);
    for s in 0..6 {
        if let Some(id) = &c.parts[s] {
            solid.extend(part_boxes(id, s));
        }
    }
    let mut outline = solid.clone();
    let mut collision = solid;
    for s in 0..6 {
        if c.facades[s].is_some() {
            outline.push(facade_box(s));
            collision.push(facade_collision_box(s, item_entity));
        }
    }
    BlockEntityShapes { outline, collision }
}

/// The light a reporting part gives while powered (AbstractReportingPart.getLightLevel): a panel (isLightSource) 15,
/// a terminal or monitor 9; None for the other parts.
fn reporting_light(id: &str) -> Option<u32> {
    match crate::net::ae2_name(id)? {
        "monitor" | "semi_dark_monitor" | "dark_monitor" => Some(15),
        "terminal" | "crafting_terminal" | "pattern_encoding_terminal" | "pattern_access_terminal" | "storage_monitor" | "conversion_monitor" => Some(9),
        _ => None,
    }
}

/// `BlockState.getLightBlock` (sunrise#6312 `light_dampening`); for a state it doesn't know, as vanilla's default works
/// it out: a solid render cube 15, a block skylight passes down 0, else 1.
fn light_block(host: &dyn Host, level: LevelRef, pos: Pos) -> u32 {
    let Some(state) = level.block_state(host, pos) else { return 0 };
    let states = host.block_states();
    if let Some(d) = states.light_dampening(state) {
        u32::from(d)
    } else if states.is_solid_render(state).unwrap_or(false) {
        15
    } else if states.propagates_skylight_down(state).unwrap_or(true) {
        0
    } else {
        1
    }
}

/// CableBusContainer.getLightValue: the brightest part's light. A reporting part gives its light while powered, less
/// what the block in front of it takes (AbstractReportingPart.blockLight).
fn light_of(host: &dyn Host, level: LevelRef, dim: &'static str, pos: Pos, c: &Cell) -> u32 {
    (0..6)
        .filter_map(|s| {
            let emit = reporting_light(c.parts[s].as_deref()?)?;
            crate::net::device_state(dim, hosted(pos, s)).1.then(|| emit.saturating_sub(light_block(host, level, add(pos, SIDES[s]))))
        })
        .max()
        .unwrap_or(0)
}

/// Cells whose looks, shapes and light are to be worked out again at the level's tick end (`refresh`).
static REFRESH: Mutex<Vec<(&'static str, Pos)>> = Mutex::new(Vec::new());

/// What each cell last published: its cell, arms and light (a publish is skipped when they are the same).
type Published = HashMap<(&'static str, Pos), (Cell, u32, u32)>;
static PUBLISHED: Mutex<Option<Published>> = Mutex::new(None);

fn with_published<R>(f: impl FnOnce(&mut Published) -> R) -> R {
    let mut g = PUBLISHED.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// Queues `pos` for `refresh` at the level's tick end.
pub(crate) fn queue_refresh(dim: &'static str, pos: Pos) {
    let mut g = REFRESH.lock().unwrap_or_else(|e| e.into_inner());
    if g.len() < 1 << 16 {
        g.push((dim, pos));
    }
}

/// A block at `pos` changed: the cell there (if it is one) and the cells around it work out their arms again.
pub(crate) fn note_neighbours(dim: &'static str, pos: Pos) {
    queue_refresh(dim, pos);
    for d in SIDES {
        queue_refresh(dim, [pos[0] + d[0], pos[1] + d[1], pos[2] + d[2]]);
    }
}

/// A cable bus's looks (its arms and each side's channels: CablePart.getChannelsOnSide, 6 bits a side), light and
/// shapes from what it holds and what is around it, each written only when it changed (a write reaches clients).
pub(crate) fn refresh(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    note_bus_key(&*host);
    if level.block(&*host, pos).and_then(|b| b.id(&*host).map(str::to_owned)).as_deref() != Some(CABLE_BUS) {
        return;
    }
    let Some(be) = host.block_entity(level, pos) else { return };
    let Some(mut nbt) = be.data(&*host) else { return };
    let c = read_cell(&nbt);
    if c.cable.is_empty() {
        return;
    }
    let dim = host.dimension();
    with_cells(|t| t.insert((dim, pos), c.clone()));
    // A cell whose last part went has no tick left to say it no longer climbs.
    crate::misc_blocks::note_cell(false, dim, pos, &c.parts);
    let arms = arms_at(&*host, level, pos, &c);
    let mut looks = match nbt.get(&java("looks")) {
        Some(Tag::Compound(l)) => l.clone(),
        _ => Compound::new(),
    };
    looks.insert(java("arms"), Tag::Long(i64::from(arms)));
    let ch = crate::net::side_channels_at(dim, pos);
    looks.insert(java("ch"), Tag::Long((0..6).fold(0i64, |m, s| m | i64::from(ch[s].min(63)) << (6 * s))));
    if set_looks(&mut nbt, looks) && be.replace_data(host, nbt).is_ok() {
        crate::storage::with_store(|s| s.syncs.insert((dim, pos)));
    }
    let light = light_of(&*host, level, dim, pos, &c);
    if with_published(|p| p.get(&(dim, pos)) == Some(&(c.clone(), arms, light))) {
        return;
    }
    let now: u32 = level.block_property(&*host, pos, "light_level").and_then(|l| l.parse().ok()).unwrap_or(0);
    if now != light {
        crate::util::set_prop(host, pos, "light_level", &light.to_string(), 3);
        crate::storage::with_store(|s| s.syncs.insert((dim, pos)));
    }
    // Published after the light: a block change drops what a block entity published.
    let Some(be) = host.block_entity(level, pos) else { return };
    match be.set_shapes(host, Some(shapes_of(&c, arms, false))) {
        Ok(_) => {
            note_item_shapes(false, dim, pos, &c, arms);
            with_published(|p| p.insert((dim, pos), (c, arms, light)));
        }
        Err(e) => debug(&format!("bus: {pos:?} shapes refused: {e:?}")),
    }
}

/// The refreshes queued for this level, each position once.
fn refresh_queued(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str) {
    let todo: Vec<Pos> = {
        let mut g = REFRESH.lock().unwrap_or_else(|e| e.into_inner());
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *g).into_iter().partition(|r| r.0 == dim);
        *g = rest;
        let mut seen = std::collections::HashSet::new();
        here.into_iter().map(|r| r.1).filter(|p| seen.insert(*p)).collect()
    };
    for pos in todo {
        refresh(host, level, pos);
    }
}

/// After a network rebuild: every cable it walked shows its new channels and arms (`net::apply_looks`).
pub(crate) fn after_rebuild(host: &mut dyn ServerHost, level: LevelRef, cables: &[Pos]) {
    for p in cables {
        refresh(host, level, *p);
    }
}

// ---- Item entities' collision (CableBusContainer.getCollisionShape with `forItemEntity`)

/// The item-entity collision boxes of the cells with a facade, by side (client or not) and position, with their
/// dimension. `collision_shape` is told no dimension: a position held by such cells in two dimensions at once answers
/// nothing (the published shape stands).
type ItemShapes = HashMap<(bool, Pos), Vec<(String, Vec<[f64; 6]>)>>;
static ITEM_SHAPES: Mutex<Option<ItemShapes>> = Mutex::new(None);

fn note_item_shapes(client: bool, dim: &str, pos: Pos, c: &Cell, arms: u32) {
    let key = (client, pos);
    let mut g = ITEM_SHAPES.lock().unwrap_or_else(|e| e.into_inner());
    let t = g.get_or_insert_with(HashMap::new);
    let list = t.entry(key).or_default();
    list.retain(|(d, _)| d != dim);
    if c.facades.iter().any(Option::is_some) {
        list.push((dim.to_owned(), shapes_of(c, arms, true).collision));
    }
    if list.is_empty() {
        t.remove(&key);
    }
}

fn drop_item_shapes(client: bool) {
    if let Some(t) = ITEM_SHAPES.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        t.retain(|(side, _), _| *side != client);
    }
}

/// `collision_shape` on a cable bus: an item entity meets Java's thinner facades.
pub(crate) fn item_collision(client: bool, pos: Pos, state: BlockState, query: &CollisionQuery) -> Option<VoxelShape> {
    if query.kind() != CollisionEntityKind::Item || CABLE_BUS_KEY.get() != Some(&state.block()) {
        return None;
    }
    let g = ITEM_SHAPES.lock().unwrap_or_else(|e| e.into_inner());
    let list = g.as_ref()?.get(&(client, pos))?;
    let boxes = match query.dimension() {
        // sunrise#6133: the query's level, as vanilla's getCollisionShape has it.
        Some(dim) => &list.iter().find(|(d, _)| d == dim)?.1,
        // No dimension: only an unambiguous position answers (the published shape stands otherwise).
        None => match list.as_slice() {
            [(_, boxes)] => boxes,
            _ => return None,
        },
    };
    VoxelShape::try_from_boxes(boxes).ok()
}

/// Menus to open at the tick's end: dimension, player, cell, side, part.
static PENDING: Mutex<Vec<(&'static str, u128, Pos, usize, String)>> = Mutex::new(Vec::new());

fn open_pending(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str) {
    let todo: Vec<_> = {
        let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *g).into_iter().partition(|p| p.0 == dim);
        *g = rest;
        here
    };
    for (_, player, pos, side, id) in todo {
        // Still that part there.
        if cell(&*host, level, pos).and_then(|c| c.parts[side].clone()).as_deref() != Some(id.as_str()) {
            continue;
        }
        let (Some(p), Some(entity)) = (host.player(player), host.block_entity(level, pos)) else { continue };
        if matches!(p.open_menu(host, entity), Ok(true)) {
            let window = p.container_menu(&*host).and_then(|m| m.container_id(&*host));
            crate::storage::opened(player, window, dim, hosted(pos, side), &id, false);
            crate::parts::opened(player);
            debug(&format!("bus: {id} screen on {} of {pos:?} (window {window:?})", SIDE_NAMES[side]));
        }
    }
}

pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = host.dimension();
    resync_queued(host, level, dim);
    open_pending(host, level, dim);
    migrate_queued(host, level, dim);
    refresh_queued(host, level, dim);
    removed_drops(host, level, dim);
}

/// Whether a cable bus's saved compound holds no part: its tick has nothing to run (its arms, channels, shapes and
/// light follow events: `refresh`). Read from the compound in place, before any field is copied.
pub(crate) fn idle(nbt: &Compound) -> bool {
    static KEYS: std::sync::OnceLock<[JavaString; 6]> = std::sync::OnceLock::new();
    KEYS.get_or_init(|| std::array::from_fn(|s| java(&part_key(s))))
        .iter().all(|key| !nbt.contains_key(key))
}

// ---- The cell's tick: each part's logic on its own fields

pub(crate) fn tick(host: &mut dyn ServerHost, pos: Pos, fields: &mut Fields) {
    let Some(level) = here(&*host) else { return };
    let dim = host.dimension();
    let read_span = crate::perf::sub("bus.read");
    let c = read_cell(&fields.nbt);
    if c.cable.is_empty() {
        return;
    }
    with_cells(|t| t.insert((dim, pos), c.clone()));
    drop(read_span);
    // [blocks] A cable anchor on a side makes the cell climbable (`misc_blocks::is_ladder`).
    crate::misc_blocks::note_cell(false, dim, pos, &c.parts);
    let mut looks = Compound::new();
    for s in 0..6 {
        let Some(id) = c.parts[s].clone() else { continue };
        let vpos = hosted(pos, s);
        let side_span = crate::perf::sub("bus.side_fields");
        let mut f = side_fields(fields, s);
        drop(side_span);
        crate::devices::run_device(host, vpos, &id, &mut f);
        let put_span = crate::perf::sub("bus.put_side");
        put_side(fields, s, f);
        drop(put_span);
        let (_, mut online, mut active) = crate::net::device_state(dim, vpos);
        // [blocks] A toggle bus that is off shows off (ToggleBusPart.getStaticModels).
        if crate::links::is_toggle(&id) && !crate::links::toggle_enabled(dim, vpos) {
            (online, active) = (false, false);
        }
        looks.insert(java(&format!("l{s}")), Tag::String(java(&format!("{}{}", u8::from(online), u8::from(active)))));
    }
    // The arms: a neighbour it joins (as a cable's), or a part's back.
    // The arms and light read the neighbours: kept while no AE2 block changed and no network was worked out again
    // (`net::generation`), read again at least every 4 ticks for what neither tells (a light P2P's far side).
    let tick = crate::net::with_net(dim, |n| n.tick);
    let generation = crate::net::generation();
    let cached = with_look_cache(|m| {
        m.get(&(dim, pos)).filter(|l| l.generation == generation && tick.wrapping_sub(l.tick) < 4 && l.cell == c).map(|l| (l.arms, l.light))
    });
    let arms_span = crate::perf::sub("bus.arms");
    let arms = cached.map_or_else(|| arms_at(&*host, level, pos, &c), |(a, _)| a);
    drop(arms_span);
    looks.insert(java("arms"), Tag::Long(i64::from(arms)));
    // Each side's channels (CablePart.getChannelsOnSide, 6 bits a side): the smart cable's lights on that arm.
    let ch = crate::net::side_channels_at(dim, pos);
    looks.insert(java("ch"), Tag::Long((0..6).fold(0i64, |m, s| m | i64::from(ch[s].min(63)) << (6 * s))));
    // fixF: what a block entity's tick writes reaches clients only with its block's next change or a sync
    // (`block_entity_tick`: "when its chunk is sent or its block changes"). The looks changed here a tick after the
    // network's rebuild, whose block changes had sent the old ones: each change showed the one before. Sent now.
    if set_looks(&mut fields.nbt, looks) {
        crate::storage::with_store(|s| s.syncs.insert((dim, pos)));
    }
    // Its light and shapes follow its parts and arms (`refresh`, at the tick's end: a block entity's tick doesn't
    // change its own block).
    let light_span = crate::perf::sub("bus.light");
    let light = cached.map_or_else(|| light_of(&*host, level, dim, pos, &c), |(_, l)| l);
    drop(light_span);
    if cached.is_none() {
        with_look_cache(|m| {
            if m.len() > 1 << 16 {
                m.clear();
            }
            m.insert((dim, pos), LookCache { generation, tick, cell: c.clone(), arms, light });
        });
    }
    if !with_published(|p| p.get(&(dim, pos)).is_some_and(|(pc, pa, pl)| *pc == c && *pa == arms && *pl == light)) {
        queue_refresh(dim, pos);
    }
    // What its slots hold, for drops if it is removed some other way (an explosion, a command).
    let _kept_span = crate::perf::sub("bus.kept");
    with_kept(|k| {
        if k.get(&(dim, pos)) != Some(&fields.items) {
            k.insert((dim, pos), fields.items.clone());
        }
    });
}

/// fixF: the cell's looks (each part's lights, the arms, each side's channels) into its saved compound: whether they
/// changed (and clients need them: `tick` syncs the block entity then).
fn set_looks(nbt: &mut Compound, looks: Compound) -> bool {
    let looks = Tag::Compound(looks);
    if nbt.get(&java("looks")) == Some(&looks) {
        return false;
    }
    nbt.insert(java("looks"), looks);
    true
}

static KEPT: Mutex<Option<HashMap<(&'static str, Pos), Vec<Option<ItemStack>>>>> = Mutex::new(None);

struct LookCache {
    generation: u64,
    tick: u64,
    cell: Cell,
    arms: u32,
    light: u32,
}

static LOOK_CACHE: Mutex<Option<HashMap<(&'static str, Pos), LookCache>>> = Mutex::new(None);

fn with_look_cache<R>(f: impl FnOnce(&mut HashMap<(&'static str, Pos), LookCache>) -> R) -> R {
    let mut g = LOOK_CACHE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn with_kept<R>(f: impl FnOnce(&mut HashMap<(&'static str, Pos), Vec<Option<ItemStack>>>) -> R) -> R {
    let mut g = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

/// Cells gone other than by a player (`block_changed` from a cell to anything else).
static REMOVED: Mutex<Vec<(&'static str, Pos)>> = Mutex::new(Vec::new());

pub(crate) fn note_changed(dim: &'static str, pos: Pos, old: &str, new: &str) {
    if is_cell_block(old) && !is_cell_block(new) {
        REMOVED.lock().unwrap_or_else(|e| e.into_inner()).push((dim, pos));
    }
    // A new block there has published nothing yet.
    if old != new {
        with_published(|p| p.remove(&(dim, pos)));
        if let Some(t) = ITEM_SHAPES.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
            && let Some(list) = t.get_mut(&(false, pos))
        {
            list.retain(|(d, _)| d != dim);
        }
    }
    // The cells there and beside it work out their arms again (CableBusBlock.neighborChanged).
    note_neighbours(dim, pos);
}

/// A cell removed by an explosion or a command drops its cable, parts (with their slots) and facades, as
/// CableBusBlock's drops; a player's break has taken its cell out of the table already.
fn removed_drops(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str) {
    let todo: Vec<Pos> = {
        let mut g = REMOVED.lock().unwrap_or_else(|e| e.into_inner());
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *g).into_iter().partition(|r| r.0 == dim);
        *g = rest;
        here.into_iter().map(|r| r.1).collect()
    };
    for pos in todo {
        if level.block(&*host, pos).is_some_and(|b| is_cell_block(b.id(&*host).unwrap_or_default())) {
            continue;
        }
        let Some(c) = with_cells(|t| t.remove(&(dim, pos))) else { continue };
        let slots = with_kept(|k| k.remove(&(dim, pos))).unwrap_or_default();
        let mut drops: Vec<ItemStack> = crate::cells::new_stack(&*host, &c.cable, 1).into_iter().collect();
        for s in 0..6 {
            if let Some(id) = &c.parts[s] {
                drops.extend(crate::cells::new_stack(&*host, id, 1));
                drops.extend(slots.iter().skip(s * SLOTS).take(SLOTS).flatten().cloned());
            }
            if let Some(f) = &c.facades[s] {
                drops.extend(facade_item(&*host, f));
            }
        }
        debug(&format!("bus: {pos:?} removed, {} drops", drops.len()));
        for d in drops {
            drop_at(host, level, pos, d);
        }
        crate::net::mark_dirty(dim);
    }
}

/// What clients draw: the cable, its arms, each part with its look, the facades.
pub(crate) fn update_tag(nbt: &Compound) -> Compound {
    let mut out = Compound::new();
    for k in ["cable", "looks"] {
        if let Some(t) = nbt.get(&java(k)) {
            out.insert(java(k), t.clone());
        }
    }
    let c = read_cell(nbt);
    for s in 0..6 {
        if let Some(id) = &c.parts[s] {
            out.insert(java(&part_key(s)), Tag::String(java(id)));
            // [blocks] A monitor's screen (`monitors::update_tag`).
            if crate::monitors::is_monitor(id)
                && let Some(Tag::Compound(p)) = nbt.get(&java(&part_key(s)))
                && let Some(m) = crate::monitors::update_tag(p)
            {
                out.insert(java(&format!("m{s}")), Tag::Compound(m));
            }
        }
        if let Some(f) = &c.facades[s] {
            out.insert(java(&format!("f{s}")), Tag::String(java(f)));
        }
    }
    out
}

// ---- Placing parts and facades (PartPlacement, FacadeItem)

/// A part or a facade used on a cable or a cell goes onto the clicked side, if that side is free. Otherwise the old
/// way (a block of its own beside).
/// Where `place` puts a part or facade (read on either side): not sneaking, on a cable bus's clicked side that is free
/// for it (a facade needs no facade there, a part no part). The cell as it is, the side, and a facade's block.
fn place_target(host: &dyn Host, level: LevelRef, stack: &ItemStack, click: &BlockClick<'_>) -> Option<(Pos, Cell, usize, Option<String>)> {
    if sneaking(host, click.player) {
        return None;
    }
    let item = crate::cells::sid(stack);
    let facade = if item == "ae2:facade" {
        let block = crate::cells::custom_data(stack).and_then(|d| str_of(d.get(&java("item"))))?;
        host.block_state_id(&block)?;
        Some(block)
    } else {
        None
    };
    if facade.is_none() && !hostable(item) {
        return None;
    }
    let side = side_of(click.hit.face)?;
    // A cable bus's side free for it (a twin not converted yet waits for its conversion: `migrate`); a click on a
    // part's own face or a facade finds that side taken (a facade only needs no facade there).
    let free_on = |pos: Pos, side: usize| -> Option<Cell> {
        let id = level.block(host, pos).and_then(|b| b.id(host).map(str::to_owned)).unwrap_or_default();
        if id != CABLE_BUS {
            return None;
        }
        let c = cell(host, level, pos)?;
        let taken = if facade.is_some() { c.facades[side].is_some() } else { c.parts[side].is_some() };
        (!taken).then_some(c)
    };
    // PartPlacement.getPartPlacement: the clicked block's side, else the side of the block in front that faces it.
    let pos = click.pos;
    if let Some(c) = free_on(pos, side) {
        return Some((pos, c, side, facade));
    }
    let f = click.hit.face;
    let front = [pos[0] + f[0], pos[1] + f[1], pos[2] + f[2]];
    let c = free_on(front, side ^ 1)?;
    Some((front, c, side ^ 1, facade))
}

/// The client's answer to a part or facade used on a block (`place`'s, read only): taken where the server places it,
/// so the part's own block item is never predicted placed there.
pub(crate) fn place_predicted(host: &dyn Host, stack: &ItemStack, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(host)?;
    place_target(host, level, stack, click).map(|_| InteractionResult::Success)
}

pub(crate) fn place(host: &mut dyn ServerHost, stack: &ItemStack, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(&*host)?;
    let player = host.player(click.player)?;
    let e = player.entity();
    let (pos, mut c, side, facade) = place_target(&*host, level, stack, click)?;
    let item = crate::cells::sid(stack).to_owned();
    match &facade {
        Some(f) => c.facades[side] = Some(f.clone()),
        None => c.parts[side] = Some(item.clone()),
    }
    let be = host.block_entity(level, pos)?;
    let mut nbt = be.data(&*host).unwrap_or_default();
    write_cell(&mut nbt, &c);
    // A hosted plane keeps its owner (the placing player), and an annihilation plane its item's enchantments, on its
    // own part's nbt.
    if (item == "ae2:annihilation_plane" || item == "ae2:formation_plane")
        && let Some(Tag::Compound(mut p)) = nbt.get(&java(&part_key(side))).cloned()
    {
        let mut own = match p.get(&java("nbt")) {
            Some(Tag::Compound(n)) => n.clone(),
            _ => Compound::new(),
        };
        if item == "ae2:annihilation_plane"
            && let Some(comps) = crate::planes::components_of(&*host, stack)
        {
            own.insert(java("hz_item_components"), Tag::Compound(comps));
        }
        if let Some(u) = e.uuid(host) {
            crate::planes::set_owner(&mut own, u);
        }
        p.insert(java("nbt"), Tag::Compound(own));
        nbt.insert(java(&part_key(side)), Tag::Compound(p));
    }
    let _ = be.replace_data(host, nbt);
    let dim = host.dimension();
    with_cells(|t| t.insert((dim, pos), c.clone()));
    if !player.is_creative(&*host).unwrap_or(false) {
        let left = stack.count().saturating_sub(1);
        let _ = LivingRef::new(e).set_hand_item(host, click.hand, if left == 0 { None } else { crate::cells::with_count(stack, left) });
    }
    crate::net::mark_dirty(dim);
    // Its shapes and arms, and its neighbours' (a side with a part joins nothing beside).
    note_neighbours(dim, pos);
    // polish: PartPlacement's place sound.
    crate::effects::part_placed(host, pos);
    debug(&format!("bus: {item} on {} of {pos:?}{}", SIDE_NAMES[side], facade.map(|f| format!(" ({f})")).unwrap_or_default()));
    Some(InteractionResult::SuccessServer)
}

// ---- Cables (ColoredPartItem, PartItem.useOn, PartPlacement.placePart): a cable item places a cable bus

fn is_replaceable(host: &dyn ServerHost, level: LevelRef, pos: Pos) -> bool {
    level.block_state(host, pos).and_then(|s| host.block_states().replaceable(s)).unwrap_or(false)
}

/// A cable bus block (its block entity empty) in the replaceable, unobstructed block at `at`; false leaves it alone.
fn set_new_bus(host: &mut dyn ServerHost, level: LevelRef, at: Pos) -> bool {
    if !is_replaceable(&*host, level, at) {
        return false;
    }
    // CableBusBlock.getStateForPlacement: waterlogged in a water source.
    let water = level.block_state(&*host, at).and_then(|s| host.block_state_string(s)).is_some_and(|s| s == "minecraft:water[level=0]");
    let Some(state) = host.block_state_id(&format!("{CABLE_BUS}[light_level=0,waterlogged={water}]")) else { return false };
    // Java's BlockItem.canPlace (level.isUnobstructed): no cable into an entity standing there.
    if matches!(level.is_unobstructed(&*host, at, state), Ok(false)) {
        return false;
    }
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    matches!(level.set_block(host, at, state, flags), Ok(true))
}

/// A cable item used on a block (PartItem.useOn, after the block's own use): a new cable bus holding that cable, in
/// the clicked block when it can be replaced, else in the one beside it on the clicked face
/// (PartPlacement.getPartPlacement; PartHelper.canPlacePartHost). None when neither can take it.
pub(crate) fn place_cable(host: &mut dyn ServerHost, stack: &ItemStack, player: u128, hand: Hand, pos: Pos, face: Pos) -> Option<InteractionResult> {
    let level = here(&*host)?;
    let cable = crate::cells::sid(stack).to_owned();
    crate::net::cable(&cable)?;
    let at = if is_replaceable(&*host, level, pos) { pos } else { add(pos, face) };
    if !set_new_bus(host, level, at) {
        return None;
    }
    let c = Cell { cable: cable.clone(), ..Cell::default() };
    let mut nbt = Compound::new();
    write_cell(&mut nbt, &c);
    if let Some(be) = host.block_entity(level, at) {
        let _ = be.replace_data(host, nbt);
    }
    let dim = host.dimension();
    with_cells(|t| t.insert((dim, at), c));
    refresh(host, level, at);
    note_neighbours(dim, at);
    crate::net::mark_dirty(dim);
    // PartPlacement.placePart: the cable bus's (glass) place sound, at (volume + 1) / 2 and pitch * 0.8.
    crate::effects::sound_at(host, at, "minecraft:block.glass.place", 1.0, 0.8);
    if let Some(p) = host.player(player)
        && !p.is_creative(&*host).unwrap_or(false)
    {
        let left = stack.count().saturating_sub(1);
        let _ = LivingRef::new(p.entity()).set_hand_item(host, hand, if left == 0 { None } else { crate::cells::with_count(stack, left) });
    }
    debug(&format!("bus: {cable} placed at {at:?}"));
    Some(InteractionResult::SuccessServer)
}

/// CableBusBlock.getCloneItemStack: what the player aims at on a cell (its outline: a part, a facade, the cable).
pub(crate) fn picked_stack(host: &dyn Host, pos: Pos, player: u128) -> Option<ItemStack> {
    let level = here(host)?;
    let c = cell(host, level, pos)?;
    match told_aim(player, host.dimension()) {
        Some((p, w)) if p == pos && w < 6 => crate::cells::new_stack(host, c.parts[w].as_deref()?, 1),
        Some((p, w)) if p == pos && (6..12).contains(&w) => facade_item(host, c.facades[w - 6].as_deref()?),
        _ => crate::cells::new_stack(host, &c.cable, 1),
    }
}

// ---- Worlds saved before W1: their cable blocks and twins become cable buses after their chunk loads

/// What a block of a world saved before W1 becomes (none for a block that stays).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Legacy {
    /// A plain cable block (`ae2:fluix_glass_cable`) or its old stand-in (`ae2:hz_fcable_fluix_glass_cable`): a cable
    /// bus holding that cable.
    Cable(String),
    /// A shape or light twin (`hz_fcb*`, `hz_fcl*`): a cable bus with the same compound (the layout is unchanged).
    Cell,
    /// A paint block's lit twin (`hz_paint_lit1`, `hz_paint_lit2`): paint at that `light_level`.
    Paint(u8),
    /// An illuminated panel's lit twin: the panel's own block, its state kept.
    Panel(&'static str),
}

pub(crate) fn legacy_of(id: &str) -> Option<Legacy> {
    if is_legacy_cell(id) {
        return Some(Legacy::Cell);
    }
    if let Some(rest) = id.strip_prefix("ae2:hz_fcable_") {
        let cable = format!("ae2:{rest}");
        return crate::net::cable(&cable).is_some().then_some(Legacy::Cable(cable));
    }
    match id {
        "ae2:hz_paint_lit1" => return Some(Legacy::Paint(1)),
        "ae2:hz_paint_lit2" => return Some(Legacy::Paint(2)),
        "ae2:hz_monitor_lit" => return Some(Legacy::Panel("ae2:monitor")),
        "ae2:hz_semi_dark_monitor_lit" => return Some(Legacy::Panel("ae2:semi_dark_monitor")),
        "ae2:hz_dark_monitor_lit" => return Some(Legacy::Panel("ae2:dark_monitor")),
        _ => {}
    }
    (!id.starts_with("ae2:hz_") && crate::net::cable(id).is_some()).then(|| Legacy::Cable(id.to_owned()))
}

/// The new block state (as a state string) and block entity compound of a legacy block, from its state string and
/// its compound (an old cable block's is empty, a smart cable's held only its lights).
pub(crate) fn migrate_target(legacy: &Legacy, state: &str, nbt: &Compound) -> (String, Compound) {
    let props = state.split_once('[').map(|(_, p)| p.trim_end_matches(']')).unwrap_or("");
    let waterlogged = props.split(',').any(|p| p == "waterlogged=true");
    let bus = format!("{CABLE_BUS}[light_level=0,waterlogged={waterlogged}]");
    match legacy {
        Legacy::Cable(cable) => {
            let mut out = Compound::new();
            write_cell(&mut out, &Cell { cable: cable.clone(), ..Cell::default() });
            (bus, out)
        }
        Legacy::Cell => (bus, nbt.clone()),
        Legacy::Paint(n) => (format!("{}[light_level={n}]", crate::paint::PAINT), nbt.clone()),
        Legacy::Panel(to) => (if props.is_empty() { (*to).to_owned() } else { format!("{to}[{props}]") }, nbt.clone()),
    }
}

/// Blocks whose block entity loaded (a legacy block to convert, a cable bus to read into the table), by level and
/// position; and chunks to look through for the old cables that had no block entity.
static MIGRATE: Mutex<Vec<(LevelRef, Pos)>> = Mutex::new(Vec::new());
static MIGRATE_CHUNKS: Mutex<Vec<(String, [i32; 2])>> = Mutex::new(Vec::new());

/// `block_entity_load_additional` of one of AE2's block entities: a legacy block's is queued for conversion.
pub(crate) fn note_loaded(level: LevelRef, pos: Pos, block: &str) {
    // A cable bus's cell is read into the table (`cell`) at the tick's end: what an explosion or a command that
    // removes it drops (`removed_drops`), as a plain cable never ticks.
    if legacy_of(block).is_some() || block == CABLE_BUS {
        let mut g = MIGRATE.lock().unwrap_or_else(|e| e.into_inner());
        if g.len() < 1 << 20 {
            g.push((level, pos));
        }
    }
}

/// `chunk_load`: the chunk is looked through at the level's tick end for the old cable blocks that have no block
/// entity (glass, covered and dense covered).
pub(crate) fn note_chunk(dimension: &str, chunk: [i32; 2]) {
    let mut g = MIGRATE_CHUNKS.lock().unwrap_or_else(|e| e.into_inner());
    if g.len() < 1 << 16 {
        g.push((dimension.to_owned(), chunk));
    }
}

/// The old cable blocks without a block entity (every cable but the smart ones).
fn plain_cable_blocks() -> Vec<String> {
    let mut out = Vec::new();
    for color in CABLE_COLORS {
        for kind in ["glass_cable", "covered_cable", "covered_dense_cable"] {
            out.push(format!("ae2:{color}_{kind}"));
        }
    }
    out
}

fn migrate_queued(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str) {
    let chunks: Vec<[i32; 2]> = {
        let mut g = MIGRATE_CHUNKS.lock().unwrap_or_else(|e| e.into_inner());
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *g).into_iter().partition(|c| c.0 == dim);
        *g = rest;
        here.into_iter().map(|c| c.1).collect()
    };
    let mut todo: Vec<Pos> = Vec::new();
    if !chunks.is_empty() {
        let keys: Vec<BlockKey> = plain_cable_blocks().iter().filter_map(|b| host.block_state_id(b).map(|s| s.block())).collect();
        for c in chunks {
            find_in_chunk(&*host, level, c, &keys, &mut todo);
        }
    }
    {
        let mut g = MIGRATE.lock().unwrap_or_else(|e| e.into_inner());
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *g).into_iter().partition(|m| m.0 == level);
        *g = rest;
        todo.extend(here.into_iter().map(|m| m.1));
    }
    for pos in todo {
        if level.block(&*host, pos).and_then(|b| b.id(&*host).map(str::to_owned)).as_deref() == Some(CABLE_BUS) {
            let _ = cell(&*host, level, pos);
        } else {
            migrate(host, level, pos);
        }
    }
}

/// The old plain cables in a loaded chunk: only the sections whose palette may hold one are read.
fn find_in_chunk(host: &dyn ServerHost, level: LevelRef, chunk: [i32; 2], keys: &[BlockKey], out: &mut Vec<Pos>) {
    let Some(c) = host.chunk(level, chunk) else { return };
    let mut sections: Vec<i32> = keys.iter().filter_map(|k| c.sections_with_block(host, *k)).flatten().collect();
    if sections.is_empty() {
        return;
    }
    sections.sort_unstable();
    sections.dedup();
    let Some(snap) = c.snapshot(host) else { return };
    for i in 0..snap.section_count() {
        let Some(sec) = snap.section(i) else { continue };
        if !sections.contains(&sec.section_y()) || sec.is_empty() {
            continue;
        }
        for y in 0..16u8 {
            for z in 0..16u8 {
                for x in 0..16u8 {
                    if sec.block_state(x, y, z).is_some_and(|s| keys.contains(&s.block())) {
                        out.push([chunk[0] * 16 + i32::from(x), sec.section_y() * 16 + i32::from(y), chunk[1] * 16 + i32::from(z)]);
                    }
                }
            }
        }
    }
}

/// Converts the legacy block at `pos` (if it is still one): its data, slots and menu data are kept across the new
/// block, as the twins' own switches kept them.
fn migrate(host: &mut dyn ServerHost, level: LevelRef, pos: Pos) {
    let Some(old) = level.block_state(&*host, pos) else { return };
    let Some(state) = host.block_state_string(old) else { return };
    let id = state.split('[').next().unwrap_or("").to_owned();
    let Some(legacy) = legacy_of(&id) else { return };
    let be = host.block_entity(level, pos);
    let nbt = be.and_then(|b| b.data(&*host)).unwrap_or_default();
    let (items, data): (Vec<Option<ItemStack>>, Vec<i32>) = match (be, &legacy) {
        (Some(b), Legacy::Cell | Legacy::Paint(_) | Legacy::Panel(_)) => {
            let n = if legacy == Legacy::Cell { 6 * SLOTS } else { crate::Mod::container_of(&id).map_or(0, |c| c.slots) };
            ((0..n).map(|i| b.item_slot(&*host, i as u32).ok().flatten()).collect(), b.data_slots(&*host).unwrap_or_default())
        }
        _ => (Vec::new(), Vec::new()),
    };
    let (to, new_nbt) = migrate_target(&legacy, &state, &nbt);
    let Some(new) = host.block_state_id(&to).or_else(|| host.block_state_id(to.split('[').next().unwrap_or(""))) else {
        debug(&format!("bus: {id} at {pos:?}: no {to}"));
        return;
    };
    let dim = host.dimension();
    with_cells(|t| t.remove(&(dim, pos)));
    // Nothing dropped, the neighbours told (the cable's shape changes for fences, walls and fluids beside it).
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS | BlockUpdateFlags::SUPPRESS_DROPS;
    if !matches!(level.set_block(host, pos, new, flags), Ok(true)) {
        return;
    }
    restore(host, level, pos, new_nbt, items, data);
    if to.starts_with(CABLE_BUS) {
        refresh(host, level, pos);
        crate::net::mark_dirty(dim);
    }
    debug(&format!("bus: converted {state} at {pos:?} to {to}"));
}

/// A block entity's data, slots and menu data put back after its block was replaced.
fn restore(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, nbt: Compound, items: Vec<Option<ItemStack>>, data: Vec<i32>) {
    let Some(be) = host.block_entity(level, pos) else { return };
    let _ = be.replace_data(host, nbt);
    for (i, it) in items.into_iter().enumerate() {
        if it.is_some() {
            let _ = host.transaction(|host, tx| be.set_item_slot(host, tx, i as u32, it.clone()).map_err(|_| ()));
        }
    }
    if !data.is_empty() {
        let _ = be.set_data_slots(host, data);
    }
}

/// fixC: a part's own block placed against a block (PartPlacement.getPartPlacement: the part goes on the side of the
/// new spot toward the clicked block, so it faces it). The block's template (the shulker box) faces it out of the
/// clicked face instead: a storage bus on a barrel's top had its back on the barrel and its front in the air.
/// - Buses, planes, tunnels, toggle buses and the quartz fiber lie on their front (`model_near` 0): they now face the
///   clicked block, their model against it, their back (where a cable joins) away from it.
/// - Displays (terminals, monitors, level emitters, the cable interface, pattern provider and energy acceptor, the
///   cable anchor) lie on their back. fixG: they face the clicked block too (a pattern provider pushes into it, as in
///   AE2), with `x_front` set: their blockstate then draws the model against that block, its screen to the player
///   (the back-lying model turned as for the opposite facing). Blocks placed before keep `x_front` false and the old
///   meaning (`facing` the screen's way, the back on the block), so they look and work as they did.
/// - Against a cable (sneaking: a part used on a cable otherwise goes onto its side, `place`): the template's facing,
///   its back on the cable, as before.
///
/// None leaves the block's own placement.
pub(crate) fn part_placement(level: &dyn LevelHost, event: &StateForPlacementEvent<'_>) -> Option<Option<BlockState>> {
    let block = level.state_block(event.state)?.to_string();
    if !hostable(&block) || block == "ae2:cable_bus" {
        return None;
    }
    // fixG: a back-lying part faces the block too, front-mounted (`x_front`, make_fork_content.py FRONT_MOUNTED).
    let front_mounted = model_near(&block) != 0.0;
    let cx = event.context;
    let (out, toward) = match cx.face {
        Direction::Down => ([0, -1, 0], "up"),
        Direction::Up => ([0, 1, 0], "down"),
        Direction::North => ([0, 0, -1], "south"),
        Direction::South => ([0, 0, 1], "north"),
        Direction::West => ([-1, 0, 0], "east"),
        _ => ([1, 0, 0], "west"),
    };
    let clicked = [cx.pos.x - out[0], cx.pos.y - out[1], cx.pos.z - out[2]];
    if let Some(on) = level.block_state(clicked).and_then(|s| level.state_block(s)).map(|b| b.to_string())
        && (crate::net::cable(&on).is_some() || is_cell_block(&on))
    {
        return None;
    }
    let state = level.state_with_property(event.state, "facing", toward)?;
    if front_mounted {
        return level.state_with_property(state, "x_front", "true").map(Some);
    }
    Some(Some(state))
}

/// A hosted part tunnel turned into another kind (its settings kept).
pub(crate) fn retype(host: &mut dyn ServerHost, level: LevelRef, vpos: Pos, to: &str) {
    let (pos, side) = host_cell(vpos);
    let Some(mut c) = cell(&*host, level, pos) else { return };
    c.parts[side] = Some(to.to_owned());
    let Some(be) = host.block_entity(level, pos) else { return };
    let mut nbt = be.data(&*host).unwrap_or_default();
    write_cell(&mut nbt, &c);
    let _ = be.replace_data(host, nbt);
    let dim = host.dimension();
    with_cells(|t| t.insert((dim, pos), c));
}

/// `cell` with its part on `side` turned into `to`: None with no part there, or already `to`.
fn swapped_part(cell: &Cell, side: usize, to: &str) -> Option<Cell> {
    let part = cell.parts.get(side)?.as_deref()?;
    if part == to {
        return None;
    }
    let mut c = cell.clone();
    c.parts[side] = Some(to.to_owned());
    Some(c)
}

/// `api::hosts::upgrade_host` on a part: the part on `side` of the cell at `pos` becomes `to`, its nbt (settings,
/// owner), slots and node staying as they are. False (world untouched) with no part on that side.
pub(crate) fn swap_part(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, side: usize, to: &str) -> bool {
    let Some(c) = cell(&*host, level, pos).and_then(|c| swapped_part(&c, side, to)) else { return false };
    let Some(be) = host.block_entity(level, pos) else { return false };
    let mut nbt = be.data(&*host).unwrap_or_default();
    write_cell(&mut nbt, &c);
    if be.replace_data(host, nbt).is_err() {
        return false;
    }
    let dim = host.dimension();
    with_cells(|t| t.insert((dim, pos), c));
    crate::storage::with_store(|s| s.syncs.insert((dim, pos)));
    crate::net::mark_dirty(dim);
    note_neighbours(dim, pos);
    true
}

/// A fluid tank with nothing in it.
fn empty_tank() -> Tag {
    let mut empty = Compound::new();
    empty.insert(java("Fluid"), Tag::String(java("minecraft:empty")));
    empty.insert(java("Amount"), Tag::Int(0));
    Tag::Compound(empty)
}

/// A side's tanks, when any holds fluid.
fn side_tanks(nbt: &Compound, side: usize) -> Option<Vec<Tag>> {
    let Some(Tag::List(all)) = nbt.get(&java("fluids")) else { return None };
    let mine: Vec<Tag> = all.iter().skip(side * TANKS).take(TANKS).cloned().collect();
    mine.iter().any(|t| matches!(t, Tag::Compound(c) if nbt_i64(c, "Amount") != 0)).then_some(mine)
}

/// Writes a side's tanks into the cell's list (the side emptied for None); a cell with no list and nothing to write
/// keeps none.
fn set_side_tanks(nbt: &mut Compound, side: usize, tanks: Option<Vec<Tag>>) {
    let mut all = match nbt.get(&java("fluids")) {
        Some(Tag::List(all)) => all.clone(),
        _ if tanks.is_none() => return,
        _ => Vec::new(),
    };
    all.resize(all.len().max(6 * TANKS), empty_tank());
    let mut mine = tanks.unwrap_or_default().into_iter();
    for i in 0..TANKS {
        all[side * TANKS + i] = mine.next().unwrap_or_else(empty_tank);
    }
    nbt.insert(java("fluids"), Tag::List(all));
}

/// A side's part nbt as `PackedPart` carries it: its own compound, with its tanks under `fluids` when they hold any.
fn pack_side_nbt(cell: &Compound, side: usize) -> Compound {
    let mut own = match cell.get(&java(&part_key(side))) {
        Some(Tag::Compound(p)) => match p.get(&java("nbt")) {
            Some(Tag::Compound(n)) => n.clone(),
            _ => Compound::new(),
        },
        _ => Compound::new(),
    };
    own.remove(&java("fluids"));
    if let Some(tanks) = side_tanks(cell, side) {
        own.insert(java("fluids"), Tag::List(tanks));
    }
    own
}

/// `pack_side_nbt`'s inverse: the cell's `p<side>` (its id already written by `write_cell`) gets the part's own nbt, the
/// cell's tanks for that side the packed ones (emptied without any).
fn unpack_side_nbt(cell: &mut Compound, side: usize, packed: &Compound) {
    let mut own = packed.clone();
    let tanks = match own.remove(&java("fluids")) {
        Some(Tag::List(t)) => Some(t),
        _ => None,
    };
    if let Some(Tag::Compound(mut p)) = cell.get(&java(&part_key(side))).cloned() {
        p.insert(java("nbt"), Tag::Compound(own));
        cell.insert(java(&part_key(side)), Tag::Compound(p));
    }
    set_side_tanks(cell, side, tanks);
}

/// Whether a cell holds nothing any more: no cable, part or facade (a bare cable bus a part was put on in the air).
fn is_bare(c: &Cell) -> bool {
    c.cable.is_empty() && c.parts.iter().all(Option::is_none) && c.facades.iter().all(Option::is_none)
}

/// The cable bus at `pos` (not a twin awaiting its conversion).
fn bus_cell(host: &dyn Host, level: LevelRef, pos: Pos) -> Option<Cell> {
    level.block(host, pos).and_then(|b| b.id(host).map(|id| id == CABLE_BUS))?.then_some(())?;
    cell(host, level, pos)
}

/// Writes a part side's slots (the part's `slots`, the rest of its run emptied) in one transaction.
fn write_slots(host: &mut dyn ServerHost, be: BlockEntityRef, side: usize, slots: &[Option<ItemStack>]) -> bool {
    host.transaction(|host, tx| {
        for i in 0..SLOTS {
            let stack = slots.get(i).cloned().flatten();
            be.set_item_slot(host, tx, (side * SLOTS + i) as u32, stack).map_err(|_| ())?;
        }
        Ok::<(), ()>(())
    })
    .is_ok()
}

/// What the world and the clients are told after a cell changed.
fn announce(dim: &'static str, pos: Pos) {
    crate::storage::with_store(|s| s.syncs.insert((dim, pos)));
    crate::net::mark_dirty(dim);
    note_neighbours(dim, pos);
}

/// `api::hosts::take_part`: the part on `side` of the cable bus at `pos` (id, nbt, slots) lifted out without drops,
/// its slots emptied; a bare bus (no cable, no other part or facade) goes with it. None leaves the world alone.
pub(crate) fn take_part(host: &mut dyn ServerHost, pos: Pos, side: usize) -> Option<crate::api::hosts::PackedPart> {
    let level = here(&*host)?;
    let c = bus_cell(&*host, level, pos)?;
    let id = c.parts.get(side)?.clone()?;
    let be = host.block_entity(level, pos)?;
    let mut nbt = be.data(&*host)?;
    let slots: Vec<Option<ItemStack>> = (0..SLOTS).map(|i| be.item_slot(&*host, (side * SLOTS + i) as u32).ok().flatten()).collect();
    let packed = crate::api::hosts::PackedPart { id, nbt: pack_side_nbt(&nbt, side), slots };
    let mut left = c.clone();
    left.parts[side] = None;
    let dim = host.dimension();
    if is_bare(&left) {
        // The block goes with its block entity: nothing to empty.
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS | BlockUpdateFlags::SUPPRESS_DROPS;
        let air = host.block_state_id("minecraft:air")?;
        if !matches!(level.set_block(host, pos, air, flags), Ok(true)) {
            return None;
        }
        with_cells(|t| t.remove(&(dim, pos)));
        with_kept(|k| k.remove(&(dim, pos)));
    } else {
        let old = nbt.clone();
        write_cell(&mut nbt, &left);
        set_side_tanks(&mut nbt, side, None);
        be.replace_data(host, nbt).ok()?;
        if !write_slots(host, be, side, &[]) {
            let _ = be.replace_data(host, old);
            return None;
        }
        with_cells(|t| t.insert((dim, pos), left));
        queue_resync(dim, pos);
    }
    announce(dim, pos);
    debug(&format!("bus: {} lifted off {} of {pos:?}", packed.id, SIDE_NAMES[side]));
    Some(packed)
}

/// `api::hosts::put_part`: `part` onto the free `side` of the cable bus at `pos` (a bare bus made in a replaceable
/// block of air), its nbt and slots restored. False leaves the world alone: a side taken, a part that is not hostable,
/// more slots than a side has, or nothing there to host it.
pub(crate) fn put_part(host: &mut dyn ServerHost, pos: Pos, side: usize, part: &crate::api::hosts::PackedPart) -> bool {
    if side >= 6 || !hostable(&part.id) || part.slots.len() > SLOTS {
        return false;
    }
    let Some(level) = here(&*host) else { return false };
    let dim = host.dimension();
    let existing = bus_cell(&*host, level, pos);
    let made = existing.is_none();
    let mut c = match existing {
        Some(c) if c.parts[side].is_none() => c,
        Some(_) => return false,
        None => {
            if !set_new_bus(host, level, pos) {
                return false;
            }
            Cell::default()
        }
    };
    c.parts[side] = Some(part.id.clone());
    let placed = (|| {
        let be = host.block_entity(level, pos)?;
        let old = be.data(&*host).unwrap_or_default();
        let mut nbt = old.clone();
        write_cell(&mut nbt, &c);
        unpack_side_nbt(&mut nbt, side, &part.nbt);
        be.replace_data(host, nbt).ok()?;
        if write_slots(host, be, side, &part.slots) {
            return Some(());
        }
        let _ = be.replace_data(host, old);
        None
    })()
    .is_some();
    if !placed {
        if made && let Some(air) = host.block_state_id("minecraft:air") {
            let _ = level.set_block(host, pos, air, BlockUpdateFlags::CLIENTS | BlockUpdateFlags::SUPPRESS_DROPS);
        }
        return false;
    }
    with_cells(|t| t.insert((dim, pos), c));
    if made {
        refresh(host, level, pos);
    }
    announce(dim, pos);
    debug(&format!("bus: {} put on {} of {pos:?}", part.id, SIDE_NAMES[side]));
    true
}

/// [tools] The colour applicator on a cell (CableBusBlock.recolorBlock): its cable becomes `to` (another colour of the
/// same kind). True when it changed.
pub(crate) fn recolor_cable(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, to: &str) -> bool {
    let Some(mut c) = cell(&*host, level, pos) else { return false };
    if c.cable == to || crate::net::cable(to).is_none() {
        return false;
    }
    c.cable = to.to_owned();
    let Some(be) = host.block_entity(level, pos) else { return false };
    let mut nbt = be.data(&*host).unwrap_or_default();
    write_cell(&mut nbt, &c);
    if be.replace_data(host, nbt).is_err() {
        return false;
    }
    let dim = host.dimension();
    with_cells(|t| t.insert((dim, pos), c));
    crate::net::mark_dirty(dim);
    note_neighbours(dim, pos);
    true
}

// ---- Breaking (CableBusBlock.onDestroyedByPlayer): what the crosshair is on

fn drop_at(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, stack: ItemStack) {
    let _ = level.spawn_item(host, f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5, stack, 10);
}

/// The item a facade is.
fn facade_item(host: &dyn Host, block: &str) -> Option<ItemStack> {
    let mut s = crate::cells::new_stack(host, "ae2:facade", 1)?;
    crate::cells::edit_custom_data(&mut s, |d| {
        d.insert(java("item"), Tag::String(java(block)));
    });
    Some(s)
}

/// What a part leaves: itself and what its slots hold (its cards, view cells, stored items).
fn part_drops(host: &dyn Host, level: LevelRef, pos: Pos, side: usize, id: &str) -> Vec<ItemStack> {
    let mut out: Vec<ItemStack> = crate::cells::new_stack(host, id, 1).into_iter().collect();
    // IPart.addPartDrop's exportSettings(DISMANTLE_ITEM): an annihilation plane keeps its enchantments.
    if id == "ae2:annihilation_plane"
        && let Some(item) = out.first_mut()
        && let Some(Tag::Compound(p)) = host.block_entity(level, pos).and_then(|b| b.data(host)).and_then(|n| n.get(&java(&part_key(side))).cloned())
        && let Some(Tag::Compound(own)) = p.get(&java("nbt"))
    {
        crate::planes::keep_components(item, own);
    }
    if let Some(be) = host.block_entity(level, pos) {
        out.extend((0..SLOTS).filter_map(|i| be.item_slot(host, (side * SLOTS + i) as u32).ok().flatten()));
    }
    out
}

/// `break_block` on a cell: the part or facade aimed at goes (into drops), the cell stays; the cable takes the rest.
/// True when the break is the mod's (the block stays).
pub(crate) fn break_cell(host: &mut dyn ServerHost, pos: Pos) -> bool {
    let Some(level) = here(&*host) else { return false };
    let Some(c) = cell(&*host, level, pos) else { return false };
    let Some(player) = host.players().acting_player() else { return false };
    let e = player.entity();
    let (Some(eye), Some(look)) = (e.eye_position(&*host), e.view_vector(&*host)) else { return false };
    let creative = player.is_creative(&*host).unwrap_or(false);
    let arms = host.block_entity(level, pos).and_then(|b| b.data(&*host)).and_then(|n| match n.get(&java("looks")) {
        Some(Tag::Compound(l)) => Some(nbt_i64(l, "arms") as u32),
        _ => None,
    });
    let o = [eye[0] - f64::from(pos[0]), eye[1] - f64::from(pos[1]), eye[2] - f64::from(pos[2])];
    let ray = pick_ray(&c, arms.unwrap_or(0), o, look).unwrap_or(12);
    // The player's own pick (their outline), when it names something on this cell; else the server's ray.
    let what = match told_aim(player.uuid(), host.dimension()) {
        Some((p, w)) if p == pos && (w == 12 || (w < 6 && c.parts[w].is_some()) || (6..12).contains(&w) && c.facades[w - 6].is_some()) => w,
        _ => ray,
    };
    take(host, level, pos, &c, what, None, creative)
}

/// [blocks] The part a punch on `pos` (through `face`) is on: the acting player and the side, by the player's told aim
/// (their outline), else the server's ray, else the punched face.
pub(crate) fn punched_part(host: &dyn ServerHost, level: LevelRef, pos: Pos, face: Pos) -> Option<(u128, usize)> {
    let c = cell(host, level, pos)?;
    let player = host.players().acting_player()?;
    if let Some((p, w)) = told_aim(player.uuid(), host.dimension())
        && p == pos
        && w < 6
        && c.parts[w].is_some()
    {
        return Some((player.uuid(), w));
    }
    let e = player.entity();
    if let (Some(eye), Some(look)) = (e.eye_position(host), e.view_vector(host)) {
        let o = [eye[0] - f64::from(pos[0]), eye[1] - f64::from(pos[1]), eye[2] - f64::from(pos[2])];
        if let Some(w) = pick_ray(&c, 0, o, look).filter(|w| *w < 6) {
            return Some((player.uuid(), w));
        }
    }
    let side = side_of(face)?;
    c.parts[side].as_ref()?;
    Some((player.uuid(), side))
}

/// Takes `what` off a cell (a part's side, a facade's `6 + side`, the cable 12): its drops at the cell or, for a
/// wrench, at the player's feet. True when the cell stays (the break is the mod's).
fn take(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, c: &Cell, what: usize, to: Option<[f64; 3]>, creative: bool) -> bool {
    let dim = host.dimension();
    let drop = |host: &mut dyn ServerHost, d: ItemStack| match to {
        Some(p) => {
            let _ = level.spawn_item(host, p[0], p[1], p[2], d, 0);
        }
        None => drop_at(host, level, pos, d),
    };
    let mut drops = Vec::new();
    let mut c2 = c.clone();
    if what < 6 {
        let id = c.parts[what].clone().unwrap_or_default();
        drops = part_drops(&*host, level, pos, what, &id);
        c2.parts[what] = None;
        // Its slots are emptied with it.
        if let Some(be) = host.block_entity(level, pos) {
            for i in 0..SLOTS {
                let _ = host.transaction(|host, tx| be.set_item_slot(host, tx, (what * SLOTS + i) as u32, None).map_err(|_| ()));
            }
        }
        debug(&format!("bus: broke {id} on {} of {pos:?}", SIDE_NAMES[what]));
    } else if what < 12 {
        let f = c.facades[what - 6].clone().unwrap_or_default();
        drops.extend(facade_item(&*host, &f));
        c2.facades[what - 6] = None;
        debug(&format!("bus: broke facade {f} on {} of {pos:?}", SIDE_NAMES[what - 6]));
    } else {
        // The cable: everything goes.
        drops.extend(crate::cells::new_stack(&*host, &c.cable, 1));
        for s in 0..6 {
            if let Some(id) = &c.parts[s] {
                drops.extend(part_drops(&*host, level, pos, s, id));
            }
            if let Some(f) = &c.facades[s] {
                drops.extend(facade_item(&*host, f));
            }
        }
        with_cells(|t| t.remove(&(dim, pos)));
        debug(&format!("bus: broke the cable of {pos:?}"));
        if !creative {
            for d in drops {
                drop(host, d);
            }
        }
        crate::net::mark_dirty(dim);
        if to.is_some() {
            // A wrench takes the cable too: the block goes.
            let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS | BlockUpdateFlags::SUPPRESS_DROPS;
            if let Some(air) = host.block_state_id("minecraft:air") {
                let _ = level.set_block(host, pos, air, flags);
            }
        }
        return false;
    }
    if !creative {
        for d in drops {
            drop(host, d);
        }
    }
    // What is left stays on the cable bus (with nothing left, it is a plain cable: Java's container with only its cable).
    if let Some(be) = host.block_entity(level, pos) {
        let mut nbt = be.data(&*host).unwrap_or_default();
        write_cell(&mut nbt, &c2);
        let _ = be.replace_data(host, nbt);
        with_cells(|t| t.insert((dim, pos), c2));
    }
    crate::net::mark_dirty(dim);
    note_neighbours(dim, pos);
    // The breaking client predicted the whole block gone and gets its old copy back when the server keeps it, after
    // this write was sent: the cell is sent again next tick, or the broken part stays drawn there.
    queue_resync(dim, pos);
    true
}

/// Cells whose block entity is sent to clients again at the level's next tick.
static RESYNC: Mutex<Vec<(&'static str, Pos)>> = Mutex::new(Vec::new());

fn queue_resync(dim: &'static str, pos: Pos) {
    let mut g = RESYNC.lock().unwrap_or_else(|e| e.into_inner());
    if !g.contains(&(dim, pos)) {
        g.push((dim, pos));
    }
}

fn resync_queued(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str) {
    let todo: Vec<Pos> = {
        let mut g = RESYNC.lock().unwrap_or_else(|e| e.into_inner());
        let (here, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *g).into_iter().partition(|r| r.0 == dim);
        *g = rest;
        here.into_iter().map(|r| r.1).collect()
    };
    for pos in todo {
        if let Some(be) = host.block_entity(level, pos) {
            let r = be.sync(host);
            debug(&format!("bus: {pos:?} sent again after a break ({r:?})"));
        }
    }
}

// ---- Screens: the cell is each part's menu holder

/// Each player's open part: its cell and side (the server's).
#[derive(Default)]
pub(crate) struct Open {
    players: HashMap<u128, (Pos, usize)>,
    /// The client's open part: side and id.
    client: Option<(usize, String)>,
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);

fn with_open<R>(f: impl FnOnce(&mut Open) -> R) -> R {
    let mut g = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Open::default))
}

/// A use of a cell: the aimed part's screen. None to fall through (no part there, or none with a screen).
pub(crate) fn use_cell(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(&*host)?;
    let pos = click.pos;
    let Some(c) = cell(&*host, level, pos) else {
        debug(&format!("bus: use_cell {pos:?}: no cell"));
        return None;
    };
    let at = rel_point(pos, click.hit.point);
    let eye = host
        .player(click.player)
        .and_then(|p| p.entity().eye_position(&*host))
        .map(|e| [e[0] - f64::from(pos[0]), e[1] - f64::from(pos[1]), e[2] - f64::from(pos[2])]);
    let picked = pick_click(&c, at, click.hit.face, eye);
    debug(&format!(
        "bus: use_cell {pos:?} hand {:?} point {:?} rel {at:?} face {:?} eye {eye:?} stack {:?} -> side {picked:?} part {:?}",
        click.hand,
        click.hit.point,
        click.hit.face,
        click.stack.map(|s| (crate::cells::sid(s).to_owned(), s.count())),
        picked.filter(|s| *s < 6).and_then(|s| c.parts[s].clone()),
    ));
    let side = picked.filter(|s| *s < 6)?;
    let id = c.parts[side].clone()?;
    // [blocks] Storage and conversion monitors take the click themselves (`monitors`).
    if crate::monitors::is_monitor(&id) {
        let r = crate::monitors::use_part(host, click, hosted(pos, side), &id);
        debug(&format!("bus: use_cell {pos:?} monitor {id} on {side} -> {r:?}"));
        return r;
    }
    if let Some(f) = crate::api::hosts::part_use(&id) {
        if sneaking(&*host, click.player) {
            return None;
        }
        return Some(if f(host, click.player, hosted(pos, side), pos) { InteractionResult::SuccessServer } else { InteractionResult::Pass });
    }
    if !part_has_screen(&id) {
        return Some(InteractionResult::Pass);
    }
    let player = host.player(click.player)?;
    let e = player.entity();
    if e.is_shift_key_down(&*host).unwrap_or(false) || e.is_crouching(&*host).unwrap_or(false) {
        return None;
    }
    crate::cells::ids(&*host);
    let entity = host.block_entity(level, pos)?;
    if repeat_click(click.player, host.dimension(), pos, side, std::time::Instant::now()) {
        debug(&format!("bus: use_cell {pos:?} hand {:?}: the same click again, its screen is already opening", click.hand));
        return Some(InteractionResult::SuccessServer);
    }
    with_open(|o| o.players.insert(click.player, (pos, side)));
    // The client learns which part first; the menu opens at the tick's end (a LAN guest gets them in that order).
    let _ = crate::util::send_to_player(host, click.player, NET_BUS, format!("open {side} {id}").as_bytes());
    let dim = host.dimension();
    // The menu opens in this use, as a drive's does (its slot clicks reach the server; a part menu opened later from
    // the level tick took the grid's buttons but none of its slot clicks). The client already has the part's message.
    if let Ok(true) = player.open_menu(host, entity) {
        let window = player.container_menu(&*host).and_then(|m| m.container_id(&*host));
        crate::storage::opened(click.player, window, dim, hosted(pos, side), &id, false);
        crate::parts::opened(click.player);
        debug(&format!("bus: {id} screen on {} of {pos:?} (window {window:?}, in the use)", SIDE_NAMES[side]));
        return Some(InteractionResult::SuccessServer);
    }
    {
        // One open per click: a second use in the same tick (both hands, or the same click heard twice in one
        // process) would open the menu again and leave the client a window behind.
        let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        if !g.iter().any(|p| p.0 == dim && p.1 == click.player && p.2 == pos) {
            g.push((dim, click.player, pos, side, id));
        }
    }
    Some(InteractionResult::SuccessServer)
}

/// The last part screen each player's click queued: its level, cell, side and when. A click with an item in the hand
/// is heard a second time a tick later with an empty hand (round 3's log: `stack Some(..)` then `stack None`, the second
/// open closing the first and its viewer record with it); that repeat is the same click.
type LastOpen = HashMap<u128, (&'static str, Pos, usize, std::time::Instant)>;
static LAST_OPEN: Mutex<Option<LastOpen>> = Mutex::new(None);

/// Repeat clicks within this of the open they repeat are dropped (4 ticks).
const REPEAT_WINDOW: std::time::Duration = std::time::Duration::from_millis(200);

/// Whether this click on `side` of `pos` repeats the player's open of the same part just now; notes it otherwise.
fn repeat_click(player: u128, dim: &'static str, pos: Pos, side: usize, now: std::time::Instant) -> bool {
    let mut g = LAST_OPEN.lock().unwrap_or_else(|e| e.into_inner());
    let t = g.get_or_insert_with(HashMap::new);
    if let Some((d, p, s, at)) = t.get(&player)
        && *d == dim
        && *p == pos
        && *s == side
        && now.saturating_duration_since(*at) < REPEAT_WINDOW
    {
        return true;
    }
    t.insert(player, (dim, pos, side, now));
    false
}

/// A sub-menu returning to a hosted part's main menu (ISubMenuHost.returnToMainMenu with the part's locator): the part
/// on `side` of the cell at `pos` opens again as a click on it does (`use_cell`: the client told which part first, the
/// menu at the tick's end). False when that side holds no part with a screen.
pub(crate) fn queue_part_open(host: &mut dyn ServerHost, player: u128, pos: Pos, side: usize) -> bool {
    let Some(level) = here(&*host) else { return false };
    let Some(c) = cell(&*host, level, pos) else { return false };
    let Some(id) = c.parts.get(side).cloned().flatten() else { return false };
    if !part_has_screen(&id) {
        return false;
    }
    with_open(|o| o.players.insert(player, (pos, side)));
    let _ = crate::util::send_to_player(host, player, NET_BUS, format!("open {side} {id}").as_bytes());
    let dim = host.dimension();
    let mut g = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    if !g.iter().any(|p| p.0 == dim && p.1 == player && p.2 == pos) {
        g.push((dim, player, pos, side, id));
    }
    true
}

/// What `use_cell` (and a tunnel's `parts::p2p_use`) answers a click, from what the client reads
/// (`devices::predict_use`): a tunnel takes a memory card or another kind's attunement item
/// (P2PTunnelPart.onPartActivate); a monitor on a network takes the main hand's click (AbstractMonitorPart); a part with
/// a screen opens it unless sneaking (its onPartActivate); a cable, facade or other part lets the click through.
pub(crate) fn predict_claims(host: &dyn Host, level: LevelRef, click: &BlockClick<'_>) -> bool {
    let Some(node) = aimed_node(host, level, click) else { return false };
    let (pos, side) = host_cell(node);
    let Some(id) = cell(host, level, pos).and_then(|c| c.parts[side].clone()) else { return false };
    let held = click.stack.filter(|s| s.count() > 0);
    if crate::parts::is_p2p(&id) {
        return held.is_some_and(|s| crate::parts::p2p_takes(host, s, &id));
    }
    if crate::monitors::is_monitor(&id) {
        // Its look `11` is its network's channel (isActive), as the client draws it.
        let looks = host.block_entity(level, pos).and_then(|b| b.data(host)).and_then(|n| match n.get(&java("looks")) {
            Some(Tag::Compound(l)) => Some(l.clone()),
            _ => None,
        });
        let active = looks.is_some_and(|l| crate::monitors::nbt_str(&l, &format!("l{side}")) == "11");
        return active && click.hand == Hand::Main;
    }
    if crate::api::hosts::part_use(&id).is_some() {
        return !sneaking(host, click.player);
    }
    part_has_screen(&id) && !sneaking(host, click.player)
}

/// Whether a use of this part opens a screen; a variant answers as the AE2 part it extends.
fn part_has_screen(id: &str) -> bool {
    crate::devices::MENU_BLOCKS.contains(&crate::api::hosts::base_of(id)) || crate::parts::has_screen(id) || crate::autocraft::has_screen(id)
}

/// The part a player's cable bus menu shows: its node, id and side.
pub(crate) fn opened_part(host: &dyn Host, player: u128, pos: Pos) -> Option<(Pos, String, usize)> {
    let (cpos, side) = with_open(|o| o.players.get(&player).copied())?;
    if cpos != pos {
        return None;
    }
    let level = here(host)?;
    let id = cell(host, level, pos)?.parts[side].clone()?;
    Some((hosted(pos, side), id, side))
}

/// The part on `side` the asker has open, when the menu's cell can't be read: a server answers only for `player`.
fn open_part(server: bool, o: &Open, player: Option<u128>, side: usize, part_at: impl FnOnce(Pos) -> Option<String>) -> Option<String> {
    if !server {
        return o.client.as_ref().filter(|(s, _)| *s == side).map(|(_, id)| id.clone());
    }
    let (pos, open) = *o.players.get(&player?)?;
    if open == side { part_at(pos) } else { None }
}

/// The menu a hosted part's slots follow (`menu_slot_rules` on `ae2:cable_bus`): its own, at its own index. The
/// part is the one on that side of the menu's cell (`MenuSlotContext::pos`, on both sides), else `open_part`.
pub(crate) fn slot_rules(host: &dyn Host, player: Option<u128>, pos: Option<Pos>, slot: usize, f: impl FnOnce(&str, usize)) -> bool {
    let side = slot / SLOTS;
    let part_at = |pos: Pos| cell(host, here(host)?, pos).and_then(|c| c.parts.get(side).cloned().flatten());
    let at_cell = pos.and_then(|pos| cell(host, here(host)?, pos)).map(|c| c.parts.get(side).cloned().flatten());
    let part = at_cell.unwrap_or_else(|| with_open(|o| open_part(crate::screens::on_server_thread(), o, player, side, part_at)));
    // The side's slots past its part's own are hidden on its screen (`screen`): none takes anything.
    let own = part.as_deref().and_then(crate::Mod::container_of).map_or(0, |c| c.slots);
    match part.as_deref().and_then(menu_name) {
        Some(menu) if slot % SLOTS < own => {
            f(menu, slot % SLOTS);
            true
        }
        _ => false,
    }
}

/// Whether `slot` of a cell's menu is on the side the asker opened. The screen hides the other sides' slots as it
/// opens; the server refuses them and the client predicts the same. Unknown (no record): no refusal of its own.
pub(crate) fn on_open_side(player: Option<u128>, pos: Option<Pos>, slot: usize) -> bool {
    with_open(|o| open_side_allows(crate::screens::on_server_thread(), o, player, pos, slot))
}

fn open_side_allows(server: bool, o: &Open, player: Option<u128>, pos: Option<Pos>, slot: usize) -> bool {
    if !server {
        return o.client.as_ref().is_none_or(|(side, _)| slot / SLOTS == *side);
    }
    let (Some(player), Some(pos)) = (player, pos) else { return true };
    match o.players.get(&player) {
        Some((cpos, side)) if *cpos == pos => slot / SLOTS == *side,
        _ => true,
    }
}

/// The content menu a part's own block opens.
fn menu_name(id: &str) -> Option<&'static str> {
    if let Some(m) = crate::api::hosts::menu_of(id) {
        return Some(m);
    }
    if let Some((m, _)) = crate::parts::menu_of(id) {
        return Some(m);
    }
    if crate::autocraft::is_provider(id) {
        return Some("ae2:pattern_provider");
    }
    let base = crate::api::hosts::base_of(id);
    crate::devices::MENU_BLOCKS.iter().find(|m| **m == base).copied().or_else(|| (id == "ae2:pattern_access_terminal").then_some("ae2:pattern_access_terminal"))
}

// ---- Client

pub(crate) fn from_server(channel: &str, data: &[u8]) -> bool {
    if channel != NET_BUS {
        return false;
    }
    let text = String::from_utf8_lossy(data);
    if let Some(rest) = text.strip_prefix("open ")
        && let Some((s, id)) = rest.split_once(' ')
        && let Ok(s) = s.parse::<usize>()
        && s < 6
    {
        with_open(|o| o.client = Some((s, id.to_owned())));
    }
    true
}

/// The open screen's menu as its part's own (`ae2:cable_bus` is the open part's).
pub(crate) fn menu<'a>(menu: Option<&'a str>) -> Option<&'a str> {
    if menu == Some(MENU) {
        return with_open(|o| o.client.as_ref().and_then(|(_, id)| menu_name(id)));
    }
    menu
}

/// A screen hook's block and data as the open part's.
pub(crate) fn client_part(block: &str, data: &[i32]) -> Option<(String, Vec<i32>)> {
    if !is_cell_block(block) {
        return None;
    }
    let (side, id) = with_open(|o| o.client.clone())?;
    Some((id, (0..DATA).map(|i| data.get(side * DATA + i).copied().unwrap_or(0)).collect()))
}

/// The cell's screen: its open part's, that part's slots placed and the others hidden.
pub(crate) fn screen(inner: impl FnOnce(&str) -> Option<MenuScreenLayout>) -> Option<MenuScreenLayout> {
    let (side, id) = with_open(|o| o.client.clone())?;
    let mut s = inner(&id)?;
    let mut slots = vec![None; 6 * SLOTS];
    for (j, at) in s.slots.iter().enumerate().take(SLOTS) {
        slots[side * SLOTS + j] = at.clone();
    }
    s.slots = slots;
    Some(s)
}

/// What the client knows of each cell it draws (the outline reads it).
#[derive(Clone, Default)]
pub(crate) struct Drawn {
    cell: Cell,
    arms: u32,
}

static DRAWN: Mutex<Option<HashMap<(&'static str, Pos), Drawn>>> = Mutex::new(None);

fn note_drawn(dim: &'static str, pos: Pos, d: Drawn) {
    DRAWN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert((dim, pos), d);
}

fn drawn_at(dim: &'static str, pos: Pos) -> Option<Drawn> {
    DRAWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref()?.get(&(dim, pos)).cloned()
}

fn drawn_of(nbt: &Compound) -> Drawn {
    let mut c = Cell { cable: str_of(nbt.get(&java("cable"))).unwrap_or_default(), ..Cell::default() };
    for s in 0..6 {
        c.parts[s] = str_of(nbt.get(&java(&part_key(s))));
        c.facades[s] = str_of(nbt.get(&java(&format!("f{s}"))));
    }
    let arms = match nbt.get(&java("looks")) {
        Some(Tag::Compound(l)) => nbt_i64(l, "arms") as u32,
        _ => 0,
    };
    Drawn { cell: c, arms }
}

/// The cells whose cable pieces are meshed with the chunk (`set_block_extra_models`), and those waiting for it.
static EXTRA_SET: Mutex<Option<std::collections::HashSet<Pos>>> = Mutex::new(None);
static EXTRA_QUEUE: Mutex<Vec<Pos>> = Mutex::new(Vec::new());

/// `block_entity_data_received` on a cable bus (its chunk's data or an update): what the client knows of the cell
/// (its outline, Jade, climbing, item entities' collision), and its cable's pieces to mesh at the next client tick
/// (the notice's host can't set them).
pub(crate) fn data_received(host: &dyn ClientHost, pos: Pos, nbt: &Compound) {
    note_bus_key(host);
    let d = drawn_of(nbt);
    crate::misc_blocks::note_cell(true, host.dimension(), pos, &d.cell.parts);
    note_item_shapes(true, host.dimension(), pos, &d.cell, d.arms);
    note_drawn(host.dimension(), pos, d);
    if let Some(t) = EXTRA_SET.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        t.remove(&pos);
    }
    let mut q = EXTRA_QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    if q.len() < 1 << 20 {
        q.push(pos);
    }
}

/// CableBusBakedModel: each queued cell's cable pieces (`cable_pieces`, the smart ones' lights off) as extra models of
/// its block, meshed with its chunk as a block model is. Waits while the pieces aren't baked.
fn apply_extra_models(host: &mut dyn ClientHost) {
    let todo: Vec<Pos> = {
        let table = CABLE_MODELS.lock().unwrap_or_else(|e| e.into_inner());
        if table.is_none() {
            return;
        }
        std::mem::take(&mut *EXTRA_QUEUE.lock().unwrap_or_else(|e| e.into_inner()))
    };
    let mut seen = std::collections::HashSet::new();
    for pos in todo.into_iter().filter(|p| seen.insert(*p)) {
        let Some(d) = drawn_at(host.dimension(), pos) else { continue };
        let (on, core) = cable_look(&d.cell, d.arms);
        let Some(pieces) = cable_pieces(&d.cell.cable, on, core) else { continue };
        let models: Option<Vec<ModelRef>> = {
            let table = CABLE_MODELS.lock().unwrap_or_else(|e| e.into_inner());
            table.as_ref().and_then(|t| pieces.iter().map(|p| t.get(p).copied()).collect())
        };
        let Some(models) = models else {
            note_draw_failure(&d.cell.cable, "a piece isn't baked");
            continue;
        };
        match host.set_block_extra_models(pos, &models) {
            Ok(()) => {
                EXTRA_SET.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(pos);
            }
            Err(e) => debug(&format!("bus: {pos:?} cable pieces not meshed: {e:?}")),
        }
    }
}

fn block_key(host: &dyn ClientHost, id: &str) -> Option<BlockKey> {
    thread_local! {
        static KEYS: std::cell::RefCell<HashMap<String, Option<BlockKey>>> = std::cell::RefCell::new(HashMap::new());
    }
    KEYS.with_borrow_mut(|k| *k.entry(id.to_owned()).or_insert_with(|| host.block_state_id(id).map(|s| s.block())))
}

/// fixE: whether a part's block has `with_channel` (the buses, terminals and tunnels; not the level emitters, the
/// quartz fiber or the anchor).
fn has_channel_property(host: &dyn ClientHost, id: &str) -> bool {
    thread_local! {
        static HAS: std::cell::RefCell<HashMap<String, bool>> = std::cell::RefCell::new(HashMap::new());
    }
    HAS.with_borrow_mut(|h| {
        *h.entry(id.to_owned()).or_insert_with(|| {
            let states = host.block_states();
            host.block_state_id(id).is_some_and(|s| s.property(&states, "with_channel").ok().flatten().is_some())
        })
    })
}

/// fixE: a cell's piece that didn't draw, logged once each (what the in-game test reads).
fn note_draw_failure(id: &str, why: &str) {
    static SEEN: Mutex<Option<std::collections::HashSet<String>>> = Mutex::new(None);
    if SEEN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(id.to_owned()) {
        debug(&format!("bus draw: {id} not drawn: {why}"));
    }
}

/// CableBusRenderer: the cable with its arms, each part's own model on its side, the facades as plates.
pub(crate) fn submit(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let d = drawn_of(event.entity.nbt());
    note_drawn(host.dimension(), event.pos, d.clone());
    // [blocks] The client's climbing reads it too.
    crate::misc_blocks::note_cell(true, host.dimension(), event.pos, &d.cell.parts);
    let draw = &mut *event.draw;
    let looks = match event.entity.nbt().get(&java("looks")) {
        Some(Tag::Compound(l)) => l.clone(),
        _ => Compound::new(),
    };
    let (on_mask, core_parts) = cable_look(&d.cell, d.arms);
    // fixE: read as any int tag (a long from the server, an int from a guide scene's SNBT).
    let ch = unpack_ch(nbt_i64(&looks, "ch"));
    // The cable's pieces are meshed with the chunk (`apply_extra_models`); until they are (and in a guide scene),
    // drawn here as terrain (cut out, back faces culled): the lights-off pieces, as a plain cable block's model.
    let meshed = EXTRA_SET.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|t| t.contains(&event.pos));
    if !meshed
        && !draw_cable(draw, &d.cell.cable, on_mask, core_parts)
        && let Some(k) = block_key(host, &d.cell.cable)
    {
        let mut on: Vec<(&str, &str)> = (0..6).map(|s| (SIDE_NAMES[s], if on_mask >> s & 1 == 1 { "true" } else { "false" })).collect();
        on.push(("x_core", if core_parts { "true" } else { "false" }));
        let _ = crate::util::state_of(host, k, &on).is_some_and(|s| draw.block(s));
    }
    // fixE: a smart cable's lit lines over them, side by side, from the same tinted overlays and rules as a plain
    // smart cable's block entity (cable_lights: a light a channel, a dense cable's a light each 4, up to 8).
    let lights = bus_light_pieces(&d.cell.cable, on_mask, core_parts, ch).is_none_or(|pieces| crate::cable_lights::draw_lights(draw, &pieces));
    // A plain cable (no part, no facade) is drawn from its state and block entity alone: the game keeps it until either
    // changes, with no call a frame (as the plain smart cables' lights were kept).
    if meshed && lights && d.cell.parts.iter().all(Option::is_none) && d.cell.facades.iter().all(Option::is_none) {
        draw.keep();
        return;
    }
    for s in 0..6 {
        let Some(id) = &d.cell.parts[s] else { continue };
        let l = str_of(looks.get(&java(&format!("l{s}")))).unwrap_or_default();
        let (powered, channel) = (if l.starts_with('1') { "true" } else { "false" }, if l.ends_with("11") { "true" } else { "false" });
        // fixE: the quartz fiber is AE2's rod from the core to this side's face (its own block's model is a rod through
        // a whole block, made for a block of its own).
        if crate::net::ae2_name(id) == Some("quartz_fiber") && draw_piece(draw, &fiber_model_id(s)) {
            continue;
        }
        let Some(k) = block_key(host, id) else { continue };
        // A part's own block is made for a block beside the cable (its back on that block's far face): moved one
        // block less its depth, onto this cell's face.
        let out = model_near(id) / 16.0;
        let mut t = [0.0f32; 3];
        let axis = [1, 1, 2, 2, 0, 0][s];
        t[axis] = (if s % 2 == 1 { out } else { -out }) as f32;
        // fixE: only the properties the part's block has (a level emitter, the quartz fiber and the anchor have no
        // `with_channel`): the game draws nothing for a state naming a property its block lacks.
        let mut props = vec![("facing", SIDE_NAMES[s]), ("powered", powered)];
        if has_channel_property(host, id) {
            props.push(("with_channel", channel));
        }
        draw.push();
        draw.translate(t);
        if !crate::util::state_of(host, k, &props).is_some_and(|s| draw.block(s)) {
            note_draw_failure(id, "block refused");
        }
        draw.pop();
    }
    // [blocks] The monitors' screens.
    crate::monitors::submit(host, draw, event.entity.nbt(), &d.cell.parts, &looks);
    for s in 0..6 {
        let Some(f) = &d.cell.facades[s] else { continue };
        let Some(k) = block_key(host, f) else { continue };
        let b = facade_box(s);
        draw.push();
        draw.translate([b[0] as f32, b[1] as f32, b[2] as f32]);
        draw.scale([(b[3] - b[0]) as f32, (b[4] - b[1]) as f32, (b[5] - b[2]) as f32]);
        let _ = crate::util::state_of(host, k, &[]).is_some_and(|s| draw.block(s));
        draw.pop();
    }
    // The parts and facades come from the state and block entity alone too: kept until either changes. Not with a
    // monitor (its item's glint and animated models would stop).
    if meshed && lights && !d.cell.parts.iter().flatten().any(|p| crate::monitors::is_monitor(p)) {
        draw.keep();
    }
}

// ---- The cell's cable, piece by piece (CableBusBakedModel.buildCableModel on the `hz_cable` models)

/// AE2's cable types as the `hz_cable` models name them (tools/make_cables.py), by the block's name part.
const CABLE_KINDS: [(&str, &str); 5] =
    [("_smart_dense", "dense_smart"), ("_covered_dense", "dense_covered"), ("_glass", "glass"), ("_covered", "covered"), ("_smart", "smart")];
const CABLE_COLORS: [&str; 17] = [
    "white", "orange", "magenta", "light_blue", "yellow", "lime", "pink", "gray", "light_gray", "cyan", "purple", "blue",
    "brown", "green", "red", "black", "fluix",
];
/// Each axis's straight run: its model's axis name, by the lower of its two sides (`SIDES` order).
const STRAIGHT: [(usize, &str); 3] = [(0, "y"), (2, "z"), (4, "x")];

static CABLE_MODELS: Mutex<Option<HashMap<String, ModelRef>>> = Mutex::new(None);

/// A cable block (`ae2:fluix_smart_dense_cable`) as its models' kind and colour.
fn cable_kind(cable: &str) -> Option<(&'static str, &str)> {
    let name = cable.strip_prefix("ae2:")?.strip_suffix("_cable")?;
    CABLE_KINDS.iter().find_map(|(suffix, kind)| Some((*kind, name.strip_suffix(suffix)?))).filter(|(_, c)| CABLE_COLORS.contains(c))
}

/// Every cable piece's model id (the cable bus draws them as standalone models).
pub(crate) fn cable_model_ids() -> Vec<String> {
    let mut out = Vec::new();
    for (_, kind) in CABLE_KINDS {
        let smart = kind.ends_with("smart");
        for color in CABLE_COLORS {
            let pre = format!("ae2:block/hz_cable/{kind}_{color}");
            out.push(format!("{pre}_core"));
            // fixE: the lights-off pieces only; their lit lines are cable_lights' overlays.
            let ch = if smart { "_ch0" } else { "" };
            for (_, axis) in STRAIGHT {
                out.push(format!("{pre}_straight_{axis}{ch}"));
            }
            for side in SIDE_NAMES {
                out.push(format!("{pre}_arm_{side}{ch}"));
            }
        }
    }
    out
}

/// Looks the cable pieces up once a model load is done (`model_baking_completed`).
pub(crate) fn resolve_cable_models(host: &mut dyn ClientHost) {
    let assets = host.render_assets();
    // fixE: the cell's own part pieces (the quartz fiber's rods) too.
    let ids: Vec<String> = cable_model_ids().into_iter().chain(part_model_ids()).collect();
    let table: HashMap<String, ModelRef> = ids
        .iter()
        .filter_map(|id| {
            let model = assets.model(&Identifier::parse(id).ok()?).ok()?;
            Some((id.clone(), model))
        })
        .collect();
    // fixE: which pieces the game didn't bake (the in-game test reads it).
    let missing: Vec<&String> = ids.iter().filter(|id| !table.contains_key(*id)).take(8).collect();
    debug(&format!("bus pieces: {} of {} baked; missing {missing:?}", table.len(), ids.len()));
    *CABLE_MODELS.lock().unwrap_or_else(|e| e.into_inner()) = Some(table);
    // The meshed pieces' handles are stale after a reload: every known cell's are set again.
    *EXTRA_SET.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let known: Vec<Pos> = DRAWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|t| t.keys().map(|k| k.1).collect()).unwrap_or_default();
    EXTRA_QUEUE.lock().unwrap_or_else(|e| e.into_inner()).extend(known);
}

/// The pieces of `cable` with arms on the `on` sides: one straight run (two opposite arms of its own, no part), or
/// the core and an arm each. fixE: a smart cable's with its lights off (`_ch0`, its block model's): the lit lines are
/// `bus_light_pieces`, drawn over them.
fn cable_pieces(cable: &str, on: u32, core: bool) -> Option<Vec<String>> {
    let (kind, color) = cable_kind(cable)?;
    let pre = format!("ae2:block/hz_cable/{kind}_{color}");
    let ch = if kind.ends_with("smart") { "_ch0" } else { "" };
    if !core
        && let Some((_, axis)) = STRAIGHT.iter().find(|(lo, _)| on == 3 << lo)
    {
        return Some(vec![format!("{pre}_straight_{axis}{ch}")]);
    }
    let mut out = vec![format!("{pre}_core")];
    out.extend((0..6).filter(|s| on >> s & 1 == 1).map(|s| format!("{pre}_arm_{}{ch}", SIDE_NAMES[s])));
    Some(out)
}

/// fixE: each side's channels (`looks.ch`, 6 bits a side).
fn unpack_ch(v: i64) -> [u32; 6] {
    std::array::from_fn(|s| (v >> (6 * s) & 63) as u32)
}

/// fixE: a smart cable's lit overlays in a cell, as a plain smart cable block's (`cable_lights::light_pieces` on the
/// same arms and straight run as `cable_pieces`); None for a cable that isn't smart.
fn bus_light_pieces(cable: &str, on: u32, core: bool, ch: [u32; 6]) -> Option<Vec<(String, u32)>> {
    let (kind, color) = crate::cable_lights::smart(cable)?;
    let lights = ch.map(|c| crate::cable_lights::lights_of(kind, c));
    Some(crate::cable_lights::light_pieces(kind, color, on, core, lights))
}

/// Draws the cell's cable from its pieces; false when they aren't loaded (the caller draws the block's model).
fn draw_cable(draw: &mut dyn BlockEntityDrawContext, cable: &str, on: u32, core: bool) -> bool {
    let Some(pieces) = cable_pieces(cable, on, core) else { return false };
    let models: Vec<ModelRef> = {
        let table = CABLE_MODELS.lock().unwrap_or_else(|e| e.into_inner());
        let Some(table) = table.as_ref() else { return false };
        match pieces.iter().map(|p| table.get(p).copied()).collect::<Option<Vec<_>>>() {
            Some(m) => m,
            None => {
                note_draw_failure(cable, "a piece isn't baked");
                return false;
            }
        }
    };
    let options = TerrainModelOptions::default().with_material(TerrainMaterial::Cutout);
    for m in models {
        if let Err(e) = draw.terrain_model(m, options) {
            note_draw_failure(cable, &format!("{e:?}"));
            return false;
        }
    }
    true
}

/// fixE: the cell's own part pieces drawn as standalone models: the quartz fiber's rod on each side
/// (`hz_part/quartz_fiber_bus_<side>`, tools/make_cables.py `fiber_models`).
pub(crate) fn part_model_ids() -> Vec<String> {
    (0..6).map(fiber_model_id).collect()
}

fn fiber_model_id(side: usize) -> String {
    format!("ae2:block/hz_part/quartz_fiber_bus_{}", SIDE_NAMES[side % 6])
}

/// fixE: one standalone piece (`part_model_ids`) drawn cut out; false when it isn't baked or was refused.
fn draw_piece(draw: &mut dyn BlockEntityDrawContext, id: &str) -> bool {
    let model = CABLE_MODELS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|t| t.get(id).copied());
    let Some(m) = model else {
        note_draw_failure(id, "not baked");
        return false;
    };
    match draw.terrain_model(m, TerrainModelOptions::default().with_material(TerrainMaterial::Cutout)) {
        Ok(()) => true,
        Err(e) => {
            note_draw_failure(id, &format!("{e:?}"));
            false
        }
    }
}

#[cfg(test)]
mod cable_tests {
    use super::*;

    #[test]
    fn a_straight_run_is_one_piece_and_a_part_keeps_the_core() {
        let none = [0; 6];
        assert_eq!(unpack_ch(0), none);
        assert_eq!(cable_pieces("ae2:fluix_glass_cable", 0b110000, false).unwrap(), ["ae2:block/hz_cable/glass_fluix_straight_x"]);
        assert_eq!(
            cable_pieces("ae2:fluix_glass_cable", 0b111000, true).unwrap(),
            ["ae2:block/hz_cable/glass_fluix_core", "ae2:block/hz_cable/glass_fluix_arm_south", "ae2:block/hz_cable/glass_fluix_arm_west", "ae2:block/hz_cable/glass_fluix_arm_east"]
        );
    }

    #[test]
    fn new_looks_are_synced_and_drawn_from_the_update_tag() {
        // fixF: the cell of the bug: a lime smart cable with an export bus on top, ch [0,1,0,0,3,2].
        let looks = |ch: [i64; 6]| {
            let mut l = Compound::new();
            l.insert(java("l1"), Tag::String(java("11")));
            l.insert(java("arms"), Tag::Long(0b111100));
            l.insert(java("ch"), Tag::Long((0..6).fold(0i64, |m, s| m | ch[s] << (6 * s))));
            l
        };
        let mut nbt = Compound::new();
        nbt.insert(java("cable"), Tag::String(java("ae2:lime_smart_cable")));
        // A world loaded before the network: no channels yet. Then the rebuild's counts: a change, synced.
        assert!(set_looks(&mut nbt, looks([0; 6])));
        assert!(set_looks(&mut nbt, looks([0, 1, 0, 0, 3, 2])));
        // The same again (every tick after): nothing to send.
        assert!(!set_looks(&mut nbt, looks([0, 1, 0, 0, 3, 2])));
        // What the client gets and draws from is the newest.
        let tag = update_tag(&nbt);
        let Some(Tag::Compound(sent)) = tag.get(&java("looks")) else { panic!("no looks sent") };
        assert_eq!(unpack_ch(nbt_i64(sent, "ch")), [0, 1, 0, 0, 3, 2]);
        // One channel more on the east arm: a change again.
        assert!(set_looks(&mut nbt, looks([0, 1, 0, 0, 3, 3])));
    }

    #[test]
    fn smart_arms_light_their_own_side() {
        // fixE: the pieces have their lights off; each side's lit lines are cable_lights' tinted overlays, as a plain
        // smart cable's.
        let ch = [0, 0, 12, 3, 0, 0];
        assert_eq!(
            cable_pieces("ae2:red_smart_cable", 0b001100, true).unwrap(),
            ["ae2:block/hz_cable/smart_red_core", "ae2:block/hz_cable/smart_red_arm_north_ch0", "ae2:block/hz_cable/smart_red_arm_south_ch0"]
        );
        let (red_dark, red_light) = (10813481, 16770797);
        assert_eq!(
            bus_light_pieces("ae2:red_smart_cable", 0b001100, true, ch).unwrap(),
            [
                ("ae2:block/hz_cable/lit/smart_arm_north_04".to_owned(), red_dark),
                ("ae2:block/hz_cable/lit/smart_arm_north_14".to_owned(), red_light),
                ("ae2:block/hz_cable/lit/smart_arm_south_03".to_owned(), red_dark),
            ]
        );
        assert_eq!(cable_pieces("ae2:red_smart_dense_cable", 0b001100, false).unwrap(), ["ae2:block/hz_cable/dense_smart_red_straight_z_ch0"]);
        // A dense cable: a light for each 4 channels (13 is 4 lights), up to 8.
        assert_eq!(
            bus_light_pieces("ae2:red_smart_dense_cable", 0b001100, false, [0, 0, 13, 13, 0, 0]).unwrap(),
            [("ae2:block/hz_cable/lit/dense_smart_straight_z_04".to_owned(), red_dark)]
        );
        assert_eq!(
            bus_light_pieces("ae2:red_smart_dense_cable", 0b001100, true, [0, 0, 32, 1, 0, 0]).unwrap(),
            [
                ("ae2:block/hz_cable/lit/dense_smart_arm_north_04".to_owned(), red_dark),
                ("ae2:block/hz_cable/lit/dense_smart_arm_north_14".to_owned(), red_light),
                ("ae2:block/hz_cable/lit/dense_smart_arm_south_01".to_owned(), red_dark),
            ]
        );
        // The in-game cell: a smart cable with an export bus, ch [0,1,0,0,3,2] (looks.ch packs 6 bits a side).
        let packed = (0..6).fold(0i64, |m, s| m | i64::from([0u32, 1, 0, 0, 3, 2][s]) << (6 * s));
        assert_eq!(unpack_ch(packed), [0, 1, 0, 0, 3, 2]);
        assert_eq!(bus_light_pieces("ae2:red_smart_cable", 0b110010, true, unpack_ch(packed)).unwrap().len(), 3);
        assert!(bus_light_pieces("ae2:red_covered_cable", 0b001100, false, ch).is_none());
        assert_eq!(cable_kind("ae2:light_blue_covered_dense_cable"), Some(("dense_covered", "light_blue")));
    }

    #[test]
    fn every_piece_id_is_a_generated_model() {
        let ids: Vec<String> = cable_model_ids().into_iter().chain(part_model_ids()).collect();
        // fixE: 5 kinds x 17 colours, a core and 9 pieces each (a smart one's lights off), and 6 fiber rods.
        assert_eq!(ids.len(), 5 * 17 * 10 + 6);
        let models = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ae2/models");
        for id in ids {
            let path = models.join(format!("{}.json", id.strip_prefix("ae2:").unwrap()));
            assert!(path.exists(), "{id}");
        }
    }
}

/// How far in from its front a part's own block model starts (the `hz_part` models, facing north: their least z).
/// Displays lie against their block's back (beside the cable), buses, planes and tunnels on its front; on a cell the
/// model moves out by that much, onto the cell's face.
fn model_near(id: &str) -> f64 {
    match crate::net::ae2_name(id).unwrap_or("") {
        "terminal" | "crafting_terminal" | "pattern_encoding_terminal" | "pattern_access_terminal" | "storage_monitor"
        | "conversion_monitor" | "monitor" | "semi_dark_monitor" | "dark_monitor" => 13.0,
        "level_emitter" | "energy_level_emitter" => 11.0,
        "interface" | "energy_acceptor" | "pattern_provider" => 12.0,
        "cable_anchor" => 10.0,
        _ => 0.0,
    }
}

fn part_mask(c: &Cell) -> u32 {
    (0..6).filter(|s| c.parts[*s].is_some()).fold(0, |m, s| m | 1 << s)
}

/// The block outline: none of the game's on a cell (`block_highlight`); the mod draws the aimed part's own.
pub(crate) fn is_drawn_cell(dim: &'static str, pos: Pos) -> bool {
    DRAWN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|t| t.contains_key(&(dim, pos)))
}

/// The aimed part's (or facade's, or the cable's) boxes, in world space.
pub(crate) fn aimed_boxes(host: &dyn ClientHost) -> Option<(Pos, usize, Vec<[f64; 6]>)> {
    let CrosshairTarget::Block { pos, hit, .. } = host.crosshair_target()? else { return None };
    let pos = [pos.x, pos.y, pos.z];
    let dim = host.dimension();
    let d = drawn_at(dim, pos)?;
    let level = host.level(dim)?;
    if !level.block(host, pos).is_some_and(|b| is_cell_block(b.id(host).unwrap_or_default())) {
        DRAWN.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|t| t.remove(&(dim, pos)));
        return None;
    }
    let at = [hit.point[0] - f64::from(pos[0]), hit.point[1] - f64::from(pos[1]), hit.point[2] - f64::from(pos[2])];
    let what = pick_point(&d.cell, at)?;
    let boxes = match what {
        s if s < 6 => part_boxes(d.cell.parts[s].as_deref().unwrap_or(""), s),
        s if s < 12 => vec![facade_box(s - 6)],
        _ => cable_boxes(core_of(&d.cell.cable), d.arms | part_mask(&d.cell)),
    };
    let o = pos.map(f64::from);
    Some((pos, what, boxes.into_iter().map(|b| [b[0] + o[0], b[1] + o[1], b[2] + o[2], b[3] + o[0], b[4] + o[1], b[5] + o[2]]).collect()))
}

// polish: what the crosshair is on in a drawn cell (Jade's PartHostTooltips.getName): the cell, then the part's id, a
// facade's block (`true`) or the cable's id.
pub(crate) fn aimed_thing(host: &dyn ClientHost) -> Option<(Pos, String, bool)> {
    let CrosshairTarget::Block { pos, hit, .. } = host.crosshair_target()? else { return None };
    let pos = [pos.x, pos.y, pos.z];
    let d = drawn_at(host.dimension(), pos)?;
    let at = [hit.point[0] - f64::from(pos[0]), hit.point[1] - f64::from(pos[1]), hit.point[2] - f64::from(pos[2])];
    match pick_point(&d.cell, at)? {
        s if s < 6 => Some((pos, d.cell.parts[s].clone()?, false)),
        s if s < 12 => Some((pos, d.cell.facades[s - 6].clone()?, true)),
        _ => Some((pos, d.cell.cable.clone(), false)),
    }
}

/// The aim to tell the server (sent from the client's tick).
static AIM_OUT: Mutex<Option<String>> = Mutex::new(None);
static AIM_LAST: Mutex<Option<(Pos, usize)>> = Mutex::new(None);

pub(crate) fn client_tick(host: &mut dyn ClientHost) {
    if let Some(m) = AIM_OUT.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let _ = crate::util::send_to_server(host, NET_BUS, m.as_bytes());
    }
    apply_extra_models(host);
}

/// Each player's aim on a cell (what their outline is on): which of the cell's things a break takes. Vanilla's break
/// carries no hit point; the client's pick is checked against the cell (it must be there) and the player's reach.
static AIMS: Mutex<Option<HashMap<u128, (&'static str, Pos, usize)>>> = Mutex::new(None);

/// The player's told aim, only in the level they told it in.
fn told_aim(player: u128, dim: &str) -> Option<(Pos, usize)> {
    let aims = AIMS.lock().unwrap_or_else(|e| e.into_inner());
    aims.as_ref()?.get(&player).filter(|a| a.0 == dim).map(|a| (a.1, a.2))
}

pub(crate) fn from_client(host: &mut dyn ServerHost, player: u128, data: &[u8]) {
    if data.len() > 64 {
        return;
    }
    let text = String::from_utf8_lossy(data);
    let mut aims = AIMS.lock().unwrap_or_else(|e| e.into_inner());
    let aims = aims.get_or_insert_with(HashMap::new);
    let f: Vec<i64> = text.strip_prefix("aim ").unwrap_or("").split(' ').filter_map(|x| x.parse().ok()).collect();
    if f.len() != 4 || !(0..13).contains(&f[3]) {
        aims.remove(&player);
        return;
    }
    let pos = [f[0] as i32, f[1] as i32, f[2] as i32];
    let near = host.player(player).and_then(|p| p.entity().eye_position(&*host)).is_some_and(|e| {
        (0..3).map(|i| (e[i] - f64::from(pos[i]) - 0.5).powi(2)).sum::<f64>() < 8.0 * 8.0
    });
    if near {
        aims.insert(player, (host.dimension(), pos, f[3] as usize));
    }
}

/// Drawn with the frame's custom geometry (`submit_custom_geometry`), depth tested.
pub(crate) fn draw_outline(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    let aim = aimed_boxes(host);
    // What the outline is on, for the tests (a line each time it changes).
    let now = aim.as_ref().map(|a| (a.0, a.1));
    if std::mem::replace(&mut *AIM_LAST.lock().unwrap_or_else(|e| e.into_inner()), now) != now {
        *AIM_OUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(now.map_or_else(|| "aim -".to_owned(), |(p, w)| format!("aim {} {} {} {w}", p[0], p[1], p[2])));
        if let Some((p, w)) = now {
            debug(&format!("bus aim {p:?} {}", if w < 6 { format!("part {}", SIDE_NAMES[w]) } else if w < 12 { format!("facade {}", SIDE_NAMES[w - 6]) } else { "cable".to_owned() }));
        }
    }
    let Some((_, _, boxes)) = aim else { return };
    let mut lines = Vec::new();
    for b in boxes {
        let (x, y, z, x1, y1, z1) = (b[0] - 0.002, b[1] - 0.002, b[2] - 0.002, b[3] + 0.002, b[4] + 0.002, b[5] + 0.002);
        let c = [[x, y, z], [x1, y, z], [x1, y, z1], [x, y, z1], [x, y1, z], [x1, y1, z], [x1, y1, z1], [x, y1, z1]];
        for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)] {
            lines.push(WorldLine::new(c[i], c[j], 0x6600_0000, 2.0, WorldDepth::Tested));
        }
    }
    let _ = draw.lines(&lines);
}

/// RenderBlockOutlineHook.showPartPlacementPreview / showFacadePlacementPreview (`showPlacementPreview`): with a part
/// or a facade in the main hand, the boxes it would have where using it puts it (`place_target`'s rule: the aimed
/// cable bus's side when free and not sneaking; otherwise a part's own block in the replaceable spot in front, on its
/// side toward the aimed block). Drawn as Java's renderBoxes draws a preview: white lines at alpha 0.6 (an aimed
/// part's outline is black at 0.4).
pub(crate) fn draw_placement_preview(host: &dyn ClientHost, draw: &mut dyn WorldDrawContext) {
    if !crate::config::config().show_placement_preview {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let e = player.entity();
    let Some(stack) = LivingRef::new(e).hand_item_owned(host, Hand::Main) else { return };
    let item = crate::cells::sid(&stack);
    let facade = item == "ae2:facade";
    if !facade && !hostable(item) {
        return;
    }
    let Some(CrosshairTarget::Block { pos, hit, .. }) = host.crosshair_target() else { return };
    let pos = [pos.x, pos.y, pos.z];
    let Some(side) = side_of(hit.face) else { return };
    let sneaking = e.is_shift_key_down(host).unwrap_or(false) || e.is_crouching(host).unwrap_or(false);
    let dim = host.dimension();
    let free_on = |p: Pos, s: usize| drawn_at(dim, p).is_some_and(|d| if facade { d.cell.facades[s].is_none() } else { d.cell.parts[s].is_none() });
    let at = [pos[0] + hit.face[0], pos[1] + hit.face[1], pos[2] + hit.face[2]];
    let target = if sneaking {
        None
    } else if free_on(pos, side) {
        Some((pos, side))
    } else if free_on(at, side ^ 1) {
        // The cable bus in front, on its side toward the aimed block.
        Some((at, side ^ 1))
    } else {
        None
    };
    // A part's own block, against the aimed block (`part_placement`), in a replaceable spot in front.
    let target = target.or_else(|| {
        if facade {
            return None;
        }
        let free = host.level(dim).and_then(|l| l.block_state(host, at)).and_then(|s| host.block_states().replaceable(s)).unwrap_or(false);
        free.then_some((at, side ^ 1))
    });
    let Some((at, s)) = target else { return };
    let boxes = if facade { vec![facade_box(s)] } else { part_boxes(item, s) };
    let o = at.map(f64::from);
    let mut lines = Vec::new();
    for b in boxes {
        let (x, y, z, x1, y1, z1) = (b[0] + o[0], b[1] + o[1], b[2] + o[2], b[3] + o[0], b[4] + o[1], b[5] + o[2]);
        let c = [[x, y, z], [x1, y, z], [x1, y, z1], [x, y, z1], [x, y1, z], [x1, y1, z], [x1, y1, z1], [x, y1, z1]];
        for (i, j) in [(0, 1), (1, 2), (2, 3), (3, 0), (4, 5), (5, 6), (6, 7), (7, 4), (0, 4), (1, 5), (2, 6), (3, 7)] {
            lines.push(WorldLine::new(c[i], c[j], 0x99FF_FFFF, 2.0, WorldDepth::Tested));
        }
    }
    let _ = draw.lines(&lines);
}

/// A quick move in a cable bus menu: the acting player's open part (node, side, its own slot count).
pub(crate) fn quick_move_part(host: &dyn ServerHost, pos: Pos, entity: &Fields) -> Option<(Pos, usize, usize)> {
    let player = host.players().acting_player()?.uuid();
    let (cpos, side) = with_open(|o| o.players.get(&player).copied())?;
    if cpos != pos {
        debug(&format!("bus: quick move at {pos:?}: the player's open part is at {cpos:?}"));
        return None;
    }
    // The block entity is out of the world while `menu_quick_move` runs (the hook has it as `entity`): its parts are
    // read from it, not through `cell` (which can't find it then).
    let id = read_cell(&entity.nbt).parts[side].clone()?;
    Some((hosted(pos, side), side, own_slots(&id)))
}

/// How many slots a part's own menu has.
pub(crate) fn own_slots(id: &str) -> usize {
    if let Some((_, n)) = crate::parts::menu_of(id) {
        return n;
    }
    match crate::api::hosts::base_of(id) {
        "ae2:terminal" => 1 + crate::storage::VIEW_CELLS,
        "ae2:crafting_terminal" => 11 + crate::storage::VIEW_CELLS,
        "ae2:pattern_encoding_terminal" => 3 + crate::storage::VIEW_CELLS,
        "ae2:pattern_access_terminal" => 1,
        "ae2:cable_pattern_provider" => 9 + crate::api::hosts::provider_slots(id),
        _ => 0,
    }
}

/// The node a click on a cell is on (the part under the hit point), for items used on parts (memory cards).
pub(crate) fn aimed_node(host: &dyn Host, level: LevelRef, click: &BlockClick<'_>) -> Option<Pos> {
    let pos = click.pos;
    let c = cell(host, level, pos)?;
    let at = rel_point(pos, click.hit.point);
    let eye = host
        .player(click.player)
        .and_then(|p| p.entity().eye_position(host))
        .map(|e| [e[0] - f64::from(pos[0]), e[1] - f64::from(pos[1]), e[2] - f64::from(pos[2])]);
    let side = pick_click(&c, at, click.hit.face, eye).filter(|s| *s < 6)?;
    c.parts[side].as_ref()?;
    Some(hosted(pos, side))
}

/// Jade on a cell: the aimed part (its id and node), else the cable.
pub(crate) fn jade_target(host: &dyn Host, pos: Pos, block: &str, hit: Option<[f64; 3]>) -> Option<(String, Pos)> {
    if !is_cell_block(block) {
        return None;
    }
    let level = here(host)?;
    let c = cell(host, level, pos)?;
    let at = hit.map(|h| [h[0] - f64::from(pos[0]), h[1] - f64::from(pos[1]), h[2] - f64::from(pos[2])]);
    match at.and_then(|a| pick_point(&c, a)) {
        Some(s) if s < 6 => Some((c.parts[s].clone()?, hosted(pos, s))),
        _ => Some((c.cable, pos)),
    }
}

/// Puts a stack into a hosted part's slot (else the block entity's).
pub(crate) fn set_item_slot(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, slot: usize, stack: Option<ItemStack>) -> bool {
    let (at, i) = if is_hosted(pos) {
        if slot >= SLOTS {
            return false;
        }
        let (c, side) = host_cell(pos);
        (c, side * SLOTS + slot)
    } else {
        (pos, slot)
    };
    let Some(be) = host.block_entity(level, at) else { return false };
    host.transaction(|host, tx| be.set_item_slot(host, tx, i as u32, stack.clone()).map_err(|_| ())).is_ok()
}

// ---- Capabilities by side: each side answers as its own part would

/// Filtered Import for the cell's `slot` (`can_place_item`): the advanced provider part on that side answers.
pub(crate) fn return_admits(cell: &Fields, slot: usize, offered: &ItemStack) -> Option<bool> {
    let side = slot / SLOTS;
    let id = read_cell(&cell.nbt).parts.get(side)?.clone()?;
    if !crate::api::hosts::is_advanced(&id) {
        return None;
    }
    let part = side_fields(cell, side);
    crate::autocraft::return_admits(&id, &part.nbt, &part.items, slot % SLOTS, offered)
}

/// A side's run of the cell's slots or tanks.
pub(crate) struct Slice<R: 'static> {
    pub(crate) inner: Capability<dyn ResourceHandler<R>>,
    pub(crate) base: usize,
    pub(crate) len: usize,
}

impl<R: 'static> ResourceHandler<R> for Slice<R> {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        self.inner.size(host).saturating_sub(self.base).min(self.len)
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<R> {
        (index < self.len).then(|| self.inner.resource(host, self.base + index)).flatten()
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if index < self.len { self.inner.amount(host, self.base + index) } else { 0 }
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: Option<&R>) -> u32 {
        if index < self.len { self.inner.capacity(host, self.base + index, resource) } else { 0 }
    }
    fn is_valid(&self, host: &mut dyn ServerHost, index: usize, resource: &R) -> bool {
        index < self.len && self.inner.is_valid(host, self.base + index, resource)
    }
    fn insert_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index < self.len { self.inner.insert_at(host, tx, self.base + index, resource, amount).map(|n| n.min(amount)) } else { Ok(0) }
    }
    fn extract_at(&self, host: &mut dyn ServerHost, tx: &TransactionContext, index: usize, resource: &R, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        if index < self.len { self.inner.extract_at(host, tx, self.base + index, resource, amount).map(|n| n.min(amount)) } else { Ok(0) }
    }
}

/// Nothing on that side (an energy buffer the cell keeps for its acceptors answers no other side).
pub(crate) struct NoEnergy;

impl EnergyHandler for NoEnergy {
    fn amount(&self, _host: &mut dyn ServerHost) -> u32 {
        0
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        0
    }
    fn insert(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
}

/// The part on the asked side, its node and the side's index.
fn side_part(host: &dyn Host, at: &BlockSide) -> Option<(String, Pos, usize)> {
    let d = match at.side? {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        _ => [1, 0, 0],
    };
    let side = side_of(d)?;
    let id = cell(host, at.level, at.pos)?.parts[side].clone()?;
    Some((id, hosted(at.pos, side), side))
}

/// The part on the asked side, from the cell's saved data (what `cell` caches): for the providers' presence.
fn side_part_view(level: &dyn LevelHost, at: &BlockSide, be: BlockEntityRef) -> Option<String> {
    let d = match at.side? {
        Direction::Down => [0, -1, 0],
        Direction::Up => [0, 1, 0],
        Direction::North => [0, 0, -1],
        Direction::South => [0, 0, 1],
        Direction::West => [-1, 0, 0],
        _ => [1, 0, 0],
    };
    let side = side_of(d)?;
    read_cell(&level.block_entity_data(be)?).parts[side].clone()
}

/// Whether `items` answers on this side (a hosted interface, provider or item tunnel there).
pub(crate) fn items_present(level: &dyn LevelHost, at: &BlockSide, _: BlockState, be: BlockEntityRef) -> bool {
    let id = side_part_view(level, at, be);
    matches!(id.as_deref().and_then(crate::net::ae2_name), Some("interface" | "pattern_provider" | "item_p2p_tunnel"))
}

/// Whether `fluids` answers on this side (a hosted provider, interface or fluid tunnel there).
pub(crate) fn fluids_present(level: &dyn LevelHost, at: &BlockSide, _: BlockState, be: BlockEntityRef) -> bool {
    let id = side_part_view(level, at, be);
    matches!(id.as_deref().and_then(crate::net::ae2_name), Some("pattern_provider" | "interface" | "fluid_p2p_tunnel"))
}

/// Whether `energy` answers: everywhere but a hosted energy acceptor's side (the game's own answers there).
pub(crate) fn energy_present(level: &dyn LevelHost, at: &BlockSide, _: BlockState, be: BlockEntityRef) -> bool {
    let id = side_part_view(level, at, be);
    id.as_deref().and_then(crate::net::ae2_name) != Some("energy_acceptor")
}

/// ITEMS on a cell's side: a hosted interface's nine stored stacks, a provider's nine return slots, an item tunnel.
pub(crate) fn items(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<ItemResource>>> {
    let (id, node, side) = side_part(&*host, &at)?;
    let at_node = BlockSide { level: at.level, pos: node, side: at.side };
    match crate::net::ae2_name(&id)? {
        "interface" => {
            let inner = at.level.capability(host, &ITEMS, at.pos, None)?;
            crate::parts::interface_over(host, at.level, node, Box::new(Slice { inner, base: side * SLOTS, len: 9 }))
        }
        "pattern_provider" => {
            let inner = at.level.capability(host, &ITEMS, at.pos, None)?;
            Some(Box::new(Slice { inner, base: side * SLOTS + 9, len: 9 }))
        }
        "item_p2p_tunnel" => crate::parts::p2p_items(host, at_node),
        _ => None,
    }
}

/// FLUIDS on a cell's side: a provider's return tanks, a fluid tunnel.
pub(crate) fn fluids(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn ResourceHandler<FluidResource>>> {
    let (id, node, side) = side_part(&*host, &at)?;
    match crate::net::ae2_name(&id)? {
        "pattern_provider" => {
            let inner = at.level.capability(host, &FLUIDS, at.pos, None)?;
            Some(Box::new(Slice { inner, base: side * TANKS, len: TANKS }))
        }
        "fluid_p2p_tunnel" => crate::parts::p2p_fluids(host, BlockSide { level: at.level, pos: node, side: at.side }),
        "interface" => {
            let inner = at.level.capability(host, &FLUIDS, at.pos, None)?;
            crate::iface_fluids::fluids_over(host, at.level, node, Box::new(Slice { inner, base: side * TANKS, len: crate::iface_fluids::TANKS }))
        }
        _ => None,
    }
}

/// ENERGY on a cell's side: a hosted energy acceptor (the cell's FE buffer, into the network at its tick), an FE
/// tunnel; nothing on the other sides.
pub(crate) fn energy(host: &mut dyn ServerHost, at: BlockSide) -> Option<Box<dyn EnergyHandler>> {
    let Some((id, node, _)) = side_part(&*host, &at) else { return Some(Box::new(NoEnergy)) };
    match crate::net::ae2_name(&id) {
        Some("energy_acceptor") => None,
        Some("fe_p2p_tunnel") => crate::parts::p2p_energy(host, BlockSide { level: at.level, pos: node, side: at.side }).or(Some(Box::new(NoEnergy))),
        _ => Some(Box::new(NoEnergy)),
    }
}

// ---- The wrench (IAEWrench on a part: sneak-use takes it off into the inventory)

pub(crate) fn wrench(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(&*host)?;
    let pos = click.pos;
    let c = cell(&*host, level, pos)?;
    let player = host.player(click.player)?;
    let e = player.entity();
    if !(e.is_shift_key_down(&*host).unwrap_or(false) || e.is_crouching(&*host).unwrap_or(false)) {
        return None;
    }
    let at = [click.hit.point[0] - f64::from(pos[0]), click.hit.point[1] - f64::from(pos[1]), click.hit.point[2] - f64::from(pos[2])];
    let what = pick_point(&c, at)?;
    let feet = e.position(&*host)?;
    take(host, level, pos, &c, what, Some(feet), false);
    Some(InteractionResult::SuccessServer)
}

#[cfg(test)]
mod pick_tests {
    use super::*;

    fn bus(parts: &[(usize, &str)]) -> Cell {
        let mut c = Cell { cable: "ae2:fluix_glass_cable".to_owned(), ..Cell::default() };
        for (s, id) in parts {
            c.parts[*s] = Some((*id).to_owned());
        }
        c
    }

    /// The centre of side `s`'s outer face, block-relative.
    fn face_centre(s: usize) -> [f64; 3] {
        let mut p = [0.5; 3];
        p[side_axis(s)] = if s % 2 == 1 { 1.0 } else { 0.0 };
        p
    }

    #[test]
    fn face_centres_pick_their_part() {
        for s in 0..6 {
            let c = bus(&[(s, "ae2:storage_monitor")]);
            assert_eq!(pick_point(&c, face_centre(s)), Some(s), "side {s}");
            assert_eq!(pick_click(&c, face_centre(s), SIDES[s], None), Some(s), "side {s}");
            // A monitor's frame edge (outside its box, on the plate) is still the part.
            let mut edge = face_centre(s);
            edge[(side_axis(s) + 1) % 3] = 0.03;
            assert_eq!(pick_click(&c, edge, SIDES[s], None), Some(s), "edge of {s}");
        }
        // The cable's own face centre where no part is: the cable.
        let c = bus(&[(3, "ae2:conversion_monitor")]);
        assert_eq!(pick_click(&c, face_centre(2), SIDES[2], None), Some(12));
        assert_eq!(pick_point(&c, [0.5, 0.5, 0.5]), Some(12));
    }

    #[test]
    fn a_ray_finds_the_part_behind_a_centre_point() {
        // A point at the cell's centre (a tool that reports the block's centre): the eye's ray through it meets the
        // south monitor first.
        let c = bus(&[(3, "ae2:storage_monitor")]);
        let eye = Some([0.5, 0.6, 3.0]);
        assert_eq!(pick_click(&c, [0.5, 0.5, 0.5], SIDES[3], eye), Some(3));
        // Seen from the north (no part there), the cable.
        assert_eq!(pick_click(&c, [0.5, 0.5, 0.5], SIDES[2], Some([0.5, 0.5, -3.0])), Some(12));
    }

    #[test]
    fn a_quartz_fiber_is_aimed_on_its_arm() {
        // fixE: the in-game cell: a smart cable, the fiber on its east face. The cell's shape there is the east arm
        // (5..11 across); a hit on that arm's top, past the core, is the fiber, not the cable.
        let mut c = bus(&[(5, "ae2:quartz_fiber")]);
        c.cable = "ae2:fluix_smart_cable".to_owned();
        assert_eq!(pick_point(&c, [13.0 / 16.0, 11.0 / 16.0, 0.5]), Some(5));
        assert_eq!(pick_point(&c, [1.0, 0.5, 0.5]), Some(5));
        // The core and the far side are still the cable.
        assert_eq!(pick_point(&c, [0.5, 11.0 / 16.0, 0.5]), Some(12));
        assert_eq!(pick_point(&c, [3.0 / 16.0, 11.0 / 16.0, 0.5]), Some(12));
        // Its rod is AE2's part box, from the core out to the face, and its piece is the east rod.
        assert_eq!(part_boxes("ae2:quartz_fiber", 5), vec![[10.0 / 16.0, 6.0 / 16.0, 6.0 / 16.0, 1.0, 10.0 / 16.0, 10.0 / 16.0]]);
        assert_eq!(fiber_model_id(5), "ae2:block/hz_part/quartz_fiber_bus_east");
        // A bus keeps its cable arm: a hit on it is the cable.
        let mut b = bus(&[(5, "ae2:export_bus")]);
        b.cable = "ae2:fluix_smart_cable".to_owned();
        assert_eq!(pick_point(&b, [11.5 / 16.0, 11.0 / 16.0, 0.5]), Some(12));
    }

    #[test]
    fn every_fiber_rod_is_its_part_box() {
        // fixE: the generated rods (tools/make_cables.py `fiber_models`) are the quartz fiber's boxes on each side.
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ae2/models");
        for s in 0..6 {
            let id = fiber_model_id(s);
            let path = root.join(format!("{}.json", id.strip_prefix("ae2:").unwrap()));
            let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{id}: {e}"));
            let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(&text).unwrap();
            let e = &v["elements"][0];
            let px: Vec<f64> = e["from"].as_array().unwrap().iter().chain(e["to"].as_array().unwrap()).map(|n| n.as_f64().unwrap()).collect();
            let want: Vec<f64> = part_boxes("ae2:quartz_fiber", s)[0].iter().map(|v| v * 16.0).collect();
            assert_eq!(px, want, "{id}");
            assert_eq!(e["faces"].as_object().unwrap().len(), 6, "{id}");
        }
    }

    #[test]
    fn points_relative_or_world() {
        assert_eq!(rel_point([5, 101, 72], [5.5, 101.5, 73.0]), [0.5, 0.5, 1.0]);
        // Already relative.
        assert_eq!(rel_point([5, 101, 72], [0.5, 0.5, 1.0]), [0.5, 0.5, 1.0]);
        // Negative coordinates.
        assert_eq!(rel_point([-3, 60, -9], [-2.5, 61.0, -8.5]), [0.5, 1.0, 0.5]);
    }
}

#[cfg(test)]
mod w1_tests {
    use super::*;

    fn cell_of(cable: &str, parts: &[(usize, &str)], facades: &[(usize, &str)]) -> Cell {
        let mut c = Cell { cable: cable.to_owned(), ..Cell::default() };
        for (s, id) in parts {
            c.parts[*s] = Some((*id).to_owned());
        }
        for (s, id) in facades {
            c.facades[*s] = Some((*id).to_owned());
        }
        c
    }

    #[test]
    fn a_part_takes_its_side_and_keeps_the_core() {
        let plain = cell_of("ae2:fluix_glass_cable", &[], &[]);
        assert_eq!(cable_look(&plain, 0b110000), (0b110000, false));
        // An export bus on top: no arm to the neighbour above, an arm to the bus instead, and the core.
        let bus = cell_of("ae2:fluix_glass_cable", &[(1, "ae2:export_bus")], &[]);
        assert_eq!(cable_look(&bus, 0b000011), (0b000011, true));
        // A dense cable reaches its parts with its core.
        let dense = cell_of("ae2:fluix_smart_dense_cable", &[(1, "ae2:export_bus")], &[]);
        assert_eq!(cable_look(&dense, 0b000011), (0b000001, true));
        // The anchor wants no arm; a quartz fiber keeps the core without one.
        let rods = cell_of("ae2:fluix_glass_cable", &[(2, "ae2:cable_anchor"), (3, "ae2:quartz_fiber")], &[]);
        assert_eq!(cable_look(&rods, 0b110000), (0b110000, true));
    }

    #[test]
    fn shapes_are_the_cable_parts_and_facades() {
        let plain = cell_of("ae2:fluix_glass_cable", &[], &[]);
        let s = shapes_of(&plain, 0, false);
        assert_eq!(s.outline, vec![[0.375, 0.375, 0.375, 0.625, 0.625, 0.625]]);
        assert_eq!(s.outline, s.collision);
        // A run east-west: the core and two arms.
        assert_eq!(shapes_of(&plain, 0b110000, false).outline.len(), 3);
        // A facade on the south: its plate is picked; Java's one-pixel box collides (to 15.9 for an item entity).
        let f = cell_of("ae2:fluix_covered_cable", &[], &[(3, "minecraft:stone")]);
        let s = shapes_of(&f, 0, false);
        assert!(s.outline.contains(&facade_box(3)));
        assert!(s.collision.contains(&[0.0, 0.0, 15.0 / 16.0, 1.0, 1.0, 1.0]));
        let items = shapes_of(&f, 0, true).collision;
        assert!(items.iter().any(|b| (b[2] - 15.0 / 16.0).abs() < 1e-9 && (b[5] - 15.9 / 16.0).abs() < 1e-9));
        // A storage bus's three boxes join the core and its arm.
        let sb = cell_of("ae2:fluix_glass_cable", &[(4, "ae2:storage_bus")], &[]);
        assert_eq!(shapes_of(&sb, 0, false).outline.len(), 1 + 1 + 3);
    }

    #[test]
    fn a_full_cell_stays_under_the_box_limit() {
        let all: Vec<(usize, &str)> = (0..6).map(|s| (s, "ae2:export_bus")).collect();
        let fac: Vec<(usize, &str)> = (0..6).map(|s| (s, "minecraft:stone")).collect();
        let c = cell_of("ae2:fluix_glass_cable", &all, &fac);
        let s = shapes_of(&c, 63, false);
        assert!(s.outline.len() <= 64 && s.collision.len() <= 64, "{} {}", s.outline.len(), s.collision.len());
        for b in s.outline.iter().chain(&s.collision) {
            assert!((0..3).all(|i| b[i] <= b[i + 3] && b[i] >= 0.0 && b[i + 3] <= 1.0), "{b:?}");
        }
    }

    #[test]
    fn a_cell_without_parts_is_idle() {
        let mut nbt = Compound::new();
        write_cell(&mut nbt, &cell_of("ae2:fluix_glass_cable", &[], &[(0, "minecraft:stone")]));
        assert!(idle(&nbt));
        write_cell(&mut nbt, &cell_of("ae2:fluix_glass_cable", &[(5, "ae2:terminal")], &[]));
        assert!(!idle(&nbt));
    }

    #[test]
    fn every_cable_is_an_item_and_the_plain_ones_have_no_block_entity() {
        let items = cable_items();
        assert_eq!(items.len(), 85);
        assert!(items.iter().all(|c| crate::net::cable(c).is_some()));
        let plain = plain_cable_blocks();
        assert_eq!(plain.len(), 51);
        assert!(plain.iter().all(|c| items.contains(c) && crate::cable_lights::smart(c).is_none()));
    }

    #[test]
    fn legacy_blocks_and_what_they_become() {
        assert_eq!(legacy_of("ae2:fluix_glass_cable"), Some(Legacy::Cable("ae2:fluix_glass_cable".into())));
        assert_eq!(legacy_of("ae2:red_smart_dense_cable"), Some(Legacy::Cable("ae2:red_smart_dense_cable".into())));
        assert_eq!(legacy_of("ae2:hz_fcable_red_smart_cable"), Some(Legacy::Cable("ae2:red_smart_cable".into())));
        assert_eq!(legacy_of("ae2:hz_fcb1_37"), Some(Legacy::Cell));
        assert_eq!(legacy_of("ae2:hz_fcl15_3"), Some(Legacy::Cell));
        assert_eq!(legacy_of("ae2:hz_paint_lit2"), Some(Legacy::Paint(2)));
        assert_eq!(legacy_of("ae2:hz_dark_monitor_lit"), Some(Legacy::Panel("ae2:dark_monitor")));
        for stays in ["ae2:cable_bus", "ae2:drive", "ae2:paint", "ae2:monitor", "ae2:hz_crank_handle", "ae2:hz_sky_stone_chest_lid", "minecraft:stone"] {
            assert_eq!(legacy_of(stays), None, "{stays}");
        }
    }

    #[test]
    fn a_plain_cable_becomes_a_cable_bus_holding_it() {
        let state = "ae2:fluix_smart_cable[down=false,east=true,north=false,south=false,up=false,west=true,x_core=false]";
        let mut lights = Compound::new();
        lights.insert(java("lights"), Tag::Int(5));
        let (to, nbt) = migrate_target(&legacy_of("ae2:fluix_smart_cable").unwrap(), state, &lights);
        assert_eq!(to, "ae2:cable_bus[light_level=0,waterlogged=false]");
        assert_eq!(read_cell(&nbt), cell_of("ae2:fluix_smart_cable", &[], &[]));
        assert!(idle(&nbt));
    }

    #[test]
    fn a_twin_keeps_its_parts_facades_settings_and_slots_layout() {
        // A twin's compound: a terminal (with its settings) on top, an ME tunnel with its frequency north, a facade
        // south and the energy, in the cable bus layout, which W1 keeps.
        let mut nbt = Compound::new();
        write_cell(&mut nbt, &cell_of("ae2:lime_covered_cable", &[(1, "ae2:terminal"), (2, "ae2:me_p2p_tunnel")], &[(3, "minecraft:oak_planks")]));
        let mut own = Compound::new();
        own.insert(java("sort_by"), Tag::String(java("AMOUNT")));
        let Some(Tag::Compound(mut p1)) = nbt.get(&java("p1")).cloned() else { panic!("no p1") };
        p1.insert(java("nbt"), Tag::Compound(own));
        nbt.insert(java("p1"), Tag::Compound(p1));
        let mut freq = Compound::new();
        freq.insert(java("freq"), Tag::Long(-4242));
        let Some(Tag::Compound(mut p2)) = nbt.get(&java("p2")).cloned() else { panic!("no p2") };
        p2.insert(java("nbt"), Tag::Compound(freq));
        nbt.insert(java("p2"), Tag::Compound(p2));
        nbt.insert(java("energy"), Tag::Long(1234));
        let (to, out) = migrate_target(&Legacy::Cell, "ae2:hz_fcb1_37[rotation=5]", &nbt);
        assert_eq!(to, "ae2:cable_bus[light_level=0,waterlogged=false]");
        assert_eq!(out, nbt);
        let c = read_cell(&out);
        assert_eq!(c.parts[1].as_deref(), Some("ae2:terminal"));
        assert_eq!(c.parts[2].as_deref(), Some("ae2:me_p2p_tunnel"));
        assert_eq!(c.facades[3].as_deref(), Some("minecraft:oak_planks"));
    }

    #[test]
    fn lit_twins_go_back_to_their_blocks() {
        let (to, _) = migrate_target(&Legacy::Paint(1), "ae2:hz_paint_lit1[rotation=0]", &Compound::new());
        assert_eq!(to, "ae2:paint[light_level=1]");
        let (to, _) = migrate_target(&Legacy::Panel("ae2:monitor"), "ae2:hz_monitor_lit[facing=east,powered=true,x_front=true]", &Compound::new());
        assert_eq!(to, "ae2:monitor[facing=east,powered=true,x_front=true]");
    }

    #[test]
    fn the_cable_bus_is_declared_as_javas() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let text = std::fs::read_to_string(root.join("data/ae2/sunrise/block/cable_bus.json")).unwrap();
        let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(&text).unwrap();
        assert_eq!(v["shapes_from_block_entity"], true);
        assert_eq!(v["item"], false);
        assert_eq!(v["state_properties"]["light_level"]["values"].as_array().unwrap().len(), 16);
        assert_eq!(v["state_properties"]["waterlogged"]["type"], "boolean");
        assert_eq!(v["state_light"]["values"]["15"], 15);
        // Each cable is an item; its old block keeps no item.
        for c in cable_items() {
            let name = c.strip_prefix("ae2:").unwrap();
            assert!(root.join(format!("data/ae2/sunrise/item/{name}.json")).exists(), "{c}");
            let path = root.join(format!("data/ae2/sunrise/block/{name}.json"));
            let b: mod_api::serde_json::Value = mod_api::serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
            assert_eq!(b["item"], false, "{c}");
        }
    }

    #[test]
    fn block_state_cuts_steps_1_and_2_are_valid_and_keep_migration() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("data/ae2/sunrise/block");
        let template_props = |t: &str| -> &'static [(&'static str, usize)] {
            match t {
                "minecraft:barrel" => &[("facing", 6), ("open", 2)],
                "minecraft:skeleton_skull" => &[("rotation", 16), ("powered", 2)],
                "minecraft:shulker_box" => &[("facing", 6)],
                "minecraft:chorus_plant" => &[("north", 2), ("south", 2), ("east", 2), ("west", 2), ("up", 2), ("down", 2)],
                "minecraft:cobblestone_wall" => &[("north", 3), ("south", 3), ("east", 3), ("west", 3), ("up", 2), ("waterlogged", 2)],
                "minecraft:quartz_stairs" | "minecraft:stone_stairs" => &[("facing", 4), ("half", 2), ("shape", 5), ("waterlogged", 2)],
                "minecraft:smooth_quartz_slab" | "minecraft:stone_slab" => &[("type", 3), ("waterlogged", 2)],
                "minecraft:quartz_pillar" => &[("axis", 3)],
                "minecraft:amethyst_cluster" | "minecraft:large_amethyst_bud" | "minecraft:medium_amethyst_bud" | "minecraft:small_amethyst_bud" => &[("facing", 6), ("waterlogged", 2)],
                "minecraft:end_rod" => &[("facing", 6)],
                "minecraft:beacon" | "minecraft:iron_block" | "minecraft:glass" | "minecraft:quartz_block" | "minecraft:amethyst_block" | "minecraft:budding_amethyst" => &[],
                other => panic!("unrecognized template {other}"),
            }
        };
        let crafting = [
            "crafting_unit", "crafting_accelerator", "crafting_monitor",
            "1k_crafting_storage", "4k_crafting_storage", "16k_crafting_storage", "64k_crafting_storage", "256k_crafting_storage",
        ];
        let mut total_blocks = 0usize;
        let mut total_states = 0usize;
        let mut legacy_count = 0usize;
        let mut legacy_states = 0usize;
        let mut crafting_states = 0usize;
        for entry in std::fs::read_dir(&root).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let name = path.file_stem().unwrap().to_str().unwrap().to_owned();
            let v: mod_api::serde_json::Value = mod_api::serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap_or_else(|e| panic!("{name}: {e}"));
            let tmpl = v["template"].as_str().unwrap_or_else(|| panic!("{name}: missing template"));
            let mut props: std::collections::BTreeMap<String, usize> = template_props(tmpl).iter().map(|(k, n)| ((*k).to_owned(), *n)).collect();
            if let Some(sp) = v.get("state_properties").and_then(|x| x.as_object()) {
                for (k, spec) in sp {
                    let n = match spec["type"].as_str().unwrap() {
                        "boolean" => 2,
                        "enum" => spec["values"].as_array().unwrap().len(),
                        "int" => (spec["max"].as_i64().unwrap() - spec["min"].as_i64().unwrap() + 1) as usize,
                        other => panic!("{name}.{k}: unknown type {other}"),
                    };
                    props.insert(k.clone(), n);
                }
            }
            if let Some(ds) = v.get("default_state").and_then(|x| x.as_object()) {
                for k in ds.keys() {
                    assert!(props.contains_key(k), "{name}: default_state key {k} not declared");
                }
            }
            let states: usize = props.values().product();
            total_blocks += 1;
            total_states += states;
            if name.starts_with("hz_fcb") || name.starts_with("hz_fcl") || name.starts_with("hz_fcable_") {
                assert_eq!(tmpl, "minecraft:beacon", "{name}: expected single-state beacon template");
                assert_eq!(states, 1, "{name}: legacy twin must have 1 state");
                assert!(v["properties"]["light"].is_i64(), "{name}: explicit light required on beacon template");
                assert!(legacy_of(&format!("ae2:{name}")).is_some(), "{name}: still recognized for migration");
                legacy_count += 1;
                legacy_states += states;
            }
            if crafting.contains(&name.as_str()) {
                assert_eq!(tmpl, "minecraft:beacon", "{name}: should be off barrel template");
                assert_eq!(v["properties"]["light"].as_i64(), Some(0), "{name}: beacon light must be cleared");
                assert!(!props.contains_key("open"), "{name}: must not keep barrel open property");
                assert_eq!(props.contains_key("facing"), name == "crafting_monitor", "{name}: facing mismatch");
                crafting_states += states;
            }
        }
        assert_eq!(total_blocks, 1142);
        assert_eq!(legacy_count, 917);
        assert_eq!(legacy_states, 917);
        assert_eq!(crafting_states, 7_808);
        assert_eq!(total_states, 40_084);
        // Saved legacy fcable states with stripped x_* properties still migrate to the real cable bus.
        let (to, out) = migrate_target(&legacy_of("ae2:hz_fcable_fluix_smart_cable").unwrap(), "ae2:hz_fcable_fluix_smart_cable[x_north=true,x_lights=4]", &Compound::new());
        assert_eq!(to, "ae2:cable_bus[light_level=0,waterlogged=false]");
        assert_eq!(read_cell(&out), cell_of("ae2:fluix_smart_cable", &[], &[]));
    }
}

#[cfg(test)]
mod repeat_click_tests {
    use super::*;

    #[test]
    fn a_click_heard_again_within_four_ticks_is_the_same_click() {
        let t0 = std::time::Instant::now();
        let player = 0xA11CE_u128;
        let cell = [1, 64, 2];
        assert!(!repeat_click(player, "minecraft:overworld", cell, 3, t0));
        // Round 3: the empty-hand repeat a tick later.
        assert!(repeat_click(player, "minecraft:overworld", cell, 3, t0 + std::time::Duration::from_millis(50)));
        // Another part of the cell, another level or later: a new click.
        assert!(!repeat_click(player, "minecraft:overworld", cell, 2, t0 + std::time::Duration::from_millis(60)));
        assert!(!repeat_click(player, "minecraft:the_nether", cell, 2, t0 + std::time::Duration::from_millis(70)));
        assert!(!repeat_click(player, "minecraft:the_nether", cell, 2, t0 + std::time::Duration::from_millis(400)));
    }
}

#[cfg(test)]
mod s6_tests {
    use super::*;

    fn nbt(cable: &str, part: &str) -> Compound {
        let mut c = Cell { cable: cable.to_owned(), ..Cell::default() };
        c.parts[2] = Some(part.to_owned());
        let mut n = Compound::new();
        write_cell(&mut n, &c);
        n
    }

    #[test]
    fn only_the_server_caches_cells() {
        let (dim, pos) = ("minecraft:overworld", [5600, 1, 0]);
        let part = |c: Option<Cell>| c.and_then(|c| c.parts[2].clone());
        let before = update_tag(&nbt("ae2:fluix_glass_cable", "ae2:interface"));
        assert_eq!(part(cell_from(false, dim, pos, || Some(before))).as_deref(), Some("ae2:interface"));
        assert!(with_cells(|t| !t.contains_key(&(dim, pos))));
        let after = update_tag(&nbt("ae2:fluix_glass_cable", "ae2:storage_bus"));
        assert_eq!(part(cell_from(false, dim, pos, || Some(after))).as_deref(), Some("ae2:storage_bus"));
        let saved = nbt("ae2:fluix_glass_cable", "ae2:interface");
        assert_eq!(part(cell_from(true, dim, pos, || Some(saved))).as_deref(), Some("ae2:interface"));
        assert_eq!(part(cell_from(true, dim, pos, || None)).as_deref(), Some("ae2:interface"));
        with_cells(|t| t.remove(&(dim, pos)));
    }

    #[test]
    fn a_drawn_cell_belongs_to_its_dimension() {
        let (overworld, nether, pos) = ("minecraft:overworld", "minecraft:the_nether", [5700, 1, 0]);
        let part = |c: Option<Cell>| c.and_then(|c| c.parts[2].clone());
        note_drawn(overworld, pos, drawn_of(&update_tag(&nbt("ae2:fluix_glass_cable", "ae2:interface"))));
        assert!(is_drawn_cell(overworld, pos));
        assert!(!is_drawn_cell(nether, pos));
        assert_eq!(part(cell_from(false, nether, pos, || None)), None);
        note_drawn(nether, pos, drawn_of(&update_tag(&nbt("ae2:fluix_glass_cable", "ae2:storage_bus"))));
        assert_eq!(part(cell_from(false, overworld, pos, || None)).as_deref(), Some("ae2:interface"));
        assert_eq!(part(cell_from(false, nether, pos, || None)).as_deref(), Some("ae2:storage_bus"));
        if let Some(t) = DRAWN.lock().unwrap().as_mut() {
            t.retain(|k, _| k.1 != pos);
        }
    }

    #[test]
    fn item_shapes_are_dropped_by_side() {
        let (dim, pos) = ("minecraft:overworld", [5800, 1, 0]);
        let mut c = Cell { cable: "ae2:fluix_glass_cable".to_owned(), ..Cell::default() };
        c.facades[0] = Some("minecraft:stone".to_owned());
        note_item_shapes(false, dim, pos, &c, 0);
        note_item_shapes(true, dim, pos, &c, 0);
        let held = |client| ITEM_SHAPES.lock().unwrap().as_ref().is_some_and(|t| t.contains_key(&(client, pos)));
        drop_item_shapes(false);
        assert!(!held(false) && held(true));
        drop_item_shapes(true);
        assert!(!held(true));
    }

    #[test]
    fn slot_rules_answer_for_the_asker_only() {
        let mut o = Open { client: Some((1, "ae2:interface".into())), ..Open::default() };
        o.players.insert(7, ([0, 0, 0], 3));
        let at = |_: Pos| Some("ae2:storage_bus".to_owned());
        assert_eq!(open_part(true, &o, Some(7), 3, at).as_deref(), Some("ae2:storage_bus"));
        assert_eq!(open_part(true, &o, Some(7), 1, at), None);
        assert_eq!(open_part(true, &o, Some(8), 1, at), None);
        assert_eq!(open_part(true, &o, None, 3, at), None);
        assert_eq!(open_part(false, &o, None, 1, at).as_deref(), Some("ae2:interface"));
        assert_eq!(open_part(false, &o, Some(7), 3, at), None);

        assert!(open_side_allows(true, &o, Some(7), Some([0, 0, 0]), 3 * SLOTS));
        assert!(!open_side_allows(true, &o, Some(7), Some([0, 0, 0]), SLOTS));
        assert!(open_side_allows(true, &o, Some(8), Some([0, 0, 0]), SLOTS));
        assert!(open_side_allows(false, &o, None, None, SLOTS));
        assert!(!open_side_allows(false, &o, None, None, 3 * SLOTS));
    }

    #[test]
    fn logout_and_level_drop_the_told_aim() {
        let (player, other) = (0x56A, 0x56B);
        let mut aims = AIMS.lock().unwrap();
        let t = aims.get_or_insert_with(HashMap::new);
        t.insert(player, ("minecraft:overworld", [1, 2, 3], 4));
        t.insert(other, ("minecraft:overworld", [1, 2, 3], 4));
        drop(aims);
        assert_eq!(told_aim(player, "minecraft:overworld"), Some(([1, 2, 3], 4)));
        assert_eq!(told_aim(player, "minecraft:the_nether"), None);
        repeat_click(player, "minecraft:overworld", [1, 2, 3], 4, std::time::Instant::now());
        with_open(|o| o.players.insert(player, ([1, 2, 3], 4)));
        logged_out(player);
        assert_eq!(told_aim(player, "minecraft:overworld"), None);
        assert!(with_open(|o| !o.players.contains_key(&player)));
        assert!(!repeat_click(player, "minecraft:overworld", [1, 2, 3], 4, std::time::Instant::now()));
        assert_eq!(told_aim(other, "minecraft:overworld"), Some(([1, 2, 3], 4)));
        logged_out(player);
        logged_out(other);
    }
}

#[cfg(test)]
mod swap_part_tests {
    use super::*;

    #[test]
    fn a_swapped_part_keeps_its_nbt_and_every_other_side() {
        let mut own = Compound::new();
        own.insert(java("hz_owner"), Tag::Long(7));
        let mut nbt = Compound::new();
        let before = Cell {
            cable: "ae2:fluix_glass_cable".to_owned(),
            parts: [None, None, Some("ae2:import_bus".to_owned()), None, Some("ae2:export_bus".to_owned()), None],
            facades: Default::default(),
        };
        write_cell(&mut nbt, &before);
        let Some(Tag::Compound(mut p)) = nbt.get(&java("p2")).cloned() else { panic!("side 2 has a part") };
        p.insert(java("nbt"), Tag::Compound(own.clone()));
        nbt.insert(java("p2"), Tag::Compound(p));

        let after = swapped_part(&read_cell(&nbt), 2, "ae2:io_bus_upgraded").expect("a part is on side 2");
        write_cell(&mut nbt, &after);
        let c = read_cell(&nbt);
        assert_eq!(c.parts[2].as_deref(), Some("ae2:io_bus_upgraded"));
        assert_eq!(c.parts[4].as_deref(), Some("ae2:export_bus"));
        assert_eq!(c.cable, before.cable);
        let Some(Tag::Compound(p)) = nbt.get(&java("p2")) else { panic!("side 2 keeps its compound") };
        assert_eq!(p.get(&java("nbt")), Some(&Tag::Compound(own)));
    }

    #[test]
    fn nothing_is_swapped_without_a_part_or_onto_itself() {
        let c = Cell { parts: [None, None, Some("ae2:import_bus".to_owned()), None, None, None], ..Cell::default() };
        assert_eq!(swapped_part(&c, 3, "ae2:export_bus"), None);
        assert_eq!(swapped_part(&c, 6, "ae2:export_bus"), None);
        assert_eq!(swapped_part(&c, 2, "ae2:import_bus"), None);
    }
}

#[cfg(test)]
mod part_screen_tests {
    use super::*;
    use crate::api::hosts::{HostKind, HostSpec, record_host};

    #[test]
    fn a_crafting_terminal_variant_part_opens_a_screen_as_ae2s_does() {
        record_host(HostSpec::new("tbus:ex_crafting_terminal", HostKind::CraftingTerminal)).expect("record test terminal");
        assert!(part_has_screen("ae2:crafting_terminal"));
        assert!(part_has_screen("tbus:ex_crafting_terminal"));
        assert!(!part_has_screen("ae2:quartz_fiber"));
    }
}

#[cfg(test)]
mod pack_part_tests {
    use super::*;

    fn cell_nbt(parts: &[(usize, &str)]) -> Compound {
        let mut c = Cell { cable: "ae2:fluix_glass_cable".to_owned(), ..Cell::default() };
        for (s, id) in parts {
            c.parts[*s] = Some((*id).to_owned());
        }
        let mut nbt = Compound::new();
        write_cell(&mut nbt, &c);
        nbt
    }

    fn with_own(mut nbt: Compound, side: usize, own: Compound) -> Compound {
        let Some(Tag::Compound(mut p)) = nbt.get(&java(&part_key(side))).cloned() else { panic!("no part on {side}") };
        p.insert(java("nbt"), Tag::Compound(own));
        nbt.insert(java(&part_key(side)), Tag::Compound(p));
        nbt
    }

    fn tank(fluid: &str, amount: i32) -> Tag {
        let mut t = Compound::new();
        t.insert(java("Fluid"), Tag::String(java(fluid)));
        t.insert(java("Amount"), Tag::Int(amount));
        Tag::Compound(t)
    }

    fn named(v: i64) -> Compound {
        let mut own = Compound::new();
        own.insert(java("craftingMode"), Tag::Long(v));
        own
    }

    #[test]
    fn a_sides_nbt_packs_and_unpacks_onto_another_cell() {
        let from = with_own(cell_nbt(&[(2, "ae2:cable_pattern_provider"), (4, "ae2:export_bus")]), 2, named(7));
        let packed = pack_side_nbt(&from, 2);
        assert_eq!(packed, named(7));
        let mut to = cell_nbt(&[(5, "ae2:cable_pattern_provider")]);
        unpack_side_nbt(&mut to, 5, &packed);
        assert_eq!(pack_side_nbt(&to, 5), named(7));
        assert_eq!(read_cell(&to).parts[5].as_deref(), Some("ae2:cable_pattern_provider"));
    }

    #[test]
    fn a_side_without_nbt_packs_to_an_empty_compound() {
        let nbt = cell_nbt(&[(1, "ae2:terminal")]);
        assert_eq!(pack_side_nbt(&nbt, 1), Compound::new());
        assert_eq!(pack_side_nbt(&nbt, 3), Compound::new());
    }

    #[test]
    fn only_a_sides_own_tanks_travel_with_it() {
        let mut nbt = with_own(cell_nbt(&[(1, "ae2:cable_pattern_provider"), (3, "ae2:cable_pattern_provider")]), 1, named(1));
        set_side_tanks(&mut nbt, 1, Some(vec![tank("minecraft:water", 500)]));
        set_side_tanks(&mut nbt, 3, Some(vec![tank("minecraft:lava", 250)]));
        let packed = pack_side_nbt(&nbt, 1);
        assert_eq!(packed.get(&java("craftingMode")), Some(&Tag::Long(1)));
        let Some(Tag::List(tanks)) = packed.get(&java("fluids")) else { panic!("tanks travel") };
        assert_eq!(tanks.len(), TANKS);
        assert_eq!(tanks[0], tank("minecraft:water", 500));
        assert_eq!(tanks[1], empty_tank());
        let mut to = cell_nbt(&[(0, "ae2:cable_pattern_provider")]);
        unpack_side_nbt(&mut to, 0, &packed);
        let Some(Tag::List(all)) = to.get(&java("fluids")) else { panic!("the list is made") };
        assert_eq!(all.len(), 6 * TANKS);
        assert_eq!(all[0], tank("minecraft:water", 500));
        assert!(all[TANKS..].iter().all(|t| *t == empty_tank()));
        // The packed nbt keeps tanks out of the part's own compound.
        let Some(Tag::Compound(p0)) = to.get(&java("p0")) else { panic!("p0") };
        let Some(Tag::Compound(own)) = p0.get(&java("nbt")) else { panic!("own") };
        assert!(own.get(&java("fluids")).is_none());
    }

    #[test]
    fn emptied_tanks_are_cleared_and_no_list_stays_none() {
        let mut nbt = cell_nbt(&[(1, "ae2:cable_pattern_provider")]);
        set_side_tanks(&mut nbt, 1, None);
        assert!(nbt.get(&java("fluids")).is_none());
        set_side_tanks(&mut nbt, 1, Some(vec![tank("minecraft:water", 1)]));
        assert!(side_tanks(&nbt, 1).is_some());
        set_side_tanks(&mut nbt, 1, None);
        assert!(side_tanks(&nbt, 1).is_none());
        assert!(side_tanks(&nbt, 0).is_none());
    }

    #[test]
    fn unpacking_without_tanks_empties_what_the_side_held() {
        let mut nbt = with_own(cell_nbt(&[(2, "ae2:cable_pattern_provider")]), 2, Compound::new());
        set_side_tanks(&mut nbt, 2, Some(vec![tank("minecraft:water", 9)]));
        unpack_side_nbt(&mut nbt, 2, &named(3));
        assert!(side_tanks(&nbt, 2).is_none());
        assert_eq!(pack_side_nbt(&nbt, 2), named(3));
    }

    #[test]
    fn unpacking_onto_a_side_without_a_part_writes_nothing() {
        let mut nbt = cell_nbt(&[]);
        unpack_side_nbt(&mut nbt, 2, &named(3));
        assert!(nbt.get(&java("p2")).is_none());
    }

    #[test]
    fn only_a_cell_with_nothing_left_is_bare() {
        assert!(is_bare(&Cell::default()));
        assert!(!is_bare(&Cell { cable: "ae2:fluix_glass_cable".to_owned(), ..Cell::default() }));
        assert!(!is_bare(&Cell { parts: [None, None, None, None, None, Some("ae2:terminal".to_owned())], ..Cell::default() }));
        assert!(!is_bare(&Cell { facades: [Some("minecraft:stone".to_owned()), None, None, None, None, None], ..Cell::default() }));
    }
}
