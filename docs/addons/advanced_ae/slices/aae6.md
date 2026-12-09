# AdvancedAE — Slice 6 Spec (`aae6`)

This spec covers Slice 6 of the port of pedroksl's **AdvancedAE** (`forge/1.20.1` @ `3137d63403`, version
`1.3.6-1.20.1`, AE2 15.4.9, LGPL-3.0). Slice 6 adds the **Quantum Crafter** block, the **Quantum Crafter Terminal**,
the three advanced buses (**ME Stock Export Bus**, **ME Import Export Bus**, **ME Advanced IO Bus**), the **ME
Throughput Monitor** and its **Configurator**, and four polish items: the `quantum_processor_print_eae` cutter recipe,
upgrade card tooltips, the Advanced Pattern Encoder hotkey and a **GeckoLib-free worn model for the Quantum Armor**.

Plan node `aae6-spec`. Base: `main` @ `9493ce4` (slices 1–5 merged, API 1.6). The catalogue is `../PARITY.md`; the
hard rules of `aae1.md` §1 still apply (path boundary, ownership, no fallbacks, licence, own saved data). Nothing
from AE2AddonLib (GPL-3.0) is copied: every screen, texture and model named here is AdvancedAE's own (LGPL-3.0) or
AE2's.

Evidence key: **[V]** read in upstream source at `3137d63403`, in this repo, or in the pinned SDK at the path given;
**[A]** an assumption a lane must confirm (with how). Upstream Java paths are under
`src/main/java/net/pedroksl/advanced_ae/`; generated data under `src/generated/resources/`. SDK paths are under
`.sunrise/sdk/api/crates/sunrise-mod-vocab/` (Sunrise Dev `814d486`, `sunrise-mod.toml:20`); `G` is its
`generated/mod_api_generated.rs`.

## 0. Verified upstream facts

### 0.1 Quantum Crafter (`advanced_ae:quantum_crafter`) [V]

`common/blocks/QuantumCrafterBlock.java`, `common/entities/QuantumCrafterEntity.java`, `gui/QuantumCrafterMenu.java`,
`gui/QuantumCrafterConfigPatternMenu.java`.

- **Block:** `AEBaseEntityBlock`, `metalProps()`, orientation `OrientationStrategies.full()` (facing × spin), extra
  state `working` (bool). `neighborChanged` → `updateRedstoneState`. Use opens menu `advanced_ae:quantum_crafter`.
  Blockstate: 48 variants, models `block/quantum_crafter` (`cube_bottom_top`, north+top `quantum_crafter_grid`,
  side `quantum_crafter_side`, bottom `quantum_crafter_bottom`) and `block/quantum_crafter_on` (`…_grid_on`, animated
  via `.mcmeta`); item model parent `block/quantum_crafter_on`. Loot: drops itself, `survives_explosion`. Tag
  `minecraft:mineable/pickaxe`.
- **Grid node:** `REQUIRE_CHANNEL`, idle power **0**, cable type SMART on all six sides; internal AE buffer **8000**
  (`AENetworkPowerBlockEntity`, power sides = all).
- **Inventories:** 9 pattern slots (stack 1, only `ae2:crafting_pattern`), 18 output slots (stack limit **1024**),
  5 upgrade slots: `ae2:speed_card` ×4, `ae2:redstone_card` ×1 (`AdvancedAE.java:95-96`). Exposed to pipes: insert
  patterns only, extract outputs only.
- **Settings:** `me_export` YES/NO (default YES), `quantum_crafter_terminal` YES/NO (default YES; shown in the
  terminal), `REDSTONE_CONTROLLED` (IGNORE default; LOW/HIGH honoured only with a redstone card). Per pattern slot:
  `enabledPatterns[i]` (default **false** — a new pattern does nothing until toggled on), `invalidPatterns[i]` (set
  when the recipe consumes a tool's durability; shown as a red alert), and a `CraftingJob` with
  `keepMinInput[input]` (long, default 0) and `limitMaxOutput` (long, default 0 = no limit).
- **Tick** (`IGridTickable`, 1–20 ticks, sleeps with no patterns): inactive node → `working=false`, idle. With craft
  work (an enabled job with `maximumCraftableAmount > 0` and output room): `speedFactor` = 1/8/16/32/64 for 0–4
  speed cards; power `10 × speedFactor` AE × `PowerMultiplier.CONFIG`, from the internal buffer first, else the grid;
  if paid, each enabled job crafts `min(maximumCraftableAmount, speedFactor)`. Then `pushOutResult`.
- **`maximumCraftableAmount`** (cap `MAX_CRAFT_AMOUNT` 1024): for each input, the first possible key for which a
  simulated grid extract of `requiredInputTotal + (consumed ? keepMin : 0)` succeeds; consumed inputs bound crafts by
  `floor((extracted − keepMin) / (multiplier × amount))`. With `limitMaxOutput > 0`: crafts also bounded by
  `floor((limit − inGrid − inOutputSlots) / outputPerCraft)`; if the grid already holds more than the limit the
  method returns `floor(inGrid / output.amount)` (an upstream quirk, kept: F-7).
- **Not-consumed inputs** (`isInputConsumed`): an input whose remainder has at least the input's count (a bucket
  of milk leaving a bucket is still consumed; a tool with no damage is not), or which reappears unchanged in the
  output with no data change, is extracted once and returned. Tool damage per craft is tracked
  (`keysThatConsumeDurability`).
- **`performCraft`:** extract all inputs (powered), complete crafts = min over consumed inputs; outputs → send list
  (`me_export` YES) or the output slots; recipe remainders that are not inputs → output slots; unused extraction
  returned to the grid, any refusal kept in the persistent `sendList`.
- **`pushOutResult`:** flush `sendList` into the grid; then `me_export` YES → output slots into the grid,
  NO → output slots into adjacent containers on the allowed relative sides (`IDirectionalOutputHost`,
  `OutputDirectionMenu`, the same panel as the Reaction Chamber's).
- **NBT:** `outputSides`, `invalidPatterns`, `enabledPatterns`, `craftingJobs` (`remainingItems`, `listMinInput`,
  `limitMaxOutput`), `upgrades`, config, `sendList`. Memory card: allowed sides + patterns (restored from blank
  patterns in the player's inventory).
- **Menu** `quantum_crafter` (screen `assets/ae2/screens/quantum_crafter.json`, background `guis/quantum_crafter.png`
  176×219): 9 `MACHINE_INPUT` slots at (8,42) horizontal with 9 config buttons above (`cfgButton1..9` at y 24) and
  an enable toggle per slot, 18 `MACHINE_OUTPUT` slots at (8,87), title "Quantum Crafter", "Output" label, toolbar:
  redstone mode, `me_export`, show-on-terminal, output-sides button; upgrade panel. Actions: `configureOutput`,
  `configPattern(i)`, `toggleEnablePattern(i)`.
- **Pattern config submenu** `quantum_crafter_pattern_config` (`QuantumCrafterConfigPatternMenu`): one row per input
  (first possible key, `keepMinInput`) and the output (`limitMaxOutput`); `SetStockAmountPacket(index, amount)` and
  `set_max_crafted(long)`; back returns to the crafter (or terminal).
- **Recipe** `quantumcrafter` (shaped `SAS`/`KUK`/`SAS`): S `advanced_ae:shattered_singularity`, A
  `advanced_ae:quantum_accelerator`, K `ae2:cell_component_64k`, U `advanced_ae:quantum_unit` (all live since
  slices 2/4).

### 0.2 Quantum Crafter Terminal (`advanced_ae:quantum_crafter_terminal`) [V]

`common/parts/QuantumCrafterTerminalPart.java`, `gui/QuantumCrafterTermMenu.java`,
`client/gui/QuantumCrafterTermScreen.java`.

- `AbstractDisplayPart` (requires channel); models `part/quantum_crafter_terminal_{off,on}` over AE2's display base;
  item model `ae2:item/display_base` with `front ae2:part/pattern_access_terminal` and
  `advanced_ae:part/quantum_crafter_terminal_{bright,medium,dark}`. Use opens menu `quantum_crafter_terminal`.
- Setting `show_quantum_crafters` ∈ VISIBLE (default; crafters with show-on-terminal YES), NOT_FULL (visible and with
  an empty pattern slot; pinned once shown while the menu is open), ALL.
- Server: every broadcast walks the grid's active crafters, sends a full update when the set changed, else changed
  slots only; each tracker has a serial id, its 9 slots, enabled and invalid flags, and sort key
  `z << 24 ^ x << 8 ^ y`. Actions per (id, slot): PICKUP_OR_SET_DOWN, SPLIT_OR_PLACE_SINGLE, SHIFT_CLICK (to
  player), MOVE_REGION, CREATIVE_DUPLICATE (only crafting patterns go in), `configPattern` (opens the pattern config
  submenu for that crafter), `toggleEnabledPattern`.
- Screen: Pattern-Access-Terminal style list, resizable rows, one row per crafter (icon + name, 9 slots with
  enabled/invalid overlays, a config button per slot), **search field** matching pattern output names
  (case-insensitive), right-click clears it. Title "Quantum Crafter T.".
- **Recipe** `quantum_crafter_terminal` (shapeless): `ae2:pattern_access_terminal` + `advanced_ae:quantum_processor`.
- The wireless variant needs AE2WTLib (engine-blocked, PARITY row unchanged).

### 0.3 The three buses [V]

`common/parts/{StockExportBusPart,ImportExportBusPart,AdvancedIOBusPart}.java`, menus in `gui/`.

| Bus | Base | Upgrade slots | Cards (`AdvancedAE.java:97-111`) | Ops per run | Config |
|---|---|---:|---|---|---|
| `stock_export_bus_part` | `ExportBusPart` | 6 | speed 4, capacity 5, redstone 1, crafting 1, fuzzy 1 | AE2's | own 63-cell config with amounts (`extraConfig`), 18 open + 9 per capacity card |
| `import_export_bus_part` | `ExportBusPart` | AE2's | same | AE2's | AE2's export config, laid out as 18 + 9 per capacity card (see F-8) |
| `advanced_io_bus_part` | `StockExportBusPart` | 8 | same | AE2's × **8** | the stock bus's, plus `regulate_stock` YES/NO (default YES) |

- **Stock export** (`doBusWork`): for each open config cell (scheduling mode as AE2's) with target amount `n`: move
  `min(ops × unit, n − currentStock)` of the key, where `currentStock` is what the adjacent container holds of it
  (item and fluid readers summed); with a crafting card and nothing moved, request crafting of
  `min(ops × unit, n − currentStock)` limited by what the target would accept (simulated push); craft-only only
  requests. Middle-click on a config cell opens AE2's Set Amount screen.
- **Import export:** AE2's export run, then AE2's import (`StackWorldBehaviors.createImportFacade`) over the same
  config filter with its own full operation budget; the inverter branch is dead upstream (no inverter card is
  registered for it, F-9).
- **Advanced IO:** the stock export run; then, with `regulate_stock` YES, for each config cell whose container stock
  exceeds `n`, import `min(remaining ops × unit, stock − n)` of exactly that key (fuzzy per card); then, if operations
  remain, AE2's filtered import with a **fresh** full budget (upstream quirk, kept: F-9).
- Part models: AE2's export bus base with AdvancedAE's `part/<bus>{,_back,_sides}` textures; status models
  AE2's `export_bus_{off,on,has_channel}`.
- **Recipes** (shaped, misc): `stock_export_bus` row `CEL` (C calculation processor, E export bus, L logic
  processor); `import_export_bus` row `ILE` (I import bus, L logic processor, E export bus); `advanced_io_bus`
  `AQA`/`IQS`/`AQA` (A speed card, Q quantum processor, I import export bus, S stock export bus).

### 0.4 Throughput Monitor and Configurator [V]

`common/parts/ThroughputMonitorPart.java`, `common/logic/ThroughputCache.java`, `AAEItems.java:64-65,106-107`.

- **Monitor** `throughput_monitor`: `AbstractMonitorPart` (AE2's storage monitor: configure with a held item, lock,
  item + amount drawn on the face), same AE2 storage monitor models (the repo's `part/throughput_monitor_{up,down}`
  models are unreferenced upstream). Item model `ae2:item/display_base` with the storage monitor textures.
- **Routine** ∈ TICK(1 tick, window 10 s), SECOND(20, 20 s, default), MINUTE(1200, cache/2 = 40 s),
  TEN_MINUTE(12000, cache×5 = 400 s); cache size config default **80** (40–400). Saved as `routine` ordinal.
- **Tick** (20–100 ticks, SLOWER): push `(amount, gameTick)` into a newest-first cache (max size, dedup by tick);
  `averagePerTick(window)` = mean of pairwise `Δamount / Δtick` over entries within the window; reported value =
  average × routine ticks; text = `formatAmount(round(|v|), SLOT)` when `|v| > 10` or `v == 0`, else `"%.2f"` of
  `|v|`. Empty cache → `"-"`; a routine change blanks the text for one tick. Inactive or nothing shown → cache cleared.
- **Draw:** item + amount raised (`translate(0, 0.1, 0.5)`), then 0.23 lower the line `"%s%s/t"`, `/s`, `/m`, `/10m`
  (lang `gui.advanced_ae.{Overdrive,,Slow,Slower}ThroughputMonitorValue`) with sign `+`/``/`-`, colour
  `AEColor.GREEN.mediumVariant` (>0), `RED.mediumVariant` (<0) or the part colour's contrast text colour (0).
- **Configurator** `throughput_monitor_configurator`: plain `Item`; a use on a monitor (server) cycles
  TICK→SECOND→MINUTE→TEN_MINUTE→TICK before AE2's monitor handling (so it never configures the shown item). Tag
  `forge:tools/wrench`. Recipe shaped `  S`/` I `/`I  ` (S speed card, I iron ingot).
- **Monitor recipe** (shapeless): `ae2:calculation_processor` + `ae2:storage_monitor`.

### 0.5 Polish items [V]

- **`quantum_processor_print_eae`** (`data/advanced_ae/recipes/quantum_processor_print_eae.json`): ExtendedAE
  `circuit_cutter`, item `advanced_ae:quantum_alloy_block` ×1, fluid `minecraft:water` 100 mB → 9
  `advanced_ae:printed_quantum_processor`. In this fork the cutter's JSON shape is
  `data/extendedae/recipe/cutter/logic.json` (`item_input.ingredient/amount`, `fluid_input.fluid/amount`,
  `output.item/count`); ExtendedAE is in-fork, so no load condition is needed.
- **Card tooltips** (`QuantumUpgradeBaseItem.appendHoverText`): base card → `UpgradeBaseTooltip`; every other card →
  `QuantumUpgradeTooltip` (number colour), the card's `<Type>Tooltip` (args from config: StepAssist max 3,
  JumpHeight 3, HpBuffer 20, Evasion 30, Strength 10, AttackSpeed 5, Luck 2, Reach 5, Magnet 12), a blank line,
  `UpgradeTooltip` ("Upgrade available for:") and the name of each armor piece accepting it (`aae5.md` §0.3 table).
- **Encoder hotkey:** `AAEHotkeysRegistry.Keys.PATTERN_ENCODER` = `pattern_encoder_action`, **unbound** by default,
  label "Open Advanced Pattern Encoder"; AE2's inventory hotkey action opens the first `adv_pattern_encoder` found
  in the player's inventory (`openFromInventory`).
- **Worn armor model:** upstream draws only GeckoLib (`aae5.md` §0.7). The port's `render.rs` compiles that only with
  `feature = "geckolib"`; without it the pieces' `minecraft:equippable` names `asset_id advanced_ae:quantum_armor`,
  for which no `assets/advanced_ae/equipment/quantum_armor.json` exists, so **nothing is drawn** (verified: no
  `equipment/` directory in `assets/`).

## 1. SDK and core feasibility

### 1.1 What already exists [V]

| Need | Existing API | Where |
|---|---|---|
| Crafter grid node, channel, status | `api::device::{DeviceNode, report_device_node, device_status, same_grid}` | `src/api/device.rs:26-78` (as the Reaction Chamber, `reaction/block.rs:9`) |
| Powered grid extract/insert, energy | `api::storage::{extract, insert, amount_of, extract_energy, power_usage_multiplier}` (powered moves) | `src/api/storage.rs:46-120` |
| Output sides panel | `ui/sides.rs` (slice 1) | `src/addons/advanced_ae/ui/sides.rs` |
| Pattern items (inputs, outputs) | `api::hosts::pattern_lists`, `api::crafting::pattern_cells` | `src/api/hosts.rs:967`, `src/api/crafting.rs:210` |
| Terminal part that opens an addon menu | `HostKind::TerminalPart` + `register_part_use` | `src/api/hosts.rs:349,474` |
| Bus parts as AE2 export buses with addon steps | `HostKind::ExportBus`, `BusLogic::{config_cells, config_amounts, export_steps, settings}`, `HostSpec::{with_speed, with_extra_cards, with_menu}` | `src/api/hosts.rs:335-612`; consumed by `src/parts.rs:540-625` |
| Set Amount from a config cell | `api::menu::open_set_amount` | `src/api/menu.rs:121` |
| Key mappings, server tick | as slice 5 (`armor/hotkeys.rs`), `api::menu::register_server_tick` | — |
| Worn equipment rendering | `Hooks::register_client_item_extensions` → `ClientItemExtensionsRegistrar::{register_model, register_texture, client_item_extensions}`; `ClientItemExtensions::{armor_layer_model, armor_layer_tint_color, armor_texture}`; `EquipmentLayerType::{Humanoid, HumanoidLeggings, HumanoidBaby}`; `ModelPart`/`ModelPolygon`/`ModelVertex` | `src/client/item_extensions.rs:1-250`, `G:7481`, `src/client/model_layers.rs:562-630` |

### 1.2 Gaps (each a core seam, §2)

- **F-1 Stock-aware export.** `ExportStep::{Key, Batch}` (`hosts.rs:533-540`) cannot cap a move by what the target
  already holds; no addon API reads an adjacent container's amount. The stock and AIO buses need it.
- **F-2 Import after export.** `io_bus` (`parts.rs:540`) runs either import or export for a part kind; no hook adds
  an import pass to an `ExportBus` host. The IE and AIO buses need it, AIO with a per-key "excess" import.
- **F-3 Card slots.** A bus host has AE2's upgrade slot count (`parts.rs:118-126`); `HostSpec` has no way to give 6
  or 8. `extra_cards` already lifts per-card limits (capacity 5).
- **F-4 Monitor host.** No `HostKind` makes an addon part an AE2 storage monitor (`monitors::is_monitor` is a fixed id
  list, `monitors.rs:19`), and nothing lets an addon add a line to its face or take a use first.
- **F-5 Pattern detail.** `pattern_lists` drops substitutions and remainders; the crafter needs
  `autocraft::decode`'s `PatternInput { possible, multiplier, remainders }` (`autocraft.rs:259`, `crafting.rs:18-30`).
- **F-6 Item extensions.** `register_client_item_extensions` is a global `Hooks` method (`G:7481`); AE2's
  `impl Hooks for Mod` (`src/lib.rs`) does not implement or forward it, so an addon cannot attach a
  `ClientItemExtensions` provider (same seam shape as `entity_layers`, `src/api/player.rs:32,124`).

Everything else in the slice is addon-only.

## 2. Seam: `aae6-seam` (API 1.7)

One lane, first. It owns every `src/api/**`, `src/lib.rs`, `src/parts.rs`, `src/monitors.rs`, `src/devices.rs`
monitor-draw, `docs/addon-api.md` edit of the slice. `API_VERSION` → **(1, 7)**, with **§15 Amendment aae6 (API
1.7)** in `docs/addon-api.md`. With nothing registered AE2 behaves exactly as before, each proved by an
empty-registry unit test.

### 2.1 `hosts`: stock-aware export and import after export

```rust
pub enum ExportStep {
    Key(AeKey),
    Batch { key: AeKey, batch: i64, many: bool },
    /// New: move up to `target − what the container in front holds of key` (items + fluids readers, as
    /// StockExportBusPart.getCurrentStock); with a Crafting Card and nothing moved, request that deficit (capped by
    /// the run's operations and a simulated push); craft-only only requests.
    Stock { key: AeKey, target: i64 },
}

/// One step of an import pass that follows the export run in the same tick (ImportExportBusPart, AdvancedIOBusPart).
#[non_exhaustive]
pub enum ImportStep {
    /// AE2's import (ImportBusPart.doBusWork) through the part's config filter, fuzzy and inverter cards as AE2's.
    Filter,
    /// Import only `key` (fuzzy per the part's card), at most `held − keep` of what the container in front holds.
    Excess { key: AeKey, keep: i64 },
}

pub trait BusLogic {
    // … existing …
    /// ExportBus hosts: the import pass after the export run, with `ops` operations of its own; None: no import pass.
    /// `ops` is handed to each step in order; an `Excess` step spends what it moves, a `Filter` step gets
    /// a fresh full budget (AdvancedIOBusPart quirk, F-9).
    fn import_steps(&self, _host: &dyn Host, _part: &PartView<'_>) -> Option<Vec<ImportStep>> { None }
}

impl HostSpec {
    /// Bus kinds only: the upgrade slot count (UpgradeablePart.getUpgradeSlots), 1..=8; default AE2's.
    pub fn with_card_slots(self, n: usize) -> Self;
}
```

- `parts.rs`: `ExportStep::Stock` in the export loop (`:611-615`) through a new `export_stock` beside
  `export_batch`, reusing `export_room` and a new `target_stock(host, level, target, face, key)` (ITEMS + FLUIDS +
  registered handlers). After the export branch of `io_bus`, `bus_logic(block).and_then(|l| l.import_steps(..))`
  runs `import_items/fluids/registered` with a one-key `BusFilter` for `Excess` (capped by `held − keep`) or the
  part's filter for `Filter`; `moved` adds both passes for the rate.
- `upgrade_slots` consults a recorded `card_slots`; `validate_host_spec` refuses it on non-bus kinds and outside
  `1..=8`.
- Tests: `Stock` with stock ≥ target moves 0; with 10 short moves `min(10, ops)`; crafting card requests the deficit
  only when nothing moved; `Excess` never takes the container below `keep`; `Filter` after export on an empty
  config imports everything (AE2 empty filter); `with_card_slots(8)` gives 8 slots; empty registries keep the
  old step list byte-identical.

### 2.2 `hosts`: monitor variant

```rust
pub enum HostKind { /* … */
    /// A storage monitor part (`ae2:storage_monitor`): AE2's configure, lock, amount and face drawing.
    StorageMonitor,
}

/// A monitor's state as its tick sees it.
pub struct MonitorView<'a> { pub key: Option<&'a AeKey>, pub amount: i64, pub craftable: bool, pub active: bool,
    pub game_tick: u64 }

pub trait MonitorLogic: Send + Sync {
    /// Server, every 10 ticks after AE2's amount read; `own` is the part's addon data, synced to clients.
    fn tick(&self, _view: &MonitorView<'_>, _own: &mut Compound) {}
    /// Server: a use holding `held` (item id), before AE2's handling; true takes the use.
    fn use_with(&self, _held: &str, _own: &mut Compound) -> bool { false }
    /// Client: a second line under the amount, and its ARGB colour.
    fn line(&self, _host: &dyn ClientHost, _own: &Compound) -> Option<(String, u32)> { None }
}
pub fn register_monitor_logic(id: &'static str, logic: &'static dyn MonitorLogic) -> Result<(), ApiError>;
```

- `monitors::is_monitor` also answers registered `StorageMonitor` hosts; `update_tag` adds the part's `x` compound
  (the addon data) to `m<side>`; `submit` draws the item 0.05 higher and `line` 0.23 under the amount when a logic
  answers (upstream's offsets, §0.4). `base_of` maps the host to `ae2:storage_monitor`.
- Tests: a registered monitor ticks, locks and draws as AE2's with no logic; `use_with` true skips configure; the
  `x` compound round-trips the update tag.

### 2.3 `crafting`: decoded pattern

```rust
pub struct PatternInputView { pub possible: Vec<(AeKey, i64)>, pub multiplier: i64,
    pub remainders: Vec<(AeKey, AeKey)>, pub substitute: bool }
pub struct PatternView { pub definition: AeKey, pub crafting: bool,
    pub inputs: Vec<PatternInputView>, pub outputs: Vec<(AeKey, i64)> }
/// PatternDetailsHelper.decodePattern of AE2's (or a registered extension's) pattern item; None otherwise.
pub fn decode_pattern(host: &dyn Host, stack: &ItemStack) -> Option<PatternView>;
```

Thin wrapper over `autocraft::decode` (`autocraft.rs:259`). Test: a milk-bucket cake pattern reports the bucket
remainder; a substitution pattern lists its alternatives.

### 2.4 `player`: item extensions

`PlayerHooks` gains `fn client_item_extensions(&self, _event: &mut RegisterClientItemExtensionsEvent<'_>) {}`;
`src/lib.rs` implements `register_client_item_extensions` as one `api::player::dispatch_client_item_extensions(event)`
call (returns at once on an empty registry), exactly as `register_entity_layers` (`lib.rs:605`). Test: empty
registry registers nothing; two listeners run in order.

## 3. Shared wire: `src/addons/advanced_ae/crafter/wire.rs` (owned by `aae6-seam`, lands with it)

```rust
pub(crate) const CRAFTER: &str = "advanced_ae:quantum_crafter";
pub(crate) const CRAFTER_MENU: &str = "advanced_ae:quantum_crafter";
pub(crate) const PATTERN_CONFIG_MENU: &str = "advanced_ae:quantum_crafter_pattern_config";
pub(crate) const TERMINAL: &str = "advanced_ae:quantum_crafter_terminal";
pub(crate) const TERMINAL_MENU: &str = "advanced_ae:quantum_crafter_terminal";
pub(crate) const PATTERN_SLOTS: usize = 9;
pub(crate) const OUTPUT_SLOTS: usize = 18;
pub(crate) const BUFFER_AE: f64 = 8000.0;
pub(crate) const MAX_CRAFT: i64 = 1024;
pub(crate) const SPEED: [i64; 5] = [1, 8, 16, 32, 64];
pub(crate) const AE_PER_SPEED: f64 = 10.0;
pub(crate) enum ShowMode { Visible = 0, NotFull = 1, All = 2 }
// Saved data (the port's own keys, hard rule 5) in the block entity's NBT:
// "enabled" [9 bytes], "invalid" [9 bytes], "keep" [9 lists of i64], "limit" [9 i64], "send" [key,amount list],
// "sides" (relative side bits as slice 1's chamber), "me_export", "show", "redstone".
pub(crate) struct JobConfig { pub enabled: bool, pub keep: Vec<i64>, pub limit: i64 }
// Payloads (client → server): toggle(i), config(i), set_keep(i, input, amount), set_limit(i, amount),
// terminal_click(crafter_id, slot, action), terminal_toggle(crafter_id, slot), terminal_config(crafter_id, slot).
pub(crate) const NET_CRAFTER: &str = "advanced_ae:quantum_crafter";
// Throughput monitor
pub(crate) const MONITOR: &str = "advanced_ae:throughput_monitor";
pub(crate) const CONFIGURATOR: &str = "advanced_ae:throughput_monitor_configurator";
pub(crate) enum Routine { Tick = 0, Second = 1, Minute = 2, TenMinute = 3 }
pub(crate) const CACHE_SIZE: usize = 80;
// Buses
pub(crate) const STOCK_BUS: &str = "advanced_ae:stock_export_bus_part";
pub(crate) const IE_BUS: &str = "advanced_ae:import_export_bus_part";
pub(crate) const AIO_BUS: &str = "advanced_ae:advanced_io_bus_part";
pub(crate) const BUS_CARDS: [(&str, usize); 5] = [("ae2:speed_card", 4), ("ae2:capacity_card", 5),
    ("ae2:redstone_card", 1), ("ae2:crafting_card", 1), ("ae2:fuzzy_card", 1)];
```

`crafter/mod.rs`, `bus/mod.rs` and `monitor/mod.rs` are created empty (`pub(crate) mod …;`) so lanes add files
without touching `src/addons/advanced_ae/mod.rs` (hard rule 2 relaxed exactly so).

## 4. Vanilla worn model for Quantum Armor (no GeckoLib)

**Design (D-1 a).** Two layers, both always shipped; neither is a fallback for the other.

1. **Data (always):** `assets/advanced_ae/equipment/quantum_armor.json` with `layers.humanoid` and
   `layers.humanoid_leggings`, each `[{ "texture": "advanced_ae:quantum_armor" }, { "texture":
   "advanced_ae:quantum_armor_tint", "dyeable": { "color_when_undyed": 7409829 } }]` (`0x7110A5`, upstream's
   purple). Textures `assets/advanced_ae/textures/entity/equipment/{humanoid,humanoid_leggings}/quantum_armor{,_tint}.png`
   are byte copies of the existing `textures/item/quantum_armor{,_tint}.png` (upstream LGPL art, already in the
   repo). This makes the pieces pass Sunrise's "equippable slot/asset gate" (`item_extensions.rs:127-128`), and the
   tint layer takes the stack's `minecraft:dyed_color` for free (`armor_layer_tint_color` default, `:167-177`).
2. **Model (client, `cfg(not(feature = "geckolib"))`):** one `ClientItemExtensions` provider per piece, attached in
   `PlayerHooks::client_item_extensions` (§2.4). At registration it converts
   `assets/advanced_ae/geckolib/models/armor/quantum_armor.geo.json` (already in the repo, `include_str!`) into
   `ModelPart` trees with per-face `ModelPolygon`s (geo per-face UVs → `ModelVertex.u/v`), children named as the
   humanoid parts (`head`, `body`, `right_arm`, `left_arm`, `right_leg`, `left_leg`) so Sunrise copies the pose and
   slot visibility onto them (`item_extensions.rs:141-143`). Five trees: helmet (`armorHead`, no `hud` bone),
   chest (`armorBody` + `scarf` chain + both arms, no blades), chest-with-blades (adds `blade_left/right`),
   leggings (`armorLeftLeg/RightLeg` + overlays), boots (`armorLeft/RightBoot`). `armor_layer_model` returns the
   piece's tree for both layer indices (chest-with-blades when the Strength Card is installed, via
   `armor::wire::installed`); `armor_texture` keeps `DEFAULT`.
3. **With GeckoLib** nothing changes: `render.rs`'s `ArmorLayer` already suppresses the stock armour passes for the
   set (`render.rs:414,455`), so the equipment layer is never drawn twice; the provider is not registered.

Multiplayer: the equippable component and dyed colour are synced item data; every client draws the same model
from its own resources, so the wearer (F5) and other players see it. Costs: five trees baked once per resource
load; per draw one `installed` read on the chest only.

[A] `ModelVertex` UVs are normalised 0..1 (vanilla `ModelPart.Polygon` bakes them so); the lane checks against the
SDK's cube bake test (`model_layers.rs:1067`). [A] Bedrock→Java bone conversion (pivot, Y flip, `24 − y`) matches the
built-in GeckoLib's `sync_armor_bones_to_humanoid` (`api/builtin/geckolib/src/renderer.rs`), read as reference only;
unit test: the helmet tree's bounds enclose vanilla's head cube.

Lost vs GeckoLib (PARITY rows): idle animation, emissive glow (already missing with GeckoLib).

## 5. Lanes

`aae6-seam` and `aae6-content` start at once (disjoint files). Every other lane starts after `aae6-seam`.

| Lane | Owns | Contract |
|---|---|---|
| `aae6-seam` | `src/api/{hosts,crafting,player,mod}.rs`, `src/lib.rs`, `src/parts.rs`, `src/monitors.rs`, `src/devices.rs` (monitor draw only), `docs/addon-api.md` §15, `src/addons/advanced_ae/{crafter,bus,monitor}/{mod,wire}.rs` (wire in `crafter/` only) | §2, §3; API 1.7 |
| `aae6-content` (data) | `data/advanced_ae/sunrise/{block,item}/` for the 7 new ids; `data/advanced_ae/recipe/{quantumcrafter,quantum_crafter_terminal,stock_export_bus,import_export_bus,advanced_io_bus,throughput_monitor,throughput_monitor_configurator}.json`, `data/advanced_ae/recipe/cutter/quantum_processor_print_eae.json`; `data/advanced_ae/loot_table/blocks/quantum_crafter.json`; tags (`minecraft:mineable/pickaxe`, `c:wrenches` [A: does tagging the configurator a wrench give it AE2 wrench dismantling? if yes, drop the tag and note it in PARITY]); `assets/advanced_ae/{blockstates,models,items,textures}` for crafter, terminal, buses, monitor, configurator; `assets/ae2/screens/{quantum_crafter,quantum_crafter_pattern_config,quantum_crafter_terminal,stock_export_bus,import_export_bus,advanced_io_bus}.json` + `assets/ae2/textures/guis/quantum_crafter{,_terminal}.png`; `assets/advanced_ae/equipment/quantum_armor.json` + the 4 equipment PNG copies (§4.1); lang keys (§6.2); a parse test in `src/addons/advanced_ae/recipes/tests.rs` | 26.x recipe forms as slice 2 (`result.id`, string ingredients). Lang: **`%s` / `%n$s` only, never `%d`** (upstream `%s%%` in Evasion stays). |
| `aae6-crafter` | `src/addons/advanced_ae/crafter/{block,logic,host,menu}.rs` | Block Part (place facing+spin, `working` state, redstone neighbour), device node (channel, idle 0, all sides), BE tick (§0.1) with pure `logic.rs` (`max_craftable`, `required_total`, `is_consumed`, `perform` on an in-memory grid; unit tests from §0.1 numbers), outputs/send list/sides push, menu server side + payloads, pattern config submenu server side. Exposes `pub(crate) fn crafters_on(host, node) -> Vec<CrafterRef>` and slot/toggle/config fns for the terminal |
| `aae6-crafter-ui` | `src/addons/advanced_ae/crafter/screen.rs` | Crafter screen (9 pattern slots, enable toggles, config buttons, invalid alert, output slots, toolbar, sides panel via `ui/sides.rs`), pattern config screen (keep/limit number fields) |
| `aae6-terminal` | `src/addons/advanced_ae/crafter/{terminal,terminal_screen}.rs` | `HostKind::TerminalPart` + `register_part_use`; menu server (tracker ids, full/incremental sync, slot actions §0.2, show mode, same-grid via `api::device::same_grid`); screen (rows, search over output names, scroll, toggles, config) |
| `aae6-bus` | `src/addons/advanced_ae/bus/{logic,screen}.rs` | Three `HostSpec`s (`ExportBus`, menu, `with_card_slots(6/AE2's/8)`, `with_extra_cards(BUS_CARDS)`, AIO `with_speed(8)`), `BusLogic`s: `config_cells` (63, 18 + 9×cap), `config_amounts` (stock, AIO), `export_steps` → `Stock` steps, `import_steps` (IE `[Filter]`; AIO `Excess` per cell when `regulate_stock`, then `Filter`), setting `regulate_stock`; screens with middle-click Set Amount |
| `aae6-monitor` | `src/addons/advanced_ae/monitor/{logic,item}.rs` | `HostKind::StorageMonitor` host, `MonitorLogic` (cache, `average_per_tick`, text, colour; pure and unit-tested against §0.4), configurator `use_with` cycle, configurator item |
| `aae6-armor-model` | `src/addons/advanced_ae/armor/vanilla_model.rs` | §4.2; geo→`ModelPart` converter unit-tested |
| `aae6-polish` | `src/addons/advanced_ae/armor/{cards,wire,hotkeys}.rs`, `src/addons/advanced_ae/encoder/mod.rs` | `cards.rs`: one `ItemPart::tooltip` for the base card and 23 cards (§0.5, args from `armor::wire::CARDS`, pieces from `PIECES`); `HotkeyAction::OpenEncoder` appended (byte 6) with `pattern_encoder_action` unbound; `encoder::open_from_slot(host, player, slot)` (refactor of `open`, `encoder/mod.rs:258`) opening the first encoder in slots 0..36 then off-hand |
| `aae6-integrate` | `src/addons/advanced_ae/mod.rs` (`register_slice6`, `pub(crate) mod {crafter,bus,monitor};`), `armor/mod.rs` (`cards::register`, `vanilla_model::register`), creative tab, README, PARITY | §6 |
| `aae6-ingame` | `tests/addons/advanced_ae/ingame.sh`; PARITY statuses from evidence | §7, `WORLD=AE2TestAAE6`, `EVIDENCE` = the kit's temp dir + `aae6-ev` |
| `aae6-review` | — | Reads every lane against this spec and §2 tests; runs `cargo test`, `cargo sunrise-mod build` (default features, i.e. no GeckoLib) and the policy scan |

All eight implementation lanes after the seam are file-disjoint and run in parallel.

## 6. `aae6-integrate`

1. `register_slice6` calls `crafter::register`, `bus::register`, `monitor::register`.
2. **Lang** (`assets/advanced_ae/lang/en_us.json`, text from upstream's generated `en_us.json`): 7 names,
   `gui.advanced_ae.{QuantumCrafter,QuantumCrafterPatternConfig,QuantumCrafterTerminalShort,StockExportBus,
   ImportExportBus,AdvancedIOBus,SetAmountButtonHint,OutputInventory}`, the four `*ThroughputMonitorValue` keys,
   `gui.tooltips.advanced_ae.{CrafterTerminalSetting,ShowOnCrafterTerminal,HideOnCrafterTerminal,ShowCraftersCategory,
   ShowVisibleCrafters,ShowNonFullCrafters,ShowAllCrafters,RegulateCategory,RegulateOn,RegulateOff,UpgradeBaseTooltip,
   QuantumUpgradeTooltip,UpgradeTooltip}` and the 23 `<Type>Tooltip` keys, `key.advanced_ae.pattern_encoder_action`.
   Every `%d` becomes `%s`.
3. **Creative tab:** crafter after the quantum computer blocks; terminal, three buses, monitor, configurator after
   the providers.
4. **PARITY/README:** rows of §8.

## 7. In-game tests (`aae6-ingame`, `WORLD=AE2TestAAE6`, `EVIDENCE` = the kit's temp dir + `aae6-ev`)

1. **Recipes:** all 8 crafting recipes in a crafter; `quantum_processor_print_eae` in a circuit cutter (1 alloy
   block + 100 mB water → 9 printed circuits).
2. **Crafter:** a stick pattern (planks → sticks) enabled: planks drop, sticks rise, 10 AE/tick at 0 cards and
   ×8/×16/×32/×64 crafts with speed cards; disabled pattern idles; `keep` 32 planks leaves ≥ 32; `limit` 100 sticks
   stops at 100; `me_export` NO pushes to a chest on an allowed side only; redstone card LOW/HIGH; a milk-bucket
   recipe returns buckets; persistence across `kit_relaunch`.
3. **Terminal:** two crafters listed, one hidden by its toggle, NOT_FULL and ALL modes; insert/remove/shift a
   pattern from the terminal; toggle and config from the terminal; search narrows rows.
4. **Buses:** stock bus keeps a chest at 64 cobble (refills after removal, never exceeds); crafting card requests
   the deficit; IE bus exports its filter and imports the rest; AIO with regulate pulls back the excess over 64 and
   is 8× faster; 6/8 card slots and 5 capacity cards open 63 cells.
5. **Monitor:** shows `+N/s` green while a bus inserts, `-N/s` red while one extracts, `0/s` idle; the configurator
   cycles `/t`, `/s`, `/m`, `/10m`; AE2 lock/configure still work.
6. **Polish:** each card's tooltip lists its pieces; the encoder hotkey (bound in the test) opens the encoder from
   the inventory.
7. **Vanilla armor (default build):** full set worn, F5 screenshot shows the Quantum model in purple; a dyed helmet
   shows its dye; a second client (multiplayer kit) sees the first player's armor; Strength Card shows the blades.

## 8. PARITY rows after integrate

| Row | Status | Note |
|---|---|---|
| Quantum Crafter, Terminal, 3 buses, Throughput Monitor, Configurator | untested | Slice 6 |
| Crafter output slot limit | deliberate difference | 18 slots at the item's max stack, not 1024 (D-3) |
| Crafter memory card copy of patterns/sides | missing | No addon memory-card seam |
| Throughput cache size config | deliberate difference | Fixed 80; Sunrise has no config screen for it |
| Throughput tick cadence | deliberate difference | Fixed 20 ticks, not AE2's 20–100 SLOWER; averages are time-weighted, so values match |
| Quantum armor worn model without GeckoLib | untested | §4; no idle animation |
| `quantum_processor_print_eae`, card tooltips, encoder hotkey | untested | Slice 6 polish |

## 9. Findings

- **F-1…F-6** §1.2: the six core gaps; all closed by the §2 seam, none engine-blocked.
- **F-7 (quirk kept)** `maximumCraftableAmount` returns `inGrid / output.amount` when the grid already exceeds the
  limit; ported verbatim (D-4).
- **F-8** The Import Export Bus lays 63 cells over AE2's export config whose size the port models as 9
  (`parts.rs:251`); the spec gives it its own 63-cell config (D-5).
- **F-9** Upstream dead/odd code kept or dropped as stated: inverter branch of IE/AIO import unreachable (no card
  registered) — dropped; AIO's final filtered import with a fresh full budget — kept.
- **F-10** Upstream's monitor writes a `double` and reads a `long` for the reported value; only its sign is used on the
  client, which the bit pattern preserves. The port syncs the value as written.
- **F-11** The upstream clone used for this spec was removed before commit; Java line numbers were not kept.

## 10. Open decisions (recommended option first)

- **D-1 Worn model without GeckoLib.**
  - (a) Equipment asset + upstream textures (data) and a geo-derived `ModelPart` via `ClientItemExtensions` (§4):
    upstream's shape, no new art, per-stack dye, needs the §2.4 seam.
  - (b) Data only, with flat 64×32 humanoid textures baked offline from the geo model by a committed, deterministic
    tool: no seam, but the shape is vanilla's boxes.
  - (c) Make GeckoLib a required dependency (reverses slice 5's optional choice).
- **D-2 Seam shape for the buses.**
  - (a) `ExportStep::Stock` + `BusLogic::import_steps` + `HostSpec::with_card_slots` (§2.1): small, typed, reuses
    AE2's export/import movers.
  - (b) A new `HostKind::IoBus` with a full addon-driven run: more freedom, duplicates the movers.
- **D-3 Crafter output slots.**
  - (a) 18 slots at the item's max stack (vanilla item counts cap at 99; `me_export` YES is the default and
    bypasses them).
  - (b) A 1024-per-slot generic buffer drawn as fake slots: matches upstream's numbers, new slot code.
- **D-4 Upstream crafter/bus quirks (F-7, F-9).**
  - (a) Keep them verbatim so balance matches.
  - (b) Fix them (cap by limit, shared AIO budget).
- **D-5 Import Export Bus config.**
  - (a) Its own 63-cell config, 18 + 9 per capacity card, as its screen shows.
  - (b) AE2's 9-cell export config with AE2's capacity rule.
- **D-6 Slice split.**
  - (a) One slice, lanes in parallel after the seam.
  - (b) Ship buses + monitor + polish first (`aae6`), crafter + terminal later (`aae6b`).
