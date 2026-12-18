//! Quantum Armor's event-driven card effects (movement, attributes, hits, breathing); tick effects are `power.rs`'s.

use super::wire::{CARDS, Installed, PIECES, Piece, Setting, Worn, charge, installed, powered, set_worn, worn};
use crate::api::player::{PlayerHooks, register_player_hooks};
use crate::api::storage::{item_power, set_item_power};
use mod_api::{
    AttributeModifier, AttributeOperation, ClientHost, Component, Compound, EquipmentSlotGroup, HitHost, Host, HostSide,
    HostTransaction, Identifier, ItemAttributeModifierEvent, ItemKey, ItemPlace, ItemStack, LivingBreatheEvent,
    LivingDamagePreEvent, LivingFallEvent, LivingIncomingDamageEvent, LivingJumpPowerEvent, LivingRef, LivingTravelEvent,
    LoopContext, LoopSide, MovementInputUpdateEvent, PlayerBreakSpeedEvent, PlayerRef, Registrar, ServerHost, Tag, TravelMode,
};
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex, OnceLock};

// Positions in `CARDS` (pinned by `card_indexes_name_their_cards`).
const WALK: usize = 0;
const SPRINT: usize = 1;
const STEP_ASSIST: usize = 2;
const JUMP_HEIGHT: usize = 3;
const LAVA_IMMUNITY: usize = 4;
const FLIGHT: usize = 5;
const WATER_BREATHING: usize = 6;
const HP_BUFFER: usize = 10;
const EVASION: usize = 11;
const STRENGTH: usize = 13;
const ATTACK_SPEED: usize = 14;
const LUCK: usize = 15;
const REACH: usize = 16;
const SWIM: usize = 17;
const FLIGHT_DRIFT: usize = 19;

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

/// AAEConfig `quantumArmorPercentageDamageAbsorption`.
const ABSORB_PERCENT: f64 = 30.0;
/// AE a piece pays for the damage it takes up, per point absorbed.
const ABSORB_AE_PER_POINT: f64 = 1000.0;
/// AE the boots must hold to cancel a fall.
const FALL_AE: f64 = 10.0;
/// Block break speed multiplier of the chestplate off the ground.
const AIRBORNE_BREAK_SPEED: f32 = 5.0;
const FIRE_DAMAGE: [&str; 3] = ["minecraft:lava", "minecraft:in_fire", "minecraft:on_fire"];

static KEYS: OnceLock<[ItemKey; 4]> = OnceLock::new();

const fn index(piece: Piece) -> usize {
    match piece {
        Piece::Head => 0,
        Piece::Chest => 1,
        Piece::Legs => 2,
        Piece::Feet => 3,
    }
}

/// `Inventory.getItem`'s number of a worn piece.
const fn inventory_slot(piece: Piece) -> u32 {
    match piece {
        Piece::Feet => 36,
        Piece::Legs => 37,
        Piece::Chest => 38,
        Piece::Head => 39,
    }
}

fn slot_group(piece: Piece) -> EquipmentSlotGroup {
    match piece {
        Piece::Head => EquipmentSlotGroup::Head,
        Piece::Chest => EquipmentSlotGroup::Chest,
        Piece::Legs => EquipmentSlotGroup::Legs,
        Piece::Feet => EquipmentSlotGroup::Feet,
    }
}

fn piece_of(key: ItemKey) -> Option<Piece> {
    let keys = KEYS.get()?;
    PIECES.iter().zip(keys).find(|(_, k)| **k == key).map(|((_, piece, _), _)| *piece)
}

// ---- Pure rules

/// The value a card runs at: a number input's setting, else the card's fixed value.
fn effective_value(card: usize, installed: &Installed) -> i32 {
    let spec = &CARDS[card];
    match spec.setting {
        Setting::NumInput | Setting::NumAndFilter => installed.value.clamp(spec.min, spec.max),
        Setting::None | Setting::Filter => spec.default,
    }
}

/// `isUpgradeEnabledAndPowered` for the cards `piece` takes: each with the value it runs at.
fn active_cards(piece: Piece, cards: &[(usize, Installed)], powered: impl Fn(usize) -> bool) -> Vec<(usize, i32)> {
    cards
        .iter()
        .filter(|(card, v)| v.toggle && CARDS[*card].pieces.contains(&piece) && powered(*card))
        .map(|(card, v)| (*card, effective_value(*card, v)))
        .collect()
}

/// The attributes a card adds on its piece, with their amounts (`QuantumArmorBase.getAttributeModifiers`).
fn attribute_adds(card: usize, value: i32) -> Vec<(&'static str, f64)> {
    let amount = f64::from(value);
    match card {
        STEP_ASSIST => vec![("minecraft:step_height", amount)],
        HP_BUFFER => vec![("minecraft:max_health", amount)],
        STRENGTH => vec![("minecraft:attack_damage", amount)],
        ATTACK_SPEED => vec![("minecraft:attack_speed", amount)],
        LUCK => vec![("minecraft:luck", amount)],
        REACH => vec![("minecraft:block_interaction_range", amount), ("minecraft:entity_interaction_range", amount)],
        _ => Vec::new(),
    }
}

/// What a speed card does to one tick of travel.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Speed {
    /// Horizontal velocity times this (a value under 1 on the ground slows the player).
    Slow(f64),
    /// An acceleration along the input (`moveRelative`).
    Push(f64),
}

/// `UpgradeCards` walk, sprint and swim speed; `flight` is the Flight card's value while flying with it, else 0.
fn speed_delta(value: i32, mult: f32, flight: i32, on_ground: bool, backwards: bool) -> Speed {
    let v = f64::from(value as f32 * mult);
    if v > 0.0 && v < 1.0 && on_ground {
        return Speed::Slow(v);
    }
    let mut push = v / 25.0 + f64::from(flight) / 25.0;
    if !on_ground {
        push /= 4.0;
    }
    if backwards {
        push /= 2.0;
    }
    Speed::Push(push)
}

fn sign(v: f64) -> f64 {
    if v > 0.0 {
        1.0
    } else if v < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// `Entity.moveRelative(speed, sign(input))`: the signed input, capped to length 1, scaled and turned by `yaw`.
fn push_vector(input: [f64; 3], speed: f64, yaw: f32) -> [f64; 3] {
    let v = input.map(sign);
    let len2 = v.iter().map(|c| c * c).sum::<f64>();
    if len2 < 1.0e-7 {
        return [0.0; 3];
    }
    let scale = if len2 > 1.0 { speed / len2.sqrt() } else { speed };
    let v = v.map(|c| c * scale);
    let (sin, cos) = f64::from(yaw).to_radians().sin_cos();
    [v[0] * cos - v[2] * sin, v[1], v[2] * cos + v[0] * sin]
}

/// The extra jump power of the Jump Height card (`value / 8`, doubled while sprinting).
fn jump_bonus(value: i32, sprinting: bool) -> f32 {
    value as f32 / 8.0 * if sprinting { 2.0 } else { 1.0 }
}

/// The Flight card's vertical push while jump or sneak is held.
fn flight_lift(value: i32, jump: bool, sneak: bool) -> f64 {
    let step = 0.1 * f64::from(value) / 35.0;
    match (jump, sneak) {
        (true, false) => step,
        (false, true) => -step,
        _ => 0.0,
    }
}

/// Whether the Evasion card turns a hit away; `roll` is a draw below 100.
fn evaded(roll: i32, chance: i32) -> bool {
    roll < chance
}

/// What the worn pieces take up of one hit.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Absorbed {
    /// The damage that goes on; 0 when it fell under 1.
    remaining: f32,
    /// AE each piece paid.
    paid: [f64; 4],
}

/// `AAELivingEntityEvents.incomingDamage`: a quarter of `ABSORB_PERCENT` of the hit per worn piece, paid in AE.
fn absorb(amount: f32, power: [Option<f64>; 4]) -> Absorbed {
    let share = f64::from(amount) * ABSORB_PERCENT / 100.0 / 4.0;
    let mut paid = [0.0; 4];
    let mut absorbed = 0.0;
    for (pay, held) in paid.iter_mut().zip(power) {
        let Some(held) = held else { continue };
        *pay = (share * ABSORB_AE_PER_POINT).min(held.max(0.0));
        absorbed += *pay / ABSORB_AE_PER_POINT;
    }
    let left = (f64::from(amount) - absorbed).max(0.0) as f32;
    Absorbed { remaining: if left < 1.0 { 0.0 } else { left }, paid }
}

/// Whether a player left the ground by jumping this tick (a jump costs the Jump Height card).
fn jumped(was_on_ground: bool, on_ground: bool, vertical: f64, jumping: bool, flying: bool) -> bool {
    was_on_ground && !on_ground && vertical > 0.0 && jumping && !flying
}

// ---- Per-side state

/// What the hooks without a host need besides the worn table (F-2): the body's state at the start of the tick.
#[derive(Clone, Copy, Debug)]
struct Stance {
    yaw: f32,
    on_ground: bool,
    in_water: bool,
    gliding: bool,
    under_water: bool,
    vertical: f64,
    chest: bool,
    /// The Flight Drift card's value; 0 is a real setting, so it is not in the worn table.
    drift: Option<i32>,
    /// The `neoforge:swim_speed` attribute.
    swim: f64,
    /// AE held by each worn piece.
    power: [Option<f64>; 4],
}

impl Default for Stance {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            on_ground: false,
            in_water: false,
            gliding: false,
            under_water: false,
            vertical: 0.0,
            chest: false,
            drift: None,
            swim: 1.0,
            power: [None; 4],
        }
    }
}

/// By (server side, entity id), as the worn table.
static STANCES: LazyLock<Mutex<HashMap<(bool, u32), Stance>>> = LazyLock::new(Default::default);

fn stance(side: LoopSide, entity: u32) -> Option<Stance> {
    STANCES.lock().unwrap_or_else(|e| e.into_inner()).get(&(side == LoopSide::Server, entity)).copied()
}

fn set_stance(side: LoopSide, entity: u32, stance: Option<Stance>) {
    let mut table = STANCES.lock().unwrap_or_else(|e| e.into_inner());
    let at = (side == LoopSide::Server, entity);
    match stance {
        Some(s) => table.insert(at, s),
        None => table.remove(&at),
    };
}

/// The local player's jump and sneak keys, from `movement_input_update`.
static KEYS_HELD: Mutex<(bool, bool)> = Mutex::new((false, false));
/// The client player the table was last filled for.
static LOCAL: Mutex<Option<u32>> = Mutex::new(None);

/// AE a piece owes, charged at the next server tick: the hit hooks have no way to write a stack.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Owed {
    /// A card's cost, before `UsageMultiplier`.
    card: f64,
    /// AE taken as it is.
    raw: f64,
}

static OWED: LazyLock<Mutex<HashMap<u32, [Owed; 4]>>> = LazyLock::new(Default::default);
/// Server players whose fire the Lava Immunity card has put out since their last tick.
static EXTINGUISH: LazyLock<Mutex<HashSet<u32>>> = LazyLock::new(Default::default);

fn owe(entity: u32, piece: Piece, f: impl FnOnce(&mut Owed)) {
    let mut table = OWED.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut table.entry(entity).or_default()[index(piece)]);
}

fn owe_card(entity: u32, card: usize) {
    if let Some(piece) = CARDS[card].pieces.first() {
        owe(entity, *piece, |o| o.card += f64::from(CARDS[card].cost));
    }
}

fn take_owed(entity: u32) -> [Owed; 4] {
    OWED.lock().unwrap_or_else(|e| e.into_inner()).remove(&entity).unwrap_or_default()
}

/// The entity id each server player last ticked with: logout names a uuid, the tables above are by entity id.
static ENTITIES: LazyLock<Mutex<HashMap<u128, u32>>> = LazyLock::new(Default::default);

fn forget_entity(entity: u32) {
    set_worn(LoopSide::Server, entity, None);
    set_stance(LoopSide::Server, entity, None);
    OWED.lock().unwrap_or_else(|e| e.into_inner()).remove(&entity);
    EXTINGUISH.lock().unwrap_or_else(|e| e.into_inner()).remove(&entity);
}

fn track(player: u128, entity: u32) {
    let old = ENTITIES.lock().unwrap_or_else(|e| e.into_inner()).insert(player, entity);
    if let Some(old) = old.filter(|old| *old != entity) {
        forget_entity(old);
    }
}

pub(crate) fn player_logout(player: u128) {
    let entity = ENTITIES.lock().unwrap_or_else(|e| e.into_inner()).remove(&player);
    if let Some(entity) = entity {
        forget_entity(entity);
    }
}

/// Server state of every player goes with the world.
pub(crate) fn forget_all() {
    forget_side(true);
    ENTITIES.lock().unwrap_or_else(|e| e.into_inner()).clear();
    OWED.lock().unwrap_or_else(|e| e.into_inner()).clear();
    EXTINGUISH.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// Client state goes when the player leaves the world.
pub(crate) fn client_forget() {
    forget_side(false);
    *KEYS_HELD.lock().unwrap_or_else(|e| e.into_inner()) = (false, false);
    *LOCAL.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn forget_side(server: bool) {
    let side = if server { LoopSide::Server } else { LoopSide::Client };
    let mut table = STANCES.lock().unwrap_or_else(|e| e.into_inner());
    let gone: Vec<u32> = table.keys().filter(|(s, _)| *s == server).map(|(_, id)| *id).collect();
    for id in gone {
        table.remove(&(server, id));
        set_worn(side, id, None);
    }
}

// ---- Reading the player

/// What one tick's start shows of a player.
struct Frame {
    stacks: Vec<(Piece, ItemStack)>,
    worn: Worn,
    stance: Stance,
}

fn observe(host: &dyn Host, player: PlayerRef, jump_sneak: Option<(bool, bool)>) -> Option<Frame> {
    let keys = KEYS.get()?;
    let stacks: Vec<(Piece, ItemStack)> = player.with_inventory(host, |view| {
        PIECES
            .iter()
            .zip(keys)
            .filter_map(|((_, piece, _), key)| {
                let held = view.get(inventory_slot(*piece))?;
                (held.item() == *key).then(|| held.project()).flatten().map(|stack| (*piece, stack))
            })
            .collect()
    })?;
    if stacks.is_empty() {
        return Some(Frame { stacks, worn: Worn::default(), stance: Stance::default() });
    }
    let entity = player.entity();
    let living = LivingRef::new(entity);
    let (jump, sneak) = jump_sneak.unwrap_or_else(|| {
        (living.is_jumping(host).unwrap_or(false), entity.is_shift_key_down(host).unwrap_or(false))
    });
    let mut worn = Worn {
        flying: player.abilities(host).is_some_and(|a| a.flying),
        sprinting: entity.is_sprinting(host).unwrap_or(false),
        jump,
        sneak,
        ..Worn::default()
    };
    let mut stance = Stance {
        yaw: entity.rotation(host).map_or(0.0, |r| r[0]),
        on_ground: entity.on_ground(host).unwrap_or(false),
        in_water: entity.is_in_water(host).unwrap_or(false),
        gliding: living.is_gliding(host).unwrap_or(false),
        under_water: entity.is_under_water(host).unwrap_or(false),
        vertical: entity.delta_movement(host).map_or(0.0, |v| v[1]),
        swim: living.attribute_value(host, "neoforge:swim_speed").unwrap_or(1.0),
        ..Stance::default()
    };
    for (piece, stack) in &stacks {
        stance.power[index(*piece)] = Some(item_power(stack));
        stance.chest |= *piece == Piece::Chest;
        for (card, value) in active_cards(*piece, &installed(stack), |c| powered(stack, c)) {
            if card == FLIGHT_DRIFT {
                stance.drift = Some(value);
            } else {
                worn.value[card] = value;
            }
        }
        if *piece == Piece::Feet {
            worn.boots_powered = item_power(stack) >= FALL_AE;
        }
    }
    Some(Frame { stacks, worn, stance })
}

fn publish(side: LoopSide, entity: u32, frame: &Frame) {
    if frame.stacks.is_empty() {
        set_worn(side, entity, None);
        set_stance(side, entity, None);
    } else {
        set_worn(side, entity, Some(frame.worn));
        set_stance(side, entity, Some(frame.stance));
    }
}

// ---- The server's tick

fn stack_of(frame: &Frame, piece: Piece) -> Option<&ItemStack> {
    frame.stacks.iter().find(|(p, _)| *p == piece).map(|(_, s)| s)
}

/// Whether a speed card runs this tick (the conditions of `UpgradeCards`' walk, sprint and swim abilities).
fn speed_runs(card: usize, worn: &Worn, stance: &Stance) -> bool {
    if worn.value[card] <= 0 {
        return false;
    }
    let flight_ok = !worn.flying || worn.value[FLIGHT] > 0;
    match card {
        WALK => !worn.sprinting && !stance.in_water && flight_ok,
        SPRINT => worn.sprinting && !stance.in_water && flight_ok,
        SWIM => stance.in_water && !worn.flying,
        _ => false,
    }
}

/// What a tick settles: what hits and breaths ran up, plus a jump; `power.rs` and `grid.rs` own every other charge.
fn tick_owed(before: Option<Stance>, now: &Stance, worn: &Worn, mut owed: [Owed; 4]) -> [Owed; 4] {
    if let Some(prev) = before
        && worn.value[JUMP_HEIGHT] > 0
        && jumped(prev.on_ground, now.on_ground, now.vertical, worn.jump, worn.flying)
    {
        owed[index(Piece::Feet)].card += f64::from(CARDS[JUMP_HEIGHT].cost);
    }
    owed
}

fn server_tick(host: &mut dyn ServerHost, player: PlayerRef) {
    let id = player.entity().id();
    track(player.uuid(), id);
    let before = stance(LoopSide::Server, id);
    let Some(frame) = observe(&*host, player, None) else {
        publish(LoopSide::Server, id, &Frame { stacks: Vec::new(), worn: Worn::default(), stance: Stance::default() });
        return;
    };
    publish(LoopSide::Server, id, &frame);
    let creative = player.is_creative(&*host).unwrap_or(false);
    let owed = tick_owed(before, &frame.stance, &frame.worn, take_owed(id));
    if EXTINGUISH.lock().unwrap_or_else(|e| e.into_inner()).remove(&id) {
        let _ = player.entity().set_remaining_fire_ticks(host, 0);
    }
    settle(host, player, &frame, owed, creative);
}

/// Takes what the tick owes from each worn piece's charge, in one edit per piece.
fn settle(host: &mut dyn ServerHost, player: PlayerRef, frame: &Frame, owed: [Owed; 4], creative: bool) {
    for (_, piece, _) in PIECES {
        let due = owed[index(piece)];
        let Some(key) = KEYS.get().map(|k| k[index(piece)]) else { return };
        if stack_of(frame, piece).is_none() || (due.card <= 0.0 && due.raw <= 0.0) {
            continue;
        }
        let place = ItemPlace::PlayerSlot { player: player.uuid(), slot: piece.slot() };
        let _ = host.transaction(|host, tx| {
            place.edit(host, tx, |ed| {
                if ed.original().item() != key {
                    return;
                }
                let Some(mut stack) = ed.original().project() else { return };
                charge(&mut stack, due.card, creative);
                if !creative && due.raw > 0.0 {
                    let left = (item_power(&stack) - due.raw).max(0.0);
                    set_item_power(&mut stack, left);
                }
                if let Some(data) = stack.get(&CustomData) {
                    let _ = ed.set(&CustomData, data);
                }
            })
        });
    }
}

// ---- The client's tick

fn client_tick_pre(host: &dyn ClientHost, player: PlayerRef) {
    let id = player.entity().id();
    let keys = *KEYS_HELD.lock().unwrap_or_else(|e| e.into_inner());
    let Some(frame) = observe(host, player, Some(keys)) else {
        set_worn(LoopSide::Client, id, None);
        set_stance(LoopSide::Client, id, None);
        return;
    };
    *LOCAL.lock().unwrap_or_else(|e| e.into_inner()) = Some(id);
    publish(LoopSide::Client, id, &frame);
}

// ---- The listener

struct Effects;

static EFFECTS: Effects = Effects;

fn is_player(kind: &str) -> bool {
    kind == "minecraft:player"
}

impl PlayerHooks for Effects {
    fn player_tick_pre(&self, host: HostSide, player: PlayerRef) {
        match host {
            HostSide::Server(host) => server_tick(host, player),
            HostSide::Client(host) => client_tick_pre(&*host, player),
        }
    }

    fn movement_input(&self, _host: &dyn ClientHost, event: &mut MovementInputUpdateEvent<'_>) {
        let keys = event.input.key_presses;
        *KEYS_HELD.lock().unwrap_or_else(|e| e.into_inner()) = (keys.jump, keys.sneak);
        let Some(id) = *LOCAL.lock().unwrap_or_else(|e| e.into_inner()) else { return };
        if let Some(mut w) = worn(LoopSide::Client, id) {
            w.jump = keys.jump;
            w.sneak = keys.sneak;
            set_worn(LoopSide::Client, id, Some(w));
        }
    }

    fn attribute_modifiers(&self, event: &mut ItemAttributeModifierEvent<'_>) {
        let Some(piece) = piece_of(event.stack.item()) else { return };
        let Some(stack) = event.stack.project() else { return };
        for (card, value) in active_cards(piece, &installed(&stack), |c| powered(&stack, c)) {
            let id = format!("advanced_ae:quantum_{}", CARDS[card].key.to_lowercase());
            for (attribute, amount) in attribute_adds(card, value) {
                let (Ok(attribute), Ok(id)) = (Identifier::parse(attribute), Identifier::parse(&id)) else { continue };
                event.modifiers.add(attribute, AttributeModifier::new(id, amount, AttributeOperation::AddValue), slot_group(piece));
            }
        }
    }

    fn travel(&self, cx: &dyn LoopContext, event: &mut LivingTravelEvent<'_>) {
        if !is_player(event.kind) {
            return;
        }
        let (Some(w), Some(s)) = (worn(cx.side(), event.entity), stance(cx.side(), event.entity)) else { return };
        let flight = w.value[FLIGHT];
        let backwards = event.input[2] < 0.0;
        match event.mode {
            TravelMode::Air | TravelMode::Flying => {
                let flying = event.mode == TravelMode::Flying;
                for card in [WALK, SPRINT] {
                    let ran = speed_runs(card, &Worn { flying, ..w }, &s);
                    if ran {
                        let boost = if flying { flight } else { 0 };
                        let speed = speed_delta(w.value[card], CARDS[card].mult, boost, s.on_ground, backwards);
                        apply_speed(event, speed, s.yaw);
                    }
                }
                if flying {
                    if flight > 0 {
                        event.velocity[1] += flight_lift(flight, w.jump, w.sneak);
                    }
                    let idle = event.input[0] == 0.0 && event.input[2] == 0.0 && !w.jump && !w.sneak;
                    if let (Some(drift), true) = (s.drift, idle) {
                        let keep = f64::from(drift) / 100.0;
                        event.velocity[0] *= keep;
                        event.velocity[2] *= keep;
                    }
                }
            }
            TravelMode::Water => {
                if speed_runs(SWIM, &Worn { flying: false, ..w }, &s) {
                    let speed = speed_delta(w.value[SWIM], CARDS[SWIM].mult, 0, s.on_ground, backwards);
                    apply_speed(event, speed, s.yaw);
                }
            }
            _ => {}
        }
    }

    fn jump_power(&self, cx: &dyn LoopContext, event: &mut LivingJumpPowerEvent<'_>) {
        if !is_player(event.kind) {
            return;
        }
        let (Some(w), Some(s)) = (worn(cx.side(), event.entity), stance(cx.side(), event.entity)) else { return };
        if w.value[JUMP_HEIGHT] > 0 && !s.in_water && !s.gliding {
            event.power += jump_bonus(w.value[JUMP_HEIGHT], w.sprinting);
        }
    }

    fn fall(&self, cx: &dyn LoopContext, event: &mut LivingFallEvent<'_>) {
        if is_player(event.kind) && worn(cx.side(), event.entity).is_some_and(|w| w.boots_powered) {
            event.distance = 0.0;
        }
    }

    fn incoming_damage(&self, host: &mut dyn HitHost, event: &mut LivingIncomingDamageEvent<'_>) {
        if !is_player(event.kind) {
            return;
        }
        let id = event.entity as u32;
        let Some(w) = worn(LoopSide::Server, id) else { return };
        if w.value[LAVA_IMMUNITY] > 0 && FIRE_DAMAGE.contains(&event.source.damage_type) {
            event.cancelled = true;
            owe_card(id, LAVA_IMMUNITY);
            EXTINGUISH.lock().unwrap_or_else(|e| e.into_inner()).insert(id);
        } else if w.value[EVASION] > 0
            && let Some(roll) = host.with_random(|r| r.next_int_bound(100))
            && evaded(roll, w.value[EVASION])
        {
            event.cancelled = true;
            owe_card(id, EVASION);
        }
    }

    fn damage_pre(&self, _host: &mut dyn HitHost, event: &mut LivingDamagePreEvent<'_>) {
        if !is_player(event.kind) {
            return;
        }
        let id = event.entity as u32;
        let Some(s) = stance(LoopSide::Server, id) else { return };
        if s.power.iter().all(Option::is_none) {
            return;
        }
        let owed = OWED.lock().unwrap_or_else(|e| e.into_inner()).get(&id).copied().unwrap_or_default();
        let power = std::array::from_fn(|i| s.power[i].map(|p| p - owed[i].raw - owed[i].card));
        let taken = absorb(event.container.new_damage(), power);
        let _ = event.container.set_new_damage(taken.remaining);
        for (_, piece, _) in PIECES {
            let paid = taken.paid[index(piece)];
            if paid > 0.0 {
                owe(id, piece, |o| o.raw += paid);
            }
        }
    }

    fn breathe(&self, _host: &mut dyn ServerHost, event: &mut LivingBreatheEvent) {
        let id = event.entity.entity().id();
        if !event.can_breathe && worn(LoopSide::Server, id).is_some_and(|w| w.value[WATER_BREATHING] > 0) {
            event.can_breathe = true;
            owe_card(id, WATER_BREATHING);
        }
    }

    fn break_speed(&self, _host: &dyn Host, event: &mut PlayerBreakSpeedEvent) {
        let at = stance(LoopSide::Server, event.player).or_else(|| stance(LoopSide::Client, event.player));
        let Some(s) = at.filter(|s| s.chest) else { return };
        if !s.on_ground {
            event.new_speed *= AIRBORNE_BREAK_SPEED;
        }
        if s.under_water && s.swim < 1.0 && s.swim > 0.0 {
            event.new_speed /= s.swim as f32;
        }
    }
}

fn apply_speed(event: &mut LivingTravelEvent<'_>, speed: Speed, yaw: f32) {
    match speed {
        Speed::Slow(v) => {
            event.velocity[0] *= v;
            event.velocity[2] *= v;
        }
        Speed::Push(push) => {
            let delta = push_vector(*event.input, push, yaw);
            for (v, d) in event.velocity.iter_mut().zip(delta) {
                *v += d;
            }
        }
    }
}

/// Registers the listener and the keys it compares against.
pub(crate) fn register(r: &mut dyn Registrar) {
    let _ = KEYS.set(PIECES.map(|(id, _, _)| r.item_key(id)));
    register_player_hooks(&EFFECTS);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(key: &str) -> usize {
        CARDS.iter().position(|c| c.key == key).unwrap()
    }

    #[test]
    fn card_indexes_name_their_cards() {
        let named = [
            (WALK, "WALK_SPEED"),
            (SPRINT, "SPRINT_SPEED"),
            (STEP_ASSIST, "STEP_ASSIST"),
            (JUMP_HEIGHT, "JUMP_HEIGHT"),
            (LAVA_IMMUNITY, "LAVA_IMMUNITY"),
            (FLIGHT, "FLIGHT"),
            (WATER_BREATHING, "WATER_BREATHING"),
            (HP_BUFFER, "HP_BUFFER"),
            (EVASION, "EVASION"),
            (STRENGTH, "STRENGTH"),
            (ATTACK_SPEED, "ATTACK_SPEED"),
            (LUCK, "LUCK"),
            (REACH, "REACH"),
            (SWIM, "SWIM_SPEED"),
            (FLIGHT_DRIFT, "FLIGHT_DRIFT"),
        ];
        for (i, key) in named {
            assert_eq!(card(key), i);
        }
    }

    #[test]
    fn the_effects_tick_charges_only_a_jump() {
        let none = [Owed::default(); 4];
        let ground = Stance { on_ground: true, ..Stance::default() };
        let rising = Stance { vertical: 0.42, ..Stance::default() };
        let mut every = Worn { value: [1; CARDS.len()], ..Worn::default() };
        for now in [ground, rising, Stance { in_water: true, ..ground }] {
            assert_eq!(tick_owed(Some(ground), &now, &every, none), none);
        }
        every.jump = true;
        let jump = tick_owed(Some(ground), &rising, &every, none);
        assert_eq!(jump[index(Piece::Feet)], Owed { card: 10.0, raw: 0.0 });
        assert!([Piece::Head, Piece::Chest, Piece::Legs].iter().all(|p| jump[index(*p)] == Owed::default()));
    }

    #[test]
    fn walking_slow_on_the_ground_and_pushing_in_the_air() {
        assert_eq!(speed_delta(5, 0.1, 0, true, false), Speed::Slow(0.5));
        assert_eq!(speed_delta(10, 0.1, 0, true, false), Speed::Push(1.0 / 25.0));
        assert_eq!(speed_delta(60, 0.1, 0, true, false), Speed::Push(6.0 / 25.0));
        assert_eq!(speed_delta(60, 0.1, 0, false, false), Speed::Push(6.0 / 100.0));
        assert_eq!(speed_delta(60, 0.1, 0, true, true), Speed::Push(6.0 / 50.0));
        assert_eq!(speed_delta(80, 0.1, 10, false, true), Speed::Push((8.0 / 25.0 + 10.0 / 25.0) / 8.0));
    }

    #[test]
    fn a_push_follows_the_signed_input_and_the_yaw() {
        assert_eq!(push_vector([0.0; 3], 1.0, 0.0), [0.0; 3]);
        let forward = push_vector([0.0, 0.0, 0.3], 0.5, 0.0);
        assert!((forward[2] - 0.5).abs() < 1e-12 && forward[0].abs() < 1e-12);
        let turned = push_vector([0.0, 0.0, 1.0], 0.5, 90.0);
        assert!((turned[0] + 0.5).abs() < 1e-12 && turned[2].abs() < 1e-12);
        let diagonal = push_vector([1.0, 0.0, 1.0], 1.0, 0.0);
        assert!((diagonal[0].hypot(diagonal[2]) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn jump_and_flight_numbers() {
        assert_eq!(jump_bonus(3, false), 0.375);
        assert_eq!(jump_bonus(3, true), 0.75);
        assert_eq!(flight_lift(10, true, false), 0.1 * 10.0 / 35.0);
        assert_eq!(flight_lift(10, false, true), -(0.1 * 10.0 / 35.0));
        assert_eq!(flight_lift(10, true, true), 0.0);
        assert_eq!(flight_lift(10, false, false), 0.0);
        assert!(jumped(true, false, 0.42, true, false));
        assert!(!jumped(true, false, 0.42, true, true) && !jumped(false, false, 0.42, true, false) && !jumped(true, false, -0.1, true, false));
    }

    #[test]
    fn evasion_is_a_draw_under_the_chance() {
        assert!(evaded(29, 30) && !evaded(30, 30) && !evaded(0, 0));
    }

    #[test]
    fn worn_pieces_absorb_a_quarter_of_the_share_each() {
        let full = [Some(1.0e9); 4];
        let all = absorb(20.0, full);
        assert_eq!(all.remaining, 14.0);
        assert_eq!(all.paid, [1500.0; 4]);
        let two = absorb(20.0, [None, Some(1.0e9), None, Some(1.0e9)]);
        assert_eq!(two.remaining, 17.0);
        assert_eq!(two.paid, [0.0, 1500.0, 0.0, 1500.0]);
        let drained = absorb(20.0, [Some(500.0), None, None, None]);
        assert_eq!(drained.paid[0], 500.0);
        assert_eq!(drained.remaining, 19.5);
    }

    #[test]
    fn what_falls_under_one_is_dropped() {
        assert_eq!(absorb(1.2, [Some(1.0e9); 4]).remaining, 0.0);
        assert_eq!(absorb(3.0, [Some(1.0e9); 4]).remaining, 2.1);
        assert_eq!(absorb(5.0, [None; 4]), Absorbed { remaining: 5.0, paid: [0.0; 4] });
    }

    #[test]
    fn only_enabled_powered_cards_of_the_piece_are_active() {
        let on = Installed::fresh(WALK);
        let off = Installed { toggle: false, ..Installed::fresh(SPRINT) };
        let cards = vec![(WALK, on), (SPRINT, off), (card("STEP_ASSIST"), Installed::fresh(STEP_ASSIST))];
        assert_eq!(active_cards(Piece::Legs, &cards, |_| true), [(WALK, 60)]);
        assert_eq!(active_cards(Piece::Feet, &cards, |_| true), [(STEP_ASSIST, 3)]);
        assert!(active_cards(Piece::Legs, &cards, |_| false).is_empty());
        assert!(active_cards(Piece::Head, &cards, |_| true).is_empty());
    }

    #[test]
    fn a_numeric_setting_is_kept_within_its_range() {
        let mut v = Installed::fresh(WALK);
        v.value = 500;
        assert_eq!(effective_value(WALK, &v), 60);
        v.value = -4;
        assert_eq!(effective_value(WALK, &v), 1);
        v = Installed::fresh(card("HP_BUFFER"));
        v.value = 3;
        assert_eq!(effective_value(HP_BUFFER, &v), 20);
        v = Installed::fresh(FLIGHT_DRIFT);
        v.value = 0;
        assert_eq!(effective_value(FLIGHT_DRIFT, &v), 0);
    }

    #[test]
    fn the_attribute_cards_add_to_their_attributes() {
        assert_eq!(attribute_adds(STEP_ASSIST, 3), [("minecraft:step_height", 3.0)]);
        assert_eq!(attribute_adds(HP_BUFFER, 20), [("minecraft:max_health", 20.0)]);
        assert_eq!(attribute_adds(STRENGTH, 10), [("minecraft:attack_damage", 10.0)]);
        assert_eq!(attribute_adds(ATTACK_SPEED, 5), [("minecraft:attack_speed", 5.0)]);
        assert_eq!(attribute_adds(LUCK, 2), [("minecraft:luck", 2.0)]);
        assert_eq!(
            attribute_adds(REACH, 5),
            [("minecraft:block_interaction_range", 5.0), ("minecraft:entity_interaction_range", 5.0)]
        );
        assert!(attribute_adds(WALK, 60).is_empty());
    }

    #[test]
    fn speed_cards_follow_sprinting_water_and_flight() {
        let mut w = Worn::default();
        w.value[WALK] = 60;
        w.value[SPRINT] = 80;
        w.value[SWIM] = 40;
        let dry = Stance::default();
        assert!(speed_runs(WALK, &w, &dry) && !speed_runs(SPRINT, &w, &dry));
        w.sprinting = true;
        assert!(!speed_runs(WALK, &w, &dry) && speed_runs(SPRINT, &w, &dry));
        let wet = Stance { in_water: true, ..Stance::default() };
        assert!(!speed_runs(SPRINT, &w, &wet) && speed_runs(SWIM, &w, &wet));
        w.flying = true;
        assert!(!speed_runs(SPRINT, &w, &dry));
        w.value[FLIGHT] = 10;
        assert!(speed_runs(SPRINT, &w, &dry));
    }

    #[test]
    fn owed_energy_is_kept_per_piece_until_taken() {
        let id = 0xAAE5_0001;
        owe_card(id, EVASION);
        owe_card(id, EVASION);
        owe(id, Piece::Chest, |o| o.raw += 7.0);
        let owed = take_owed(id);
        assert_eq!(owed[index(Piece::Feet)], Owed { card: 20.0, raw: 0.0 });
        assert_eq!(owed[index(Piece::Chest)], Owed { card: 0.0, raw: 7.0 });
        assert_eq!(take_owed(id), [Owed::default(); 4]);
    }

    /// Held by tests that keep server rows, as `forget_side(true)` drops every one.
    static SERVER_ROWS: Mutex<()> = Mutex::new(());

    fn fill_server_rows(player: u128, entity: u32) {
        track(player, entity);
        set_stance(LoopSide::Server, entity, Some(Stance::default()));
        set_worn(LoopSide::Server, entity, Some(Worn::default()));
        owe_card(entity, EVASION);
        EXTINGUISH.lock().unwrap_or_else(|e| e.into_inner()).insert(entity);
    }

    fn server_rows(entity: u32) -> [bool; 4] {
        [
            stance(LoopSide::Server, entity).is_some(),
            worn(LoopSide::Server, entity).is_some(),
            OWED.lock().unwrap_or_else(|e| e.into_inner()).contains_key(&entity),
            EXTINGUISH.lock().unwrap_or_else(|e| e.into_inner()).contains(&entity),
        ]
    }

    fn tracked(player: u128) -> Option<u32> {
        ENTITIES.lock().unwrap_or_else(|e| e.into_inner()).get(&player).copied()
    }

    #[test]
    fn logout_drops_only_that_players_server_rows() {
        let _rows = SERVER_ROWS.lock().unwrap_or_else(|e| e.into_inner());
        let (leaver, stayer) = (0xAAE5_1001, 0xAAE5_1002);
        let (gone, kept) = (0xAAE5_0101, 0xAAE5_0102);
        fill_server_rows(leaver, gone);
        fill_server_rows(stayer, kept);
        set_stance(LoopSide::Client, gone, Some(Stance::default()));
        set_worn(LoopSide::Client, gone, Some(Worn::default()));
        crate::addons::advanced_ae::player_logout(leaver);
        assert_eq!((tracked(leaver), server_rows(gone)), (None, [false; 4]));
        assert_eq!((tracked(stayer), server_rows(kept)), (Some(kept), [true; 4]));
        assert!(stance(LoopSide::Client, gone).is_some() && worn(LoopSide::Client, gone).is_some());
        player_logout(stayer);
        assert_eq!(server_rows(kept), [false; 4]);
    }

    #[test]
    fn a_new_entity_id_drops_the_old_ones_rows() {
        let _rows = SERVER_ROWS.lock().unwrap_or_else(|e| e.into_inner());
        let (player, old, new) = (0xAAE5_1003, 0xAAE5_0103, 0xAAE5_0104);
        fill_server_rows(player, old);
        track(player, old);
        assert_eq!(server_rows(old), [true; 4]);
        track(player, new);
        assert_eq!((tracked(player), server_rows(old)), (Some(new), [false; 4]));
        player_logout(player);
    }

    #[test]
    fn forgetting_a_side_leaves_the_other() {
        let _rows = SERVER_ROWS.lock().unwrap_or_else(|e| e.into_inner());
        let id = 0xAAE5_0002;
        set_stance(LoopSide::Server, id, Some(Stance::default()));
        set_stance(LoopSide::Client, id, Some(Stance::default()));
        set_worn(LoopSide::Server, id, Some(Worn::default()));
        client_forget();
        assert!(stance(LoopSide::Client, id).is_none() && stance(LoopSide::Server, id).is_some());
        forget_side(true);
        assert!(stance(LoopSide::Server, id).is_none() && worn(LoopSide::Server, id).is_none());
    }
}
