//! AE2's API for other Sunrise mods, in Rust. A mod names `ae2` under `[dependencies]` in its `sunrise-mod.toml`
//! (`ae2 = { version = "^15.4.13", optional = true }`) and calls these from its hooks inside
//! `mod_api::if_installed!(host, ae2, { ... })`; the launcher links the two crates, so the calls reach this crate's
//! statics.
//!
//! A machine's time for a crafting job's time left (the CPU status screen and the terminal's Crafting Status tab show
//! `(~hh:mm:ss)`): AE2 knows its own machines and vanilla's cooking blocks; any other machine it only learns by watching
//! its results come back. A mod that says how long its machine takes gets a right time from the first craft, its speed
//! upgrades and recipe times included:
//!
//! ```rust,ignore
//! fn machine_time(host: &dyn mod_api::Host, level: mod_api::LevelRef, pos: [i32; 3], block: &str, inputs: &[(&str, i64)])
//!     -> Option<ae2::api::MachineTime> {
//!     if block != "mymod:press" { return None; }
//!     Some(ae2::api::MachineTime { ticks: 100.0, latency: 100.0, done: None })
//! }
//! mod_api::if_installed!(host, ae2, {
//!     ae2::api::register_machine(machine_time);
//! });
//! ```
//!
//! (The Horizon port's `register_machine` / `MachineTime`, me.rs.)
//!
//! Prefer the Machine Work library's shared capability (`machine_work::MACHINE_WORK`, an optional dependency): the ETA asks
//! the machine a provider pushes into for it first, and Jade or a recipe viewer can read the same answer. This API stays
//! as the fallback for mods without the library (`eta.rs` has the order).
//!
//! A block of another mod that joins AE2's networks as one grid node (Ender IO's ME conduit: each conduit bundle is
//! one IGridNode with CABLE or DENSE_CABLE flags, made with `GridHelper.createManagedNode`). The mod names
//! `ae2 = { version = "^15.4.15", optional = true }` and its block entity reports its node every server tick; AE2
//! takes it into the grid at its next rebuild (a new or changed node makes one at once) and lets it go 40 ticks after
//! its last report, or at once when it is removed. It joins AE2's blocks beside it where its side bit is set and the
//! AE2 block takes a cable on the facing side (`accepts_cable`), whatever the cable's colour, and another reported
//! node where both facing bits are set:
//!
//! ```rust,ignore
//! fn conduit_tick(host: &mut dyn mod_api::ServerHost, pos: [i32; 3], dense: bool, sides: u8) {
//!     mod_api::if_installed!(host, ae2, {
//!         ae2::api::report_external_node(host, pos, ae2::api::ExternalNode::cable(dense, sides));
//!     });
//! }
//! fn conduit_removed(host: &mut dyn mod_api::ServerHost, pos: [i32; 3]) {
//!     mod_api::if_installed!(host, ae2, {
//!         ae2::api::remove_external_node(host, pos);
//!     });
//! }
//! ```
//!
//! `accepts_cable` says whether to draw the conduit's arm toward an AE2 block, and `channels_in_use` gives the
//! channels its connections carry (as a smart cable shows them).

use mod_api::{Host, LevelRef, ServerHost};
use std::sync::Mutex;

/// A grid node another mod's block is (Ender IO's conduit bundle): a cable as AE2's own, transparent (it joins
/// every colour).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExternalNode {
    /// false: a CABLE node (8 channels); true: DENSE_CABLE (32).
    pub dense: bool,
    /// The sides it may connect on: bit i for side i, in Direction's 3D order down, up, north, south, west, east.
    pub sides: u8,
    /// AE per tick it draws (IManagedGridNode.setIdlePowerUsage).
    pub idle_power: f64,
    /// The player who placed it (IManagedGridNode.setOwningPlayer); kept for later, AE2 doesn't use it yet.
    pub owner: Option<u128>,
}

impl ExternalNode {
    /// A cable node on `sides` that draws nothing and has no owner.
    pub fn cable(dense: bool, sides: u8) -> Self {
        Self { dense, sides, idle_power: 0.0, owner: None }
    }
}

/// The node at `pos` in the host's level (`host.dimension()`) is there this tick. Call it every server tick from the
/// block's tick; a new node or a change joins at the next rebuild (the next tick), and a node not reported for 40
/// ticks leaves.
pub fn report_external_node(host: &mut dyn ServerHost, pos: [i32; 3], node: ExternalNode) {
    crate::net::report_external(host.dimension(), pos, node);
}

/// The node at `pos` in the host's level is gone (its block broken or unloaded): it leaves the grid at once.
pub fn remove_external_node(host: &mut dyn ServerHost, pos: [i32; 3]) {
    crate::net::remove_external(host.dimension(), pos);
}

/// Whether the AE2 block (or cable bus cell) at `pos` in `level` takes a cable on its side `side` (0..6, Direction
/// order: the side facing the other mod's block): a cable's side with no part or facade, a part's outer node (toggle
/// bus, quartz fiber, ME P2P tunnel), a block's open side (not a drive's front, a part's back only). False for
/// anything that isn't AE2's.
pub fn accepts_cable(host: &dyn Host, level: LevelRef, pos: [i32; 3], side: usize) -> bool {
    crate::net::accepts_cable(host, level, pos, side)
}

/// The channels the node at `pos` in the host's level carries, as of the last rebuild: the most over its connections
/// (as a smart cable shows them, CablePart.getChannelsOnSide). None when it isn't on a grid.
pub fn channels_in_use(host: &dyn Host, pos: [i32; 3]) -> Option<u32> {
    crate::net::channels_at(host.dimension(), pos)
}

/// What a machine takes for one craft of a processing pattern (one push of its inputs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MachineTime {
    /// Ticks a craft takes on average, as the machine works now: its throughput (a machine working four crafts at once
    /// in 200 ticks says 50).
    pub ticks: f64,
    /// Ticks from a craft going in to the last of its results coming out (200 in that example). At least `ticks`.
    pub latency: f64,
    /// Ticks the work under way has had so far; None while it is idle.
    pub done: Option<f64>,
}

/// A mod's answer for the block at `pos` in `level`: given the block's id and the pattern's inputs (item or fluid id,
/// and the amount one craft takes; fluids in mB), how long its machine takes. None: not its machine, or it can't work
/// on those inputs. Called on the server thread, at most once a second for each CPU whose screen someone has open.
pub type MachineProvider = fn(&dyn Host, LevelRef, [i32; 3], &str, &[(&str, i64)]) -> Option<MachineTime>;

static PROVIDERS: Mutex<Vec<MachineProvider>> = Mutex::new(Vec::new());

/// Lets a mod tell AE2 how long its machine takes per craft. Calling again with the same function does nothing, so it
/// may be called from a hook that runs more than once (`server_starting`).
pub fn register_machine(f: MachineProvider) {
    let mut v = PROVIDERS.lock().unwrap_or_else(|e| e.into_inner());
    if !v.iter().any(|g| *g as usize == f as usize) {
        v.push(f);
    }
}

/// What a registered mod says of the machine at `pos`: the first answer with a time above 0, its latency at least its
/// time and its progress within its latency.
pub(crate) fn machine_time(host: &dyn Host, level: LevelRef, pos: [i32; 3], block: &str, inputs: &[(&str, i64)]) -> Option<MachineTime> {
    let providers = PROVIDERS.lock().unwrap_or_else(|e| e.into_inner()).clone();
    providers.iter().find_map(|p| p(host, level, pos, block, inputs)).and_then(sane)
}

/// A mod's answer as AE2 uses it: none without a finite time above 0; the latency at least the time; the progress
/// within 0 and the latency.
pub(crate) fn sane(m: MachineTime) -> Option<MachineTime> {
    if !(m.ticks.is_finite() && m.ticks > 0.0) {
        return None;
    }
    let latency = if m.latency.is_finite() { m.latency.max(m.ticks) } else { m.ticks };
    let done = m.done.filter(|d| d.is_finite()).map(|d| d.clamp(0.0, latency));
    Some(MachineTime { ticks: m.ticks, latency, done })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_are_made_sane() {
        assert_eq!(sane(MachineTime { ticks: 0.0, latency: 10.0, done: None }), None);
        assert_eq!(sane(MachineTime { ticks: f64::NAN, latency: 10.0, done: None }), None);
        assert_eq!(sane(MachineTime { ticks: 50.0, latency: 20.0, done: Some(300.0) }), Some(MachineTime { ticks: 50.0, latency: 50.0, done: Some(50.0) }));
        assert_eq!(sane(MachineTime { ticks: 50.0, latency: 200.0, done: Some(-3.0) }), Some(MachineTime { ticks: 50.0, latency: 200.0, done: Some(0.0) }));
    }

    #[test]
    fn registering_twice_keeps_one() {
        fn a(_: &dyn Host, _: LevelRef, _: [i32; 3], _: &str, _: &[(&str, i64)]) -> Option<MachineTime> {
            None
        }
        register_machine(a);
        register_machine(a);
        let n = PROVIDERS.lock().unwrap().iter().filter(|g| **g as usize == a as *const () as usize).count();
        assert_eq!(n, 1);
    }
}

// ---- The addon seams (docs/addon-api.md)
//
// What follows is frozen by the seams spec (s0-seams-spec). The seam lanes fill in the six submodules and never
// edit this file: s0-seam-storage owns `storage`, `crafting` and `device`; s0-seam-keys owns `keys`; s0-seam-hosts
// owns `hosts` and `menu`. Everything above this line is Joeypc6's API and stays as it is.

/// Network storage and energy at a grid node: IStorageService, MEStorage, StorageHelper, IEnergyService.
pub mod storage;
/// Crafting requests: ICraftingService, ICraftingRequester, ICraftingLink.
pub mod crafting;
/// A full grid device node another mod's block is: GridHelper.createManagedNode, IManagedGridNode, GridFlags.
pub mod device;
/// The open key-type registry: AEKeyType, AEKeyTypes.register, the capability strategies, AEKeyRendering.
pub mod keys;
/// Host registration: pattern provider and interface variants, bus parts, cell handlers, crafting CPU blocks,
/// processing-pattern extensions.
pub mod hosts;
/// Menu and screen helpers: AE-style slots, amounts, keys and widgets, and opening AE2's own screens.
pub mod menu;
/// World fluid models (RegisterFluidModelsEvent).
pub mod fluids;
/// Read-only views of AE2's inscriber and charger rules (API 1.4).
pub mod machines;
/// Global player, living-entity and client hooks AE2 forwards (NeoForge's events of the same names).
pub mod player;
/// Grid-linked items and the linked grid: IGridLinkableHandler, IGridLinkedItem.getLinkedGrid.
pub mod wireless;

pub use crate::core::{Actionable, AeKey, AmountFormat, FuzzyMode, GenericStack, KeyType};

/// A block position in a level: x, y, z.
pub type Pos = [i32; 3];

/// The addon API's version: major, minor. A minor bump only adds; a major bump may change or remove. An addon
/// checks it with `api_version()` when it needs something added in a later minor.
pub const API_VERSION: (u16, u16) = (1, 7);

/// `API_VERSION`, as a function an optional dependency can call through `mod_api::if_installed!`.
pub fn api_version() -> (u16, u16) {
    API_VERSION
}

/// Why a seam call was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ApiError {
    /// No grid node at the position (or the grid has no controller and no path, AE2's "not on a grid").
    NotOnGrid,
    /// The grid is there but offline (no power, or the controller is in conflict).
    Offline,
    /// Nothing on the grid can make the key (ICraftingService.isCraftable is false).
    NotCraftable,
    /// No crafting CPU is free and big enough.
    NoCpu,
    /// The plan is missing ingredients (CraftingPlan.simulation).
    MissingIngredients,
    /// The grid already crafts the key as a job's final output (one request a key a grid, as AE2's machines).
    AlreadyCrafting,
    /// The grid is still working the request out (AE2's crafting calculation future not done): ask again later.
    Calculating,
    /// An id, block or item was registered already, by another call with different values.
    AlreadyRegistered(String),
    /// Registration came too late (after the registry was sealed at the first world load) or with bad values.
    Invalid(String),
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotOnGrid => write!(f, "not on a grid"),
            Self::Offline => write!(f, "network offline"),
            Self::NotCraftable => write!(f, "not craftable"),
            Self::NoCpu => write!(f, "no CPU is free and big enough"),
            Self::MissingIngredients => write!(f, "missing ingredients"),
            Self::AlreadyCrafting => write!(f, "already crafting"),
            Self::Calculating => write!(f, "crafting calculation in progress"),
            Self::AlreadyRegistered(what) => write!(f, "already registered: {what}"),
            Self::Invalid(why) => write!(f, "invalid: {why}"),
        }
    }
}

impl std::error::Error for ApiError {}
