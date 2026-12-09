//! AdvancedAE (`advanced_ae`) Sunrise port, built on `crate::api` seams; upstream pedroksl/AdvancedAE (forge/1.20.1, LGPL-3.0).

use mod_api::{Registrar, RegistrationContext};

pub(crate) mod armor;
pub(crate) mod bus;
pub(crate) mod crafter;
pub(crate) mod encoder;
pub(crate) mod fluid;
pub(crate) mod monitor;
pub(crate) mod pattern;
pub(crate) mod provider;
pub(crate) mod quantum;
pub(crate) mod reaction;
pub(crate) mod recipes;
pub(crate) mod ui;
pub(crate) mod upgrades;
pub(crate) mod wire;

/// Manifest namespace for AdvancedAE blocks, items, fluids, menus, and assets.
pub const NS: &str = "advanced_ae";

// Slice 1: Reaction Chamber.
pub const REACTION_CHAMBER_BLOCK: &str = "advanced_ae:reaction_chamber";

// Slice 2: quantum materials, alloy blocks and Quantum Infusion.
pub const QUANTUM_INFUSION_SOURCE_FLUID: &str = "advanced_ae:quantum_infusion_source";
pub const QUANTUM_INFUSION_FLOWING_FLUID: &str = "advanced_ae:quantum_infusion_flowing";
pub const QUANTUM_INFUSION_BLOCK: &str = "advanced_ae:quantum_infusion_block";
pub const QUANTUM_INFUSION_BUCKET: &str = "advanced_ae:quantum_infusion_bucket";
pub const QUANTUM_INFUSED_DUST: &str = "advanced_ae:quantum_infused_dust";
pub const QUANTUM_ALLOY: &str = "advanced_ae:quantum_alloy";
pub const QUANTUM_ALLOY_PLATE: &str = "advanced_ae:quantum_alloy_plate";
pub const QUANTUM_ALLOY_BLOCK: &str = "advanced_ae:quantum_alloy_block";
pub const QUANTUM_ALLOY_STAIRS: &str = "advanced_ae:quantum_alloy_stairs";
pub const QUANTUM_ALLOY_WALL: &str = "advanced_ae:quantum_alloy_wall";
pub const QUANTUM_ALLOY_SLAB: &str = "advanced_ae:quantum_alloy_slab";
pub const SHATTERED_SINGULARITY: &str = "advanced_ae:shattered_singularity";
pub const QUANTUM_PROCESSOR_PRESS: &str = "advanced_ae:quantum_processor_press";
pub const PRINTED_QUANTUM_PROCESSOR: &str = "advanced_ae:printed_quantum_processor";
pub const QUANTUM_PROCESSOR: &str = "advanced_ae:quantum_processor";
pub const QUANTUM_STORAGE_COMPONENT: &str = "advanced_ae:quantum_storage_component";

// Slice 3: upstream's "small" provider is the Advanced Pattern Provider; the unprefixed one is the extended size.
pub const ADV_PATTERN_PROVIDER_BLOCK: &str = "advanced_ae:small_adv_pattern_provider";
pub const ADV_PATTERN_PROVIDER_PART: &str = "advanced_ae:small_adv_pattern_provider_part";
pub const ADV_EX_PATTERN_PROVIDER_BLOCK: &str = "advanced_ae:adv_pattern_provider";
pub const ADV_EX_PATTERN_PROVIDER_PART: &str = "advanced_ae:adv_pattern_provider_part";
pub const ADV_PATTERN_PROVIDER_UPGRADE: &str = "advanced_ae:adv_pattern_provider_upgrade";
pub const ADV_PATTERN_PROVIDER_CAPACITY_UPGRADE: &str = "advanced_ae:adv_pattern_provider_capacity_upgrade";
pub const ADV_PROCESSING_PATTERN: &str = "advanced_ae:adv_processing_pattern";
pub const ADV_PATTERN_ENCODER: &str = "advanced_ae:adv_pattern_encoder";

// Slice 4: Quantum Computer multiblock.
pub const QUANTUM_UNIT_BLOCK: &str = "advanced_ae:quantum_unit";
pub const QUANTUM_CORE_BLOCK: &str = "advanced_ae:quantum_core";
pub const QUANTUM_STORAGE_128M_BLOCK: &str = "advanced_ae:quantum_storage_128";
pub const QUANTUM_STORAGE_256M_BLOCK: &str = "advanced_ae:quantum_storage_256";
pub const DATA_ENTANGLER_BLOCK: &str = "advanced_ae:data_entangler";
pub const QUANTUM_ACCELERATOR_BLOCK: &str = "advanced_ae:quantum_accelerator";
pub const QUANTUM_MULTI_THREADER_BLOCK: &str = "advanced_ae:quantum_multi_threader";
pub const QUANTUM_STRUCTURE_BLOCK: &str = "advanced_ae:quantum_structure";

// Slice 5: Quantum Armor and its upgrade cards.
pub const QUANTUM_HELMET: &str = "advanced_ae:quantum_helmet";
pub const QUANTUM_CHESTPLATE: &str = "advanced_ae:quantum_chestplate";
pub const QUANTUM_LEGGINGS: &str = "advanced_ae:quantum_leggings";
pub const QUANTUM_BOOTS: &str = "advanced_ae:quantum_boots";
pub const QUANTUM_UPGRADE_BASE: &str = "advanced_ae:quantum_upgrade_base";
pub const WALK_SPEED_CARD: &str = "advanced_ae:walk_speed_card";
pub const SPRINT_SPEED_CARD: &str = "advanced_ae:sprint_speed_card";
pub const STEP_ASSIST_CARD: &str = "advanced_ae:step_assist_card";
pub const JUMP_HEIGHT_CARD: &str = "advanced_ae:jump_height_card";
pub const LAVA_IMMUNITY_CARD: &str = "advanced_ae:lava_immunity_card";
pub const FLIGHT_CARD: &str = "advanced_ae:flight_card";
pub const WATER_BREATHING_CARD: &str = "advanced_ae:water_breathing_card";
pub const AUTO_FEEDING_CARD: &str = "advanced_ae:auto_feeding_card";
pub const AUTO_STOCK_CARD: &str = "advanced_ae:auto_stock_card";
pub const MAGNET_CARD: &str = "advanced_ae:magnet_card";
pub const HP_BUFFER_CARD: &str = "advanced_ae:hp_buffer_card";
pub const EVASION_CARD: &str = "advanced_ae:evasion_card";
pub const REGENERATION_CARD: &str = "advanced_ae:regeneration_card";
pub const STRENGTH_CARD: &str = "advanced_ae:strength_card";
pub const ATTACK_SPEED_CARD: &str = "advanced_ae:attack_speed_card";
pub const LUCK_CARD: &str = "advanced_ae:luck_card";
pub const REACH_CARD: &str = "advanced_ae:reach_card";
pub const SWIM_SPEED_CARD: &str = "advanced_ae:swim_speed_card";
pub const NIGHT_VISION_CARD: &str = "advanced_ae:night_vision_card";
pub const FLIGHT_DRIFT_CARD: &str = "advanced_ae:flight_drift_card";
pub const RECHARGING_CARD: &str = "advanced_ae:recharging_card";
pub const PORTABLE_WORKBENCH_CARD: &str = "advanced_ae:portable_workbench_card";
pub const PICK_CRAFT_CARD: &str = "advanced_ae:pick_craft_card";

/// Every canonical id the port plans to register, grouped by slice.
#[cfg(test)]
const SLICE_IDS: [&[&str]; 5] = [
    &[REACTION_CHAMBER_BLOCK],
    &[
        QUANTUM_INFUSION_SOURCE_FLUID,
        QUANTUM_INFUSION_FLOWING_FLUID,
        QUANTUM_INFUSION_BLOCK,
        QUANTUM_INFUSION_BUCKET,
        QUANTUM_INFUSED_DUST,
        QUANTUM_ALLOY,
        QUANTUM_ALLOY_PLATE,
        QUANTUM_ALLOY_BLOCK,
        QUANTUM_ALLOY_STAIRS,
        QUANTUM_ALLOY_WALL,
        QUANTUM_ALLOY_SLAB,
        SHATTERED_SINGULARITY,
        QUANTUM_PROCESSOR_PRESS,
        PRINTED_QUANTUM_PROCESSOR,
        QUANTUM_PROCESSOR,
        QUANTUM_STORAGE_COMPONENT,
    ],
    &[
        ADV_PATTERN_PROVIDER_BLOCK,
        ADV_PATTERN_PROVIDER_PART,
        ADV_EX_PATTERN_PROVIDER_BLOCK,
        ADV_EX_PATTERN_PROVIDER_PART,
        ADV_PATTERN_PROVIDER_UPGRADE,
        ADV_PATTERN_PROVIDER_CAPACITY_UPGRADE,
        ADV_PROCESSING_PATTERN,
        ADV_PATTERN_ENCODER,
    ],
    &[
        QUANTUM_UNIT_BLOCK,
        QUANTUM_CORE_BLOCK,
        QUANTUM_STORAGE_128M_BLOCK,
        QUANTUM_STORAGE_256M_BLOCK,
        DATA_ENTANGLER_BLOCK,
        QUANTUM_ACCELERATOR_BLOCK,
        QUANTUM_MULTI_THREADER_BLOCK,
        QUANTUM_STRUCTURE_BLOCK,
    ],
    &[
        QUANTUM_HELMET,
        QUANTUM_CHESTPLATE,
        QUANTUM_LEGGINGS,
        QUANTUM_BOOTS,
        QUANTUM_UPGRADE_BASE,
        WALK_SPEED_CARD,
        SPRINT_SPEED_CARD,
        STEP_ASSIST_CARD,
        JUMP_HEIGHT_CARD,
        LAVA_IMMUNITY_CARD,
        FLIGHT_CARD,
        WATER_BREATHING_CARD,
        AUTO_FEEDING_CARD,
        AUTO_STOCK_CARD,
        MAGNET_CARD,
        HP_BUFFER_CARD,
        EVASION_CARD,
        REGENERATION_CARD,
        STRENGTH_CARD,
        ATTACK_SPEED_CARD,
        LUCK_CARD,
        REACH_CARD,
        SWIM_SPEED_CARD,
        NIGHT_VISION_CARD,
        FLIGHT_DRIFT_CARD,
        RECHARGING_CARD,
        PORTABLE_WORKBENCH_CARD,
        PICK_CRAFT_CARD,
    ],
];

/// Format a namespaced identifier under `advanced_ae`.
pub(crate) fn id(path: &str) -> String {
    format!("{NS}:{path}")
}

/// Entry point called from `crate::addons::register` once `"advanced_ae"` is in `RELEASED`.
pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext) {
    register_slice1(r, cx);
    register_slice2(r, cx);
    register_slice3(r, cx);
    register_slice4(r, cx);
    register_slice5(r, cx);
    register_slice6(r, cx);
}

pub(crate) fn forget_all() {
    armor::forget_all();
    crafter::forget_all();
    encoder::forget_all();
    reaction::forget_all();
    recipes::forget_all();
}

pub(crate) fn client_forget() {
    armor::client_forget();
    bus::client_forget();
    crafter::client_forget();
    encoder::client_forget();
    ui::client_forget();
}

pub(crate) fn player_logout(player: u128) {
    armor::effects::player_logout(player);
    armor::hotkeys::player_logout(player);
    crafter::player_logout(player);
}

fn register_slice1(r: &mut dyn Registrar, cx: &RegistrationContext) {
    recipes::register(r, cx);
    reaction::register(r, cx);
    ui::register(r, cx);
}

fn register_slice2(r: &mut dyn Registrar, cx: &RegistrationContext) {
    fluid::register(r, cx);
}

fn register_slice3(r: &mut dyn Registrar, cx: &RegistrationContext) {
    pattern::register(r, cx);
    provider::register(r, cx);
    upgrades::register(r, cx);
    encoder::register(r, cx);
}

fn register_slice4(r: &mut dyn Registrar, cx: &RegistrationContext) {
    quantum::register(r, cx);
}

fn register_slice5(r: &mut dyn Registrar, cx: &RegistrationContext) {
    armor::register(r, cx);
}

fn register_slice6(r: &mut dyn Registrar, cx: &RegistrationContext) {
    crafter::register(r, cx);
    bus::register(r);
    monitor::register(r, cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn namespace_and_ids_are_consistent() {
        assert_eq!(NS, "advanced_ae");
        assert_eq!(id("reaction_chamber"), REACTION_CHAMBER_BLOCK);
        assert_eq!(id("quantum_alloy"), QUANTUM_ALLOY);
        assert_eq!(id("small_adv_pattern_provider"), ADV_PATTERN_PROVIDER_BLOCK);
        assert_eq!(id("adv_pattern_provider"), ADV_EX_PATTERN_PROVIDER_BLOCK);
        assert_eq!(id("adv_processing_pattern"), ADV_PROCESSING_PATTERN);
        assert_eq!(id("quantum_core"), QUANTUM_CORE_BLOCK);
        assert_eq!(id("quantum_helmet"), QUANTUM_HELMET);
        assert!(crate::api::api_version().0 >= 1);
    }

    #[test]
    fn planned_ids_are_unique_and_namespaced() {
        let all: Vec<&str> = SLICE_IDS.iter().flat_map(|s| s.iter().copied()).collect();
        for (i, one) in all.iter().enumerate() {
            assert!(one.starts_with("advanced_ae:"), "{one} is outside the advanced_ae namespace");
            assert!(!all[..i].contains(one), "{one} is planned twice");
        }
    }
}
