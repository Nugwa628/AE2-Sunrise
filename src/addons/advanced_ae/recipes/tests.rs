use super::*;
use mod_api::serde_json;
use mod_api::{Ingredient, Recipe, RecipeJsonError};

/// Serves recipe files and the tags they name.
struct Stub(Vec<(&'static str, &'static str)>);

impl mod_api::prelude::RecipesHost for Stub {
    fn recipes_of_type(&self, kind: &str) -> Arc<[Recipe]> {
        assert_eq!(kind, REACTION);
        self.0
            .iter()
            .map(|(name, json)| {
                let json: Value = serde_json::from_str(json).unwrap();
                Recipe::new(format!("advanced_ae:{name}"), REACTION, Arc::new(json))
            })
            .collect()
    }

    fn recipe_ingredient(&self, json: &str) -> Result<Option<Ingredient>, RecipeJsonError> {
        let items: &[&str] = match json {
            r##""#c:dusts/redstone""## => &["minecraft:redstone", "test:redstone"],
            r##""#c:certus_quartz_dusts""## => &["ae2:certus_quartz_dust"],
            r##""#c:ender_pearl_dusts""## => &["ae2:ender_dust"],
            _ => return Ok(None),
        };
        Ok(Some(Ingredient::of(items.iter().map(|i| (*i).to_owned()).collect())))
    }
}

impl Host for Stub {}
mod_api::impl_host_areas!(Stub, except(recipes));

const CERTUSCHARGER: &str = r##"{"type":"advanced_ae:reaction","energy":1300000,
    "fluid":{"fluidStack":{"Amount":1000,"FluidName":"minecraft:water"}},
    "input_items":[{"amount":64,"ingredient":"ae2:certus_quartz_crystal"}],
    "output":{"#":64,"#c":"ae2:i","id":"ae2:charged_certus_quartz_crystal"}}"##;

struct Expected {
    name: &'static str,
    json: &'static str,
    inputs: &'static [(&'static str, u32)],
    fluid: (&'static str, i32),
    output: Made,
    energy: i64,
}

enum Made {
    Item(&'static str, u32),
    Fluid(&'static str, i32),
}

const CHARGED: &str = "ae2:charged_certus_quartz_crystal";
const WATER: &str = "minecraft:water";

const SLICE1: [Expected; 11] = [
    Expected {
        name: "certuscharger",
        json: CERTUSCHARGER,
        inputs: &[("ae2:certus_quartz_crystal", 64)],
        fluid: (WATER, 1000),
        output: Made::Item(CHARGED, 64),
        energy: 1_300_000,
    },
    Expected {
        name: "quartzcrystal",
        json: r##"{"type":"advanced_ae:reaction","energy":50000,
            "fluid":{"fluidStack":{"Amount":500,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":16,"ingredient":"ae2:charged_certus_quartz_crystal"},
                           {"amount":16,"ingredient":"#c:certus_quartz_dusts"}],
            "output":{"#":64,"#c":"ae2:i","id":"ae2:certus_quartz_crystal"}}"##,
        inputs: &[(CHARGED, 16), ("ae2:certus_quartz_dust", 16)],
        fluid: (WATER, 500),
        output: Made::Item("ae2:certus_quartz_crystal", 64),
        energy: 50_000,
    },
    Expected {
        name: "fluixcrystals",
        json: r##"{"type":"advanced_ae:reaction","energy":200000,
            "fluid":{"fluidStack":{"Amount":500,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":16,"ingredient":"ae2:charged_certus_quartz_crystal"},
                           {"amount":16,"ingredient":"minecraft:redstone"},
                           {"amount":16,"ingredient":"minecraft:quartz"}],
            "output":{"#":64,"#c":"ae2:i","id":"ae2:fluix_crystal"}}"##,
        inputs: &[(CHARGED, 16), ("minecraft:redstone", 16), ("minecraft:quartz", 16)],
        fluid: (WATER, 500),
        output: Made::Item("ae2:fluix_crystal", 64),
        energy: 200_000,
    },
    Expected {
        name: "fluixcrystalfromdust",
        json: r##"{"type":"advanced_ae:reaction","energy":100000,
            "fluid":{"fluidStack":{"Amount":500,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":32,"ingredient":"ae2:charged_certus_quartz_crystal"},
                           {"amount":32,"ingredient":"ae2:fluix_dust"}],
            "output":{"#":64,"#c":"ae2:i","id":"ae2:fluix_crystal"}}"##,
        inputs: &[(CHARGED, 32), ("ae2:fluix_dust", 32)],
        fluid: (WATER, 500),
        output: Made::Item("ae2:fluix_crystal", 64),
        energy: 100_000,
    },
    Expected {
        name: "damagedbudding",
        json: r##"{"type":"advanced_ae:reaction","energy":100000,
            "fluid":{"fluidStack":{"Amount":1000,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":8,"ingredient":"ae2:charged_certus_quartz_crystal"},
                           {"amount":8,"ingredient":"ae2:quartz_block"}],
            "output":{"#":8,"#c":"ae2:i","id":"ae2:damaged_budding_quartz"}}"##,
        inputs: &[(CHARGED, 8), ("ae2:quartz_block", 8)],
        fluid: (WATER, 1000),
        output: Made::Item("ae2:damaged_budding_quartz", 8),
        energy: 100_000,
    },
    Expected {
        name: "chippedbudding",
        json: r##"{"type":"advanced_ae:reaction","energy":200000,
            "fluid":{"fluidStack":{"Amount":1000,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":8,"ingredient":"ae2:charged_certus_quartz_crystal"},
                           {"amount":8,"ingredient":"ae2:damaged_budding_quartz"}],
            "output":{"#":8,"#c":"ae2:i","id":"ae2:chipped_budding_quartz"}}"##,
        inputs: &[(CHARGED, 8), ("ae2:damaged_budding_quartz", 8)],
        fluid: (WATER, 1000),
        output: Made::Item("ae2:chipped_budding_quartz", 8),
        energy: 200_000,
    },
    Expected {
        name: "flawedbudding",
        json: r##"{"type":"advanced_ae:reaction","energy":300000,
            "fluid":{"fluidStack":{"Amount":1000,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":8,"ingredient":"ae2:charged_certus_quartz_crystal"},
                           {"amount":8,"ingredient":"ae2:chipped_budding_quartz"}],
            "output":{"#":8,"#c":"ae2:i","id":"ae2:flawed_budding_quartz"}}"##,
        inputs: &[(CHARGED, 8), ("ae2:chipped_budding_quartz", 8)],
        fluid: (WATER, 1000),
        output: Made::Item("ae2:flawed_budding_quartz", 8),
        energy: 300_000,
    },
    Expected {
        name: "singularity",
        json: r##"{"type":"advanced_ae:reaction","energy":1000000,
            "fluid":{"fluidStack":{"Amount":100,"FluidName":"minecraft:lava"}},
            "input_items":[{"amount":64,"ingredient":"ae2:matter_ball"}],
            "output":{"#":1,"#c":"ae2:i","id":"ae2:singularity"}}"##,
        inputs: &[("ae2:matter_ball", 64)],
        fluid: ("minecraft:lava", 100),
        output: Made::Item("ae2:singularity", 1),
        energy: 1_000_000,
    },
    Expected {
        name: "logic_processor_chamber",
        json: r##"{"type":"advanced_ae:reaction","energy":20000,
            "fluid":{"fluidStack":{"Amount":100,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":4,"ingredient":"ae2:printed_logic_processor"},
                           {"amount":4,"ingredient":"ae2:printed_silicon"},
                           {"amount":4,"ingredient":"#c:dusts/redstone"}],
            "output":{"#":4,"#c":"ae2:i","id":"ae2:logic_processor"}}"##,
        inputs: &[("ae2:printed_logic_processor", 4), ("ae2:printed_silicon", 4), ("test:redstone", 4)],
        fluid: (WATER, 100),
        output: Made::Item("ae2:logic_processor", 4),
        energy: 20_000,
    },
    Expected {
        name: "calculation_processor_chamber",
        json: r##"{"type":"advanced_ae:reaction","energy":20000,
            "fluid":{"fluidStack":{"Amount":100,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":4,"ingredient":"ae2:printed_calculation_processor"},
                           {"amount":4,"ingredient":"ae2:printed_silicon"},
                           {"amount":4,"ingredient":"#c:dusts/redstone"}],
            "output":{"#":4,"#c":"ae2:i","id":"ae2:calculation_processor"}}"##,
        inputs: &[("ae2:printed_calculation_processor", 4), ("ae2:printed_silicon", 4), ("test:redstone", 4)],
        fluid: (WATER, 100),
        output: Made::Item("ae2:calculation_processor", 4),
        energy: 20_000,
    },
    Expected {
        name: "engineering_processor_chamber",
        json: r##"{"type":"advanced_ae:reaction","energy":20000,
            "fluid":{"fluidStack":{"Amount":100,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":4,"ingredient":"ae2:printed_engineering_processor"},
                           {"amount":4,"ingredient":"ae2:printed_silicon"},
                           {"amount":4,"ingredient":"#c:dusts/redstone"}],
            "output":{"#":4,"#c":"ae2:i","id":"ae2:engineering_processor"}}"##,
        inputs: &[("ae2:printed_engineering_processor", 4), ("ae2:printed_silicon", 4), ("test:redstone", 4)],
        fluid: (WATER, 100),
        output: Made::Item("ae2:engineering_processor", 4),
        energy: 20_000,
    },
];

fn parsed(json: &str) -> Result<Reaction, &'static str> {
    parse(&Stub(Vec::new()), "advanced_ae:test", &serde_json::from_str(json).unwrap())
}

const INFUSION: &str = "advanced_ae:quantum_infusion_source";

const SLICE2: [Expected; 5] = [
    Expected {
        name: "shatteredsingularity",
        json: include_str!("../../../../data/advanced_ae/recipe/reaction/shatteredsingularity.json"),
        inputs: &[("ae2:singularity", 1), ("ae2:ender_dust", 2), ("ae2:sky_dust", 2)],
        fluid: ("minecraft:lava", 100),
        output: Made::Item("advanced_ae:shattered_singularity", 2),
        energy: 200_000,
    },
    Expected {
        name: "quantum_infusion",
        json: include_str!("../../../../data/advanced_ae/recipe/reaction/quantum_infusion.json"),
        inputs: &[("advanced_ae:quantum_infused_dust", 1)],
        fluid: (WATER, 4000),
        output: Made::Fluid(INFUSION, 1000),
        energy: 20_000,
    },
    Expected {
        name: "quantum_alloy",
        json: include_str!("../../../../data/advanced_ae/recipe/reaction/quantum_alloy.json"),
        inputs: &[("minecraft:copper_ingot", 4), ("advanced_ae:shattered_singularity", 4), ("ae2:singularity", 4)],
        fluid: (INFUSION, 1000),
        output: Made::Item("advanced_ae:quantum_alloy", 1),
        energy: 200_000,
    },
    Expected {
        name: "quantum_alloy_plate",
        json: include_str!("../../../../data/advanced_ae/recipe/reaction/quantum_alloy_plate.json"),
        inputs: &[("advanced_ae:quantum_alloy", 8), ("minecraft:netherite_ingot", 2), ("minecraft:nether_star", 1)],
        fluid: (INFUSION, 1000),
        output: Made::Item("advanced_ae:quantum_alloy_plate", 1),
        energy: 1_000_000,
    },
    Expected {
        name: "quantum_processor_chamber",
        json: include_str!("../../../../data/advanced_ae/recipe/reaction/quantum_processor_chamber.json"),
        inputs: &[("advanced_ae:printed_quantum_processor", 4), ("ae2:printed_silicon", 4), ("test:redstone", 4)],
        fluid: (WATER, 100),
        output: Made::Item("advanced_ae:quantum_processor", 4),
        energy: 20_000,
    },
];

fn assert_parses(files: &[Expected]) {
    for want in files {
        let got = parsed(want.json).unwrap_or_else(|field| panic!("{}: bad {field}", want.name));
        assert_eq!(got.inputs.len(), want.inputs.len(), "{}", want.name);
        for (input, (item, amount)) in got.inputs.iter().zip(want.inputs) {
            assert!(input.ids.contains(*item), "{}: {item} not in {:?}", want.name, input.ids);
            assert_eq!(input.amount, *amount, "{}", want.name);
        }
        assert_eq!((got.fluid.fluid.as_str(), got.fluid.amount), want.fluid, "{}", want.name);
        let output = match want.output {
            Made::Item(id, count) => Output::Item { id: id.into(), count },
            Made::Fluid(id, amount) => Output::Fluid { id: id.into(), amount },
        };
        assert_eq!(got.output, output, "{}", want.name);
        assert_eq!(got.energy, want.energy, "{}", want.name);
    }
}

#[test]
fn every_slice1_file_parses() {
    assert_parses(&SLICE1);
}

#[test]
fn every_shipped_slice2_file_parses() {
    assert_parses(&SLICE2);
}

struct Crafted {
    name: &'static str,
    json: &'static str,
    shaped: bool,
    grid: &'static [&'static [&'static str]],
    result: &'static str,
}

const SLICE3: [Crafted; 7] = [
    Crafted {
        name: "smalladvpatpro",
        json: include_str!("../../../../data/advanced_ae/recipe/smalladvpatpro.json"),
        shaped: true,
        grid: &[&["ae2:pattern_provider", "minecraft:redstone"], &["minecraft:ender_pearl", "ae2:logic_processor"]],
        result: "advanced_ae:small_adv_pattern_provider",
    },
    Crafted {
        name: "smalladvpatpro2",
        json: include_str!("../../../../data/advanced_ae/recipe/smalladvpatpro2.json"),
        shaped: false,
        grid: &[&["advanced_ae:small_adv_pattern_provider_part"]],
        result: "advanced_ae:small_adv_pattern_provider",
    },
    Crafted {
        name: "smalladvpatpropart",
        json: include_str!("../../../../data/advanced_ae/recipe/smalladvpatpropart.json"),
        shaped: false,
        grid: &[&["advanced_ae:small_adv_pattern_provider"]],
        result: "advanced_ae:small_adv_pattern_provider_part",
    },
    Crafted {
        name: "eaeadvpatpro",
        json: include_str!("../../../../data/advanced_ae/recipe/eaeadvpatpro.json"),
        shaped: true,
        grid: &[&["extendedae:ex_pattern_provider", "minecraft:redstone"], &["minecraft:ender_pearl", "ae2:logic_processor"]],
        result: "advanced_ae:adv_pattern_provider",
    },
    Crafted {
        name: "smallappupgrade",
        json: include_str!("../../../../data/advanced_ae/recipe/smallappupgrade.json"),
        shaped: true,
        grid: &[&["#c:ingots", "minecraft:redstone"], &["minecraft:ender_pearl", "ae2:logic_processor"]],
        result: "advanced_ae:adv_pattern_provider_upgrade",
    },
    Crafted {
        name: "largeappupgrade",
        json: include_str!("../../../../data/advanced_ae/recipe/largeappupgrade.json"),
        shaped: true,
        grid: &[&["#c:ingots", "ae2:capacity_card"], &["ae2:capacity_card", "ae2:engineering_processor"]],
        result: "advanced_ae:adv_pattern_provider_capacity_upgrade",
    },
    Crafted {
        name: "advpartenc",
        json: include_str!("../../../../data/advanced_ae/recipe/advpartenc.json"),
        shaped: true,
        grid: &[
            &["ae2:charged_certus_quartz_crystal", "minecraft:redstone", "ae2:charged_certus_quartz_crystal"],
            &["minecraft:redstone", "ae2:engineering_processor", "minecraft:redstone"],
            &["ae2:charged_certus_quartz_crystal", "minecraft:redstone", "ae2:charged_certus_quartz_crystal"],
        ],
        result: "advanced_ae:adv_pattern_encoder",
    },
];

fn registered(id: &str) -> bool {
    let shipped = |file: String| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(file).is_file();
    if let Some((ns, path)) = id.strip_prefix('#').and_then(|tag| tag.split_once(':')) {
        return shipped(format!("data/{ns}/tags/item/{path}.json"));
    }
    match id.split_once(':') {
        Some(("minecraft", _)) => true,
        Some((ns, path)) => ["item", "block"].iter().any(|kind| shipped(format!("data/{ns}/sunrise/{kind}/{path}.json"))),
        None => false,
    }
}

fn assert_crafted(files: &[Crafted]) {
    for want in files {
        let json: Value = serde_json::from_str(want.json).unwrap_or_else(|e| panic!("{}: {e}", want.name));
        let id = |v: &Value| v.as_str().unwrap_or_else(|| panic!("{}: not an id: {v}", want.name)).to_owned();
        let grid: Vec<Vec<String>> = if want.shaped {
            assert_eq!(json["type"], "minecraft:crafting_shaped", "{}", want.name);
            let rows: Vec<String> = json["pattern"].as_array().unwrap().iter().map(&id).collect();
            let symbols: HashSet<char> = rows.iter().flat_map(|row| row.chars()).filter(|c| *c != ' ').collect();
            assert_eq!(json["key"].as_object().unwrap().len(), symbols.len(), "{}: unused key", want.name);
            let cell = |c: char| if c == ' ' { String::new() } else { id(&json["key"][c.to_string()]) };
            rows.iter().map(|row| row.chars().map(cell).collect()).collect()
        } else {
            assert_eq!(json["type"], "minecraft:crafting_shapeless", "{}", want.name);
            vec![json["ingredients"].as_array().unwrap().iter().map(&id).collect()]
        };
        assert_eq!(grid, want.grid, "{}", want.name);
        assert_eq!(json["result"], serde_json::json!({ "id": want.result }), "{}", want.name);
        for used in grid.iter().flatten().map(String::as_str).filter(|id| !id.is_empty()).chain([want.result]) {
            assert!(registered(used), "{}: {used} is not registered", want.name);
        }
    }
}

#[test]
fn every_slice3_crafting_file_parses_and_names_registered_ids() {
    assert_crafted(&SLICE3);
}

struct Shaped {
    name: &'static str,
    json: &'static str,
    pattern: [&'static str; 3],
    keys: &'static [(char, &'static str)],
    result: &'static str,
}

macro_rules! shaped {
    ($name:literal, $pattern:expr, $keys:expr, $result:expr) => {
        Shaped {
            name: $name,
            json: include_str!(concat!("../../../../data/advanced_ae/recipe/", $name, ".json")),
            pattern: $pattern,
            keys: &$keys,
            result: $result,
        }
    };
}

const BASE: (char, &str) = ('C', "advanced_ae:quantum_upgrade_base");
const ALLOY: &str = "advanced_ae:quantum_alloy";
const PLATE: &str = "advanced_ae:quantum_alloy_plate";
const PROCESSOR: &str = "advanced_ae:quantum_processor";
const STORAGE: &str = "advanced_ae:quantum_storage_component";
const WAP: &str = "ae2:wireless_access_point";
const SPEED: &str = "ae2:speed_card";
const REDSTONE: &str = "#c:dusts/redstone";

macro_rules! armor {
    ($name:literal, $piece:literal) => {
        shaped!(
            $name,
            ["PWP", "PNP", "AQA"],
            [('P', PROCESSOR), ('W', WAP), ('N', concat!("minecraft:netherite_", $piece)), ('A', PLATE), ('Q', STORAGE)],
            concat!("advanced_ae:quantum_", $piece)
        )
    };
}

const SLICE5: [Shaped; 28] = [
    armor!("quantum_helmet", "helmet"),
    armor!("quantum_chest", "chestplate"),
    armor!("quantum_leggings", "leggings"),
    armor!("quantum_boots", "boots"),
    shaped!("quantum_base_card", [" Q ", "QPQ", " Q "], [('Q', PROCESSOR), ('P', PLATE)], BASE.1),
    shaped!("walk_speed_card", [" R ", "ACA", " R "], [BASE, ('A', SPEED), ('R', REDSTONE)], "advanced_ae:walk_speed_card"),
    shaped!("sprint_speed_card", ["ARA", "RCR", "ARA"], [BASE, ('A', SPEED), ('R', REDSTONE)], "advanced_ae:sprint_speed_card"),
    shaped!("step_assist_card", [" S ", "SCS", " S "], [BASE, ('S', "advanced_ae:quantum_alloy_stairs")], "advanced_ae:step_assist_card"),
    shaped!(
        "jump_height_card",
        [" C ", " G ", "BEB"],
        [BASE, ('G', "minecraft:gunpowder"), ('B', "minecraft:blaze_powder"), ('E', "minecraft:end_crystal")],
        "advanced_ae:jump_height_card"
    ),
    shaped!(
        "lava_immunity_card",
        [" T ", " C ", "QLQ"],
        [BASE, ('T', "minecraft:totem_of_undying"), ('Q', "ae2:quartz_glass"), ('L', "minecraft:lava_bucket")],
        "advanced_ae:lava_immunity_card"
    ),
    shaped!(
        "flight_card",
        ["PEP", "FCF", "PTP"],
        [BASE, ('P', PLATE), ('E', "minecraft:elytra"), ('F', "minecraft:feather"), ('T', "minecraft:tnt")],
        "advanced_ae:flight_card"
    ),
    shaped!(
        "water_breathing_card",
        [" E ", "PCP", " H "],
        [BASE, ('E', "ae2:entropy_manipulator"), ('P', "minecraft:pufferfish"), ('H', "minecraft:heart_of_the_sea")],
        "advanced_ae:water_breathing_card"
    ),
    shaped!(
        "auto_feed_card",
        [" W ", "ACM", " E "],
        [BASE, ('W', WAP), ('A', "minecraft:golden_carrot"), ('M', "minecraft:glistering_melon_slice"), ('E', "minecraft:enchanted_golden_apple")],
        "advanced_ae:auto_feeding_card"
    ),
    shaped!(
        "auto_stock_card",
        [" W ", "BCB", " M "],
        [BASE, ('W', WAP), ('B', "minecraft:shulker_box"), ('M', "ae2:controller")],
        "advanced_ae:auto_stock_card"
    ),
    shaped!("magnet_card", ["IIA", "IC ", "IIA"], [BASE, ('I', "minecraft:iron_ingot"), ('A', ALLOY)], "advanced_ae:magnet_card"),
    shaped!(
        "hp_buffer_card",
        [" T ", "ICO", " E "],
        [BASE, ('T', "minecraft:totem_of_undying"), ('I', "ae2:import_bus"), ('O', "ae2:export_bus"), ('E', "ae2:portable_item_cell_64k")],
        "advanced_ae:hp_buffer_card"
    ),
    shaped!(
        "evasion_card",
        ["PSP", "HCH", "PSP"],
        [BASE, ('P', PLATE), ('S', SPEED), ('H', "minecraft:rabbit_hide")],
        "advanced_ae:evasion_card"
    ),
    shaped!(
        "regeneration_card",
        [" A ", "RCM", " O "],
        [BASE, ('A', "minecraft:cake"), ('R', "minecraft:cooked_rabbit"), ('M', "minecraft:mushroom_stew"), ('O', "minecraft:cookie")],
        "advanced_ae:regeneration_card"
    ),
    shaped!(
        "strength_card",
        [" N ", "FCQ", " D "],
        [BASE, ('N', "minecraft:netherite_sword"), ('F', "ae2:fluix_sword"), ('Q', "ae2:certus_quartz_sword"), ('D', "minecraft:diamond_sword")],
        "advanced_ae:strength_card"
    ),
    shaped!("attack_speed_card", ["SSS", "QCQ", "SSS"], [BASE, ('S', SPEED), ('Q', PROCESSOR)], "advanced_ae:attack_speed_card"),
    shaped!(
        "luck_card",
        ["AFA", "NCN", "AFA"],
        [BASE, ('A', "minecraft:amethyst_block"), ('F', "minecraft:rabbit_foot"), ('N', "minecraft:nether_star")],
        "advanced_ae:luck_card"
    ),
    shaped!(
        "reach_card",
        ["E E", "OCO", "S S"],
        [BASE, ('E', "minecraft:end_rod"), ('O', "minecraft:lightning_rod"), ('S', "minecraft:echo_shard")],
        "advanced_ae:reach_card"
    ),
    shaped!(
        "swim_speed_card",
        [" B ", "HCH", " R "],
        [BASE, ('B', "minecraft:oak_boat"), ('H', "minecraft:heart_of_the_sea"), ('R', "minecraft:firework_rocket")],
        "advanced_ae:swim_speed_card"
    ),
    shaped!(
        "night_vision_card",
        [" B ", "GCG", " S "],
        [BASE, ('B', "minecraft:beacon"), ('G', "minecraft:glowstone_dust"), ('S', "minecraft:sea_lantern")],
        "advanced_ae:night_vision_card"
    ),
    shaped!(
        "flight_drift_card",
        [" R ", "QCQ", " L "],
        [BASE, ('R', "minecraft:recovery_compass"), ('Q', PROCESSOR), ('L', "minecraft:lodestone")],
        "advanced_ae:flight_drift_card"
    ),
    shaped!(
        "recharging_card",
        ["SWS", "QCQ", "EDE"],
        [BASE, ('S', "ae2:charged_staff"), ('W', WAP), ('Q', PROCESSOR), ('E', "ae2:energy_card"), ('D', "ae2:dense_energy_cell")],
        "advanced_ae:recharging_card"
    ),
    shaped!(
        "portable_workbench_card",
        [" W ", "PCP", "ABA"],
        [BASE, ('W', WAP), ('P', PROCESSOR), ('A', ALLOY), ('B', "ae2:cell_workbench")],
        "advanced_ae:portable_workbench_card"
    ),
    shaped!(
        "pick_craft_card",
        [" W ", "PCP", "ABA"],
        [BASE, ('W', WAP), ('P', PROCESSOR), ('A', ALLOY), ('B', "minecraft:crafting_table")],
        "advanced_ae:pick_craft_card"
    ),
];

const SLICE5_RESETS: [(&str, &str); 4] = [
    ("advanced_ae:quantum_helmet", include_str!("../../../../data/advanced_ae/recipe/quantum_helmet_item_reset.json")),
    ("advanced_ae:quantum_chestplate", include_str!("../../../../data/advanced_ae/recipe/quantum_chestplate_item_reset.json")),
    ("advanced_ae:quantum_leggings", include_str!("../../../../data/advanced_ae/recipe/quantum_leggings_item_reset.json")),
    ("advanced_ae:quantum_boots", include_str!("../../../../data/advanced_ae/recipe/quantum_boots_item_reset.json")),
];

#[test]
fn every_slice5_crafting_file_matches_upstream_and_names_known_ids() {
    let made: HashSet<&str> = SLICE5.iter().map(|want| want.result).collect();
    assert_eq!(made.len(), SLICE5.len());
    for want in &SLICE5 {
        let json: Value = serde_json::from_str(want.json).unwrap_or_else(|e| panic!("{}: {e}", want.name));
        let key: serde_json::Map<String, Value> = want.keys.iter().map(|(c, id)| (c.to_string(), Value::from(*id))).collect();
        let symbols: HashSet<char> = want.pattern.iter().flat_map(|row| row.chars()).filter(|c| *c != ' ').collect();
        assert_eq!(symbols, want.keys.iter().map(|(c, _)| *c).collect(), "{}", want.name);
        let file = serde_json::json!({
            "type": "minecraft:crafting_shaped",
            "category": "misc",
            "key": key,
            "pattern": want.pattern,
            "result": { "id": want.result },
            "show_notification": true,
        });
        assert_eq!(json, file, "{}", want.name);
        for (_, used) in want.keys {
            assert!(registered(used), "{}: {used} is not registered", want.name);
        }
    }
    for (piece, json) in SLICE5_RESETS {
        assert!(made.contains(piece), "{piece}");
        let file = serde_json::json!({
            "type": "minecraft:crafting_shapeless",
            "category": "misc",
            "ingredients": [piece],
            "result": { "id": piece },
        });
        assert_eq!(serde_json::from_str::<Value>(json).unwrap(), file, "{piece}");
    }
}

#[test]
fn load_sorts_by_id_and_skips_a_file_without_energy() {
    const NO_ENERGY: &str = r##"{"type":"advanced_ae:reaction",
        "fluid":{"fluidStack":{"Amount":1000,"FluidName":"minecraft:water"}},
        "input_items":[{"amount":64,"ingredient":"ae2:certus_quartz_crystal"}],
        "output":{"#":64,"#c":"ae2:i","id":"ae2:charged_certus_quartz_crystal"}}"##;
    assert_eq!(parsed(NO_ENERGY).unwrap_err(), "energy");
    let host = Stub(vec![("b", CERTUSCHARGER), ("broken", NO_ENERGY), ("a", CERTUSCHARGER)]);
    let ids: Vec<String> = load(&host).into_iter().map(|r| r.id).collect();
    assert_eq!(ids, ["advanced_ae:a", "advanced_ae:b"]);
}

#[test]
fn bad_fields_are_named() {
    let good: Value = serde_json::from_str(CERTUSCHARGER).unwrap();
    for (pointer, bad, field) in [
        ("/input_items/0/amount", Value::from(0), "input_items.amount"),
        ("/input_items/0/ingredient", Value::from("#c:unknown"), "input_items.ingredient"),
        ("/fluid/fluidStack/Amount", Value::from("1000"), "fluid.fluidStack.Amount"),
        ("/fluid/fluidStack/FluidName", Value::from(""), "fluid.fluidStack.FluidName"),
        ("/output/#c", Value::from("ae2:x"), "output.#c"),
        ("/output/#", Value::from(-1), "output.#"),
    ] {
        let mut json = good.clone();
        *json.pointer_mut(pointer).unwrap() = bad;
        assert_eq!(parse(&Stub(Vec::new()), "advanced_ae:test", &json).unwrap_err(), field, "{pointer}");
    }
}

#[test]
fn ingredients_take_every_form() {
    let host = Stub(Vec::new());
    let ids = |json: &str| {
        ingredient_ids(&host, &serde_json::from_str(json).unwrap()).map(|ids| {
            let mut ids: Vec<String> = ids.into_iter().collect();
            ids.sort();
            ids
        })
    };
    let redstone = Some(vec!["minecraft:redstone".to_owned(), "test:redstone".to_owned()]);
    assert_eq!(ids(r##""#c:dusts/redstone""##), redstone);
    assert_eq!(ids(r#"{"tag":"c:dusts/redstone"}"#), redstone);
    assert_eq!(ids(r#""quartz""#), Some(vec!["minecraft:quartz".to_owned()]));
    assert_eq!(ids(r#"{"item":"ae2:silicon"}"#), Some(vec!["ae2:silicon".to_owned()]));
    assert_eq!(
        ids(r##"["ae2:silicon",{"item":"minecraft:quartz"},{"tag":"c:certus_quartz_dusts"}]"##),
        Some(vec!["ae2:certus_quartz_dust".to_owned(), "ae2:silicon".to_owned(), "minecraft:quartz".to_owned()])
    );
    for bad in [r#""""#, "[]", "5", "{}", r#"["ae2:silicon",5]"#, r##""#c:unknown""##] {
        assert_eq!(ids(bad), None, "{bad}");
    }
}

#[test]
fn a_fluid_output_parses() {
    let quantum_infusion = parsed(
        r##"{"type":"advanced_ae:reaction","energy":20000,
            "fluid":{"fluidStack":{"Amount":4000,"FluidName":"minecraft:water"}},
            "input_items":[{"amount":1,"ingredient":{"item":"advanced_ae:quantum_infused_dust"}}],
            "output":{"#":1000,"#c":"ae2:f","id":"advanced_ae:quantum_infusion_source"}}"##,
    )
    .unwrap();
    assert_eq!(quantum_infusion.output, Output::Fluid { id: "advanced_ae:quantum_infusion_source".into(), amount: 1000 });
}

#[test]
fn each_item_input_must_sit_in_one_slot() {
    let all = [parsed(CERTUSCHARGER).unwrap()];
    let quartz = "ae2:certus_quartz_crystal";
    let water = Some((WATER, 1000));
    assert!(find(&all, &[Some((quartz, 32)), Some((quartz, 32))], water).is_none());
    assert!(find(&all, &[None, Some((quartz, 64))], water).is_some());
    assert!(find(&all, &[Some((quartz, 64))], Some((WATER, 999))).is_none());
    assert!(find(&all, &[Some((quartz, 64))], Some(("minecraft:lava", 1000))).is_none());
    assert!(find(&all, &[Some((quartz, 64))], None).is_none());
}

#[test]
fn the_first_match_wins() {
    let all = load(&Stub(vec![("b", CERTUSCHARGER), ("a", CERTUSCHARGER)]));
    let slots = [Some(("ae2:certus_quartz_crystal", 64))];
    assert_eq!(find(&all, &slots, Some((WATER, 1000))).unwrap().id, "advanced_ae:a");
}

fn six_of_a() -> Reaction {
    Reaction {
        id: "advanced_ae:test".into(),
        inputs: vec![ItemInput { ids: HashSet::from(["test:a".to_owned()]), amount: 6 }],
        fluid: FluidInput { fluid: WATER.into(), amount: 100 },
        output: Output::Item { id: "test:b".into(), count: 1 },
        energy: 1,
    }
}

#[test]
fn consume_walks_the_matching_slots() {
    let stack = |id: &str, count| Some((id.to_owned(), count));
    let mut items = [stack("test:a", 4), stack("test:other", 9), None, stack("test:a", 4)];
    let mut fluid = Some((WATER.to_owned(), 250));
    consume(&six_of_a(), &mut items, &mut fluid);
    assert_eq!(items, [None, stack("test:other", 9), None, stack("test:a", 2)]);
    assert_eq!(fluid, Some((WATER.to_owned(), 150)));

    let mut fluid = Some((WATER.to_owned(), 100));
    consume(&six_of_a(), &mut items, &mut fluid);
    assert_eq!(fluid, None);
}

#[test]
fn only_recipe_items_are_ingredients() {
    let all = [six_of_a()];
    assert!(is_ingredient(&all, "test:a"));
    assert!(!is_ingredient(&all, "test:b"));
}

#[test]
fn the_cache_holds_until_forgotten_and_never_keeps_an_empty_list() {
    forget_all();
    let empty = Stub(Vec::new());
    let full = Stub(vec![("certuscharger", CERTUSCHARGER)]);
    assert!(all(&empty).is_empty());
    assert_eq!(all(&full).len(), 1);
    assert_eq!(all(&empty).len(), 1);
    forget_all();
    assert!(all(&empty).is_empty());
}

const SLICE6: [Crafted; 7] = [
    Crafted {
        name: "quantumcrafter",
        json: include_str!("../../../../data/advanced_ae/recipe/quantumcrafter.json"),
        shaped: true,
        grid: &[
            &["advanced_ae:shattered_singularity", "advanced_ae:quantum_accelerator", "advanced_ae:shattered_singularity"],
            &["ae2:cell_component_64k", "advanced_ae:quantum_unit", "ae2:cell_component_64k"],
            &["advanced_ae:shattered_singularity", "advanced_ae:quantum_accelerator", "advanced_ae:shattered_singularity"],
        ],
        result: "advanced_ae:quantum_crafter",
    },
    Crafted {
        name: "quantum_crafter_terminal",
        json: include_str!("../../../../data/advanced_ae/recipe/quantum_crafter_terminal.json"),
        shaped: false,
        grid: &[&["ae2:pattern_access_terminal", "advanced_ae:quantum_processor"]],
        result: "advanced_ae:quantum_crafter_terminal",
    },
    Crafted {
        name: "stock_export_bus",
        json: include_str!("../../../../data/advanced_ae/recipe/stock_export_bus.json"),
        shaped: true,
        grid: &[&["ae2:calculation_processor", "ae2:export_bus", "ae2:logic_processor"]],
        result: "advanced_ae:stock_export_bus_part",
    },
    Crafted {
        name: "import_export_bus",
        json: include_str!("../../../../data/advanced_ae/recipe/import_export_bus.json"),
        shaped: true,
        grid: &[&["ae2:import_bus", "ae2:logic_processor", "ae2:export_bus"]],
        result: "advanced_ae:import_export_bus_part",
    },
    Crafted {
        name: "advanced_io_bus",
        json: include_str!("../../../../data/advanced_ae/recipe/advanced_io_bus.json"),
        shaped: true,
        grid: &[
            &["ae2:speed_card", "advanced_ae:quantum_processor", "ae2:speed_card"],
            &["advanced_ae:import_export_bus_part", "advanced_ae:quantum_processor", "advanced_ae:stock_export_bus_part"],
            &["ae2:speed_card", "advanced_ae:quantum_processor", "ae2:speed_card"],
        ],
        result: "advanced_ae:advanced_io_bus_part",
    },
    Crafted {
        name: "throughput_monitor",
        json: include_str!("../../../../data/advanced_ae/recipe/throughput_monitor.json"),
        shaped: false,
        grid: &[&["ae2:calculation_processor", "ae2:storage_monitor"]],
        result: "advanced_ae:throughput_monitor",
    },
    Crafted {
        name: "throughput_monitor_configurator",
        json: include_str!("../../../../data/advanced_ae/recipe/throughput_monitor_configurator.json"),
        shaped: true,
        grid: &[
            &["", "", "ae2:speed_card"],
            &["", "minecraft:iron_ingot", ""],
            &["minecraft:iron_ingot", "", ""],
        ],
        result: "advanced_ae:throughput_monitor_configurator",
    },
];

#[test]
fn every_slice6_crafting_file_parses_and_names_registered_ids() {
    assert_crafted(&SLICE6);
    let made: HashSet<&str> = SLICE6.iter().map(|want| want.result).collect();
    assert_eq!(made.len(), SLICE6.len());
}

#[test]
fn the_quantum_processor_print_cutter_recipe_parses_with_the_circuit_cutter_reader() {
    use crate::addons::extendedae::cutter::recipe::{FluidInput, ItemInput, Output, parse};
    let json: Value = serde_json::from_str(include_str!("../../../../data/advanced_ae/recipe/cutter/quantum_processor_print_eae.json")).unwrap();
    assert_eq!(json["type"], "extendedae:circuit_cutter");
    let cut = parse(&Stub(Vec::new()), "advanced_ae:cutter/quantum_processor_print_eae", &json).expect("a circuit cutter recipe");
    assert_eq!(cut.input, ItemInput { ids: HashSet::from(["advanced_ae:quantum_alloy_block".to_owned()]), amount: 1 });
    assert_eq!(cut.fluid, Some(FluidInput { fluid: "minecraft:water".into(), amount: 100 }));
    assert_eq!(cut.output, Output { id: "advanced_ae:printed_quantum_processor".into(), count: 9 });
    assert!(registered(&cut.output.id) && cut.input.ids.iter().all(|id| registered(id)));
}
