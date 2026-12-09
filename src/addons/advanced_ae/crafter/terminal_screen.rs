//! The Quantum Crafter Terminal's screen: rows of crafters, search over pattern outputs, scrolling, toggles and config.

use super::terminal::{
    ClientCrafter, Click, Command, Header, Kind, MAX_CHUNKS, MAX_PAYLOAD_BYTES, Update, apply_delta, decode_header, decode_update,
    encode_command,
};
use super::wire::{CRAFTER, PATTERN_SLOTS, ShowMode, TERMINAL_MENU};
use crate::api::AeKey;
use crate::api::menu::{
    cycle_terminal_style, draw_key, fit_text, key_name, pattern_io, pattern_tooltip, register_screen_input,
    register_screen_pointer, state_button, terminal_rows, terminal_style, translate,
};
use crate::api::storage::stack_of_key;
use mod_api::*;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const BACKGROUND: &str = "advanced_ae:gui/quantum_crafter_terminal";
const SCREEN_W: f32 = 195.0;
/// The panel below the rows: the inventory and its frame.
const BOTTOM: f32 = 97.0;
const HEADER_H: f32 = 17.0;
const ROW_H: f32 = 18.0;
const COLS_X: f32 = 8.0;
const SEARCH_RECT: [f32; 4] = [104.0, 4.0, 65.0, 12.0];
const SCROLL_X: f32 = 175.0;
const THUMB_H: f32 = 15.0;
const STYLE_RECT: [f32; 4] = [-20.0, 8.0, 16.0, 16.0];
const MODE_RECT: [f32; 4] = [-20.0, 28.0, 16.0, 16.0];
const MAX_SEARCH_CHARS: usize = 64;
/// A control button over a slot's column: the enable toggle, then the config button.
const CONTROL: f32 = 8.0;
const CONTROL_Y: f32 = 5.0;
const TEXT: u32 = 0xFF40_4040;
const WHITE: u32 = 0xFFFF_FFFF;
const CLIENT_ONLY: i32 = -1;

// ---- Rows

/// One line of the list, by the crafter's index in the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Header(usize),
    Controls(usize),
    Slots(usize),
}

/// The rows of the crafters whose patterns' output names contain `query` (lowercase; empty: all of them).
pub(crate) fn rows_of(crafters: &[ClientCrafter], query: &str, outputs_of: &mut dyn FnMut(&AeKey) -> Vec<String>) -> Vec<Row> {
    let mut rows = Vec::new();
    for (i, crafter) in crafters.iter().enumerate() {
        let hit = query.is_empty()
            || crafter.slots.iter().filter_map(|s| s.pattern.as_ref()).any(|p| outputs_of(p).iter().any(|name| name.contains(query)));
        if hit {
            rows.extend([Row::Header(i), Row::Controls(i), Row::Slots(i)]);
        }
    }
    rows
}

pub(crate) fn next_mode(mode: ShowMode, back: bool) -> ShowMode {
    let code = (mode as u8 + if back { 2 } else { 1 }) % 3;
    super::terminal::show_mode_from(code).unwrap_or(ShowMode::Visible)
}

fn inside(at: [f32; 2], rect: [f32; 4]) -> bool {
    at[0] >= rect[0] && at[0] < rect[0] + rect[2] && at[1] >= rect[1] && at[1] < rect[1] + rect[3]
}

fn column_x(col: usize) -> f32 {
    COLS_X + ROW_H * col as f32
}

/// What a point on the screen is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Search,
    Scroll,
    Style,
    Mode,
    Slot { crafter: usize, slot: usize },
    Toggle { crafter: usize, slot: usize },
    Config { crafter: usize, slot: usize },
}

// ---- The client's state

#[derive(Default)]
struct TermClient {
    crafters: Vec<ClientCrafter>,
    offline: bool,
    mode: Option<ShowMode>,
    rows: Vec<Row>,
    visible: usize,
    search: String,
    search_focus: bool,
    scroll: usize,
    drag: bool,
    pending: Vec<String>,
    assembling: Option<(u32, Kind, Vec<Option<String>>)>,
    applied: u32,
    names: HashMap<AeKey, Vec<String>>,
}

impl TermClient {
    fn opened(visible: usize) -> Self {
        Self { search_focus: true, visible: visible.max(3), ..Self::default() }
    }

    fn mode(&self) -> ShowMode {
        self.mode.unwrap_or(ShowMode::Visible)
    }

    fn queue(&mut self, command: Command) {
        self.pending.push(encode_command(command));
    }

    /// Takes one chunk and applies the update once every chunk of the newest sequence has arrived; true when the view changed.
    fn receive(&mut self, text: &str) -> bool {
        if text.len() > MAX_PAYLOAD_BYTES {
            return false;
        }
        let Some((header, body)) = text.split_once('\n').and_then(|(head, body)| Some((decode_header(head)?, body))) else {
            self.assembling = None;
            return false;
        };
        let Header { seq, index, count, kind, .. } = header;
        if seq <= self.applied || self.assembling.as_ref().is_some_and(|(current, ..)| seq < *current) {
            return false;
        }
        if self.assembling.as_ref().is_none_or(|(current, ..)| seq > *current) {
            self.assembling = Some((seq, kind, vec![None; count]));
        }
        let Some((_, held_kind, chunks)) = self.assembling.as_mut() else { return false };
        if chunks.len() != count || *held_kind != kind || count > MAX_CHUNKS {
            self.assembling = None;
            return false;
        }
        chunks[index] = Some(body.to_owned());
        if chunks.iter().any(Option::is_none) {
            return false;
        }
        let bodies: Vec<String> = self.assembling.take().map(|(_, _, c)| c).unwrap_or_default().into_iter().flatten().collect();
        let Some(update) = decode_update(kind, &bodies) else {
            self.queue(Command::Resync);
            return false;
        };
        self.apply(seq, header.mode, update)
    }

    fn apply(&mut self, seq: u32, mode: ShowMode, update: Update) -> bool {
        match update {
            Update::Offline => {
                self.crafters.clear();
                self.offline = true;
            }
            Update::Full(crafters) => {
                self.crafters = crafters;
                self.offline = false;
            }
            Update::Delta(changes) => {
                if seq != self.applied.wrapping_add(1) || !apply_delta(&mut self.crafters, &changes) {
                    // A missed update: only the full view repairs it.
                    self.queue(Command::Resync);
                    return false;
                }
            }
        }
        self.applied = seq;
        self.mode = Some(mode);
        true
    }

    /// Rebuilds the rows for the search text; `outputs_of` names what a pattern makes.
    fn rebuild(&mut self, outputs_of: &mut dyn FnMut(&AeKey) -> Vec<String>) {
        let query = self.search.to_lowercase();
        let names = &mut self.names;
        self.rows = rows_of(&self.crafters, &query, &mut |key| names.entry(key.clone()).or_insert_with(|| outputs_of(key)).clone());
        self.scroll = self.scroll.min(self.max_scroll());
    }

    fn max_scroll(&self) -> usize {
        self.rows.len().saturating_sub(self.visible)
    }

    fn scroll_track(&self) -> [f32; 4] {
        [SCROLL_X, ROW_H, 12.0, ROW_H * self.visible as f32 - 2.0]
    }

    fn crafter_at_row(&self, row: usize) -> Option<(Row, usize)> {
        let line = *self.rows.get(self.scroll + row)?;
        let (Row::Header(c) | Row::Controls(c) | Row::Slots(c)) = line;
        (c < self.crafters.len()).then_some((line, c))
    }

    fn hit(&self, at: [f32; 2]) -> Option<Hit> {
        if inside(at, SEARCH_RECT) {
            return Some(Hit::Search);
        }
        if inside(at, STYLE_RECT) {
            return Some(Hit::Style);
        }
        if inside(at, MODE_RECT) {
            return Some(Hit::Mode);
        }
        if inside(at, self.scroll_track()) {
            return Some(Hit::Scroll);
        }
        let columns = [COLS_X, ROW_H, ROW_H * PATTERN_SLOTS as f32, ROW_H * self.visible as f32];
        if !inside(at, columns) {
            return None;
        }
        let row = ((at[1] - HEADER_H) / ROW_H).floor();
        let col = ((at[0] - COLS_X) / ROW_H) as usize;
        if row < 0.0 || col >= PATTERN_SLOTS {
            return None;
        }
        let row = row as usize;
        let (line, crafter) = self.crafter_at_row(row)?;
        let local = [at[0] - column_x(col), at[1] - (HEADER_H + ROW_H * row as f32)];
        match line {
            Row::Header(_) => None,
            Row::Slots(_) => Some(Hit::Slot { crafter, slot: col }),
            Row::Controls(_) if !(CONTROL_Y..CONTROL_Y + CONTROL).contains(&local[1]) => None,
            Row::Controls(_) if local[0] < CONTROL => Some(Hit::Toggle { crafter, slot: col }),
            Row::Controls(_) if local[0] < 2.0 * CONTROL => Some(Hit::Config { crafter, slot: col }),
            Row::Controls(_) => None,
        }
    }

    fn id_of(&self, crafter: usize) -> Option<u32> {
        self.crafters.get(crafter).map(|c| c.id)
    }

    fn set_scroll_from(&mut self, y: f32) {
        let track = self.scroll_track();
        let rel = ((y - track[1] - THUMB_H / 2.0) / (track[3] - THUMB_H).max(1.0)).clamp(0.0, 1.0);
        self.scroll = (rel * self.max_scroll() as f32).round() as usize;
    }

    /// True when the search text changed.
    fn type_char(&mut self, ch: char) -> bool {
        if ch.is_control() {
            return false;
        }
        if !self.search_focus {
            return false;
        }
        if (ch == ' ' && self.search.is_empty()) || self.search.chars().count() >= MAX_SEARCH_CHARS {
            return false;
        }
        self.search.push(ch);
        self.scroll = 0;
        true
    }

    /// (the key was taken, the search text changed)
    fn press_key(&mut self, key: &str) -> (bool, bool) {
        if key == "key.keyboard.escape" || !self.search_focus {
            return (false, false);
        }
        match key {
            "key.keyboard.backspace" | "key.keyboard.delete" => {
                let changed = self.search.pop().is_some();
                if changed {
                    self.scroll = 0;
                }
                (true, changed)
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => {
                self.search_focus = false;
                (true, false)
            }
            _ => (true, false),
        }
    }

    /// A press: (what it returns to the game, the search text changed). `shift` is held; the style button is the caller's.
    fn click(&mut self, at: [f32; 2], right: bool, shift: bool) -> (Option<i32>, bool) {
        let hit = self.hit(at);
        self.search_focus = hit == Some(Hit::Search);
        match hit {
            Some(Hit::Search) => {
                let cleared = right && !self.search.is_empty();
                if cleared {
                    self.search.clear();
                    self.scroll = 0;
                }
                (Some(CLIENT_ONLY), cleared)
            }
            Some(Hit::Scroll) => {
                self.drag = true;
                self.set_scroll_from(at[1]);
                (Some(CLIENT_ONLY), false)
            }
            Some(Hit::Style) => (Some(CLIENT_ONLY), false),
            Some(Hit::Mode) => {
                let next = next_mode(self.mode(), right);
                self.queue(Command::Mode(next));
                (Some(CLIENT_ONLY), false)
            }
            Some(Hit::Toggle { crafter, slot }) => {
                if let Some(id) = self.id_of(crafter) {
                    self.queue(Command::Toggle { id, slot });
                }
                (Some(CLIENT_ONLY), false)
            }
            Some(Hit::Config { crafter, slot }) => {
                if let Some(id) = self.id_of(crafter) {
                    self.queue(Command::Config { id, slot });
                }
                (Some(CLIENT_ONLY), false)
            }
            Some(Hit::Slot { crafter, slot }) => {
                let click = match (shift, right) {
                    (true, false) => Click::ShiftClick,
                    (true, true) => Click::MoveRegion,
                    (false, true) => Click::SplitOrPlaceSingle,
                    (false, false) => Click::PickupOrSetDown,
                };
                if let Some(id) = self.id_of(crafter) {
                    self.queue(Command::Click { id, slot, click });
                }
                (Some(CLIENT_ONLY), false)
            }
            None => (None, false),
        }
    }

    /// The middle button on a slot: the creative copy of its pattern.
    fn middle(&mut self, at: [f32; 2]) -> Option<i32> {
        let Some(Hit::Slot { crafter, slot }) = self.hit(at) else { return None };
        let id = self.id_of(crafter)?;
        self.queue(Command::Click { id, slot, click: Click::CreativeDuplicate });
        Some(CLIENT_ONLY)
    }

    /// One row a wheel notch; true when taken.
    fn wheel(&mut self, dy: f64) -> bool {
        if dy == 0.0 {
            return false;
        }
        self.scroll = if dy > 0.0 { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(self.max_scroll()) };
        true
    }

    fn drag_to(&mut self, y: f32) -> bool {
        if !self.drag {
            return false;
        }
        self.set_scroll_from(y);
        true
    }
}

static CLIENT: Mutex<Option<TermClient>> = Mutex::new(None);

fn with_client<R>(f: impl FnOnce(&mut TermClient) -> R) -> R {
    let mut g = CLIENT.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(|| TermClient::opened(3)))
}

pub(crate) fn client_forget() {
    *CLIENT.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

fn refresh(host: &dyn ClientHost, client: &mut TermClient) {
    client.rebuild(&mut |key| match pattern_io(host, key) {
        Some((_, outputs)) => outputs.iter().map(|o| key_name(host, o).to_lowercase()).collect(),
        None => Vec::new(),
    });
}

// ---- Handlers

pub(crate) struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        let Ok(text) = std::str::from_utf8(&payload.0) else { return Ok(()) };
        let Ok(host) = cx.client_host() else { return Ok(()) };
        with_client(|client| {
            if client.receive(text) {
                refresh(&*host, client);
            }
        });
        Ok(())
    }
}

fn on_key(host: &mut dyn ClientHost, _screen: &ScreenView<'_>, key: &str) -> bool {
    with_client(|client| {
        let (taken, searched) = client.press_key(key);
        if searched {
            refresh(&*host, client);
        }
        taken
    })
}

fn on_char(host: &mut dyn ClientHost, _screen: &ScreenView<'_>, ch: char) -> bool {
    with_client(|client| {
        if client.type_char(ch) {
            refresh(&*host, client);
        }
        client.search_focus
    })
}

fn on_client_tick(host: &mut dyn ClientHost) {
    let pending = with_client(|client| std::mem::take(&mut client.pending));
    for msg in pending {
        let _ = host.send_payload_to_server(&PayloadId(TERMINAL_MENU.to_owned()), PayloadBytes(msg.into_bytes()));
    }
}

fn on_scroll(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, dy: f64) -> bool {
    with_client(|client| client.wheel(dy))
}

fn on_drag(_host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> bool {
    with_client(|client| client.drag_to(screen.mouse[1] - screen.rect[1]))
}

fn on_release() {
    with_client(|client| client.drag = false);
}

fn on_middle(_host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> Option<i32> {
    let at = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
    with_client(|client| client.middle(at))
}

// ---- Drawing

fn band(d: &mut dyn DrawContext, o: [f32; 2], y: f32, v: f32, w: f32, h: f32) {
    d.sprite(BACKGROUND, [0.0, v, w, h], [o[0], o[1] + y, w, h], None);
}

/// The texture's band for a list line: its first, middle or last row.
fn band_v(first: bool, last: bool, text: bool) -> f32 {
    match (text, first, last) {
        (true, true, _) => 17.0,
        (true, _, true) => 89.0,
        (true, ..) => 53.0,
        (false, true, _) => 35.0,
        (false, _, true) => 107.0,
        (false, ..) => 71.0,
    }
}

fn draw_search(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], client: &TermClient) {
    let [x, y, w, h] = [o[0] + SEARCH_RECT[0], o[1] + SEARCH_RECT[1], SEARCH_RECT[2], SEARCH_RECT[3]];
    let v = if client.search_focus { 24.0 } else { 0.0 };
    d.sprite("ae2:gui/text_field", [0.0, v, 1.0, h], [x, y, 1.0, h], None);
    d.sprite("ae2:gui/text_field", [1.0, v, w - 2.0, h], [x + 1.0, y, w - 2.0, h], None);
    d.sprite("ae2:gui/text_field", [127.0, v, 1.0, h], [x + w - 1.0, y, 1.0, h], None);
    let at = [x + 2.0, y + 2.0];
    if client.search.is_empty() && !client.search_focus {
        d.text(&translate(host, "gui.ae2.SearchPlaceholder", "Search..."), at, 0xFFAE_AEAE, false);
    } else {
        let shown = if client.search_focus { format!("{}_", client.search) } else { client.search.clone() };
        d.text(&fit_text(d, &shown, w - 4.0), at, WHITE, true);
    }
}

fn draw_controls(d: &mut dyn DrawContext, o: [f32; 2], y: f32, crafter: &ClientCrafter) {
    for (col, slot) in crafter.slots.iter().enumerate() {
        let x = o[0] + column_x(col);
        let toggle = [x, o[1] + y + CONTROL_Y, CONTROL, CONTROL];
        d.fill([toggle[0] - 1.0, toggle[1] - 1.0, CONTROL + 2.0, CONTROL + 2.0], 0xFF37_3737);
        d.fill(toggle, if slot.enabled { 0xFF3A_B03A } else { 0xFF8B_8B8B });
        let config = [x + CONTROL, o[1] + y + CONTROL_Y, CONTROL, CONTROL];
        d.gui_nine_slice("widget/button", config, WHITE);
        d.text("c", [config[0] + 2.0, config[1]], TEXT, false);
    }
}

fn draw_slots(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], y: f32, crafter: &ClientCrafter) {
    for (col, slot) in crafter.slots.iter().enumerate() {
        let at = [o[0] + column_x(col), o[1] + y + 1.0];
        let Some(pattern) = &slot.pattern else { continue };
        draw_key(host, d, pattern, at, None);
        if slot.invalid {
            d.fill([at[0], at[1], 16.0, 16.0], 0x7FFF_0000);
        } else if !slot.enabled {
            d.fill([at[0], at[1], 16.0, 16.0], 0x6000_0000);
        }
    }
}

fn draw_header(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], y: f32, crafter: &ClientCrafter) {
    if let Some(stack) = stack_of_key(host, &AeKey::item(CRAFTER, "", 0, 0), 1) {
        d.item_stack(&stack, [o[0] + 10.0, o[1] + y + 6.0], 8.0);
    }
    let own = translate(host, "block.advanced_ae.quantum_crafter", "Quantum Crafter");
    let name = crafter.name.as_deref().unwrap_or(&own);
    d.text(&fit_text(d, name, 145.0), [o[0] + 20.0, o[1] + y + 6.0], TEXT, false);
}

fn draw_screen(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], client: &TermClient) {
    let rows = client.visible;
    let foot = HEADER_H + ROW_H * rows as f32;
    band(d, o, 0.0, 0.0, SCREEN_W, HEADER_H);
    band(d, o, foot, 125.0, SCREEN_W, 97.0);
    let title = translate(host, "gui.advanced_ae.QuantumCrafterTerminalShort", "Quantum Crafter T.");
    d.text(&fit_text(d, &title, 94.0), [o[0] + 8.0, o[1] + 6.0], TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + foot + 4.0], TEXT, false);
    for i in 0..rows {
        let y = HEADER_H + ROW_H * i as f32;
        let (first, last) = (i == 0, i + 1 == rows);
        let line = client.rows.get(client.scroll + i).copied();
        let on_slots = matches!(line, Some(Row::Slots(_)));
        band(d, o, y, band_v(first, last, !on_slots), SCREEN_W, ROW_H);
        if on_slots {
            band(d, o, y, band_v(first, last, false), COLS_X + ROW_H * PATTERN_SLOTS as f32 - 1.0, ROW_H);
        }
        let Some(line) = line else { continue };
        let (Row::Header(c) | Row::Controls(c) | Row::Slots(c)) = line;
        let Some(crafter) = client.crafters.get(c) else { continue };
        match line {
            Row::Header(_) => draw_header(host, d, o, y, crafter),
            Row::Controls(_) => draw_controls(d, o, y, crafter),
            Row::Slots(_) => draw_slots(host, d, o, y, crafter),
        }
    }
    if client.offline {
        let text = translate(host, "gui.ae2.NoNetwork", "Network offline");
        let width = d.text_width(&text);
        d.text(&text, [o[0] + 89.0 - width / 2.0, o[1] + HEADER_H + 9.0 * rows as f32 - 4.0], 0xFFFF_6060, true);
    }
    draw_search(host, d, o, client);
    let styles = [[0.0, 208.0], [16.0, 208.0], [32.0, 208.0], [48.0, 208.0]];
    state_button(d, o, [STYLE_RECT[0], STYLE_RECT[1]], styles[usize::from(terminal_style().min(3))]);
    let modes = [[96.0, 80.0], [128.0, 80.0], [112.0, 80.0]];
    state_button(d, o, [MODE_RECT[0], MODE_RECT[1]], modes[client.mode() as usize]);
    let most = client.max_scroll();
    let track = client.scroll_track();
    let (thumb, dy) = if most == 0 {
        ("container/creative_inventory/scroller_disabled", 0.0)
    } else {
        ("container/creative_inventory/scroller", ((track[3] - THUMB_H) * client.scroll as f32 / most as f32).floor())
    };
    d.sprite(thumb, [0.0, 0.0, 12.0, THUMB_H], [o[0] + track[0], o[1] + track[1] + dy, 12.0, THUMB_H], None);
}

fn tooltip(host: &dyn ClientHost, client: &TermClient, at: [f32; 2], lines: &mut Vec<String>) {
    let tr = |key: &str, fallback: &str| translate(host, key, fallback);
    match client.hit(at) {
        Some(Hit::Style) => {
            lines.push(tr("gui.tooltips.ae2.TerminalStyle", "Terminal Style"));
            let (key, fallback) = [
                ("gui.tooltips.ae2.TerminalStyle_Small", "Small Centered Terminal"),
                ("gui.tooltips.ae2.TerminalStyle_Medium", "Medium Centered Terminal"),
                ("gui.tooltips.ae2.TerminalStyle_Tall", "Tall Centered Terminal"),
                ("gui.tooltips.ae2.TerminalStyle_Full", "Full-Height Terminal"),
            ][usize::from(terminal_style().min(3))];
            lines.push(format!("§7{}", tr(key, fallback)));
        }
        Some(Hit::Mode) => {
            lines.push(tr("gui.tooltips.advanced_ae.ShowCraftersCategory", "Display Mode"));
            let (key, fallback) = [
                ("gui.tooltips.advanced_ae.ShowVisibleCrafters", "Show visible Quantum Crafters"),
                ("gui.tooltips.advanced_ae.ShowNonFullCrafters", "Show visible Quantum Crafters with empty slots"),
                ("gui.tooltips.advanced_ae.ShowAllCrafters", "Show all Quantum Crafters"),
            ][client.mode() as usize];
            lines.push(format!("§7{}", tr(key, fallback)));
        }
        Some(Hit::Toggle { .. }) => lines.push(tr("gui.advanced_ae.ToggleUpgrade", "Enable / Disable")),
        Some(Hit::Config { .. }) => lines.push(tr("gui.advanced_ae.ConfigureUpgrade", "Configure")),
        Some(Hit::Slot { crafter, slot }) => {
            if let Some(pattern) = client.crafters.get(crafter).and_then(|c| c.slots.get(slot)).and_then(|s| s.pattern.as_ref()) {
                lines.extend(pattern_tooltip(host, pattern));
            }
        }
        _ => {}
    }
}

fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != TERMINAL_MENU {
        return None;
    }
    let rows = terminal_rows(BOTTOM);
    with_client(|client| *client = TermClient::opened(rows));
    let height = HEADER_H + ROW_H * rows as f32 + BOTTOM;
    let layout = MenuScreenLayout {
        width: SCREEN_W,
        height,
        slots: Vec::new(),
        inventory_x: 8.0,
        inventory_y: height - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    };
    Some(
        MenuScreen::new(layout)
            .with_draw(|host, frame, d| with_client(|client| draw_screen(host, d, frame.origin, client)))
            .with_click(|host, frame, right| {
                if inside(frame.at, STYLE_RECT) {
                    cycle_terminal_style(right);
                    return Some(CLIENT_ONLY);
                }
                let shift = host.is_key_down("key.keyboard.left.shift") || host.is_key_down("key.keyboard.right.shift");
                with_client(|client| {
                    let (answer, searched) = client.click(frame.at, right, shift);
                    if searched {
                        refresh(host, client);
                    }
                    answer
                })
            })
            .with_tooltip(|host, frame, slot, lines| {
                if slot.is_some() && !lines.is_empty() {
                    return;
                }
                let mut own = Vec::new();
                with_client(|client| tooltip(host, client, frame.at, &mut own));
                lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
            }),
    )
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let _ = r.register_menu_screen(TERMINAL_MENU, Arc::new(menu_screen));
    register_screen_input(TERMINAL_MENU, on_key, on_char, Some(on_client_tick));
    register_screen_pointer(TERMINAL_MENU, on_scroll, on_drag, on_release, on_middle);
}

#[cfg(test)]
mod tests {
    use crate::addons::advanced_ae::crafter::terminal::tests::{Planner, key, listed, slots};
    use crate::addons::advanced_ae::crafter::terminal::{Slot, encode_chunk};
    use super::*;

    fn crafter(id: u32, patterns: &[Option<&str>]) -> ClientCrafter {
        ClientCrafter { id, sort: i64::from(id), name: None, slots: slots(patterns) }
    }

    fn client_with(crafters: Vec<ClientCrafter>) -> TermClient {
        let mut client = TermClient::opened(6);
        client.crafters = crafters;
        client.rebuild(&mut |_| Vec::new());
        client
    }

    /// The point of a thing in the nth visible row.
    fn point(row: usize, x: f32, y: f32) -> [f32; 2] {
        [x, HEADER_H + ROW_H * row as f32 + y]
    }

    fn outputs(key: &AeKey) -> Vec<String> {
        // The pattern key's component text names its output, as the test keys are built.
        vec![format!("{key:?}").to_lowercase()]
    }

    #[test]
    fn rows_filter_by_output_name_case_insensitively() {
        let crafters = vec![crafter(1, &[Some("Oak Planks")]), crafter(2, &[Some("stick"), Some("Iron Ingot")]), crafter(3, &[])];
        let names = |k: &AeKey| outputs(k);
        let mut f = names;
        assert_eq!(rows_of(&crafters, "", &mut f).len(), 9);
        assert_eq!(rows_of(&crafters, "plank", &mut f), [Row::Header(0), Row::Controls(0), Row::Slots(0)]);
        assert_eq!(rows_of(&crafters, "ingot", &mut f), [Row::Header(1), Row::Controls(1), Row::Slots(1)]);
        assert_eq!(rows_of(&crafters, "o", &mut f).len(), 6);
        assert!(rows_of(&crafters, "gold", &mut f).is_empty());

        let mut client = client_with(crafters);
        client.search = "INGOT".into();
        client.rebuild(&mut |k| outputs(k));
        assert_eq!(client.rows, [Row::Header(1), Row::Controls(1), Row::Slots(1)]);
        client.search.clear();
        client.rebuild(&mut |_| unreachable!("an empty search reads no pattern"));
        assert_eq!(client.rows.len(), 9);
    }

    #[test]
    fn output_names_are_read_once_per_pattern() {
        let mut client = client_with(vec![crafter(1, &[Some("a")]), crafter(2, &[Some("a")])]);
        client.search = "a".into();
        let mut calls = 0;
        client.rebuild(&mut |k| {
            calls += 1;
            outputs(k)
        });
        client.rebuild(&mut |_| unreachable!("cached"));
        assert_eq!(calls, 1);
        assert_eq!(client.rows.len(), 6);
    }

    #[test]
    fn modes_cycle_both_ways() {
        assert_eq!(next_mode(ShowMode::Visible, false), ShowMode::NotFull);
        assert_eq!(next_mode(ShowMode::All, false), ShowMode::Visible);
        assert_eq!(next_mode(ShowMode::Visible, true), ShowMode::All);
        assert_eq!(next_mode(ShowMode::NotFull, true), ShowMode::Visible);
    }

    #[test]
    fn slot_clicks_queue_the_access_terminal_actions() {
        let mut client = client_with(vec![crafter(7, &[Some("a")])]);
        let slot3 = point(2, column_x(3) + 4.0, 4.0);
        assert_eq!(client.click(slot3, false, false), (Some(CLIENT_ONLY), false));
        client.click(slot3, true, false);
        client.click(slot3, false, true);
        client.click(slot3, true, true);
        assert_eq!(client.middle(slot3), Some(CLIENT_ONLY));
        assert_eq!(std::mem::take(&mut client.pending), ["click 7 3 0", "click 7 3 1", "click 7 3 2", "click 7 3 3", "click 7 3 4"]);
    }

    #[test]
    fn toggle_and_config_buttons_sit_over_each_slot_column() {
        let mut client = client_with(vec![crafter(7, &[])]);
        let toggle = point(1, column_x(8) + 3.0, CONTROL_Y + 3.0);
        let config = point(1, column_x(8) + CONTROL + 3.0, CONTROL_Y + 3.0);
        client.click(toggle, false, false);
        client.click(config, false, false);
        assert_eq!(std::mem::take(&mut client.pending), ["toggle 7 8", "config 7 8"]);
        // Between the buttons and the row's edges nothing happens, nor on the header row.
        for at in [point(1, column_x(2) + 17.0, CONTROL_Y + 3.0), point(1, column_x(2) + 3.0, 1.0), point(0, column_x(2) + 3.0, 6.0)] {
            assert_eq!(client.click(at, false, false), (None, false), "{at:?}");
        }
        assert!(client.pending.is_empty());
        assert_eq!(client.middle(toggle), None);
    }

    #[test]
    fn rows_below_the_list_and_outside_the_columns_send_nothing() {
        let mut client = client_with(vec![crafter(1, &[Some("a")])]);
        let past = point(3, column_x(0) + 4.0, 4.0);
        assert_eq!(client.click(past, false, false), (None, false));
        assert_eq!(client.click([4.0, point(2, 0.0, 4.0)[1]], false, false), (None, false));
        assert_eq!(client.click([SCROLL_X - 2.0, 60.0], false, false), (None, false));
        assert!(client.pending.is_empty());
    }

    #[test]
    fn the_mode_button_asks_for_the_next_mode() {
        let mut client = client_with(Vec::new());
        client.mode = Some(ShowMode::All);
        let at = [MODE_RECT[0] + 4.0, MODE_RECT[1] + 4.0];
        client.click(at, false, false);
        client.click(at, true, false);
        assert_eq!(std::mem::take(&mut client.pending), ["mode 0", "mode 1"]);
        assert_eq!(client.click([STYLE_RECT[0] + 4.0, STYLE_RECT[1] + 4.0], false, false), (Some(CLIENT_ONLY), false));
        assert!(client.pending.is_empty());
    }

    #[test]
    fn search_takes_chars_clears_on_right_click_and_gives_up_focus() {
        let mut client = client_with(Vec::new());
        assert!(!client.type_char(' '));
        assert!(client.type_char('s'));
        assert!(client.type_char(' '));
        assert!(!client.type_char('\n'));
        assert_eq!(client.search, "s ");
        assert_eq!(client.press_key("key.keyboard.e"), (true, false));
        assert_eq!(client.press_key("key.keyboard.backspace"), (true, true));
        assert_eq!(client.search, "s");
        assert_eq!(client.press_key("key.keyboard.escape"), (false, false));
        for _ in 0..100 {
            client.type_char('x');
        }
        assert_eq!(client.search.chars().count(), MAX_SEARCH_CHARS);
        let box_centre = [SEARCH_RECT[0] + 4.0, SEARCH_RECT[1] + 4.0];
        assert_eq!(client.click(box_centre, true, false), (Some(CLIENT_ONLY), true));
        assert_eq!(client.search, "");
        assert_eq!(client.click([40.0, 140.0], false, false), (None, false));
        assert!(!client.search_focus);
        assert_eq!(client.press_key("key.keyboard.e"), (false, false));
        assert!(!client.type_char('o'));
    }

    #[test]
    fn wheel_and_scroll_bar_stay_within_the_rows() {
        let mut client = client_with((0..5).map(|i| crafter(i, &[])).collect());
        assert_eq!(client.rows.len(), 15);
        assert!(!client.wheel(0.0));
        for _ in 0..20 {
            assert!(client.wheel(-1.0));
        }
        assert_eq!(client.scroll, client.max_scroll());
        assert_eq!(client.max_scroll(), 9);
        client.wheel(1.0);
        assert_eq!(client.scroll, 8);
        client.click([SCROLL_X + 2.0, ROW_H], false, false);
        assert_eq!(client.scroll, 0);
        assert!(client.drag_to(1_000.0));
        assert_eq!(client.scroll, 9);
        client.drag = false;
        assert!(!client.drag_to(0.0));
        client.search = "nothing".into();
        client.rebuild(&mut |_| Vec::new());
        assert_eq!((client.scroll, client.max_scroll()), (0, 0));
    }

    fn chunks(seq: u32, mode: ShowMode, kind: Kind, bodies: &[String]) -> Vec<String> {
        bodies.iter().enumerate().map(|(i, b)| encode_chunk(Header { seq, index: i, count: bodies.len(), kind, mode }, b)).collect()
    }

    fn feed(client: &mut TermClient, texts: &[String]) -> Vec<bool> {
        texts.iter().map(|t| client.receive(t)).collect()
    }

    #[test]
    fn full_and_delta_updates_apply_in_order_and_record_the_mode() {
        let mut mirror = Planner::default();
        let a = listed(1, &[Some("a")]);
        let mut a2 = a.clone();
        a2.slots[0].enabled = true;
        a2.slots[1] = Slot { pattern: Some(key("b")), enabled: false, invalid: true };
        let (kind, bodies) = mirror.plan(Some(&[a.clone()]), ShowMode::NotFull);
        let mut client = TermClient::opened(6);
        assert_eq!(feed(&mut client, &chunks(1, ShowMode::NotFull, kind, &bodies)), [true]);
        assert_eq!((client.mode(), client.crafters.len(), client.applied), (ShowMode::NotFull, 1, 1));

        let (kind, bodies) = mirror.plan(Some(&[a2.clone()]), ShowMode::NotFull);
        assert_eq!(kind, Kind::Delta);
        assert_eq!(feed(&mut client, &chunks(2, ShowMode::NotFull, kind, &bodies)), [true]);
        assert_eq!(client.crafters[0].slots, a2.slots);
        assert!(client.pending.is_empty());
    }

    #[test]
    fn a_missed_delta_asks_for_the_full_view_and_stale_ones_are_ignored() {
        let mut mirror = Planner::default();
        let a = listed(1, &[Some("a")]);
        let mut a2 = a.clone();
        a2.slots[0].enabled = true;
        let (kind, bodies) = mirror.plan(Some(&[a]), ShowMode::Visible);
        let mut client = TermClient::opened(6);
        feed(&mut client, &chunks(1, ShowMode::Visible, kind, &bodies));
        let (kind, bodies) = mirror.plan(Some(&[a2]), ShowMode::Visible);
        // Update 2 never arrives; update 3 is a delta.
        assert_eq!(feed(&mut client, &chunks(3, ShowMode::Visible, kind, &bodies)), [false]);
        assert_eq!(std::mem::take(&mut client.pending), ["resync"]);
        assert!(!client.crafters[0].slots[0].enabled);
        assert_eq!(feed(&mut client, &chunks(1, ShowMode::Visible, kind, &bodies)), [false], "an applied sequence is stale");
        assert!(client.pending.is_empty());
        let (kind, bodies) = mirror.plan(None, ShowMode::Visible);
        assert_eq!(feed(&mut client, &chunks(4, ShowMode::Visible, kind, &bodies)), [true]);
        assert!(client.offline && client.crafters.is_empty());
    }

    #[test]
    fn chunks_assemble_by_sequence_and_malformed_ones_are_dropped() {
        let big = |x: i32| {
            let mut l = listed(x, &[]);
            l.slots = (0..PATTERN_SLOTS).map(|i| Slot { pattern: Some(key(&format!("{}{i}", "ab".repeat(1_500)))), ..Slot::default() }).collect();
            l
        };
        let list: Vec<_> = (0..12).map(big).collect();
        let mut mirror = Planner::default();
        let (kind, bodies) = mirror.plan(Some(&list), ShowMode::Visible);
        assert!(bodies.len() > 1);
        let texts = chunks(5, ShowMode::Visible, kind, &bodies);
        let mut client = TermClient::opened(6);
        let mut reversed = texts.clone();
        reversed.reverse();
        let applied = feed(&mut client, &reversed);
        assert_eq!(applied.iter().filter(|a| **a).count(), 1);
        assert_eq!(client.crafters.len(), 12);
        assert_eq!(feed(&mut client, &texts), vec![false; texts.len()], "a sequence applies once");

        let mut fresh = TermClient::opened(6);
        for bad in ["#qct 1 0 65 F 0\n", "#qct 1 0 0 F 0\n", "#qct 1 2 2 F 0\n", "#qct 1 0 1 F\n", "x", "#qct 1 0 1 F 0"] {
            assert!(!fresh.receive(bad), "{bad}");
            assert!(fresh.assembling.is_none(), "{bad}");
        }
        assert!(!fresh.receive(&format!("#qct 2 0 1 F 0\n{}", "x".repeat(MAX_PAYLOAD_BYTES))));
        // A body that does not decode asks for a resync and keeps the old view.
        assert!(!fresh.receive("#qct 3 0 1 F 0\n#c 1 0 0 0 \nnot a key\n"));
        assert_eq!(std::mem::take(&mut fresh.pending), ["resync"]);
        assert!(fresh.receive("#qct 4 0 1 F 0\n"));
        assert!(fresh.crafters.is_empty());
    }

    #[test]
    fn client_forget_drops_the_screen_state() {
        with_client(|client| {
            client.crafters = vec![crafter(1, &[Some("a")])];
            client.search = "x".into();
        });
        client_forget();
        with_client(|client| {
            assert!(client.crafters.is_empty());
            assert!(client.search.is_empty());
        });
        client_forget();
        assert!(CLIENT.lock().unwrap_or_else(|e| e.into_inner()).is_none());
    }
}
