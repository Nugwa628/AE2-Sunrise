//! The ids and formats Quantum Armor's lanes share (slice 5, `docs/addons/advanced_ae/slices/aae5.md` §0.3 and §3).

use crate::addons::advanced_ae as ids;
use crate::api::AeKey;
use crate::api::storage::{ae_per_fe, item_power, key_from_string, key_to_string, power_usage_multiplier, set_item_power};
use mod_api::{Compound, ItemStack, JavaString, LoopSide, Tag};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Worn in the player's inventory slots 103, 102, 101 and 100.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Piece {
    Head,
    Chest,
    Legs,
    Feet,
}

impl Piece {
    pub(crate) const fn slot(self) -> i32 {
        match self {
            Piece::Head => 103,
            Piece::Chest => 102,
            Piece::Legs => 101,
            Piece::Feet => 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Setting {
    None,
    NumInput,
    Filter,
    NumAndFilter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Apply {
    Passive,
    PassiveUse,
    Buff,
}

/// One UpgradeType with its UpgradeSettings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct CardSpec {
    pub(crate) id: &'static str,
    /// The UpgradeType's name, the card's key in the armor's data.
    pub(crate) key: &'static str,
    pub(crate) cost: i32,
    pub(crate) setting: Setting,
    pub(crate) apply: Apply,
    pub(crate) pieces: &'static [Piece],
    pub(crate) min: i32,
    pub(crate) max: i32,
    pub(crate) mult: f32,
    pub(crate) default: i32,
    pub(crate) blacklist: bool,
}

const HEAD: &[Piece] = &[Piece::Head];
const CHEST: &[Piece] = &[Piece::Chest];
const LEGS: &[Piece] = &[Piece::Legs];
const FEET: &[Piece] = &[Piece::Feet];
const ANY: &[Piece] = &[Piece::Head, Piece::Chest, Piece::Legs, Piece::Feet];

/// A card with one fixed value.
const fn fixed(id: &'static str, key: &'static str, pieces: &'static [Piece], cost: i32, setting: Setting, apply: Apply, value: i32) -> CardSpec {
    CardSpec { id, key, cost, setting, apply, pieces, min: value, max: value, mult: 1.0, default: value, blacklist: false }
}

/// A card with a number input; its default is its maximum.
const fn ranged(id: &'static str, key: &'static str, pieces: &'static [Piece], cost: i32, apply: Apply, min: i32, max: i32, mult: f32) -> CardSpec {
    CardSpec { id, key, cost, setting: Setting::NumInput, apply, pieces, min, max, mult, default: max, blacklist: false }
}

/// In UpgradeType order.
pub(crate) const CARDS: [CardSpec; 23] = {
    use Apply::{Buff, Passive, PassiveUse};
    use Setting::{Filter, None};
    [
        ranged(ids::WALK_SPEED_CARD, "WALK_SPEED", LEGS, 10, Passive, 1, 60, 0.1),
        ranged(ids::SPRINT_SPEED_CARD, "SPRINT_SPEED", LEGS, 10, Passive, 1, 80, 0.1),
        ranged(ids::STEP_ASSIST_CARD, "STEP_ASSIST", FEET, 5, PassiveUse, 1, 3, 1.0),
        ranged(ids::JUMP_HEIGHT_CARD, "JUMP_HEIGHT", FEET, 10, PassiveUse, 1, 3, 1.0),
        fixed(ids::LAVA_IMMUNITY_CARD, "LAVA_IMMUNITY", CHEST, 10, None, PassiveUse, 1),
        ranged(ids::FLIGHT_CARD, "FLIGHT", CHEST, 10, Passive, 1, 10, 1.0),
        fixed(ids::WATER_BREATHING_CARD, "WATER_BREATHING", HEAD, 10, None, PassiveUse, 1),
        fixed(ids::AUTO_FEEDING_CARD, "AUTO_FEED", HEAD, 5, Filter, Passive, 1),
        fixed(ids::AUTO_STOCK_CARD, "AUTO_STOCK", HEAD, 5, Filter, Passive, 1),
        CardSpec { setting: Setting::NumAndFilter, blacklist: true, ..ranged(ids::MAGNET_CARD, "MAGNET", HEAD, 5, Passive, 3, 12, 1.0) },
        fixed(ids::HP_BUFFER_CARD, "HP_BUFFER", CHEST, 10, None, Buff, 20),
        fixed(ids::EVASION_CARD, "EVASION", FEET, 10, None, Buff, 30),
        fixed(ids::REGENERATION_CARD, "REGENERATION", CHEST, 10, None, Passive, 1),
        fixed(ids::STRENGTH_CARD, "STRENGTH", CHEST, 10, None, Buff, 10),
        fixed(ids::ATTACK_SPEED_CARD, "ATTACK_SPEED", CHEST, 10, None, Buff, 5),
        fixed(ids::LUCK_CARD, "LUCK", HEAD, 10, None, Buff, 2),
        ranged(ids::REACH_CARD, "REACH", LEGS, 10, Buff, 1, 5, 1.0),
        ranged(ids::SWIM_SPEED_CARD, "SWIM_SPEED", LEGS, 5, Passive, 1, 80, 0.1),
        fixed(ids::NIGHT_VISION_CARD, "NIGHT_VISION", HEAD, 10, None, Buff, 1),
        CardSpec { default: 50, ..ranged(ids::FLIGHT_DRIFT_CARD, "FLIGHT_DRIFT", FEET, 10, Buff, 0, 100, 1.0) },
        fixed(ids::RECHARGING_CARD, "CHARGING", ANY, 0, None, Passive, 1),
        fixed(ids::PORTABLE_WORKBENCH_CARD, "WORKBENCH", HEAD, 0, None, PassiveUse, 1),
        fixed(ids::PICK_CRAFT_CARD, "PICK_CRAFT", CHEST, 1000, None, PassiveUse, 1),
    ]
};

pub(crate) const UPGRADE_BASE: &str = ids::QUANTUM_UPGRADE_BASE;

/// (item, piece, AE capacity).
pub(crate) const PIECES: [(&str, Piece, f64); 4] = [
    (ids::QUANTUM_HELMET, Piece::Head, 200_000_000.0),
    (ids::QUANTUM_CHESTPLATE, Piece::Chest, 300_000_000.0),
    (ids::QUANTUM_LEGGINGS, Piece::Legs, 250_000_000.0),
    (ids::QUANTUM_BOOTS, Piece::Feet, 200_000_000.0),
];
pub(crate) const CHARGE_RATE: f64 = 20_000.0;
pub(crate) const INSTALL_TICKS: i32 = 10;

/// The item texture of a card or the upgrade base.
pub(crate) fn texture(id: &str) -> String {
    format!("{}:item/upgrades/{}", ids::NS, id.rsplit(':').next().unwrap_or(id))
}

// ---- Custom data: `advanced_ae:upgrades` = {"<KEY>": {toggle, value, filter, extra}}; the charge is AE2's own.

const CUSTOM_DATA: &str = "minecraft:custom_data";
const UPGRADES: &str = "advanced_ae:upgrades";
/// The config menu's input slot, kept on the armor.
pub(crate) const PENDING_CARD: &str = "advanced_ae:pending_card";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Installed {
    pub(crate) toggle: bool,
    pub(crate) value: i32,
    pub(crate) filter: Vec<(AeKey, i64)>,
    /// The blacklist switch of a card that has one.
    pub(crate) extra: bool,
}

impl Installed {
    /// A card as it is when first installed.
    pub(crate) fn fresh(card: usize) -> Self {
        let spec = &CARDS[card];
        Self { toggle: true, value: spec.default, filter: Vec::new(), extra: spec.blacklist }
    }
}

fn name(key: &str) -> JavaString {
    JavaString::from(key)
}

fn compound_of<'a>(parent: &'a Compound, key: &str) -> Option<&'a Compound> {
    match parent.get(&name(key))? {
        Tag::Compound(c) => Some(c),
        _ => None,
    }
}

fn read_card(card: usize, c: &Compound) -> Installed {
    let flag = |key: &str| match c.get(&name(key)) {
        Some(Tag::Byte(b)) => Some(*b != 0),
        _ => None,
    };
    let filter = match c.get(&name("filter")) {
        Some(Tag::List(list)) => list
            .iter()
            .filter_map(|t| {
                let Tag::Compound(c) = t else { return None };
                let Some(Tag::String(key)) = c.get(&name("key")) else { return None };
                let Some(Tag::Long(amount)) = c.get(&name("amount")) else { return None };
                Some((key_from_string(&key.to_string_lossy())?, *amount))
            })
            .collect(),
        _ => Vec::new(),
    };
    let fresh = Installed::fresh(card);
    let value = match c.get(&name("value")) {
        Some(Tag::Int(v)) => *v,
        _ => fresh.value,
    };
    Installed { toggle: flag("toggle").unwrap_or(fresh.toggle), value, filter, extra: flag("extra").unwrap_or(fresh.extra) }
}

fn card_tag(v: &Installed) -> Tag {
    let filter = v
        .filter
        .iter()
        .map(|(key, amount)| {
            let mut c = Compound::new();
            c.insert(name("key"), Tag::String(name(&key_to_string(key))));
            c.insert(name("amount"), Tag::Long(*amount));
            Tag::Compound(c)
        })
        .collect();
    let mut c = Compound::new();
    c.insert(name("toggle"), Tag::Byte(i8::from(v.toggle)));
    c.insert(name("value"), Tag::Int(v.value));
    c.insert(name("filter"), Tag::List(filter));
    c.insert(name("extra"), Tag::Byte(i8::from(v.extra)));
    Tag::Compound(c)
}

fn installed_in(data: &Compound) -> Vec<(usize, Installed)> {
    let Some(upgrades) = compound_of(data, UPGRADES) else { return Vec::new() };
    CARDS.iter().enumerate().filter_map(|(i, spec)| Some((i, read_card(i, compound_of(upgrades, spec.key)?)))).collect()
}

fn put_installed(data: &mut Compound, card: usize, v: Option<&Installed>) {
    let mut upgrades = compound_of(data, UPGRADES).cloned().unwrap_or_default();
    match v {
        Some(v) => {
            upgrades.insert(name(CARDS[card].key), card_tag(v));
        }
        None => {
            upgrades.remove(&name(CARDS[card].key));
        }
    }
    if upgrades.is_empty() {
        data.remove(&name(UPGRADES));
    } else {
        data.insert(name(UPGRADES), Tag::Compound(upgrades));
    }
}

/// The cards in an armor piece, in `CARDS` order.
pub(crate) fn installed(stack: &ItemStack) -> Vec<(usize, Installed)> {
    stack.components().and_then(|c| compound_of(c.as_nbt(), CUSTOM_DATA)).map(installed_in).unwrap_or_default()
}

/// Installs or changes card `card`; None uninstalls it.
pub(crate) fn set_installed(stack: &mut ItemStack, card: usize, v: Option<Installed>) {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    let mut data = compound_of(&patch, CUSTOM_DATA).cloned().unwrap_or_default();
    put_installed(&mut data, card, v.as_ref());
    patch.insert(name(CUSTOM_DATA), Tag::Compound(data));
    let _ = stack.set_components(patch);
}

fn has_power(ae: f64, cost: i32) -> bool {
    ae / ae_per_fe() >= f64::from(cost)
}

/// Whether the piece holds card `card`'s cost, upstream's FE number against the charge's FE worth (F-5).
pub(crate) fn powered(stack: &ItemStack, card: usize) -> bool {
    has_power(item_power(stack), CARDS[card].cost)
}

fn drained(have: f64, ae: f64) -> f64 {
    (have - ae * power_usage_multiplier()).max(0.0)
}

/// Takes `ae` (before the usage multiplier) from the piece's charge, down to empty; nothing in creative.
pub(crate) fn charge(stack: &mut ItemStack, ae: f64, creative: bool) {
    if !creative {
        let left = drained(item_power(stack), ae);
        set_item_power(stack, left);
    }
}

// ---- Menus, payloads, buttons

pub(crate) const CONFIG_MENU: &str = "advanced_ae:quantum_armor_config";
pub(crate) const NUM_MENU: &str = "advanced_ae:quantum_armor_num_input_config";
pub(crate) const FILTER_MENU: &str = "advanced_ae:quantum_armor_filter_config";
pub(crate) const MAGNET_MENU: &str = "advanced_ae:quantum_armor_magnet";
/// Client to server: one byte, a `HotkeyAction`.
pub(crate) const NET_ARMOR: &str = "advanced_ae:quantum_armor";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HotkeyAction {
    OpenConfig = 0,
    ToggleMagnet,
    ToggleAutoStock,
    ToggleNightVision,
    Workbench,
    PickCraft,
    OpenEncoder,
}

impl HotkeyAction {
    pub(crate) const ALL: [HotkeyAction; 7] = [
        HotkeyAction::OpenConfig,
        HotkeyAction::ToggleMagnet,
        HotkeyAction::ToggleAutoStock,
        HotkeyAction::ToggleNightVision,
        HotkeyAction::Workbench,
        HotkeyAction::PickCraft,
        HotkeyAction::OpenEncoder,
    ];
}

/// (id, default key), in `HotkeyAction` order.
pub(crate) const HOTKEYS: [(&str, &str); 7] = [
    ("quantum_armor_config", "key.keyboard.n"),
    ("quantum_magnet_upgrade", "key.keyboard.g"),
    ("quantum_auto_stock_upgrade", "key.keyboard.j"),
    ("quantum_night_vision_upgrade", "key.keyboard.unknown"),
    ("portable_workbench", "key.keyboard.c"),
    ("pick_craft", "key.keyboard.v"),
    ("pattern_encoder_action", "key.keyboard.unknown"),
];

// ---- The per-side worn table (F-2)

/// What a player wears, for the hooks that cannot read the inventory.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Worn {
    /// Per `CARDS` index: the value in effect, 0 when absent, off or unpowered.
    pub(crate) value: [i32; CARDS.len()],
    pub(crate) flying: bool,
    pub(crate) sprinting: bool,
    pub(crate) jump: bool,
    pub(crate) sneak: bool,
    /// The boots hold at least 10 AE.
    pub(crate) boots_powered: bool,
}

/// By (server side, entity id): one process may run both.
static WORN: LazyLock<Mutex<HashMap<(bool, u32), Worn>>> = LazyLock::new(Default::default);

pub(crate) fn worn(side: LoopSide, entity: u32) -> Option<Worn> {
    WORN.lock().unwrap_or_else(|e| e.into_inner()).get(&(side == LoopSide::Server, entity)).copied()
}

pub(crate) fn set_worn(side: LoopSide, entity: u32, worn: Option<Worn>) {
    let mut table = WORN.lock().unwrap_or_else(|e| e.into_inner());
    let at = (side == LoopSide::Server, entity);
    match worn {
        Some(w) => table.insert(at, w),
        None => table.remove(&at),
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cards_match_the_upstream_table() {
        let rows: Vec<String> = CARDS
            .iter()
            .map(|c| {
                let pieces: String = c.pieces.iter().map(|p| format!("{p:?}")).collect::<Vec<_>>().join("+");
                format!(
                    "{} {} {pieces} {} {:?} {:?} {}/{}/{}/{}{}",
                    c.id.trim_start_matches("advanced_ae:"),
                    c.key,
                    c.cost,
                    c.setting,
                    c.apply,
                    c.min,
                    c.max,
                    c.mult,
                    c.default,
                    if c.blacklist { " blacklist" } else { "" }
                )
            })
            .collect();
        let want = [
            "walk_speed_card WALK_SPEED Legs 10 NumInput Passive 1/60/0.1/60",
            "sprint_speed_card SPRINT_SPEED Legs 10 NumInput Passive 1/80/0.1/80",
            "step_assist_card STEP_ASSIST Feet 5 NumInput PassiveUse 1/3/1/3",
            "jump_height_card JUMP_HEIGHT Feet 10 NumInput PassiveUse 1/3/1/3",
            "lava_immunity_card LAVA_IMMUNITY Chest 10 None PassiveUse 1/1/1/1",
            "flight_card FLIGHT Chest 10 NumInput Passive 1/10/1/10",
            "water_breathing_card WATER_BREATHING Head 10 None PassiveUse 1/1/1/1",
            "auto_feeding_card AUTO_FEED Head 5 Filter Passive 1/1/1/1",
            "auto_stock_card AUTO_STOCK Head 5 Filter Passive 1/1/1/1",
            "magnet_card MAGNET Head 5 NumAndFilter Passive 3/12/1/12 blacklist",
            "hp_buffer_card HP_BUFFER Chest 10 None Buff 20/20/1/20",
            "evasion_card EVASION Feet 10 None Buff 30/30/1/30",
            "regeneration_card REGENERATION Chest 10 None Passive 1/1/1/1",
            "strength_card STRENGTH Chest 10 None Buff 10/10/1/10",
            "attack_speed_card ATTACK_SPEED Chest 10 None Buff 5/5/1/5",
            "luck_card LUCK Head 10 None Buff 2/2/1/2",
            "reach_card REACH Legs 10 NumInput Buff 1/5/1/5",
            "swim_speed_card SWIM_SPEED Legs 5 NumInput Passive 1/80/0.1/80",
            "night_vision_card NIGHT_VISION Head 10 None Buff 1/1/1/1",
            "flight_drift_card FLIGHT_DRIFT Feet 10 NumInput Buff 0/100/1/50",
            "recharging_card CHARGING Head+Chest+Legs+Feet 0 None Passive 1/1/1/1",
            "portable_workbench_card WORKBENCH Head 0 None PassiveUse 1/1/1/1",
            "pick_craft_card PICK_CRAFT Chest 1000 None PassiveUse 1/1/1/1",
        ];
        assert_eq!(rows, want);
    }

    #[test]
    fn every_card_has_a_texture_and_every_piece_a_slot() {
        for card in &CARDS {
            let name = card.id.strip_prefix("advanced_ae:").unwrap();
            assert_eq!(texture(card.id), format!("advanced_ae:item/upgrades/{name}"));
        }
        assert_eq!(texture(UPGRADE_BASE), "advanced_ae:item/upgrades/quantum_upgrade_base");
        assert_eq!(PIECES.map(|(_, p, _)| p.slot()), [103, 102, 101, 100]);
    }

    #[test]
    fn installed_cards_round_trip() {
        let mut data = Compound::new();
        let magnet = 9;
        let value = Installed { toggle: false, value: 7, filter: vec![(AeKey::item("minecraft:dirt", "", 0, 0), 3)], extra: false };
        put_installed(&mut data, magnet, Some(&value));
        put_installed(&mut data, 0, Some(&Installed::fresh(0)));
        assert_eq!(installed_in(&data), [(0, Installed::fresh(0)), (magnet, value)]);
        assert!(Installed::fresh(magnet).extra && Installed::fresh(magnet).toggle && !Installed::fresh(0).extra);
        put_installed(&mut data, 0, None);
        put_installed(&mut data, magnet, None);
        assert!(data.is_empty());
    }

    #[test]
    fn power_is_the_charges_fe_worth_against_the_cost() {
        let pick_craft = CARDS[22].cost;
        assert!(has_power(2000.0, pick_craft));
        assert!(!has_power(1999.0, pick_craft));
        assert!(has_power(0.0, 0));
        assert_eq!(drained(100.0, 30.0), 70.0);
        assert_eq!(drained(10.0, 30.0), 0.0);
    }

    #[test]
    fn hotkey_ids_are_unique_and_follow_the_actions() {
        let ids: std::collections::HashSet<&str> = HOTKEYS.iter().map(|(id, _)| *id).collect();
        assert_eq!(ids.len(), HOTKEYS.len());
        assert_eq!(HotkeyAction::ALL.map(|a| a as usize), [0, 1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn the_worn_table_keeps_the_sides_apart() {
        let mine = Worn { flying: true, ..Worn::default() };
        set_worn(LoopSide::Server, 0xAAE5, Some(mine));
        assert_eq!(worn(LoopSide::Server, 0xAAE5), Some(mine));
        assert_eq!(worn(LoopSide::Client, 0xAAE5), None);
        set_worn(LoopSide::Server, 0xAAE5, None);
        assert_eq!(worn(LoopSide::Server, 0xAAE5), None);
    }
}
