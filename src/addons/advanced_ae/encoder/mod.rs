//! The handheld Advanced Pattern Encoder (AdvPatternEncoderItem, AdvPatternEncoderMenu, AdvPatternEncoderHost).

mod screen;

use crate::addons::advanced_ae::wire::{
    ADV_PATTERN, ENC_COLS, ENC_IN, ENC_OUT, ENCODER, ENCODER_MENU, enc_decode, rows, write_dirs,
};
use crate::api::AeKey;
use crate::api::hosts::{pattern_lists, retag_pattern};
use crate::api::menu::{rate_ok, register_screen_scroll, register_server_tick};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

const TITLE_KEY: &str = "gui.advanced_ae.AdvPatternEncoder";
const PROCESSING_PATTERN: &str = "ae2:processing_pattern";
/// The item's custom data: `{in, out}`, each an item stack (AdvPatternEncoderHost.inOutInventory).
const SLOTS_KEY: &str = "advanced_ae:encoder";
/// By menu slot: `ENC_IN`, `ENC_OUT`.
const SLOT_NAMES: [&str; 2] = ["in", "out"];
const OFF_HAND_SLOT: i32 = -106;
const OFF_HAND_INDEX: usize = 40;
/// The main inventory and hotbar.
const INVENTORY_SLOTS: usize = 36;
/// ClickType.SWAP as `menu_clicked` gives it.
const SWAP: i32 = 2;

type Faces = Vec<(AeKey, Option<Direction>)>;
type Saved = [Option<Compound>; 2];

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

fn saved_in(data: &Compound) -> Saved {
    let slots = match data.get(&JavaString::from(SLOTS_KEY)) {
        Some(Tag::Compound(c)) => Some(c),
        _ => None,
    };
    SLOT_NAMES.map(|name| match slots?.get(&JavaString::from(name))? {
        Tag::Compound(c) => Some(c.clone()),
        _ => None,
    })
}

fn save_into(data: &mut Compound, saved: Saved) {
    let mut slots = Compound::new();
    for (name, stack) in SLOT_NAMES.into_iter().zip(saved) {
        if let Some(stack) = stack {
            slots.insert(JavaString::from(name), Tag::Compound(stack));
        }
    }
    if slots.is_empty() {
        data.remove(&JavaString::from(SLOTS_KEY));
    } else {
        data.insert(JavaString::from(SLOTS_KEY), Tag::Compound(slots));
    }
}

fn stored_stacks(host: &dyn Host, encoder: &ItemStack) -> [Option<ItemStack>; 2] {
    saved_in(&encoder.get(&CustomData).unwrap_or_default()).map(|tag| ItemStack::from_nbt(host, &tag?))
}

fn persist(host: &mut dyn ServerHost, player: u128, slot: i32, stacks: [Option<ItemStack>; 2]) -> bool {
    let mut saved: Saved = [None, None];
    for (out, stack) in saved.iter_mut().zip(&stacks) {
        if let Some(stack) = stack {
            let Some(tag) = stack.to_nbt(&*host) else { return false };
            *out = Some(tag);
        }
    }
    let place = ItemPlace::PlayerSlot { player, slot };
    host.transaction(|host, tx| {
        place.edit(host, tx, |editor| {
            let mut data = editor.get(&CustomData).unwrap_or_default();
            save_into(&mut data, saved);
            if data.is_empty() {
                editor.remove(&CustomData);
            } else {
                let _ = editor.set(&CustomData, data);
            }
        })
    })
    .is_ok()
}

/// What a batch of slot changes asks of the other slot (AdvPatternEncoderMenu.onChangeInventory).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reaction {
    /// The output follows the new input.
    Derive,
    /// The output was taken: the input is used up.
    ConsumeInput,
}

/// `changes` are `(slot, held before, holds now)`. Players can't fill the output, so a batch that does is a restore.
fn reaction(changes: impl IntoIterator<Item = (usize, bool, bool)>) -> Option<Reaction> {
    let (mut input, mut output) = (false, None);
    for (slot, had, has) in changes {
        match slot {
            ENC_IN => input = true,
            ENC_OUT => output = Some((had, has)),
            _ => {}
        }
    }
    match output {
        Some((false, true)) => None,
        _ if input => Some(Reaction::Derive),
        Some((_, false)) => Some(Reaction::ConsumeInput),
        _ => None,
    }
}

/// The output for `input`: an advanced pattern as it is, AE2's processing pattern with no faces, else nothing.
fn derive(host: &dyn Host, input: &ItemStack) -> Option<ItemStack> {
    match input.item().id(host)? {
        ADV_PATTERN => Some(input.clone()),
        PROCESSING_PATTERN => {
            let mut output = retag_pattern(host, input, ADV_PATTERN)?;
            let faces = rows(&output);
            write_dirs(&mut output, &faces);
            Some(output)
        }
        _ => None,
    }
}

/// `faces` with button `id`'s row set to its column's face; None for a button outside the rows.
fn with_face(mut faces: Faces, id: i32) -> Option<Faces> {
    let (row, col) = enc_decode(id)?;
    faces.get_mut(row)?.1 = ENC_COLS[col];
    Some(faces)
}

#[derive(Clone)]
struct Session {
    slot: i32,
    window: Option<i32>,
    /// The menu's slots hold the item's: until then clicks are refused.
    restored: bool,
    /// The menu is writing its own slots, which the output's rule lets through.
    writing: bool,
}

static SESSIONS: LazyLock<Mutex<HashMap<u128, Session>>> = LazyLock::new(Default::default);

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<u128, Session>) -> R) -> R {
    f(&mut SESSIONS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn session(player: u128) -> Option<Session> {
    with_sessions(|s| s.get(&player).cloned())
}

fn update(player: u128, f: impl FnOnce(&mut Session)) {
    with_sessions(|s| {
        if let Some(session) = s.get_mut(&player) {
            f(session);
        }
    });
}

fn end(player: u128) {
    with_sessions(|s| s.remove(&player));
}

pub(crate) fn forget_all() {
    with_sessions(HashMap::clear);
}

pub(crate) fn client_forget() {
    screen::client_forget();
}

/// The inventory index (`MenuContainer::Player`, a swap's button) of an `ItemPlace::PlayerSlot` number.
fn inventory_index(slot: i32) -> Option<usize> {
    if slot == OFF_HAND_SLOT { Some(OFF_HAND_INDEX) } else { usize::try_from(slot).ok().filter(|s| *s < INVENTORY_SLOTS) }
}

/// A number or off-hand key would move the encoder out from under its menu.
fn swaps_encoder(slot: i32, mode: i32, button: i32) -> bool {
    mode == SWAP && inventory_index(slot).is_some_and(|i| usize::try_from(button) == Ok(i))
}

/// The encoder still in the slot it opened from.
fn held(host: &mut dyn ServerHost, player: u128, slot: i32) -> Option<ItemStack> {
    let stack = ItemPlace::PlayerSlot { player, slot }.with_stack(host, |s| s.project()).flatten()?;
    (stack.item().id(&*host) == Some(ENCODER)).then_some(stack)
}

fn encoder_menu(host: &dyn Host, player: u128) -> Option<(MenuRef, i32)> {
    let menu = host.player(player)?.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(ENCODER_MENU) {
        return None;
    }
    Some((menu, menu.container_id(host)?))
}

fn session_menu(host: &dyn Host, player: u128, s: &Session) -> Option<MenuRef> {
    encoder_menu(host, player).filter(|(_, id)| s.window.is_none_or(|w| w == *id)).map(|(menu, _)| menu)
}

/// Replaces menu slots in one transaction.
fn put(host: &mut dyn ServerHost, player: u128, menu: MenuRef, writes: &[(usize, Option<ItemStack>)]) -> bool {
    update(player, |s| s.writing = true);
    let done = host
        .transaction(|host, tx| {
            for (slot, next) in writes {
                let place = ItemPlace::MenuSlot { menu, slot: *slot };
                if let Some(old) = menu.slot(&*host, *slot).flatten()
                    && place.extract(host, tx, &ItemResource::of(&old), old.count()).unwrap_or(0) != old.count()
                {
                    return Err(());
                }
                if let Some(next) = next
                    && place.insert(host, tx, &ItemResource::of(next), next.count()).unwrap_or(0) != next.count()
                {
                    return Err(());
                }
            }
            Ok(())
        })
        .is_ok();
    update(player, |s| s.writing = false);
    done
}

fn restore(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player).filter(|s| !s.restored) else { return };
    let Some(menu) = session_menu(&*host, player, &s) else { return };
    let Some(encoder) = held(host, player, s.slot) else { return };
    let [input, output] = stored_stacks(&*host, &encoder);
    if put(host, player, menu, &[(ENC_IN, input), (ENC_OUT, output)]) {
        update(player, |s| s.restored = true);
    } else {
        close(host, player, menu);
    }
}

fn close(host: &mut dyn ServerHost, player: u128, menu: MenuRef) {
    if !menu.close_container(host) {
        end(player);
    }
}

fn open(host: &mut dyn ServerHost, player: u128, hand: Hand) {
    let slot = match hand {
        Hand::Main => host.player(player).and_then(|p| p.selected_slot(&*host)).unwrap_or(0) as i32,
        Hand::Off => OFF_HAND_SLOT,
    };
    open_from_slot(host, player, slot);
}

/// The first encoder in the inventory slots, then the off hand (`AdvPatternEncoderItem.openFromInventory`).
fn first_slot(host: &mut dyn ServerHost, player: u128) -> Option<i32> {
    (0..INVENTORY_SLOTS as i32).chain([OFF_HAND_SLOT]).find(|slot| held(host, player, *slot).is_some())
}

/// The hotkey: opens the first encoder the player carries.
pub(crate) fn open_first(host: &mut dyn ServerHost, player: u128) {
    if let Some(slot) = first_slot(host, player) {
        open_from_slot(host, player, slot);
    }
}

/// Opens the encoder in player slot `slot`; nothing when it holds none.
pub(crate) fn open_from_slot(host: &mut dyn ServerHost, player: u128, slot: i32) {
    let selected = host.player(player).and_then(|p| p.selected_slot(&*host)).map(|s| s as i32);
    let hand = if slot == OFF_HAND_SLOT {
        Some(Hand::Off)
    } else if selected == Some(slot) {
        Some(Hand::Main)
    } else {
        None
    };
    if held(host, player, slot).is_none() {
        return;
    }
    let Some(index) = inventory_index(slot) else { return };
    let Some(key) = host.menu_keys().into_iter().find(|k| k.id(&*host).is_some_and(|n| n.as_str() == ENCODER_MENU)) else {
        return;
    };
    let Some(p) = host.player(player) else { return };
    let mut request = ModMenuOpen::new(key, Text::translate(TITLE_KEY, Vec::new()));
    request.opening_hand = hand;
    request.extra = (index as u32).to_le_bytes().to_vec();
    with_sessions(|s| s.insert(player, Session { slot, window: None, restored: false, writing: false }));
    match p.open_mod_menu(host, request) {
        Ok(Some(menu)) => {
            // A deferred open has no window yet: `server_tick` learns it.
            if let Some(window) = menu.container_id(&*host).filter(|w| *w >= 0) {
                update(player, |s| s.window = Some(window));
                restore(host, player);
            }
        }
        _ => end(player),
    }
}

fn server_tick(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player) else { return };
    let Some((menu, window)) = encoder_menu(&*host, player).filter(|(_, id)| s.window.is_none_or(|w| w == *id)) else {
        end(player);
        return;
    };
    update(player, |s| s.window = Some(window));
    if held(host, player, s.slot).is_none() {
        close(host, player, menu);
    } else if !s.restored {
        restore(host, player);
    }
}

/// Every change is saved onto the item at once, so closing returns nothing.
fn slots_changed(host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
    let Some(player) = event.context.player else { return };
    let Some(s) = session(player).filter(|s| s.restored) else { return };
    let changes = event.changed.iter().filter(|c| c.container == MenuContainer::Main);
    let reaction = reaction(changes.map(|c| (c.slot, c.before.is_some(), c.after.is_some())));
    let mut input = event.context.slot(MenuContainer::Main, ENC_IN);
    let mut output = event.context.slot(MenuContainer::Main, ENC_OUT);
    match reaction {
        Some(Reaction::Derive) => {
            output = input.as_ref().and_then(|i| derive(&*host, i));
            event.outputs.push(MenuSlotWrite::new(MenuContainer::Main, ENC_OUT, output.clone()));
        }
        Some(Reaction::ConsumeInput) => {
            input = None;
            event.outputs.push(MenuSlotWrite::new(MenuContainer::Main, ENC_IN, None));
        }
        None => {}
    }
    persist(host, player, s.slot, [input, output]);
}

fn set_face(host: &mut dyn ServerHost, player: u128, id: i32) {
    if !rate_ok(player) {
        return;
    }
    let Some(s) = session(player).filter(|s| s.restored) else { return };
    if held(host, player, s.slot).is_none() {
        return;
    }
    let Some(menu) = session_menu(&*host, player, &s) else { return };
    let Some(output) = menu.slot(&*host, ENC_OUT).flatten() else { return };
    let Some(faces) = with_face(rows(&output), id) else { return };
    let mut next = output.clone();
    write_dirs(&mut next, &faces);
    if next != output {
        put(host, player, menu, &[(ENC_OUT, Some(next))]);
    }
}

fn clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent<'_>) -> Flow {
    let player = event.uuid;
    let Some(s) = session(player) else { return Flow::Cancel };
    if held(host, player, s.slot).is_none() {
        if let Some(menu) = session_menu(&*host, player, &s) {
            close(host, player, menu);
        }
        return Flow::Cancel;
    }
    if !s.restored || swaps_encoder(s.slot, event.mode, event.button) {
        return Flow::Cancel;
    }
    Flow::Continue
}

fn slot_rules(event: &mut MenuSlotRulesEvent<'_>) {
    let player = event.context.player;
    match event.container {
        MenuContainer::Player => {
            let locked = player.and_then(session).and_then(|s| inventory_index(s.slot)).or_else(screen::locked_slot);
            if locked == Some(event.slot) {
                event.may_place = false;
                event.may_pickup = false;
            }
        }
        MenuContainer::Main => {
            event.max_stack = event.max_stack.min(1);
            let may_place = match event.slot {
                ENC_IN => pattern_lists(event.stack).is_some(),
                ENC_OUT => player.and_then(session).is_some_and(|s| s.writing),
                _ => false,
            };
            event.may_place &= may_place;
        }
        _ => {}
    }
}

struct Encoder;

#[mod_api::sunrise_part]
impl ItemPart for Encoder {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            open(host, event.player, event.hand);
        }
        Some(InteractionResult::Success)
    }
}

struct EncoderMenu;

#[mod_api::sunrise_part]
impl MenuPart for EncoderMenu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if enc_decode(event.id).is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        set_face(event.subject.host(), player, id);
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        clicked(host, event)
    }

    fn menu_removed(&self, _host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        if session(event.uuid).is_some_and(|s| s.window == Some(event.window)) {
            end(event.uuid);
        }
    }

    fn menu_slot_changed(&self, host: &mut dyn ServerHost, event: &mut MenuSlotChangedEvent<'_>) {
        slots_changed(host, event);
    }

    fn menu_slot_rules(&self, _host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        slot_rules(event);
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = session(event.player).is_some();
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let item = r.item_key(ENCODER);
    r.item_part(item, Encoder);
    r.menu_part(ENCODER_MENU, EncoderMenu);
    if let Err(e) = r.register_menu_screen(ENCODER_MENU, Arc::new(screen::menu_screen)) {
        panic!("advanced_ae: register_menu_screen {ENCODER_MENU}: {e}");
    }
    register_screen_scroll(ENCODER_MENU, screen::on_scroll);
    register_server_tick(server_tick);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::addons::advanced_ae::wire::enc_button;

    fn faces(n: usize) -> Faces {
        (0..n).map(|i| (AeKey::item(&format!("test:input{i}"), "", 0, 0), None)).collect()
    }

    fn stack_tag(id: &str) -> Compound {
        let mut c = Compound::new();
        c.insert(JavaString::from("id"), Tag::String(JavaString::from(id)));
        c.insert(JavaString::from("count"), Tag::Int(1));
        c
    }

    #[test]
    fn putting_or_swapping_the_input_derives_the_output() {
        assert_eq!(reaction([(ENC_IN, false, true)]), Some(Reaction::Derive));
        assert_eq!(reaction([(ENC_IN, true, true)]), Some(Reaction::Derive));
    }

    #[test]
    fn emptying_the_input_derives_nothing_into_the_output() {
        assert_eq!(reaction([(ENC_IN, true, false)]), Some(Reaction::Derive));
        assert_eq!(reaction([(ENC_IN, true, false), (ENC_OUT, true, false)]), Some(Reaction::Derive));
    }

    #[test]
    fn taking_the_output_consumes_the_input() {
        assert_eq!(reaction([(ENC_OUT, true, false)]), Some(Reaction::ConsumeInput));
    }

    #[test]
    fn restores_and_face_changes_keep_both_slots() {
        assert_eq!(reaction([(ENC_IN, false, true), (ENC_OUT, false, true)]), None);
        assert_eq!(reaction([(ENC_OUT, false, true)]), None);
        assert_eq!(reaction([(ENC_OUT, true, true)]), None);
        assert_eq!(reaction([]), None);
    }

    #[test]
    fn a_button_sets_one_rows_face_and_keeps_the_order() {
        for (col, face) in ENC_COLS.into_iter().enumerate() {
            let mut expected = faces(3);
            expected[1].1 = face;
            assert_eq!(with_face(faces(3), enc_button(1, col)), Some(expected));
        }
        let mut up = faces(2);
        up[0].1 = Some(Direction::Up);
        assert_eq!(with_face(up, enc_button(0, 0)), Some(faces(2)));
    }

    #[test]
    fn buttons_outside_the_rows_do_nothing() {
        assert_eq!(with_face(faces(3), enc_button(3, 0)), None);
        assert_eq!(with_face(Vec::new(), enc_button(0, 0)), None);
        assert_eq!(with_face(faces(3), -1), None);
        assert_eq!(with_face(faces(81), enc_button(81, 0)), None);
    }

    #[test]
    fn rows_past_nine_inputs_take_faces() {
        let set = with_face(faces(81), enc_button(80, 6)).expect("row 80");
        assert_eq!(set[80].1, Some(Direction::Down));
        assert!(set[..80].iter().all(|(_, f)| f.is_none()));
    }

    #[test]
    fn slots_survive_the_item_round_trip() {
        let mut data = Compound::new();
        data.insert(JavaString::from("other:key"), Tag::Int(7));
        for saved in [
            [Some(stack_tag(PROCESSING_PATTERN)), Some(stack_tag(ADV_PATTERN))],
            [Some(stack_tag("ae2:crafting_pattern")), None],
            [None, Some(stack_tag(ADV_PATTERN))],
        ] {
            save_into(&mut data, saved.clone());
            assert_eq!(saved_in(&CustomData.decode(&CustomData.encode(data.clone())).expect("a compound")), saved);
        }
        save_into(&mut data, [None, None]);
        assert_eq!(saved_in(&data), [None, None]);
        assert!(!data.contains_key(&JavaString::from(SLOTS_KEY)));
        assert_eq!(data.get(&JavaString::from("other:key")), Some(&Tag::Int(7)));
    }

    #[test]
    fn only_a_swap_onto_the_encoders_own_key_is_refused() {
        assert!(swaps_encoder(2, SWAP, 2));
        assert!(swaps_encoder(OFF_HAND_SLOT, SWAP, 40));
        assert!(!swaps_encoder(2, SWAP, 3));
        assert!(!swaps_encoder(2, SWAP, 40));
        assert!(!swaps_encoder(2, 0, 2));
        assert_eq!((inventory_index(0), inventory_index(35), inventory_index(36), inventory_index(-1)), (Some(0), Some(35), None, None));
    }

    #[test]
    fn the_menu_declares_the_two_wire_slots() {
        let menu: mod_api::serde_json::Value =
            mod_api::serde_json::from_str(include_str!("../../../../data/advanced_ae/sunrise/menu/adv_pattern_encoder.json")).unwrap();
        assert_eq!(menu["slots"], SLOT_NAMES.len());
        assert_eq!(menu["owned_slots"], mod_api::serde_json::json!([1, 1]));
        assert_eq!((ENC_IN, ENC_OUT), (0, 1));
    }
}
