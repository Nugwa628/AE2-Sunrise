//! AE2's unsupported developer tools (appeng.debug, AE2 15.4.12; AEItems / AEBlocks "DEBUG"), registered always,
//! in the creative tab (and so JEI's list) only while `general.unsupportedDeveloperTools` is on
//! (AEConfig.isDebugToolsEnabled, each tool's `addToMainCreativeTab`):
//! - `debug_eraser` (EraserItem): used on a block, every block of that kind touching it (26 neighbours, within 48
//!   blocks, at most 48³) turns to air; sneaking, the common terrain blocks too;
//! - `debug_meteorite_placer` (MeteoritePlacerItem): a meteorite at the clicked spot (`meteor::place_debug`); used in
//!   the air while sneaking, the next crater type (`mode`);
//! - `debug_card` (DebugCardItem): used on a block, what the network says of its node; used in the air while
//!   sneaking, every grid's size and the tick;
//! - `debug_replicator_card` (ReplicatorCardItem): sneak-used on a network block, it remembers it; used on a block,
//!   the source's spatial pylon volume is copied there (1³ to 4³ times, the count cycled by a use in the air);
//! - `debug_item_gen` (ItemGenBlock): 16 slots that never run out, of every item (every damage of a tool), or of the
//!   item it was last used with;
//! - `debug_chunk_loader` (ChunkLoaderBlock): its chunk force-loaded (`/forceload`'s) while it stands;
//! - `debug_phantom_node` (PhantomNodeBlock): a network node of its own (no channel, 1 AE/t);
//! - `debug_cube_gen` (CubeGeneratorBlock): used with an item, ten seconds later it gives way to a cube of that item
//!   (3 to 64 wide, set by empty-hand uses: sneaking smaller);
//! - `debug_energy_gen` (EnergyGeneratorBlock): 8^(1 + neighbouring generators) FE a tick into each neighbour, and
//!   endless FE to take.

use crate::util::*;
use mod_api::text::TextStyle;
use mod_api::*;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

pub(crate) const ERASER: &str = "ae2:debug_eraser";
pub(crate) const METEORITE_PLACER: &str = "ae2:debug_meteorite_placer";
pub(crate) const CARD: &str = "ae2:debug_card";
pub(crate) const REPLICATOR: &str = "ae2:debug_replicator_card";
pub(crate) const ITEM_GEN: &str = "ae2:debug_item_gen";
pub(crate) const CHUNK_LOADER: &str = "ae2:debug_chunk_loader";
pub(crate) const PHANTOM_NODE: &str = "ae2:debug_phantom_node";
pub(crate) const CUBE_GEN: &str = "ae2:debug_cube_gen";
pub(crate) const ENERGY_GEN: &str = "ae2:debug_energy_gen";

/// The tools in AEBlocks' then AEItems' order (MainCreativeTab adds blocks, then items, each in registration order).
pub(crate) const ALL: [&str; 9] = [ITEM_GEN, CHUNK_LOADER, PHANTOM_NODE, CUBE_GEN, ENERGY_GEN, ERASER, METEORITE_PLACER, CARD, REPLICATOR];

/// AEConfig.isDebugToolsEnabled.
pub(crate) fn enabled() -> bool {
    crate::config::config().debug_tools
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for (id, part) in [(ERASER, Tool::Eraser), (METEORITE_PLACER, Tool::MeteoritePlacer), (CARD, Tool::Card), (REPLICATOR, Tool::Replicator)] {
        let k = r.item_key(id);
        r.item_part(k, part);
    }
}

// ---- The creative tab

/// `addToMainCreativeTab`: the tools at the end of AE2's tab, only with the developer tools on.
pub(crate) fn creative_tab(host: &dyn Host, event: &mut BuildCreativeModeTabContentsEvent<'_>) {
    if event.tab != "ae2:main" || !enabled() {
        return;
    }
    for id in ALL {
        if let Some(stack) = crate::cells::new_stack(host, id, 1) {
            let _ = event.output.insert(CreativeTabPlacement::Last, stack, CreativeTabVisibility::Both);
        }
    }
}

// ---- Chat lines

fn style(color: &str, bold: bool) -> TextStyle {
    let mut s = TextStyle::default();
    if !color.is_empty() {
        s.color = Some(color.to_owned());
    }
    if bold {
        s.bold = Some(true);
    }
    s
}

fn tell(host: &mut dyn ServerHost, player: u128, text: Text) {
    if let Some(p) = host.player(player) {
        let _ = p.tell(host, text);
    }
}

fn tell_plain(host: &mut dyn ServerHost, player: u128, line: &str) {
    tell(host, player, Text::literal(line));
}

/// DebugCardItem.outputLabeledMessage.
fn labeled(label: &str, value: &str, s: TextStyle) -> Text {
    Text::literal("").append(Text::literal(format!("{label}: ")).with_style(s)).append(Text::literal(value))
}

/// outputPrimaryMessage: the label bold light purple.
fn primary(label: &str, value: &str) -> Text {
    labeled(label, value, style("light_purple", true))
}

/// outputSecondaryMessage: the label grey.
fn secondary(label: &str, value: &str) -> Text {
    labeled(label, value, style("gray", false))
}

fn divider() -> Text {
    Text::literal("---------------------------------------------").with_style(style("dark_purple", true))
}

// ---- Small helpers

fn sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player).is_some_and(|p| p.entity().is_shift_key_down(host).unwrap_or(false))
}

/// The stack in `hand` replaced by `new` (the slot it is in), as the item's own tag changes in place in Java.
fn replace_held(host: &mut dyn ServerHost, player: u128, hand: Hand, old: &ItemStack, new: ItemStack) -> bool {
    let slot = match hand {
        Hand::Main => match host.player(player).and_then(|p| p.selected_slot(&*host)) {
            Some(s) => s as i32,
            None => return false,
        },
        Hand::Off => -106,
    };
    let place = ItemPlace::PlayerSlot { player, slot };
    host.transaction(|host, tx| {
        if place.extract(host, tx, &ItemResource::of(old), old.count()).unwrap_or(0) != old.count() {
            return Err(());
        }
        if place.insert(host, tx, &ItemResource::of(&new), new.count()).unwrap_or(0) != new.count() {
            return Err(());
        }
        Ok(())
    })
    .is_ok()
}

fn data_int(stack: &ItemStack, key: &str) -> Option<i32> {
    match crate::cells::custom_data(stack)?.get(&java(key))? {
        Tag::Int(v) => Some(*v),
        Tag::Byte(v) => Some(i32::from(*v)),
        _ => None,
    }
}

fn data_string(stack: &ItemStack, key: &str) -> Option<String> {
    match crate::cells::custom_data(stack)?.get(&java(key))? {
        Tag::String(v) => Some(v.to_string_lossy().to_string()),
        _ => None,
    }
}

fn side_index(face: Pos) -> usize {
    SIDES.iter().position(|s| *s == face).unwrap_or(1)
}

fn block_name(host: &dyn Host, level: LevelRef, pos: Pos) -> String {
    level.block(host, pos).and_then(|b| b.id(host).map(str::to_owned)).unwrap_or_default()
}

/// Mth.wrapDegrees.
pub(crate) fn wrap_degrees(d: f32) -> f32 {
    let mut f = d % 360.0;
    if f >= 180.0 {
        f -= 360.0;
    }
    if f < -180.0 {
        f += 360.0;
    }
    f
}

/// Math.signum as an int (0 for 0).
fn signum(v: f32) -> i32 {
    if v > 0.0 {
        1
    } else if v < 0.0 {
        -1
    } else {
        0
    }
}

// ---- The items

#[derive(Clone, Copy)]
enum Tool {
    Eraser,
    MeteoritePlacer,
    Card,
    Replicator,
}

#[mod_api::sunrise_part]
impl ItemPart for Tool {
    fn use_item(&self, side: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return None };
        match self {
            Tool::MeteoritePlacer => placer_use(host, event.stack, event.hand, event.player),
            Tool::Card => {
                card_stats(host, event.player);
                Some(InteractionResult::SuccessServer)
            }
            Tool::Replicator => replicator_use(host, event.stack, event.hand, event.player),
            Tool::Eraser => None,
        }
    }

    fn on_item_use_first(&self, side: HostSide<'_>, event: &mut OnItemUseFirstEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else {
            // ReplicatorCardItem: "needed, otherwise client will trigger onItemRightClick also on server".
            return matches!(self, Tool::Replicator).then_some(InteractionResult::Success);
        };
        match self {
            Tool::Eraser => erase(host, event.click),
            Tool::MeteoritePlacer => placer_use_on(host, event.stack, event.click),
            Tool::Card => card_use_on(host, event.click),
            Tool::Replicator => replicate(host, event.stack, event.click),
        }
    }
}

// -- EraserItem

const BOX_SIZE: i32 = 48;
const BLOCK_ERASE_LIMIT: i32 = BOX_SIZE * BOX_SIZE * BOX_SIZE;

/// EraserItem.getCommonBlocks: the blocks a sneaking use takes too (with the leaves, sand and logs tags).
const COMMON_BLOCKS: [&str; 12] = [
    "minecraft:stone", "minecraft:dirt", "minecraft:grass_block", "minecraft:cobblestone", "minecraft:andesite",
    "minecraft:granite", "minecraft:diorite", "minecraft:gravel", "minecraft:sandstone", "minecraft:netherrack",
    "minecraft:water", "minecraft:lava",
];
const COMMON_TAGS: [&str; 3] = ["minecraft:leaves", "minecraft:sand", "minecraft:logs"];

/// EraserItem.isInsideBox.
pub(crate) fn inside_box(pos: Pos, origin: Pos) -> bool {
    (0..3).all(|i| (origin[i] - BOX_SIZE..=origin[i] + BOX_SIZE).contains(&pos[i]))
}

/// EraserItem.onItemUseFirst.
fn erase(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(&*host)?;
    let pos = click.pos;
    let target = block_name(&*host, level, pos);
    let bulk = sneaking(&*host, click.player);
    let air = host.block_state_id("minecraft:air")?;
    let tags: Vec<TagKey<BlockKey>> = {
        let t = host.tags();
        COMMON_TAGS.iter().filter_map(|n| Identifier::parse(n).ok().and_then(|id| t.key(&id))).map(|k| k.typed::<BlockKey>()).collect()
    };
    let common = |host: &dyn Host, b: Option<BlockKey>, name: &str| {
        COMMON_BLOCKS.contains(&name) || b.is_some_and(|b| tags.iter().any(|t| b.is_in_tag(host.tags(), *t) == Some(true)))
    };
    let mut next: VecDeque<Pos> = VecDeque::from([pos]);
    let mut closed: HashSet<Pos> = HashSet::new();
    let mut blocks = 0;
    while blocks < BLOCK_ERASE_LIMIT {
        let Some(wc) = next.pop_front() else { break };
        let key = level.block(&*host, wc);
        let name = key.and_then(|b| b.id(&*host).map(str::to_owned)).unwrap_or_default();
        let contains = name == target || (bulk && common(&*host, key, &name));
        closed.insert(wc);
        if contains {
            blocks += 1;
            // setBlock(air, UPDATE_CLIENTS); its destroyBlock after that finds air and does nothing.
            let _ = level.set_block(host, wc, air, BlockUpdateFlags::CLIENTS);
            if inside_box(wc, pos) {
                for x in -1..=1 {
                    for y in -1..=1 {
                        for z in -1..=1 {
                            if x == 0 && y == 0 && z == 0 {
                                continue;
                            }
                            let n = [wc[0] + x, wc[1] + y, wc[2] + z];
                            if !closed.contains(&n) {
                                next.push_back(n);
                            }
                        }
                    }
                }
            }
        }
    }
    eprintln!("[AE2] Delete {blocks} blocks");
    Some(InteractionResult::SuccessServer)
}

// -- MeteoritePlacerItem

const MODE_TAG: &str = "mode";

/// The `mode` after a sneaking use in the air: NORMAL first, then the next of CraterType's values.
pub(crate) fn next_mode(mode: Option<i32>) -> i32 {
    match mode {
        Some(m) => (m + 1).rem_euclid(crate::meteor::CRATERS.len() as i32),
        None => 1,
    }
}

fn placer_use(host: &mut dyn ServerHost, stack: &ItemStack, hand: Hand, player: u128) -> Option<InteractionResult> {
    if !sneaking(&*host, player) {
        return None;
    }
    let mode = next_mode(data_int(stack, MODE_TAG));
    let mut new = stack.clone();
    crate::cells::edit_custom_data(&mut new, |d| {
        d.insert(java(MODE_TAG), Tag::Byte(mode as i8));
    });
    replace_held(host, player, hand, stack, new);
    tell_plain(host, player, crate::meteor::CRATERS[mode as usize].1);
    Some(InteractionResult::SuccessServer)
}

fn placer_use_on(host: &mut dyn ServerHost, stack: &ItemStack, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(&*host)?;
    let mode = match data_int(stack, MODE_TAG) {
        Some(m) => m,
        None => {
            let mut new = stack.clone();
            crate::cells::edit_custom_data(&mut new, |d| {
                d.insert(java(MODE_TAG), Tag::Byte(1));
            });
            replace_held(host, click.player, click.hand, stack, new);
            1
        }
    };
    let crater = crate::meteor::CRATERS[mode.clamp(0, 6) as usize].0;
    // See MeteoriteStructure for original code.
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as i64);
    let mut random = Lcg(seed as u64);
    let core_radius = random.next_float() * 6.0 + 2.0;
    let pure = random.next_float() > 0.5;
    match crate::meteor::place_debug(host, level, click.pos, core_radius, crater, pure, seed) {
        None => {
            tell_plain(host, click.player, "Un-suitable Location.");
            Some(InteractionResult::Fail)
        }
        Some((y, range)) => {
            tell_plain(host, click.player, &format!("Spawned at y={y} range={range}"));
            Some(InteractionResult::SuccessServer)
        }
    }
}

/// A small random for the placer's radius and purity (the level's random in Java).
struct Lcg(u64);
impl Lcg {
    fn next_float(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 40) as f32) / ((1u64 << 24) as f32)
    }
}

// -- DebugCardItem

/// DebugCardItem.use, sneaking: the grids' statistics and the tick.
fn card_stats(host: &mut dyn ServerHost, player: u128) {
    if !sneaking(&*host, player) {
        return;
    }
    let sizes = crate::net::all_grid_sizes();
    tell(host, player, divider());
    tell(host, player, Text::literal("Grids").with_style(style("", true)));
    tell(host, player, secondary("Grids", &sizes.len().to_string()));
    if !sizes.is_empty() {
        let sum: usize = sizes.iter().sum();
        tell(host, player, secondary("Total Nodes", &sum.to_string()));
        tell(host, player, secondary("Mean Nodes", &(sum / sizes.len()).to_string()));
        tell(host, player, secondary("Max Nodes", &sizes.iter().max().copied().unwrap_or(0).to_string()));
    }
    tell(host, player, divider());
    tell(host, player, Text::literal("Ticking").with_style(style("", true)));
    let tick = crate::net::with_net(host.dimension(), |n| n.tick);
    tell(host, player, secondary("Current Tick: ", &tick.to_string()));
}

/// The Java class a node's owner is (Grid.getMachineClasses: its simple name).
pub(crate) fn owner_class(block: &str) -> String {
    let Some(name) = block.strip_prefix("ae2:") else { return block.to_owned() };
    if let Some((_, dense)) = crate::net::cable(block) {
        let kind = if name.ends_with("_glass_cable") {
            "Glass"
        } else if name.contains("_covered_") {
            "Covered"
        } else {
            "Smart"
        };
        return format!("{kind}{}CablePart", if dense { "Dense" } else { "" });
    }
    let fixed = match name {
        "level_emitter" => "StorageLevelEmitterPart",
        "cable_interface" => "InterfacePart",
        "cable_pattern_provider" => "PatternProviderPart",
        "cable_energy_acceptor" => "EnergyAcceptorPart",
        "monitor" | "hz_monitor_lit" => "PanelPart",
        "semi_dark_monitor" | "hz_semi_dark_monitor_lit" => "SemiDarkPanelPart",
        "dark_monitor" | "hz_dark_monitor_lit" => "DarkPanelPart",
        "me_p2p_tunnel" => "MEP2PTunnelPart",
        "fe_p2p_tunnel" => "FEP2PTunnelPart",
        "chest" => "MEChestBlockEntity",
        "io_port" => "IOPortBlockEntity",
        "spatial_io_port" => "SpatialIOPortBlockEntity",
        "energy_cell" | "dense_energy_cell" => "EnergyCellBlockEntity",
        "quantum_ring" | "quantum_link" => "QuantumBridgeBlockEntity",
        "crafting_monitor" => "CraftingMonitorBlockEntity",
        "debug_phantom_node" => "PhantomNodeBlockEntity",
        n if crate::net::is_crafting(&format!("ae2:{n}")) => "CraftingBlockEntity",
        _ => "",
    };
    if !fixed.is_empty() {
        return fixed.to_owned();
    }
    let pascal: String = name.split('_').map(|w| {
        let mut c = w.chars();
        c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
    }).collect();
    format!("{pascal}{}", if crate::net::is_part(block) { "Part" } else { "BlockEntity" })
}

/// DebugCardItem.onItemUseFirst: the network's view of the clicked block's node (the node exposed on the clicked side:
/// a cable bus's part there, else its cable).
fn card_use_on(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    if sneaking(&*host, click.player) {
        return Some(InteractionResult::Pass);
    }
    let level = here(&*host)?;
    let dim = host.dimension();
    let player = click.player;
    let pos = click.pos;
    let side = side_index(click.hit.face);
    let block = block_name(&*host, level, pos);
    let cell = crate::bus::is_cell_block(&block);
    let node = if cell && !crate::net::block_id(&*host, level, hosted(pos, side)).is_empty() { hosted(pos, side) } else { pos };
    let node_block = crate::net::block_id(&*host, level, node);
    let lines = if crate::net::is_network_block(&node_block) {
        let mut out = vec![divider()];
        out.extend(node_lines(&*host, level, dim, node, side));
        out
    } else {
        vec![Text::literal("Not Networked Block")]
    };
    for l in lines {
        tell(host, player, l);
    }
    if cell {
        let mut out = vec![Text::literal("-- CableBus Details"), secondary("In World", "true")];
        out.push(secondary("Has Redstone", &level.has_neighbor_signal(&*host, pos).to_string()));
        let (center, sides, connected) = crate::net::with_net(dim, |n| {
            let g = n.grid_of.get(&pos).and_then(|g| n.grids.get(*g));
            let center = g.and_then(|g| g.cable_channels.get(&pos).copied());
            let sides = g.and_then(|g| g.side_channels.get(&pos).copied()).unwrap_or_default();
            let connected: [bool; 6] = std::array::from_fn(|i| g.is_some_and(|g| g.nodes.contains(&add(pos, SIDES[i])) || g.nodes.contains(&hosted(pos, i))));
            (center, sides, connected)
        });
        if let Some(c) = center {
            out.push(secondary("Node Channels", &c.to_string()));
            for ((name, on), n) in SIDE_NAMES.iter().zip(connected).zip(sides) {
                if on {
                    out.push(secondary(&format!("Channels {name}"), &n.to_string()));
                }
            }
            // Which sides of the cable are connected.
            let mut msg = Text::literal("");
            for (name, on) in SIDE_NAMES.iter().zip(connected) {
                let letter = name[..1].to_uppercase();
                msg = msg.append(Text::literal(letter).with_style(style(if on { "green" } else { "dark_gray" }, false)));
            }
            out.push(Text::literal("Connected Sides: ").with_style(style("gray", false)).append(msg));
        }
        for l in out {
            tell(host, player, l);
        }
    }
    // IAEPowerStorage: the stores' share of their grid's energy.
    let cap = crate::net::store_capacity(&node_block);
    if cap > 0.0 {
        let mut out = vec![Text::literal("-- EnergyStorage Details")];
        let have = crate::net::stored_share(dim, node).unwrap_or(0.0);
        out.push(secondary("Energy", &format!("{} / {}", java_double(have), java_double(cap))));
        if let Some((e, c)) = crate::net::grid_power(dim, node) {
            out.push(secondary("GridEnergy", &format!("{} : {}", java_double(e), java_double((c - e).max(0.0)))));
        }
        for l in out {
            tell(host, player, l);
        }
    }
    if node_block.starts_with("ae2:") {
        // AEBaseBlockEntity's delayed init: queued and run once, as every block entity that has loaded.
        for l in [Text::literal("-- Delayed Init Details"), secondary("QueuedForReady", "1"), secondary("ReadyInvoked", "1")] {
            tell(host, player, l);
        }
    }
    Some(InteractionResult::SuccessServer)
}

/// A double as Java's `"" + d` writes it (`1.0`, `250.5`).
pub(crate) fn java_double(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e7 { format!("{v:.1}") } else { format!("{v}") }
}

/// The "-- Grid Details" and "-- Node Details" lines of a node.
fn node_lines(host: &dyn Host, level: LevelRef, dim: &'static str, node: Pos, side: usize) -> Vec<Text> {
    let grid = crate::net::with_net(dim, |n| n.grid_of.get(&node).and_then(|g| n.grids.get(*g)).cloned());
    let Some(g) = grid else { return vec![Text::literal("No Node Available.")] };
    let mut out = vec![Text::literal("-- Grid Details")];
    let powered = crate::net::grid_power(dim, node).is_some_and(|(e, _)| e > 0.0);
    out.push(primary("Grid Powered", &powered.to_string()));
    out.push(primary("Grid Booted", &(!crate::net::booting(dim, node)).to_string()));
    out.push(primary("Nodes in grid", &g.nodes.len().to_string()));
    let pivot = g.root();
    out.push(secondary("Grid Pivot Node", &pivot.map_or_else(|| "null".to_owned(), pos_text)));
    let mut classes: Vec<(String, usize)> = Vec::new();
    let mut ids: HashMap<Pos, String> = HashMap::new();
    for p in &g.nodes {
        let id = crate::net::block_id(host, level, *p);
        let class = owner_class(&id);
        ids.insert(*p, id);
        match classes.iter_mut().find(|(c, _)| *c == class) {
            Some(e) => e.1 += 1,
            None => classes.push((class, 1)),
        }
    }
    for (class, n) in classes {
        out.push(secondary(&class, &format!("#: {n}")));
    }
    out.push(Text::literal("-- Node Details"));
    out.push(primary("This Node", &pos_text(node)));
    // GridNode.isActive: powered, and with its channel when it needs one.
    let needs_channel = ids.get(&node).is_some_and(|b| crate::net::node_kind(b).requires_channel);
    out.push(primary("This Node Active", &(g.online && powered && (!needs_channel || g.active.contains(&node))).to_string()));
    out.push(secondary("Node exposed on side", SIDE_NAMES[side]));
    let controller = |p: &Pos| ids.get(p).is_some_and(|b| b == "ae2:controller");
    if g.online && g.nodes.iter().any(controller) {
        out.push(secondary("Cable Distance", &cable_distance(&g.nodes, node, controller).to_string()));
    }
    if let Some(p2p) = pivot.and_then(|p| crate::net::p2p_info(dim, p)) {
        out.push(secondary("Freq", &p2p.freq.to_string()));
    }
    out
}

/// DebugCardItem's walk from the node out to the nearest controller, a step at a time over the grid's connections
/// (neighbouring cells, and a cable bus cell's parts and cable): the steps taken (at most 10000).
pub(crate) fn cable_distance(nodes: &HashSet<Pos>, from: Pos, controller: impl Fn(&Pos) -> bool) -> i32 {
    let neighbours = |p: Pos| {
        let cell = real(p);
        let mut v: Vec<Pos> = SIDES.iter().map(|d| add(cell, *d)).filter(|q| nodes.contains(q)).collect();
        // The parts of a cell join its cable; the cable its parts.
        if is_hosted(p) {
            if nodes.contains(&cell) {
                v.push(cell);
            }
        } else {
            v.extend((0..6).map(|s| hosted(cell, s)).filter(|q| nodes.contains(q)));
        }
        v
    };
    let mut seen: HashSet<Pos> = HashSet::from([from]);
    let mut next: Vec<Pos> = vec![from];
    let mut length = 0;
    'outer: while !next.is_empty() {
        let current = std::mem::take(&mut next);
        for n in current {
            if controller(&n) {
                break 'outer;
            }
            for q in neighbours(n) {
                if seen.insert(q) {
                    next.push(q);
                }
            }
        }
        length += 1;
        if length > 10_000 {
            break;
        }
    }
    length
}

// -- ReplicatorCardItem

/// ReplicatorCardItem.use: the replications cycled (1³ to 4³).
fn replicator_use(host: &mut dyn ServerHost, stack: &ItemStack, hand: Hand, player: u128) -> Option<InteractionResult> {
    let r = match data_int(stack, "r") {
        Some(r) => (r + 1) % 4,
        None => 0,
    };
    let mut new = stack.clone();
    crate::cells::edit_custom_data(&mut new, |d| {
        d.insert(java("r"), Tag::Int(r));
    });
    replace_held(host, player, hand, stack, new);
    tell_plain(host, player, &format!("{}³ Replications", r + 1));
    // super.use: the item's own use (nothing).
    None
}

/// ReplicatorCardItem.onItemUseFirst.
fn replicate(host: &mut dyn ServerHost, stack: &ItemStack, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(&*host)?;
    let player = click.player;
    let [x, y, z] = click.pos;
    if sneaking(&*host, player) {
        let block = crate::net::block_id(&*host, level, click.pos);
        if crate::net::is_network_block(&block) || crate::bus::is_cell_block(&block_name(&*host, level, click.pos)) {
            let side = side_index(click.hit.face) as i32;
            let dim = host.dimension().to_owned();
            let mut new = stack.clone();
            crate::cells::edit_custom_data(&mut new, |d| {
                for (k, v) in [("x", x), ("y", y), ("z", z), ("side", side), ("r", 0)] {
                    d.insert(java(k), Tag::Int(v));
                }
                d.insert(java("w"), Tag::String(java(&dim)));
            });
            replace_held(host, player, click.hand, stack, new);
            tell_plain(host, player, "Set replicator source");
        } else {
            tell_plain(host, player, "This does not host a grid node");
        }
        return Some(InteractionResult::SuccessServer);
    }
    let Some(world) = data_string(stack, "w") else {
        tell_plain(host, player, "No Source Defined");
        return Some(InteractionResult::SuccessServer);
    };
    let src = [data_int(stack, "x").unwrap_or(0), data_int(stack, "y").unwrap_or(0), data_int(stack, "z").unwrap_or(0)];
    let replications = data_int(stack, "r").unwrap_or(0) + 1;
    let (Some(src_dim), Some(src_level)) = (crate::net::known_dim(&world), host.level(&world)) else {
        tell_plain(host, player, "Src is no longer a grid block?");
        return Some(InteractionResult::SuccessServer);
    };
    let src_block = crate::net::block_id(&*host, src_level, src);
    if !crate::net::is_network_block(&src_block) && !crate::bus::is_cell_block(&block_name(&*host, src_level, src)) {
        tell_plain(host, player, "Src is no longer a grid block?");
        return Some(InteractionResult::SuccessServer);
    }
    if crate::net::with_net(src_dim, |n| !n.grid_of.contains_key(&src)) {
        tell_plain(host, player, "No grid node?");
        return Some(InteractionResult::SuccessServer);
    }
    // ISpatialService's region: the pylons' bounds (the volume inside them, out one on each side).
    let Some((inner_lo, inner_hi, _)) = crate::spatial::region(src_dim, src) else {
        tell_plain(host, player, "requires valid spatial pylon setup.");
        return Some(InteractionResult::SuccessServer);
    };
    let min = [inner_lo[0] - 1, inner_lo[1] - 1, inner_lo[2] - 1];
    let max = [inner_hi[0] + 1, inner_hi[1] + 1, inner_hi[2] + 1];
    let size = [max[0] - min[0], max[1] - min[1], max[2] - min[2]];
    let yaw = host.player(player).and_then(|p| p.entity().rotation(&*host)).map_or(0.0, |r| r[0]);
    // Invert to maintain correct sign for west/east; rotate by 90 degree, so north/south are negative/positive.
    let x_rot = -signum(wrap_degrees(yaw));
    let z_rot = signum(wrap_degrees(yaw + 90.0));
    let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
    for r_x in 0..replications {
        for r_y in 0..replications {
            for r_z in 0..replications {
                // Offset x/z by the rotation index. For sake of simplicity always grow upwards.
                let rel = [
                    min[0] - src[0] + x + r_x * size[0] * x_rot,
                    min[1] - src[1] + y + r_y * size[1],
                    min[2] - src[2] + z + r_z * size[2] * z_rot,
                ];
                // Copy a single SC instance completely.
                for i in 1..size[0] {
                    for j in 1..size[1] {
                        for k in 1..size[2] {
                            let p = [min[0] + i, min[1] + j, min[2] + k];
                            let d = [i + rel[0], j + rel[1], k + rel[2]];
                            let Some(state) = src_level.block_state(&*host, p) else { continue };
                            let data = host.block_entity(src_level, p).and_then(|be| be.data(&*host));
                            let _ = level.set_block(host, d, state, flags);
                            if let Some(data) = data
                                && let Some(be) = host.block_entity(level, d)
                            {
                                let _ = be.replace_data(host, data);
                            }
                        }
                    }
                }
            }
        }
    }
    Some(InteractionResult::SuccessServer)
}

// ---- The blocks

/// Block entities this module ticks.
pub(crate) fn ticks(block: &str) -> bool {
    matches!(block, ITEM_GEN | CHUNK_LOADER | CUBE_GEN | ENERGY_GEN)
}

#[derive(Default)]
struct State {
    /// Item generators and chunk loaders seen since they loaded (onLoad / onReady ran).
    loaded: HashSet<(&'static str, Pos)>,
    /// An item generator's new filter (`setItem`), applied at its tick: the item's id, "" for every item.
    filters: HashMap<(&'static str, Pos), String>,
    /// Each filtered item generator's place in its item's stacks.
    filter_cursor: HashMap<(&'static str, Pos), usize>,
    /// The place in every item's stacks (ItemGenBlockEntity.SHARED_POSSIBLE_ITEMS, shared by all generators).
    shared_cursor: usize,
    /// Every item's stacks, in the registry's order (each damage of a damageable item).
    shared: Vec<(ItemKey, Option<u32>)>,
    /// Cube generators (CubeGeneratorBlockEntity's fields, not saved).
    cubes: HashMap<(&'static str, Pos), Cube>,
    /// Cubes due: their block gives way at the level's tick end (a block entity can't remove itself in its tick).
    spawns: Vec<(&'static str, Pos, Cube)>,
    /// Chunk loaders gone: their chunk let go at the level's tick end.
    released: Vec<(&'static str, Pos)>,
}

#[derive(Clone)]
struct Cube {
    size: i32,
    item: Option<ItemStack>,
    countdown: i32,
    who: Option<(u128, Hand)>,
}

impl Default for Cube {
    fn default() -> Self {
        Cube { size: 3, item: None, countdown: 20 * 10, who: None }
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(State::default))
}

pub(crate) fn forget_all() {
    *STATE.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// ItemGenBlockEntity's inventory: 16 slots of 64, every side, in and out (AppEngInternalInventory.toItemHandler).
pub(crate) fn container_of(block: &str) -> Option<ModContainer> {
    (block == ITEM_GEN).then(|| ModContainer {
        slots: 16,
        faces: std::array::from_fn(|_| (0..16).collect()),
        inputs: (0..16).collect(),
        outputs: (0..16).collect(),
        insert_rules: Vec::new(),
        menu: None,
    })
}

/// The blocks' use (their `onActivated`): None for other blocks.
pub(crate) fn use_block(host: &mut dyn ServerHost, click: &BlockClick<'_>) -> Option<InteractionResult> {
    let level = here(&*host)?;
    let block = block_name(&*host, level, click.pos);
    let dim = host.dimension();
    match block.as_str() {
        // ItemGenBlock: the held item (air: every item) is its item now.
        ITEM_GEN => {
            let item = click.stack.map(|s| crate::cells::sid(s).to_owned()).filter(|i| i != "minecraft:air").unwrap_or_default();
            with_state(|s| s.filters.insert((dim, click.pos), item));
            Some(InteractionResult::SuccessServer)
        }
        // PhantomNodeBlock.triggerCrashMode: its second node exposed on every side (the port's network has one node a
        // block: nothing more to expose).
        PHANTOM_NODE => Some(InteractionResult::SuccessServer),
        CUBE_GEN => {
            cube_click(host, dim, click);
            Some(InteractionResult::SuccessServer)
        }
        _ => None,
    }
}

/// CubeGeneratorBlockEntity.click.
fn cube_click(host: &mut dyn ServerHost, dim: &'static str, click: &BlockClick<'_>) {
    let held = click.stack.filter(|s| s.count() > 0 && crate::cells::sid(s) != "minecraft:air").cloned();
    let alternate = sneaking(&*host, click.player);
    let line = with_state(|s| {
        let c = s.cubes.entry((dim, click.pos)).or_default();
        c.who = Some((click.player, click.hand));
        match held {
            None => {
                c.item = None;
                c.size = cube_size(c.size, alternate);
                Some(format!("Size: {}", c.size))
            }
            Some(stack) => {
                c.countdown = 20 * 10;
                c.item = Some(stack);
                None
            }
        }
    });
    if let Some(line) = line {
        tell_plain(host, click.player, &line);
    }
}

/// An empty-hand click's new size: one more, or one less sneaking, kept to 3..64.
pub(crate) fn cube_size(size: i32, alternate: bool) -> i32 {
    (if alternate { size - 1 } else { size + 1 }).clamp(3, 64)
}

pub(crate) fn tick(host: &mut dyn ServerHost, pos: Pos, block: &str, fields: &mut Fields) {
    match block {
        ITEM_GEN => item_gen_tick(host, pos, fields),
        CHUNK_LOADER => chunk_loader_tick(host, pos),
        CUBE_GEN => cube_tick(host, pos),
        ENERGY_GEN => energy_tick(host, pos),
        _ => {}
    }
}

// -- ItemGenBlockEntity

fn item_stack(host: &dyn Host, key: ItemKey, damage: Option<u32>) -> Option<ItemStack> {
    let count = if damage.is_some() { 1 } else { host.max_stack_size(key).unwrap_or(64).max(1) };
    let mut stack = ItemStack::new(key, count)?;
    if let Some(d) = damage {
        let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
        patch.insert(java("minecraft:damage"), Tag::Int(d as i32));
        let _ = stack.set_components(patch);
    }
    Some(stack)
}

/// addPossibleItem: a damageable item's every damage value, else the item itself.
fn possible(host: &dyn Host, key: ItemKey) -> Vec<(ItemKey, Option<u32>)> {
    match host.max_damage(key).filter(|m| *m > 0) {
        Some(max) => (0..max).map(|d| (key, Some(d))).collect(),
        None => vec![(key, None)],
    }
}

/// refillSlot's next stack (the queue's head, put back at its tail), or None with nothing to offer.
fn next_stack(host: &dyn Host, dim: &'static str, pos: Pos, filter: Option<ItemKey>) -> Option<ItemStack> {
    let (key, damage) = match filter {
        Some(key) => {
            let list = possible(host, key);
            with_state(|s| {
                let c = s.filter_cursor.entry((dim, pos)).or_default();
                let e = list.get(*c % list.len().max(1)).copied();
                *c = (*c + 1) % list.len().max(1);
                e
            })?
        }
        None => {
            let empty = with_state(|s| s.shared.is_empty());
            if empty {
                let all: Vec<(ItemKey, Option<u32>)> = host
                    .item_keys()
                    .into_iter()
                    .filter(|k| k.id(host).is_some_and(|id| id != "minecraft:air"))
                    .flat_map(|k| possible(host, k))
                    .collect();
                with_state(|s| s.shared = all);
            }
            with_state(|s| {
                if s.shared.is_empty() {
                    return None;
                }
                let e = s.shared[s.shared_cursor % s.shared.len()];
                s.shared_cursor = (s.shared_cursor + 1) % s.shared.len();
                Some(e)
            })?
        }
    };
    item_stack(host, key, damage)
}

/// The generator's tick: a new filter (saved as `filter`) or a load refills every slot (onReady's refillInv), an
/// emptied slot is refilled (onChangeInventory).
fn item_gen_tick(host: &mut dyn ServerHost, pos: Pos, fields: &mut Fields) {
    let dim = host.dimension();
    let (fresh, new_filter) = with_state(|s| (s.loaded.insert((dim, pos)), s.filters.remove(&(dim, pos))));
    if let Some(f) = &new_filter {
        fields.nbt.insert(java("filter"), Tag::String(java(if f.is_empty() { "minecraft:air" } else { f })));
        with_state(|s| s.filter_cursor.remove(&(dim, pos)));
    }
    let filter = match fields.nbt.get(&java("filter")) {
        Some(Tag::String(id)) => crate::cells::item_key(&*host, &id.to_string_lossy()).filter(|_| id.to_string_lossy() != "minecraft:air"),
        _ => None,
    };
    let all = fresh || new_filter.is_some();
    fields.items.resize(16, None);
    for item in fields.items.iter_mut().take(16) {
        if (all || item.as_ref().is_none_or(|s| s.count() == 0))
            && let Some(stack) = next_stack(&*host, dim, pos, filter)
        {
            *item = Some(stack);
        }
    }
}

// -- ChunkLoaderBlockEntity

fn force(host: &mut dyn ServerHost, dim: &'static str, pos: Pos, on: bool) {
    let Some(level) = host.level(dim) else { return };
    if let Some(c) = host.chunk(level, [pos[0] >> 4, pos[2] >> 4]) {
        let _ = c.set_forced(host, on);
    }
}

/// onLoad: its chunk forced. (Its serverTick's check only ever un-forces a chunk that isn't forced: nothing.)
fn chunk_loader_tick(host: &mut dyn ServerHost, pos: Pos) {
    let dim = host.dimension();
    if with_state(|s| s.loaded.insert((dim, pos))) {
        force(host, dim, pos, true);
    }
}

/// `block_changed`: a chunk loader or item generator gone (setRemoved).
pub(crate) fn note_changed(dim: &'static str, pos: Pos, old: &str, new: &str) {
    if old == new {
        return;
    }
    if old == CHUNK_LOADER {
        with_state(|s| s.released.push((dim, pos)));
    }
    if matches!(old, ITEM_GEN | CHUNK_LOADER | CUBE_GEN) {
        with_state(|s| {
            s.loaded.remove(&(dim, pos));
            s.filters.remove(&(dim, pos));
            s.filter_cursor.remove(&(dim, pos));
            s.cubes.remove(&(dim, pos));
        });
    }
}

// -- CubeGeneratorBlockEntity

/// serverTick: with an item, a countdown told to every player each second, then the cube.
fn cube_tick(host: &mut dyn ServerHost, pos: Pos) {
    let dim = host.dimension();
    let say = with_state(|s| {
        let c = s.cubes.get_mut(&(dim, pos))?;
        c.item.as_ref()?;
        c.countdown -= 1;
        let say = (c.countdown % 20 == 0).then(|| format!("Spawning in... {}", c.countdown / 20));
        if c.countdown <= 0 {
            let cube = c.clone();
            s.cubes.remove(&(dim, pos));
            s.spawns.push((dim, pos, cube));
        }
        say
    });
    if let Some(line) = say {
        for p in host.players().server_players() {
            let _ = p.tell(host, Text::literal(line.clone()));
        }
    }
}

/// The level's tick end: chunk loaders' chunks let go, cubes spawned.
pub(crate) fn level_tick(host: &mut dyn ServerHost, level: LevelRef) {
    let dim = host.dimension();
    let (released, spawns) = with_state(|s| {
        let (r, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.released).into_iter().partition(|r| r.0 == dim);
        s.released = rest;
        let (c, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut s.spawns).into_iter().partition(|c| c.0 == dim);
        s.spawns = rest;
        (r, c)
    });
    for (_, pos) in released {
        force(host, dim, pos, false);
    }
    for (_, pos, cube) in spawns {
        spawn(host, level, pos, &cube);
    }
}

/// The positions a cube of `size` takes (x and z from -size/2 to size/2 - 1, y from one below up).
pub(crate) fn cube_positions(pos: Pos, size: i32) -> Vec<Pos> {
    let half = size / 2;
    let mut out = Vec::new();
    for y in 0..size {
        for x in -half..half {
            for z in -half..half {
                out.push([pos[0] + x, pos[1] + y - 1, pos[2] + z]);
            }
        }
    }
    out
}

/// CubeGeneratorBlockEntity.spawn: the block removed, then the item used at each position of the cube, upward
/// (a DirectionalPlaceContext: a block item places its block where the block there can be replaced; another item's
/// useOn runs through a fake player). Each use is taken from the stack the player clicked with while it lasts (Java's
/// context holds that very stack).
fn spawn(host: &mut dyn ServerHost, level: LevelRef, pos: Pos, cube: &Cube) {
    let _ = level.remove_block(host, pos, false);
    let Some(stack) = &cube.item else { return };
    let item = stack.item();
    let mut placed = 0u32;
    let Some(block) = host.item_block(item) else {
        // Another item's useOn, as Java's context: a fake player holding it uses it on the bottom of each position.
        let owner = cube.who.map_or(0, |w| w.0);
        if let Some(fake) = host.fake_player(level, owner, "[AE2]") {
            for p in cube_positions(pos, cube.size) {
                let hit = BlockHit::new([f64::from(p[0]) + 0.5, f64::from(p[1]), f64::from(p[2]) + 0.5], [0, -1, 0], false);
                let eye = [f64::from(p[0]) + 0.5, f64::from(p[1]) - 0.5, f64::from(p[2]) + 0.5];
                let setup = PlayerActionSetup::new(Some(stack.clone()), eye, 0.0, -90.0, false);
                if let Ok(r) = fake.perform_action_scoped(host, PlayerAction::UseOn { hand: Hand::Main, pos: p, hit }, setup)
                    && r.held.as_ref() != Some(stack)
                {
                    placed += 1;
                }
            }
        }
        take_used(host, cube, stack, placed);
        return;
    };
    for p in cube_positions(pos, cube.size) {
        let replaceable = level.block_state(&*host, p).and_then(|s| host.block_states().replaceable(s)).unwrap_or(false);
        if !replaceable {
            continue;
        }
        let ctx = PlacementContext::directional(BlockPos::new(p[0], p[1], p[2]), Direction::Up, Direction::Down, Some(item));
        let Some(state) = level.state_for_placement(host, block, &ctx).ok().flatten() else { continue };
        if level.set_block(host, p, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS).is_ok() {
            placed += 1;
        }
    }
    take_used(host, cube, stack, placed);
}

/// What the cube used, taken from the stack the player clicked with (unless creative).
fn take_used(host: &mut dyn ServerHost, cube: &Cube, stack: &ItemStack, placed: u32) {
    if let Some((player, hand)) = cube.who {
        let creative = host.player(player).and_then(|p| p.is_creative(&*host)).unwrap_or(false);
        let take = placed.min(stack.count());
        if !creative && take > 0 {
            let place = ItemPlace::PlayerHand { player, hand };
            let res = ItemResource::of(stack);
            let _ = host.transaction(|host, tx| Ok::<u32, ()>(place.extract(host, tx, &res, take).unwrap_or(0)));
        }
    }
}

// -- EnergyGeneratorBlockEntity

/// The base energy injected each tick; adjacent energy generators raise it to pow(base, 1 + generators).
const BASE_ENERGY: u32 = 8;

/// IntMath.pow(BASE_ENERGY, tier) (int overflow wraps, as Java's does; at most 8^7).
pub(crate) fn energy_for(tier: u32) -> u32 {
    BASE_ENERGY.wrapping_pow(tier)
}

fn energy_tick(host: &mut dyn ServerHost, pos: Pos) {
    let Some(level) = here(&*host) else { return };
    let tier = 1 + SIDES.iter().filter(|d| block_name(&*host, level, add(pos, **d)) == ENERGY_GEN).count() as u32;
    let amount = energy_for(tier);
    for d in SIDES {
        let target = add(pos, d);
        let face = crate::parts::dir_of([-d[0], -d[1], -d[2]]);
        if let Some(cap) = level.capability(host, &ENERGY, target, Some(face)) {
            let _ = host.transaction(|host, tx| Ok::<u32, ()>(cap.insert(host, tx, amount).unwrap_or(0)));
        }
    }
}

/// Its own FE (IEnergyStorage): Integer.MAX_VALUE held, all of any request given, nothing taken in.
pub(crate) struct EndlessEnergy;

impl EnergyHandler for EndlessEnergy {
    fn amount(&self, _host: &mut dyn ServerHost) -> u32 {
        i32::MAX as u32
    }
    fn capacity(&self, _host: &mut dyn ServerHost) -> u32 {
        i32::MAX as u32
    }
    fn insert(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, _amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(0)
    }
    fn extract(&self, _host: &mut dyn ServerHost, _tx: &TransactionContext, amount: u32) -> Result<u32, TransactionError<Overanswered>> {
        Ok(amount)
    }
}

pub(crate) fn energy_handler(_host: &mut dyn ServerHost, _at: BlockSide) -> Option<Box<dyn EnergyHandler>> {
    Some(Box::new(EndlessEnergy))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eraser_box() {
        assert!(inside_box([48, -48, 0], [0, 0, 0]));
        assert!(!inside_box([49, 0, 0], [0, 0, 0]));
        assert!(!inside_box([0, 0, -49], [0, 0, 0]));
    }

    #[test]
    fn placer_modes_cycle_from_normal() {
        assert_eq!(next_mode(None), 1);
        assert_eq!(next_mode(Some(1)), 2);
        assert_eq!(next_mode(Some(6)), 0);
        assert_eq!(crate::meteor::CRATERS[1].1, "NORMAL");
    }

    #[test]
    fn cube_sizes_and_positions() {
        assert_eq!(cube_size(3, true), 3);
        assert_eq!(cube_size(3, false), 4);
        assert_eq!(cube_size(64, false), 64);
        // Size 3: x and z from -1 to 0 (Java's `x < half`), three layers from one below.
        let p = cube_positions([10, 64, 10], 3);
        assert_eq!(p.len(), 3 * 2 * 2);
        assert!(p.contains(&[9, 63, 9]) && p.contains(&[10, 65, 10]) && !p.contains(&[11, 64, 10]));
    }

    #[test]
    fn energy_tiers() {
        assert_eq!(energy_for(1), 8);
        assert_eq!(energy_for(2), 64);
        assert_eq!(energy_for(7), 2_097_152);
    }

    #[test]
    fn degrees_wrap() {
        assert_eq!(wrap_degrees(190.0), -170.0);
        assert_eq!(wrap_degrees(-190.0), 170.0);
        assert_eq!(signum(wrap_degrees(0.0)), 0);
        assert_eq!(signum(wrap_degrees(90.0 + 90.0)), -1);
    }

    #[test]
    fn owner_classes() {
        assert_eq!(owner_class("ae2:fluix_glass_cable"), "GlassCablePart");
        assert_eq!(owner_class("ae2:white_smart_dense_cable"), "SmartDenseCablePart");
        assert_eq!(owner_class("ae2:fluix_covered_dense_cable"), "CoveredDenseCablePart");
        assert_eq!(owner_class("ae2:controller"), "ControllerBlockEntity");
        assert_eq!(owner_class("ae2:import_bus"), "ImportBusPart");
        assert_eq!(owner_class("ae2:1k_crafting_storage"), "CraftingBlockEntity");
    }

    #[test]
    fn walks_to_the_controller() {
        let nodes: HashSet<Pos> = [[0, 0, 0], [1, 0, 0], [2, 0, 0], [3, 0, 0]].into_iter().collect();
        assert_eq!(cable_distance(&nodes, [3, 0, 0], |p| *p == [0, 0, 0]), 3);
        assert_eq!(cable_distance(&nodes, [0, 0, 0], |p| *p == [0, 0, 0]), 0);
    }

    #[test]
    fn java_doubles() {
        assert_eq!(java_double(250.0), "250.0");
        assert_eq!(java_double(12.5), "12.5");
    }
}
