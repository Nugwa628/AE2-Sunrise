//! The crafter's menu and its pattern config submenu on the server (`QuantumCrafterMenu`, `QuantumCrafterConfigPatternMenu`).

use super::block;
use super::host::{self, CrafterRef, Snapshot, id_of};
use super::logic::{self, Saved};
use super::screen::{Rows, encode_rows};
use super::wire::{CRAFTER_MENU, NET_CRAFTER, NET_ROWS, PATTERN_CONFIG_MENU, PATTERN_SLOTS};
use crate::addons::advanced_ae::wire::RELATIVE;
use crate::api::Pos;
use crate::api::menu::{PROTOCOL, rate_ok, register_server_tick};
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

#[allow(unused_imports)]
pub(crate) use super::logic::{D_ENABLED, D_FLAGS, D_INVALID, D_REDSTONE, D_SIDES, D_SPEED, DATA_SLOTS};

/// `TOGGLE + i` enables pattern slot i.
pub(crate) const BTN_TOGGLE: i32 = 1;
/// `CONFIG + i` opens slot i's pattern config.
pub(crate) const BTN_CONFIG: i32 = 16;
pub(crate) const BTN_ME_EXPORT: i32 = 32;
pub(crate) const BTN_SHOW: i32 = 33;
pub(crate) const BTN_REDSTONE: i32 = 34;
pub(crate) const BTN_CLEAR_SIDES: i32 = 35;
/// `SIDE + i` toggles `RELATIVE[i]`.
pub(crate) const BTN_SIDE: i32 = 48;
/// The pattern config menu's back button.
pub(crate) const BTN_BACK: i32 = 0;

/// Where the config's back button goes.
#[derive(Clone, Copy)]
pub(crate) enum Back {
    Crafter,
    /// Reopens the terminal's menu for the player.
    Terminal(fn(&mut dyn ServerHost, u128)),
}

struct Session {
    dimension: String,
    anchor: Pos,
    crafter: CrafterRef,
    slot: usize,
    back: Back,
    window: Option<i32>,
    sent: String,
}

fn in_reach(eye: [f64; 3], pos: Pos) -> bool {
    (0..3).map(|i| (eye[i] - f64::from(pos[i]) - 0.5).powi(2)).sum::<f64>() <= 64.0
}

static SESSIONS: Mutex<Option<HashMap<u128, Session>>> = Mutex::new(None);
static INBOX: Mutex<Vec<(u128, Vec<u8>)>> = Mutex::new(Vec::new());
const INBOX_PER_PLAYER: usize = 8;
const MAX_MESSAGE: usize = 128;

fn sessions() -> MutexGuard<'static, Option<HashMap<u128, Session>>> {
    SESSIONS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn forget() {
    *sessions() = None;
    INBOX.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn player_logout(player: u128) {
    if let Some(map) = sessions().as_mut() {
        map.remove(&player);
    }
    INBOX.lock().unwrap_or_else(|e| e.into_inner()).retain(|(p, _)| *p != player);
}

// ---- The crafter menu

/// What a button does to the settings; false when it changes nothing.
fn apply_button(id: i32, saved: &mut Saved, has_pattern: &[bool], redstone_card: bool) -> bool {
    let index = |base: i32, n: usize| usize::try_from(id - base).ok().filter(|i| *i < n);
    if let Some(i) = index(BTN_TOGGLE, PATTERN_SLOTS) {
        if has_pattern.get(i) != Some(&true) {
            return false;
        }
        saved.jobs[i].enabled = !saved.jobs[i].enabled;
        return true;
    }
    if let Some(i) = index(BTN_SIDE, RELATIVE.len()) {
        saved.sides[i] = !saved.sides[i];
        return true;
    }
    match id {
        BTN_ME_EXPORT => saved.me_export = !saved.me_export,
        BTN_SHOW => saved.show = !saved.show,
        BTN_REDSTONE if redstone_card => saved.redstone = saved.redstone.next(),
        BTN_CLEAR_SIDES => saved.sides = [false; 6],
        _ => return false,
    }
    true
}

fn crafter_button(id: i32) -> bool {
    let toggle = (BTN_TOGGLE..BTN_TOGGLE + PATTERN_SLOTS as i32).contains(&id);
    let config = (BTN_CONFIG..BTN_CONFIG + PATTERN_SLOTS as i32).contains(&id);
    toggle || config || [BTN_ME_EXPORT, BTN_SHOW, BTN_REDSTONE, BTN_CLEAR_SIDES].contains(&id) || (BTN_SIDE..BTN_SIDE + RELATIVE.len() as i32).contains(&id)
}

struct Crafter;

#[mod_api::sunrise_part]
impl MenuPart for Crafter {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if crafter_button(event.id) { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        if !rate_ok(player) {
            return;
        }
        let Some((snap, handle, pos)) = event.subject.with_view(|v| (host::snapshot(&v), v.handle(), v.position())) else { return };
        let host = event.subject.host();
        if (BTN_CONFIG..BTN_CONFIG + PATTERN_SLOTS as i32).contains(&id) {
            let slot = (id - BTN_CONFIG) as usize;
            if snap.items.get(slot).is_some_and(Option::is_some) {
                open_pattern_config(host, player, &CrafterRef { pos, entity: handle }, slot, pos, Back::Crafter);
            }
            return;
        }
        let redstone_card = host::cards_of(&*host, &snap).1 > 0;
        let has: Vec<bool> = logic::PATTERNS.map(|i| snap.items[i].is_some()).collect();
        if host::edit(host, handle, |saved, _, _| apply_button(id, saved, &has, redstone_card)) {
            block::wake(host.dimension(), pos);
        }
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        if event.container != MenuContainer::Main || event.menu != CRAFTER_MENU {
            return;
        }
        let id = id_of(host, event.stack);
        if logic::PATTERNS.contains(&event.slot) {
            event.may_place &= id.as_deref() == Some(logic::PATTERN_ITEM);
            event.max_stack = event.max_stack.min(1);
        } else if logic::OUTPUTS.contains(&event.slot) {
            event.may_place = false;
        } else if logic::UPGRADES.contains(&event.slot) {
            event.may_place &= matches!(id.as_deref(), Some(logic::SPEED_CARD | logic::REDSTONE_CARD));
            event.max_stack = event.max_stack.min(1);
        }
    }
}

// ---- The pattern config

fn menu_key(host: &dyn Host, id: &str) -> Option<MenuKey> {
    host.menu_keys().into_iter().find(|k| k.id(host).is_some_and(|n| n.as_str() == id))
}

/// Opens slot `slot`'s pattern config for `player`; false when the slot holds no pattern or the menu would not open.
pub(crate) fn open_pattern_config(host: &mut dyn ServerHost, player: u128, crafter: &CrafterRef, slot: usize, anchor: Pos, back: Back) -> bool {
    let has_pattern = host::snapshot_of(&*host, crafter.entity).is_some_and(|s| s.items.get(slot).is_some_and(Option::is_some));
    let Some(key) = menu_key(&*host, PATTERN_CONFIG_MENU).filter(|_| has_pattern && slot < PATTERN_SLOTS) else { return false };
    let Some(p) = host.player(player) else { return false };
    let dimension = host.dimension().to_owned();
    let mut request = ModMenuOpen::new(key, Text::translate("gui.advanced_ae.QuantumCrafterPatternConfig", Vec::new()));
    request.replace = MenuReplace::InPlace;
    request.pos = Some(anchor);
    if !matches!(p.open_mod_menu(host, request), Ok(Some(_))) {
        return false;
    }
    sessions().get_or_insert_with(HashMap::new).insert(player, Session { dimension, anchor, crafter: *crafter, slot, back, window: None, sent: String::new() });
    true
}

/// The rows the open config screen draws (`screen::encode_rows`): each input with its keep amount, then the output and its limit.
fn rows_of(host: &dyn Host, snap: &Snapshot, slot: usize) -> Option<String> {
    let saved = Saved::from_nbt(&snap.nbt);
    let view = host::patterns_of(host, snap).into_iter().nth(slot).flatten()?;
    let job = &saved.jobs[slot];
    let inputs = view.inputs.iter().enumerate().filter_map(|(i, input)| Some((input.possible.first()?.0.clone(), job.keep.get(i).copied().unwrap_or(0)))).collect();
    let output = view.outputs.first().map(|(key, _)| key.clone());
    Some(encode_rows(&Rows { slot, limit: job.limit, output, inputs }))
}

/// A client's edit: `keep\t<slot>\t<input>\t<amount>` or `limit\t<slot>\t<amount>`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    Keep { slot: usize, input: usize, amount: i64 },
    Limit { slot: usize, amount: i64 },
}

pub(crate) fn decode_edit(bytes: &[u8]) -> Option<Edit> {
    let text = std::str::from_utf8(bytes).ok().filter(|t| t.len() <= MAX_MESSAGE)?;
    let parts: Vec<&str> = text.split('\t').collect();
    let num = |s: &str| s.parse::<i64>().ok().filter(|n| *n >= 0);
    let slot = |s: &str| s.parse::<usize>().ok().filter(|i| *i < PATTERN_SLOTS);
    match parts.as_slice() {
        ["keep", s, input, amount] => Some(Edit::Keep { slot: slot(s)?, input: input.parse().ok().filter(|i| *i < 81)?, amount: num(amount)? }),
        ["limit", s, amount] => Some(Edit::Limit { slot: slot(s)?, amount: num(amount)? }),
        _ => None,
    }
}

fn apply_edit(host: &mut dyn ServerHost, player: u128, edit: &Edit) {
    let Some((dimension, crafter, open_slot)) =
        sessions().as_ref().and_then(|m| m.get(&player)).map(|s| (s.dimension.clone(), s.crafter, s.slot))
    else {
        return;
    };
    if host.dimension() != dimension {
        return;
    }
    let slot = match edit {
        Edit::Keep { slot, .. } | Edit::Limit { slot, .. } => *slot,
    };
    if slot != open_slot {
        return;
    }
    let changed = host::edit(host, crafter.entity, |saved, snap, host| {
        let Some(view) = host::patterns_of(host, snap).into_iter().nth(slot).flatten() else { return false };
        match edit {
            Edit::Keep { input, amount, .. } if *input < view.inputs.len() => {
                let keep = &mut saved.jobs[slot].keep;
                keep.resize(keep.len().max(view.inputs.len()), 0);
                keep[*input] = *amount;
            }
            Edit::Limit { amount, .. } => saved.jobs[slot].limit = *amount,
            Edit::Keep { .. } => return false,
        }
        true
    });
    if changed {
        block::wake(host.dimension(), crafter.pos);
    }
}

/// The back button: the crafter's menu, or the terminal's.
fn go_back(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = sessions().as_mut().and_then(|m| m.remove(&player)) else { return };
    match s.back {
        Back::Terminal(open) => open(host, player),
        Back::Crafter => {
            if let Some(p) = host.player(player) {
                let _ = p.open_menu(host, s.crafter.entity);
            }
        }
    }
}

struct Config;

#[mod_api::sunrise_part]
impl MenuPart for Config {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if event.id == BTN_BACK { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        let (player, id) = (event.context.player, event.context.id);
        if id == BTN_BACK && rate_ok(player) {
            go_back(event.subject.host(), player);
        }
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = sessions().as_ref().and_then(|m| m.get(&event.player)).is_some_and(|s| in_reach(event.eye, s.anchor));
    }

    fn menu_removed(&self, _host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        if let Some(map) = sessions().as_mut()
            && map.get(&event.uuid).is_some_and(|s| s.window.is_none_or(|w| w == event.window))
        {
            map.remove(&event.uuid);
        }
    }
}

// ---- Payloads and the viewers' rows

struct FromClient;

impl IPayloadHandler for FromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let player = player.uuid();
        if decode_edit(&payload.0).is_none() {
            return Ok(());
        }
        let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
        if inbox.iter().filter(|(p, _)| *p == player).count() < INBOX_PER_PLAYER {
            inbox.push((player, payload.0));
        }
        Ok(())
    }
}

fn take_inbox(player: u128) -> Vec<Vec<u8>> {
    let mut inbox = INBOX.lock().unwrap_or_else(|e| e.into_inner());
    let (mine, rest): (Vec<_>, Vec<_>) = inbox.drain(..).partition(|(p, _)| *p == player);
    *inbox = rest;
    mine.into_iter().map(|(_, b)| b).collect()
}

/// Called for every player each tick: their edits are applied while the config is open, and rows are sent on change.
fn server_tick(host: &mut dyn ServerHost, player: u128) {
    let pending = take_inbox(player);
    let Some((dimension, crafter, slot)) =
        sessions().as_ref().and_then(|m| m.get(&player)).map(|s| (s.dimension.clone(), s.crafter, s.slot))
    else {
        return;
    };
    let menu = host.player(player).and_then(|p| p.container_menu(&*host));
    let open = host.dimension() == dimension && menu.is_some_and(|m| m.kind(&*host).flatten().as_deref() == Some(PATTERN_CONFIG_MENU));
    if !open {
        if let Some(map) = sessions().as_mut() {
            map.remove(&player);
        }
        return;
    }
    for bytes in pending {
        if let Some(edit) = decode_edit(&bytes).filter(|_| rate_ok(player)) {
            apply_edit(host, player, &edit);
        }
    }
    let window = menu.and_then(|m| m.container_id(&*host));
    let text = host::snapshot_of(&*host, crafter.entity).and_then(|snap| rows_of(&*host, &snap, slot));
    let mut all = sessions();
    let Some(s) = all.as_mut().and_then(|m| m.get_mut(&player)) else { return };
    let Some(text) = text else {
        all.as_mut().map(|m| m.remove(&player));
        return;
    };
    if s.window == window && s.sent == text {
        return;
    }
    (s.window, s.sent) = (window, text.clone());
    drop(all);
    if let Some(target) = host.player(player) {
        let _ = target.send_payload(host, &PayloadId(NET_ROWS.to_owned()), PayloadBytes(text.into_bytes()));
    }
}

/// Registers the menus' server side and the client to server payload; `crafter::register` calls it.
pub(crate) fn register(r: &mut dyn Registrar) {
    r.menu_part(CRAFTER_MENU, Crafter);
    r.menu_part(PATTERN_CONFIG_MENU, Config);
    r.payload_handlers().registrar(PROTOCOL).play_to_server(PayloadId(NET_CRAFTER.into()), Arc::new(FromClient));
    register_server_tick(server_tick);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_are_the_ids_the_screen_sends() {
        let ids: Vec<i32> = (0..PATTERN_SLOTS as i32).flat_map(|i| [BTN_TOGGLE + i, BTN_CONFIG + i]).chain([32, 33, 34, 35]).chain((0..6).map(|i| BTN_SIDE + i)).collect();
        assert!(ids.iter().all(|id| crafter_button(*id)));
        assert_eq!(ids.iter().collect::<std::collections::HashSet<_>>().len(), ids.len());
        assert!(![0, 10, 15, 25, 31, 36, 47, 54].iter().any(|id| crafter_button(*id)));
        assert_eq!((D_ENABLED, D_INVALID, D_FLAGS, D_REDSTONE, D_SIDES, D_SPEED, DATA_SLOTS), (0, 1, 2, 3, 4, 5, 6));
    }

    #[test]
    fn toggling_needs_a_pattern_and_the_redstone_button_a_card() {
        let mut saved = Saved::default();
        let has = [true, false, false, false, false, false, false, false, false];
        assert!(apply_button(BTN_TOGGLE, &mut saved, &has, false));
        assert!(saved.jobs[0].enabled);
        assert!(!apply_button(BTN_TOGGLE + 1, &mut saved, &has, false) && !saved.jobs[1].enabled);
        assert!(!apply_button(BTN_REDSTONE, &mut saved, &has, false));
        assert!(apply_button(BTN_REDSTONE, &mut saved, &has, true));
        assert_eq!(saved.redstone, logic::Redstone::Low);
    }

    #[test]
    fn settings_buttons_flip_their_setting() {
        let mut saved = Saved::default();
        assert!(apply_button(BTN_ME_EXPORT, &mut saved, &[], false) && !saved.me_export);
        assert!(apply_button(BTN_SHOW, &mut saved, &[], false) && !saved.show);
        assert!(apply_button(BTN_SIDE + 4, &mut saved, &[], false) && saved.sides[4]);
        assert!(apply_button(BTN_CLEAR_SIDES, &mut saved, &[], false) && !saved.sides.iter().any(|s| *s));
        assert!(!apply_button(99, &mut saved, &[], false));
    }

    #[test]
    fn edits_decode_and_refuse_nonsense() {
        assert_eq!(decode_edit(b"keep\t2\t1\t32"), Some(Edit::Keep { slot: 2, input: 1, amount: 32 }));
        assert_eq!(decode_edit(b"limit\t8\t100"), Some(Edit::Limit { slot: 8, amount: 100 }));
        for bad in [&b"limit\t9\t1"[..], b"limit\t0\t-1", b"keep\t0\t0", b"nope", b"\xff", b"limit\t0\tx"] {
            assert_eq!(decode_edit(bad), None);
        }
    }
}
