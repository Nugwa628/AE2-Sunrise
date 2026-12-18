//! AE2's spatial storage dimension (SpatialStorageDimensionIds, SpatialStorageChunkGenerator, SpatialStoragePlot,
//! SpatialStorageHelper): a real level `ae2:spatial_storage`, solid matrix frame from y 0 to 255 as Java's generator
//! makes it, with one plot carved out for each spatial cell. A transition swaps the pylons' volume with the cell's
//! plot, blocks, block entities and entities (players included), both ways, as Java does.
//!
//! This replaces the upstream port's walled plots in a far band of the End (no mod levels on upstream Horizon).

use crate::util::*;
use mod_api::*;

pub(crate) const DIMENSION: &str = "ae2:spatial_storage";
/// Plots sit on a grid of this step (Java: a plot is at most 128 on a side; the rest is solid frame between them).
const PLOT_STEP: i32 = 512;
const PLOT_ROW: i32 = 128;
/// Plots start at this height in the 0..256 level.
const PLOT_Y: i32 = 64;

/// SpatialStorageChunkGenerator.fillChunk: every block from y 0 to 255 is matrix frame.
pub(crate) struct MatrixFill {
    frame: BlockKey,
}

impl ChunkGenerator for MatrixFill {
    fn build_terrain(&self, chunk: &mut dyn ChunkAccess) {
        let frame = chunk.state(self.frame);
        let [x, z] = [chunk.pos().x * 16, chunk.pos().z * 16];
        for y in 0..256 {
            for dx in 0..16 {
                for dz in 0..16 {
                    chunk.set_block([x + dx, y, z + dz], frame);
                }
            }
        }
    }
}

/// `data/ae2/dimension_type/spatial_storage.json` and the biome `ae2:spatial_storage`, as settings.
pub(crate) fn register(r: &mut dyn Registrar) {
    let frame = r.block_key("ae2:matrix_frame");
    r.register_chunk_generator("spatial_storage", MatrixFill { frame });
    r.register_dimension(
        "spatial_storage",
        DimensionSettings {
            min_y: 0,
            height: 256,
            logical_height: 256,
            has_skylight: false,
            has_ceiling: false,
            generator: "ae2:spatial_storage".into(),
            biome: "ae2:spatial_storage".into(),
            has_fixed_time: true,
            ambient_light: 1.0,
            monster_spawn_light_level: (0, 0),
            monster_spawn_block_light_limit: 0,
            respawn_anchor_works: false,
            can_start_raid: false,
            nether_portal_spawns_piglin: false,
            piglins_zombify: false,
            bed_can_sleep: "never".into(),
            bed_can_set_spawn: "never".into(),
            sky_color: Some("#111111".into()),
            fog_color: Some("#000000".into()),
            day_cycle: "none".into(),
            ..Default::default()
        },
    );
}

/// SpatialStoragePlot.getOrigin: the plot's lowest corner in the spatial level.
pub(crate) fn plot_origin(plot: i32) -> Pos {
    let i = plot.max(1) - 1;
    [(i % PLOT_ROW) * PLOT_STEP + 8, PLOT_Y, (i / PLOT_ROW) * PLOT_STEP + 8]
}

/// SpatialStoragePlotManager.allocatePlot: the next plot id, kept with the world (`data/ae2_spatial_plots.txt`).
pub(crate) fn next_plot(host: &dyn ServerHost) -> i32 {
    let Some(dir) = host.world_dir() else { return 1 };
    let file = dir.join("data").join("ae2_spatial_plots.txt");
    let last = std::fs::read_to_string(&file).ok().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0);
    let _ = std::fs::create_dir_all(dir.join("data"));
    let _ = std::fs::write(&file, (last + 1).to_string());
    last + 1
}

/// SpatialStoragePlot's record, kept with the world (`data/ae2_spatial_plot_info.json`, as SpatialStoragePlotManager
/// saves its plots): the plot's size, the owner of the port that last filled it, and that transition.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PlotInfo {
    pub(crate) size: [i32; 3],
    pub(crate) owner: Option<u128>,
    pub(crate) last: Option<Transition>,
}

/// TransitionInfo: the source level and box of the last transition into a plot, and when (Unix milliseconds).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Transition {
    pub(crate) dim: String,
    pub(crate) min: Pos,
    pub(crate) max: Pos,
    pub(crate) time: u64,
}

fn plot_info_file(host: &dyn ServerHost) -> Option<std::path::PathBuf> {
    Some(host.world_dir()?.join("data").join("ae2_spatial_plot_info.json"))
}

fn pos_json(p: Pos) -> mod_api::serde_json::Value {
    mod_api::serde_json::json!([p[0], p[1], p[2]])
}

fn json_pos(v: Option<&mod_api::serde_json::Value>) -> Option<Pos> {
    let a = v?.as_array()?;
    let n = |i: usize| a.get(i).and_then(|x| x.as_i64()).map(|x| x as i32);
    Some([n(0)?, n(1)?, n(2)?])
}

/// The plots' records from a saved document.
pub(crate) fn plot_infos_from(text: &str) -> std::collections::BTreeMap<i32, PlotInfo> {
    let mut out = std::collections::BTreeMap::new();
    let Ok(doc) = mod_api::serde_json::from_str::<mod_api::serde_json::Value>(text) else { return out };
    let Some(plots) = doc.as_object() else { return out };
    for (id, v) in plots {
        let Ok(id) = id.parse::<i32>() else { continue };
        let owner = v.get("owner").and_then(|o| o.as_str()).and_then(|s| u128::from_str_radix(s, 16).ok());
        let last = v.get("last").and_then(|l| {
            Some(Transition {
                dim: l.get("dim")?.as_str()?.to_owned(),
                min: json_pos(l.get("min"))?,
                max: json_pos(l.get("max"))?,
                time: l.get("time")?.as_u64()?,
            })
        });
        out.insert(id, PlotInfo { size: json_pos(v.get("size")).unwrap_or([0, 0, 0]), owner, last });
    }
    out
}

/// The plots' records as a saved document.
pub(crate) fn plot_infos_text(plots: &std::collections::BTreeMap<i32, PlotInfo>) -> String {
    let mut doc = mod_api::serde_json::Map::new();
    for (id, info) in plots {
        let mut v = mod_api::serde_json::Map::new();
        v.insert("size".to_owned(), pos_json(info.size));
        if let Some(o) = info.owner {
            v.insert("owner".to_owned(), mod_api::serde_json::Value::from(format!("{o:032x}")));
        }
        if let Some(l) = &info.last {
            v.insert(
                "last".to_owned(),
                mod_api::serde_json::json!({"dim": l.dim, "min": pos_json(l.min), "max": pos_json(l.max), "time": l.time}),
            );
        }
        doc.insert(id.to_string(), mod_api::serde_json::Value::Object(v));
    }
    mod_api::serde_json::to_string_pretty(&mod_api::serde_json::Value::Object(doc)).unwrap_or_default()
}

/// The world's plot records (none in a world without them).
pub(crate) fn plot_infos(host: &dyn ServerHost) -> std::collections::BTreeMap<i32, PlotInfo> {
    plot_info_file(host).and_then(|f| std::fs::read_to_string(f).ok()).map(|t| plot_infos_from(&t)).unwrap_or_default()
}

/// SpatialStoragePlot.setLastTransition (and its size and owner, as allocatePlot sets them): noted at a transition.
fn note_transition(host: &dyn ServerHost, plot: i32, size: [i32; 3], owner: Option<u128>, dim: &str, lo: Pos, hi: Pos) {
    let Some(file) = plot_info_file(host) else { return };
    let mut plots = plot_infos(host);
    let time = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let info = plots.entry(plot).or_default();
    info.size = size;
    if owner.is_some() {
        info.owner = owner;
    }
    info.last = Some(Transition { dim: dim.to_owned(), min: lo, max: hi, time });
    if let Some(dir) = file.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(file, plot_infos_text(&plots));
}

/// Instant.toString for Unix milliseconds: `2026-11-28T00:30:12.345Z` (UTC, ISO-8601).
pub(crate) fn iso_instant(ms: u64) -> String {
    let (secs, milli) = ((ms / 1000) as i64, ms % 1000);
    let (days, rem) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let (h, mi, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    if milli == 0 { format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z") } else { format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{milli:03}Z") }
}

/// ChunkPos(origin).getRegionX/Z: the region file a plot's origin is in.
pub(crate) fn region_file(origin: Pos) -> String {
    format!("r.{}.{}.mca", (origin[0] >> 4) >> 5, (origin[2] >> 4) >> 5)
}

/// polish: the last plot id given out (0 for none), for `/ae2 spatial`.
pub(crate) fn last_plot(host: &dyn ServerHost) -> i32 {
    let Some(dir) = host.world_dir() else { return 0 };
    std::fs::read_to_string(dir.join("data").join("ae2_spatial_plots.txt")).ok().and_then(|s| s.trim().parse::<i32>().ok()).unwrap_or(0)
}

/// One block of a volume, as read before the swap: its state, and its block entity's data and type.
#[derive(Clone)]
struct Taken {
    state: BlockState,
    data: Option<Compound>,
    kind: Option<String>,
}

/// The positions of the box at `lo` of `size`, in the order a volume's blocks are kept.
fn volume(lo: Pos, size: [i32; 3]) -> impl Iterator<Item = Pos> {
    (0..size[0]).flat_map(move |x| (0..size[1]).flat_map(move |y| (0..size[2]).map(move |z| [lo[0] + x, lo[1] + y, lo[2] + z])))
}

/// The CachedPlane of a volume: every block's state and its block entity's data. None if any block can't be read (a
/// chunk not loaded): nothing may be lost, so there is no transition then.
fn read_volume(host: &dyn Host, level: LevelRef, lo: Pos, size: [i32; 3]) -> Option<Vec<Taken>> {
    volume(lo, size)
        .map(|at| {
            let state = level.block_state(host, at)?;
            let be = host.block_entity(level, at);
            let data = be.and_then(|be| be.data(host));
            let kind = be.and_then(|be| be.kind(host)).and_then(|k| k.id(host).map(str::to_owned));
            Some(Taken { state, data, kind })
        })
        .collect()
}

/// CachedPlane.swap: a block that is the matrix frame moves as air.
fn unframed<T: PartialEq>(state: T, frame: T, air: T) -> T {
    if state == frame { air } else { state }
}

/// CachedPlane.swap's block half: `blocks`' states written into the volume (with `unframe`, the matrix frame as air),
/// no drops, no container spill, no neighbour told, as Java writes chunk sections. Works in a parked level too.
/// False if any write was refused.
fn write_states(host: &mut dyn ServerHost, level: LevelRef, lo: Pos, size: [i32; 3], blocks: &[Taken], unframe: Option<(BlockState, BlockState)>) -> bool {
    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS | BlockUpdateFlags::SUPPRESS_DROPS | BlockUpdateFlags::KNOWN_SHAPE;
    let mut ok = true;
    for (at, t) in volume(lo, size).zip(blocks) {
        let state = unframe.map_or(t.state, |(frame, air)| unframed(t.state, frame, air));
        if let Err(e) = level.set_block(host, at, state, flags) {
            if ok {
                crate::util::debug(&format!("spatial: write at {at:?} refused: {e:?}"));
            }
            ok = false;
        }
    }
    ok
}

/// The block entities' data of `blocks` at their places in the volume at `lo` (CachedPlane.addBlockEntity's
/// completeMove).
fn moved_data(lo: Pos, size: [i32; 3], blocks: &[Taken]) -> Vec<(Pos, Compound)> {
    volume(lo, size).zip(blocks).filter_map(|(at, t)| Some((at, t.data.clone()?))).collect()
}

/// Puts moved block entity data in place, in the level in place (the source's): `BlockEntityRef::replace_data`
/// refuses a parked level, so the plot's side goes through [`place_data`].
fn write_data(host: &mut dyn ServerHost, level: LevelRef, data: &[(Pos, Compound)]) {
    for (at, d) in data {
        if let Some(be) = host.block_entity(level, *at) {
            let _ = be.replace_data(host, d.clone());
        }
    }
}

/// A position's place in [`volume`]'s order, for a position inside the box at the origin of `size`.
fn volume_index(rel: Pos, size: [i32; 3]) -> Option<usize> {
    (0..3).all(|i| rel[i] >= 0 && rel[i] < size[i]).then(|| ((rel[0] * size[1] + rel[1]) * size[2] + rel[2]) as usize)
}

/// A position and the 26 around it: what a placed block's shape pass can change (its own state, its neighbours'
/// through updateShapeAtEdge and updateNeighbourShapes, the diagonals through updateIndirectNeighbourShapes).
fn neighbourhood(p: Pos) -> impl Iterator<Item = Pos> {
    (-1..=1).flat_map(move |x| (-1..=1).flat_map(move |y| (-1..=1).map(move |z| [p[0] + x, p[1] + y, p[2] + z])))
}

/// A state as `/setblock` writes it (`minecraft:chest[facing=north,type=single]`) as NbtUtils.writeBlockState
/// writes it: `Name`, and `Properties` when it has any.
fn state_tag(state: &str) -> Compound {
    let (name, rest) = state.split_once('[').unwrap_or((state, ""));
    let mut tag = Compound::new();
    tag.insert(java("Name"), Tag::String(java(name)));
    let mut props = Compound::new();
    for (k, v) in rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')) {
        props.insert(java(k), Tag::String(java(v)));
    }
    if !props.is_empty() {
        tag.insert(java("Properties"), Tag::Compound(props));
    }
    tag
}

/// A block entity carried into the plot: its place in the box, its state as `/setblock` writes it, its type id and
/// its data.
struct Carried {
    rel: Pos,
    state: String,
    kind: String,
    data: Compound,
}

/// The structure template (StructureTemplate.save's layout) that carries the volume's block entities into the plot:
/// the box's `size`, one palette of the states used, and only the blocks with a block entity, each with its data and
/// type id as `nbt`. The other blocks are not in it, so the placement leaves them as the swap wrote them. It has no
/// entities: a template's entities are spawned with new UUIDs, where Java's teleportEntity keeps them.
fn plot_template(size: [i32; 3], data_version: i32, carried: &[Carried]) -> Compound {
    let ints = |v: &[i32]| Tag::List(v.iter().map(|i| Tag::Int(*i)).collect());
    let mut palette: Vec<&str> = Vec::new();
    let mut blocks = Vec::new();
    for c in carried {
        let state = match palette.iter().position(|s| *s == c.state) {
            Some(i) => i,
            None => {
                palette.push(&c.state);
                palette.len() - 1
            }
        };
        let mut nbt = c.data.clone();
        nbt.insert(java("id"), Tag::String(java(&c.kind)));
        let mut block = Compound::new();
        block.insert(java("pos"), ints(&c.rel));
        block.insert(java("state"), Tag::Int(state as i32));
        block.insert(java("nbt"), Tag::Compound(nbt));
        blocks.push(Tag::Compound(block));
    }
    let mut root = Compound::new();
    root.insert(java("DataVersion"), Tag::Int(data_version));
    root.insert(java("size"), ints(&size));
    root.insert(java("palette"), Tag::List(palette.iter().map(|s| Tag::Compound(state_tag(s))).collect()));
    root.insert(java("blocks"), Tag::List(blocks));
    root.insert(java("entities"), Tag::List(Vec::new()));
    root
}

/// A structure file's bytes (NbtIo.write: the root compound named "") from the nameless network root that
/// `Tag::to_network_bytes` writes: the same tag id and payload, with an empty name between them.
fn structure_file(network: &[u8]) -> Option<Vec<u8>> {
    let (&id, payload) = network.split_first()?;
    (id == 10).then(|| [&[10, 0, 0][..], payload].concat())
}

/// CachedPlane.addBlockEntity's completeMove for the plot, in the parked spatial level, in this same call: the
/// volume's block entities (`blocks`) placed with their data as a structure template at the plot's origin `o`
/// (`LevelRef::place_template` writes a parked level). Template placement rewrites those blocks and runs vanilla's
/// shape and waterlogging pass on them, so every state near them is then put back to what the swap wrote: the
/// states stay exactly as CachedPlane copies them. False, with no block entity data placed, if it was refused.
fn place_data(host: &mut dyn ServerHost, store: LevelRef, o: Pos, size: [i32; 3], blocks: &[Taken], unframe: Option<(BlockState, BlockState)>) -> bool {
    let mut carried = Vec::new();
    for (rel, t) in volume([0, 0, 0], size).zip(blocks) {
        let Some(data) = &t.data else { continue };
        // Nothing may be lost: a block entity that can't be named stops the transition.
        let (Some(state), Some(kind)) = (host.block_state_string(t.state), t.kind.clone()) else {
            crate::util::debug(&format!("spatial: a block entity at {rel:?} of the volume can't be named"));
            return false;
        };
        carried.push(Carried { rel, state, kind, data: data.clone() });
    }
    if carried.is_empty() {
        return true;
    }
    let root = plot_template(size, host.server_data_version(), &carried);
    let Some(bytes) = Tag::Compound(root).to_network_bytes().ok().and_then(|b| structure_file(&b)) else { return false };
    if let Err(e) = store.place_template(host, &StructureTemplateSource::nbt(bytes), o, o, StructureRotation::None, StructureMirror::None) {
        crate::util::debug(&format!("spatial: the plot at {o:?} refused the block entities: {e:?}"));
        return false;
    }
    let flags = BlockUpdateFlags::CLIENTS | BlockUpdateFlags::SKIP_BLOCK_ENTITY_SIDE_EFFECTS | BlockUpdateFlags::SUPPRESS_DROPS | BlockUpdateFlags::KNOWN_SHAPE;
    let mut near: Vec<(usize, Pos)> = carried.iter().flat_map(|c| neighbourhood(c.rel)).filter_map(|r| Some((volume_index(r, size)?, r))).collect();
    near.sort_unstable();
    near.dedup();
    for (i, rel) in near {
        let at = [o[0] + rel[0], o[1] + rel[1], o[2] + rel[2]];
        let want = unframe.map_or(blocks[i].state, |(frame, air)| unframed(blocks[i].state, frame, air));
        if store.block_state(&*host, at).is_some_and(|s| s != want) {
            let _ = store.set_block(host, at, want, flags);
        }
    }
    true
}

/// SpatialStorageHelper.transverseEdges: the positions Java visits on the faces of the box from `min` to `max`, in
/// its order (its loops stop before `max`, so they leave out some of the far edges, as Java's do).
fn transverse_edges(min: Pos, max: Pos) -> Vec<Pos> {
    let mut out = Vec::new();
    for y in min[1]..max[1] {
        for z in min[2]..max[2] {
            out.push([min[0], y, z]);
            out.push([max[0], y, z]);
        }
    }
    for x in min[0]..max[0] {
        for z in min[2]..max[2] {
            out.push([x, min[1], z]);
            out.push([x, max[1], z]);
        }
    }
    for x in min[0]..max[0] {
        for y in min[1]..max[1] {
            out.push([x, y, min[2]]);
            out.push([x, y, max[2]]);
        }
    }
    out
}

/// SpatialStorageHelper.TelDestination: an entity at `p` in the box at `from` goes to the same place in the box at
/// `to` (both of `size`), kept half a block inside that box.
fn tel_destination(p: [f64; 3], from: Pos, to: Pos, size: [i32; 3]) -> [f64; 3] {
    std::array::from_fn(|i| {
        let min = f64::from(to[i]);
        let max = min + f64::from(size[i]);
        (p[i] + f64::from(to[i] - from[i])).max(min + 0.5).min(max - 0.5)
    })
}

/// The entities in the box at `lo` of `size`, with where they are.
fn entities_inside(host: &dyn Host, level: LevelRef, lo: Pos, size: [i32; 3]) -> Vec<(EntityRef, [f64; 3])> {
    let min = [f64::from(lo[0]), f64::from(lo[1]), f64::from(lo[2])];
    let max = [min[0] + f64::from(size[0]), min[1] + f64::from(size[1]), min[2] + f64::from(size[2])];
    let inside = |p: [f64; 3]| (0..3).all(|i| p[i] >= min[i] && p[i] < max[i]);
    // Players by the level's own list too (a player is the one to go for sure).
    let mut all = level.entities_in_owned(host, min, max).unwrap_or_default();
    for p in level.online_players_owned(host).unwrap_or_default() {
        let e = p.entity();
        if !all.contains(&e) {
            all.push(e);
        }
    }
    all.into_iter().filter_map(|e| Some((e, e.position(host)?))).filter(|(_, p)| inside(*p)).collect()
}

/// SpatialStorageHelper.teleportEntity for each of `ents`: from the box at `from` to the box at `to` in `dim`.
fn send(host: &mut dyn ServerHost, ents: Vec<(EntityRef, [f64; 3])>, dim: &str, from: Pos, to: Pos, size: [i32; 3]) {
    for (e, p) in ents {
        let ok = e.teleport_to_level(host, dim, tel_destination(p, from, to, size), None);
        crate::util::debug(&format!("spatial: entity {:?} to {dim}: {ok}", e.kind(&*host)));
    }
}

// ---- The spatial IO port (SpatialIOPortBlockEntity): a redstone pulse swaps the pylons' volume with the cell's plot.

/// A spatial cell's largest side.
pub(crate) fn cell_limit(item: &str) -> Option<i32> {
    match item {
        "ae2:spatial_storage_cell_2" => Some(2),
        "ae2:spatial_storage_cell_16" => Some(16),
        "ae2:spatial_storage_cell_128" => Some(128),
        _ => None,
    }
}

/// The volume the grid's pylons span, contracted by one on each side (SpatialPylonCluster's bounds, inside).
pub(crate) fn region(dim: &'static str, pos: Pos) -> Option<(Pos, Pos, usize)> {
    let pylons: Vec<Pos> = crate::net::grid_devices(dim, pos, true)?.into_iter().filter(|(_, b)| b == "ae2:spatial_pylon").map(|(p, _)| p).collect();
    if pylons.len() < 2 {
        return None;
    }
    let mut lo = pylons[0];
    let mut hi = pylons[0];
    for p in &pylons {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    let inner = ([lo[0] + 1, lo[1] + 1, lo[2] + 1], [hi[0] - 1, hi[1] - 1, hi[2] - 1]);
    (0..3).all(|i| inner.1[i] >= inner.0[i]).then_some((inner.0, inner.1, pylons.len()))
}

/// SpatialPylonService.updateStatus: a transition's AE, from the volume and how well the pylons cover it.
fn power_needed(lo: Pos, hi: Pos, pylons: usize) -> f64 {
    let (x, y, z) = (f64::from(hi[0] - lo[0] + 1), f64::from(hi[1] - lo[1] + 1), f64::from(hi[2] - lo[2] + 1));
    let wanted = ((x * z + x * y + y * z) * 3.0 / 8.0).floor().max(6.0);
    let efficiency = (pylons as f64 / wanted).clamp(0.0, 1.0);
    // AEConfig spatialPowerMultiplier (1250), spatialPowerExponent (1.35).
    let cfg = crate::config::config();
    (x * y * z * cfg.spatial_power_multiplier).powf(1.0 + (cfg.spatial_power_exponent - 1.0) * (1.0 - efficiency)).floor()
}

/// What is left of a transition for the spatial level's own tick: the plot's entities sent to the volume. Sunrise
/// can neither list nor move a parked level's entities, players aside (sunrise#6121: `visit_entities_in` and
/// `teleport_to_level` for a parked server level), so this waits for that level to be in place: later in the same
/// server tick, as the spatial level opens after the vanilla ones (levels tick in their creation order); the next
/// tick for a mod level opened after it.
struct PlotSide {
    src: &'static str,
    lo: Pos,
    size: [i32; 3],
    plot: i32,
    /// The UUIDs of what went from the volume to the plot (a moved entity is a new handle there): never sent back.
    came: Vec<u128>,
    /// The volume's blocks, for the plot.
    blocks: Vec<Taken>,
}

/// The plot's old blocks (or, if the plot refused, the volume's own) for the volume, in its level's next tick.
struct VolumeSide {
    dim: &'static str,
    lo: Pos,
    size: [i32; 3],
    blocks: Vec<Taken>,
}

static VOLUME_SIDES: std::sync::Mutex<Vec<VolumeSide>> = std::sync::Mutex::new(Vec::new());

/// Ports with a rising redstone edge (level, port, ticks waited for the plot), and transitions' plot halves.
static PENDING: std::sync::Mutex<Vec<(&'static str, Pos, u32)>> = std::sync::Mutex::new(Vec::new());
static PLOT_SIDES: std::sync::Mutex<Vec<PlotSide>> = std::sync::Mutex::new(Vec::new());

/// The port's tick: a rising redstone edge (it remembers the last signal as `rs`) queues a transition for the end of
/// the level's tick (a block entity is out of the world during its own tick).
pub(crate) fn port_tick(host: &mut dyn ServerHost, pos: Pos, fields: &mut Fields) {
    let Some(level) = here(&*host) else { return };
    let signal = level.has_neighbor_signal(&*host, pos);
    let was = nbt_i64(&fields.nbt, "rs") != 0;
    if signal != was {
        set_nbt_i64(&mut fields.nbt, "rs", i64::from(signal));
    }
    if signal && !was {
        crate::util::debug(&format!("spatial: port {pos:?} rising edge"));
        PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((host.dimension(), pos, 0));
    }
}

pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = host.dimension();
    let ports: Vec<(Pos, u32)> = {
        let mut p = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let mine = p.iter().filter(|(d, _, _)| *d == dim).map(|(_, q, w)| (*q, *w)).collect();
        p.retain(|(d, _, _)| *d != dim);
        mine
    };
    // The volume's half of transitions whose plot half ran in the spatial level's last tick.
    let backs: Vec<VolumeSide> = {
        let mut g = VOLUME_SIDES.lock().unwrap_or_else(|e| e.into_inner());
        let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut *g).into_iter().partition(|v| v.dim == dim);
        *g = rest;
        mine
    };
    for back in backs {
        finish_in_volume(host, level, back);
    }
    for (pos, waited) in ports {
        transition(host, level, dim, pos, waited);
    }
    if dim == DIMENSION {
        let sides = std::mem::take(&mut *PLOT_SIDES.lock().unwrap_or_else(|e| e.into_inner()));
        for side in sides {
            finish_in_plot(host, level, side);
        }
    }
}

/// A pulse's transition, or its wait for the plot: the plot's level and chunks first (the fork opens a mod level when
/// it is first named), at most 5 s, where Java's spatial level is always there.
fn transition(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str, pos: Pos, waited: u32) {
    if start(host, level, dim, pos) {
        if waited < 100 {
            PENDING.lock().unwrap_or_else(|e| e.into_inner()).push((dim, pos, waited + 1));
        } else {
            crate::util::debug(&format!("spatial: port {pos:?}: the plot's level or chunks not ready after 5 s, given up"));
        }
    }
}

/// A port's pulse: SpatialIOPortBlockEntity.transition and SpatialStorageCellItem.doSpatialTransition's checks, then
/// the swap; with success, the power taken and the cell moved to the output slot. True: wait for the plot.
fn start(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str, pos: Pos) -> bool {
    // Each refusal names itself in the test log (round 4: a pulse did nothing and said nothing).
    macro_rules! refuse {
        ($($why:tt)*) => {{
            crate::util::debug(&format!("spatial: port {pos:?} in {dim}: {}", format!($($why)*)));
            return false;
        }};
    }
    let (_, _, active) = crate::net::device_state(dim, pos);
    if !active || dim == DIMENSION {
        refuse!("not active ({active}) or in the spatial level");
    }
    let Some(be) = host.block_entity(level, pos) else { refuse!("no block entity") };
    let Ok(Some(mut cell)) = be.item_slot(&*host, 0) else { refuse!("no cell in the input slot") };
    if !matches!(be.item_slot(&*host, 1), Ok(None)) {
        refuse!("the output slot is full");
    }
    let Some(limit) = cell_limit(crate::cells::sid(&cell)) else { refuse!("{} is no spatial cell", crate::cells::sid(&cell)) };
    let Some((lo, hi, pylons)) = region(dim, pos) else {
        refuse!("no region (pylons on the grid: {:?})", crate::net::grid_devices(dim, pos, true).map(|d| d.iter().filter(|(_, b)| b == "ae2:spatial_pylon").count()))
    };
    let size = [hi[0] - lo[0] + 1, hi[1] - lo[1] + 1, hi[2] - lo[2] + 1];
    if size.iter().any(|s| *s > limit) {
        refuse!("region {lo:?}..{hi:?} is {size:?}, over the cell's {limit}");
    }
    // A used cell keeps its size (SpatialStorageCellItem: it can't be reformatted).
    let data = crate::cells::custom_data(&cell).cloned().unwrap_or_default();
    if let Some(Tag::IntArray(s)) = data.get(&java("ae2:spatial_size"))
        && s.as_slice() != size.as_slice()
    {
        refuse!("the cell was used for {:?}, the region is {size:?}", s);
    }
    // It runs only with all the power it needs at hand.
    let need = power_needed(lo, hi, pylons);
    if crate::net::grid_power(dim, pos).is_none_or(|(e, _)| e < need) {
        refuse!("needs {need} AE, the grid has {:?}", crate::net::grid_power(dim, pos));
    }
    let plot = match data.get(&java("ae2:plot_id")) {
        Some(Tag::Int(p)) => *p,
        _ => {
            let p = next_plot(&*host);
            // Allocated at once, so a waiting transition keeps its plot.
            crate::cells::edit_custom_data(&mut cell, |d| {
                d.insert(java("ae2:plot_id"), Tag::Int(p));
            });
            let c = cell.clone();
            let _ = host.transaction(|host, tx| be.set_item_slot(host, tx, 0, Some(c)).map_err(|_| ()));
            p
        }
    };
    if !plot_ready(host, plot_origin(plot), size) {
        return true;
    }
    if !swap(host, level, dim, lo, size, plot) {
        refuse!("the swap of {lo:?} {size:?} with plot {plot} failed");
    }
    crate::net::extract_power(dim, pos, need);
    let owner = be.data(&*host).as_ref().and_then(crate::planes::owner_in);
    note_transition(&*host, plot, size, owner, dim, lo, hi);
    crate::cells::edit_custom_data(&mut cell, |d| {
        d.insert(java("ae2:spatial_size"), Tag::IntArray(size.to_vec()));
    });
    let _ = host.transaction(|host, tx| {
        be.set_item_slot(host, tx, 0, None).map_err(|_| ())?;
        be.set_item_slot(host, tx, 1, Some(cell)).map_err(|_| ())?;
        Ok::<(), ()>(())
    });
    false
}

/// SpatialStorageHelper.swapRegions' first half, in the source level's tick: the volume read and emptied, its
/// entities sent to the plot, the rest queued for the spatial level's tick ([`PlotSide`]). False, with the volume
/// untouched, if it can't be read whole.
fn swap(host: &mut dyn ServerHost, level: LevelRef, dim: &'static str, lo: Pos, size: [i32; 3], plot: i32) -> bool {
    // A level's tick writes only its own level (the plot's writes from here are `LevelWriteError::Unavailable`): the
    // volume's half here, the plot's in the spatial level's tick (`plot_half`), the plot's old blocks back here at
    // this level's next tick (`finish_in_volume`). The volume is empty in between, so nothing is had twice.
    let Some(air) = host.block_state_id("minecraft:air") else {
        crate::util::debug("spatial: swap: no air state");
        return false;
    };
    let Some(a) = read_volume(&*host, level, lo, size) else {
        crate::util::debug(&format!("spatial: swap: the volume at {lo:?} in {dim} couldn't be read whole"));
        return false;
    };
    let empty: Vec<Taken> = a.iter().map(|_| Taken { state: air, data: None, kind: None }).collect();
    if !write_states(host, level, lo, size, &empty, None) {
        crate::util::debug(&format!("spatial: a block of the volume at {lo:?} in {dim} refused to empty"));
    }
    // The volume's entities to the plot (Java sends the plot's first; they can only go in the spatial level's tick).
    let ents = entities_inside(&*host, level, lo, size);
    let came: Vec<u128> = ents.iter().filter_map(|(e, _)| e.uuid(host)).collect();
    send(host, ents, DIMENSION, lo, plot_origin(plot), size);
    PLOT_SIDES.lock().unwrap_or_else(|e| e.into_inner()).push(PlotSide { src: dim, lo, size, plot, came, blocks: a });
    true
}

/// The plot's half, in the spatial level's tick: its shell made matrix frame (WrapInMatrixFrame), its blocks read,
/// the volume's written in (CachedPlane.swap: the matrix frame moving as air), and its old blocks queued for the
/// volume. A plot that refuses is put back as it was, and the volume gets its own blocks back.
fn plot_half(host: &mut dyn ServerHost, store: LevelRef, side: &PlotSide) {
    let (lo, size) = (side.lo, side.size);
    let o = plot_origin(side.plot);
    let give_back = |blocks: Vec<Taken>| VOLUME_SIDES.lock().unwrap_or_else(|e| e.into_inner()).push(VolumeSide { dim: side.src, lo, size, blocks });
    let (Some(frame), Some(air)) = (host.block_state_id("ae2:matrix_frame"), host.block_state_id("minecraft:air")) else {
        crate::util::debug("spatial: plot half: no matrix frame or air state");
        give_back(side.blocks.clone());
        return;
    };
    for at in transverse_edges([o[0] - 1, o[1] - 1, o[2] - 1], [o[0] + size[0], o[1] + size[1], o[2] + size[2]]) {
        let _ = store.set_block(host, at, frame, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    }
    let Some(b) = read_volume(&*host, store, o, size) else {
        crate::util::debug(&format!("spatial: plot half: the plot at {o:?} couldn't be read"));
        give_back(side.blocks.clone());
        return;
    };
    let unframe = Some((frame, air));
    let states_ok = write_states(host, store, o, size, &side.blocks, unframe);
    let data_ok = states_ok && place_data(host, store, o, size, &side.blocks, unframe);
    let ok = states_ok && data_ok;
    if !ok {
        crate::util::debug(&format!("spatial: plot half: the plot at {o:?} refused its blocks ({states_ok}) or block entities ({data_ok})"));
        write_states(host, store, o, size, &b, None);
        place_data(host, store, o, size, &b, None);
    }
    crate::util::debug(&format!("spatial: plot half at {o:?} done ({ok})"));
    give_back(if ok { b } else { side.blocks.clone() });
}

/// The volume's half, in its level's next tick: the plot's old blocks (the matrix frame as air) and their block
/// entities' data.
fn finish_in_volume(host: &mut dyn ServerHost, level: LevelRef, back: VolumeSide) {
    let (Some(frame), Some(air)) = (host.block_state_id("ae2:matrix_frame"), host.block_state_id("minecraft:air")) else { return };
    if !write_states(host, level, back.lo, back.size, &back.blocks, Some((frame, air))) {
        crate::util::debug(&format!("spatial: a block of the volume at {:?} in {} refused its write", back.lo, back.dim));
    }
    write_data(host, level, &moved_data(back.lo, back.size, &back.blocks));
    crate::util::debug(&format!("spatial: volume half at {:?} done", back.lo));
}

/// The rest of a transition, in the spatial level's tick: the plot's own entities (not those that just came) sent to
/// the volume.
fn finish_in_plot(host: &mut dyn ServerHost, level: LevelRef, side: PlotSide) {
    plot_half(host, level, &side);
    let o = plot_origin(side.plot);
    let mut back = Vec::new();
    for (e, p) in entities_inside(&*host, level, o, side.size) {
        if e.uuid(host).is_none_or(|u| !side.came.contains(&u)) {
            back.push((e, p));
        }
    }
    send(host, back, side.src, o, side.lo, side.size);
    // polish: the Spatial Explorer advancement for the players near.
    crate::advancements::due(side.src, side.lo, crate::advancements::SPATIAL);
}

/// The plot's chunks forced in the spatial level (which opens with the command), and whether they are loaded.
fn plot_ready(host: &mut dyn ServerHost, o: Pos, size: [i32; 3]) -> bool {
    let (x2, z2) = (o[0] + size[0], o[2] + size[2]);
    host.commands().run_command(&format!("execute in {DIMENSION} run forceload add {} {} {} {}", o[0] - 1, o[2] - 1, x2, z2));
    let Some(store) = host.level(DIMENSION) else { return false };
    [[o[0], o[1], o[2]], [x2 - 1, o[1], z2 - 1]].iter().all(|p| store.is_loaded(&*host, *p))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_order() {
        let v: Vec<Pos> = volume([10, 64, -3], [2, 1, 2]).collect();
        assert_eq!(v, vec![[10, 64, -3], [10, 64, -2], [11, 64, -3], [11, 64, -2]]);
        assert_eq!(volume([0, 0, 0], [3, 4, 5]).count(), 60);
    }

    #[test]
    fn matrix_frame_moves_as_air() {
        assert_eq!(unframed(7, 7, 0), 0);
        assert_eq!(unframed(5, 7, 0), 5);
    }

    #[test]
    fn transverse_edges_as_java() {
        // swapRegions wraps a 1x1x1 plot at o: transverseEdges(o - 1, o + 1).
        let e = transverse_edges([-1, 63, -1], [1, 65, 1]);
        assert_eq!(e.len(), 3 * 2 * 2 * 2);
        assert_eq!(&e[..4], &[[-1, 63, -1], [1, 63, -1], [-1, 63, 0], [1, 63, 0]]);
        // The six faces of the plot's own block are all there; the far corner line is left out, as in Java.
        for p in [[-1, 64, 0], [1, 64, 0], [0, 63, 0], [0, 65, 0], [0, 64, -1], [0, 64, 1]] {
            assert!(e.contains(&p), "{p:?}");
        }
        assert!(!e.contains(&[1, 65, 1]));
    }

    #[test]
    fn volume_index_matches_volume_order() {
        let size = [3, 2, 4];
        for (i, p) in volume([0, 0, 0], size).enumerate() {
            assert_eq!(volume_index(p, size), Some(i), "{p:?}");
        }
        assert_eq!(volume_index([-1, 0, 0], size), None);
        assert_eq!(volume_index([0, 2, 0], size), None);
        assert_eq!(neighbourhood([5, 5, 5]).count(), 27);
    }

    #[test]
    fn state_tag_as_write_block_state() {
        let t = state_tag("minecraft:furnace[facing=north,lit=true]");
        assert_eq!(t.get(&java("Name")), Some(&Tag::String(java("minecraft:furnace"))));
        let Some(Tag::Compound(p)) = t.get(&java("Properties")) else { panic!("no Properties") };
        assert_eq!(p.get(&java("facing")), Some(&Tag::String(java("north"))));
        assert_eq!(p.get(&java("lit")), Some(&Tag::String(java("true"))));
        assert_eq!(p.len(), 2);
        // A block with no properties has no Properties.
        let t = state_tag("ae2:drive");
        assert_eq!(t.get(&java("Name")), Some(&Tag::String(java("ae2:drive"))));
        assert!(t.get(&java("Properties")).is_none());
    }

    #[test]
    fn plot_template_carries_only_block_entities() {
        let mut items = Compound::new();
        items.insert(java("Items"), Tag::List(Vec::new()));
        let chest = "minecraft:chest[facing=north,type=single,waterlogged=false]";
        let carried = [
            Carried { rel: [0, 0, 1], state: chest.into(), kind: "minecraft:chest".into(), data: items.clone() },
            Carried { rel: [2, 1, 0], state: "minecraft:furnace[facing=east,lit=true]".into(), kind: "minecraft:furnace".into(), data: Compound::new() },
            Carried { rel: [1, 0, 0], state: chest.into(), kind: "minecraft:chest".into(), data: items },
        ];
        let root = plot_template([3, 2, 2], 4671, &carried);
        let ints = |v: &[i32]| Tag::List(v.iter().map(|i| Tag::Int(*i)).collect());
        assert_eq!(root.get(&java("size")), Some(&ints(&[3, 2, 2])));
        assert_eq!(root.get(&java("DataVersion")), Some(&Tag::Int(4671)));
        assert_eq!(root.get(&java("entities")), Some(&Tag::List(Vec::new())));
        // One palette entry per state, in first-use order.
        let Some(Tag::List(palette)) = root.get(&java("palette")) else { panic!("no palette") };
        assert_eq!(palette.len(), 2);
        assert_eq!(palette[0], Tag::Compound(state_tag(chest)));
        let Some(Tag::List(blocks)) = root.get(&java("blocks")) else { panic!("no blocks") };
        assert_eq!(blocks.len(), 3, "only the block entities' blocks");
        let block = |i: usize| match &blocks[i] {
            Tag::Compound(c) => c.clone(),
            _ => panic!("block {i} is not a compound"),
        };
        assert_eq!(block(0).get(&java("pos")), Some(&ints(&[0, 0, 1])));
        assert_eq!(block(0).get(&java("state")), Some(&Tag::Int(0)));
        assert_eq!(block(1).get(&java("state")), Some(&Tag::Int(1)));
        assert_eq!(block(2).get(&java("state")), Some(&Tag::Int(0)));
        // The data keeps its keys and gains the type id the loader needs.
        let (b0, b1) = (block(0), block(1));
        let Some(Tag::Compound(nbt)) = b0.get(&java("nbt")) else { panic!("no nbt") };
        assert_eq!(nbt.get(&java("id")), Some(&Tag::String(java("minecraft:chest"))));
        assert_eq!(nbt.get(&java("Items")), Some(&Tag::List(Vec::new())));
        let Some(Tag::Compound(nbt)) = b1.get(&java("nbt")) else { panic!("no nbt") };
        assert_eq!(nbt.get(&java("id")), Some(&Tag::String(java("minecraft:furnace"))));
    }

    #[test]
    fn structure_file_names_the_root() {
        // A network root compound holding one byte tag "a" = 5.
        let network = [10, 1, 0, 1, b'a', 5, 0];
        assert_eq!(structure_file(&network), Some(vec![10, 0, 0, 1, 0, 1, b'a', 5, 0]));
        assert_eq!(structure_file(&[8, 0, 0]), None, "not a compound");
        assert_eq!(structure_file(&[]), None);
    }

    #[test]
    fn tel_destination_kept_inside() {
        let (from, to, size) = ([100, 70, 100], [8, 64, 8], [3, 2, 3]);
        assert_eq!(tel_destination([101.5, 70.0, 102.25], from, to, size), [9.5, 64.5, 10.25]);
        // Out of the box on each side: half a block inside the destination box.
        assert_eq!(tel_destination([99.0, 75.0, 103.0], from, to, size), [8.5, 65.5, 10.5]);
        // A 1-wide box has one place on that axis.
        assert_eq!(tel_destination([0.2, 0.0, 0.0], [0, 0, 0], [8, 64, 8], [1, 1, 1]), [8.5, 64.5, 8.5]);
    }
}

#[cfg(test)]
mod plot_info_tests {
    use super::*;

    #[test]
    fn plot_records_round_trip() {
        let mut plots = std::collections::BTreeMap::new();
        plots.insert(
            3,
            PlotInfo {
                size: [3, 4, 5],
                owner: Some(0x0123_4567_89ab_cdef_0011_2233_4455_6677),
                last: Some(Transition { dim: "minecraft:overworld".into(), min: [-6, 64, 2], max: [-4, 67, 6], time: 1_795_800_000_123 }),
            },
        );
        plots.insert(4, PlotInfo { size: [2, 2, 2], owner: None, last: None });
        assert_eq!(plot_infos_from(&plot_infos_text(&plots)), plots);
    }

    #[test]
    fn instants_and_region_files_are_javas() {
        assert_eq!(iso_instant(0), "1970-01-01T00:00:00Z");
        assert_eq!(iso_instant(1_795_800_012_345), "2026-11-27T17:20:12.345Z");
        assert_eq!(region_file([8, 64, 8]), "r.0.0.mca");
        assert_eq!(region_file([-1, 64, 600]), "r.-1.1.mca");
    }
}
