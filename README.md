# Applied Energistics 2 + Addons for Sunrise (Early Access)

<p align="center"><img src="icon.png" alt="Applied Energistics 2" width="128"></p>

Fork of [Joeypc6/AE2-Sunrise](https://github.com/Joeypc6/AE2-Sunrise) adding public addon seams (`ae2::api`) and
in-fork Sunrise ports of Applied Energistics 2 addons, built as a single native `.smod` on Sunrise's mod API. The Rust
code is a rewrite; no Java code runs.

Applied Energistics 2 is by TeamAppliedEnergistics (LGPL-3.0; textures, models, sounds and guide CC BY-NC-SA 3.0),
ported to Sunrise by Joeypc6. Bundled addon credits and licences (AlmostReliable, GlodBlock & Sea_Kerman, pedroksl &
Jm3, ramidzkh / Applied Energistics) are listed in [`LICENSE`](LICENSE), [`NOTICE`](NOTICE), and [`LICENSES/`](LICENSES/).

**Early Access:** **98% parity** with Java AE2 15.4.12 (see [PARITY.md](PARITY.md): 428 of 435 audited rows `Same` —
365/365 registration rows `Same`, 63/70 behaviour rows `Same`, 4 deliberate differences, 2 engine-blocked, **0 missing**,
1 untested). It is still a large mod on a young modding API — expect rough edges, and report what you find in this
repository's issues.

- **Mod id** `ae2`, **version** 15.4.20 (also owns addon namespaces `merequester`, `extendedae`, `advanced_ae`, `appmek`).
- **Game build:** pinned to Sunrise Dev 2026-12-02, game commit `814d486a73389a36d02a4e5b1e04e43edd13a439`,
  Minecraft 26.3. The launcher compiles the mod from this source against that build; a newer build needs a repinned
  release.
- **Native code is not sandboxed:** the launcher asks you to trust it before building it.
- **Optional:** built-in `jei` (AE2's recipe categories and the terminal's recipe transfer), `jade` (network and part details),
  `guideme` (the W guide), `machine_work` (crafting ETA machine pace). AE2 works without them.

## Addon Seams & Bundled Addons

Public addon seams live in [`src/api/`](src/api/mod.rs) and are specified in [`docs/addon-api.md`](docs/addon-api.md)
(network storage, crafting requests, grid devices, open `KeyType` registry, host/menu registration). Addon modules live
under [`src/addons/`](src/addons/mod.rs) and are enabled via `RELEASED` in `src/addons/mod.rs` as each slice passes
in-game verification and review.

| Addon | Namespace | Upstream | Status on `main` | Docs & Parity |
|---|---|---|---|---|
| **ME Requester** | `merequester` | AlmostReliable (`1.20.1-forge`, LGPL-3.0-only) | **Enabled (Slices 1 & 2)** — ME Requester block (6-way orientation, Memory Card copy/paste), stock check & autocrafting loop, scrollable UI, ME Requester Terminal (part & cable bus, search, remote edits, GuideME pages; 74% strict `Same`, 122/0/3 in-game) | [README](docs/addons/merequester/README.md) · [PARITY](docs/addons/merequester/PARITY.md) |
| **ExtendedAE** | `extendedae` | GlodBlock / Sea_Kerman (`1.20.1-forge`, LGPL-3.0) | **Enabled (Slices 1, 2 & 3a–3e)** — 36-slot Extended Pattern Provider & 2-page Extended Interface, 8× Import/Export Buses, Infinity Cells (water & cobblestone), Extended Pattern Access Terminal (209-wide, dual search, world highlight), in-place upgrades, 9 Specialized Buses (Tag/Mod/Precise Storage & Export, Threshold Export & Level Emitter, Active Formation Plane), Extended Machines & Storage (Ex Drive, 8-thread Ex Molecular Assembler, 4-thread Ex Inscriber, 4-slot Ex Charger, 5-card Ex IO Port, Crystal Fixer, ME Caner, Circuit Cutter, Ingredient Buffer), 6-block Assembler Matrix Multiblock, Wireless Connector/Hub & Setup/Connect Tools, ME Packing Tape & Package, Pattern Modifier, Extended Crafting Terminal & Wireless Ex CT / Ex PAT, 16× Oversize Interface, Silicon Block & Fishbig (65% strict `Same`, 83% working) | [README](docs/addons/extendedae/README.md) · [PARITY](docs/addons/extendedae/PARITY.md) |
| **AdvancedAE** | `advanced_ae` | pedroksl / Jm3 (`forge/1.20.1`, LGPL-3.0) | **Enabled (Slices 1–6)** — Reaction Chamber (9 inputs, 2 fluid tanks, 16 `advanced_ae:reaction` recipes, speed cards, auto-export, inline side-config panel), Quantum Infusion fluid & bucket, 8 quantum materials, 4 Quantum Alloy blocks, Advanced Pattern Provider (block & part), Advanced Extended Pattern Provider, provider upgrades, Advanced Pattern Encoder with directional processing patterns, encoder hotkey & Filtered Import, 8-block Quantum Computer Multiblock (LGPL connected textures, additive multiplier capacity), Quantum Armor (4 pieces) + Quantum Upgrade Base + all 23 Upgrade Cards with hover tooltips, config screens, hotkeys & built-in vanilla 3D worn model (+ optional GeckoLib layer), Quantum Crafter & Quantum Crafter Terminal, ME Stock Export / Import Export / Advanced IO Buses, ME Throughput Monitor & Configurator, and ExtendedAE Circuit Cutter recipe (57% strict `Same`, 69% working) | [README](docs/addons/advanced_ae/README.md) · [PARITY](docs/addons/advanced_ae/PARITY.md) |
| **Applied Mekanistics** | `appmek` | ramidzkh / Applied Energistics (`dev/1.20.1`, LGPL-3.0-or-later + CC BY-NC-SA 3.0 assets) | Planned (gated on a public Sunrise Mekanism port) | — |

## Screenshots

| | |
|---|---|
| ![An ME network: controller, drives, crafting CPU, assemblers and terminals](docs/images/1-network.jpg) | ![The ME terminal with stored and craftable items](docs/images/2-terminal.jpg) |
| ![A crafting plan](docs/images/3-plan.jpg) | ![A meteorite crater with its sky stone core](docs/images/4-meteorite.jpg) |

![Formation Plane menu with wheat seeds in the first filter slot and a Wheat Seeds tooltip](docs/images/5-formation-plane.png)

*Formation Plane filter with wheat seeds selected (unreleased Sunrise Dev cffe922 test build).*

## What is in it

- **ME network:** controllers, cables (glass, covered, smart, dense, in every colour), channels, energy acceptors and
  cells, the network tool's status screen and its upgrade toolbox.
- **Storage:** ME drives and chests, item and fluid cells of every size, portable cells, partitioning, fuzzy cards,
  the IO port, storage and import/export buses, level emitters.
- **Terminals:** ME terminal, crafting terminal (with JEI "+" transfer), pattern encoding terminal, pattern access
  terminal, wireless terminals and the wireless access point.
- **Autocrafting:** crafting CPUs (storage, co-processors, monitors), crafting, processing and smithing patterns,
  pattern providers, molecular assemblers, the crafting status screen with a time-left estimate.
- **The cable bus:** parts and facades sharing one cable block, with their own hit boxes and menus.
- **P2P tunnels** (ME, items, fluids, redstone, light, FE), **spatial storage** (pylons, IO port, cells, anchor), the
  **quantum network bridge**.
- **World:** meteorites with their mysterious cubes and presses, certus quartz growth and the growth accelerator,
  in-world crafting (fluix crystals in water, and the rest), the charger, the inscriber, the entropy manipulator, the
  matter cannon, the Fluix Researcher villager and its trades.
- **Config files** in `config/ae2/`, with AE2's own keys and defaults.

## Not yet as in Java AE2

The full list, feature by feature, is in [PARITY.md](PARITY.md) (recent parity work on this fork added the gated
worker-thread crafting planner + `craftingSimulatedExtraction`, cut 73,003 block states / −64.6%, moved all 68 matter
cannon ammo recipes into data packs, fixed 15 dedicated-server multiplayer sync issues, and verified 63/70 behaviour
rows in-game).

- Legacy helper blocks (`ae2:hz_*`) stay registered so worlds saved before the single cable block still load (trimmed
  from 113,087 to 40,084 total block states; full removal waits on a Sunrise block-id alias/remap API).
- When its owner is online, a formation plane places as AE2's default fake player instead of as its owner.
- 27 of the 120 guide pages are missing their box, line and diamond annotations.
- Developer test plots port 5 of Java's 63 plots.
- Quartz fixture client sparks do not yet appear in-game.
- On Sunrise Dev 814d486, builds have no JEI integration
  ([sunrise#8081](https://github.com/sunrise-org/sunrise/issues/8081)); JEI's transformation, entropy, certus growth
  and condenser pages don't follow data packs.
- Spatial storage moves a region over a few ticks rather than one, and a plot's entities move only once the spatial
  dimension is active ([sunrise#6121](https://github.com/sunrise-org/sunrise/issues/6121)).

## Building it yourself

`cargo sunrise-mod check` and `cargo sunrise-mod build` in this folder, with the Sunrise mod tool for the pinned build.
