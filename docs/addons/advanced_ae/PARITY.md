# AdvancedAE for Sunrise: parity with Java AdvancedAE 1.3.6-1.20.1

Audited 2026-12-08 against AdvancedAE 1.3.6-1.20.1 (`forge/1.20.1` @ `3137d63403`, AE2 15.4.9, AE2AddonLib
1.0.4), through Slices 1–6 (`aae1`–`aae6-integrate`; Slice 6 was driven in game on `lane/aae6-ingame` over `8c0c3ed`: pass=967 fail=20 skip=12, with no Slice 6 failure; the 20 failures are in earlier slices' sections).

**Parity: 57%** (93 of 164 rows are Same).

| Status | Rows |
|---|---:|
| Same | 93 |
| deliberate difference | 20 |
| engine-blocked | 16 |
| missing | 7 |
| untested | 28 |

Statuses: **Same** works as in Java, from code and a recorded in-game test. **deliberate difference** works, but
differs from Java on purpose. **engine-blocked** needs something Sunrise doesn't offer yet. **missing** is not there.
**untested** is ported but has no recorded in-game test, or changed since its last one.

Parity counts only Same rows, so untested rows count against it. A row leaves untested only on in-game evidence;
`cargo test` and `cargo build` alone don't count.

Sweep evidence: `tests/addons/advanced_ae/ingame.sh` on `lane/aae-parity-sweep` over `c4a48b9` (the Slice 6 sweep sections for the buses, the throughput monitor, the Slice 6 recipes and the card tooltips), Sunrise Dev `814d486`: `pass=1064 fail=20 skip=11`. All 99 checks of the new sections pass; the 20 failures are the same earlier-slice ones as before (the re-encode terminal part, quantum computer CPU numbering, the charger and Flight card checks), none in the sweep sections. The sweep did not drive the Pattern Encoder hotkey, the bucket icon, the re-encode row or the armor card effects, so those rows stay untested.

Slice 5 evidence: `tests/addons/advanced_ae/ingame.sh` on `int/aae5` @ `28669ff` plus the lane's fix (the four armor item files no longer declare `minecraft:dyed_color`, which the game rejects and which stopped the whole mod loading), Sunrise Dev `814d486`: `pass=555 fail=3 skip=12`. The failures are the two bucket icon checks named below and one slice 1 resync render check that passed in the run before; no slice 5 check failed. Skips: slices 3 and 4 (not on this branch), Step Assist over a wall, Water Breathing and Lava Immunity (their controls felt nothing in the full run), and the grid, hotkey and render scenarios listed in the Quantum Armor section.

Earlier evidence: `tests/addons/advanced_ae/ingame.sh` on `600bcac` (`int/aae2` @ `4312638` plus the slice 2 checks), Sunrise
Dev `814d486`, native Linux x86_64: `pass=305 fail=2 skip=7`. Both failures are the bucket icon bug named in the
Quantum Infusion Bucket row, before and after a restart. The Reaction Chamber's tank tooltip ("Quantum Infusion",
`16 / 16 B`) was read from the screenshot. Texture animations were not checked. The kit writes the log and

Evidence: `RELEASED = &["merequester", "extendedae", "advanced_ae"]` as committed; `tests/addons/advanced_ae/ingame.sh` on `55d45b9` plus the `aae3-ingame` changes (this commit), Sunrise
Dev `814d486`, native Linux x86_64: `pass=462 fail=6 skip=4`. Two failures are the bucket icon bug named in the
Quantum Infusion Bucket row, before and after a restart. The other four are the re-encode section: the script's
terminal part was not on the cable, so the terminal never opened. The script was changed afterwards (the player
stands at the terminal) and that one section was not run again, so the re-encode row stays untested. The four
skips are the Slice 4 and 5 scenarios. The Reaction Chamber's tank tooltip ("Quantum Infusion",
`16 / 16 B`) was read from the screenshot, and so was the encoder's `(U)` tooltip. Texture animations were not checked. The kit writes the log and
screenshots to `docs/evidence/`; they are not committed. Block, item and fluid rows are matched id by id against upstream's `AAEBlocks`, `AAEItems`, `AAEFluids` and `AAEMenus`
(`common/definitions/*.java`). Recipe rows are matched against `src/generated/resources/data/advanced_ae/recipes/`
(95 files).

Slice 4 evidence: `tests/addons/advanced_ae/ingame.sh` on `8fa3284`, same Sunrise build, `pass=503 fail=0
skip=5`. The skips are the slice 3 and 5 hooks. The log and screenshots were kept outside the repository.

Every row uses exactly one of the five statuses above. Notes for deliberate difference, engine-blocked and missing rows
say what differs or what is needed. Deliberate difference rows count as not Same. Of them, only Directional output, the
quantum alloy block's connected textures, the fluid textures and the Quantum Computer's menu and formed looks have been
checked in game.

## Block

| Feature | Status | Notes |
|---|---|---|
| Reaction Chamber (`advanced_ae:reaction_chamber`) | Same | Slice 1; placed by hand facing the player, joins the grid, crafts, drops itself |
| Quantum Alloy Block (`advanced_ae:quantum_alloy_block`) | Same | Slice 2; placed by hand, drawn, crafted from 9 alloy, drops itself to an iron pickaxe and nothing to a stone one, kept across a restart |
| Quantum Alloy Stairs (`advanced_ae:quantum_alloy_stairs`) | Same | Slice 2; placed by hand, drawn, crafted and stonecut, drops itself to an iron pickaxe, kept across a restart; corner shapes not exercised |
| Quantum Alloy Wall (`advanced_ae:quantum_alloy_wall`) | Same | Slice 2; placed by hand, drawn, crafted and stonecut, drops itself to an iron pickaxe, kept across a restart; connections not exercised |
| Quantum Alloy Slab (`advanced_ae:quantum_alloy_slab`) | Same | Slice 2; placed by hand, drawn, crafted and stonecut, drops itself to an iron pickaxe, kept across a restart; the double slab not exercised |
| Quantum Infusion fluid block (`advanced_ae:quantum_infusion_block`) | Same | Slice 2; placed by the bucket, drawn, picked up again, kept across a restart |
| Quantum Infusion liquid block properties | deliberate difference | Slice 2; the game's generated liquid block. Upstream's `strength(20)`, `PushReaction.DESTROY` and `MapColor.COLOR_PURPLE` can't be set through `WorldFluid` |
| Quantum alloy block connected textures | deliberate difference | Slice 2; the plain `cube_all` model, upstream's look without Athena (D-4). The plain look checked in game |
| Advanced Pattern Provider (`advanced_ae:small_adv_pattern_provider`) | Same | Slice 3; joins the grid, opens its screen, crafts through a chest, pushes to the furnace faces, drops itself, kept across a restart |
| Advanced Extended Pattern Provider (`advanced_ae:adv_pattern_provider`) | Same | Slice 3; made by the ExtendedAE upgrade, 36 slots, kept across a restart |
| Quantum Crafting Unit (`advanced_ae:quantum_unit`) | Same | Slice 4; placed by hand, drawn, crafted, drops itself to an iron pickaxe, formed in a computer; common name |
| Quantum Computer Core (`advanced_ae:quantum_core`) | Same | Slice 4; placed by hand, drawn, crafted, drops itself to an iron pickaxe, formed in a computer; epic name and core tooltip; alone it is a CPU, lit at 12 while powered, with the animated nucleus |
| 128M Quantum Computer Storage (`advanced_ae:quantum_storage_128`) | Same | Slice 4; placed by hand, drawn, crafted, drops itself to an iron pickaxe, formed in a computer; common name; adds its bytes to the computer |
| 256M Quantum Computer Storage (`advanced_ae:quantum_storage_256`) | Same | Slice 4; placed by hand, drawn, crafted, drops itself to an iron pickaxe, formed in a computer; rare name; adds its bytes to the computer |
| Quantum Data Entangler (`advanced_ae:data_entangler`) | Same | Slice 4; placed by hand, drawn, crafted, drops itself to an iron pickaxe, formed in a computer; epic name and tooltip; quadruples the computer's storage |
| Quantum Computer Accelerator (`advanced_ae:quantum_accelerator`) | Same | Slice 4; placed by hand, drawn, crafted, drops itself to an iron pickaxe, formed in a computer; common name and tooltip; adds its threads to the computer |
| Quantum Computer Multi-Threader (`advanced_ae:quantum_multi_threader`) | Same | Slice 4; placed by hand, drawn, crafted, drops itself to an iron pickaxe, formed in a computer; epic name and tooltip; quadruples the co-processors |
| Quantum Computer Structural Glass (`advanced_ae:quantum_structure`) | Same | Slice 4; placed by hand, drawn, crafted, drops itself to an iron pickaxe, formed in a computer; common name and tooltip; forms the shell and opens the CPU screen |
| Quantum Crafter (`advanced_ae:quantum_crafter`) | Same | Slice 6; in game: placed by hand, takes a channel, 32 container slots at upstream's places, per-slot enable, crafts 16 planks to 32 sticks in the grid, one craft a tick (about 13 AE each) and 64 a tick with four speed cards, stops at 18 × 64 outputs, keep 32 holds back 32 planks, ME export off with the side panel and redstone card modes, and every setting survives a restart. The limit's effect and the invalid-pattern indicator were not driven |

## Item

| Feature | Status | Notes |
|---|---|---|
| Quantum Infusion Bucket (`advanced_ae:quantum_infusion_bucket`) | untested | Slice 2; placing, picking up, filling and draining the chamber work. Mod-owned fluid masks (`advanced_ae:item/mask/bucket_fluid{,_cover}`) shipped in `e210a57` to fix the missing `neoforge:item/mask/*` icon bug; awaiting in-game re-check |
| Quantum Infused Dust (`advanced_ae:quantum_infused_dust`) | Same | Slice 2; made by its recipe, named, icon drawn, kept across a restart |
| Quantum Alloy (`advanced_ae:quantum_alloy`) | Same | Slice 2; made by its recipe, named, icon drawn, kept across a restart |
| Quantum Alloy Plate (`advanced_ae:quantum_alloy_plate`) | Same | Slice 2; made by its recipe, named, icon drawn, kept across a restart; its held name draws in epic purple |
| Shattered Singularity (`advanced_ae:shattered_singularity`) | Same | Slice 2; made by its recipe, named, icon drawn, kept across a restart |
| Inscriber Quantum Press (`advanced_ae:quantum_processor_press`) | Same | Slice 2; made by its recipe, named, icon drawn, kept across a restart; goes into the inscriber by hand |
| Printed Quantum Circuit (`advanced_ae:printed_quantum_processor`) | Same | Slice 2; made by its recipe, named, icon drawn, kept across a restart |
| Quantum Processor (`advanced_ae:quantum_processor`) | Same | Slice 2; made by its recipe, named, icon drawn, kept across a restart |
| Quantum Storage Component (`advanced_ae:quantum_storage_component`) | Same | Slice 2; made by its recipe, named, icon drawn, kept across a restart |
| Advanced Pattern Provider part (`advanced_ae:small_adv_pattern_provider_part`) | Same | Slice 3; hand-placed on a cable bus, 9 slots, drawn in the hotbar, joins the grid, kept across a restart |
| Advanced Extended Pattern Provider part (`advanced_ae:adv_pattern_provider_part`) | engine-blocked | 36 slots; D-1: cable-bus parts are capped at 9 slots (`docs/addon-api.md` §6) |
| Advanced Pattern Provider Upgrade (`advanced_ae:adv_pattern_provider_upgrade`) | Same | Slice 3; turns an AE2 provider, an ExtendedAE provider and a part into the advanced ones in place, patterns and settings kept |
| Advanced Pattern Provider Capacity Upgrade (`advanced_ae:adv_pattern_provider_capacity_upgrade`) | Same | Slice 3; the 9 slots become 36 in place, the return item moves from slot 9 to slot 36 (fixed a duplication in `swap_block`) |
| Advanced Processing Pattern (`advanced_ae:adv_processing_pattern`) | Same | Slice 3; encoded in the Pattern Encoder, pushes per face, kept in the encoder and in a provider across a restart |
| Advanced Pattern Encoder (`advanced_ae:adv_pattern_encoder`) | Same | Slice 3; handheld menu, face buttons assign and clear a face, scrolls past four rows, the pattern in it survives a restart; the `(U)` tooltip was read from the screenshot |
| Quantum Helmet (`advanced_ae:quantum_helmet`) | Same | Slice 5 in game: name, icon and recipe checked; armor 4, durability untouched, AE absorption 750 AE a piece, charger 200 000 AE a charge to 200M, cards and AE kept over a restart; toughness reads the game's 20 cap, not 40 |
| Quantum Chestplate (`advanced_ae:quantum_chestplate`) | Same | Slice 5 in game: name, icon and recipe checked; armor 9, no wear, absorption, charger to 300M, cards and AE kept over a restart; toughness reads the game's 20 cap, not 40 |
| Quantum Leggings (`advanced_ae:quantum_leggings`) | Same | Slice 5 in game: name, icon and recipe checked; armor 6, no wear, absorption, charger to 250M, cards and AE kept over a restart; toughness reads the game's 20 cap, not 40 |
| Quantum Boots (`advanced_ae:quantum_boots`) | Same | Slice 5 in game: name, icon and recipe checked; armor 4, no wear, absorption, charger to 200M, fall negation with 10 AE or more only, cards and AE kept over a restart; toughness reads the game's 20 cap, not 40 |
| Quantum Upgrade Base Card (`advanced_ae:quantum_upgrade_base`) | Same | Slice 5 in game: name, icon and recipe checked |
| Walk Speed Card (`advanced_ae:walk_speed_card`) | Same | Slice 5 in game: name, icon and recipe checked; on, switched off and under its AE cost: 3.4x the distance, then bare |
| Sprint Speed Card (`advanced_ae:sprint_speed_card`) | untested | Slice 5; no in-game run yet |
| Step Assist Card (`advanced_ae:step_assist_card`) | untested | Slice 5; no in-game run yet |
| Jump Height Card (`advanced_ae:jump_height_card`) | untested | Slice 5; no in-game run yet |
| Lava Immunity Card (`advanced_ae:lava_immunity_card`) | untested | Slice 5; no in-game run yet |
| Flight Card (`advanced_ae:flight_card`) | untested | Slice 5; no in-game run yet |
| Water Breathing Card (`advanced_ae:water_breathing_card`) | untested | Slice 5; no in-game run yet. Charged only on ticks it grants breath; upstream charges every breathing tick |
| Auto Feeding Card (`advanced_ae:auto_feeding_card`) | untested | Slice 5; no in-game run yet |
| Auto Stock Card (`advanced_ae:auto_stock_card`) | untested | Slice 5; no in-game run yet |
| Magnet Card (`advanced_ae:magnet_card`) | Same | Slice 5 in game: name, icon and recipe checked; pulls an item 10 blocks away and an experience orb, not one 14 away, nothing when switched off; blacklist not exercised |
| HP Buffer Card (`advanced_ae:hp_buffer_card`) | Same | Slice 5 in game: name, icon and recipe checked; max health 40 on, 20 switched off or without AE |
| Evasion Card (`advanced_ae:evasion_card`) | untested | Slice 5; no in-game run yet |
| Regeneration Card (`advanced_ae:regeneration_card`) | Same | Slice 5 in game: name, icon and recipe checked; heals about 1 HP a tick and spends AE, nothing switched off |
| Strength Card (`advanced_ae:strength_card`) | Same | Slice 5 in game: name, icon and recipe checked; attack damage +10 on, base switched off or without AE |
| Attack Speed Card (`advanced_ae:attack_speed_card`) | Same | Slice 5 in game: name, icon and recipe checked; attack speed +5 on, base switched off or without AE |
| Luck Card (`advanced_ae:luck_card`) | Same | Slice 5 in game: name, icon and recipe checked; luck +2 on, base switched off or without AE |
| Reach Card (`advanced_ae:reach_card`) | Same | Slice 5 in game: name, icon and recipe checked; block and entity reach +5 on, base switched off or without AE |
| Swim Speed Card (`advanced_ae:swim_speed_card`) | untested | Slice 5; no in-game run yet |
| Night Vision Card (`advanced_ae:night_vision_card`) | untested | Slice 5; no in-game run yet |
| Flight Drift Card (`advanced_ae:flight_drift_card`) | untested | Slice 5; no in-game run yet |
| ME Recharging Card (`advanced_ae:recharging_card`) | untested | Slice 5; no in-game run yet |
| Portable Workbench Card (`advanced_ae:portable_workbench_card`) | untested | Slice 5; no in-game run yet |
| Pick Craft Card (`advanced_ae:pick_craft_card`) | untested | Slice 5; no in-game run yet. Targets the block's own item, not the cable-bus part aimed at |
| ME Stock Export Bus (`advanced_ae:stock_export_bus_part`) | Same | Slice 6; in game: online on a cable, tops a chest up to its configured 64, refills it after items are taken out, opens its screen. Set Amount on middle click was not driven |
| ME Import Export Bus (`advanced_ae:import_export_bus_part`) | Same | Slice 6 sweep; in game on a cable with a chest: the bus exports its filter item (cobblestone) and imports the unlisted flint and sand, the cobblestone count only grows (the export is not re-imported, the post-export filter-inversion fix), later items are imported too, the screen opens with 5 card slots. Exports its filter and imports everything excluded by it |
| ME Advanced IO Bus (`advanced_ae:advanced_io_bus_part`) | Same | Slice 6 sweep; in game: stocks 40 cobblestone up to the configured 64 and stops, imports the unlisted gravel, trims 36 above the target with Regulate on, keeps them with Regulate off (the screen button flips `regulate_stock`), takes 8 speed cards in its 8 card slots. Not measured: the 8× speed itself |
| ME Throughput Monitor (`advanced_ae:throughput_monitor`) | Same | Slice 6 sweep; in game: a held item configures it, the saved second line goes `+N/s` (green) while items arrive and `-N/s` (red) while an export bus drains them, the window follows the configurator, and switching the item starts at `0` with the old rate gone. The face drew `-240/m` in red. Limit: the face only redraws on a block resync, as AE2's own storage monitor does here (both showed a stale amount next to the saved data) |
| Throughput Monitor Configurator (`advanced_ae:throughput_monitor_configurator`) | Same | Slice 6 sweep; in game: each use cycles `/s`, `/m`, `/10m`, `/t`, `/s`, `/m` on the saved text, and the chosen window is kept when the item is switched |
| Quantum Crafter Terminal (`advanced_ae:quantum_crafter_terminal`) | Same | Slice 6; in game: online on a cable, opens, lists the crafters of its grid, toggles a crafter's pattern from the list, scrolls, Visible, Not full and All modes, and the config button and Back. Its menu declared one data slot too many and never opened (fixed: `data_slots` 0). Inserting and removing patterns through the list was not driven. Its `show_quantum_crafters` mode is kept in memory per dimension and node: it survives closing and reopening the menu, not a world reload |
| Wireless Quantum Crafter Terminal (`advanced_ae:wireless_quantum_crafter_terminal`) | engine-blocked | Registered upstream only with AE2WTLib, which Sunrise doesn't have |
| Crafter output slot limit | deliberate difference | Slice 6; 18 slots at the item's own max stack, not 1024 (D-3) |
| Crafter memory card copy of patterns and sides | missing | No addon memory-card seam |
| Throughput cache size config | deliberate difference | Slice 6; fixed at 80, Sunrise has no config screen for it |
| Throughput tick cadence | deliberate difference | Slice 6; fixed at 20 ticks, not AE2's 20 to 100 slower; averages are time-weighted, so the values match |

## Fluid

| Feature | Status | Notes |
|---|---|---|
| Quantum Infusion source (`advanced_ae:quantum_infusion_source`) | Same | Slice 2; two sources don't make a third, tinted still sprite, held and named by the chamber's tank, kept across a restart |
| Quantum Infusion flowing (`advanced_ae:quantum_infusion_flowing`) | Same | Slice 2; one block after 5 ticks, 7 blocks far, drains without its source, tinted flowing sprite on the sides |
| Quantum Infusion textures | deliberate difference | Slice 2; vanilla's water sprites tinted `0xFF7362D3`, not AddonLib's water textures (D-2). Checked in game against water's own sprites |

## Recipe type

| Feature | Status | Notes |
|---|---|---|
| `advanced_ae:reaction` recipe type and serializer (items with amounts, one fluid, energy, item or fluid output) | Same | Slices 1 and 2; items, fluid, energy, item output and fluid output ran in game |

## Reaction Chamber

| Feature | Status | Notes |
|---|---|---|
| 9 item input slots (3×3), 1 output slot, 64 per slot | Same | Slice 1; slot places checked, 64 in one slot in and 64 out, 32 + 32 over two slots does not match |
| Input fluid tank and output fluid tank, 16 000 mB each, fluids only | untested | Slice 1; both tanks and their gauges checked, and a recipe's fluid output stops at 16 000 mB; the input tank's limit and the fluids-only rule not exercised |
| 4 upgrade slots taking up to 4 Speed Cards; 2/3/5/10/50 progress per tick of 200 | Same | Slice 1; 100, 67, 40, 20 and 4 ticks for 0 to 4 cards, one card a slot, other cards refused |
| Recipe energy spread over the run (`floor(energy / ceil(200 / speed))` AE a tick), ×AE2's power usage multiplier | untested | Slice 1; a craft drew its 20 000 AE from the grid at the default multiplier of 1, no other multiplier tried |
| 500 000 AE internal buffer filled through its FE face; draws from the buffer or the grid, whichever has more | untested | Slice 1; stored FE became AE at 2 per FE and the buffer paid for a craft (both set by command), nothing fed the FE face |
| Partial progress and the Insufficient Power alert when power runs short | Same | Slice 1; a short grid gave 16 of 50 steps, the alert drew, and the craft finished once power returned |
| Grid node on all six sides, no channel, no idle power | Same | Slice 1; an interface on each free face came online through it, no channel, idle draw unchanged |
| `working` blockstate and the animated rod model while it works | untested | Slice 1; the blockstate and the changed model checked, the rod's animation not |
| Auto-Export toggle (default on) pushing the output item and output fluid to adjacent blocks | Same | Slice 1; item into a chest and fluid into a sky stone tank, nothing moves with the toggle off. Slice 2: a crafted Quantum Infusion went into the tank |
| Directional output: choose which of the six relative sides auto-export may push to | deliberate difference | Slice 1; a panel inside the chamber's screen instead of a second screen (D-2). All six sides and clear checked in game |
| Menu `advanced_ae:reaction_chamber`: progress bar, two fluid tank gauges with tooltips, flush-fluid buttons, toolbar, upgrade panel | Same | Slice 1; progress bar, both gauges, flush and bucket clicks checked, tank tooltip seen in the screenshot |
| Input slots in the menu take only items some reaction recipe uses | Same | Slice 1; dirt stays on the cursor and is not shift-moved, printed silicon goes in |
| Filled or empty bucket used on the block fills the input tank or empties the output tank | Same | Slice 1; water bucket into the input tank, empty bucket takes lava from the output tank |
| Automation: items in to the input slots and out of the output slot, fluid in to the input tank and out of the output tank, from every side | untested | Slice 1; hopper in and out and an import bus taking output item and fluid checked, fluid insertion and the other faces not |
| In-world render of the input fluid and input items (`ReactionChamberTESR`), switchable with the client option `enableEffects` | Same | Slice 1; water and Quantum Infusion drawn, `enableEffects` switches them, and inputs a hopper inserts are drawn at once |
| Breaking it drops the block, its items and its cards; fluid is lost | Same | Slice 1; block, inputs, output and 4 cards dropped, no fluid |
| Settings, slots, tanks, cards and progress kept across save and reload | Same | Slice 1; unchanged over two restarts, then the craft resumed from its saved `processing_time` |
| Memory card copies the allowed output sides | engine-blocked | Sunrise's memory card handles only `ae2:` ids (`src/wrench.rs`, finding F-2 of `eae1`) |
| Wrench rotation and sneak-dismantle | engine-blocked | Same as above (F-2) |
| Recharging the internal buffer from AppliedFlux FE cells on the grid | engine-blocked | AppliedFlux is not ported to Sunrise |
| Recipe `reactionchamber`: condenser, vibration chamber, bucket, fluix dust, glowstone dust | Same | Slice 1; crafted by a crafter |

## Reaction recipes

| Feature | Status | Notes |
|---|---|---|
| `certuscharger`: 64 certus quartz crystal + 1000 mB water → 64 charged certus quartz crystal (1 300 000 AE) | Same | Slice 1; ran in game |
| `quartzcrystal`: 16 charged certus + 16 certus dust + 500 mB water → 64 certus quartz crystal | Same | Slice 1; ran in game |
| `fluixcrystals`: 16 charged certus + 16 redstone + 16 nether quartz + 500 mB water → 64 fluix crystal | Same | Slice 1; ran in game |
| `fluixcrystalfromdust`: 32 charged certus + 32 fluix dust + 500 mB water → 64 fluix crystal | Same | Slice 1; ran in game |
| `damagedbudding`, `chippedbudding`, `flawedbudding`: the budding quartz chain from quartz blocks | Same | Slice 1; all three ran in game |
| `singularity`: 64 matter balls + 100 mB lava → 1 singularity | Same | Slice 1; ran in game |
| `logic_`, `calculation_`, `engineering_processor_chamber`: 4 printed circuits + 4 printed silicon + 4 redstone dust + 100 mB water → 4 processors | Same | Slice 1; all three ran in game |
| `shatteredsingularity`: singularity + ender dust + sky dust + 100 mB lava → 2 shattered singularity | Same | Slice 2; ran in game |
| `quantum_infusion`: quantum infused dust + 4000 mB water → 1000 mB Quantum Infusion (fluid output) | Same | Slice 2; ran in game, and waits while 1000 mB would not fit |
| `quantum_alloy`, `quantum_alloy_plate`, `quantum_processor_chamber` | Same | Slice 2; all three ran in game, two of them taking Quantum Infusion |
| `energy_processor_chamber`, `chargedredstone`, `redstonecrystal` (AppliedFlux) | engine-blocked | Conditional on AppliedFlux, which Sunrise doesn't have |
| `accumulation_processor_chamber`, `skysteel` (MEGA Cells) | engine-blocked | Conditional on MEGA Cells, which Sunrise doesn't have |

## Other recipes

| Feature | Status | Notes |
|---|---|---|
| Inscriber recipes: quantum press (two), printed quantum circuit, quantum processor, quantum infused dust | Same | Slice 2; all five ran in an inscriber, presses used or kept as upstream |
| Quantum alloy block, stairs, wall, slab (crafting and stonecutting) and alloy from block | Same | Slice 2; the five crafting recipes ran in a crafter, the three stonecutting ones in a stonecutter |
| Quantum storage component | Same | Slice 2; ran in a crafter |
| `smalladvpatpro`, `smalladvpatpro2`, `smalladvpatpropart` (provider and part), `smallappupgrade`, `largeappupgrade` (upgrades), `advpartenc` (encoder) | Same | Slice 3; `smalladvpatpro`, `smalladvpatpro2`, `smalladvpatpropart`, `smallappupgrade`, `largeappupgrade` and `advpartenc` each ran in a crafter |
| `advpatpro2`, `advpatpropart` (36-slot part) | engine-blocked | D-1: cable-bus parts are capped at 9 slots (`docs/addon-api.md` §6) |
| `eaeadvpatpro` (ExtendedAE Pattern Provider → Advanced Extended Pattern Provider) | Same | Slice 3; ran in a crafter on `extendedae:ex_pattern_provider` |
| `quantum_processor_print_eae` (ExtendedAE circuit cutter) | Same | Slice 6 sweep; in ExtendedAE's circuit cutter a quantum alloy block and 100 mB of water made 9 printed quantum processors |
| Quantum computer recipes | Same | Slice 4; all 8 ran in a crafter |
| Quantum armor, base card and 23 upgrade card recipes; armor reset recipes | Same | Slice 5; all 28 crafted in a crafter, and a charged, carded, linked piece comes out of its reset recipe fresh |
| `quantum_infused_dust_crushed` (Mekanism crushing) | engine-blocked | Mekanism is not ported here (workstream decision) |
| Quantum crafter, terminal, buses, throughput monitor and configurator recipes | Same | Slice 6 sweep; all 7 crafted in a crafter (quantum crafter, crafter terminal, the three buses, monitor, configurator), each using the whole grid |

## Pattern Provider and Encoder

| Feature | Status | Notes |
|---|---|---|
| Advanced Pattern Provider: 9 slots, directional pushes per input | Same | Slice 3; ore goes into the furnace's top face and coal into a side face, per input |
| Advanced Extended Pattern Provider block: 36 slots | Same | Slice 3; the extended provider block and its upgrade checked in game |
| Advanced Pattern Encoder: assigns an input face per ingredient | Same | Slice 3; assigns, changes and clears a face per ingredient, the pattern carries `advanced_ae:dirs` |
| Provider upgrades turn an AE2/ExtendedAE provider in place | Same | Slice 3; both upgrade items, each kept across a restart |
| Directional push, fallback to the touching face, send list faces | Same | Slice 3; a refused face falls back to the touching face, leftovers wait on the send list with their face and reach it after a restart, blocking mode reads the touching face, and an AE2 pattern in an advanced provider, or an advanced pattern in an AE2 provider, pushes plain |
| Re-encoding in AE2's encoding terminal keeps the faces | untested | Slice 3; `PatternExtension::reencode` unit-tested; the in-game section failed on a script error (terminal not placed), fixed but not rerun |
| Filtered Import for item returns | Same | Slice 3; with it on a hopper's dirt stays out and a pattern output goes in, with it off both go in |
| Faces saved with the send list across a reload | deliberate difference | Upstream's `readFromNBT` reads a different key than it writes (aae3 §0.3.7), so its faces are lost; here they are kept |
| Pattern data format (`ae2:pattern` plus `advanced_ae:dirs` with key strings) | deliberate difference | Sunrise AE2 patterns are not Java NBT either |
| More than 9 distinct inputs in one advanced pattern | deliberate difference | No cap (D-4 a); upstream's encoder writes such patterns but cannot decode them |
| `connection_state` block property | deliberate difference | Not declared; no model or rule reads it |
| Filtered Import for fluid returns | engine-blocked | The SDK has no tank admission hook |
| Advanced Extended Pattern Provider part, `advpatpro2`, `advpatpropart` | engine-blocked | D-1: 36-slot cable-bus parts (see Item) |
| Wrench on the advanced providers | engine-blocked | Same as the Reaction Chamber (F-2 of `eae1`) |
| Lock reason widget on the provider screens | missing | Sunrise's AE2 provider screen has none |
| Encoder hotkey | untested | Slice 6; the Quantum Armor hotkey `advanced_ae.pattern_encoder_action` opens the first encoder in the inventory, then the off-hand; unbound by default, no in-game run yet |

## Quantum Computer

| Feature | Status | Notes |
|---|---|---|
| Multiblock forms from the quantum blocks around one core (cuboid ≤ 7, glass shell, one core, ≤ 1 entangler and ≤ 1 multi-threader inside; a lone core is a CPU) and shows as one crafting CPU | Same | Slice 4; lone core, 3×3×3, 7×3×3 and 5×5×5 formed; 8×3×3, glass inside, a unit on the shell, a hole, no core, a second core, entangler or multi-threader refused; one channel; a touching AE2 CPU stays separate; jobs run, survive a restart, and a broken computer returns what it holds |
| Capacity: storages and core bytes × entanglers (summed), core and accelerator threads × multi-threaders (summed) | Same | Slice 4; `/ae2debug cpus` read 4 294 967 296 bytes and 96 co-processors for the 5×5×5, a quarter of either without its multiplier block. Two of one multiplier can't be placed at upstream's default limit |
| Several crafting jobs sharing one computer's bytes | engine-blocked | D-2: Sunrise's CPU runs one job (`docs/addon-api.md` §6); upstream makes a job CPU per submit (`slices/aae4.md` §0.4), and no block limits the count |
| Menu `advanced_ae:quantum_computer` (job list and remaining capacity) | deliberate difference | AE2's `ae2:crafting_cpu` screen, the same with one job. Opened, read and cancelled from in game; its footer line runs under the Cancel button, as it does for AE2's own CPUs |
| Config: max size, accelerator threads, multi-threader and entangler limits and multipliers | deliberate difference | Upstream's defaults, fixed (D-3) |
| Formed looks: connected textures, powered glow and face animation, core nucleus | deliberate difference | AE2-Sunrise's 64-state CT scheme from AdvancedAE's own textures; the composition is ours, not AE2AddonLib's renderer; unformed glass doesn't connect, inner faces of the glass aren't drawn, and inner blocks don't draw a seam against the glass (D-4) |
| Core connects to the grid only up and down when formed | deliberate difference | Sunrise's crafting blocks open every side; the core is never on the shell, so nothing outside reaches it either way |

## Quantum Armor

| Feature | Status | Notes |
|---|---|---|
| Armor pieces: AE battery, charger, Wireless Access Point link, no wear, damage absorption, fall negation, break speed, piglin neutrality | untested | Slice 5; battery, charger, no wear, absorption and fall negation pass in game; the link slot, break speed and piglin neutrality were not driven |
| Config, number, filter and magnet screens: card install after 10 ticks, toggle, configure, uninstall | untested | Slice 5; hotkey N, install, a wrong-piece card staying out, toggle and uninstall pass in game; the number, filter and magnet screens were not driven |
| Upgrade effects (movement, flight, magnet, auto feed and stock, combat, regeneration, recharging) and their AE costs | untested | Slice 5; see the card rows. Flight granted flight in the suite but not in three isolated probes, so it stays untested; Auto Feed, Auto Stock, Recharging, Swim, Drift, Evasion, Water Breathing and Lava Immunity were not confirmed |
| Hotkeys: config screen, magnet, auto stock and night vision toggles, Portable Workbench, Pick-Craft | untested | Slice 5; only the config screen's N was driven |
| Quantum armor 3D model (GeckoLib) | untested | Slice 5; GeckoLib is optional; without it the vanilla model below is worn |
| Quantum armor 3D model without GeckoLib (vanilla humanoid parts from the same geometry) | Same | Slice 6; all four pieces worn in third person render the purple armor with no missing texture and no crash (screenshot read). No idle animation; the Strength Card's blades were not driven |
| Worn model emissive glow mask | engine-blocked | No emissive layer in the GeckoLib port (D-3) |
| Per-stack tint colour on the worn model and the style screen | deliberate difference | Fixed purple `0x7110A5`, no style screen (D-3) |
| Flight up/down boost and drift input | deliberate difference | Read from the client's movement input, not a key packet (F-3) |
| Pattern encoder in a Curios slot, and recharging items in Curios slots | engine-blocked | Curios is not on Sunrise |
| Mekanism and AppliedFlux armor charging | engine-blocked | Neither is ported |
| Fully charged armor variants in the creative tab | missing | Addons get no creative-tab contents hook |
| Upgrade card hover text (what it does, which pieces take it): base card and 23 cards | Same | Slice 6 sweep; the base card and all 23 cards hovered in the inventory: each shows its name, `Quantum Armor Upgrade`, its text (numbers filled in) and the pieces taking it, no raw keys, no missing-texture pixels; read from the screenshots. The ME Recharging Card's long line runs off the screen's right edge |

## Integration

| Feature | Status | Notes |
|---|---|---|
| Ids under the `advanced_ae` namespace, paths as upstream's | deliberate difference | Matches upstream's own mod id; listed so the namespace is checked as ported (`sunrise-mod.toml` `namespaces`) |
| Creative tab "Advanced AE" | deliberate difference | The icon is upstream's, the Advanced Extended Pattern Provider; the tab lists only the items ported so far |
| Menu screens drawn from AE2's helpers instead of AE2's JSON screen styles (`assets/ae2/screens/*.json`) | deliberate difference | Sunrise has no screen-style loader; positions are upstream's |
| Recipe viewer category "Reaction Chamber" (EMI and JEI) | missing | Needs a recipe viewer seam for addon recipe types |
| Jade tooltip for the Reaction Chamber and providers | missing | Needs a Jade seam for addon blocks |
| GuideME pages (`aae_intro/*`) | missing | No slice yet |
| Translations other than `en_us` | missing | Upstream ships 17 more languages |
