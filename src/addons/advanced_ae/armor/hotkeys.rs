//! Quantum Armor's hotkeys (`AAEHotkeysRegistry`): the client polls its keys, the server acts at the player's next tick.

use super::menu::{self, card_on, toggle_card};
use super::screen;
use super::wire::{self, CARDS, HOTKEYS, HotkeyAction, NET_ARMOR, PIECES};
use crate::addons::advanced_ae::{self as ids, encoder};
use crate::api::AeKey;
use crate::api::menu::{PROTOCOL, open_craft_amount, open_item_cell_workbench, rate_ok, register_server_tick};
use crate::api::player::{PlayerHooks, register_player_hooks};
use crate::api::storage::stack_of_key;
use crate::api::wireless::{link_of, linked_is_craftable, linked_node};
use mod_api::*;
use std::sync::{Arc, LazyLock, Mutex};

#[cfg(test)]
#[path = "../../../mp_tests/armor_hotkeys.rs"]
mod mp_tests;

const CATEGORY: &str = "key.advanced_ae.category";
/// The mod the key mappings are registered under.
const KEY_MOD: &str = "ae2";
/// How far the client looks for a Pick-Craft target, and how far the server lets that target be.
const PICK_REACH: f32 = 6.0;
const PICK_REACH_SERVER: f64 = 8.0;
/// At most this many waiting messages per player; more are dropped.
const INBOX_PER_PLAYER: usize = 8;
const ACTIONS_PER_TICK: usize = 4;

static INBOX: LazyLock<Mutex<Vec<(u128, Vec<u8>)>>> = LazyLock::new(Default::default);

/// One action byte, then Pick-Craft's aimed block position (three little-endian `i32`) when the client found one.
pub(crate) fn encode_action(action: HotkeyAction, target: Option<[i32; 3]>) -> Vec<u8> {
    let mut bytes = vec![action as u8];
    if let Some(pos) = target {
        bytes.extend(pos.iter().flat_map(|c| c.to_le_bytes()));
    }
    bytes
}

pub(crate) fn decode_action(bytes: &[u8]) -> Option<(HotkeyAction, Option<[i32; 3]>)> {
    let (first, rest) = bytes.split_first()?;
    let action = HotkeyAction::ALL.get(usize::from(*first)).copied()?;
    let target = match rest.len() {
        0 => None,
        12 if action == HotkeyAction::PickCraft => {
            let mut pos = [0; 3];
            for (c, chunk) in pos.iter_mut().zip(rest.chunks_exact(4)) {
                *c = i32::from_le_bytes(chunk.try_into().ok()?);
            }
            Some(pos)
        }
        _ => return None,
    };
    Some((action, target))
}

pub(crate) fn forget_all() {
    menu::forget_all();
    INBOX.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn player_logout(player: u128) {
    menu::player_logout(player);
    INBOX.lock().unwrap_or_else(|e| e.into_inner()).retain(|(p, _)| *p != player);
}

pub(crate) fn client_forget() {
    screen::client_forget();
}

// ---- Client

struct Hooks;

impl PlayerHooks for Hooks {
    fn client_tick(&self, host: &mut dyn ClientHost) {
        for (action, (id, _)) in HotkeyAction::ALL.into_iter().zip(HOTKEYS) {
            let clicked = host.mod_key_mapping(KEY_MOD, id).is_ok_and(|m| m.consume_click(host).unwrap_or(false));
            if !clicked {
                continue;
            }
            let target = (action == HotkeyAction::PickCraft).then(|| host.raycast(PICK_REACH)).flatten().map(|h| [h.block_x, h.block_y, h.block_z]);
            let _ = host.send_payload_to_server(&PayloadId(NET_ARMOR.to_owned()), PayloadBytes(encode_action(action, target)));
        }
    }
}

static HOOKS: Hooks = Hooks;

// ---- Server

struct FromClient;

impl IPayloadHandler for FromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let player = player.uuid();
        if payload.0.len() > 13 || decode_action(&payload.0).is_none() {
            return Ok(());
        }
        let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
        if inbox.iter().filter(|(p, _)| *p == player).count() < INBOX_PER_PLAYER {
            inbox.push((player, payload.0));
        }
        Ok(())
    }
}

struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        screen::receive_filter(&payload.0)
    }
}

fn take_inbox(player: u128) -> Vec<Vec<u8>> {
    let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    let mut mine = Vec::new();
    inbox.retain(|(p, bytes)| {
        let ours = *p == player && mine.len() < ACTIONS_PER_TICK;
        if ours {
            mine.push(bytes.clone());
        }
        !ours
    });
    mine
}

fn card_index(id: &str) -> usize {
    CARDS.iter().position(|c| c.id == id).expect("a card of this slice")
}

fn item_name(card: usize) -> Text {
    Text::translate(&format!("item.advanced_ae.{}", CARDS[card].id.trim_start_matches("advanced_ae:")), Vec::new())
}

fn say(host: &mut dyn ServerHost, player: u128, text: Text) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, text);
    }
}

fn say_key(host: &mut dyn ServerHost, player: u128, key: &str) {
    say(host, player, Text::translate(key, Vec::new()));
}

fn say_card(host: &mut dyn ServerHost, player: u128, key: &str, card: usize) {
    say(host, player, Text::translate(key, vec![item_name(card)]));
}

const HEAD: usize = 0;
const CHEST: usize = 1;

/// A toggle key: flips the helmet's card and says so on the action bar (`IUpgradeableItem.toggleUpgrade`).
fn toggle(host: &mut dyn ServerHost, player: u128, card: usize) {
    match toggle_card(host, player, HEAD, card) {
        Some(true) => say(host, player, Text::translate("gui.advanced_ae.UpgradeSwitchedOn", vec![item_name(card)])),
        Some(false) => say(host, player, Text::translate("gui.advanced_ae.UpgradeSwitchedOff", vec![item_name(card)])),
        None => say_card(host, player, "gui.advanced_ae.UpgradeNotInstalledMessage", card),
    }
}

/// The card on the piece, installed and switched on; otherwise the player is told why not.
fn enabled_card(host: &mut dyn ServerHost, player: u128, piece: usize, card: usize) -> bool {
    match card_on(host, player, piece, card) {
        None => say_card(host, player, "gui.advanced_ae.UpgradeNotInstalledMessage", card),
        Some(c) if !c.toggle => say_card(host, player, "gui.advanced_ae.UpgradeNotEnabledMessage", card),
        Some(_) => return true,
    }
    false
}

/// `QuantumHelmet.openPortableWorkbench`.
fn workbench(host: &mut dyn ServerHost, player: u128) {
    if enabled_card(host, player, HEAD, card_index(ids::PORTABLE_WORKBENCH_CARD)) {
        open_item_cell_workbench(host, player, PIECES[HEAD].1.slot());
    }
}

/// The item of the block at `pos` if the player is within reach of it (`QuantumChestplate.targetKey`).
fn target_key(host: &mut dyn ServerHost, player: u128, pos: [i32; 3]) -> Option<AeKey> {
    let at = host.player(player)?.entity().position(&*host)?;
    let centre = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 0.5, f64::from(pos[2]) + 0.5];
    let far = (0..3).map(|i| (at[i] - centre[i]).powi(2)).sum::<f64>().sqrt() > PICK_REACH_SERVER;
    if far {
        return None;
    }
    let level = host.player(player)?.level(&*host)?;
    let id = level.block(&*host, pos)?.id(&*host)?.to_owned();
    let key = AeKey::item(&id, "", 0, 0);
    stack_of_key(&*host, &key, 1).map(|_| key)
}

/// `QuantumChestplate.attemptCraftingTarget`.
fn pick_craft(host: &mut dyn ServerHost, player: u128, target: Option<[i32; 3]>) {
    let card = card_index(ids::PICK_CRAFT_CARD);
    if !enabled_card(host, player, CHEST, card) {
        return;
    }
    let Some(key) = target.and_then(|pos| target_key(host, player, pos)) else {
        return say_key(host, player, "gui.advanced_ae.NoAvailableTarget");
    };
    let slot = PIECES[CHEST].1.slot();
    let Some(chest) = ItemPlace::PlayerSlot { player, slot }.with_stack(host, |s| s.project()).flatten() else { return };
    let creative = host.player(player).and_then(|p| p.is_creative(&*host)) == Some(true);
    if !creative && !wire::powered(&chest, card) {
        return;
    }
    let Some(link) = link_of(&chest) else { return say_key(host, player, "chat.ae2.DeviceNotLinked") };
    let Some(node) = linked_node(&*host, &link) else { return say_key(host, player, "chat.ae2.LinkedNetworkNotFound") };
    if !linked_is_craftable(&*host, node, &key) {
        return say_key(host, player, "gui.advanced_ae.ItemNotCraftable");
    }
    if open_craft_amount(host, player, slot, node, &key) && !creative {
        let cost = f64::from(CARDS[card].cost);
        menu::edit_piece(host, player, slot, |stack| wire::charge(stack, cost, false));
    }
}

fn run(host: &mut dyn ServerHost, player: u128, action: HotkeyAction, target: Option<[i32; 3]>) {
    match action {
        HotkeyAction::OpenConfig => {
            if !menu::close(host, player) {
                menu::open_config(host, player);
            }
        }
        HotkeyAction::ToggleMagnet => toggle(host, player, card_index(ids::MAGNET_CARD)),
        HotkeyAction::ToggleAutoStock => toggle(host, player, card_index(ids::AUTO_STOCK_CARD)),
        HotkeyAction::ToggleNightVision => toggle(host, player, card_index(ids::NIGHT_VISION_CARD)),
        HotkeyAction::Workbench => workbench(host, player),
        HotkeyAction::PickCraft => pick_craft(host, player, target),
        HotkeyAction::OpenEncoder => encoder::open_first(host, player),
    }
}

fn server_tick(host: &mut dyn ServerHost, player: u128) {
    for bytes in take_inbox(player) {
        if let Some((action, target)) = decode_action(&bytes)
            && rate_ok(player)
        {
            run(host, player, action, target);
        }
    }
}

/// Everything this lane registers: the menus and their screens, key mappings, payloads and both ticks.
pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    menu::register(r);
    screen::register(r);
    for (id, key) in HOTKEYS {
        r.register_key_mapping(KeyRegistration::new(id, key).label(&format!("key.advanced_ae.{id}")).category(CATEGORY).context(KeyConflictContext::InGame));
    }
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar(PROTOCOL);
    reg.play_to_server(PayloadId(NET_ARMOR.into()), Arc::new(FromClient));
    reg.play_to_client(PayloadId(menu::NET_FILTER.into()), Some(Arc::new(FromServer)));
    register_player_hooks(&HOOKS);
    register_server_tick(server_tick);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_action_round_trips_with_and_without_a_target() {
        for action in HotkeyAction::ALL {
            let bytes = encode_action(action, None);
            assert_eq!(bytes.len(), 1);
            assert_eq!(decode_action(&bytes), Some((action, None)));
        }
        let aimed = encode_action(HotkeyAction::PickCraft, Some([-3, 70, 1 << 20]));
        assert_eq!(aimed.len(), 13);
        assert_eq!(decode_action(&aimed), Some((HotkeyAction::PickCraft, Some([-3, 70, 1 << 20]))));
    }

    #[test]
    fn malformed_actions_are_refused() {
        assert_eq!(decode_action(&[]), None);
        assert_eq!(decode_action(&[7]), None);
        assert_eq!(decode_action(&[255]), None);
        assert_eq!(decode_action(&[0, 1, 2]), None);
        let mut other = encode_action(HotkeyAction::PickCraft, Some([1, 2, 3]));
        other[0] = HotkeyAction::Workbench as u8;
        assert_eq!(decode_action(&other), None, "only Pick-Craft carries a target");
    }

    #[test]
    fn the_inbox_hands_a_player_their_messages_in_order_and_keeps_the_rest() {
        {
            let mut inbox = INBOX.lock().unwrap();
            for i in 0..6u8 {
                inbox.push((1, vec![i % 6]));
            }
            inbox.push((2, vec![4]));
        }
        assert_eq!(take_inbox(1), [vec![0], vec![1], vec![2], vec![3]]);
        assert_eq!(take_inbox(1), [vec![4], vec![5]]);
        assert_eq!(take_inbox(2), [vec![4]]);
        assert!(take_inbox(2).is_empty());
    }

    #[test]
    fn logout_drops_only_that_players_queued_actions() {
        let (leaver, stayer) = (0xAAE5_2001, 0xAAE5_2002);
        INBOX.lock().unwrap().extend([(leaver, vec![1]), (stayer, vec![2]), (leaver, vec![3])]);
        ids::player_logout(leaver);
        assert!(take_inbox(leaver).is_empty());
        assert_eq!(take_inbox(stayer), [vec![2]]);
    }

    #[test]
    fn the_toggle_keys_name_cards_the_helmet_takes() {
        for id in [ids::MAGNET_CARD, ids::AUTO_STOCK_CARD, ids::NIGHT_VISION_CARD, ids::PORTABLE_WORKBENCH_CARD] {
            assert!(CARDS[card_index(id)].pieces.contains(&PIECES[HEAD].1), "{id}");
        }
        assert!(CARDS[card_index(ids::PICK_CRAFT_CARD)].pieces.contains(&PIECES[CHEST].1));
    }

    #[test]
    fn open_encoder_is_byte_six_unbound_and_carries_no_target() {
        assert_eq!(HotkeyAction::OpenEncoder as u8, 6);
        assert_eq!(HotkeyAction::ALL[6], HotkeyAction::OpenEncoder);
        assert_eq!(encode_action(HotkeyAction::OpenEncoder, None), [6]);
        assert_eq!(decode_action(&[6]), Some((HotkeyAction::OpenEncoder, None)));
        assert_eq!(decode_action(&encode_action(HotkeyAction::OpenEncoder, Some([1, 2, 3]))), None);
        assert_eq!(HOTKEYS[6], ("pattern_encoder_action", "key.keyboard.unknown"));
        let lang: mod_api::serde_json::Value = mod_api::serde_json::from_str(include_str!("../../../../assets/advanced_ae/lang/en_us.json")).unwrap();
        assert_eq!(lang["key.advanced_ae.pattern_encoder_action"], "Open Advanced Pattern Encoder");
    }

    #[test]
    fn every_hotkey_has_an_action_and_a_label_key() {
        assert_eq!(HOTKEYS.len(), HotkeyAction::ALL.len());
        for (id, key) in HOTKEYS {
            assert!(key.starts_with("key.keyboard."), "{id}");
        }
    }
}
