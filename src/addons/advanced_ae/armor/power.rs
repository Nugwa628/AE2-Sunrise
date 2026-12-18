//! Quantum Armor's AE battery, wear (`damageItem`) and the worn piece's tick: the only owner of tick effects and charges.

use super::grid::tick_grid_cards;
use super::wire::{self, Apply, CARDS, CHARGE_RATE, Installed, PIECES, Piece};
use crate::addons::advanced_ae as ids;
use crate::api::AeKey;
use crate::api::storage::{key_of_stack, register_powered_item};
use crate::api::wireless::register_linkable;
use mod_api::{
    ActiveEffect, Component, Compound, DamageItemEvent, HostTransaction, ItemPlace, ItemStack, JavaString, LivingRef,
    PlayerRef, Registrar, ServerHost, Tag,
};
use std::ops::ControlFlow;

/// On the player while the Flight card is what lets them fly.
pub(super) const FLIGHT_TAG: &str = "advanced_ae.flight_card";
/// On the helmet while its Night Vision is on the wearer.
const NIGHT_VISION_KEY: &str = "advanced_ae:night_vision_activated";
const NIGHT_VISION: &str = "minecraft:night_vision";
const NIGHT_VISION_TICKS: i32 = 210;
/// 0.1 x `quantumArmorRenegerationPerTick` (10).
const REGENERATION: f32 = 1.0;

struct CustomData;

impl Component for CustomData {
    type Value = Compound;
    fn id(&self) -> &str {
        "minecraft:custom_data"
    }
    fn decode(&self, value: &Tag) -> Option<Compound> {
        match value {
            Tag::Compound(c) => Some(c.clone()),
            _ => None,
        }
    }
    fn encode(&self, value: Compound) -> Tag {
        Tag::Compound(value)
    }
}

pub(super) fn register(r: &mut dyn Registrar) {
    for (item, _, capacity) in PIECES {
        register_powered_item(r, item, capacity, CHARGE_RATE);
        register_linkable(item);
    }
}

pub(super) fn card(id: &str) -> Option<usize> {
    CARDS.iter().position(|c| c.id == id)
}

fn state_of(stack: &ItemStack, id: &str) -> Option<(usize, Installed)> {
    let card = card(id)?;
    wire::installed(stack).into_iter().find(|(i, _)| *i == card)
}

/// isUpgradeEnabledAndPowered.
fn active(stack: &ItemStack, id: &str) -> bool {
    state_of(stack, id).is_some_and(|(card, state)| state.toggle && wire::powered(stack, card))
}

pub(super) fn worn_stack(host: &mut dyn ServerHost, player: u128, piece: Piece) -> Option<ItemStack> {
    ItemPlace::PlayerSlot { player, slot: piece.slot() }.with_stack(host, |s| s.project()).flatten()
}

/// Whether the chest slot holds a Quantum Chestplate whose Flight card is on and powered.
pub(super) fn flight_active(host: &mut dyn ServerHost, player: u128) -> bool {
    worn_stack(host, player, Piece::Chest)
        .is_some_and(|chest| chest.item().id(&*host) == Some(ids::QUANTUM_CHESTPLATE) && active(&chest, ids::FLIGHT_CARD))
}

/// Writes the custom data (charge, upgrades) of `stack` to the piece at `place`.
fn write_data(host: &mut dyn ServerHost, place: &ItemPlace, stack: &ItemStack) {
    let data = stack.get(&CustomData);
    let _ = host.transaction(|host, tx| {
        place.edit(host, tx, |editor| match data {
            Some(data) if !data.is_empty() => {
                let _ = editor.set(&CustomData, data);
            }
            _ => editor.remove(&CustomData),
        })
    });
}

/// damageItem: a player pays the wear in AE; nothing else wearing the armor pays.
pub(super) fn pay_wear(host: &mut dyn ServerHost, event: &DamageItemEvent<'_>, piece: Piece) {
    let Some(uuid) = event.entity.and_then(|e| e.entity().uuid(host)) else { return };
    let Some(player) = host.player(uuid) else { return };
    let creative = player.is_creative(&*host) == Some(true);
    let Some(mut stack) = worn_stack(host, uuid, piece) else { return };
    if stack.item() != event.stack.item() {
        return;
    }
    let before = stack.clone();
    wire::charge(&mut stack, f64::from(event.amount.max(0)), creative);
    if stack != before {
        write_data(host, &ItemPlace::PlayerSlot { player: uuid, slot: piece.slot() }, &stack);
    }
}

/// The server tick of the piece worn in its own slot.
pub(super) fn tick(host: &mut dyn ServerHost, player: PlayerRef, piece: Piece, place: &ItemPlace) {
    let Some(before) = place.with_stack(host, |s| s.project()).flatten() else { return };
    let mut stack = before.clone();
    let creative = player.is_creative(&*host) == Some(true);
    tick_piece(&mut Live { host: &mut *host, player }, piece, &mut stack, creative);
    tick_grid_cards(host, player, piece.slot(), &mut stack);
    if stack != before {
        write_data(host, place, &stack);
    }
}

/// What a piece's tick does to its wearer; what that costs is decided in `tick_piece`.
trait Wearer {
    fn motion(&mut self) -> Motion;
    fn flying(&mut self) -> bool;
    /// True when this call is what let the player fly.
    fn grant_flight(&mut self) -> bool;
    fn magnet(&mut self, state: &Installed) -> bool;
    fn regenerate(&mut self);
    /// The ticks left of the wearer's Night Vision.
    fn night_vision(&mut self) -> Option<i32>;
    fn add_night_vision(&mut self);
    fn remove_night_vision(&mut self);
}

struct Live<'a> {
    host: &'a mut dyn ServerHost,
    player: PlayerRef,
}

impl Wearer for Live<'_> {
    fn motion(&mut self) -> Motion {
        motion(self.host, self.player)
    }

    fn flying(&mut self) -> bool {
        self.player.abilities(&*self.host).is_some_and(|a| a.flying)
    }

    fn grant_flight(&mut self) -> bool {
        grant_flight(self.host, self.player)
    }

    fn magnet(&mut self, state: &Installed) -> bool {
        magnet(self.host, self.player, state)
    }

    fn regenerate(&mut self) {
        LivingRef::new(self.player.entity()).heal(self.host, REGENERATION);
    }

    fn night_vision(&mut self) -> Option<i32> {
        let effect = self.host.effect_key(NIGHT_VISION)?;
        LivingRef::new(self.player.entity()).effect(&*self.host, effect).map(|e| e.duration)
    }

    fn add_night_vision(&mut self) {
        let Some(effect) = self.host.effect_key(NIGHT_VISION) else { return };
        let night = ActiveEffect::new(effect, NIGHT_VISION_TICKS, 0, false, false, false);
        LivingRef::new(self.player.entity()).add_effect(self.host, &night);
    }

    fn remove_night_vision(&mut self) {
        let Some(effect) = self.host.effect_key(NIGHT_VISION) else { return };
        LivingRef::new(self.player.entity()).remove_effect(self.host, effect);
    }
}

/// Every tick effect and tick charge of one worn piece, the grid cards' aside (`grid.rs`).
fn tick_piece(wearer: &mut dyn Wearer, piece: Piece, stack: &mut ItemStack, creative: bool) {
    tick_cards(wearer, piece, stack, creative);
    if piece == Piece::Head {
        night_vision(wearer, stack, creative);
    }
}

/// The cards a piece accepts, in upstream's `registerUpgrades` order.
pub(super) const fn upgrades_of(piece: Piece) -> &'static [&'static str] {
    match piece {
        Piece::Head => &[
            ids::WATER_BREATHING_CARD,
            ids::AUTO_FEEDING_CARD,
            ids::AUTO_STOCK_CARD,
            ids::MAGNET_CARD,
            ids::LUCK_CARD,
            ids::NIGHT_VISION_CARD,
            ids::RECHARGING_CARD,
            ids::PORTABLE_WORKBENCH_CARD,
        ],
        Piece::Chest => &[
            ids::FLIGHT_CARD,
            ids::HP_BUFFER_CARD,
            ids::LAVA_IMMUNITY_CARD,
            ids::REGENERATION_CARD,
            ids::STRENGTH_CARD,
            ids::ATTACK_SPEED_CARD,
            ids::RECHARGING_CARD,
            ids::PICK_CRAFT_CARD,
        ],
        Piece::Legs => &[
            ids::WALK_SPEED_CARD,
            ids::SPRINT_SPEED_CARD,
            ids::SWIM_SPEED_CARD,
            ids::REACH_CARD,
            ids::RECHARGING_CARD,
        ],
        Piece::Feet => &[
            ids::STEP_ASSIST_CARD,
            ids::JUMP_HEIGHT_CARD,
            ids::EVASION_CARD,
            ids::FLIGHT_DRIFT_CARD,
            ids::RECHARGING_CARD,
        ],
    }
}

/// The grid cards charge themselves in `grid.rs`; PASSIVE_USE cards are charged where they act.
fn tick_cards(wearer: &mut dyn Wearer, piece: Piece, stack: &mut ItemStack, creative: bool) {
    let installed = wire::installed(stack);
    for id in upgrades_of(piece) {
        let Some((card, state)) = installed.iter().find(|(i, _)| CARDS[*i].id == *id) else { continue };
        let card = *card;
        let spec = &CARDS[card];
        let acted = state.toggle
            && match (spec.apply, spec.id) {
                (Apply::Buff, _) => true,
                (_, ids::WALK_SPEED_CARD | ids::SPRINT_SPEED_CARD | ids::SWIM_SPEED_CARD) => {
                    speed_acts(card, state.value, wire::powered(stack, card), wearer.motion())
                }
                (_, ids::FLIGHT_CARD) => wire::powered(stack, card) && wearer.grant_flight(),
                (_, ids::MAGNET_CARD) => wire::powered(stack, card) && wearer.magnet(state),
                (_, ids::REGENERATION_CARD) => {
                    wire::powered(stack, card) && {
                        wearer.regenerate();
                        true
                    }
                }
                _ => false,
            };
        if acted {
            wire::charge(stack, f64::from(spec.cost), creative);
        }
        // Upstream charges flying on top of the ability, whatever the switch says.
        if spec.id == ids::FLIGHT_CARD && wearer.flying() {
            wire::charge(stack, f64::from(spec.cost), creative);
        }
    }
}

/// What UpgradeCards' speed abilities read of the player.
#[derive(Clone, Copy, Debug, Default)]
struct Motion {
    sprinting: bool,
    flying: bool,
    /// The chestplate's Flight card is on and powered.
    can_fly: bool,
    in_water: bool,
    on_ground: bool,
    /// Falling or gliding.
    airborne: bool,
}

fn motion(host: &mut dyn ServerHost, player: PlayerRef) -> Motion {
    let can_fly = flight_active(host, player.uuid());
    let entity = player.entity();
    Motion {
        sprinting: entity.is_sprinting(&*host) == Some(true),
        flying: player.abilities(&*host).is_some_and(|a| a.flying),
        can_fly,
        in_water: entity.is_in_water(&*host) == Some(true),
        on_ground: entity.on_ground(&*host) == Some(true),
        airborne: entity.fall_distance(&*host).is_some_and(|d| d > 0.0)
            || LivingRef::new(entity).is_gliding(&*host) == Some(true),
    }
}

/// Whether a speed card's ability answers true this tick; `effects.rs` does the moving.
fn speed_acts(card: usize, value: i32, powered: bool, m: Motion) -> bool {
    let spec = &CARDS[card];
    let (applies, boosted) = match spec.id {
        ids::WALK_SPEED_CARD => (!m.sprinting && (m.can_fly || !m.flying) && !m.in_water, m.can_fly && m.flying),
        ids::SPRINT_SPEED_CARD => (m.sprinting && (m.can_fly || !m.airborne) && !m.in_water, m.can_fly && m.flying),
        _ => (m.in_water, false),
    };
    if !applies {
        return false;
    }
    if !powered {
        return boosted;
    }
    let speed = spec.mult * value as f32;
    if boosted {
        true
    } else if speed > 0.0 && speed < 1.0 {
        m.on_ground
    } else {
        speed > 0.0
    }
}

/// creativeFlight's grant: true when this call is what let the player fly.
fn grant_flight(host: &mut dyn ServerHost, player: PlayerRef) -> bool {
    let Some(mut abilities) = player.abilities(&*host) else { return false };
    if abilities.may_fly {
        return false;
    }
    abilities.may_fly = true;
    if !player.set_abilities(host, abilities) {
        return false;
    }
    player.entity().add_tag(host, FLIGHT_TAG);
    true
}

/// MagnetHelpers.validEntities' filter: an empty one passes everything.
fn filter_passes(filter: &[(AeKey, i64)], key: &AeKey, blacklist: bool) -> bool {
    filter.is_empty() || filter.iter().any(|(k, _)| k == key) != blacklist
}

/// A delayed item is left alone unless someone else threw it.
fn left_alone(pickup_delay: i32, thrown_by_other: bool) -> bool {
    pickup_delay > 0 && !thrown_by_other
}

fn magnet(host: &mut dyn ServerHost, player: PlayerRef, state: &Installed) -> bool {
    if player.is_spectator(&*host) == Some(true) {
        return false;
    }
    let (Some(at), Some(level)) = (player.entity().position(&*host), player.level(&*host)) else { return false };
    let range = f64::from(state.value);
    let min = at.map(|v| v - range);
    let max = at.map(|v| v + range);

    let mut entities = Vec::new();
    let _ = level.visit_entities_in(&*host, min, max, &mut |e| {
        entities.push(e);
        ControlFlow::Continue(())
    });
    for entity in entities {
        let Some(item) = host.item_entity(entity) else { continue };
        let thrown_by_other = item.owner(&*host).is_some_and(|owner| owner != player.entity());
        if left_alone(item.pickup_delay(&*host).unwrap_or(0), thrown_by_other) {
            continue;
        }
        let Some(stack) = item.with_stack(&*host, |s| s.project()).flatten() else { continue };
        if !filter_passes(&state.filter, &key_of_stack(&*host, &stack), state.extra) {
            continue;
        }
        let _ = player.touch_item(host, item);
        // What did not fit is still moved to the player; a taken item is gone and refuses.
        let _ = entity.set_pos(host, at);
    }

    let mut orbs = Vec::new();
    let _ = level.visit_experience_orbs(&*host, min, max, &mut |orb| {
        orbs.push(orb);
        ControlFlow::Continue(())
    });
    for orb in orbs {
        player.set_exp_cooldown(host, 0);
        let _ = player.touch_orb(host, orb);
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NightVision {
    Renew,
    Remove,
    Keep,
}

/// `remaining` is the wearer's Night Vision; a longer one from elsewhere is never removed.
fn night_vision_step(on: bool, activated: bool, remaining: Option<i32>) -> NightVision {
    let short = |ticks: i32| ticks < NIGHT_VISION_TICKS;
    if on && remaining.is_none_or(short) {
        NightVision::Renew
    } else if !on && activated && remaining.is_some_and(short) {
        NightVision::Remove
    } else {
        NightVision::Keep
    }
}

/// AAEPlayerEvents.playerTickStart's helmet half; upstream charges a renewal on top of the Buff's tick charge.
fn night_vision(wearer: &mut dyn Wearer, stack: &mut ItemStack, creative: bool) {
    let on = active(stack, ids::NIGHT_VISION_CARD);
    let mut data: Compound = stack.get(&CustomData).unwrap_or_default();
    let key = JavaString::from(NIGHT_VISION_KEY);
    let activated = data.contains_key(&key);
    if !on && !activated {
        return;
    }
    match night_vision_step(on, activated, wearer.night_vision()) {
        NightVision::Renew => {
            wearer.add_night_vision();
            data.insert(key, Tag::Byte(1));
            let _ = stack.set(&CustomData, data);
            if let Some(card) = card(ids::NIGHT_VISION_CARD) {
                wire::charge(stack, f64::from(CARDS[card].cost), creative);
            }
        }
        NightVision::Remove => {
            wearer.remove_night_vision();
            data.remove(&key);
            let _ = stack.set(&CustomData, data);
        }
        NightVision::Keep => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::storage::{item_power, set_item_power};

    fn index(id: &str) -> usize {
        card(id).unwrap()
    }

    const FULL: f64 = 1_000_000.0;

    /// A flying wearer who may already fly, recording what the tick did to them.
    #[derive(Default)]
    struct Fake {
        vision: Option<i32>,
        did: Vec<&'static str>,
    }

    impl Wearer for Fake {
        fn motion(&mut self) -> Motion {
            Motion { flying: true, can_fly: true, ..Motion::default() }
        }
        fn flying(&mut self) -> bool {
            true
        }
        fn grant_flight(&mut self) -> bool {
            self.did.push("flight");
            false
        }
        fn magnet(&mut self, _state: &Installed) -> bool {
            self.did.push("magnet");
            true
        }
        fn regenerate(&mut self) {
            self.did.push("regeneration");
        }
        fn night_vision(&mut self) -> Option<i32> {
            self.vision
        }
        fn add_night_vision(&mut self) {
            self.did.push("night vision");
        }
        fn remove_night_vision(&mut self) {
            self.did.push("night vision removed");
        }
    }

    /// A charged piece with every card it takes installed and switched on.
    fn loaded(piece: Piece) -> ItemStack {
        let mut stack = ItemStack::of(mod_api::__private::parts_installation::item_key(1));
        set_item_power(&mut stack, FULL);
        for id in upgrades_of(piece) {
            wire::set_installed(&mut stack, index(id), Some(Installed::fresh(index(id))));
        }
        stack
    }

    fn spent_in_a_tick(piece: Piece, wearer: &mut Fake) -> f64 {
        let mut stack = loaded(piece);
        tick_piece(wearer, piece, &mut stack, false);
        FULL - item_power(&stack)
    }

    #[test]
    fn a_full_set_pays_each_tick_charge_once_and_runs_each_effect_once() {
        let mut wearer = Fake { vision: Some(NIGHT_VISION_TICKS), ..Fake::default() };
        let spent = [Piece::Head, Piece::Chest, Piece::Legs, Piece::Feet].map(|p| spent_in_a_tick(p, &mut wearer));
        // Magnet, Luck, Night Vision; Flight in the air, HP, Regeneration, Strength, Attack Speed.
        let head = 5.0 + 10.0 + 10.0;
        let chest = 10.0 + 10.0 + 10.0 + 10.0 + 10.0;
        // Walk, Reach; Evasion, Flight Drift: grid and on-use cards cost nothing here.
        let (legs, feet) = (10.0 + 10.0, 10.0 + 10.0);
        assert_eq!(spent, [head, chest, legs, feet].map(|c| c * crate::api::storage::power_usage_multiplier()));
        assert_eq!(wearer.did, ["magnet", "flight", "regeneration"]);
    }

    #[test]
    fn a_night_vision_renewal_is_one_charge_on_top_of_the_tick() {
        let steady = spent_in_a_tick(Piece::Head, &mut Fake { vision: Some(NIGHT_VISION_TICKS), ..Fake::default() });
        let mut wearer = Fake::default();
        let renewing = spent_in_a_tick(Piece::Head, &mut wearer);
        assert_eq!(renewing - steady, 10.0 * crate::api::storage::power_usage_multiplier());
        assert_eq!(wearer.did, ["magnet", "night vision"]);
    }

    #[test]
    fn creative_players_run_the_effects_for_free() {
        let mut stack = loaded(Piece::Chest);
        let mut wearer = Fake::default();
        tick_piece(&mut wearer, Piece::Chest, &mut stack, true);
        assert_eq!(item_power(&stack), FULL);
        assert_eq!(wearer.did, ["flight", "regeneration"]);
    }

    #[test]
    fn each_piece_lists_exactly_the_cards_the_wire_gives_it() {
        for (_, piece, _) in PIECES {
            let mut listed: Vec<&str> = upgrades_of(piece).to_vec();
            let mut want: Vec<&str> = CARDS.iter().filter(|c| c.pieces.contains(&piece)).map(|c| c.id).collect();
            listed.sort_unstable();
            want.sort_unstable();
            assert_eq!(listed, want, "{piece:?}");
        }
    }

    #[test]
    fn walk_speed_is_charged_when_it_acts() {
        let walk = index(ids::WALK_SPEED_CARD);
        let ground = Motion { on_ground: true, ..Motion::default() };
        assert!(speed_acts(walk, 60, true, ground));
        assert!(speed_acts(walk, 60, true, Motion::default()));
        assert!(!speed_acts(walk, 60, true, Motion { sprinting: true, ..ground }));
        assert!(!speed_acts(walk, 60, true, Motion { in_water: true, ..ground }));
        assert!(!speed_acts(walk, 60, true, Motion { flying: true, ..ground }));
        assert!(!speed_acts(walk, 60, false, ground));
    }

    #[test]
    fn a_slowing_speed_acts_only_on_the_ground() {
        let walk = index(ids::WALK_SPEED_CARD);
        assert!(speed_acts(walk, 5, true, Motion { on_ground: true, ..Motion::default() }));
        assert!(!speed_acts(walk, 5, true, Motion::default()));
    }

    #[test]
    fn flight_boosts_walking_and_charges_even_an_unpowered_speed_card() {
        let walk = index(ids::WALK_SPEED_CARD);
        let flying = Motion { flying: true, can_fly: true, ..Motion::default() };
        assert!(speed_acts(walk, 5, true, flying));
        assert!(speed_acts(walk, 60, false, flying));
    }

    #[test]
    fn sprinting_needs_no_fall_unless_flight_is_on_and_swimming_needs_water() {
        let sprint = index(ids::SPRINT_SPEED_CARD);
        let run = Motion { sprinting: true, on_ground: true, ..Motion::default() };
        assert!(speed_acts(sprint, 80, true, run));
        assert!(!speed_acts(sprint, 80, true, Motion { airborne: true, ..run }));
        assert!(speed_acts(sprint, 80, true, Motion { airborne: true, can_fly: true, ..run }));
        let swim = index(ids::SWIM_SPEED_CARD);
        let wet = Motion { in_water: true, ..Motion::default() };
        assert!(speed_acts(swim, 80, true, wet));
        assert!(!speed_acts(swim, 80, false, wet));
        assert!(!speed_acts(swim, 80, true, run));
    }

    #[test]
    fn the_magnet_filter_is_a_black_or_white_list() {
        let dirt = AeKey::item("minecraft:dirt", "", 0, 0);
        let sand = AeKey::item("minecraft:sand", "", 0, 0);
        let filter = [(dirt.clone(), 1)];
        assert!(filter_passes(&[], &dirt, true) && filter_passes(&[], &dirt, false));
        assert!(filter_passes(&filter, &dirt, false) && !filter_passes(&filter, &sand, false));
        assert!(!filter_passes(&filter, &dirt, true) && filter_passes(&filter, &sand, true));
    }

    #[test]
    fn the_magnet_leaves_fresh_drops_alone_but_not_ones_others_threw() {
        assert!(left_alone(10, false));
        assert!(!left_alone(10, true));
        assert!(!left_alone(0, false));
    }

    #[test]
    fn night_vision_renews_below_210_and_removes_only_its_own() {
        use NightVision::{Keep, Remove, Renew};
        assert_eq!(night_vision_step(true, false, None), Renew);
        assert_eq!(night_vision_step(true, true, Some(209)), Renew);
        assert_eq!(night_vision_step(true, true, Some(210)), Keep);
        assert_eq!(night_vision_step(false, true, Some(200)), Remove);
        assert_eq!(night_vision_step(false, true, Some(3600)), Keep);
        assert_eq!(night_vision_step(false, false, Some(200)), Keep);
    }
}
