//! The Quantum Crafter Terminal's server side: part registration, per-player sessions, the sync wire and slot actions.

use super::wire::{PATTERN_SLOTS, ShowMode, TERMINAL, TERMINAL_MENU};
use crate::api::AeKey;
use crate::api::Pos;
use crate::api::device::{device_status, node_block, same_grid};
use crate::api::hosts::{HostKind, HostSpec, register_host, register_part_use};
use crate::api::menu::{PROTOCOL, rate_ok, register_server_tick};
use crate::api::storage::{key_from_string, key_to_string};
use mod_api::*;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};

/// The only item a crafter pattern slot takes.
pub(crate) const CRAFTING_PATTERN: &str = "ae2:crafting_pattern";
/// The most crafters one view lists (AE2's access terminal: 1023).
pub(crate) const MAX_CRAFTERS: usize = 1023;
/// The longest crafter name sent (chars).
pub(crate) const MAX_NAME_CHARS: usize = 64;
pub(crate) const MAX_CHUNKS: usize = 64;
pub(crate) const MAX_CHUNK_BYTES: usize = 28_000;
pub(crate) const MAX_PAYLOAD_BYTES: usize = 32_768;
const MAX_BODY_BYTES: usize = MAX_CHUNK_BYTES - "#qct 4294967295 63 64 F 2\n".len();
/// Room a delta record needs beyond the crafter's full block.
const DELTA_SLACK: usize = 64;
const REFRESH_TICKS: u32 = 5;
/// The most bytes a client command may have.
const MAX_COMMAND_BYTES: usize = 64;
/// A pattern slot mask: one bit a slot.
const MASK_ALL: u16 = (1 << PATTERN_SLOTS) - 1;

// ---- What the crafter lane provides

/// One pattern slot of a crafter as the terminal lists it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Slot {
    pub pattern: Option<AeKey>,
    pub enabled: bool,
    pub invalid: bool,
}

/// A crafter block as the terminal reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CrafterState {
    /// The anvil name; None: the client shows the block's own name.
    pub name: Option<String>,
    /// The crafter's "show on terminal" setting.
    pub shown: bool,
    /// Exactly `PATTERN_SLOTS` slots.
    pub slots: Vec<Slot>,
}

/// The Quantum Crafter blocks the terminal lists and edits; `crafter::host` implements it.
pub(crate) trait CrafterSource: Sync {
    /// Every quantum crafter block in the host's dimension, on any grid.
    fn crafters(&self, host: &dyn Host) -> Vec<Pos>;
    /// The crafter at `pos`; None when no crafter is there.
    fn state(&self, host: &dyn Host, pos: Pos) -> Option<CrafterState>;
    /// The pattern in slot `slot` of the crafter at `pos`.
    fn pattern(&self, host: &mut dyn ServerHost, pos: Pos, slot: usize) -> Option<ItemStack>;
    /// Replaces the pattern in the slot (None empties it); false: the crafter refused.
    fn set_pattern(&self, host: &mut dyn ServerHost, pos: Pos, slot: usize, stack: Option<ItemStack>) -> bool;
    /// Flips the slot's enabled flag; false: refused.
    fn toggle(&self, host: &mut dyn ServerHost, pos: Pos, slot: usize) -> bool;
    /// Opens the pattern configuration of the slot for the player anchored at `anchor`; false: refused.
    fn open_config(&self, host: &mut dyn ServerHost, player: u128, pos: Pos, slot: usize, anchor: Pos) -> bool;
}

static SOURCE: OnceLock<&'static dyn CrafterSource> = OnceLock::new();

fn source() -> Option<&'static dyn CrafterSource> {
    SOURCE.get().copied()
}

// ---- Pure rules

/// The click a screen sends for a pattern slot (the access terminal's `InventoryAction`s).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Click {
    PickupOrSetDown = 0,
    SplitOrPlaceSingle = 1,
    ShiftClick = 2,
    MoveRegion = 3,
    CreativeDuplicate = 4,
}

impl Click {
    fn from_code(code: u8) -> Option<Self> {
        [Self::PickupOrSetDown, Self::SplitOrPlaceSingle, Self::ShiftClick, Self::MoveRegion, Self::CreativeDuplicate]
            .into_iter()
            .find(|c| *c as u8 == code)
    }
}

pub(crate) fn show_mode_from(code: u8) -> Option<ShowMode> {
    [ShowMode::Visible, ShowMode::NotFull, ShowMode::All].into_iter().find(|m| *m as u8 == code)
}

/// QuantumCrafterTerminalPart's `show_quantum_crafters`: whether a crafter is listed.
pub(crate) fn shown(mode: ShowMode, visible: bool, full: bool, pinned: bool) -> bool {
    match mode {
        ShowMode::Visible => visible,
        ShowMode::NotFull => visible && (pinned || !full),
        ShowMode::All => true,
    }
}

/// The crafter's sort key, `z << 24 ^ x << 8 ^ y`.
pub(crate) fn sort_value(p: Pos) -> i64 {
    (i64::from(p[2]) << 24) ^ (i64::from(p[0]) << 8) ^ i64::from(p[1])
}

pub(crate) fn sanitize_name(raw: &str) -> Option<String> {
    let spaced: String = raw.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let name: String = spaced.trim().chars().take(MAX_NAME_CHARS).collect();
    let name = name.trim_end();
    (!name.is_empty()).then(|| name.to_owned())
}

/// What a slot click does: the slot's new content and the cursor's (stack, count), or None for no change.
/// Only a crafting pattern goes in, one to a slot; the duplicate needs creative mode and an empty cursor.
pub(crate) fn slot_action<T: Clone>(
    click: Click,
    slot: Option<T>,
    carried: Option<(T, u32)>,
    carried_is_pattern: bool,
    creative: bool,
) -> Option<(Option<T>, Option<(T, u32)>)> {
    use Click::{CreativeDuplicate, PickupOrSetDown, SplitOrPlaceSingle};
    match (click, slot, carried) {
        (PickupOrSetDown, None, Some((c, n))) if carried_is_pattern => Some((Some(c.clone()), (n > 1).then(|| (c, n - 1)))),
        (PickupOrSetDown, Some(s), Some((c, 1))) if carried_is_pattern => Some((Some(c), Some((s, 1)))),
        (PickupOrSetDown | SplitOrPlaceSingle, Some(s), None) => Some((None, Some((s, 1)))),
        (SplitOrPlaceSingle, None, Some((c, n))) if carried_is_pattern => Some((Some(c.clone()), (n > 1).then(|| (c, n - 1)))),
        (CreativeDuplicate, Some(s), None) if creative => Some((Some(s.clone()), Some((s, 1)))),
        _ => None,
    }
}

/// One crafter in a view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Listed {
    pub pos: Pos,
    pub sort: i64,
    pub name: Option<String>,
    pub slots: Vec<Slot>,
}

fn full_block_len(listed: &Listed) -> usize {
    full_record(0, listed).len()
}

/// The crafters a view lists: the mode's, in sort order. `pinned` is the NOT_FULL crafters shown once, kept while the menu is open.
pub(crate) fn select(mode: ShowMode, found: Vec<(Pos, CrafterState)>, pinned: &mut HashSet<Pos>) -> Vec<Listed> {
    if mode != ShowMode::NotFull {
        pinned.clear();
    }
    let mut out: Vec<Listed> = found
        .into_iter()
        .filter(|(_, state)| state.slots.len() == PATTERN_SLOTS)
        .filter(|(pos, state)| shown(mode, state.shown, state.slots.iter().all(|s| s.pattern.is_some()), pinned.contains(pos)))
        .map(|(pos, state)| Listed {
            pos,
            sort: sort_value(pos),
            name: state.name.as_deref().and_then(sanitize_name),
            slots: state.slots,
        })
        // A crafter larger than a chunk cannot be sent, so it is not listed.
        .filter(|listed| full_block_len(listed) + DELTA_SLACK <= MAX_BODY_BYTES)
        .collect();
    out.sort_by_key(|l| (l.sort, l.pos));
    out.truncate(MAX_CRAFTERS);
    if mode == ShowMode::NotFull {
        pinned.extend(out.iter().map(|l| l.pos));
    }
    out
}

// ---- The sync wire (server to client)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Every listed crafter.
    Full,
    /// The changed slots of the crafters the client already has.
    Delta,
    /// No online grid.
    Offline,
}

impl Kind {
    fn letter(self) -> char {
        match self {
            Self::Full => 'F',
            Self::Delta => 'D',
            Self::Offline => 'O',
        }
    }

    fn from_letter(letter: &str) -> Option<Self> {
        match letter {
            "F" => Some(Self::Full),
            "D" => Some(Self::Delta),
            "O" => Some(Self::Offline),
            _ => None,
        }
    }
}

fn mask(slots: &[Slot], flag: impl Fn(&Slot) -> bool) -> u16 {
    slots.iter().enumerate().filter(|(_, s)| flag(s)).fold(0, |m, (i, _)| m | 1 << i)
}

fn encode_key(key: &Option<AeKey>) -> String {
    key.as_ref().map_or_else(|| "-".to_owned(), key_to_string)
}

fn decode_key(text: &str) -> Option<Option<AeKey>> {
    if text == "-" { Some(None) } else { key_from_string(text).map(Some) }
}

/// A crafter's block in a full update: `#c <id> <sort> <enabled> <invalid> <name>` and a line a slot.
fn full_record(id: u32, listed: &Listed) -> String {
    let name = listed.name.as_deref().unwrap_or("");
    let mut out =
        format!("#c {id} {} {} {} {name}\n", listed.sort, mask(&listed.slots, |s| s.enabled), mask(&listed.slots, |s| s.invalid));
    for slot in &listed.slots {
        out.push_str(&encode_key(&slot.pattern));
        out.push('\n');
    }
    out
}

/// What changed on one crafter the client already has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    pub id: u32,
    pub enabled: u16,
    pub invalid: u16,
    pub patterns: Vec<(usize, Option<AeKey>)>,
}

/// A crafter's block in a delta update: `#u <id> <enabled> <invalid> <n>` and `<slot> <key>` lines.
fn delta_record(change: &Change) -> String {
    let mut out = format!("#u {} {} {} {}\n", change.id, change.enabled, change.invalid, change.patterns.len());
    for (slot, key) in &change.patterns {
        out.push_str(&format!("{slot} {}\n", encode_key(key)));
    }
    out
}

/// Packs whole records into chunk bodies; how many records fit under `MAX_CHUNKS` chunks of `MAX_BODY_BYTES`.
fn pack(records: &[String]) -> (Vec<String>, usize) {
    let mut bodies = vec![String::new()];
    let mut fit = 0;
    for record in records {
        if bodies.last().is_some_and(|body| !body.is_empty() && body.len() + record.len() > MAX_BODY_BYTES) {
            if bodies.len() == MAX_CHUNKS {
                break;
            }
            bodies.push(String::new());
        }
        if let Some(body) = bodies.last_mut() {
            body.push_str(record);
        }
        fit += 1;
    }
    (bodies, fit)
}

/// A chunk's header: its update's sequence number, its place among the chunks, the update's kind and the show mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Header {
    pub seq: u32,
    pub index: usize,
    pub count: usize,
    pub kind: Kind,
    pub mode: ShowMode,
}

pub(crate) fn encode_chunk(header: Header, body: &str) -> String {
    let Header { seq, index, count, kind, mode } = header;
    format!("#qct {seq} {index} {count} {} {}\n{body}", kind.letter(), mode as u8)
}

pub(crate) fn decode_header(line: &str) -> Option<Header> {
    let mut parts = line.strip_prefix("#qct ")?.split(' ');
    let seq = parts.next()?.parse().ok()?;
    let index = parts.next()?.parse().ok()?;
    let count = parts.next()?.parse().ok()?;
    let kind = Kind::from_letter(parts.next()?)?;
    let mode = show_mode_from(parts.next()?.parse().ok()?)?;
    (parts.next().is_none() && (1..=MAX_CHUNKS).contains(&count) && index < count).then_some(Header { seq, index, count, kind, mode })
}

/// One crafter as the client holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClientCrafter {
    pub id: u32,
    pub sort: i64,
    pub name: Option<String>,
    pub slots: Vec<Slot>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Update {
    Offline,
    Full(Vec<ClientCrafter>),
    Delta(Vec<Change>),
}

fn slots_of(patterns: Vec<Option<AeKey>>, enabled: u16, invalid: u16) -> Vec<Slot> {
    patterns
        .into_iter()
        .enumerate()
        .map(|(i, pattern)| Slot { pattern, enabled: enabled & 1 << i != 0, invalid: invalid & 1 << i != 0 })
        .collect()
}

fn decode_mask(text: &str) -> Option<u16> {
    text.parse().ok().filter(|m| *m <= MASK_ALL)
}

fn decode_full(bodies: &[String]) -> Option<Vec<ClientCrafter>> {
    let mut crafters: Vec<ClientCrafter> = Vec::new();
    for body in bodies {
        let mut lines = body.lines();
        while let Some(head) = lines.next() {
            let mut parts = head.strip_prefix("#c ")?.splitn(5, ' ');
            let id = parts.next()?.parse().ok()?;
            let sort = parts.next()?.parse().ok()?;
            let enabled = decode_mask(parts.next()?)?;
            let invalid = decode_mask(parts.next()?)?;
            let name = parts.next()?;
            let patterns = (0..PATTERN_SLOTS).map(|_| lines.next().and_then(decode_key)).collect::<Option<Vec<_>>>()?;
            if crafters.len() >= MAX_CRAFTERS || crafters.iter().any(|c| c.id == id) {
                return None;
            }
            crafters.push(ClientCrafter { id, sort, name: (!name.is_empty()).then(|| name.to_owned()), slots: slots_of(patterns, enabled, invalid) });
        }
    }
    Some(crafters)
}

fn decode_delta(bodies: &[String]) -> Option<Vec<Change>> {
    let mut changes = Vec::new();
    for body in bodies {
        let mut lines = body.lines();
        while let Some(head) = lines.next() {
            let mut parts = head.strip_prefix("#u ")?.split(' ');
            let id = parts.next()?.parse().ok()?;
            let enabled = decode_mask(parts.next()?)?;
            let invalid = decode_mask(parts.next()?)?;
            let count: usize = parts.next()?.parse().ok().filter(|n| *n <= PATTERN_SLOTS)?;
            if parts.next().is_some() {
                return None;
            }
            let mut patterns = Vec::with_capacity(count);
            for _ in 0..count {
                let (slot, key) = lines.next()?.split_once(' ')?;
                let slot: usize = slot.parse().ok().filter(|s| *s < PATTERN_SLOTS)?;
                patterns.push((slot, decode_key(key)?));
            }
            changes.push(Change { id, enabled, invalid, patterns });
        }
    }
    Some(changes)
}

/// The update the chunk bodies of one sequence number make.
pub(crate) fn decode_update(kind: Kind, bodies: &[String]) -> Option<Update> {
    match kind {
        Kind::Offline => bodies.iter().all(String::is_empty).then_some(Update::Offline),
        Kind::Full => decode_full(bodies).map(Update::Full),
        Kind::Delta => decode_delta(bodies).map(Update::Delta),
    }
}

/// Applies a delta to the crafters a client holds; false when it names one the client does not have.
pub(crate) fn apply_delta(crafters: &mut [ClientCrafter], changes: &[Change]) -> bool {
    if changes.iter().any(|c| !crafters.iter().any(|k| k.id == c.id)) {
        return false;
    }
    for change in changes {
        if let Some(crafter) = crafters.iter_mut().find(|k| k.id == change.id) {
            for (i, slot) in crafter.slots.iter_mut().enumerate() {
                slot.enabled = change.enabled & 1 << i != 0;
                slot.invalid = change.invalid & 1 << i != 0;
            }
            for (slot, pattern) in &change.patterns {
                crafter.slots[*slot].pattern = pattern.clone();
            }
        }
    }
    true
}

// ---- What a client holds, as the server tracks it

struct Sent {
    id: u32,
    listed: Listed,
}

#[derive(Default)]
struct Mirror {
    sent: Vec<Sent>,
    next_id: u32,
    offline: bool,
    /// The show mode the client was last told.
    mode: Option<ShowMode>,
}

impl Mirror {
    fn pos_of(&self, id: u32) -> Option<Pos> {
        self.sent.iter().find(|s| s.id == id).map(|s| s.listed.pos)
    }

    fn same_set(&self, list: &[Listed], mode: ShowMode) -> bool {
        !self.offline
            && self.mode == Some(mode)
            && list.len() == self.sent.len()
            && list.iter().zip(&self.sent).all(|(l, s)| l.pos == s.listed.pos && l.sort == s.listed.sort && l.name == s.listed.name)
    }

    fn changes(&self, list: &[Listed]) -> Vec<Change> {
        list.iter()
            .zip(&self.sent)
            .filter(|(now, was)| now.slots != was.listed.slots)
            .map(|(now, was)| Change {
                id: was.id,
                enabled: mask(&now.slots, |s| s.enabled),
                invalid: mask(&now.slots, |s| s.invalid),
                patterns: now
                    .slots
                    .iter()
                    .zip(&was.listed.slots)
                    .enumerate()
                    .filter(|(_, (a, b))| a.pattern != b.pattern)
                    .map(|(i, (a, _))| (i, a.pattern.clone()))
                    .collect(),
            })
            .collect()
    }

    /// The update that brings the client to `list` (None: the offline terminal); None when it already is there.
    fn plan(&mut self, list: Option<&[Listed]>, mode: ShowMode, force_full: bool) -> Option<(Kind, Vec<String>)> {
        let Some(list) = list else {
            if self.offline && self.mode == Some(mode) {
                return None;
            }
            self.sent.clear();
            self.offline = true;
            self.mode = Some(mode);
            return Some((Kind::Offline, vec![String::new()]));
        };
        if !force_full && self.same_set(list, mode) {
            let changes = self.changes(list);
            if changes.is_empty() {
                return None;
            }
            let records: Vec<String> = changes.iter().map(delta_record).collect();
            let (bodies, fit) = pack(&records);
            if fit == records.len() {
                for (now, was) in list.iter().zip(self.sent.iter_mut()) {
                    was.listed = now.clone();
                }
                return Some((Kind::Delta, bodies));
            }
        }
        let old: HashMap<Pos, u32> = self.sent.iter().map(|s| (s.listed.pos, s.id)).collect();
        let mut next_id = self.next_id;
        let with_ids: Vec<(u32, &Listed)> = list
            .iter()
            .map(|listed| {
                let id = old.get(&listed.pos).copied().unwrap_or_else(|| {
                    next_id = next_id.wrapping_add(1);
                    next_id
                });
                (id, listed)
            })
            .collect();
        let records: Vec<String> = with_ids.iter().map(|(id, listed)| full_record(*id, listed)).collect();
        let (bodies, fit) = pack(&records);
        self.next_id = next_id;
        self.offline = false;
        self.mode = Some(mode);
        self.sent = with_ids.into_iter().take(fit).map(|(id, listed)| Sent { id, listed: listed.clone() }).collect();
        Some((Kind::Full, bodies))
    }
}

// ---- Sessions

struct TermSession {
    dimension: String,
    node: Pos,
    anchor: Pos,
    window: Option<i32>,
    /// The terminal window this open replaces: its removal is not this session's.
    prev_window: Option<i32>,
    mirror: Mirror,
    pinned: HashSet<Pos>,
    seq: u32,
    need_full: bool,
    dirty: bool,
    ticks: u32,
}

impl TermSession {
    fn new(dimension: String, node: Pos, anchor: Pos, prev_window: Option<i32>) -> Self {
        Self {
            dimension,
            node,
            anchor,
            window: None,
            prev_window,
            mirror: Mirror::default(),
            pinned: HashSet::new(),
            seq: 0,
            need_full: true,
            dirty: true,
            ticks: 0,
        }
    }

    /// Whether a use of `node` repeats an open the game has not given a window yet.
    fn repeats(&self, dimension: &str, node: Pos) -> bool {
        self.window.is_none() && self.dimension == dimension && self.node == node
    }

    /// Counts a tick; true when the view is due to be rebuilt.
    fn tick(&mut self) -> bool {
        self.ticks = self.ticks.wrapping_add(1);
        self.dirty || self.ticks % REFRESH_TICKS == 0
    }

    /// The next update to send for `list`, with its sequence number.
    fn next_update(&mut self, list: Option<&[Listed]>, mode: ShowMode) -> Option<(u32, Kind, Vec<String>)> {
        self.dirty = false;
        let (kind, bodies) = self.mirror.plan(list, mode, std::mem::take(&mut self.need_full))?;
        self.seq = self.seq.wrapping_add(1);
        Some((self.seq, kind, bodies))
    }
}

static TERM_SESSIONS: Mutex<Option<HashMap<u128, TermSession>>> = Mutex::new(None);
static MODES: Mutex<Option<HashMap<(String, Pos), ShowMode>>> = Mutex::new(None);
/// Where a player's open pattern config goes back to: the terminal's dimension, node and anchor.
static RETURNS: Mutex<Option<HashMap<u128, (String, Pos, Pos)>>> = Mutex::new(None);

fn with_returns<R>(f: impl FnOnce(&mut HashMap<u128, (String, Pos, Pos)>) -> R) -> R {
    let mut g = RETURNS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<u128, TermSession>) -> R) -> R {
    let mut g = TERM_SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn with_modes<R>(f: impl FnOnce(&mut HashMap<(String, Pos), ShowMode>) -> R) -> R {
    let mut g = MODES.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn mode_at(dimension: &str, node: Pos) -> ShowMode {
    with_modes(|m| m.get(&(dimension.to_owned(), node)).copied().unwrap_or(ShowMode::Visible))
}

pub(crate) fn forget_all() {
    *TERM_SESSIONS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *MODES.lock().unwrap_or_else(|e| e.into_inner()) = None;
    *RETURNS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(crate) fn player_logout(player: u128) {
    with_sessions(|s| s.remove(&player));
    with_returns(|r| r.remove(&player));
}

/// The pattern config's back button: opens the terminal the player left for it; false when it is gone or out of reach.
pub(crate) fn reopen(host: &mut dyn ServerHost, player: u128) -> bool {
    let Some((dimension, node, anchor)) = with_returns(|r| r.remove(&player)) else { return false };
    let reachable = host.player(player).and_then(|p| p.entity().eye_position(&*host)).is_some_and(|eye| in_reach(eye, anchor));
    host.dimension() == dimension && reachable && is_terminal_at(&*host, node) && open(host, player, node, anchor)
}

fn removes_session(window: Option<i32>, prev_window: Option<i32>, closed: i32) -> bool {
    match window {
        Some(window) => window == closed,
        None => prev_window.is_none(),
    }
}

fn close_window(player: u128, window: i32) {
    with_sessions(|s| {
        if s.get(&player).is_some_and(|sess| removes_session(sess.window, sess.prev_window, window)) {
            s.remove(&player);
        }
    });
}

fn in_reach(eye: [f64; 3], pos: Pos) -> bool {
    (0..3).map(|i| (eye[i] - f64::from(pos[i]) - 0.5).powi(2)).sum::<f64>() <= 64.0
}

fn accepts_payload(player: u128, data: &[u8]) -> bool {
    data.len() <= MAX_COMMAND_BYTES && rate_ok(player)
}

// ---- Commands (client to server)

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Click { id: u32, slot: usize, click: Click },
    Toggle { id: u32, slot: usize },
    Config { id: u32, slot: usize },
    Mode(ShowMode),
    /// The client missed an update and wants the full view.
    Resync,
}

pub(crate) fn encode_command(command: Command) -> String {
    match command {
        Command::Click { id, slot, click } => format!("click {id} {slot} {}", click as u8),
        Command::Toggle { id, slot } => format!("toggle {id} {slot}"),
        Command::Config { id, slot } => format!("config {id} {slot}"),
        Command::Mode(mode) => format!("mode {}", mode as u8),
        Command::Resync => "resync".to_owned(),
    }
}

pub(crate) fn decode_command(text: &str) -> Option<Command> {
    let mut parts = text.split_whitespace();
    let verb = parts.next()?;
    let command = match verb {
        "resync" => Command::Resync,
        "mode" => Command::Mode(show_mode_from(parts.next()?.parse().ok()?)?),
        "click" | "toggle" | "config" => {
            let id = parts.next()?.parse().ok()?;
            let slot: usize = parts.next()?.parse().ok().filter(|s| *s < PATTERN_SLOTS)?;
            match verb {
                "click" => Command::Click { id, slot, click: Click::from_code(parts.next()?.parse().ok()?)? },
                "toggle" => Command::Toggle { id, slot },
                _ => Command::Config { id, slot },
            }
        }
        _ => return None,
    };
    parts.next().is_none().then_some(command)
}

// ---- The server

/// Registers the part, its use and the menu's server side, with the crafters it lists; a conflict is a programming error.
pub(crate) fn register(r: &mut dyn Registrar, cx: &RegistrationContext, crafters: &'static dyn CrafterSource) {
    let _ = SOURCE.set(crafters);
    register_host(r, HostSpec::new(TERMINAL, HostKind::TerminalPart)).expect("register quantum crafter terminal part");
    register_part_use(TERMINAL, on_use).expect("register quantum crafter terminal use");
    r.menu_part(TERMINAL_MENU, TerminalMenu);
    register_server_tick(server_tick);
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar(PROTOCOL);
    reg.play_bidirectional(PayloadId(TERMINAL_MENU.into()), Arc::new(FromClient), Some(Arc::new(super::terminal_screen::FromServer)));
    super::terminal_screen::register(r, cx);
}

fn on_use(host: &mut dyn ServerHost, player: u128, node: Pos, anchor: Pos) -> bool {
    open(host, player, node, anchor)
}

fn is_terminal_at(host: &dyn Host, node: Pos) -> bool {
    node_block(host, node).as_deref() == Some(TERMINAL)
}

fn terminal_active(host: &dyn Host, node: Pos) -> bool {
    device_status(host, node).is_some_and(|s| s.active)
}

/// A crafter the terminal at `node` may list and edit: on its grid and online.
fn listable(host: &dyn Host, node: Pos, target: Pos) -> bool {
    same_grid(host, node, target) && device_status(host, target).is_some_and(|s| s.active)
}

fn list(host: &dyn Host, source: &dyn CrafterSource, node: Pos, mode: ShowMode, pinned: &mut HashSet<Pos>) -> Option<Vec<Listed>> {
    if !terminal_active(host, node) {
        return None;
    }
    let found = source
        .crafters(host)
        .into_iter()
        .filter(|&pos| listable(host, node, pos))
        .filter_map(|pos| Some((pos, source.state(host, pos)?)))
        .collect();
    Some(select(mode, found, pinned))
}

fn send_view(host: &mut dyn ServerHost, player: u128) {
    let Some(source) = source() else { return };
    let Some((dimension, node, mut pinned)) = with_sessions(|s| s.get(&player).map(|x| (x.dimension.clone(), x.node, x.pinned.clone()))) else {
        return;
    };
    let mode = mode_at(&dimension, node);
    let listed = list(&*host, source, node, mode, &mut pinned);
    let Some((seq, kind, bodies)) = with_sessions(|s| {
        let sess = s.get_mut(&player)?;
        sess.pinned = pinned;
        sess.next_update(listed.as_deref(), mode)
    }) else {
        return;
    };
    let Some(target) = host.player(player) else { return };
    let id = PayloadId(TERMINAL_MENU.to_owned());
    for (i, body) in bodies.iter().enumerate() {
        let chunk = encode_chunk(Header { seq, index: i, count: bodies.len(), kind, mode }, body);
        let _ = target.send_payload(host, &id, PayloadBytes(chunk.into_bytes()));
    }
}

/// The player's open terminal menu and its window.
fn terminal_menu(host: &dyn Host, player: u128) -> Option<(MenuRef, i32)> {
    let menu = host.player(player)?.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(TERMINAL_MENU) {
        return None;
    }
    Some((menu, menu.container_id(host)?))
}

pub(crate) fn open(host: &mut dyn ServerHost, player: u128, node: Pos, anchor: Pos) -> bool {
    if source().is_none() {
        return false;
    }
    let dimension = host.dimension().to_owned();
    if with_sessions(|s| s.get(&player).is_some_and(|sess| sess.repeats(&dimension, node))) {
        return true;
    }
    let Some(key) = host.menu_keys().into_iter().find(|k| k.id(&*host).is_some_and(|n| n.as_str() == TERMINAL_MENU)) else {
        return false;
    };
    let Some(p) = host.player(player) else { return false };
    let request = ModMenuOpen::new(key, Text::translate("gui.advanced_ae.QuantumCrafterTerminalShort", Vec::new()));
    let replaced = with_sessions(|s| {
        let prev_window = s.get(&player).and_then(|sess| sess.window.or(sess.prev_window));
        s.insert(player, TermSession::new(dimension, node, anchor, prev_window))
    });
    match p.open_mod_menu(host, request) {
        Ok(Some(menu)) => {
            // A deferred open has no window yet: `server_tick` learns it.
            let window = menu.container_id(&*host).filter(|w| *w >= 0);
            with_sessions(|s| {
                if let Some(sess) = s.get_mut(&player) {
                    sess.window = window;
                }
            });
            send_view(host, player);
            true
        }
        _ => {
            // A refused open leaves the old menu, and so its session, in place.
            with_sessions(|s| match replaced {
                Some(old) => s.insert(player, old),
                None => s.remove(&player),
            });
            false
        }
    }
}

fn server_tick(host: &mut dyn ServerHost, player: u128) {
    let Some((dimension, node, window, prev_window)) =
        with_sessions(|s| s.get(&player).map(|sess| (sess.dimension.clone(), sess.node, sess.window, sess.prev_window)))
    else {
        return;
    };
    let menu = terminal_menu(&*host, player);
    let window = match window {
        Some(window) => window,
        None => {
            let Some((_, opened)) = menu.filter(|(_, id)| Some(*id) != prev_window) else {
                with_sessions(|s| s.remove(&player));
                return;
            };
            with_sessions(|s| {
                if let Some(sess) = s.get_mut(&player) {
                    sess.window = Some(opened);
                    sess.dirty = true;
                }
            });
            opened
        }
    };
    if host.dimension() != dimension || !is_terminal_at(&*host, node) {
        let closed = menu.filter(|(_, id)| *id == window).is_some_and(|(m, _)| m.close_container(host));
        if !closed {
            with_sessions(|s| s.remove(&player));
        }
        return;
    }
    if with_sessions(|s| s.get_mut(&player).is_some_and(TermSession::tick)) {
        send_view(host, player);
    }
}

fn mark_dirty(player: u128) {
    with_sessions(|s| {
        if let Some(sess) = s.get_mut(&player) {
            sess.dirty = true;
        }
    });
}

fn handle_command(host: &mut dyn ServerHost, player: u128, data: &[u8]) {
    if !accepts_payload(player, data) {
        return;
    }
    let Some(command) = std::str::from_utf8(data).ok().and_then(decode_command) else { return };
    let Some(source) = source() else { return };
    let Some((dimension, node, window, sent)) = with_sessions(|s| {
        let sess = s.get(&player)?;
        Some((sess.dimension.clone(), sess.node, sess.window?, sess.mirror.sent.iter().map(|x| (x.id, x.listed.pos)).collect::<Vec<_>>()))
    }) else {
        return;
    };
    let Some((menu, open)) = terminal_menu(&*host, player) else { return };
    if open != window || host.dimension() != dimension || !is_terminal_at(&*host, node) || !terminal_active(&*host, node) {
        return;
    }
    let target = |id: u32| sent.iter().find(|(i, _)| *i == id).map(|(_, pos)| *pos).filter(|&pos| listable(&*host, node, pos));
    match command {
        Command::Resync => with_sessions(|s| {
            if let Some(sess) = s.get_mut(&player) {
                sess.need_full = true;
                sess.dirty = true;
            }
        }),
        Command::Mode(mode) => {
            with_modes(|m| m.insert((dimension, node), mode));
            mark_dirty(player);
        }
        Command::Toggle { id, slot } => {
            if let Some(pos) = target(id) {
                source.toggle(host, pos, slot);
                mark_dirty(player);
            }
        }
        Command::Config { id, slot } => {
            if let Some(pos) = target(id) {
                let anchor = with_sessions(|s| s.get(&player).map(|sess| sess.anchor)).unwrap_or(pos);
                with_returns(|r| r.insert(player, (dimension, node, anchor)));
                if !source.open_config(host, player, pos, slot, anchor) {
                    with_returns(|r| r.remove(&player));
                }
            }
        }
        Command::Click { id, slot, click } => {
            if let Some(pos) = target(id) {
                apply_click(host, source, player, menu, pos, slot, click);
                mark_dirty(player);
            }
        }
    }
}

// ---- Slot actions

fn is_pattern(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == Some(CRAFTING_PATTERN)
}

fn counted(stack: &ItemStack, count: u32) -> Option<ItemStack> {
    let mut copy = stack.clone();
    copy.set_count(count).ok()?;
    Some(copy)
}

fn cursor_stack(host: &mut dyn ServerHost, menu: MenuRef) -> Option<ItemStack> {
    ItemPlace::PlayerCursor { menu }.with_stack(host, |s| s.project()).flatten()
}

/// Replaces the cursor's stack, all or nothing.
fn set_cursor(host: &mut dyn ServerHost, menu: MenuRef, old: Option<&ItemStack>, new: Option<&ItemStack>) -> bool {
    let place = ItemPlace::PlayerCursor { menu };
    host.transaction(|host, tx| {
        if let Some(old) = old
            && place.extract(host, tx, &ItemResource::of(old), old.count()).unwrap_or(0) != old.count()
        {
            return Err(());
        }
        if let Some(new) = new
            && place.insert(host, tx, &ItemResource::of(new), new.count()).unwrap_or(0) != new.count()
        {
            return Err(());
        }
        Ok(())
    })
    .is_ok()
}

fn apply_click(host: &mut dyn ServerHost, source: &dyn CrafterSource, player: u128, menu: MenuRef, pos: Pos, slot: usize, click: Click) {
    match click {
        Click::ShiftClick => to_inventory(host, source, player, pos, &[slot]),
        Click::MoveRegion => {
            let occupied: Vec<usize> = source
                .state(&*host, pos)
                .map(|state| state.slots.iter().enumerate().filter(|(_, s)| s.pattern.is_some()).map(|(i, _)| i).collect())
                .unwrap_or_default();
            to_inventory(host, source, player, pos, &occupied);
        }
        Click::PickupOrSetDown | Click::SplitOrPlaceSingle | Click::CreativeDuplicate => with_cursor(host, source, player, menu, pos, slot, click),
    }
}

fn with_cursor(host: &mut dyn ServerHost, source: &dyn CrafterSource, player: u128, menu: MenuRef, pos: Pos, slot: usize, click: Click) {
    let carried = cursor_stack(host, menu);
    let held = source.pattern(host, pos, slot);
    let creative = host.player(player).and_then(|p| p.is_creative(&*host)).unwrap_or(false);
    let pattern = carried.as_ref().is_some_and(|c| is_pattern(&*host, c));
    let cursor = carried.as_ref().map(|c| (c.clone(), c.count()));
    let Some((into, back)) = slot_action(click, held.clone(), cursor, pattern, creative) else { return };
    let into = into.and_then(|s| counted(&s, 1));
    let back = back.and_then(|(s, n)| counted(&s, n));
    if click == Click::CreativeDuplicate {
        set_cursor(host, menu, None, back.as_ref());
        return;
    }
    if !source.set_pattern(host, pos, slot, into) {
        return;
    }
    if !set_cursor(host, menu, carried.as_ref(), back.as_ref()) {
        source.set_pattern(host, pos, slot, held);
    }
}

/// Patterns of `slots` into the player's inventory (the same item first, then an empty slot), those that fit.
fn to_inventory(host: &mut dyn ServerHost, source: &dyn CrafterSource, player: u128, pos: Pos, slots: &[usize]) {
    for &slot in slots {
        let Some(stack) = source.pattern(host, pos, slot) else { continue };
        let Some(room) = inventory_room(host, player, &stack) else { continue };
        let place = ItemPlace::PlayerSlot { player, slot: room };
        let (resource, count) = (ItemResource::of(&stack), stack.count());
        let moved = host.transaction(|host, tx| if place.insert(host, tx, &resource, count).unwrap_or(0) == count { Ok(()) } else { Err(()) });
        if moved.is_ok() && !source.set_pattern(host, pos, slot, None) {
            // The slot would not change: take the copy back out of the inventory.
            let _ = host.transaction(|host, tx| if place.extract(host, tx, &resource, count).unwrap_or(0) == count { Ok(()) } else { Err(()) });
        }
    }
}

fn inventory_room(host: &mut dyn ServerHost, player: u128, stack: &ItemStack) -> Option<i32> {
    let most = host.max_stack_size(stack.item()).unwrap_or(64).max(1);
    for same_item in [true, false] {
        for slot in 0..36 {
            let now = ItemPlace::PlayerSlot { player, slot }.with_stack(host, |s| s.project()).flatten();
            let fits = match now {
                Some(n) => same_item && n.is_stackable_with(stack) && n.count() + stack.count() <= most,
                None => !same_item,
            };
            if fits {
                return Some(slot);
            }
        }
    }
    None
}

// ---- Menu and payload handlers

struct TerminalMenu;

#[mod_api::sunrise_part]
impl MenuPart for TerminalMenu {
    fn menu_button_valid(&self, _host: &dyn Host, _event: &mut MenuButtonValidEvent<'_>) -> Flow {
        Flow::Cancel
    }

    fn menu_removed(&self, _host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        close_window(event.uuid, event.window);
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = with_sessions(|s| s.get(&event.player).is_some_and(|sess| in_reach(event.eye, sess.anchor)));
    }
}

struct FromClient;

impl IPayloadHandler for FromClient {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(player) = cx.player() else { return Ok(()) };
        let Ok(host) = cx.server_host() else { return Ok(()) };
        handle_command(host, player.uuid(), &payload.0);
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// The session tables are process-wide: tests that touch them take this.
    pub(crate) static TABLES: Mutex<()> = Mutex::new(());

    /// A server's view of what a client holds, planning updates as the session does.
    #[derive(Default)]
    pub(crate) struct Planner(Mirror);

    impl Planner {
        pub(crate) fn plan(&mut self, list: Option<&[Listed]>, mode: ShowMode) -> (Kind, Vec<String>) {
            self.0.plan(list, mode, false).expect("an update is due")
        }
    }

    pub(crate) fn key(name: &str) -> AeKey {
        AeKey::item("ae2:crafting_pattern", &format!("ae2:encoded={name}"), 0, 0)
    }

    pub(crate) fn slots(patterns: &[Option<&str>]) -> Vec<Slot> {
        let mut out: Vec<Slot> = patterns.iter().map(|p| Slot { pattern: p.map(key), enabled: false, invalid: false }).collect();
        out.resize(PATTERN_SLOTS, Slot::default());
        out
    }

    pub(crate) fn listed(x: i32, patterns: &[Option<&str>]) -> Listed {
        Listed { pos: [x, 64, 0], sort: sort_value([x, 64, 0]), name: None, slots: slots(patterns) }
    }

    fn state(shown: bool, patterns: &[Option<&str>]) -> CrafterState {
        CrafterState { name: None, shown, slots: slots(patterns) }
    }

    fn full_slots() -> Vec<Slot> {
        (0..PATTERN_SLOTS).map(|i| Slot { pattern: Some(key(&i.to_string())), ..Slot::default() }).collect()
    }

    fn positions(list: &[Listed]) -> Vec<i32> {
        list.iter().map(|l| l.pos[0]).collect()
    }

    #[test]
    fn sort_value_matches_upstream() {
        assert_eq!(sort_value([1, 2, 3]), 50_331_906);
        assert_eq!(sort_value([-1, 64, 5]), -83_886_272);
    }

    #[test]
    fn show_modes_list_visible_non_full_and_all() {
        let mut full = state(true, &[]);
        full.slots = full_slots();
        let found = || {
            vec![
                ([1, 64, 0], state(true, &[Some("a")])),
                ([2, 64, 0], state(false, &[Some("b")])),
                ([3, 64, 0], full.clone()),
                ([4, 64, 0], CrafterState { shown: false, ..full.clone() }),
            ]
        };
        let mut pinned = HashSet::new();
        assert_eq!(positions(&select(ShowMode::Visible, found(), &mut pinned)), [1, 3]);
        assert_eq!(positions(&select(ShowMode::NotFull, found(), &mut pinned)), [1]);
        assert_eq!(positions(&select(ShowMode::All, found(), &mut pinned)), [1, 2, 3, 4]);
        assert!(pinned.is_empty());
    }

    #[test]
    fn a_non_full_crafter_stays_listed_once_it_fills_while_pinned() {
        let mut pinned = HashSet::new();
        let open = vec![([1, 64, 0], state(true, &[Some("a")]))];
        assert_eq!(positions(&select(ShowMode::NotFull, open, &mut pinned)), [1]);
        let mut filled = state(true, &[]);
        filled.slots = full_slots();
        let now = || vec![([1, 64, 0], filled.clone()), ([2, 64, 0], filled.clone())];
        assert_eq!(positions(&select(ShowMode::NotFull, now(), &mut pinned)), [1]);
        // Leaving the mode drops the pins.
        assert_eq!(positions(&select(ShowMode::Visible, now(), &mut pinned)), [1, 2]);
        assert!(pinned.is_empty());
        assert!(select(ShowMode::NotFull, now(), &mut pinned).is_empty());
    }

    #[test]
    fn a_hidden_crafter_is_not_pinned_and_a_wrong_slot_count_is_not_listed() {
        let mut pinned = HashSet::new();
        let found = vec![
            ([1, 64, 0], state(false, &[Some("a")])),
            ([2, 64, 0], CrafterState { name: None, shown: true, slots: Vec::new() }),
        ];
        assert!(select(ShowMode::NotFull, found, &mut pinned).is_empty());
        assert!(pinned.is_empty());
    }

    #[test]
    fn crafters_sort_by_key_then_position_and_names_are_cleaned() {
        let mut named = state(true, &[]);
        named.name = Some("  Iron\nBars\t".into());
        let found = vec![([5, 64, 0], state(true, &[])), ([2, 64, 0], named), ([3, 64, 0], state(true, &[]))];
        let list = select(ShowMode::All, found, &mut HashSet::new());
        assert_eq!(positions(&list), [2, 3, 5]);
        assert_eq!(list[0].name.as_deref(), Some("Iron Bars"));
        assert_eq!(sanitize_name(" \n "), None);
        assert_eq!(sanitize_name(&"x".repeat(MAX_NAME_CHARS + 9)).map(|n| n.chars().count()), Some(MAX_NAME_CHARS));
    }

    #[test]
    fn slot_clicks_follow_the_access_terminal() {
        use Click::*;
        // Set down one pattern from a stack, or swap a single one.
        assert_eq!(slot_action(PickupOrSetDown, None, Some(("p", 3)), true, false), Some((Some("p"), Some(("p", 2)))));
        assert_eq!(slot_action(PickupOrSetDown, Some("old"), Some(("p", 1)), true, false), Some((Some("p"), Some(("old", 1)))));
        assert_eq!(slot_action(PickupOrSetDown, Some("old"), Some(("p", 2)), true, false), None);
        assert_eq!(slot_action(SplitOrPlaceSingle, None, Some(("p", 1)), true, false), Some((Some("p"), None)));
        // A pickup of either kind.
        assert_eq!(slot_action(PickupOrSetDown, Some("old"), None, false, false), Some((None, Some(("old", 1)))));
        assert_eq!(slot_action(SplitOrPlaceSingle, Some("old"), None, false, false), Some((None, Some(("old", 1)))));
        // Only crafting patterns go in.
        assert_eq!(slot_action(PickupOrSetDown, None, Some(("stick", 1)), false, false), None);
        assert_eq!(slot_action(SplitOrPlaceSingle, Some("old"), Some(("stick", 1)), false, false), None);
        // The duplicate needs creative and an empty cursor.
        assert_eq!(slot_action(CreativeDuplicate, Some("p"), None, false, true), Some((Some("p"), Some(("p", 1)))));
        assert_eq!(slot_action(CreativeDuplicate, Some("p"), None, false, false), None);
        assert_eq!(slot_action(CreativeDuplicate, Some("p"), Some(("q", 1)), true, true), None);
        assert_eq!(slot_action::<&str>(CreativeDuplicate, None, None, false, true), None);
        // Shift and region clicks are not cursor actions.
        assert_eq!(slot_action(ShiftClick, Some("p"), None, false, true), None);
        assert_eq!(slot_action(MoveRegion, Some("p"), None, false, true), None);
    }

    #[test]
    fn commands_round_trip_and_refuse_bad_input() {
        let cases = [
            Command::Click { id: 4_000_000_000, slot: 8, click: Click::CreativeDuplicate },
            Command::Click { id: 0, slot: 0, click: Click::MoveRegion },
            Command::Toggle { id: 7, slot: 3 },
            Command::Config { id: 7, slot: 3 },
            Command::Mode(ShowMode::NotFull),
            Command::Resync,
        ];
        for command in cases {
            let text = encode_command(command);
            assert!(text.len() <= MAX_COMMAND_BYTES, "{text}");
            assert_eq!(decode_command(&text), Some(command));
        }
        for bad in ["", "click", "click 1 2", "click 1 9 0", "click 1 2 5", "click 1 2 0 0", "toggle 1", "toggle 1 9", "mode 3", "mode", "resync 1", "drop 1 2", "click -1 0 0"] {
            assert_eq!(decode_command(bad), None, "{bad}");
        }
        assert!(!accepts_payload(0x71C7_0001, "click 1 2 0".repeat(10).as_bytes()));
    }

    fn client(bodies: &[String], kind: Kind) -> Update {
        decode_update(kind, bodies).expect("decodes")
    }

    fn full_of(update: Update) -> Vec<ClientCrafter> {
        let Update::Full(crafters) = update else { panic!("not a full update") };
        crafters
    }

    #[test]
    fn a_full_update_round_trips_names_masks_and_keys() {
        let mut a = listed(1, &[Some("a"), None, Some("c")]);
        a.name = Some("Beta  Stock #2".into());
        a.slots[0].enabled = true;
        a.slots[2].invalid = true;
        a.slots[8].enabled = true;
        let b = listed(2, &[]);
        let mut mirror = Mirror::default();
        let (kind, bodies) = mirror.plan(Some(&[a.clone(), b.clone()]), ShowMode::Visible, true).expect("first update");
        assert_eq!(kind, Kind::Full);
        let got = full_of(client(&bodies, kind));
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].id, got[0].sort, got[0].name.as_deref()), (1, a.sort, Some("Beta  Stock #2")));
        assert_eq!(got[0].slots, a.slots);
        assert_eq!((got[1].id, got[1].name.clone(), got[1].slots.clone()), (2, None, b.slots));
    }

    #[test]
    fn an_unchanged_view_sends_nothing_and_a_change_sends_only_its_slots() {
        let a = listed(1, &[Some("a")]);
        let b = listed(2, &[Some("b"), Some("c")]);
        let mut mirror = Mirror::default();
        let first = mirror.plan(Some(&[a.clone(), b.clone()]), ShowMode::Visible, false).expect("full");
        let mut held = full_of(client(&first.1, first.0));
        assert!(mirror.plan(Some(&[a.clone(), b.clone()]), ShowMode::Visible, false).is_none());

        let mut b2 = b.clone();
        b2.slots[1] = Slot { pattern: None, enabled: true, invalid: true };
        b2.slots[4].pattern = Some(key("new"));
        let (kind, bodies) = mirror.plan(Some(&[a.clone(), b2.clone()]), ShowMode::Visible, false).expect("delta");
        assert_eq!(kind, Kind::Delta);
        assert!(bodies.concat().lines().filter(|l| l.starts_with("#u ")).count() == 1, "only the changed crafter");
        let Update::Delta(changes) = client(&bodies, kind) else { panic!("not a delta") };
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].patterns, [(1, None), (4, Some(key("new")))]);
        assert!(apply_delta(&mut held, &changes));
        assert_eq!(held[1].slots, b2.slots);
        assert_eq!(held[0].slots, a.slots);
        assert!(mirror.plan(Some(&[a, b2]), ShowMode::Visible, false).is_none());
    }

    #[test]
    fn a_toggle_alone_is_a_delta_without_patterns() {
        let mut a = listed(1, &[Some("a")]);
        let mut mirror = Mirror::default();
        mirror.plan(Some(&[a.clone()]), ShowMode::Visible, false).expect("full");
        a.slots[0].enabled = true;
        let (kind, bodies) = mirror.plan(Some(&[a]), ShowMode::Visible, false).expect("delta");
        assert_eq!(kind, Kind::Delta);
        let Update::Delta(changes) = client(&bodies, kind) else { panic!("not a delta") };
        assert_eq!((changes[0].enabled, changes[0].invalid, changes[0].patterns.len()), (1, 0, 0));
    }

    #[test]
    fn a_changed_set_sends_a_full_update_and_keeps_the_ids_it_had() {
        let (a, b, c) = (listed(1, &[]), listed(2, &[]), listed(3, &[]));
        let mut mirror = Mirror::default();
        let first = mirror.plan(Some(&[a.clone(), b.clone()]), ShowMode::Visible, false).expect("full");
        let ids = |u: Update| full_of(u).iter().map(|k| k.id).collect::<Vec<_>>();
        assert_eq!(ids(client(&first.1, first.0)), [1, 2]);
        let second = mirror.plan(Some(&[a.clone(), c.clone()]), ShowMode::Visible, false).expect("full again");
        assert_eq!(second.0, Kind::Full);
        assert_eq!(ids(client(&second.1, second.0)), [1, 3]);
        assert_eq!(mirror.pos_of(3), Some(c.pos));
        assert_eq!(mirror.pos_of(2), None);
        let third = mirror.plan(Some(&[a, b, c]), ShowMode::Visible, false).expect("full a third time");
        assert_eq!(ids(client(&third.1, third.0)), [1, 4, 3]);
    }

    #[test]
    fn a_forced_resync_repeats_the_full_view() {
        let a = listed(1, &[Some("a")]);
        let mut mirror = Mirror::default();
        mirror.plan(Some(&[a.clone()]), ShowMode::Visible, false).expect("full");
        assert!(mirror.plan(Some(&[a.clone()]), ShowMode::Visible, false).is_none());
        assert_eq!(mirror.plan(Some(&[a]), ShowMode::Visible, true).map(|(k, _)| k), Some(Kind::Full));
    }

    #[test]
    fn offline_is_one_update_and_the_next_online_view_is_full() {
        let a = listed(1, &[Some("a")]);
        let mut mirror = Mirror::default();
        mirror.plan(Some(&[a.clone()]), ShowMode::Visible, false).expect("full");
        let (kind, bodies) = mirror.plan(None, ShowMode::Visible, false).expect("offline");
        assert_eq!((kind, client(&bodies, kind)), (Kind::Offline, Update::Offline));
        assert!(mirror.plan(None, ShowMode::Visible, false).is_none());
        assert_eq!(mirror.pos_of(1), None);
        assert_eq!(mirror.plan(Some(&[a]), ShowMode::Visible, false).map(|(k, _)| k), Some(Kind::Full));
    }

    #[test]
    fn views_pack_into_bounded_chunks_and_oversize_ones_are_cut() {
        let big = |x: i32| {
            let mut l = listed(x, &[]);
            let name = "ab".repeat(500);
            l.slots = (0..PATTERN_SLOTS).map(|i| Slot { pattern: Some(key(&format!("{name}{i}"))), ..Slot::default() }).collect();
            l
        };
        let list: Vec<Listed> = (0..40).map(big).collect();
        let mut mirror = Mirror::default();
        let (kind, bodies) = mirror.plan(Some(&list), ShowMode::Visible, false).expect("full");
        assert!(bodies.len() > 1 && bodies.len() <= MAX_CHUNKS);
        assert!(bodies.iter().all(|b| encode_chunk(Header { seq: u32::MAX, index: 63, count: 64, kind, mode: ShowMode::All }, b).len() <= MAX_CHUNK_BYTES));
        assert_eq!(full_of(client(&bodies, kind)).len(), 40);

        let huge = (0..PATTERN_SLOTS).map(|i| format!("{}{i}", "ab".repeat(MAX_CHUNK_BYTES))).collect::<Vec<_>>();
        let found = vec![([1, 64, 0], CrafterState {
            name: None,
            shown: true,
            slots: huge.iter().map(|k| Slot { pattern: Some(key(k)), ..Slot::default() }).collect(),
        })];
        assert!(select(ShowMode::All, found, &mut HashSet::new()).is_empty());

        let many: Vec<Listed> = (0..MAX_CRAFTERS as i32 + 100).map(|x| listed(x, &[])).collect();
        let found = many.iter().map(|l| (l.pos, CrafterState { name: None, shown: true, slots: l.slots.clone() })).collect();
        assert_eq!(select(ShowMode::All, found, &mut HashSet::new()).len(), MAX_CRAFTERS);
    }

    #[test]
    fn malformed_updates_are_refused() {
        let ok_key = encode_key(&Some(key("a")));
        let block = |head: &str| format!("{head}\n{}", format!("{ok_key}\n").repeat(PATTERN_SLOTS));
        assert!(decode_update(Kind::Full, &[block("#c 1 0 0 0 ")]).is_some());
        for bad in [block("#c 1 0 512 0 "), block("#c 1 0 0 0"), block("#c x 0 0 0 "), "#c 1 0 0 0 \n-\n".to_owned(), "junk\n".to_owned()] {
            assert_eq!(decode_update(Kind::Full, &[bad.clone()]), None, "{bad}");
        }
        assert_eq!(decode_update(Kind::Full, &[block("#c 1 0 0 0 "), block("#c 1 0 0 0 ")]), None, "a repeated id");
        for bad in ["#u 1 0 0 1\n9 -\n", "#u 1 0 0 1\n0 nonsense\n", "#u 1 0 0 10\n", "#u 1 0 0 1\n", "#u 1 0 0 0 7\n", "#u 1 600 0 0\n"] {
            assert_eq!(decode_update(Kind::Delta, &[bad.to_owned()]), None, "{bad}");
        }
        assert_eq!(decode_update(Kind::Offline, &["x".to_owned()]), None);
        for bad in ["#qct 1 0 65 F 0", "#qct 1 0 0 F 0", "#qct 1 2 2 F 0", "#qct 1 0 1 F", "#qct 1 0 1 X 0", "#qct 1 0 1 F 3", "#qct 1 0 1 F 0 9", "x"] {
            assert_eq!(decode_header(bad), None, "{bad}");
        }
        assert_eq!(decode_header("#qct 7 1 2 D 2"), Some(Header { seq: 7, index: 1, count: 2, kind: Kind::Delta, mode: ShowMode::All }));
        let mut held = vec![ClientCrafter { id: 1, sort: 0, name: None, slots: slots(&[]) }];
        assert!(!apply_delta(&mut held, &[Change { id: 2, enabled: 0, invalid: 0, patterns: Vec::new() }]));
    }

    fn open_session(player: u128, window: i32) {
        let mut session = TermSession::new("minecraft:overworld".into(), [0, 0, 0], [0, 0, 0], None);
        session.window = Some(window);
        with_sessions(|s| s.insert(player, session));
    }

    #[test]
    fn a_session_numbers_its_updates_and_resyncs_on_request() {
        let a = listed(1, &[Some("a")]);
        let mut sess = TermSession::new("minecraft:overworld".into(), [0, 0, 0], [0, 0, 0], None);
        assert_eq!(sess.next_update(Some(&[a.clone()]), ShowMode::Visible).map(|(seq, kind, _)| (seq, kind)), Some((1, Kind::Full)));
        assert!(sess.next_update(Some(&[a.clone()]), ShowMode::Visible).is_none());
        assert!(!sess.dirty);
        sess.need_full = true;
        assert_eq!(sess.next_update(Some(&[a]), ShowMode::Visible).map(|(seq, kind, _)| (seq, kind)), Some((2, Kind::Full)));
        let due = (0..20).filter(|_| sess.tick()).count();
        assert_eq!(due, 4);
        sess.dirty = true;
        assert!(sess.tick());
    }

    #[test]
    fn an_immediate_reopen_keeps_the_new_session() {
        let dim = "minecraft:overworld".to_owned();
        let mut first = TermSession::new(dim.clone(), [0, 0, 0], [0, 0, 0], None);
        assert!(first.repeats(&dim, [0, 0, 0]));
        assert!(!first.repeats(&dim, [1, 0, 0]));
        first.window = Some(3);
        assert!(!first.repeats(&dim, [0, 0, 0]));
        let mut second = TermSession::new(dim, [0, 0, 0], [0, 0, 0], first.window.or(first.prev_window));
        assert!(!removes_session(second.window, second.prev_window, 3));
        second.window = Some(4);
        assert!(!removes_session(second.window, second.prev_window, 3));
        assert!(removes_session(second.window, second.prev_window, 4));
    }

    #[test]
    fn logout_and_forget_all_end_the_sessions_and_modes() {
        let _tables = TABLES.lock().unwrap_or_else(|e| e.into_inner());
        let (p1, p2) = (0x6A01, 0x6A02);
        let holds = |player| with_sessions(|s| s.contains_key(&player));
        open_session(p1, 1);
        open_session(p2, 2);
        with_modes(|m| m.insert(("minecraft:overworld".into(), [0, 0, 0]), ShowMode::All));
        assert_eq!(mode_at("minecraft:overworld", [0, 0, 0]), ShowMode::All);
        assert_eq!(mode_at("minecraft:overworld", [1, 0, 0]), ShowMode::Visible);

        close_window(p1, 9);
        assert!(holds(p1), "another window's removal is not this session's");
        close_window(p1, 1);
        assert!(!holds(p1));
        assert!(holds(p2));

        open_session(p1, 1);
        player_logout(p1);
        assert!(!holds(p1));
        assert!(holds(p2));

        forget_all();
        assert!(!holds(p2));
        assert_eq!(mode_at("minecraft:overworld", [0, 0, 0]), ShowMode::Visible);
    }

    #[test]
    fn reach_is_eight_blocks_from_the_anchor() {
        assert!(in_reach([0.5, 0.5, 0.5], [0, 0, 0]));
        assert!(in_reach([8.5, 0.5, 0.5], [0, 0, 0]));
        assert!(!in_reach([9.5, 0.5, 0.5], [0, 0, 0]));
    }
}
