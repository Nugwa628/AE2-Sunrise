//! AE2's test-only commands (appeng.server.Commands with `test` set: registered only while
//! `general.unsupportedDeveloperTools` is on, as AECommand's `requires` hides them otherwise):
//! - `/ae2 compass` (TestCompassCommand): for each section of the chunk the command runs in, whether the compass
//!   knows a mysterious cube there (CompassRegion);
//! - `/ae2 setuptestworld [plot]` (SetupTestWorldCommand, server.testworld): in creative mode, the game rules for
//!   testing (no day cycle at day time 1000, no weather, no mob spawning), every entity but the players gone, and
//!   AE2's test plots built side by side around the player (TestWorldGenerator: the area cleared, a sky stone brick
//!   platform, each plot outlined in small bricks with a sign naming it), the player flying, given a full colour
//!   applicator and moved to the plots when outside them.
//!
//! The plots (server.testplots) here are the ones built from blocks, cables and the slots of block entities; the
//! ones with parts on cables, configured parts, patterns, crafting jobs or `afterGridInitAt` actions aren't (see
//! the F15 report). `/ae2 testmeteorites` is gated in `commands.rs`.

use crate::util::*;
use mod_api::*;

/// `register_commands`: the test commands, while the developer tools are on.
pub(crate) fn register_commands(event: &mut RegisterCommandsEvent<'_>) {
    if !crate::dev_tools::enabled() {
        return;
    }
    for usage in ["ae2 compass", "ae2 setuptestworld [plot:id]"] {
        event.commands.push(Command::op(usage, 4).executes(|host, source, c| {
            run(host, source, c);
            Ok(1)
        }));
    }
}

fn run(host: &mut dyn ServerHost, source: &CommandSource, c: &CommandInvocation) {
    // The option turned off since (`/ae2 reloadconfig` asks for the commands again; until then, nothing).
    if !crate::dev_tools::enabled() {
        return;
    }
    let words: Vec<&str> = c.literals.iter().map(String::as_str).collect();
    match words.get(1).copied() {
        Some("compass") => compass(host, c),
        Some("setuptestworld") => {
            let plot = match c.argument("plot") {
                Some(CommandArgumentValue::String(s)) => Some(s.clone()),
                _ => None,
            };
            setup(host, source, plot.as_deref());
        }
        _ => {}
    }
}

// ---- /ae2 compass

/// The section index (from the level's lowest) of a block height.
pub(crate) fn section_index(y: i32, min_y: i32) -> i32 {
    (y >> 4) - (min_y >> 4)
}

/// TestCompassCommand.call: a line for each section `0..=getSectionsCount()`.
fn compass(host: &mut dyn ServerHost, c: &CommandInvocation) {
    let Some(level) = here(&*host) else { return };
    let dim = host.dimension();
    let at = [c.position[0].floor() as i32, c.position[2].floor() as i32];
    let chunk = [at[0] >> 4, at[1] >> 4];
    let (min_y, height) = level.height(&*host).unwrap_or((-64, 384));
    let cubes = crate::handtools::cubes_in_chunk(&*host, dim, chunk);
    for i in 0..=height / 16 {
        let has = cubes.iter().any(|y| section_index(*y, min_y) == i);
        let (y_min, y_max) = (i * 16, (i + 1) * 16 - 1);
        let args = [y_min, y_max, i].iter().map(|n| Text::literal(n.to_string())).chain([Text::literal(has.to_string())]).collect();
        let _ = host.commands().feedback(Text::translate("chat.ae2.CompassTestSection", args), false);
    }
}

// ---- /ae2 setuptestworld

/// PlayerMessages' line `chat.ae2.<name>`.
fn msg(name: &str, args: Vec<Text>) -> Text {
    Text::translate(format!("chat.ae2.{name}"), args)
}

/// SetupTestWorldCommand.setupTestWorld.
fn setup(host: &mut dyn ServerHost, source: &CommandSource, plot: Option<&str>) {
    let started = std::time::Instant::now();
    let CommandSource::Player { player, .. } = source else {
        let _ = host.commands().failure(msg("TestWorldSetupFailed", vec![Text::literal("A player is required to run this command here")]));
        return;
    };
    let player = *player;
    if !player.is_creative(&*host).unwrap_or(false) {
        let _ = host.commands().failure(msg("TestWorldNotInCreativeMode", Vec::new()));
        return;
    }
    let Some(level) = here(&*host) else { return };
    // isSuperflatWorld: `getChunkSource().getGenerator() instanceof FlatLevelSource` (sunrise#6115).
    if level.generator_type(&*host).map(|g| g.to_string()).as_deref() != Some("minecraft:flat") {
        let _ = host.commands().failure(msg("TestWorldNotInSuperflat", Vec::new()));
        return;
    }
    let plots: Vec<Plot> = match plot {
        Some(id) => match plots().into_iter().find(|p| p.id == id) {
            Some(p) => vec![p],
            None => {
                let _ = host.commands().failure(msg("TestWorldSetupFailed", vec![Text::literal(format!("Unknown plot {id}"))]));
                return;
            }
        },
        None => plots(),
    };
    change_game_rules(host, level);
    remove_all_entities_but_players(host);
    // The player's block, at least 3 above the lowest block.
    let e = player.entity();
    let mut origin = e.block_position(&*host).unwrap_or([0, 64, 0]);
    let (min_y, _) = level.height(&*host).unwrap_or((-64, 384));
    if origin[1] - 3 < min_y {
        origin[1] = min_y + 3;
    }
    let generator = Generator::new(origin, plots);
    generator.generate(host, level);
    if let Some(mut a) = player.abilities(&*host) {
        a.flying = true;
        let _ = player.set_abilities(host, a);
    }
    kit_out(host, player.uuid());
    // Only teleport the player if they're not within the bounds already.
    if !generator.within_bounds(e.block_position(&*host).unwrap_or(origin)) {
        let p = generator.start;
        let _ = e.teleport_to(host, [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])], Some([0.0, 0.0]));
    }
    let _ = host.commands().feedback(msg("TestWorldSetupComplete", vec![Text::literal(stopwatch(started.elapsed()))]), true);
}

/// Guava's Stopwatch.toString: four significant digits in the largest unit that keeps the value at 1 or more.
pub(crate) fn stopwatch(d: std::time::Duration) -> String {
    let nanos = d.as_nanos() as f64;
    let units: [(f64, &str); 7] = [
        (86_400e9, "d"),
        (3_600e9, "h"),
        (60e9, "min"),
        (1e9, "s"),
        (1e6, "ms"),
        (1e3, "\u{3bc}s"),
        (1.0, "ns"),
    ];
    let (scale, unit) = units.iter().copied().find(|(s, _)| nanos >= *s).unwrap_or((1.0, "ns"));
    let v = nanos / scale;
    // String.format("%.4g"): four significant digits.
    let digits = if v > 0.0 { (3 - v.log10().floor() as i32).max(0) as usize } else { 3 };
    format!("{v:.digits$} {unit}")
}

/// changeGameRules: makeAlwaysDaytime, disableWeather, disableMobSpawning.
fn change_game_rules(host: &mut dyn ServerHost, level: LevelRef) {
    // 26.3's names first, then the 1.20 ones Java names (`set_game_rule` refuses a rule it doesn't know).
    for names in [["advance_time", "doDaylightCycle"], ["advance_weather", "doWeatherCycle"], ["spawn_mobs", "doMobSpawning"]] {
        if !level.set_game_rule(host, names[0], GameRuleValue::Bool(false)) {
            let _ = level.set_game_rule(host, names[1], GameRuleValue::Bool(false));
        }
    }
    if let Some(overworld) = host.level("minecraft:overworld") {
        let _ = overworld.set_clock_time(host, 1000);
        let _ = overworld.set_weather(host, 9999, 0, false, false);
    }
}

/// removeAllEntitiesButPlayer, in every level (`discard` leaves players alone).
fn remove_all_entities_but_players(host: &mut dyn ServerHost) {
    let mut levels = Vec::new();
    let _ = host.levels().visit_levels(&mut |l| {
        levels.push(l);
        std::ops::ControlFlow::Continue(())
    });
    for level in levels {
        discard_entities(host, level);
    }
}

fn discard_entities(host: &mut dyn ServerHost, level: LevelRef) {
    let mut all = Vec::new();
    let _ = level.visit_all_entities(&*host, &mut |e| {
        all.push(e);
        std::ops::ControlFlow::Continue(())
    });
    for e in all {
        let is_player = e.uuid(host).is_some_and(|u| host.player(u).is_some());
        if !is_player {
            let _ = e.discard(host);
        }
    }
}

/// AEColor's dyes, in AEColor's order (ColorApplicatorItem.VANILLA_DYES).
const DYES: [&str; 16] = [
    "minecraft:white_dye", "minecraft:orange_dye", "minecraft:magenta_dye", "minecraft:light_blue_dye",
    "minecraft:yellow_dye", "minecraft:lime_dye", "minecraft:pink_dye", "minecraft:gray_dye", "minecraft:light_gray_dye",
    "minecraft:cyan_dye", "minecraft:purple_dye", "minecraft:blue_dye", "minecraft:brown_dye", "minecraft:green_dye",
    "minecraft:red_dye", "minecraft:black_dye",
];

/// ColorApplicatorItem.createFullColorApplicator: 128 of every dye and of snowballs, two energy cards, full power.
fn full_color_applicator(host: &dyn Host) -> Option<ItemStack> {
    let mut stack = crate::cells::new_stack(host, "ae2:color_applicator", 1)?;
    let mut contents = crate::core::CellContents::default();
    for id in DYES.iter().chain(["minecraft:snowball"].iter()) {
        let Some(item) = crate::cells::new_stack(host, id, 1) else { continue };
        contents.keys.push(crate::cells::key_of(host, &item));
        contents.amounts.push(128);
        contents.item_count += 128;
    }
    crate::cells::write_cell(&mut stack, &contents);
    crate::cells::edit_custom_data(&mut stack, |d| {
        d.insert(java("ae2:upgrades"), Tag::List(vec![Tag::String(java("ae2:energy_card")), Tag::String(java("ae2:energy_card"))]));
    });
    let max = crate::powered::capacity(&stack).unwrap_or(0.0);
    crate::world::set_item_power(&mut stack, max);
    Some(stack)
}

/// kitOutPlayer: a full colour applicator, unless the player has one.
fn kit_out(host: &mut dyn ServerHost, player: u128) {
    let has = host.player(player).and_then(|p| p.inventory_slots_owned(&*host)).unwrap_or_default().iter().any(|(_, s)| crate::cells::sid(s) == "ae2:color_applicator");
    if has {
        return;
    }
    if let Some(stack) = full_color_applicator(&*host) {
        crate::wrench::give_or_drop(host, player, stack);
    }
}

// ---- The plots (server.testworld)

/// A box, min and max inclusive (BoundingBox).
pub(crate) type Bb = [i32; 6];

/// Plot.bb: "x y z", each a number or a range `[from,to]`. None for a malformed or inverted one.
pub(crate) fn bb(def: &str) -> Option<Bb> {
    let parts: Vec<&str> = def.split_whitespace().collect();
    if parts.len() != 3 {
        return None;
    }
    let mut p = [0; 6];
    for (i, part) in parts.iter().enumerate() {
        let (a, b) = match part.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
            Some(range) => {
                let (a, b) = range.split_once(',')?;
                (a.parse().ok()?, b.parse().ok()?)
            }
            None => {
                let v: i32 = part.parse().ok()?;
                (v, v)
            }
        };
        if a > b {
            return None;
        }
        p[i] = a;
        p[i + 3] = b;
    }
    Some(p)
}

fn encapsulate(boxes: impl IntoIterator<Item = Bb>) -> Option<Bb> {
    boxes.into_iter().reduce(|a, b| [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[3].max(b[3]), a[4].max(b[4]), a[5].max(b[5])])
}

/// A build action: a block state over a box (PlaceBlockState), or an item put in a slot of the block entity at each
/// position of a box (the plots' block entity customizers: `setItemDirect`, `insertItem`, a hopper's `setItem`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Action {
    State(Bb, String),
    Slot(Bb, u32, &'static str, u32),
}

impl Action {
    fn bounds(&self) -> Bb {
        match self {
            Action::State(b, _) | Action::Slot(b, ..) => *b,
        }
    }
}

/// Plot / PlotBuilder: the actions, relative to the plot's origin.
#[derive(Clone, Debug, Default)]
pub(crate) struct Plot {
    pub(crate) id: String,
    pub(crate) actions: Vec<Action>,
    offset: [i32; 3],
}

impl Plot {
    fn new(id: &str) -> Self {
        Plot { id: format!("ae2:{id}"), ..Plot::default() }
    }

    /// PlotBuilder.offset: the next actions moved.
    fn offset(&mut self, x: i32, y: i32, z: i32) -> &mut Self {
        self.offset = [x, y, z];
        self
    }

    fn moved(&self, b: Bb) -> Bb {
        let o = self.offset;
        [b[0] + o[0], b[1] + o[1], b[2] + o[2], b[3] + o[0], b[4] + o[1], b[5] + o[2]]
    }

    fn bb(&self, def: &str) -> Bb {
        self.moved(bb(def).unwrap_or_else(|| panic!("Invalid bb: {def}")))
    }

    fn at(&self, p: Pos) -> Bb {
        self.moved([p[0], p[1], p[2], p[0], p[1], p[2]])
    }

    /// blockState / block: the state (a block id with its properties, `minecraft:hopper[facing=down]`).
    fn block(&mut self, def: &str, state: &str) {
        let b = self.bb(def);
        self.actions.push(Action::State(b, state.to_owned()));
    }

    fn block_at(&mut self, p: Pos, state: &str) {
        let b = self.at(p);
        self.actions.push(Action::State(b, state.to_owned()));
    }

    fn slot(&mut self, def: &str, slot: u32, item: &'static str, count: u32) {
        let b = self.bb(def);
        self.actions.push(Action::Slot(b, slot, item, count));
    }

    fn creative_energy_cell(&mut self, def: &str) {
        self.block(def, "ae2:creative_energy_cell");
    }

    /// cable(bb): AE2's transparent smart cable; denseCable: its dense one.
    fn cable(&mut self, def: &str) {
        self.block(def, "ae2:fluix_smart_cable");
    }

    fn dense_cable(&mut self, def: &str) {
        self.block(def, "ae2:fluix_smart_dense_cable");
    }

    /// hopper: facing `direction`, empty.
    fn hopper(&mut self, def: &str, direction: &str) {
        self.block(def, &format!("minecraft:hopper[facing={direction}]"));
    }

    /// filledHopper: each of its five slots holds one of `item`.
    fn filled_hopper(&mut self, def: &str, direction: &str, item: &'static str) {
        self.hopper(def, direction);
        for i in 0..5 {
            self.slot(def, i, item, 1);
        }
    }

    /// leverOn: a lever on `side` of `pos` (a wall lever facing that way; on the top or bottom, facing east).
    fn lever_on(&mut self, pos: Pos, side: &str) -> Pos {
        let d = SIDES[SIDE_NAMES.iter().position(|s| *s == side).unwrap_or(1)];
        let at = add(pos, d);
        let (face, facing) = match side {
            "up" => ("ceiling", "east"),
            "down" => ("floor", "east"),
            s => ("wall", s),
        };
        self.block_at(at, &format!("minecraft:lever[face={face},facing={facing}]"));
        at
    }

    /// Plot.getBounds.
    pub(crate) fn bounds(&self) -> Bb {
        encapsulate(self.actions.iter().map(Action::bounds)).unwrap_or_default()
    }

    /// Plot.build: each action at `origin`, in order.
    fn build(&self, host: &mut dyn ServerHost, level: LevelRef, origin: Pos) {
        let flags = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        for action in &self.actions {
            let b = action.bounds();
            for x in b[0]..=b[3] {
                for y in b[1]..=b[4] {
                    for z in b[2]..=b[5] {
                        let p = [origin[0] + x, origin[1] + y, origin[2] + z];
                        match action {
                            Action::State(_, state) => {
                                if let Some(s) = host.block_state_id(state) {
                                    let _ = level.set_block(host, p, s, flags);
                                } else {
                                    debug(&format!("testworld: {}: no block state {state}", self.id));
                                }
                            }
                            Action::Slot(_, slot, item, count) => {
                                let (Some(be), Some(stack)) = (host.block_entity(level, p), crate::cells::new_stack(&*host, item, *count)) else { continue };
                                let _ = host.transaction(|host, tx| be.set_item_slot(host, tx, *slot, Some(stack.clone())).map_err(|_| ()));
                            }
                        }
                    }
                }
            }
        }
    }
}

/// TestPlots.getPlotIds' plots, by id.
pub(crate) fn plots() -> Vec<Plot> {
    let mut out = vec![channel_assignment_test(), controller_inside_scs(), crafting_cpu_inside_scs(), inscriber(), simple_qnb_link()];
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

/// ChannelTests.channelAssignmentTest (its channel checks are a GameTest's).
fn channel_assignment_test() -> Plot {
    let mut plot = Plot::new("channel_assignment_test");
    plot.block("[-1,1] 0 0", "ae2:controller");
    plot.creative_energy_cell("0 -1 0");
    plot.block("0 1 0", "ae2:chest");
    plot.dense_cable("0 0 [1,3]");
    plot.block("0 0 4", "ae2:pattern_provider");
    plot.cable("[1,2] 0 3");
    plot.block("3 [0,1] [3,4]", "ae2:4k_crafting_storage");
    plot.cable("[4,9] 0 3");
    for at in ["5 1 3", "5 -1 3", "5 0 2", "5 0 4", "7 -1 3", "7 0 2", "7 0 4"] {
        plot.block(at, "ae2:interface");
    }
    plot.block("10 0 3", "ae2:256k_crafting_storage");
    plot
}

/// SpatialTestPlots' outer network: a 128³ spatial IO port with pylons along three axes, a lever on its west.
fn spatial_outer(plot: &mut Plot) {
    plot.creative_energy_cell("0 0 0");
    plot.block("[1,10] 0 0", "ae2:spatial_pylon");
    plot.block("0 [1,10] 0", "ae2:spatial_pylon");
    plot.block("0 0 [1,10]", "ae2:spatial_pylon");
    plot.block("-1 0 0", "ae2:spatial_io_port");
    plot.slot("-1 0 0", 0, "ae2:spatial_storage_cell_128", 1);
    plot.lever_on([-1, 0, 0], "west");
}

/// SpatialTestPlots.controllerInsideScs: controllers on the edges of a 3³ cube inside the spatial volume.
fn controller_inside_scs() -> Plot {
    let mut plot = Plot::new("controller_inside_scs");
    spatial_outer(&mut plot);
    plot.creative_energy_cell("[4,6] 3 [4,6]");
    for x in -1..=1i32 {
        for y in -1..=1i32 {
            for z in -1..=1i32 {
                if x.abs() + y.abs() + z.abs() >= 2 {
                    plot.block_at([5 + x, 5 + y, 5 + z], "ae2:controller");
                }
            }
        }
    }
    plot
}

/// SpatialTestPlots.craftingCpuInsideScs.
fn crafting_cpu_inside_scs() -> Plot {
    let mut plot = Plot::new("crafting_cpu_inside_scs");
    spatial_outer(&mut plot);
    plot.creative_energy_cell("3 0 3");
    plot.block("[2,4] [1,3] [2,4]", "ae2:64k_crafting_storage");
    plot
}

/// TestPlots.inscriber: the three processors' inscriber chains.
fn inscriber() -> Plot {
    let mut plot = Plot::new("inscriber");
    for (x, press, material) in [
        (0, "ae2:logic_processor_press", "minecraft:gold_ingot"),
        (5, "ae2:engineering_processor_press", "minecraft:diamond"),
        (10, "ae2:calculation_processor_press", "ae2:certus_quartz_crystal"),
    ] {
        plot.offset(x, 1, 2);
        processor_inscriber(&mut plot, press, material);
    }
    plot.offset(0, 0, 0);
    plot
}

/// TestPlots.processorInscriber (BlockOrientation.NORTH_WEST: facing north, spin 1).
fn processor_inscriber(plot: &mut Plot, press: &'static str, material: &'static str) {
    const INSCRIBER: &str = "ae2:inscriber[facing=north,spin=1]";
    // Set up the inscriber for the processor print.
    plot.filled_hopper("-1 3 0", "down", material);
    plot.creative_energy_cell("-1 2 1");
    plot.block("-1 2 0", INSCRIBER);
    plot.slot("-1 2 0", 0, press, 1);
    // Set up the inscriber for the silicon print.
    plot.filled_hopper("1 3 0", "down", "ae2:silicon");
    plot.creative_energy_cell("1 2 1");
    plot.block("1 2 0", INSCRIBER);
    plot.slot("1 2 0", 0, "ae2:silicon_press", 1);
    // Set up the inscriber for assembly.
    plot.hopper("1 1 0", "west");
    plot.hopper("-1 1 0", "east");
    plot.filled_hopper("0 2 0", "down", "minecraft:redstone");
    plot.creative_energy_cell("0 1 1");
    plot.block("0 1 0", INSCRIBER);
    plot.hopper("0 0 0", "down");
}

/// QnbTestPlots.simpleQnbLink: two quantum bridges, unlinked (the singularities are the GameTest's).
fn simple_qnb_link() -> Plot {
    let mut plot = Plot::new("simple_qnb_link");
    for origin in [[0, 1, 0], [4, 1, 0]] {
        plot.block_at(origin, "ae2:quantum_link");
        for x in -1..=1 {
            for y in -1..=1 {
                if x != 0 || y != 0 {
                    plot.block_at([origin[0] + x, origin[1] + y, origin[2]], "ae2:quantum_ring");
                }
            }
        }
    }
    plot
}

// ---- TestWorldGenerator

/// Padding around plots.
const PADDING: i32 = 3;
const OUTER_PADDING: i32 = 10;

/// RectanglePacking.pack: each size placed (x, y), and the area's width and height.
pub(crate) fn pack(sizes: &[(i32, i32)]) -> (i32, i32, Vec<(i32, i32)>) {
    #[derive(Clone, Copy)]
    struct R {
        x: i32,
        y: i32,
        w: i32,
        h: i32,
    }
    let area: i64 = sizes.iter().map(|(w, h)| i64::from(*w) * i64::from(*h)).sum();
    let max_width = sizes.iter().map(|s| s.0).max().unwrap_or(0);
    // Sort the rectangles for insertion by height, descending (a stable sort, as List.sort).
    let mut order: Vec<usize> = (0..sizes.len()).collect();
    order.sort_by(|a, b| sizes[*b].1.cmp(&sizes[*a].1));
    let mut boxes: Vec<R> = sizes.iter().map(|(w, h)| R { x: 0, y: 0, w: *w, h: *h }).collect();
    // Aim for a squarish resulting container, slightly adjusted for sub-100% space utilization.
    let start_width = ((area as f64 / 0.95).sqrt().ceil() as i32).max(max_width);
    let mut spaces = vec![R { x: 0, y: 0, w: start_width, h: i32::MAX }];
    for &bi in &order {
        let b = boxes[bi];
        for i in (0..spaces.len()).rev() {
            let s = spaces[i];
            if b.w > s.w || b.h > s.h {
                continue;
            }
            boxes[bi].x = s.x;
            boxes[bi].y = s.y;
            if b.w == s.w && b.h == s.h {
                let last = spaces.pop().unwrap_or(s);
                if i < spaces.len() {
                    spaces[i] = last;
                }
            } else if b.h == s.h {
                spaces[i].x += b.w;
                spaces[i].w -= b.w;
            } else if b.w == s.w {
                spaces[i].y += b.h;
                spaces[i].h -= b.h;
            } else {
                spaces.push(R { x: s.x + b.w, y: s.y, w: s.w - b.w, h: b.h });
                spaces[i].y += b.h;
                spaces[i].h -= b.h;
            }
            break;
        }
    }
    let w = boxes.iter().map(|r| r.x + r.w).max().unwrap_or(0);
    let h = boxes.iter().map(|r| r.y + r.h).max().unwrap_or(0);
    // In RectanglePacking's order (sorted by height), as its positioned list.
    (w, h, order.iter().map(|i| (boxes[*i].x, boxes[*i].y)).collect())
}

struct Positioned {
    origin: Pos,
    bounds: Bb,
    plot: Plot,
}

pub(crate) struct Generator {
    origin: Pos,
    plots: Vec<Positioned>,
    overall: Bb,
    start: Pos,
}

impl Generator {
    pub(crate) fn new(origin: Pos, plots: Vec<Plot>) -> Self {
        let sizes: Vec<(i32, i32)> = plots
            .iter()
            .map(|p| {
                let b = p.bounds();
                (b[3] - b[0] + 1 + 2 * PADDING, b[5] - b[2] + 1 + 2 * PADDING)
            })
            .collect();
        let (w, _, placed) = pack(&sizes);
        let mut order: Vec<usize> = (0..plots.len()).collect();
        order.sort_by(|a, b| sizes[*b].1.cmp(&sizes[*a].1));
        let positioned: Vec<Positioned> = order
            .iter()
            .zip(placed)
            .map(|(i, (x, y))| {
                let plot = plots[*i].clone();
                let rel = plot.bounds();
                // Java's plot origin is the packed spot only (its y is the origin's), not offset by `origin`'s x and z.
                let o = [x - rel[0] + PADDING, origin[1], y - rel[2] + PADDING];
                let bounds = [rel[0] + o[0], rel[1] + o[1], rel[2] + o[2], rel[3] + o[0], rel[4] + o[1], rel[5] + o[2]];
                Positioned { origin: o, bounds, plot }
            })
            .collect();
        let overall = encapsulate(positioned.iter().map(|p| p.bounds)).unwrap_or([origin[0], origin[1], origin[2], origin[0], origin[1], origin[2]]);
        Generator { origin, plots: positioned, overall, start: [origin[0] + w / 2, origin[1], origin[2] - 2] }
    }

    /// isWithinBounds: inside the plots' box grown by 10.
    pub(crate) fn within_bounds(&self, p: Pos) -> bool {
        let b = self.overall;
        (0..3).all(|i| (b[i] - 10..=b[i + 3] + 10).contains(&p[i]))
    }

    /// ChunkPos.rangeClosed over the plots' box grown by OUTER_PADDING.
    fn chunks(&self) -> Vec<[i32; 2]> {
        let b = self.overall;
        let (x0, z0, x1, z1) = ((b[0] - OUTER_PADDING) >> 4, (b[2] - OUTER_PADDING) >> 4, (b[3] + OUTER_PADDING) >> 4, (b[5] + OUTER_PADDING) >> 4);
        (x0..=x1).flat_map(|x| (z0..=z1).map(move |z| [x, z])).collect()
    }

    /// generate: clearLevel, buildPlatform, the plots (outline, sign, build), then the entities they left.
    fn generate(&self, host: &mut dyn ServerHost, level: LevelRef) {
        let Some(air) = host.block_state_id("minecraft:air") else { return };
        let (min_y, height) = level.height(&*host).unwrap_or((-64, 384));
        let all = BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS;
        // clearLevel: every block of the chunks around turned to air.
        for [cx, cz] in self.chunks() {
            for y in min_y..min_y + height {
                for x in cx * 16..cx * 16 + 16 {
                    for z in cz * 16..cz * 16 + 16 {
                        if level.block_state(&*host, [x, y, z]).is_some_and(|s| s != air) {
                            let _ = level.set_block(host, [x, y, z], air, all);
                        }
                    }
                }
            }
        }
        // buildPlatform: sky stone bricks 1 to 3 below the origin (the chunk written directly: no updates).
        if let Some(brick) = host.block_state_id("ae2:sky_stone_brick") {
            for [cx, cz] in self.chunks() {
                for x in cx * 16..cx * 16 + 16 {
                    for z in cz * 16..cz * 16 + 16 {
                        for y in -3..=-1 {
                            let _ = level.set_block(host, [x, self.origin[1] + y, z], brick, BlockUpdateFlags::CLIENTS);
                        }
                    }
                }
            }
        }
        for p in &self.plots {
            // Outline the plot: small bricks under it, one wider.
            if let Some(small) = host.block_state_id("ae2:sky_stone_small_brick") {
                for x in p.bounds[0] - 1..=p.bounds[3] + 1 {
                    for z in p.bounds[2] - 1..=p.bounds[5] + 1 {
                        let _ = level.set_block(host, [x, p.origin[1] - 1, z], small, all);
                    }
                }
            }
            place_sign(host, level, [p.bounds[3] + 2, self.origin[1], p.bounds[2] - 2], &p.plot.id);
            p.plot.build(host, level, p.origin);
        }
        // Clear up any item entities that might have spawned.
        discard_entities(host, level);
    }
}

/// A plot id's path in lines of 12 characters, at most four (a sign's lines).
pub(crate) fn sign_lines(id: &str) -> Vec<String> {
    let path = id.split_once(':').map_or(id, |(_, p)| p);
    let chars: Vec<char> = path.chars().collect();
    chars.chunks(12).take(4).map(|c| c.iter().collect()).collect()
}

/// placeSign: an oak sign turned 180°, its glowing white front naming the plot, editable by no one.
fn place_sign(host: &mut dyn ServerHost, level: LevelRef, at: Pos, id: &str) {
    let Some(state) = host.block_state_id("minecraft:oak_sign[rotation=8]") else { return };
    let _ = level.set_block(host, at, state, BlockUpdateFlags::NEIGHBORS | BlockUpdateFlags::CLIENTS);
    let Some(be) = host.block_entity(level, at) else { return };
    let mut lines: Vec<Tag> = sign_lines(id).into_iter().map(|l| Tag::String(java(&l))).collect();
    lines.resize(4, Tag::String(java("")));
    let mut front = Compound::new();
    front.insert(java("messages"), Tag::List(lines));
    front.insert(java("color"), Tag::String(java("white")));
    front.insert(java("has_glowing_text"), Tag::Byte(1));
    let mut data = be.data(&*host).unwrap_or_default();
    data.insert(java("front_text"), Tag::Compound(front));
    let _ = be.replace_data(host, data);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boxes_parse_as_plot_bb() {
        assert_eq!(bb("0 0 0"), Some([0, 0, 0, 0, 0, 0]));
        assert_eq!(bb("[-1,1] 0 [2,4]"), Some([-1, 0, 2, 1, 0, 4]));
        assert_eq!(bb("[3,1] 0 0"), None);
        assert_eq!(bb("0 0"), None);
    }

    #[test]
    fn plots_have_ids_and_bounds() {
        let p = plots();
        let ids: Vec<&str> = p.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["ae2:channel_assignment_test", "ae2:controller_inside_scs", "ae2:crafting_cpu_inside_scs", "ae2:inscriber", "ae2:simple_qnb_link"]);
        let qnb = p.iter().find(|p| p.id == "ae2:simple_qnb_link").unwrap();
        assert_eq!(qnb.bounds(), [-1, 0, 0, 5, 2, 0]);
        let ins = p.iter().find(|p| p.id == "ae2:inscriber").unwrap();
        assert_eq!(ins.bounds(), [-1, 1, 2, 11, 4, 3]);
        let scs = p.iter().find(|p| p.id == "ae2:controller_inside_scs").unwrap();
        assert!(scs.actions.contains(&Action::State([-2, 0, 0, -2, 0, 0], "minecraft:lever[face=wall,facing=west]".to_owned())));
    }

    #[test]
    fn packing_places_without_overlap() {
        let sizes = [(10, 5), (4, 8), (6, 6), (3, 3)];
        let (w, h, placed) = pack(&sizes);
        let mut order: Vec<usize> = (0..4).collect();
        order.sort_by(|a, b| sizes[*b].1.cmp(&sizes[*a].1));
        let rects: Vec<(i32, i32, i32, i32)> = order.iter().zip(&placed).map(|(i, (x, y))| (*x, *y, sizes[*i].0, sizes[*i].1)).collect();
        for (i, a) in rects.iter().enumerate() {
            assert!(a.0 + a.2 <= w && a.1 + a.3 <= h);
            for b in &rects[i + 1..] {
                let apart = a.0 + a.2 <= b.0 || b.0 + b.2 <= a.0 || a.1 + a.3 <= b.1 || b.1 + b.3 <= a.1;
                assert!(apart, "{a:?} {b:?}");
            }
        }
        // The tallest first, at the corner.
        assert_eq!(placed[0], (0, 0));
    }

    #[test]
    fn stopwatch_as_guava() {
        assert_eq!(stopwatch(std::time::Duration::from_micros(38_214)), "38.21 ms");
        assert_eq!(stopwatch(std::time::Duration::from_millis(1234)), "1.234 s");
        assert_eq!(stopwatch(std::time::Duration::from_millis(123_400)), "2.057 min");
    }

    #[test]
    fn sign_lines_of_twelve() {
        assert_eq!(sign_lines("ae2:crafting_cpu_inside_scs"), ["crafting_cpu", "_inside_scs"]);
        assert_eq!(section_index(-64, -64), 0);
        assert_eq!(section_index(70, -64), 8);
    }

    #[test]
    fn generator_bounds() {
        let g = Generator::new([0, 60, 0], vec![simple_qnb_link()]);
        assert!(g.within_bounds([0, 60, 0]));
        assert!(!g.within_bounds([100, 60, 0]));
    }
}
