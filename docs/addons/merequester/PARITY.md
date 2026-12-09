# ME Requester for Sunrise: parity with Java ME Requester 1.2.1

Audited 2026-12-08 against ME Requester 1.2.1 (`1.20.1-forge` @ `411e55d`), on the current source for Sunrise Dev.

**Parity: 74%** (34 of 46 rows are Same). Slice 2 is implemented.

| Status | Rows |
|---|---:|
| Same | 34 |
| deliberate difference | 0 |
| engine-blocked | 1 |
| missing | 3 |
| untested | 8 |

Statuses: **Same** works as in Java, from code and a recorded in-game test. **deliberate difference** works, but differs from Java on purpose. **engine-blocked** needs something Sunrise doesn't offer yet. **missing** is not there. **untested** is ported but has no recorded in-game test, or changed since its last one.

Parity counts only Same rows, so untested rows count against it. A row leaves untested only on in-game evidence; `cargo test` and `cargo build` alone don't count.

Evidence: slice 1 in-game run in [`evidence/mr1/`](evidence/mr1/README.md): `RELEASED = &["merequester"]`, Sunrise Dev `814d486`, `int/mr1` at `f600380`, `pass=18 fail=0 skip=0`, clean game log. It ran on native Linux x86_64, not the Windows PC; the template rule that Linux VM runs are not counted was set aside for these Same rows at the task's direction, and a Windows re-run is still open. Block and item rows are matched id by id against the jar.

Slice 2 in-game run in [`evidence/mr2/`](evidence/mr2/README.md): `fd6e16b` (`int/mr2` at `3e4b4aa` plus the test script), Sunrise Dev `814d486`, `pass=52 fail=0 skip=3`, clean game log, native Linux x86_64 under the same platform exception as slice 1.

Parity sweep in game: `tests/addons/merequester/ingame.sh`, Sunrise Dev `814d486`, `pass=122 fail=0 skip=3`, clean game log, native Linux x86_64 under the same platform exception as slices 1 and 2. Rows marked "Sweep" below come from it; no screenshots or logs are kept in the repository. The sweep fixed two bugs: the requester block had no placement hook (it always faced north) and the Memory Card had no path to the requester's saved export and import.

Every row uses exactly one of the five statuses above. Notes for deliberate difference, engine-blocked and missing rows say what differs or what is needed, with a link to the Sunrise issue where there is one.

## Block

| Feature | Status | Notes |
|---|---|---|
| ME Requester (`merequester:requester`) | Same | Slice 1; placed, joins the grid, menu opens (`evidence/mr1`) |

## Item

| Feature | Status | Notes |
|---|---|---|
| ME Requester Terminal part item (`merequester:requester_terminal`) | Same | Slice 2; named in game, placed by hand as a flat part and on a cable bus side (`evidence/mr2`) |

## Network & Device

| Feature | Status | Notes |
|---|---|---|
| ME grid device node with channel requirement (`GridFlags.REQUIRE_CHANNEL`) | Same | Slice 1; consumes 1 channel, offline when the cable is removed, online when restored |
| Idle power consumption (default 5.0 AE/t) | Same | Sweep; a grid with the requester drew 5.0 AE/t more than the control grid (5.02 with its channel), measured over 100 frozen ticks |
| Exposed grid connections on 5 sides (all except front face) | Same | Sweep; with `facing=north` a powered cable joined on all five other sides and not the front, and for each of the other five facings the front side stayed unjoined |
| 6-way block orientation with vertical spin and `active` blockstate | Same | Sweep; hand placement faces the front back at the placer in all four horizontal directions, up and down, and a vertical front spins with the placer's look. Fixed in the sweep: the block had no placement hook and always faced north |
| Active blockstate lights up when any request slot is non-`IDLE` | Same | Slice 1; `active=true` on `MISSING`, `active=false` after crafting completes |
| ME Requester Terminal joins the grid as a display part with a channel (`AbstractDisplayPart`) | Same | Slice 2; flat and cable bus forms online with `channels=1`, offline when its cable is removed |
| ME Requester Terminal idle power (0.5 AE/t) | Same | Sweep; a hosted terminal and a flat terminal each drew 0.5 AE/t (0.52 with the channel), measured over 100 frozen ticks |
| ME Requester Terminal placed on a cable bus side (and as a flat part block beside a cable) | Same | Slice 2; both placed by hand, and the screen opens from both forms |
| ME Requester Terminal off / on / has-channel models and light while powered | untested | Slice 2; only the powered, has-channel model was looked at; light level not checked |

## Request Loop & Autocrafting

| Feature | Status | Notes |
|---|---|---|
| Configurable request slots (default 5, range 1–64) holding key, threshold amount, batch size, and enabled toggle | untested | Slice 1; five default rows seen, the 1–64 range was not exercised |
| Stock check against ME network storage (`amount_of` / `list`) for both items and fluids | Same | Sweep; items (oak planks, birch planks) and fluids: with 5000 water stored a 3000 request stayed idle and an 8000 request submitted a craft |
| Automatic crafting submission (`CRAFT_LESS` strategy) when stored stock is below threshold | Same | Slice 1; oak logs crafted to 16 oak planks, requester returns to idle. The `CRAFT_LESS` strategy itself is not separately observed |
| Batch size respected on each craft request (minimum 1; defaults to `amount_per_unit` on key assignment) | Same | Sweep; amount 10 with batch 2 stopped at 12 oak planks and with batch 8 at 16 jungle planks, so each request is one batch |
| Request state machine (`IDLE`, `REQUEST`, `PLAN`, `LINK`, `EXPORT`, `MISSING`) | untested | Slice 1; sweep saw `IDLE`, `MISSING`, `PLAN` and `LINK` in the saved slots; `REQUEST` is transient and `EXPORT` is never entered by the port (the logic sends it straight to `IDLE`) |
| Active crafting link tracking and completion/cancellation handling | Same | Sweep; a stalled processing craft kept `LINK` with a saved link id, and cancelling the job in the crafting CPU screen cleared it |
| Missing ingredients detection (`MISSING` status) with automatic retry on later ticks | Same | Sweep; `MISSING` with the red icon and `active=true`, then with birch logs stored the slot retried, crafted four planks and went back to idle and dark |
| Request slot persistence across world save and reload | Same | Slice 1; both configured rows (keys, amounts, batches) shown again after `kit_relaunch` |
| Memory Card settings copy/paste for request configuration | Same | Sweep; sneak-use saved the slots, use pasted key, amount and batch onto a second requester without a link. Fixed in the sweep: nothing called the existing export and import, so the card did nothing |

## Screens & UI

| Feature | Status | Notes |
|---|---|---|
| ME Requester menu & screen (`merequester:requester`) | Same | Slice 1; five rows, opens and takes clicks and typing |
| Ghost key slot (items and fluids) per request row | untested | Sweep; item keys and a fluid key set by block data showed and requested; a fluid key can not be set by hand, since the slot takes the carried item as an item key |
| Per-row enabled toggle checkbox (`StateBox`) | Same | Sweep; clicking the checkbox turned an idle row off and on again, and did nothing while the row was `LINK` |
| Per-row amount and batch numeric input fields with Enter / submit button | Same | Slice 1; typed values applied through the submit button; the Enter key was not driven |
| Per-row status icon and descriptive tooltip (`IDLE`, `MISSING`, `LINK`, `EXPORT`) | untested | Sweep; `IDLE` green, `MISSING` red with "Missing Ingredients" and `LINK` blue with "Crafting" were read in game; `EXPORT` can not be reached, so it was not seen |
| Input locking while a slot is in `LINK` or `EXPORT` status | untested | Sweep; in `LINK` a typed amount and the checkbox changed nothing and the row showed the locked tooltip; `EXPORT` can not be reached |
| ME Requester Terminal menu & screen listing all active requesters on the grid | Same | Slice 2; lists the grid's requesters with their slots |
| Terminal groups requesters by name (anvil name or "ME Requester"), names sorted, then by position sort value | Same | Slice 2; two names sorted, and two requesters under one name in position order |
| Requester anvil name shown in the terminal (`getTerminalName`) | Same | Slice 2; name given by command (`/setblock` components, and a named item then placed by hand); no anvil was used |
| Terminal search box: requester name or any requested item/fluid name; right-click clears | Same | Slice 2; name and item name searches, right-click clear; no fluid name searched |
| "No ME Requesters found!" when nothing is listed (none, filtered out, or offline) | Same | Slice 2; seen for an unmatched search and an offline terminal; a grid with no requester was not tried |
| Remote editing from the terminal: toggle, ghost key, amount and batch with Enter / submit | Same | Slice 2; all four reach the requester and drive autocrafting; item keys only |
| Remote edits refused while the slot is `LINK` or `EXPORT` | untested | Slice 2; crafting is too quick to click into in game |
| Terminal shows requester status changes live | Same | Slice 2; a slot's icon turns from idle to `MISSING` on the open screen |
| Terminal screen closes out of reach (8 blocks) or when the part is removed | Same | Slice 2; closed after teleporting away and after removing the flat part |
| Shift-click an inventory stack into the first free request slot (`transferStackToMenu`) | missing | Slice 2 leaves it out: no quick-move hook for a mod menu without a block entity (`slices/mr2.md` F7, D-mr2-2) |
| Terminal style toolbar button (row count) | missing | Slice 2 draws a fixed six rows: AE2's client terminal style is not exposed to addons (`slices/mr2.md` F8, D-mr2-3) |

## Recipes, Drops & Assets

| Feature | Status | Notes |
|---|---|---|
| ME Requester crafting recipe (`data/merequester/recipe/requester.json`) | Same | Sweep; crafted in a real crafting table from iron ingots, interface, crafting accelerators, engineering processor, copper ingots and an amethyst shard |
| ME Requester loot table and `minecraft:mineable/pickaxe` tag | Same | Sweep; both blocks are in `minecraft:mineable/pickaxe`, and mining the requester with an iron pickaxe dropped the requester item |
| ME Requester blockstates, models, textures, and `en_us` lang keys | Same | Slice 1; block model, textures, `facing` and `active` states and the menu title seen in game |
| ME Requester Terminal crafting recipe (shapeless: illuminated panel, logic processor, ME Requester) | Same | Sweep; crafted shapeless in a real crafting table from a monitor, a logic processor and a requester |
| ME Requester Terminal part models, textures, and `en_us` lang keys | Same | Slice 2; part model, screen texture, item name, title and empty-list text seen in game |
| ME Requester Terminal drops itself when broken or removed | Same | Sweep; mining the flat terminal block with an iron pickaxe dropped the part item; the cable bus form was not mined |

## Config

| Feature | Status | Notes |
|---|---|---|
| Common config keys: `requester.requests` (5, 1..64), `requester.idle_energy` (5.0), `requester.require_channel` (true) | untested | Slice 1 |

## Integration

| Feature | Status | Notes |
|---|---|---|
| JEI ghost-ingredient drag-and-drop into request slots (requester and terminal) | engine-blocked | Builds for Sunrise Dev `814d486` contain no JEI code: the engine never enables the `jei` feature for the built-in JEI ([sunrise#8081](https://github.com/sunrise-org/sunrise/issues/8081)) |
| REI ghost-ingredient drag-and-drop into request slots | missing | REI is not present in Sunrise |
