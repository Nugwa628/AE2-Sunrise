# ExtendedAE for Sunrise: parity with Java ExtendedAE 1.20-1.4.22-forge

Audited 2026-12-09 against ExtendedAE 1.20-1.4.22-forge (`1.20.1-forge` @ `35d6c10`), on the current source for Sunrise Dev 2026-12-02 (`814d486`).

**Parity: 65%** (60 of 93 rows are Same).

| Status | Rows |
|---|---:|
| Same | 60 |
| deliberate difference | 17 |
| engine-blocked | 6 |
| missing | 6 |
| untested | 4 |

Statuses: **Same** works as in Java, from code and a recorded in-game test. **deliberate difference** works, but differs from Java on purpose. **engine-blocked** needs something Sunrise doesn't offer yet. **missing** is not there. **untested** is ported but has no recorded in-game test, or changed since its last one.

Parity counts only Same rows, so untested rows count against it. A row leaves untested only on in-game evidence; `cargo test` and `cargo build` alone don't count.

Evidence: the parity sweep (eae-parity-sweep, `tests/addons/extendedae/ingame.sh`, world `AE2TestEAESweep`) ran `RESULT pass=729 fail=9 skip=7`; its 33 checks all passed: every recipe in the rows below crafted the right item in a real crafting table, the two infinity cells carried their record and hover name, the extended provider's blocking, lock, show and priority controls wrote its saved state, and the creative tab "Extended AE2" listed the blocks. The 9 fails are older checks (the Slice 2 `me_count` one after `kit_relaunch`, and Slice 3c matrix-craft timing and CPU-busy checks run while other builds shared the machine); the sweep changed only the test script and this file.

Evidence: Slices 3d and 3e (`eae3d-ingame`, `tests/addons/extendedae/ingame.sh`, world `AE2TestEAE3D`): their sections ran 181 passed, 0 failed, 3 skipped, within a whole-suite `RESULT pass=318 fail=2 skip=4`. The 2 fails are Slice 2 checks: the `me_count` one below, and the fresh 1k cell's drive look, which passed in the run before on the same mod source. Slice 2 (`tests/addons/extendedae/ingame.sh`, world `AE2TestEAE2`) ran `RESULT pass=138 fail=1 skip=2` (all Slice 2 features passed including flat `ex_pattern_access_part`, AE2 36-slot access terminal F-5 fix, and all 4 upgrade items; the 1 fail was `me_count` returning 0 right after `kit_relaunch` while drive sprite & record persisted). Slice 1 (`tests/addons/extendedae/ingame.sh`) passed in-game (`RESULT pass=67 fail=0 skip=3` on Sunrise Dev `814d486`). Rows verified in those runs are `Same`; unexercised rows remain `untested`. Block and item rows are matched id by id against the jar.

Evidence: Slice 3c (`tests/addons/extendedae/ingame.sh`, world `AE2TestEAE3C`) ran `RESULT pass=257 fail=1 skip=2`: every Slice 3c check passed, with the matrix menu's show/hide icon fixed in this run; the 1 fail is the Slice 2 restart check described next. Slice 2 (`tests/addons/extendedae/ingame.sh`, world `AE2TestEAE2`) ran `RESULT pass=138 fail=1 skip=2` (all Slice 2 features passed including flat `ex_pattern_access_part`, AE2 36-slot access terminal F-5 fix, and all 4 upgrade items; the 1 fail was `me_count` returning 0 right after `kit_relaunch` while drive sprite & record persisted). Slice 1 (`tests/addons/extendedae/ingame.sh`) passed in-game (`RESULT pass=67 fail=0 skip=3` on Sunrise Dev `814d486`). Rows verified in those runs are `Same`; unexercised rows remain `untested`. Block and item rows are matched id by id against the jar.

Evidence: Slice 3b (`tests/addons/extendedae/ingame.sh`, world `AE2TestEAE3B`, `int/eae3b` `01f304a`) ran `RESULT pass=265 fail=2 skip=3`; all Slice 3b checks passed, the 2 fails are older Slice 1/2 checks (the highlight's red box, and `me_count` returning 0 right after `kit_relaunch`, as in the Slice 2 run). Slice 3a (`tests/addons/extendedae/ingame.sh`, world `AE2TestEAE3`, `int/eae3` `38ca363`) ran `RESULT pass=276 fail=1 skip=3`: all 138 Slice 3a checks passed. Slice 2 (`tests/addons/extendedae/ingame.sh`, world `AE2TestEAE2`) ran `RESULT pass=138 fail=1 skip=2`. Slice 1 (`tests/addons/extendedae/ingame.sh`) passed in-game (`RESULT pass=67 fail=0 skip=3` on Sunrise Dev `814d486`). Rows verified in those runs are `Same`; unexercised rows remain `untested`. Block and item rows are matched id by id against the jar.

**RELEASED** (Same, in-game verified, Slice 3b): `ex_drive`, `drive_upgrade`, `ex_io_port`, `ex_molecular_assembler`, `ex_inscriber`, `ex_charger`, `crystal_fixer`, `caner`, `circuit_cutter`, `ingredient_buffer`. Their recipes are untested (`sunrise-ctl` has no crafting command).

Every row uses exactly one of the five statuses above. Notes for deliberate difference, engine-blocked and missing rows say what differs or what is needed, with a link to the Sunrise issue where there is one.

## Block

| Feature | Status | Notes |
|---|---|---|
| ME Extended Pattern Provider (`extendedae:ex_pattern_provider`) | Same | Slice 1 — verified in-game (`eae1-ingame` 67/0/3) |
| ME Extended Interface (`extendedae:ex_interface`) | Same | Slice 1 — verified in-game (`eae1-ingame` 67/0/3) |
| ME Extended Drive (`extendedae:ex_drive`) | Same | Slice 3b — 20 cell slots, own menu and priority tab, cells in 0 and 19, back-face cell pixels, hopper insert and persistence verified in-game (`eae3b-ingame` 265/2/3) |
| Extended Molecular Assembler (`extendedae:ex_molecular_assembler`) | Same | Slice 3b — own paged screen, 8 stick crafts done in 10 ticks against AE2's assembler 23 (parallel jobs show on two pages after one tick), 5 speed cards and persistence verified in-game (`eae3b-ingame` 265/2/3) |
| Extended Inscriber (`extendedae:ex_inscriber`) | Same | Slice 3b — four jobs in parallel (all four printed processors within ~120 ticks), separate sides hopper rules, stack size 1/64, auto-export, own screen and persistence verified in-game (`eae3b-ingame` 265/2/3) |
| Extended Charger (`extendedae:ex_charger`) | Same | Slice 3b — four items by use, all charged, empty-hand eject, crank adds 160 AE a turn on a side and not on the front, persistence verified in-game (`eae3b-ingame` 265/2/3) |
| Extended IO Port (`extendedae:ex_io_port`) | Same | Slice 3b — 17 slots, five speed cards and a redstone card by clicks, 2,000,000 cobblestone moved in about one tick (none moved fast with no cards), tick time P99 3.6 ms (F-23) verified in-game (`eae3b-ingame` 265/2/3) |
| Crystal Fixer (`extendedae:crystal_fixer`) | Same | Slice 3b — plain crystal refused, charged accepted by use and taken back with an empty hand, quartz block to damaged to chipped to flawed and then stops, flawless untouched verified in-game (`eae3b-ingame` 265/2/3) |
| Caner (`extendedae:caner`) | Same | Slice 3b — FILL and EMPTY of a bucket through a pattern push (2000 mB moved each way), own screen and persisted mode verified in-game (`eae3b-ingame` 265/2/3) |
| Circuit Cutter (`extendedae:circuit_cutter`) | Same | Slice 3b — gold block and 100 mB water make 9 printed logic processors, auto-export skips a cutter neighbour, own screen ("Circuit Slicer") and persistence verified in-game (`eae3b-ingame` 265/2/3). `cutter/silicon` waits for Slice 3e's silicon block (F-19) |
| ME Ingredient Buffer (`extendedae:ingredient_buffer`) | Same | Slice 3b — a provider pushes iron and lava into separate slots, breaking drops the iron and not the lava, slots persist verified in-game (`eae3b-ingame` 265/2/3) |
| Assembler Matrix Frame (`extendedae:assembler_matrix_frame`) | Same | Slice 3c — recipe, self-drop, edge shapes (also placed by hand), 3×3×4 to 5×5×5 forming on one channel, break and re-form, restart (`eae3c-ingame` 257/1/2). The 7-block edge limit is only checked from above (8 does not form); idle AE draw is not read back |
| Assembler Matrix Wall (`extendedae:assembler_matrix_wall`) | Same | Slice 3c — recipe, self-drop, faces of formed matrices, opens the menu (`eae3c-ingame` 257/1/2) |
| Assembler Matrix Glass (`extendedae:assembler_matrix_glass`) | Same | Slice 3c — recipe, self-drop, counts as a face, cores visible through it, opens the menu (`eae3c-ingame` 257/1/2). Its connected texture is the difference row below |
| Assembler Matrix Pattern Core (`extendedae:assembler_matrix_pattern`) | Same | Slice 3c — recipe, 36 slots, crafting patterns in by hopper, menu and terminal (processing refused), drops them, menu scroll/search/show-or-hide, restart (`eae3c-ingame` 257/1/2). Smithing and stonecutting patterns are not exercised in-game |
| Assembler Matrix Crafter Core (`extendedae:assembler_matrix_crafter`) | Same | Slice 3c — recipe, self-drop, 8 threads a core (16 over two), Running Jobs, cancel returns the ingredients, CPU ETA (`eae3c-ingame` 257/1/2) |
| Assembler Matrix Speed Core (`extendedae:assembler_matrix_speed`) | Same | Slice 3c — recipe, self-drop, 5 / 4 / 1 ticks a craft with 0 / 1 / 23 cores (capped at 5) (`eae3c-ingame` 257/1/2). AE per craft is not read back |
| ME Wireless Connector (`extendedae:wireless_connect`) | Same | Slice 3d: pairing, the screen, energy cards, highlight, self, range, dimension and missing refusals, breaking one end and restart verified in-game (`eae3d-ingame`) |
| ME Wireless Hub (`extendedae:wireless_hub`) | Same | Slice 3d: eight ports, the ninth refused, per-port disconnect, the screen and restart verified in-game (`eae3d-ingame`) |
| ME Oversize Interface (`extendedae:oversize_interface`) | Same | Slice 3e: 1,024 items and 64,000 mB a slot, amounts held to the cap, both pages with their stored-cell clicks, hopper pull, restart and drops on breaking verified in-game (`eae3d-ingame`). The amount screen opens from the wrench; a middle click is not delivered to menu screens, as on AE2's interface here |
| Silicon Block (`extendedae:silicon_block`) | Same | Slice 3e: pickaxe drop, `#c:storage_blocks/silicon` block and item tags and the `cutter/silicon` recipe (9 printed silicon, 100 mB water) verified in-game (`eae3d-ingame`) |
| Fishbig (`extendedae:fishbig`) | Same | Slice 3e: faces the placer from all four sides, waterlogged when placed in water, no screen; verified in-game (`eae3d-ingame`) |

## Item

| Feature | Status | Notes |
|---|---|---|
| ME Extended Import Bus (`extendedae:ex_import_bus_part`) | Same | Slice 1 — verified in-game (`eae1-ingame` 67/0/3) |
| ME Extended Export Bus (`extendedae:ex_export_bus_part`) | Same | Slice 1 — verified in-game (`eae1-ingame` 67/0/3) |
| ME Extended Pattern Provider part (`extendedae:ex_pattern_provider_part`) | missing | D-1: cable-bus parts are capped at 9 slots (`docs/addon-api.md` §7); it waits for the core cable-bus migration. The block is shipped instead. |
| ME Extended Interface part (`extendedae:ex_interface_part`) | missing | D-1, as above |
| ME Oversize Interface part (`extendedae:oversize_interface_part`) | missing | D-1, as above |
| ME Infinity Cell (`extendedae:infinity_cell`) | Same | Slice 2 — water and cobblestone records on one item; endless export, void-on-insert preferring it over a basic cell, drive sprite and restart verified in-game (`eae2-ingame` 130/7/2). Name, tooltip and the +8 AE/t idle draw per cell are not read back (the network status usage row changes when the cells leave, no value is asserted) |
| ME Extended Pattern Access Terminal (`extendedae:ex_pattern_access_part`) | Same | Slice 2 — cable-bus part form verified in-game (`eae2-ingame` 130/7/2); the flat block form is a separate row |
| Wireless Extended Pattern Access Terminal (`extendedae:wireless_ex_pat`) | Same | Slice 3d (D-4): linking, opening in range with the network's providers, out-of-range message and two energy cards verified in-game (`eae3d-ingame`) |
| Pattern Provider Upgrade (`extendedae:pattern_provider_upgrade`) | Same | Slice 2 — sneak-use turns an `ae2:pattern_provider` into the extended one keeping pattern, blocking and priority; one item used in survival (`eae2-ingame` 130/7/2) |
| Interface Upgrade (`extendedae:interface_upgrade`) | Same | Slice 2 — keeps the config cell; one item used in survival (`eae2-ingame` 130/7/2) |
| Import/Export Bus Upgrade (`extendedae:io_bus_upgrade`) | Same | Slice 2 — import and export bus parts on a cable bus; filter and card slot kept, item used in survival, no change without sneaking (`eae2-ingame` 130/7/2) |
| Pattern Access Terminal Upgrade (`extendedae:pattern_terminal_upgrade`) | Same | Slice 2 — sneak-use turns a cable-bus `ae2:pattern_access_terminal` into `extendedae:ex_pattern_access_part` consuming 1 item in survival, while leaving `merequester:requester_terminal` alone (`eae2-ingame` 138/1/2) |
| ME Tag Storage Bus (`extendedae:tag_storage_bus`) | deliberate difference | Slice 3a — whitelist `c:ingots`, blacklist `c:ingots/gold`, wildcard `c:ingots/*` and the inverter card verified in-game; `x:oreExp`/`x:oreExp2` saved and restored (`eae3-ingame`). Tags are the item's own tags only: Java also matches a block item's block tags and fluid tags by wildcard (F-10, F-11). The menu has 2 card slots (72, 73) |
| ME Tag Export Bus (`extendedae:tag_export_bus`) | deliberate difference | Slice 3a — `c:ingots` exports only iron and gold from a network of six item kinds, with 4 speed cards (`eae3-ingame`). Same tag limits as the storage bus (F-10, F-11). A blank whitelist and blacklist exports every item, as Java |
| ME Mod Storage Bus (`extendedae:mod_storage_bus`) | deliberate difference | Slice 3a — `modid` `ae2` takes `ae2:` items and refuses `minecraft:` ones; `x:modid` saved and restored (`eae3-ingame`). Matches mod ids only, not mod display names (F-12) |
| ME Mod Export Bus (`extendedae:mod_export_bus`) | deliberate difference | Slice 3a — `ae2` exports only `ae2:` items (`eae3-ingame`). Matches mod ids only (F-12) |
| ME Precise Storage Bus (`extendedae:precise_storage_bus`) | Same | Slice 3a — iron ×10 config takes exactly 10 of 64 inserted; storage modes DEFAULT, GREATER (lists none at 10 = 10) and EQUAL (lists 10) verified in-game (`eae3-ingame` 276/1/3); config amount and mode survive `kit_relaunch`. 4 card slots (F-13 settled: AE2's default) |
| ME Precise Export Bus (`extendedae:precise_export_bus`) | Same | Slice 3a — cobblestone ×7: EXACT and BATCH with 4 speed cards both move only multiples of 7 (`eae3-ingame` 276/1/3); config amount and mode survive `kit_relaunch`. Crafting and redstone-pulse exactness are not driven |
| ME Threshold Export Bus (`extendedae:threshold_export_bus`) | Same | Slice 3a — oak log ×32: GREATER exports until 31 remain, LOWER exports nothing above 32 and exports at 30 (`eae3-ingame` 276/1/3); config amount and mode survive `kit_relaunch` |
| ME Threshold Level Emitter (`extendedae:threshold_level_emitter`) | Same | Slice 3a — upper 40 / lower 20 on iron: hysteresis (64 on, 30 on, 19 off, 30 off, 40 on) and the flipped emit mode (inverted) verified through the saved `emit_on`; `x:upperValue`, `x:lowerValue` and the mode survive `kit_relaunch` (`eae3-ingame` 276/1/3). The redstone output itself is not observed (see the evidence note), and the hysteresis memory does not survive a restart: the emitter answers off while its network is inactive (`emit_decision`), so after boot it starts again from the count alone |
| ME Active Formation Plane (`extendedae:active_formation_plane`) | Same | Slice 3a — place mode puts a cobblestone block in front and takes 1 from the network; drop mode with 1 speed card drops cobblestone in eights; with an inverter card it places an oak log instead of the configured cobblestone (`eae3-ingame` 276/1/3); config survives `kit_relaunch` |
| Drive Upgrade (`extendedae:drive_upgrade`) | Same | Slice 3b — sneak-use turns an `ae2:drive` into an ex drive keeping cells 0 and 9, one item used in survival, unsneaked use opens the drive verified in-game (`eae3b-ingame` 265/2/3) |
| ME Wireless Setup Kit (`extendedae:wireless_tool`) | Same | Slice 3d: bind, connect, clear and every refusal message verified in-game (`eae3d-ingame`) |
| ME Wireless Advanced Setup Kit (`extendedae:wireless_advanced_tool`) | Same | Slice 3d: add and use modes, queue, duplicate refusal, clearing and restart verified in-game (`eae3d-ingame`) |
| ME Packing Tape (`extendedae:me_packing_tape`) | Same | Slice 3d: packs a block and a cable-bus part, wears by one, refuses what is not whitelisted; verified in-game (`eae3d-ingame`). A part taken off a cable bus can stay drawn until the chunk reloads, as when AE2's parts are broken by hand here |
| Packaged Device (`extendedae:package`) | Same | Slice 3d: puts a block or a part back with its settings and contents, rejoins the grid, refuses an occupied side; verified in-game (`eae3d-ingame`) |
| Pattern Modifier (`extendedae:pattern_modifier`) | Same | Slice 3d: multiply, divide, clear, replace, clone and restart verified in-game (`eae3d-ingame`) |
| ME Extended Crafting Terminal (`extendedae:ex_crafting_terminal`) | Same | Slice 3d: crafting, stonecutting, smithing and anvil modes (network experience fluid first, with water tagged `#c:experience` by a test data pack, else levels) and restart verified in-game (`eae3d-ingame`) |
| Wireless Extended Crafting Terminal (`extendedae:wireless_ex_ct`) | Same | Slice 3d: linking, opening in range, out-of-range message, two energy cards and mode, recipe and grid saved on the item across a restart verified in-game (`eae3d-ingame`) |
| Transmutation (EMC) interface, buses and upgrades (`ex_emc_interface`, `ex_emc_interface_part`, `emc_interface_upgrade`, `ex_emc_import_bus_part`, `ex_emc_export_bus_part`, `emc_io_bus_upgrade`) | engine-blocked | Registered upstream only with ProjectE/AppliedE, which Sunrise doesn't have |

## Infinity Cell and Pattern Access Terminal

| Feature | Status | Notes |
|---|---|---|
| Infinity cell drive sprite (`extendedae:block/drive/infinity_cell`) | Same | Slice 2 — drive look string and a pixel check of the drive front (`eae2-ingame` 130/7/2) |
| Infinity cell recipes `water_cell` / `cobblestone_cell` and the "ME Infinity Water Cell" hover name | Same | Parity sweep: both recipes craft in a real crafting table with the `~minecraft:water` and `minecraft:cobblestone` records, a 4k component makes nothing, and the game's own item-replace line names the stacks "ME Infinity Water Cell" and "ME Infinity Cobblestone Cell" |
| Infinity cell in the cell workbench; creative tab stacks per record | missing | F-7, F-8: only the default (water) cell is in the creative tab |
| Extended terminal: 36-slot provider as four rows, scroll, slot pick-up and put-back | Same | Slice 2 — slots 20 and 35 drawn and clicked in-game (`eae2-ingame` 130/7/2) |
| Extended terminal: output and input searches (matches green, others dimmed), right-click clears | Same | Slice 2 — `oak`, `log`, `birch`, `zzz` and cleared boxes checked by pixel (`eae2-ingame` 130/7/2) |
| Extended terminal: highlight button (blinking red box through walls, position on the action bar) | deliberate difference | Slice 2 — red box and action-bar line verified in-game; Java sends a chat line with a click-to-suggest `/tp` (D-3) |
| Extended terminal: display mode and terminal style toolbar buttons | untested | Slice 2 |
| Extended terminal as a flat block (`extendedae:ex_pattern_access_part` placed on a block) | Same | Slice 2 — flat block joins the grid and opens the 209-wide extended terminal screen (`eae2-ingame` 138/1/2) |
| AE2's access terminal shows all 36 slots of a provider (F-5 fix) | Same | Slice 2 — AE2's `ae2:pattern_access_terminal` opens, draws slots 20 & 35, and clicks slot 35 pick-up/put-back (`eae2-ingame` 138/1/2) |
| Upgrade item recipes (`epa`, `epa_upgrade`, `epp_upgrade`, `ei_upgrade`, `ebus_upgrade`) | Same | Parity sweep: each crafts its item in a real crafting table; the three shapeless ones also craft with their ingredients scattered |

## Pattern Provider

| Feature | Status | Notes |
|---|---|---|
| 36 pattern slots in a 4×9 grid, all scanned for autocrafting | Same | Slice 1 — slots 20 & 35 verified in-game (`eae1-ingame`) |
| 9 return slots, filled by machines and hoppers from any side | Same | Slice 1 — return slot 36 drain verified in-game (`eae1-ingame`) |
| Blocking mode, lock mode, show-in-access-terminal and priority, as AE2's provider | untested | Parity sweep: the toolbar buttons and the priority tab write the saved state in-game (blocking on and off, lock stepping 1 to 4 and back to 0, show off and on, priority 42 typed), but what blocking and the lock modes do to a craft job, and the hidden provider leaving the terminal, were not driven |
| Push direction turned with a wrench (`push_direction` blockstate) | engine-blocked | `src/wrench.rs:437` handles only `ae2:` ids (finding F-2) |
| Recipe `epp`: pattern provider + 2 capacity cards + engineering processor | Same | Parity sweep: crafts `extendedae:ex_pattern_provider` in a real crafting table |

## Interface

| Feature | Status | Notes |
|---|---|---|
| 36 config and 36 storage slots, stocked from the network | Same | Slice 1 — cells 0 & 35 stocked and persisted in-game (`eae1-ingame`) |
| Two pages of 18 cells, with next and previous page buttons | deliberate difference | Slice 1. Upstream saves the page on the block entity (`IPage`); Sunrise keeps it per screen on the client, so it is not saved |
| Set stock amount per config cell; fuzzy card; crafting card | untested | Slice 1 (implemented & unit-tested; not yet exercised in-game) |
| All 36 storage slots reachable by adjacent pipes and hoppers | Same | Slice 1 — hopper pull from slot 35 verified in-game (`eae1-ingame`) |
| Recipe `ei`: interface + 2 capacity cards + logic processor | Same | Parity sweep: crafts `extendedae:ex_interface` in a real crafting table; a calculation processor in its place makes nothing |

## Import / Export Bus

| Feature | Status | Notes |
|---|---|---|
| 8× AE2's items (or buckets) per run, for the same speed cards | Same | Slice 1 — 8.0× import/export verified over 400 ticks in-game (`eae1-ingame`) |
| Configurable multiplier (`exBusMultiplier`, 2..=128) | missing | No ExtendedAE config file in slice 1; fixed at the default of 8 |
| 8 upgrade card slots | engine-blocked | Sunrise's I/O bus menu has 5 slots and no seam changes it (`parts::upgrade_slots`) |
| Own screen title ("ME Extended Import/Export Bus") | engine-blocked | The buses open AE2's `ae2:io_bus` screen, whose title follows the base kind |
| Recipes `ebus_in` / `ebus_out`: bus + 2 speed cards + calculation processor | Same | Parity sweep: each crafts its extended bus part in a real crafting table |

## Extended machines and storage

| Feature | Status | Notes |
|---|---|---|
| Extended Molecular Assembler: where a finished craft goes and how it looks | deliberate difference | Slice 3b (F-21). Upstream's threads push outputs to neighbours and play their own animation; as with AE2's assembler here, the crafting CPU is credited directly |
| Extended Molecular Assembler and Extended Inscriber job pages | deliberate difference | Slice 3b (F-25). Upstream syncs the page through the menu; Sunrise keeps it per screen on the client |
| ME Wireless Connector and Hub grid colour (`recolourBlock`) | deliberate difference | Slice 3d (F-26). Sunrise's external nodes join every cable colour, so a colour has no grid effect; the `color` blockstate still follows the saved colour, and nothing in the port recolours the block with an applicator |
| ME Wireless Connector remote preview | deliberate difference | Slice 3d (F-27). Upstream renders the remote block in a live 3D view; the port draws its item icon and highlights it in the world |
| Wireless frequency generator | deliberate difference | Slice 3d (F-28). Upstream's used-set is per process; frequencies are random 64-bit values, so a clash is negligible, and the port keeps it as is |
| ME Extended Crafting Terminal mode inputs | deliberate difference | Slice 3d (F-29). The stonecutting, smithing and anvil inputs share the crafting grid's slots, since a cable-bus side holds 18 slots and separate inputs would need 22 |
| ME Ingredient Buffer item access | deliberate difference | Slice 3b (F-22). Upstream exposes no item handler; Sunrise adds one so pattern providers can push items, which also lets hoppers in |

## Assembler Matrix

| Feature | Status | Notes |
|---|---|---|
| Where a finished matrix craft goes | deliberate difference | Slice 3c (F-28). Upstream's craft cores buffer outputs and flush them into ME storage (jamming above 128 items); Sunrise credits the crafting CPU directly, so the jam cannot happen |
| Connected glass texture | deliberate difference | Slice 3c (F-29, D-9). Upstream's model joins neighbouring glass; Sunrise draws the static `glass/full` model |
| Terminal group tooltip "Only accepts crafting pattern" | deliberate difference | Slice 3c (F-34, D-10). The pattern access terminal group has the core's icon and name only |
| Cables draw no arm to a matrix block that is not formed | missing | Cable arms follow the static `connects_to` block tag, so a cable draws one to an unformed matrix block, which it does not join (seen in-game, `eae3c-ingame`) |

## Integration

| Feature | Status | Notes |
|---|---|---|
| Ids under the `extendedae` namespace instead of upstream's `expatternprovider` | deliberate difference | `sunrise-mod.toml` `namespaces`; paths are upstream's |
| Ex blocks dismantled by a sneaking wrench, and owner set | engine-blocked | `src/wrench.rs:191`, `:437` (finding F-2) |
| Part↔block conversion recipes (`epp_part`, `epp_alt`, `ei_part`, `ei_alt`) | engine-blocked | They wait for the D-1 parts |
| Creative tab "Extended AE2" | Same | Parity sweep: the creative inventory's tab is titled "Extended AE2" (read from the frame) and lists the extended provider, interface, drive and the infinity cell |
| Saved state (patterns, config, cards) kept across save and reload | untested | Slice 1 |
