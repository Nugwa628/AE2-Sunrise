//! Crafting requests (lane s0-seam-storage; docs/addon-api.md, seam 2).
//!
//! A mod asks the grid of a node to craft, and follows the job by its link: what ME Requester needs. The job is
//! worked out and started as a machine's (AE2's Crafting Card on an export bus or interface: CRAFT_LESS, a CPU chosen
//! for automation); its final output goes into the network, where the requester takes it from. The first call begins
//! the calculation and answers `Calculating`. Later calls with the same position and key answer it once it is planned
//! and started, as AE2's `MultiCraftingTracker` polls its future.
//!
//! A link is a job id. AE2 forgets a finished job's end at a restart: `status` then answers `Unknown`, which a
//! requester treats as "no job runs for this link" (ICraftingLink read back with no CPU is cancelled, as in Java).
//!
//! Mirrors: `appeng.api.networking.crafting.ICraftingService` (isCraftable, getCraftables, isRequesting,
//! isRequestingAny, beginCraftingCalculation with CalculationStrategy.CRAFT_LESS, submitJob),
//! `appeng.api.networking.crafting.ICraftingRequester` (getRequestedJobs, jobStateChange),
//! `appeng.api.networking.crafting.ICraftingLink` (isCanceled, isDone, cancel, getCraftingID).

use super::{AeKey, ApiError, Pos};
use crate::util::{java, nbt_i64, set_nbt_i64};
use mod_api::{Compound, Host, ItemStack, LevelRef, ServerHost, Tag};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

#[derive(Default)]
struct CraftingState {
    active: HashMap<u128, Requester>,
    ended: HashMap<u128, bool>,
    pending_ended: HashMap<Requester, Vec<(CraftingLink, JobState)>>,
}

static STATE: LazyLock<Mutex<CraftingState>> = LazyLock::new(Mutex::default);

fn with_state<R>(f: impl FnOnce(&mut CraftingState) -> R) -> R {
    let mut g = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut g)
}

fn map_request_error(msg: &str) -> ApiError {
    if msg == "Network offline" {
        ApiError::Offline
    } else if msg == "not craftable" {
        ApiError::NotCraftable
    } else if msg == "already crafting" {
        ApiError::AlreadyCrafting
    } else if msg.starts_with("No CPU") || msg == "CPU gone" {
        ApiError::NoCpu
    } else if msg == "Missing ingredients" {
        ApiError::MissingIngredients
    } else {
        ApiError::Invalid(msg.to_owned())
    }
}

fn record_request(craft_id: u128, requester: Requester) -> CraftingLink {
    let link = CraftingLink::from_id(craft_id);
    with_state(|s| {
        s.active.insert(craft_id, requester);
        s.ended.remove(&craft_id);
    });
    link
}

/// A crafting job a mod asked for (ICraftingLink): its job id. Save it with `id` and make it again with `from_id`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CraftingLink(u128);

impl CraftingLink {
    /// ICraftingLink.getCraftingID.
    pub fn id(self) -> u128 {
        self.0
    }

    /// A link saved with `id`.
    pub fn from_id(id: u128) -> Self {
        Self(id)
    }
}

/// Who asked (ICraftingRequester's host): the requester's block, so `links_of` and `take_ended` answer per block.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Requester {
    pub dimension: &'static str,
    pub pos: Pos,
}

/// Where a job stands (ICraftingLink.isDone / isCanceled, and the CPU's progress while it runs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum JobState {
    /// On a CPU: how much of the final output is still to come, of how much.
    Running { remaining: i64, total: i64 },
    /// Finished: the final output went into the network.
    Done,
    /// Cancelled (by a player, `cancel`, or its CPU broken); what the CPU held went back into the network.
    Cancelled,
    /// No job with this id is known now (it ended before a restart, or never ran).
    Unknown,
}

/// ICraftingService.isCraftable on the grid of `pos`: a pattern or an emitter set to "emit to craft" makes `key`.
pub fn is_craftable(host: &dyn Host, pos: Pos, key: &AeKey) -> bool {
    crate::autocraft::craftables(host.dimension(), pos).0.iter().any(|k| k == key)
}

/// ICraftingService.getCraftables: every key the grid of `pos` can make.
pub fn craftables(host: &dyn Host, pos: Pos) -> Vec<AeKey> {
    crate::autocraft::craftables(host.dimension(), pos).0
}

/// ICraftingService.isRequesting (`Some(key)`: a CPU of the grid waits for it) / isRequestingAny (`None`: any CPU of
/// the grid has a job).
pub fn is_requesting(host: &dyn Host, pos: Pos, key: Option<&AeKey>) -> bool {
    crate::autocraft::grid_waiting(host.dimension(), pos, key)
}

/// Asks the grid of `pos` to craft up to `amount` of `key` (CRAFT_LESS: as much as it can make now) for `requester`:
/// the job's link and how much it will make. Refused with why (`NotOnGrid`, `Offline`, `NotCraftable`,
/// `AlreadyCrafting`, `NoCpu`, `MissingIngredients`), or `Calculating` while the grid works the plan out: ask again
/// with the same position and key.
pub fn request(host: &mut dyn ServerHost, pos: Pos, key: &AeKey, amount: i64, requester: Requester) -> Result<(CraftingLink, i64), ApiError> {
    let (grid, online, _) = crate::net::device_state(host.dimension(), pos);
    if grid.is_none() {
        return Err(ApiError::NotOnGrid);
    }
    if !online {
        return Err(ApiError::Offline);
    }
    if amount <= 0 {
        return Err(ApiError::Invalid("amount must be positive".into()));
    }
    match crate::autocraft::request_for_machine(host, pos, key, amount).map_err(|e| map_request_error(&e))? {
        crate::autocraft::MachinePlan::Started { id, amount } => Ok((record_request(id, requester), amount)),
        crate::autocraft::MachinePlan::Calculating => Err(ApiError::Calculating),
    }
}

/// Where the job of `link` stands.
pub fn status(link: CraftingLink) -> JobState {
    if let Some((remaining, total)) = crate::autocraft::job_progress(link.id()) {
        return JobState::Running { remaining, total };
    }
    with_state(|s| match s.ended.get(&link.id()) {
        Some(true) => JobState::Done,
        Some(false) => JobState::Cancelled,
        None => JobState::Unknown,
    })
}

/// ICraftingLink.cancel: cancels the job (its CPU's items go back into the network). False when it isn't running.
pub fn cancel(host: &mut dyn ServerHost, link: CraftingLink) -> bool {
    crate::autocraft::cancel_job(host, link.id())
}

/// ICraftingRequester.getRequestedJobs: the links `requester` asked for that haven't ended (this session).
pub fn links_of(requester: Requester) -> Vec<CraftingLink> {
    with_state(|s| {
        let mut links: Vec<CraftingLink> = s
            .active
            .iter()
            .filter_map(|(&id, &req)| (req == requester).then_some(CraftingLink::from_id(id)))
            .collect();
        links.sort();
        links
    })
}

/// ICraftingRequester.jobStateChange, polled: the links of `requester` that ended since the last call, with how
/// (`Done` or `Cancelled`). Each end is answered once.
pub fn take_ended(requester: Requester) -> Vec<(CraftingLink, JobState)> {
    with_state(|s| s.pending_ended.remove(&requester).unwrap_or_default())
}

// ---- Reading and encoding patterns (API 1.6; docs/addon-api.md §14)

/// Which of AE2's four pattern kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PatternMode {
    Crafting,
    Processing,
    Smithing,
    Stonecutting,
}

/// An encoded pattern's editable form (PatternEncodingLogic's cells): each cell a key and amount.
#[derive(Clone, Debug, PartialEq)]
pub struct PatternCells {
    pub mode: PatternMode,
    /// Processing: 81 sparse cells. Crafting: the 9 grid cells. Smithing: template, base, addition. Stonecutting: 1.
    pub inputs: Vec<Option<(AeKey, i64)>>,
    /// Processing: 27 sparse cells, the primary output first. Empty in the other modes (the recipe says).
    pub outputs: Vec<Option<(AeKey, i64)>>,
    pub substitute: bool,
    pub fluid_substitute: bool,
    /// Stonecutting: the picked recipe id.
    pub stonecut_recipe: Option<String>,
}

impl PatternMode {
    /// The encoder's saved mode number, and how many input and output cells it has.
    fn layout(self) -> (i64, usize, usize) {
        match self {
            Self::Crafting => (0, 9, 0),
            Self::Processing => (1, crate::encoder::INPUTS, crate::encoder::OUTPUTS),
            Self::Smithing => (2, 3, 0),
            Self::Stonecutting => (3, 1, 0),
        }
    }
}

/// PatternDetailsHelper.decodePattern, as cells; None for anything but AE2's four encoded patterns.
pub fn pattern_cells(host: &dyn Host, stack: &ItemStack) -> Option<PatternCells> {
    let _ = crate::cells::ids(host);
    if !super::hosts::BUILTIN_PATTERNS.contains(&crate::cells::sid(stack)) {
        return None;
    }
    let mut fields = crate::util::Fields::default();
    crate::encoder::load(stack, &mut fields);
    cells_from(&fields.nbt)
}

/// One input slot of a decoded pattern (IPatternDetails.IInput).
#[derive(Clone, Debug, PartialEq)]
pub struct PatternInputView {
    /// What may go in, the encoded key first, each with the amount one craft takes (`getPossibleInputs`).
    pub possible: Vec<(AeKey, i64)>,
    /// How many times that amount one craft takes (`getMultiplier`).
    pub multiplier: i64,
    /// What the slot leaves behind: (input, what remains) pairs (`getRemainingKey`), a milk bucket's bucket.
    pub remainders: Vec<(AeKey, AeKey)>,
    /// Whether the other possible keys may stand in for the first (a crafting pattern with substitutions on).
    pub substitute: bool,
}

/// A decoded pattern item (IPatternDetails).
#[derive(Clone, Debug, PartialEq)]
pub struct PatternView {
    /// The encoded pattern item (`getDefinition`).
    pub definition: AeKey,
    /// Whether it is an AE2 crafting table pattern (`ae2:crafting_pattern`).
    pub crafting: bool,
    pub inputs: Vec<PatternInputView>,
    /// What one craft makes, the primary output first.
    pub outputs: Vec<(AeKey, i64)>,
}

/// PatternDetailsHelper.decodePattern of AE2's four patterns or a registered extension's; None for any other item or a
/// pattern with no inputs or outputs.
pub fn decode_pattern(host: &dyn Host, stack: &ItemStack) -> Option<PatternView> {
    let _ = crate::cells::ids(host);
    let pattern = crate::autocraft::decode(host, stack)?;
    Some(view_of(&pattern, crate::cells::sid(stack) == "ae2:crafting_pattern"))
}

fn view_of(pattern: &crate::crafting::Pattern, crafting: bool) -> PatternView {
    PatternView {
        definition: pattern.definition.clone(),
        crafting,
        inputs: pattern
            .inputs
            .iter()
            .map(|i| PatternInputView {
                possible: i.possible.iter().map(|p| (p.what.clone(), p.amount)).collect(),
                multiplier: i.multiplier,
                remainders: i.remainders.clone(),
                substitute: i.substitute,
            })
            .collect(),
        outputs: pattern.outputs.iter().map(|o| (o.what.clone(), o.amount)).collect(),
    }
}

/// PatternDetailsHelper.encode*Pattern; None when the cells make no pattern or don't fit the mode.
pub fn encode_pattern(host: &dyn Host, level: LevelRef, cells: &PatternCells) -> Option<ItemStack> {
    let _ = crate::cells::ids(host);
    crate::encoder::make_pattern(host, level, &encoder_nbt(cells)?)
}

/// The cells as the encoding terminal saves them.
fn encoder_nbt(cells: &PatternCells) -> Option<Compound> {
    let (mode, inputs, outputs) = cells.mode.layout();
    let mut saved = vec![None; crate::autocraft::ENC_CELLS];
    let processing = cells.mode == PatternMode::Processing;
    for (list, room, output) in [(&cells.inputs, inputs, false), (&cells.outputs, outputs, true)] {
        for (i, cell) in list.iter().enumerate() {
            let Some((key, amount)) = cell else { continue };
            if i >= room || *amount < 1 {
                return None;
            }
            let at = match (processing, output) {
                (true, false) => crate::encoder::input_cell(i),
                (true, true) => crate::encoder::output_cell(i),
                _ => i,
            };
            saved[at] = Some((key.clone(), *amount));
        }
    }
    let mut nbt = Compound::new();
    set_nbt_i64(&mut nbt, "mode", mode);
    set_nbt_i64(&mut nbt, "subs", i64::from(cells.substitute));
    set_nbt_i64(&mut nbt, "nofsubs", i64::from(!cells.fluid_substitute));
    if let Some(recipe) = &cells.stonecut_recipe {
        nbt.insert(java("stonecut"), Tag::String(java(recipe)));
    }
    crate::parts::set_ghosts(&mut nbt, &saved);
    Some(nbt)
}

/// The encoding terminal's saved state as cells; None before a pattern was loaded into it.
fn cells_from(nbt: &Compound) -> Option<PatternCells> {
    if !nbt.contains_key(&java("mode")) {
        return None;
    }
    let mode = match nbt_i64(nbt, "mode") {
        0 => PatternMode::Crafting,
        1 => PatternMode::Processing,
        2 => PatternMode::Smithing,
        _ => PatternMode::Stonecutting,
    };
    let saved = crate::encoder::cells_of(nbt);
    let (inputs, outputs) = if mode == PatternMode::Processing {
        (crate::encoder::inputs_of(&saved), crate::encoder::outputs_of(&saved))
    } else {
        (saved[..mode.layout().1].to_vec(), Vec::new())
    };
    let stonecut_recipe = match nbt.get(&java("stonecut")) {
        Some(Tag::String(s)) => Some(s.to_string_lossy()),
        _ => None,
    };
    Some(PatternCells { mode, inputs, outputs, substitute: nbt_i64(nbt, "subs") != 0, fluid_substitute: nbt_i64(nbt, "nofsubs") == 0, stonecut_recipe })
}

/// Hook (s0-seam-hooks calls it from `autocraft::run_cpus`, beside `craft_cards::job_ended`): a job ended, done or
/// cancelled. With no request made through this module it does nothing.
#[allow(dead_code)] // Called once s0-seam-hooks lands.
pub(crate) fn job_ended(craft_id: u128, done: bool) {
    with_state(|s| {
        let Some(requester) = s.active.remove(&craft_id) else {
            return;
        };
        s.ended.insert(craft_id, done);
        let state = if done { JobState::Done } else { JobState::Cancelled };
        s.pending_ended.entry(requester).or_default().push((CraftingLink::from_id(craft_id), state));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn request_signature_frozen() {
        let _: fn(&mut dyn ServerHost, Pos, &AeKey, i64, Requester) -> Result<(CraftingLink, i64), ApiError> = request;
    }

    fn cells(mode: PatternMode, inputs: usize, outputs: usize, set_in: &[(usize, &str, i64)], set_out: &[(usize, &str, i64)]) -> PatternCells {
        let fill = |n: usize, set: &[(usize, &str, i64)]| {
            let mut v = vec![None; n];
            for (i, id, amount) in set {
                v[*i] = Some((AeKey::item(id, "", 0, 0), *amount));
            }
            v
        };
        PatternCells { mode, inputs: fill(inputs, set_in), outputs: fill(outputs, set_out), substitute: false, fluid_substitute: true, stonecut_recipe: None }
    }

    #[test]
    fn processing_cells_round_trip_with_sparse_slots() {
        let pattern = cells(PatternMode::Processing, 81, 27, &[(0, "minecraft:iron_ingot", 2), (40, "minecraft:coal", 1), (80, "minecraft:stick", 7)], &[(0, "minecraft:gold_ingot", 1), (26, "minecraft:flint", 3)]);
        let nbt = encoder_nbt(&pattern).unwrap();
        assert_eq!(cells_from(&nbt), Some(pattern));
    }

    #[test]
    fn recipe_modes_round_trip_their_flags() {
        let mut crafting = cells(PatternMode::Crafting, 9, 0, &[(1, "minecraft:oak_planks", 1), (4, "minecraft:oak_planks", 1)], &[]);
        crafting.substitute = true;
        crafting.fluid_substitute = false;
        let smithing = cells(PatternMode::Smithing, 3, 0, &[(2, "minecraft:netherite_ingot", 1)], &[]);
        let mut stonecutting = cells(PatternMode::Stonecutting, 1, 0, &[(0, "minecraft:cobblestone", 1)], &[]);
        stonecutting.stonecut_recipe = Some("minecraft:cobblestone_slab_from_cobblestone_stonecutting".to_owned());
        for pattern in [crafting, smithing, stonecutting] {
            assert_eq!(cells_from(&encoder_nbt(&pattern).unwrap()), Some(pattern));
        }
    }

    #[test]
    fn cells_a_mode_does_not_have_are_refused() {
        assert!(encoder_nbt(&cells(PatternMode::Crafting, 10, 0, &[(9, "minecraft:stick", 1)], &[])).is_none());
        assert!(encoder_nbt(&cells(PatternMode::Crafting, 9, 1, &[], &[(0, "minecraft:stick", 1)])).is_none());
        assert!(encoder_nbt(&cells(PatternMode::Processing, 81, 27, &[(0, "minecraft:stick", 0)], &[])).is_none());
        assert_eq!(cells_from(&Compound::new()), None);
    }

    #[test]
    fn a_decoded_pattern_keeps_substitutions_and_remainders() {
        let cake = AeKey::item("minecraft:cake", "", 0, 0);
        let milk = AeKey::item("minecraft:milk_bucket", "", 0, 0);
        let bucket = AeKey::item("minecraft:bucket", "", 0, 0);
        let planks = AeKey::item("minecraft:oak_planks", "", 0, 0);
        let birch = AeKey::item("minecraft:birch_planks", "", 0, 0);
        let mut milk_input = crate::crafting::PatternInput::of(milk.clone(), 1);
        milk_input.remainders.push((milk.clone(), bucket.clone()));
        let mut planks_input = crate::crafting::PatternInput::of(planks.clone(), 1);
        planks_input.possible.push(crate::core::GenericStack { what: birch.clone(), amount: 1 });
        planks_input.substitute = true;
        let pattern = crate::crafting::Pattern {
            definition: AeKey::item("ae2:crafting_pattern", "", 0, 0),
            inputs: vec![milk_input, planks_input],
            outputs: vec![crate::core::GenericStack { what: cake.clone(), amount: 1 }],
        };
        let view = view_of(&pattern, true);
        assert!(view.crafting);
        assert_eq!(view.outputs, vec![(cake, 1)]);
        assert_eq!(view.inputs[0].remainders, vec![(milk.clone(), bucket)]);
        assert_eq!(view.inputs[0].possible, vec![(milk, 1)]);
        assert!(!view.inputs[0].substitute && view.inputs[0].multiplier == 1);
        assert_eq!(view.inputs[1].possible, vec![(planks, 1), (birch, 1)]);
        assert!(view.inputs[1].substitute);
    }

    #[test]
    fn calculating_has_its_text() {
        assert_eq!(ApiError::Calculating.to_string(), "crafting calculation in progress");
    }

    #[test]
    fn empty_job_ended_is_noop() {
        let unknown_id = 0xDEAD_BEEF_CAFE_0001u128;
        job_ended(unknown_id, true);
        assert_eq!(status(CraftingLink::from_id(unknown_id)), JobState::Unknown);
    }

    #[test]
    fn lifecycle_links_status_and_take_ended() {
        let req = Requester { dimension: "minecraft:overworld", pos: [100, 64, 200] };
        let id_done = 0x1111_0000_0000_0001u128;
        let id_cancel = 0x1111_0000_0000_0002u128;

        let link_done = record_request(id_done, req);
        let link_cancel = record_request(id_cancel, req);
        assert_eq!(links_of(req), vec![link_done, link_cancel]);
        assert!(take_ended(req).is_empty());

        job_ended(id_done, true);
        assert_eq!(links_of(req), vec![link_cancel]);
        assert_eq!(status(link_done), JobState::Done);
        assert_eq!(take_ended(req), vec![(link_done, JobState::Done)]);
        assert!(take_ended(req).is_empty());

        job_ended(id_cancel, false);
        assert!(links_of(req).is_empty());
        assert_eq!(status(link_cancel), JobState::Cancelled);
        assert_eq!(take_ended(req), vec![(link_cancel, JobState::Cancelled)]);
        assert!(take_ended(req).is_empty());
    }

    #[test]
    fn error_mapping_covers_machine_errors() {
        assert_eq!(map_request_error("Network offline"), ApiError::Offline);
        assert_eq!(map_request_error("not craftable"), ApiError::NotCraftable);
        assert_eq!(map_request_error("already crafting"), ApiError::AlreadyCrafting);
        assert_eq!(map_request_error("No CPU is free"), ApiError::NoCpu);
        assert_eq!(map_request_error("No CPU is free and big enough"), ApiError::NoCpu);
        assert_eq!(map_request_error("CPU gone"), ApiError::NoCpu);
        assert_eq!(map_request_error("Missing ingredients"), ApiError::MissingIngredients);
        assert_eq!(map_request_error("other"), ApiError::Invalid("other".into()));
    }
}
