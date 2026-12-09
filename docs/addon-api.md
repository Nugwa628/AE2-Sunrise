# AE2-Sunrise addon API (`ae2::api`): the seams

The spec for the public seams that ports of AE2 addons build on (ME Requester, ExtendedAE, AdvancedAE, Applied
Mekanistics). Plan node `s0-seams-spec`. Every seam is an addition; Joeypc6's API (`report_external_node`,
`remove_external_node`, `accepts_cable`, `channels_in_use`, `register_machine`, `MachineTime`, `ExternalNode`) and
AE2's behaviour stay as they are.

The public surface is fixed in code by this node: `src/api/mod.rs` and the six skeleton files `src/api/{storage,
crafting,device,keys,hosts,menu}.rs`. Every signature there is frozen. Public bodies are `todo!("<lane>")`, and
`pub(crate)` hook bodies give what AE2 does today. `cargo check` and `cargo sunrise-mod check` pass at this commit.

All `file:line` references below are to this spec commit. The AE2 internal files are unchanged here, so their lines
are the same as at `a5c364f`.

## 1. Rules for every node that follows

1. **`src/api/mod.rs` is frozen.** It holds only the `pub mod` lines, the shared re-exports (`AeKey`, `KeyType`,
   `Actionable`, `AmountFormat`, `FuzzyMode`, `GenericStack`), `Pos`, `API_VERSION`/`api_version()` and `ApiError`,
   plus Joeypc6's API above them. Lanes never edit it. If a lane needs a new shared type, it asks the coordinator
   for a spec amendment.
2. **Frozen signatures.** A lane fills in the bodies in its own files. It does not rename or change a `pub` or
   `pub(crate)` item from the skeleton. It may add private items and tests. A new `pub` item needs a spec
   amendment.
3. **With nothing registered, AE2 behaves exactly as now.** Every hook in a `pub(crate)` "Hooks" section gives AE2's
   current answer when nothing is registered. Its skeleton body is that answer. Each lane keeps that property and
   proves it with a unit test: the empty registry must return the built-in value.
4. **Saved data and network bytes for built-in keys stay byte-identical.** Items save as
   `id|damage|max|components`, fluids as `~id|0|0|components` (`src/cells.rs:118-134`). The crafting CPU's saved
   time vector has 5 entries (`src/execution.rs:962-964`). The cable bus keeps 18 slots per side
   (`src/bus.rs:24`).
5. **Registered key types use their id, never their index.** A `KeyType` index is assigned at runtime in
   registration order. Only the type id is ever written into saves or sent to the client.
6. **Every Java mirror is cited in the module doc of its file.** The mirrors are AE2 15.4 classes under
   `appeng.api.*` and `appeng.helpers.*`.

## 2. Node order and file ownership

```
s0-seams-spec (this) ──► s0-seam-hooks (serial) ──► s0-seam-storage ┐
                                                   s0-seam-keys    ├─► s0-integrate
                                                   s0-seam-hosts   ┘
```

| Node | Owns (edits) | Never touches |
|---|---|---|
| `s0-seams-spec` | `docs/addon-api.md`, `src/api.rs`→`src/api/mod.rs`, `src/api/{storage,crafting,device,keys,hosts,menu}.rs` (skeletons) | everything else |
| `s0-seam-hooks` | `src/core.rs`, `src/execution.rs`, `src/autocraft.rs`, `src/net.rs`, `src/parts.rs`, `src/storage.rs`, `src/cells.rs`, `src/devices.rs`, `src/lib.rs`, `src/bus.rs`, `src/access_term.rs`, `src/ticks.rs`, `src/priority.rs`, `src/submenu.rs`, `src/screens.rs`, `src/craft_screens.rs`, `src/part_screens.rs`, `src/iface_fluids.rs` | `src/api/**` |
| `s0-seam-storage` | `src/api/storage.rs`, `src/api/crafting.rs`, `src/api/device.rs` | every other file |
| `s0-seam-keys` | `src/api/keys.rs` | every other file |
| `s0-seam-hosts` | `src/api/hosts.rs`, `src/api/menu.rs` | every other file |

No two lanes share a file, and no lane edits a file `s0-seam-hooks` owns. The hooks node edits no `src/api/**`
file. The lanes edit no AE2 internal file: they call the `pub(crate)` items that the hooks node adds or that already
exist, which are listed per lane in section 4.

So for each seam lane, the existing AE2 internal files it will edit are:

- **s0-seam-storage**: none (only its three `src/api/*.rs` files).
- **s0-seam-keys**: none (only `src/api/keys.rs`).
- **s0-seam-hosts**: none (only `src/api/hosts.rs`, `src/api/menu.rs`).

## 3. s0-seam-hooks: every hook call site

One implementer (opus) works serially after this node. It adds the call sites and the small internal accessors
listed here, and nothing else. With nothing registered its diff must change no behaviour. It proves that with
`cargo test` (AE2's existing tests unchanged and passing), `cargo sunrise-mod check`, and the new unit tests named
in 3.6.

### 3.1 Open `KeyType` (types seam)

| Site | Now | After |
|---|---|---|
| `src/core.rs:88-171` | `pub enum KeyType { Items, Fluids }` and its `impl` | `#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)] pub struct KeyType(u16)` with `#[allow(non_upper_case_globals)] pub const Items: KeyType = KeyType(0); pub const Fluids: KeyType = KeyType(1);`. Items still sorts before Fluids. Adds `pub fn index(self) -> u16`, `pub(crate) fn registered(index: u16) -> KeyType` (index ≥ 2), and getters `transfer_factor()` (1, 1000) and `description()` (`gui.ae2.Items`/`gui.ae2.Fluids`). Each existing getter keeps its built-in arms, and for index ≥ 2 reads `crate::api::keys::registered_spec(i)`. `from_id` handles `ae2:i`/`ae2:f`, otherwise calls `crate::api::keys::registered_by_id(id)`. `Debug` must print `Items`/`Fluids` for the built-ins, as the derived enum did. |
| `src/core.rs:279-293` | `AeKey::item`, `AeKey::fluid` | Adds `pub fn of(kind: KeyType, id: &str, components: &str) -> AeKey` (damage 0, max 0). `kind == Items` panics; use `item`. |
| `src/execution.rs:61-120` | `ElapsedTimeTracker { started: [i64; 2], completed: [i64; 2] }`, `type_index` at `:74-79` | Built-ins keep their buckets. Registered types count into a third pair `[i64; 2]` (`extra`), in units (`amount / amount_per_unit`). `type_index` gets an arm for index ≥ 2. The loop at `:115` also covers `extra`. |
| `src/execution.rs:961-964`, `:996-1000` | `to_vec` writes 5 numbers; `restore_state` reads `[e, s0, s1, c0, c1]` | Writes 7 numbers only when `extra` is non-zero, so a built-in-only job still saves exactly 5. Reads 5 or 7. |
| `src/autocraft.rs:727-740` (`insert_into`) | Exhaustive `match k.key_type() { Items, Fluids }` | Adds a parameter `mode: Actionable`, and an arm for registered types: `_ => crate::api::keys::insert_at(host, level, q, f, k, n, mode)`. The Items/Fluids arms ignore `mode`, because their transaction makes them atomic. |
| `src/autocraft.rs:845` (the probe in `adapterAcceptsAll`) | `insert_into(host, level, tx, q, f, k, n)` | Passes `Actionable::Simulate`. A bridge sits outside the transaction, so the probe must not move anything. |
| `src/autocraft.rs:752`, `:861` | `insert_into(...)` | Pass `Actionable::Modulate`. |
| `src/storage.rs:745-747` (`transfer_factor`) | `if Fluids { 1000.0 } else { 1.0 }` | `key.key_type().transfer_factor()` (same values for the built-ins). |
| `src/cells.rs:118-134` (`key_to_string`/`key_from_string`) | Items `id\|d\|m\|c`, fluids `~id\|0\|0\|c` | Unchanged for the built-ins. A registered type writes `^<type id>^<id>\|0\|0\|<data>`. Reading a `^` key whose type id is not registered answers `None`, so the key is dropped, as Java's `AEKey.fromTagGeneric` drops an unknown type. Nothing else in `src/` encodes keys: checked with `rg "strip_prefix\('~'\)"`, which only finds `cells.rs:124`. |
| `src/lib.rs:552` (`level_load`) | — | First line: `crate::api::keys::seal();`. |

The match at `src/submenu.rs:197-200` already has a `_` arm. `rg "KeyType::(Items\|Fluids)\s*(\||=>)"` finds
only the two exhaustive matches above (`execution.rs:76`, `autocraft.rs:730`). The other hits are `if`/guard
comparisons, which still compile against the struct's consts.

### 3.2 Key-type bridge at buses and screens

| Site | After |
|---|---|
| `src/parts.rs:510-512` (import run) | `import_items(...) + import_fluids(...) + import_registered(...)`. The new `import_registered` (beside `import_fluids`, `:657`) does the following. It reads `crate::api::keys::list_at(host, level, target, face)` and keeps the keys `filter` allows. For each, it moves `min(per × amount_per_operation, held)`: `extract_at(.., Simulate)`, then `storage::simulate`/power, then `extract_at(.., Modulate)`, then `storage::insert`. Anything the network refused goes back with `insert_at`. |
| `src/parts.rs:542-556` (export run) | A `registered` branch beside `fluid` (`key.key_type().index() >= 2`). It calls a new `export_registered`, modelled on `export_fluid_mb` (`:730`), which extracts from the network and calls `crate::api::keys::insert_at(.., Modulate)`, returning the rest. The unit is `amount_per_operation`. |
| `src/screens.rs:537-541` (terminal entry) | Before the fluid branch: `if crate::api::keys::draw(host, d, &e.key, at) {} else if …`. |
| `src/screens.rs:701-708` (`key_name`) | First line: `if let Some(n) = crate::api::keys::name(host, key) { return n; }`. |
| `src/craft_screens.rs:183-187` (`draw_key`) | First line: `if crate::api::keys::draw(host, d, key, at) { … label …; return; }`. |
| `src/part_screens.rs:231-236` (`draw_key`) | Same as `craft_screens.rs:183`. |

A storage bus over a registered type's block (Applied Mekanistics' chemical tanks) is not hooked in this pass; see
decision **D-3**.

### 3.3 Host variants (`hosts::base_of` and slot counts)

`crate::api::hosts::base_of(id)` maps an addon block or part item to the AE2 id it stands in for, and returns `id`
itself when nothing is registered. It is applied at each dispatch point below. After that, the rest of AE2's code
sees an AE2 id.

| Site | After |
|---|---|
| `src/net.rs:20-30` (`ae2_name`) | `let id = crate::api::hosts::base_of(id);` first. This alone puts variants in `DEVICES`, `node_kind`, `is_crafting` and `back_only`. |
| `src/net.rs:191-204` (`is_part`) | `crate::api::hosts::base_of(block).strip_prefix("ae2:")…`. It reads the raw id, not `ae2_name`. |
| `src/net.rs:224-226` (`node_kind`) | When `crate::api::hosts::idle_power(block)` is `Some(p)`, it replaces the kind's `idle_power`. |
| `src/autocraft.rs:83-85` (`is_provider`) | `matches!(crate::api::hosts::base_of(block), …)` |
| `src/autocraft.rs:554-556` (`targets`) | Compares `base_of(block)` with `"ae2:cable_pattern_provider"`. |
| `src/autocraft.rs:530` (`scan_patterns`) | `for i in 0..crate::api::hosts::provider_slots(&block)`. The provider's block id comes from `n.devices` at `:522`, so keep it in the tuple. |
| `src/autocraft.rs:1926` (`provider_tick`, return slots) | `let n = provider_slots(block); for slot in n..n + 9`. `provider_tick` gets `block: &str`, and its caller at `src/devices.rs:610` passes it. |
| `src/autocraft.rs:2190-2194` (`slot_rules`) | Before the match: `let (menu, pat) = crate::api::menu::menu_base(menu).unwrap_or((menu, 9));`, then `("ae2:pattern_provider", s) if s < pat`. |
| `src/lib.rs:267-277` (provider container) | `let n = provider_slots(block);` slots `n + 9`, return slots `n..n + 9`, and `menu: crate::api::hosts::menu_of(block).unwrap_or("ae2:pattern_provider")`. |
| `src/lib.rs:367` (interface tanks) | `matches!(base_of(block), …)` |
| `src/parts.rs:71-84` (`kind`) | `match crate::api::hosts::base_of(block)`. |
| `src/parts.rs:99-120` (`menu_of`, `upgrade_slots`) | Interface: `menu_of` gives `(hosts::menu_of(block).unwrap_or("ae2:interface"), interface_slots(block) + 1)`. `upgrade_slots` gives `(interface_slots(block), 1)`. |
| `src/parts.rs:124-140` (`card_limit`) | First: `if let Some(n) = crate::api::hosts::extra_card_limit(block, card) { return n; }`. |
| `src/parts.rs:510` (`per`) | `let per = crate::api::hosts::bus_per_run(block, [1i64, 8, 32, 64, 96][…]);` |
| `src/parts.rs:229`, `:883`, `:1098-1101`, `:1151`, `:1169`, `:1175`, `:1192` (interface's 9 / 10) | `interface_slots(block)` / `+ 1`. Where only a node position is in scope (`:883`, `:1151-1192`), read the block with `crate::net::block_id`. |
| `src/iface_fluids.rs:17-23` (`TANKS`, `CARD_SLOT`) | Stays 9 for AE2's interface. Tank count per block is `interface_slots(block)` wherever a block is in scope. |
| `src/submenu.rs:111-112` | `base_of(block)` in both arms. |
| `src/ticks.rs:127-140` (`schedules`) | `matches!(crate::api::hosts::base_of(block), …)` |
| `src/priority.rs:27` (`has_priority`) | `matches!(base_of(block), …)` |
| `src/bus.rs:1816-1824` (`menu_name`) | First: `if let Some(m) = crate::api::hosts::menu_of(id) { return Some(m); }`. |
| `src/bus.rs:2499-2509` (`own_slots`) | `match base_of(id)`, and `"ae2:cable_pattern_provider" => 9 + provider_slots(id)` (≤ 18, because parts are capped at 9). |
| `src/access_term.rs:35`, `:153`, `:178`, `:219` | `SLOTS` per provider becomes `provider_slots(&block)`. `:178` groups by `base_of(b)`. |

### 3.4 Registration entry points (refactors, no behaviour change)

| Site | After |
|---|---|
| `src/devices.rs:99-132` | The body of the `for (kind, blocks) in kinds()` loop becomes `pub(crate) fn register_device_blocks(r: &mut dyn Registrar, kind: &str, blocks: &[&str])`. It builds the block entity type with `Device` and the capabilities (matched on `base_of` of the first block, so a variant gets its base's capabilities). The loop calls it. |
| `src/devices.rs:139-142` | `pub(crate) fn register_part_items(r: &mut dyn Registrar, ids: &[&str])` (`BusPlace` for each). The `HOSTED_ITEMS` loop calls it. `src/bus.rs:312` `hostable` reaches variants through `net::is_part` (hooked in 3.3). |
| `src/devices.rs:162-164` | `pub(crate) fn register_menu(r: &mut dyn Registrar, menu: &str)` (`menu_part(menu, Menus)` only). AE2's server side then answers the addon's menu. The addon draws the screen with `api::menu`. |
| `src/lib.rs:159-178` (`declare_storage`) | Its per-block body becomes `pub(crate) fn declare_storage_for(r: &mut dyn Registrar, block: &str)` (`energy_of`/`container_of`/`fluids_of`, which now see `base_of` and the slot counts). |

`api::hosts::register_host` and `register_cpu_block` (lane `s0-seam-hosts`) call these entry points with the addon's
`Registrar` from the addon's `register` hook. A native dependency registers before its dependents, so AE2's own
registration has finished by then.

### 3.5 Cells, CPUs, patterns, device nodes, jobs

| Site | After |
|---|---|
| `src/storage.rs:73-84` (`enum Cell`) | Adds `Addon(Box<dyn crate::api::hosts::CellInventory>)`. The `MeStorage` arms at `:85-127` forward to it (`available_stacks` from `list()`). |
| `src/storage.rs:398-401` (mount) | `None => match crate::api::hosts::open_cell(&*host, stack) { Some(c) => Cell::Addon(c), None => Cell::Creative(cell_config(stack)) }`. |
| `src/storage.rs:471` (close: persist) | Handles `Cell::Addon(c)`: `if c.persist(&mut stack)` it is written back like a basic cell, with status from `c.status()`. |
| `src/cells.rs:210-212` (`is_cell_item`) | `… \|\| crate::api::hosts::is_addon_cell(item)`. |
| `src/cells.rs:429`, `:469` (`cell_status`, `idle_drain`) | First: `if let Some((s, d)) = crate::api::hosts::cell_item_state(stack) { … }`, mapping `CellStatus` to `status_number`. |
| `src/net.rs:219-221` (`is_crafting`) | `… \|\| crate::api::hosts::cpu_role(block).is_some()`. |
| `src/net.rs:1084-1086` (cluster rule) | `let ids: Vec<(Pos, &str)> = …; match crate::api::hosts::cluster_valid(&ids) { Some(ok) => if !ok { continue }, None => /* AE2's cuboid + storage check, unchanged */ }`. The storage check also accepts `cpu_role == Some(Storage{..})`. |
| `src/autocraft.rs:899-908` (`storage_bytes`) | First: `if let Some(CpuRole::Storage { bytes }) = cpu_role(block) { return bytes; }`. |
| `src/autocraft.rs:924` (co-processors) | Sums `Accelerator { threads }` of registered blocks with AE2's count. |
| `src/autocraft.rs:79-81` (`is_pattern`) | `… \|\| crate::api::hosts::pattern_item(id).is_some()`. |
| `src/autocraft.rs:200` (`decode`: processing) | `let processing = id == "ae2:processing_pattern" \|\| pattern_item(id) == Some(true);` |
| `src/autocraft.rs:843-863` (push to a machine) | Inputs are enumerated: for input `j` and key `k`, the face is `crate::api::hosts::input_face(&pattern.definition, j, k, f)`. This applies in both the probe and the real push. |
| `src/net.rs:74-150` (reported nodes) | `ExtLevel.nodes` stores an internal `enum Reported { Cable(ExternalNode), Device(crate::api::device::DeviceNode) }`. Adds `pub(crate) fn report_device(dim, pos, node: DeviceNode)`, the same as `report_external`. `ext_kind` maps `Device` to `NodeKind::device(idle)` when `requires_channel`, otherwise `NodeKind::passive(idle)`. `ext_opens` uses the node's `sides`. `remove_external` removes either kind. `external()` keeps answering `Option<ExternalNode>` for cables only, so Joeypc6's callers see what they did before. |
| `src/autocraft.rs:1153-1155` (jobs ended) | After `crate::craft_cards::job_ended(craft_id, done);`, add `crate::api::crafting::job_ended(craft_id, done);`. |
| `src/autocraft.rs` (new accessors, beside `running_jobs` at `:1639`) | `pub(crate) fn job_progress(craft_id: u128) -> Option<(i64, i64)>` returns the running job's remaining and total final output. `pub(crate) fn cancel_job(host: &mut dyn ServerHost, craft_id: u128) -> bool` finds the CPU whose job has `craft_id` and calls `cancel_cpu`. |

### 3.6 The hooks node's own tests

- `core.rs`: a `KeyType` round trip, `Items < Fluids`, `from_id` of the built-ins, `Debug` text unchanged.
- `cells.rs`: `key_to_string` output is unchanged for an item, a damaged item and a fluid (golden strings).
- `execution.rs`: a built-in-only tracker's `to_vec` is still 5 long. A 7-long vector reads back.
- `net.rs`: an existing external-node test still passes. A reported device with `requires_channel` takes a channel.
- `autocraft.rs`: the existing CPU tests pass unchanged (they exercise `insert_into`'s probe and real push).

## 4. The lanes

Each lane owns only its `src/api/*.rs` files (section 2). It may call any existing `pub(crate)` item, and the ones
`s0-seam-hooks` adds. Each lane adds unit tests in its own files: the empty registry gives the built-in answer,
registering twice is idempotent, conflicting registration is refused, and each wrapper matches the internal call it
wraps.

### s0-seam-storage: seams 1, 2, 5

**1. Network storage** (`src/api/storage.rs`). Mirrors `IStorageService`, `MEStorage`, `StorageHelper`, `IEnergyService`.

| fn | Calls |
|---|---|
| `grid_status(host, pos)` | `net::device_state(host.dimension(), pos)` gives `(grid, online, active)`, which becomes `GridStatus`. |
| `list`, `amount_of` | `storage::contents(host, Scope::Grid(pos), None)` |
| `insert(.., Modulate)` / `extract(.., Modulate)` | `storage::insert` / `storage::extract` (powered, as AE2's devices) |
| `insert/extract(.., Simulate)` | `storage::simulate(..)`, then `storage::power_allows(dim, pos, key, n)` |
| `energy` | `net::grid_power` |
| `extract_energy` / `inject_energy` | `net::extract_power` / `net::inject_power`. For `Simulate`, use `grid_power` (stored, or room left); a creative grid answers all. |
| `key_of_stack`, `stack_of_key`, `key_to_string`, `key_from_string` | `cells::key_of`, `cells::stack_of`, `cells::key_to_string`, `cells::key_from_string` |

**2. Crafting requests** (`src/api/crafting.rs`). Mirrors `ICraftingService`, `ICraftingRequester`, `ICraftingLink`.

| fn | Calls |
|---|---|
| `is_craftable`, `craftables` | `autocraft::craftables(dim, pos).0` |
| `is_requesting` | `autocraft::grid_waiting(dim, pos, key)` |
| `request` | `autocraft::request_for_machine(host, pos, key, amount)`. Its `Err(String)` texts map to `ApiError`: "Network offline" → `Offline`, "not craftable" → `NotCraftable`, "already crafting" → `AlreadyCrafting`, "No CPU…" → `NoCpu`, "Missing ingredients" → `MissingIngredients`, and no grid → `NotOnGrid`. The first call begins the calculation and answers `Err(Calculating)`; later calls with the same position and key answer it once it is planned and started, as AE2's `MultiCraftingTracker` polls its future. The link is recorded for its requester. |
| `status` | Running from `autocraft::job_progress`; otherwise the module's ended table (`Done`/`Cancelled`); otherwise `Unknown`. |
| `cancel` | `autocraft::cancel_job` |
| `links_of`, `take_ended` | the module's own tables, filled by `request` and by the `job_ended` hook |

**5. Device node** (`src/api/device.rs`). `report_device_node` calls `net::report_device`, `remove_device_node`
calls `net::remove_external`, and `device_status` calls `net::device_state`.

### s0-seam-keys: seam 3

`src/api/keys.rs`. Mirrors `AEKeyType`, `AEKeyTypes.register`, the import, export and external-storage strategies,
and `AEKeyRendering`. The registry is a `Mutex<Vec<(KeyTypeSpec, &'static dyn KeyBridge)>>`, where index `i + 2`
is `KeyType::registered(i + 2)`, and it is sealed by `seal()`.

- `register_key_type` refuses `ae2:i`/`ae2:f`, refuses a taken id that has a different spec, and refuses anything
  after the seal. It returns the existing `KeyType` for an identical spec.
- `key_type`, `key_types`, `spec_of`: the built-in values for `Items`/`Fluids` come from `KeyType`'s getters.
- `key(kind, id, data)` calls `AeKey::of`. It refuses `|` in `id`.
- The hooks `registered_spec`, `registered_by_id`, `insert_at`, `extract_at`, `list_at`, `draw` and `name` dispatch
  to the type's bridge. `insert_at` etc. return 0 for a key whose type has no bridge (the built-ins never reach
  them).

### s0-seam-hosts: seams 4, 6

**4. Hosts** (`src/api/hosts.rs`). Mirrors `PatternProviderLogic(…, patternInventorySize)`, `InterfaceLogicHost`,
`PartItem`, `Upgrades.add`, `ICellHandler`/`StorageCells.addCellHandler`, `ICraftingUnitType`,
`CraftingCPUCalculator`, `PatternDetailsHelper.registerDecoder`, and
`IPatternDetails.pushInputsToExternalInventory`.

- One registry maps id to `HostSpec`. `base_of` maps a `HostKind` to `ae2:pattern_provider`,
  `ae2:cable_pattern_provider`, `ae2:interface`, `ae2:cable_interface`, `ae2:import_bus` or `ae2:export_bus`.
- `register_host` validates first: part kinds may have at most 9 slots; anything other than 9 slots needs `menu`;
  `speed` must be at least 1. It then records the spec. For a block it calls `devices::register_device_blocks(r,
  <addon kind>, &[id])` and `lib::declare_storage_for(r, id)`. For a part item it calls
  `devices::register_part_items(r, &[id])`. For `Some(menu)` it calls `devices::register_menu(r, menu)`.
- `register_cpu_block` calls `devices::register_device_blocks` and records the role, with `base_of(block) =
  "ae2:crafting_unit"` so that the CPU screen and node apply.
- `register_cell_handler` refuses a handler for which `is_cell` claims an AE2 cell id. `basic_cell` wraps
  `core::BasicCellInventory` over a `CellType { key_type: kind, … }` via `cells::cell_inventory`'s reading of the
  stack.
- `register_cluster_rule`, `register_pattern_extension`, and the hooks: lookups in those registries.
  `input_face` asks the extension whose `item()` is the pattern definition's id.

**6. Menu and screen helpers** (`src/api/menu.rs`). These are wrappers over `screens::{key_name, fit_text, tr,
side_panel, state_button}`, `craft_screens::{draw_key, slot_amount}`, `storage::slot_rules` /
`autocraft::slot_rules` / `parts::slot_rules` (as `devices.rs`'s `Menus` part chains them), and
`devices::open_block_menu`. The `PROVIDER_*` button ids are already final consts. `menu_base` looks up the host
registry by `HostSpec.menu`.

## 5. Public API at a glance (frozen)

| Seam | Items | AE2 15.4 Java |
|---|---|---|
| shared (`mod.rs`) | `AeKey`, `KeyType`, `Actionable`, `AmountFormat`, `FuzzyMode`, `GenericStack`, `Pos`, `API_VERSION`, `api_version()`, `ApiError` | `appeng.api.stacks.*`, `appeng.api.config.Actionable`, `FuzzyMode` |
| 1 `storage` | `GridStatus`, `Energy`, `grid_status`, `list`, `amount_of`, `insert`, `extract`, `energy`, `extract_energy`, `inject_energy`, `key_of_stack`, `stack_of_key`, `key_to_string`, `key_from_string` | `IStorageService`, `MEStorage`, `StorageHelper`, `IEnergyService`, `AEItemKey`, `AEKey.toTagGeneric` |
| 2 `crafting` | `CraftingLink`, `Requester`, `JobState`, `is_craftable`, `craftables`, `is_requesting`, `request`, `status`, `cancel`, `links_of`, `take_ended` | `ICraftingService`, `ICraftingRequester`, `ICraftingLink` |
| 3 `keys` | `KeyTypeSpec`, `KeyBridge`, `register_key_type`, `key_type`, `key_types`, `spec_of`, `key` | `AEKeyType`, `AEKeyTypes`, `StackImportStrategy`/`StackExportStrategy`/`ExternalStorageStrategy`, `AEKeyRendering` |
| 4 `hosts` | `HostKind`, `HostSpec`, `register_host`, `host_slots`, `CellStatus`, `CellInventory`, `CellHandler`, `basic_cell`, `register_cell_handler`, `CpuRole`, `ClusterRule`, `register_cpu_block`, `register_cluster_rule`, `PatternExtension`, `register_pattern_extension` | `PatternProviderLogicHost`, `InterfaceLogicHost`, `PartItem`, `Upgrades`, `ICellHandler`, `StorageCell`, `ICraftingUnitType`, `CraftingCPUCalculator`, `IPatternDetailsDecoder` |
| 5 `device` | `DeviceNode`, `report_device_node`, `remove_device_node`, `device_status` | `GridHelper.createManagedNode`, `IManagedGridNode`, `GridFlags.REQUIRE_CHANNEL` |
| 6 `menu` | `PROVIDER_*` ids, `key_name`, `draw_key`, `slot_amount`, `fit_text`, `translate`, `side_panel`, `state_button`, `slot_accepts`, `open_host_screen` | `AEBaseScreen`, `StackSizeRenderer`, `UpgradesPanel`, `SettingToggleButton`, `AppEngSlot`, `MenuOpener` |

How an addon uses it, as an optional or required dependency: it names `ae2 = { version = "^15.4.17" }` (the first
release with the seams), and it calls `ae2::api::…` from its hooks. It registers in its `register` hook (key types,
hosts, CPU blocks, cell handlers, pattern extensions), and does the rest at runtime from its block entity ticks.

## 6. Limits and findings (recorded, not acted on)

- **Cable bus slot limit.** A cable bus side holds 18 slots (`src/bus.rs:24`), and a side's slot index is saved as
  `side * 18 + i`. Pattern provider and interface **parts** are therefore capped at 9 slots. ExtendedAE's extended
  pattern provider part (36 slots) needs a cable bus layout change with a save migration. That is a core change,
  outside the seams. See **D-1**.
- **One job per CPU.** `CraftingCpu` runs one job (`src/execution.rs:254`). AdvancedAE's quantum computer runs
  several jobs at once. `CpuRole` and `ClusterRule` cover its shape, size and threads, not parallel jobs. See
  **D-2**.
- **Storage bus over registered key types** is not hooked. `ExtStore`/`ext_cache` only cache items and fluids
  (`src/parts.rs:943-1000`, `src/ext_cache.rs`). See **D-3**.
- **Terminal type filter.** The terminal's items/fluids filter (`src/screens.rs:731-734`) shows registered types
  only under "all". A per-type filter is UI work for the addon slice.
- **Removing an addon** drops its keys from cells on the next save. Java does the same: an unknown `AEKeyType` reads
  as null.

## 7. Open decisions for the owner (recommended option first)

- **D-1 Cable-bus parts with more than 9 slots.** (a) Keep parts at 9 or fewer in the seams. ExtendedAE's 36-slot
  provider part ships as a block only until a later core node migrates the cable bus layout. (b) Widen the cable
  bus to N slots per side now, with a save migration for Joeypc6's worlds. That breaks "behaviour unchanged" for
  saves.
- **D-2 Quantum computer parallel jobs.** (a) Ship the quantum computer as a large single-job CPU through
  `CpuRole`/`ClusterRule`, and list parallel jobs as a **missing** PARITY row for AdvancedAE. (b) Add a multi-job CPU
  seam now: `CraftingCpu` gets job slots, which changes `execution.rs` and `autocraft.rs`'s CPU tables.
- **D-3 Storage bus for registered key types.** (a) Defer it to the Applied Mekanistics slice (`amk1`), with a
  follow-up seam that extends `ext_cache`'s `Slots` trait to a bridge-backed slot view. (b) Add it to
  `s0-seam-hooks` now, which adds a third cache kind in `parts.rs`/`ext_cache.rs`.

## 8. What `s0-ingame` checks (probe test mod)

A probe mod that depends on the fork and calls every seam:

1. **Storage.** Insert and extract an item and a fluid at a terminal's position. Amounts match the terminal; power
   drops by the transfer cost.
2. **Crafting.** Request a craftable key from a probe block. `status` goes Running → Done. `take_ended` gives it
   once. `cancel` on a long job gives Cancelled, and the CPU's items return.
3. **Keys.** Register `probe:gas` with a bridge on a probe tank. A provider pushes it, the import and export buses
   move it, and the terminal shows its icon and name. After save and reload the key is still in its cell.
4. **Hosts.** A 9-slot provider variant opens AE2's screen and crafts. A 36-slot block variant with its own menu
   holds 36 patterns. A 4× export bus moves 4× per run. An infinity cell handler lists its key. A probe CPU storage
   block of 1M bytes forms a CPU, and a cluster rule refuses a probe shape. A directional pattern pushes an input
   into the named face.
5. **Device.** A probe device node takes a channel (a 9th device on a controller-less grid is refused), and its
   `device_status` follows the grid.
6. **Menu.** The probe's own screen draws keys and amounts as AE2 does.
7. **Regression.** AE2's own stage tests and PARITY rows are unchanged, and a world saved before the seams loads
   with identical cells and CPUs.

## 9. Amendment mr2 (API 1.1)

Additions for ME Requester's terminal (`docs/addons/merequester/slices/mr2.md` §4.1). `API_VERSION` is `(1, 1)`.
With nothing registered AE2 behaves as before.

| Seam | Item | AE2 15.4 Java |
|---|---|---|
| `hosts` | `HostKind::TerminalPart` | `appeng.parts.reporting.AbstractDisplayPart` |
| `hosts` | `PartUseFn`, `register_part_use` | `appeng.api.parts.IPart.onUseWithoutItem`, `appeng.menu.MenuOpener.open` |
| `device` | `same_grid` | `appeng.api.networking.IGridNode.getGrid` |
| `device` | `node_block` | `appeng.api.parts.IPartHost.getPart`, `appeng.api.networking.IGridNode.getOwner` |
| `menu` | `ServerTickFn`, `register_server_tick` | `appeng.menu.AEBaseMenu.broadcastChanges` |
| `menu` | `ScreenScrollFn`, `register_screen_scroll` | `appeng.client.gui.AEBaseScreen.mouseScrolled` |

- A `TerminalPart` runs as `ae2:pattern_access_terminal`'s node and takes no `HostSpec.menu`. `register_host`
  registers both its flat part block and its cable bus placement, and declares no storage.
- `register_part_use` refuses an id that is not a registered `TerminalPart`. AE2 calls the function from
  `bus::use_cell` and `devices::use_block` when the player is not sneaking, and predicts the click as taken.
- `PROTOCOL` is `ae2-mp-1`.
- In-fork only (`pub(crate)`): `device::custom_name_of`, the block entity NBT's anvil name
  (`appeng.blockentity.AEBaseBlockEntity.hasCustomName`).

## 10. Amendment aae1 (API 1.2)

Additions for AdvancedAE's Reaction Chamber (`docs/addons/advanced_ae/slices/aae1.md` §2.1). `API_VERSION` is
`(1, 2)`. With nothing registered AE2 behaves as before.

| Seam | Item | AE2 15.4 Java |
|---|---|---|
| `storage` | `ae_per_fe` | `appeng.core.AEConfig.getPowerRatios` (one FE's worth in AE) |
| `storage` | `power_usage_multiplier` | `appeng.api.config.PowerMultiplier.CONFIG` (`AEConfig` `PowerRatios.UsageMultiplier`) |
| `storage` | `idle_power` | `appeng.api.networking.energy.IEnergyService.getIdlePowerUsage` |

- `ae_per_fe` is `PowerRatios.TechReborn`, the ratio Sunrise's FE faces use. Its default is 2.0.
- `power_usage_multiplier` multiplies every AE a machine asks for. Its default is 1.0.
- `idle_power` is the AE a tick the grid at the position draws idle (its nodes and its channels), its power group's
  other grids and its parts in other levels included, as of the last rebuild. It is raw (the multiplier is not
  applied), as AE2's is. None off a grid.

## 11. Amendment aae2 (API 1.3)

Additions for AdvancedAE's Quantum Infusion fluid (`docs/addons/advanced_ae/slices/aae2.md` §2). `API_VERSION` is
`(1, 3)`. With nothing registered AE2 behaves as before.

| Seam | Item | NeoForge |
|---|---|---|
| `fluids` | `register_fluid_model` | `RegisterFluidModelsEvent` (`IClientFluidTypeExtensions.getStillTexture`, `getFlowingTexture`, `getOverlayTexture`) |

- `register_fluid_model` adds a `FluidModel` for an addon's world fluid, or replaces the one already registered for
  the same `fluid`. Call it from `register`; AE2 hands every registered model to `register_fluid_models`, which
  applies from the next client resource load.

## 12. Amendment eae3 (API 1.3)

Additions for ExtendedAE's specialized buses (`docs/addons/extendedae/slices/eae3.md` §3.1). `API_VERSION` is
`(1, 3)`. With nothing registered AE2 behaves as before: every hook answers AE2's current value.

| Seam | Item | AE2 15.4 Java |
|---|---|---|
| `hosts` | `HostKind::StorageBus`, `LevelEmitter`, `FormationPlane` | `appeng.parts.storagebus.StorageBusPart`, `appeng.parts.automation.StorageLevelEmitterPart`, `appeng.parts.automation.FormationPlanePart` |
| `hosts` | `BusLogic`, `register_bus_logic` | `appeng.parts.automation.ExportBusPart.doBusWork`, `appeng.parts.automation.AbstractLevelEmitterPart.isLevelEmitterOn` |
| `hosts` | `KeyRule` | `appeng.api.storage.cells.IPartitionList`, `appeng.me.storage.MEInventoryHandler.isPreferredStorageFor` |
| `hosts` | `ExportStep` | `appeng.parts.automation.ExportBusPart.doBusWork` |
| `hosts` | `PartView` | the part fields its tick reads |
| `menu` | `send_part_setting`, `client_part_setting` | `appeng.menu.implementations.StorageBusMenu` (a text setting the screen writes on close) |
| `menu` | `client_screen_data` | `appeng.menu.AEBaseMenu` data slots |
| `menu` | `PART_*` button ids | `appeng.client.gui.widgets.SettingToggleButton` of AE2's part screens |

- The three new kinds are parts, have no block of their own, and take no slots. Their AE2 bases are
  `ae2:storage_bus`, `ae2:level_emitter` and `ae2:formation_plane`. A `FormationPlane` opens the storage bus menu.
- `register_bus_logic` gives a registered host of kind `StorageBus`, `ExportBus`, `LevelEmitter` or `FormationPlane`
  its `BusLogic`. It refuses an unregistered id, any other kind (an `ImportBus` too) and a second, different logic. The
  same logic again is Ok. Every `BusLogic` method defaults to AE2's behaviour.
- A part's own saved state is a setting: an `x:<key>` string tag in its NBT, written only through
  `send_part_setting`. The server writes it when the key is in `BusLogic::settings`, the value is at most 256 bytes and
  it has no newline. AE2's parts never carry an `x:` key. `client_part_setting` reads what the server last streamed.
- `PartView` reads a part's settings, its open config cells (with amounts), the cards that count and AE2's own
  setting numbers (`flag`). It is read only.
- `PART_REDSTONE`, `PART_SCHEDULE`, `PART_CRAFT_ONLY`, `PART_FUZZY`, `PART_CLEAR`, `PART_PARTITION`, `PART_REPORT`,
  `PART_EXTRACT_FILTER`, `PART_ACCESS`, `PART_EMIT_MODE`, `PART_PLACE` and `PART_BACK` are AE2's part screen button ids
  as the server reads them.
- In-fork only (`pub(crate)`): `hosts::{bus_logic, part_view, setting_declared}`, which AE2's part code calls.
  `eae3-core-bus`, `eae3-core-plane` and `eae3-core-screens` wire them in; until then the three stubs
  `planes::active_plane_tick`, `part_screens::client_setting` and `craft_screens::screen_data` answer AE2's value.

## 12. Amendment eae3b (API 1.4)

Additions for ExtendedAE's extended machines (`docs/addons/extendedae/slices/eae3b.md` §4). `API_VERSION` is `(1, 4)`.
With nothing registered AE2 behaves as before: every hook answers AE2's current value (a drive has 10 slots, an IO port
3 cards and 256 to 2,048 items a tick, the assembler one job at AE2's pace, the crank fills to 1,600).

| Seam | Item | AE2 15.4 Java |
|---|---|---|
| `hosts` | `HostKind::Drive { slots }` | `appeng.blockentity.storage.DriveBlockEntity` (`getCellCount`) |
| `hosts` | `HostKind::IoPort { card_slots, budget }` | `appeng.blockentity.storage.IOPortBlockEntity` (`Upgrades.add`, `tickingRequest`) |
| `hosts` | `HostKind::MolecularAssembler { threads, speed }` | `appeng.blockentity.crafting.MolecularAssemblerBlockEntity` |
| `hosts` | `CraftingMachine`, `PushedPattern`, `register_crafting_machine` | `appeng.api.crafting.ICraftingMachine` (`acceptsPlans`, `pushPattern`) |
| `hosts` | `register_crank_target` | `appeng.api.implementations.blockentities.ICrankable` |
| `machines` | `inscriber_recipe`, `inscriber_accepts`, `inscriber_speed`, `InscriberSlot`, `InscriberResult` | `appeng.recipes.handlers.InscriberRecipes`, `InscriberBlockEntity` (`BaseFilter.allowInsert`, speed factor) |
| `machines` | `charger_result`, `item_charge`, `set_item_charge`, `charger_charge_rate` | `appeng.blockentity.misc.ChargerRecipes`, `appeng.api.implementations.items.IAEItemPowerStorage`, `AEConfig.chargerChargeRate` |
| `menu` | `IO_PORT_DIRECTION`, `IO_PORT_FULLNESS`, `IO_PORT_REDSTONE` | `appeng.client.gui.implementations.IOPortScreen` toolbar buttons |
| `menu` | `AssemblerJobView`, `client_assembler_jobs` | `appeng.client.gui.implementations.MolecularAssemblerScreen` |

- The three new kinds are blocks, take no part form, and have AE2 bases `ae2:drive`, `ae2:io_port` and
  `ae2:molecular_assembler` (also their base menus). `host_slots` still answers only providers and interfaces.
- Validation, by `register_host`: a `Drive` has 10 or 20 slots (a multiple of 10 in `10..=20`); an `IoPort` has
  `card_slots` in `1..=5` and a `budget` that is positive and never falls; a `MolecularAssembler` has `threads` in
  `1..=8` and `speed` at least 1. Any value other than AE2's (10 slots; 3 cards and `[256, 512, 1024, 2048, 2048,
  2048]`; 1 thread at speed 1) needs `with_menu`, as a provider with other than 9 slots does.
- An `IoPort`'s `budget` is the items a tick by acceleration cards installed, 0 to 5. A `MolecularAssembler` at `speed` s
  progresses `s` times AE2's per-tick bonus and pays `s` times its AE (AE2's tables fall out at speed 1).
- `register_crafting_machine(block, machine)` makes an addon block entity a target a pattern provider beside it pushes a
  processing pattern into as a whole (`accepts`, then `push` with the side facing the provider), instead of inserting
  the inputs through capabilities. It refuses an empty or `ae2:` id and a second, different machine; the same machine
  again is Ok.
- `register_crank_target(block, max)` lets a crank turn the block from any side but its front (its `facing`
  property), adding AE to `internalCurrentPower` up to `max`. It refuses an empty or `ae2:` id, a `max` that is not
  finite and positive, and a second, different `max`.
- `machines` is read only. `inscriber_recipe(host, top, middle, bottom)` is AE2's recipe match for the three slots
  (the presses go either way up; a Name Press names the middle item) and its `press` flag says both presses are used
  up. `inscriber_accepts` is the slot filter, with `held` in the order top, middle, bottom. `item_charge` answers
  stored AE, capacity and charge rate a tick for a chargeable stack; `set_item_charge` clamps to the capacity.
- `client_assembler_jobs` lists the open variant's threads by index (`None`: idle), each with its pattern, its filled
  grid cells and its progress in percent. Client side.
- In-fork only (`pub(crate)`): `hosts::{drive_slots, io_port_spec, assembler_spec, crafting_machine, crank_max}`, which
  AE2's code calls. The seam lane rebases the drive, comparator, priority, wrench, toolbox, effects, crank and screen
  sites on `base_of`; `eae3b-core-drive`, `eae3b-core-io-port` and `eae3b-core-assembler` do the machines' own logic,
  and until then `io_port_spec`, `assembler_spec` and `crafting_machine` are not read.

## 13. Amendment aae3 (API 1.4)

Additions for AdvancedAE's pattern providers and directional processing pattern
(`docs/addons/advanced_ae/slices/aae3.md` §2). `API_VERSION` is `(1, 4)`. With nothing registered AE2 behaves as
before.

| Seam | Item | Java |
|---|---|---|
| `hosts` | `HostSpec::advanced`, `HostSpec::with_advanced_logic` | AdvancedAE `AdvPatternProviderLogic` |
| `hosts` | `pattern_lists`, `retag_pattern` | `appeng.api.crafting.PatternDetailsHelper`, `AEProcessingPattern.getSparseInputs` |
| `hosts` | `pattern_tooltip`, `register_pattern_look` | `appeng.crafting.pattern.EncodedPatternItem.appendHoverText`, `EncodedPatternBakedModel` |
| `hosts` | `PatternExtension::reencode` (defaulted) | `appeng.menu.me.items.PatternEncodingTermMenu.encodeProcessingPattern` |
| `menu` | `PROVIDER_FILTERED_IMPORT` | AdvancedAE `AAESettings.FILTERED_IMPORT` |
| `menu` | `client_screen_data` | `AbstractContainerMenu.dataSlots` as the screen reads them (`MenuScreens`, client side) |

- Only a provider registered `with_advanced_logic` asks `PatternExtension::input_face`. AE2's providers and other
  variants push an extension's pattern as a plain processing pattern. This replaces §3.5's "every provider asks".
- An advanced provider tries the pattern's faces first and, if an input is refused there, puts all inputs into the
  touching face of the same machine. Leftovers keep their face; a face with no handler gets the touching face.
- A saved send-list line is `<n> <key>`, followed by the face's name only when it is not the touching face.
- `menu::client_screen_data() -> Vec<i32>` returns the open part or host screen's menu data slots as last drawn (a
  provider's Filtered Import is slot 4). Client side; it keeps the last draw's slots after the screen closes.
- Filtered Import covers item returns. Fluid return tanks are not filtered: the SDK has no tank admission hook.
- AE2 adds its pattern tooltip lines to its own patterns only. An extension's item draws its own, with
  `pattern_tooltip` for AE2's lines.

## 13. Amendment aae4 (API 1.5)

Additions for AdvancedAE's Quantum Computer (`docs/addons/advanced_ae/slices/aae4.md` §2). `API_VERSION` is
`(1, 5)`. With nothing registered AE2 behaves as before.

| Seam | Item | AE2 15.4 Java |
|---|---|---|
| `hosts` | `CpuCapacity`, `ClusterRule::capacity` (defaulted) | `appeng.api.networking.crafting.ICraftingCPU.getAvailableStorage`, `getCoProcessors` |

- `ClusterRule::capacity` gives a cluster its bytes and co-processors in place of the sum of its blocks' `CpuRole`s.
  It is asked only for a cluster `valid` accepted. None, the default, keeps the sum.
- Crafting blocks join one cluster, and share its one channel, only within one family
  (`appeng.me.cluster.MBCalculator.isValidBlockEntity`): the first registered rule that `owns` the block, or AE2's own
  family for a block no rule owns. A rule must therefore own every block of its multiblock. This replaces judging a
  mixed cluster by the rule.
- `register_cpu_block` also declares the block's CPU container (menu `ae2:crafting_cpu`), so a formed addon CPU opens
  AE2's CPU screen.

## 14. Amendment aae5 (API 1.6)

Additions for AdvancedAE's Quantum Armor (`docs/addons/advanced_ae/slices/aae5.md` §2). `API_VERSION` is `(1, 6)`.
With nothing registered AE2 behaves as before.

| Seam | Item | Java |
|---|---|---|
| `player` | `PlayerHooks`, `register_player_hooks` | NeoForge `PlayerTickEvent.Pre`, `ClientTickEvent.Post`, `MovementInputUpdateEvent`, `ItemAttributeModifierEvent`, `LivingEvent.LivingJumpEvent`, `LivingFallEvent`, `LivingIncomingDamageEvent`, `LivingDamageEvent.Pre`, `LivingBreatheEvent`, `PlayerEvent.BreakSpeed`, `EntityRenderersEvent.AddLayers` |
| `wireless` | `register_linkable` | `appeng.api.features.GridLinkables.register`, `IGridLinkableHandler` |
| `wireless` | `link_of`, `LinkedNode`, `linked_node` | `appeng.items.tools.powered.WirelessTerminalItem.getLinkedGrid` |
| `wireless` | `linked_list`, `linked_insert`, `linked_extract`, `linked_inject_energy`, `linked_extract_energy`, `linked_is_craftable` | `MEStorage`, `IEnergyService`, `ICraftingService.isCraftable` of that grid |
| `menu` | `open_item_cell_workbench` | `appeng.menu.implementations.CellWorkbenchMenu` on an `ItemMenuHost` |
| `menu` | `open_craft_amount` | `appeng.menu.me.crafting.CraftAmountMenu.open` with `MenuLocators.forInventorySlot` |
| `storage` | `register_powered_item`, `item_power`, `set_item_power` | `appeng.items.tools.powered.powersink.AEBasePoweredItem`, `appeng.api.implementations.items.IAEItemPowerStorage` |

- Player hooks run for every registered listener in registration order, after AE2's own handling. A listener that
  sets `cancelled` ends the event: later listeners are not asked.
- `linked_node` answers only for a loaded level with an access point on a grid. It checks no range or booster rule;
  those are the item's own.
- `open_item_cell_workbench` and `open_craft_amount` take a slot in `ItemPlace::PlayerSlot`'s numbers. Call them from
  a server tick: a payload handler cannot read the player's slots.
- The portable workbench keeps its cell, cards and config in the host item's custom data (`ae2:workbench`). It takes
  an armor slot (100..=103) as well as an inventory slot.
- The craft amount and confirm screens opened by `open_craft_amount` work on the linked grid in any loaded level and
  return to no screen.
- A registered powered item's capacity is the one given: Energy Cards do not raise it. Its bar is AE2's, always shown.
  Ids in the `ae2` namespace are refused.

## 13. Amendment eae3c (API 1.5)

Additions for ExtendedAE's assembler matrix (`docs/addons/extendedae/slices/eae3c.md` §3.2). `API_VERSION` is
`(1, 5)`. With nothing registered AE2 behaves as before: no block is a matrix block, no matrix forms and the pattern
scan, assembler pushes and access terminal answer AE2's current value.

| Seam | Item | AE2 15.4 Java |
|---|---|---|
| `hosts` | `MatrixRole`, `register_matrix_block` | `appeng.me.cluster.IAEMultiBlock`, `appeng.api.networking.crafting.ICraftingProvider` |
| `hosts` | `MatrixRule`, `register_matrix_rule` | `appeng.me.cluster.MBCalculator`, `appeng.api.networking.GridFlags.MULTIBLOCK` |
| `menu` | `MatrixView`, `client_matrix_view`, `matrix_slot_button` | `appeng.menu.AEBaseMenu` over a block's many slots (`PatternAccessTermMenu` is the nearest AE2 model) |
| `menu` | `MATRIX_CANCEL`, `MATRIX_SHOW` | the toolbar's buttons of the addon's own screen |

- A matrix is a core multiblock kind with an addon-supplied rule, as the quantum computer's `ClusterRule` but its own
  registry: a matrix block is a grid device, never a crafting CPU. The core forms the matrix (face-connected blocks of
  one rule, at most `max_edge` long on each axis, then `valid`), gives it one channel and no grid sides until it forms.
- `MatrixRole` is `Casing` (frame, wall, glass), `Pattern { slots }` (a pattern core), `Crafter { threads }` (a craft
  core) or `Speed`.
- `register_matrix_block(r, block, role, idle_power)` refuses an empty or `ae2:` id, an id already a host or CPU
  block (either order), `Pattern { slots }` outside `1..=36`, `Crafter { threads }` outside `1..=8`, an idle power that
  is not finite and at least 0, a block a second rule owns, and a second, different role or idle power. The same call
  again is Ok.
- `register_matrix_rule(r, rule)` registers `rule.menu()` and refuses a `max_edge` outside `3..=17`, an empty menu, a
  `pace(n)` for any `n` in `0..=4096` with more than 5 cards or a speed outside `1..=8`, and a rule that owns a matrix
  block another rule owns. The same rule again is Ok. Register the rule before its blocks.
- `MatrixRule::pace(speed_cores)` is the AE2 acceleration cards (0 to 5) and speed multiplier the matrix's crafts run
  at, as a `MolecularAssembler { speed }` host does (`speed` times AE2's per-tick bonus and AE).
- `MatrixView` is what the open menu last received: each pattern core's slots in position order (a core's `group` is
  its block id), the busy craft threads over all craft cores, and whether the cores show in pattern access terminals.
  `matrix_slot_button(core, slot, click)` is a slot click as `pattern_slot_button` is, with `core` an index in
  `MatrixView::cores`. `MATRIX_CANCEL` stops every craft core's jobs and returns their ingredients; `MATRIX_SHOW`
  toggles the show-in-terminal setting.
- In-fork only (`pub(crate)`): `hosts::{matrix_role, matrix_rule}`, `net::matrix_of` and `autocraft::{matrix_running,
  matrix_cancel}`, plus `matrix::{Matrix, assembler_pattern, ...}`. `eae3c-core-net`, `eae3c-core-autocraft`,
  `eae3c-core-access` and `eae3c-core-matrix` wire them in; until then `net::matrix_of` answers `None`, `matrix_running`
  0 and `matrix_cancel` and the matrix menu's server side do nothing.
- Button ids: the matrix's `MATRIX_CANCEL` and `MATRIX_SHOW` are `ENC | 80` and `ENC | 81` (the spec's `ENC | 70` and
  `71` fall inside `PP_PRIORITY..PP_PRIORITY + 8`).

## 14. Amendment eae3d (API 1.6)

Additions for ExtendedAE's wireless connectors, tools, terminals and oversize interface
(`docs/addons/extendedae/slices/eae3d.md` §3). `API_VERSION` is `(1, 6)`. With nothing registered AE2 behaves as before:
no grid links, the crafting terminal's 16 slots and AE2's screen, AE2's wireless kinds, an interface's 64 per item and
4,000 mB.

| Seam | Item | AE2 15.4 Java |
|---|---|---|
| `device` | `report_grid_link`, `remove_grid_link`, `grid_link_up` | `appeng.api.networking.GridHelper.createConnection`, `appeng.api.networking.IGridConnection` |
| `hosts` | `HostKind::CraftingTerminal` | `appeng.parts.reporting.CraftingTerminalPart` |
| `hosts` | `TerminalModes`, `register_terminal_modes` | `appeng.menu.me.items.CraftingTermMenu` (its grid and result slot) |
| `hosts` | `ItemHostSpec`, `register_item_host` | `appeng.items.tools.powered.WirelessTerminalItem`, `appeng.api.features.GridLinkables` |
| `hosts` | `HostSpec::with_stack_multiplier` | `appeng.helpers.InterfaceLogic` (`GenericStackInv.setCapacity`) |
| `hosts` | `PackedPart`, `take_part`, `put_part` | `appeng.api.parts.IPartHost` (`removePart`, `addPart`), `IPart.writeToNBT` |
| `crafting` | `PatternMode`, `PatternCells`, `pattern_cells`, `encode_pattern` | `appeng.api.crafting.PatternDetailsHelper` |
| `menu` | `client_terminal_mode`, `client_terminal_choices`, `TERMINAL_MODE_BASE`, `send_terminal_choice` | `appeng.menu.AEBaseMenu` data of the addon's modes |

- A grid link joins two reported nodes of one level. It is reported every server tick, as nodes are, and leaves 40 ticks
  after its last report or at once on `remove_grid_link`. `(a, b)` and `(b, a)` are one link; `a == b` does nothing.
- `CraftingTerminal` is a part with a flat block form, `ae2:crafting_terminal`'s storage, node and base menu. It takes
  AE2's menu or one of its own.
- `register_terminal_modes` takes only a registered `CraftingTerminal` id and one value an id. `grid` is the nine grid
  stacks; `inputs(mode)` numbers them 1..=9, so number `n` is `grid[n - 1]`. `result` and `take` get the part's
  `stonecuttingRecipe` (`selected`) and `itemName` (`name`). Mode 0 is AE2's crafting and is never asked.
- A terminal with modes declares the part settings `craftingMode`, `stonecuttingRecipe` and `itemName`.
- `ItemHostSpec.terminal` is what the item shows: with base `ae2:wireless_crafting_terminal`, `ae2:crafting_terminal` or
  a `CraftingTerminal` host (its modes apply); with base `ae2:wireless_terminal`, `ae2:terminal` or a
  `PatternAccessTerminal` host. Register that host first. Any other base or pair, an `ae2:` id, an empty menu and a
  second, different spec are refused.
- `with_stack_multiplier(m)` is for `HostKind::Interface` only (not `InterfacePart`); `m` is at least 1.
- `take_part` and `put_part` move a cable bus part with its NBT and its side's slots, without drops.
- `pattern_cells` reads only AE2's four encoded patterns (an addon's pattern item answers None). `encode_pattern`
  refuses a cell the mode does not have and an amount below 1.
- In-fork only (`pub(crate)`): `hosts::{terminal_modes, item_host, stack_multiplier, base_menu}`. The seam lane leaves
  stubs that answer AE2's value in `net::{report_link, remove_link, link_up}`, `bus::{take_part, put_part}`,
  `wireless::register_item_host` and `screens::{client_terminal_mode, client_terminal_choices}`; `eae3d-core-net`,
  `-bus`, `-wireless`, `-terminal` and `-iface` fill them in.

## 15. Amendment aae6 (API 1.7)

Additions for AdvancedAE's buses, Throughput Monitor, Quantum Crafter and vanilla worn model
(`docs/addons/advanced_ae/slices/aae6.md` §2). `API_VERSION` is `(1, 7)`. With nothing registered AE2 behaves as
before: the export run keeps its step list, no part is a registered monitor, a bus has AE2's five upgrade slots and no
item extension is attached.

| Seam | Item | Java |
|---|---|---|
| `hosts` | `ExportStep::Stock { key, target }` | `appeng.parts.automation.ExportBusPart.doBusWork`, `StockExportBusPart.getCurrentStock` of AdvancedAE |
| `hosts` | `ImportStep`, `BusLogic::import_steps` | `appeng.parts.automation.ImportBusPart.doBusWork`, `ImportExportBusPart`, `AdvancedIOBusPart` of AdvancedAE |
| `hosts` | `HostSpec::with_card_slots` | `appeng.api.parts.UpgradeablePart` (`getUpgradeSlots`), `appeng.api.upgrades.IUpgradeInventory` |
| `hosts` | `HostKind::StorageMonitor`, `MonitorView`, `MonitorLogic`, `register_monitor_logic` | `appeng.parts.reporting.StorageMonitorPart`, `AbstractMonitorPart` (`onPartActivate`, `renderDynamic`) |
| `crafting` | `PatternView`, `PatternInputView`, `decode_pattern` | `appeng.api.crafting.PatternDetailsHelper.decodePattern`, `IPatternDetails`, `IInput` |
| `player` | `PlayerHooks::client_item_extensions` | NeoForge `RegisterClientExtensionsEvent` (`IClientItemExtensions`) |

- `ExportStep::Stock { key, target }` moves up to `target` minus what the container in front holds of `key` (item,
  fluid and registered readers), within the run's operations. With a Crafting Card and nothing moved it asks for that
  deficit, capped by what the container takes; "craft only" only asks. A stock at or over `target` moves nothing.
- `BusLogic::import_steps` (export bus hosts) answers the import pass that follows the export run in the same tick; `None`
  is no pass. Steps run in order. `Excess { key, keep }` imports only `key` (fuzzy per the part's Fuzzy Card), at most
  what the container holds above `keep`, and spends the pass's operations (the run's, by speed). `Filter` runs only if
  operations remain (`spent < per`), imports through the inverted part config (everything excluded by the export filter,
  or everything when the config is empty), and uses a fresh full budget, as AdvancedIOBusPart does. Both passes count
  toward the part's tick rate.
- `HostSpec::with_card_slots(n)` is for buses (import, export, storage, formation plane) only, `n` in `1..=8`; other
  than AE2's 5 it needs a custom menu. The slots are 0..n of the part's menu, with the slot rules and `PartView::cards`
  as AE2's. Cards beyond a part's `extra_cards` limits stay refused.
- `HostKind::StorageMonitor` takes no menu: a use configures and locks as `ae2:storage_monitor`, it draws the item and the
  amount, and it is hosted on a cable bus. `MonitorLogic` is registered per id (the same logic again is Ok, another is
  refused). Its `own` compound is saved in the part's data and synced to clients. `tick` runs every 10 ticks after AE2's
  amount read, also while inactive. `use_with` runs for a main-hand use of an active monitor before AE2's handling and
  before the sneak lock (`held` is empty for an empty hand); true takes the use. `line` is a client second line under
  the amount: with one, the item and amount are drawn 0.05 higher.
- `decode_pattern` answers AE2's four patterns and registered extensions' items; `crafting` is true for
  `ae2:crafting_pattern`. Inputs keep their possible keys (the encoded one first), multiplier, remainders and the
  substitution flag, unlike `hosts::pattern_lists`.
- `client_item_extensions` is called at resource load on the client with the registrar; listeners run in registration
  order. An addon registers its `ClientItemExtensions` there, as AE2 does for nothing itself.
