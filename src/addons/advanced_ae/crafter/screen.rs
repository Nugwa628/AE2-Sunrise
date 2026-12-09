//! The Quantum Crafter's screen and pattern config screen over `advanced_ae:gui/{quantum_crafter,pattern_config}`; owns the client side of the crafter wire.

use super::wire::{CRAFTER, CRAFTER_MENU, NET_CRAFTER, OUTPUT_SLOTS, PATTERN_CONFIG_MENU, PATTERN_SLOTS};
use crate::addons::advanced_ae::wire::RELATIVE;
use crate::api::AeKey;
use crate::api::menu::{draw_key, fit_text, key_name, register_screen_input, register_screen_scroll, side_panel, translate};
use crate::api::storage::{key_from_string, key_to_string};
use mod_api::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

// ---- The wire

/// Server to client: the pattern config screen's rows.
pub(crate) const NET_ROWS: &str = "advanced_ae:quantum_crafter_rows";

/// Crafter menu data slots: enabled patterns, bit i for slot i.
pub(crate) const D_ENABLED: usize = 0;
/// Invalid patterns, bit i for slot i.
pub(crate) const D_INVALID: usize = 1;
/// `FLAG_*` bits.
pub(crate) const D_FLAGS: usize = 2;
/// Redstone mode: 0 ignore, 1 low signal, 2 high signal.
pub(crate) const D_REDSTONE: usize = 3;
/// Allowed output sides, bit i for `RELATIVE[i]`.
pub(crate) const D_SIDES: usize = 4;
/// Speed cards installed, 0..=4.
pub(crate) const D_SPEED: usize = 5;
pub(crate) const DATA_SLOTS: usize = 6;
pub(crate) const FLAG_ME_EXPORT: i32 = 1 << 0;
pub(crate) const FLAG_SHOW_ON_TERMINAL: i32 = 1 << 1;
pub(crate) const FLAG_REDSTONE_CARD: i32 = 1 << 2;

/// `BTN_TOGGLE + i` toggles pattern slot i.
pub(crate) const BTN_TOGGLE: i32 = 1;
/// `BTN_CONFIG + i` opens slot i's pattern configuration.
pub(crate) const BTN_CONFIG: i32 = 16;
pub(crate) const BTN_ME_EXPORT: i32 = 32;
pub(crate) const BTN_SHOW: i32 = 33;
pub(crate) const BTN_REDSTONE: i32 = 34;
pub(crate) const BTN_CLEAR_SIDES: i32 = 35;
/// `BTN_SIDE + i` toggles `RELATIVE[i]`.
pub(crate) const BTN_SIDE: i32 = 48;
/// The pattern config screen's back button; the server returns to the crafter.
pub(crate) const BTN_BACK: i32 = 0;

/// A press the client keeps: the server ignores negative button ids.
const CLIENT_ONLY: i32 = -1;
const NONE: &str = "-";
/// The most digits a number field takes: 15 always fit an `i64`.
const MAX_DIGITS: usize = 15;
const MAX_ROWS: usize = 81;

/// What the pattern config screen asks of the server (`NET_CRAFTER`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Edit {
    Keep { slot: usize, input: usize, amount: i64 },
    Limit { slot: usize, amount: i64 },
}

pub(crate) fn encode_edit(edit: &Edit) -> String {
    match edit {
        Edit::Keep { slot, input, amount } => format!("keep\t{slot}\t{input}\t{amount}"),
        Edit::Limit { slot, amount } => format!("limit\t{slot}\t{amount}"),
    }
}

pub(crate) fn decode_edit(text: &str) -> Option<Edit> {
    let mut parts = text.split('\t');
    let amount = |s: Option<&str>| s?.parse::<i64>().ok().filter(|a| *a >= 0);
    let index = |s: Option<&str>| s?.parse::<usize>().ok();
    let edit = match parts.next()? {
        "keep" => Edit::Keep { slot: index(parts.next()).filter(|s| *s < PATTERN_SLOTS)?, input: index(parts.next())?, amount: amount(parts.next())? },
        "limit" => Edit::Limit { slot: index(parts.next()).filter(|s| *s < PATTERN_SLOTS)?, amount: amount(parts.next())? },
        _ => return None,
    };
    parts.next().is_none().then_some(edit)
}

/// The pattern config screen's content: which slot, its output and limit, and each input with the amount to keep.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Rows {
    pub slot: usize,
    pub limit: i64,
    pub output: Option<AeKey>,
    pub inputs: Vec<(AeKey, i64)>,
}

/// `<slot>\t<limit>\t<output key or ->`, then `\n<keep>\t<input key>` per input; keys as `api::storage::key_to_string`.
pub(crate) fn encode_rows(rows: &Rows) -> String {
    let output = rows.output.as_ref().map_or_else(|| NONE.to_owned(), key_to_string);
    let mut text = format!("{}\t{}\t{output}", rows.slot, rows.limit);
    for (key, keep) in &rows.inputs {
        text.push_str(&format!("\n{keep}\t{}", key_to_string(key)));
    }
    text
}

pub(crate) fn decode_rows(text: &str) -> Option<Rows> {
    let mut lines = text.split('\n');
    let mut head = lines.next()?.split('\t');
    let slot = head.next()?.parse::<usize>().ok().filter(|s| *s < PATTERN_SLOTS)?;
    let limit = head.next()?.parse::<i64>().ok().filter(|l| *l >= 0)?;
    let output = match head.next()? {
        NONE => None,
        key => Some(key_from_string(key)?),
    };
    if head.next().is_some() {
        return None;
    }
    let inputs = lines
        .map(|line| {
            let (keep, key) = line.split_once('\t')?;
            Some((key_from_string(key)?, keep.parse::<i64>().ok().filter(|k| *k >= 0)?))
        })
        .collect::<Option<Vec<_>>>()?;
    (inputs.len() <= MAX_ROWS).then_some(Rows { slot, limit, output, inputs })
}

// ---- What the client keeps between frames

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Keep(usize),
    Limit,
}

#[derive(Default)]
struct Ui {
    /// The open config screen's rows as the server last sent them: they may arrive before the screen is built.
    rows: Rows,
    scroll: usize,
    focus: Option<Field>,
    typed: String,
    /// The shown number is the field's old value: the first digit replaces it.
    fresh: bool,
}

static UI: Mutex<Ui> = Mutex::new(Ui { rows: Rows { slot: 0, limit: 0, output: None, inputs: Vec::new() }, scroll: 0, focus: None, typed: String::new(), fresh: false });

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    f(&mut UI.lock().unwrap_or_else(|e| e.into_inner()))
}

pub(crate) fn client_forget() {
    with_ui(|u| *u = Ui::default());
}

fn receive_rows(bytes: &[u8]) -> Result<(), PayloadHandleError> {
    let rows = std::str::from_utf8(bytes)
        .ok()
        .and_then(decode_rows)
        .ok_or_else(|| PayloadHandleError::Failed(format!("{NET_ROWS}: malformed rows payload")))?;
    with_ui(|u| {
        u.scroll = clamp_scroll(u.scroll, rows.inputs.len());
        if matches!(u.focus, Some(Field::Keep(i)) if i >= rows.inputs.len()) {
            u.focus = None;
        }
        u.rows = rows;
    });
    Ok(())
}

struct FromServer;

impl IPayloadHandler for FromServer {
    fn handle(&self, payload: PayloadBytes, _cx: &mut dyn IPayloadContext) -> Result<(), PayloadHandleError> {
        receive_rows(&payload.0)
    }
}

impl Ui {
    fn value(&self, field: Field) -> i64 {
        match field {
            Field::Keep(i) => self.rows.inputs.get(i).map_or(0, |(_, keep)| *keep),
            Field::Limit => self.rows.limit,
        }
    }

    fn focus(&mut self, field: Field) {
        if self.focus != Some(field) {
            self.typed = self.value(field).to_string();
            self.fresh = true;
            self.focus = Some(field);
        }
    }

    /// Takes the typed number into the row and returns what to tell the server.
    fn commit(&mut self) -> Option<Edit> {
        let field = self.focus.take()?;
        let amount: i64 = if self.typed.is_empty() { 0 } else { self.typed.parse().ok()? };
        self.typed.clear();
        let slot = self.rows.slot;
        match field {
            Field::Keep(input) => {
                self.rows.inputs.get_mut(input)?.1 = amount;
                Some(Edit::Keep { slot, input, amount })
            }
            Field::Limit => {
                self.rows.limit = amount;
                Some(Edit::Limit { slot, amount })
            }
        }
    }

    /// A key while a field is focused: whether it was taken, and the edit it confirmed.
    fn key(&mut self, key: &str) -> (bool, Option<Edit>) {
        if self.focus.is_none() {
            return (false, None);
        }
        match key {
            "key.keyboard.escape" => self.focus = None,
            "key.keyboard.backspace" => {
                self.fresh = false;
                self.typed.pop();
            }
            "key.keyboard.enter" | "key.keyboard.keypad.enter" => return (true, self.commit()),
            _ => {}
        }
        (true, None)
    }

    /// One row up for a positive wheel delta, else one down.
    fn scroll_by(&mut self, dy: f64) {
        let next = if dy > 0.0 { self.scroll.saturating_sub(1) } else { self.scroll + 1 };
        self.scroll = clamp_scroll(next, self.rows.inputs.len());
    }

    fn typed(&mut self, ch: char) -> bool {
        if self.focus.is_none() {
            return false;
        }
        if ch.is_ascii_digit() {
            if std::mem::take(&mut self.fresh) {
                self.typed.clear();
            }
            if self.typed.len() < MAX_DIGITS {
                self.typed.push(ch);
            }
        }
        true
    }
}

fn on_key(host: &mut dyn ClientHost, _screen: &ScreenView<'_>, key: &str) -> bool {
    let (taken, edit) = with_ui(|u| u.key(key));
    if let Some(edit) = edit {
        let _ = host.send_payload_to_server(&PayloadId(NET_CRAFTER.to_owned()), PayloadBytes(encode_edit(&edit).into_bytes()));
    }
    taken
}

fn on_char(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, ch: char) -> bool {
    with_ui(|u| u.typed(ch))
}

/// The wheel scrolls the config screen's input rows.
fn on_scroll(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, dy: f64) -> bool {
    with_ui(|u| u.scroll_by(dy));
    true
}

// ---- Geometry shared by both screens

const TEXT: u32 = 0xFF40_4040;
const AE2_ICONS: &str = "ae2:gui/states";
const ICONS: &str = "advanced_ae:gui/states";
const CHECKBOX: &str = "ae2:gui/checkbox";
const BUTTON_FRAME: [f32; 4] = [240.0, 240.0, 16.0, 16.0];
const CLEAR_SMALL: [f32; 4] = [0.0, 16.0, 16.0, 16.0];
const DIRECTION_OUTPUT: [f32; 4] = [32.0, 0.0, 16.0, 16.0];
const UPGRADE_ICON: [f32; 4] = [240.0, 208.0, 16.0, 16.0];
const PATTERN_ICON: [f32; 4] = [240.0, 112.0, 16.0, 16.0];
const REDSTONE_ICONS: [[f32; 2]; 3] = [[48.0, 0.0], [0.0, 0.0], [16.0, 0.0]];

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn offset(o: [f32; 2], r: [f32; 4]) -> [f32; 4] {
    [o[0] + r[0], o[1] + r[1], r[2], r[3]]
}

fn value(data: &[i32], slot: usize) -> i32 {
    data.get(slot).copied().unwrap_or(0)
}

fn plain_layout(size: [f32; 2]) -> MenuScreenLayout {
    MenuScreenLayout { width: size[0], height: size[1], slots: Vec::new(), inventory_x: 0.0, inventory_y: 0.0, own_labels: true, own_background: true, ..MenuScreenLayout::default() }
}

fn crafter_item(host: &dyn ClientHost) -> Option<ItemKey> {
    Identifier::parse(CRAFTER).ok().and_then(|id| host.item_key(&id))
}

// ---- The crafter screen

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 219.0;
const INVENTORY: [f32; 2] = [8.0, 137.0];
const BACKGROUND: &str = "advanced_ae:gui/quantum_crafter";
/// The invalid alert's sprite in the background texture.
const ALERT_SPRITE: [f32; 4] = [182.0, 0.0, 18.0, 18.0];
const ALERT: [f32; 4] = [150.0, 3.0, 18.0, 18.0];
const OUTPUTS: usize = PATTERN_SLOTS;
const UPGRADES: usize = OUTPUTS + OUTPUT_SLOTS;
const UPGRADE_SLOTS: usize = 5;
/// Menu slots of the crafter itself; the player's follow.
const SLOTS: usize = UPGRADES + UPGRADE_SLOTS;
const PLAYER_SLOTS: usize = 36;
const COLUMNS: usize = 9;
const INVALID_TINT: u32 = 0x80FF_3030;
const HOVER_TINT: u32 = 0x40FF_FFFF;

fn pattern_slot(i: usize) -> [f32; 2] {
    [8.0 + 18.0 * i as f32, 42.0]
}

fn config_button(i: usize) -> [f32; 4] {
    [9.0 + 18.0 * i as f32, 24.0, 16.0, 16.0]
}

fn toggle_button(i: usize) -> [f32; 4] {
    [10.0 + 18.0 * i as f32, 61.0, 14.0, 14.0]
}

/// Menu order: the 9 patterns, the 18 outputs, the 5 upgrades, then the player's three rows and the hotbar.
fn slot_position(slot: usize) -> [f32; 2] {
    let grid = |i: usize, columns: usize, [x, y]: [f32; 2]| [x + 18.0 * (i % columns) as f32, y + 18.0 * (i / columns) as f32];
    if slot < OUTPUTS {
        pattern_slot(slot)
    } else if slot < UPGRADES {
        grid(slot - OUTPUTS, COLUMNS, [8.0, 87.0])
    } else if slot < SLOTS {
        grid(slot - UPGRADES, 1, [WIDTH + 10.0, 8.0])
    } else {
        let i = slot - SLOTS;
        let [x, y] = grid(i, COLUMNS, INVENTORY);
        if i < 27 { [x, y] } else { [x, y + 4.0] }
    }
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: (0..SLOTS).map(|i| Some(ScreenSlot { position: slot_position(i), ..ScreenSlot::default() })).collect(),
        inventory_x: INVENTORY[0],
        inventory_y: INVENTORY[1],
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn enabled(data: &[i32], slot: usize) -> bool {
    value(data, D_ENABLED) & (1 << slot) != 0
}

fn invalid(data: &[i32], slot: usize) -> bool {
    value(data, D_INVALID) & (1 << slot) != 0
}

fn any_invalid(data: &[i32]) -> bool {
    (0..PATTERN_SLOTS).any(|i| invalid(data, i))
}

fn me_export(data: &[i32]) -> bool {
    value(data, D_FLAGS) & FLAG_ME_EXPORT != 0
}

fn show_on_terminal(data: &[i32]) -> bool {
    value(data, D_FLAGS) & FLAG_SHOW_ON_TERMINAL != 0
}

fn has_redstone_card(data: &[i32]) -> bool {
    value(data, D_FLAGS) & FLAG_REDSTONE_CARD != 0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tool {
    Redstone,
    MeExport,
    Show,
    Sides,
}

/// The toolbar's buttons top to bottom: redstone needs its card, the sides only matter when output stays outside the network.
fn tools(data: &[i32]) -> Vec<Tool> {
    let mut tools = Vec::with_capacity(4);
    if has_redstone_card(data) {
        tools.push(Tool::Redstone);
    }
    tools.extend([Tool::MeExport, Tool::Show]);
    if !me_export(data) {
        tools.push(Tool::Sides);
    }
    tools
}

fn tool_button(n: usize) -> [f32; 4] {
    [-18.0, 8.0 + 20.0 * n as f32, 16.0, 16.0]
}

fn tool_at(data: &[i32], at: [f32; 2]) -> Option<Tool> {
    tools(data).into_iter().enumerate().find_map(|(n, tool)| inside(at, tool_button(n)).then_some(tool))
}

fn tool_icon(data: &[i32], tool: Tool) -> (&'static str, [f32; 2]) {
    match tool {
        Tool::Redstone => (AE2_ICONS, REDSTONE_ICONS[value(data, D_REDSTONE).clamp(0, 2) as usize]),
        Tool::MeExport => (AE2_ICONS, if me_export(data) { [128.0, 96.0] } else { [112.0, 96.0] }),
        Tool::Show => (AE2_ICONS, if show_on_terminal(data) { [80.0, 80.0] } else { [64.0, 80.0] }),
        Tool::Sides => (ICONS, [DIRECTION_OUTPUT[0], DIRECTION_OUTPUT[1]]),
    }
}

/// The directional-output panel (upstream `OutputDirectionScreen`'s places), drawn over the crafter's centre.
mod sides {
    use super::*;

    pub(super) const PANEL: [f32; 4] = [48.0, 56.0, 79.0, 78.0];
    pub(super) const BACK_BUTTON: [f32; 4] = [PANEL[0] + 59.0, PANEL[1] + 4.0, 16.0, 16.0];
    pub(super) const CLEAR_BUTTON: [f32; 4] = [PANEL[0] + 12.0, PANEL[1] + 51.0, 8.0, 8.0];
    /// Each side's button within the panel, in `RELATIVE` order; FRONT is the centre.
    const PLACES: [[f32; 2]; RELATIVE.len()] = [[27.0, 26.0], [47.0, 46.0], [27.0, 6.0], [27.0, 46.0], [47.0, 26.0], [7.0, 26.0]];
    const ALLOWED: u32 = 0xA000_C000;

    #[derive(Debug, PartialEq, Eq)]
    pub(super) enum Press {
        Send(i32),
        Back,
        Blank,
    }

    pub(super) fn button(side: usize) -> [f32; 4] {
        [PANEL[0] + PLACES[side][0], PANEL[1] + PLACES[side][1], 18.0, 18.0]
    }

    fn side_at(at: [f32; 2]) -> Option<usize> {
        (0..RELATIVE.len()).find(|&i| inside(at, button(i)))
    }

    pub(super) fn allowed(data: &[i32], side: usize) -> bool {
        value(data, D_SIDES) & (1 << side) != 0
    }

    /// Whether the panel hides any of the 18×18 slot around the item at `at`.
    pub(super) fn covers([x, y]: [f32; 2]) -> bool {
        x - 1.0 < PANEL[0] + PANEL[2] && x + 17.0 > PANEL[0] && y - 1.0 < PANEL[1] + PANEL[3] && y + 17.0 > PANEL[1]
    }

    /// What a press at `at` does; None outside the panel.
    pub(super) fn press(at: [f32; 2]) -> Option<Press> {
        if !inside(at, PANEL) {
            return None;
        }
        Some(if let Some(side) = side_at(at) {
            Press::Send(BTN_SIDE + side as i32)
        } else if inside(at, CLEAR_BUTTON) {
            Press::Send(BTN_CLEAR_SIDES)
        } else if inside(at, BACK_BUTTON) {
            Press::Back
        } else {
            Press::Blank
        })
    }

    pub(super) fn side_name(side: usize) -> String {
        let (first, rest) = RELATIVE[side].split_at(1);
        format!("{first}{}", rest.to_ascii_lowercase())
    }

    pub(super) fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2]) {
        d.gui_nine_slice("recipe_book/overlay_recipe", offset(o, PANEL), 0xFFFF_FFFF);
        for side in 0..RELATIVE.len() {
            let [x, y, w, h] = offset(o, button(side));
            d.sprite(AE2_ICONS, BUTTON_FRAME, [x, y, w, h], None);
            if allowed(data, side) {
                d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], ALLOWED);
            }
        }
        d.sprite(AE2_ICONS, BUTTON_FRAME, offset(o, BACK_BUTTON), None);
        d.sprite(ICONS, CLEAR_SMALL, offset(o, CLEAR_BUTTON), None);
        if let Some(crafter) = crafter_item(host) {
            for [x, y, w, h] in [button(0), BACK_BUTTON] {
                d.item(crafter, [o[0] + x + (w - 12.0) / 2.0, o[1] + y + (h - 12.0) / 2.0], 12.0);
            }
        }
    }

    pub(super) fn tooltip(host: &dyn ClientHost, at: [f32; 2]) -> Vec<String> {
        if let Some(side) = side_at(at) {
            return vec![side_name(side)];
        }
        if inside(at, CLEAR_BUTTON) {
            let hint = translate(host, "gui.tooltips.ae2addonlib.ClearSidesButtonHint", "Disable output from all sides of the machine.");
            return vec![translate(host, "gui.tooltips.ae2addonlib.ClearButton", "Clear"), format!("§7{hint}")];
        }
        if inside(at, BACK_BUTTON) {
            return vec![translate(host, "gui.advanced_ae.QuantumCrafter", "Quantum Crafter")];
        }
        Vec::new()
    }
}

/// The side panel only exists while output leaves the network, and stays closed once that stopped.
fn panel_open(open: &AtomicBool, data: &[i32]) -> bool {
    if me_export(data) {
        open.store(false, Ordering::Relaxed);
    }
    open.load(Ordering::Relaxed)
}

// Items draw over the screen and a slot takes its own presses, so the slots under the panel are hidden.
fn show_slots(host: &dyn ClientHost, panel: bool) {
    for slot in 0..SLOTS + PLAYER_SLOTS {
        let at = slot_position(slot);
        if !sides::covers(at) {
            continue;
        }
        if host.set_screen_slot(CRAFTER_MENU, slot, (!panel).then_some(at)).is_err() {
            return;
        }
    }
}

fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, data: &[i32], o: [f32; 2], at: [f32; 2], panel: bool) {
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite(BACKGROUND, [0.0, 0.0, WIDTH, HEIGHT], offset(o, [0.0, 0.0, WIDTH, HEIGHT]), None);
    d.text(&translate(host, "gui.advanced_ae.QuantumCrafter", "Quantum Crafter"), point([8.0, 6.0]), TEXT, false);
    d.text(&translate(host, "gui.advanced_ae.OutputInventory", "Output"), point([8.0, 77.0]), TEXT, false);
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, 126.0]), TEXT, false);
    side_panel(d, o, WIDTH, UPGRADE_SLOTS);
    for slot in UPGRADES..SLOTS {
        let [x, y] = slot_position(slot);
        d.sprite(AE2_ICONS, UPGRADE_ICON, offset(o, [x, y, 16.0, 16.0]), Some(0x66FF_FFFF));
    }
    for i in 0..PATTERN_SLOTS {
        let [x, y] = pattern_slot(i);
        d.sprite(AE2_ICONS, PATTERN_ICON, offset(o, [x, y, 16.0, 16.0]), Some(0x60FF_FFFF));
        if invalid(data, i) {
            d.fill(offset(o, [x, y, 16.0, 16.0]), INVALID_TINT);
        }
        let button = offset(o, config_button(i));
        d.sprite(AE2_ICONS, BUTTON_FRAME, button, None);
        let star = d.text_width("*");
        d.text("*", [button[0] + (button[2] - star) / 2.0, button[1] + 4.0], TEXT, false);
        let hover = inside(at, toggle_button(i));
        let [bx, by, bw, bh] = offset(o, toggle_button(i));
        d.sprite(CHECKBOX, [if hover { 14.0 } else { 0.0 }, if enabled(data, i) { 14.0 } else { 0.0 }, bw, bh], [bx, by, bw, bh], None);
    }
    if any_invalid(data) {
        d.sprite(BACKGROUND, ALERT_SPRITE, offset(o, ALERT), None);
    }
    for (n, tool) in tools(data).into_iter().enumerate() {
        let (sheet, icon) = tool_icon(data, tool);
        let to = offset(o, tool_button(n));
        d.sprite(AE2_ICONS, BUTTON_FRAME, to, None);
        d.sprite(sheet, [icon[0], icon[1], 16.0, 16.0], to, None);
    }
    if panel {
        sides::draw(host, d, data, o);
    } else if let Some(i) = (0..PATTERN_SLOTS).find(|&i| inside(at, [pattern_slot(i)[0], pattern_slot(i)[1], 16.0, 16.0])) {
        d.fill(offset(o, [pattern_slot(i)[0], pattern_slot(i)[1], 16.0, 16.0]), HOVER_TINT);
    }
}

fn click(data: &[i32], at: [f32; 2], open: &AtomicBool) -> Option<i32> {
    let panel = panel_open(open, data);
    if let Some(press) = sides::press(at).filter(|_| panel) {
        return Some(match press {
            sides::Press::Send(id) => id,
            sides::Press::Back => {
                open.store(false, Ordering::Relaxed);
                CLIENT_ONLY
            }
            sides::Press::Blank => CLIENT_ONLY,
        });
    }
    if let Some(tool) = tool_at(data, at) {
        return Some(match tool {
            Tool::Redstone => BTN_REDSTONE,
            Tool::MeExport => BTN_ME_EXPORT,
            Tool::Show => BTN_SHOW,
            Tool::Sides => {
                open.store(!panel, Ordering::Relaxed);
                CLIENT_ONLY
            }
        });
    }
    (0..PATTERN_SLOTS).find_map(|i| {
        if inside(at, config_button(i)) {
            Some(BTN_CONFIG + i as i32)
        } else {
            inside(at, toggle_button(i)).then_some(BTN_TOGGLE + i as i32)
        }
    })
}

fn tooltip(host: &dyn ClientHost, data: &[i32], at: [f32; 2], panel: bool) -> Vec<String> {
    let t = |key: &str, fallback: &str| translate(host, key, fallback);
    if panel && sides::press(at).is_some() {
        return sides::tooltip(host, at);
    }
    if let Some(tool) = tool_at(data, at) {
        return match tool {
            Tool::Redstone => {
                let mode = match value(data, D_REDSTONE) {
                    1 => t("gui.tooltips.ae2.ActiveWithoutSignal", "Active without signal"),
                    2 => t("gui.tooltips.ae2.ActiveWithSignal", "Active with signal"),
                    _ => t("gui.tooltips.ae2.AlwaysActive", "Always active"),
                };
                vec![t("gui.tooltips.ae2.RedstoneMode", "Redstone Mode"), format!("§7{mode}")]
            }
            Tool::MeExport => {
                let state = if me_export(data) {
                    t("gui.tooltips.advanced_ae.MeExportOn", "Produced items will be exported to the ME System.")
                } else {
                    t("gui.tooltips.advanced_ae.MeExportOff", "Produces items will be exported to allowed nearby containers")
                };
                vec![t("gui.tooltips.advanced_ae.MeExport", "ME Export"), format!("§7{state}")]
            }
            Tool::Show => {
                let state = if show_on_terminal(data) {
                    t("gui.tooltips.advanced_ae.ShowOnCrafterTerminal", "Show on Quantum Crafter Terminal")
                } else {
                    t("gui.tooltips.advanced_ae.HideOnCrafterTerminal", "Hide on Quantum Crafter Terminal")
                };
                vec![t("gui.tooltips.advanced_ae.CrafterTerminalSetting", "Quantum Crafter Terminal"), format!("§7{state}")]
            }
            Tool::Sides => {
                let hint = t("gui.tooltips.ae2addonlib.DirectionalOutputHint", "Configure which directions are allowed for output auto-export");
                vec![t("gui.tooltips.ae2addonlib.DirectionalOutput", "Directional Output"), format!("§7{hint}")]
            }
        };
    }
    if any_invalid(data) && inside(at, ALERT) {
        return invalid_lines(host);
    }
    for i in 0..PATTERN_SLOTS {
        if inside(at, config_button(i)) {
            return vec![t("gui.tooltips.advanced_ae.ConfigurePatternButton", "Configure Pattern")];
        }
        if inside(at, toggle_button(i)) {
            let state = if enabled(data, i) { t("gui.tooltips.advanced_ae.Enabled", "Enabled") } else { t("gui.tooltips.advanced_ae.Disabled", "Disabled") };
            return vec![t("gui.tooltips.advanced_ae.EnablePatternButton", "Enabled/Disable"), format!("§7{state}")];
        }
    }
    Vec::new()
}

fn invalid_lines(host: &dyn ClientHost) -> Vec<String> {
    let details = translate(
        host,
        "gui.tooltips.advanced_ae.InvalidPatternDetails",
        "Invalid Pattern detected and highlighted. Recipes that consume durability are not supported.",
    );
    vec![format!("§c{}", translate(host, "gui.tooltips.advanced_ae.InvalidPattern", "Invalid Pattern")), format!("§7{details}")]
}

fn own_lines(lines: &mut Vec<(Text, u32)>, own: Vec<String>) {
    lines.extend(own.into_iter().map(|l| (Text::literal(l), u32::MAX)));
}

fn menu_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    let open = Arc::new(AtomicBool::new(false));
    let (on_draw, on_click, on_tooltip) = (open.clone(), open.clone(), open);
    Some(
        MenuScreen::new(layout())
            .with_draw(move |host, frame, d| {
                let panel = panel_open(&on_draw, frame.data);
                show_slots(host, panel);
                draw(host, d, frame.data, frame.origin, frame.at, panel);
            })
            .with_click(move |_host, frame, _right| click(frame.data, frame.at, &on_click))
            .with_tooltip(move |host, frame, slot, lines| {
                let panel = panel_open(&on_tooltip, frame.data);
                // A filled slot arrives with its item's lines, which stay as they are.
                let pattern = slot.map(|s| s as usize).filter(|s| *s < PATTERN_SLOTS);
                if !lines.is_empty() {
                    if pattern.is_some_and(|s| invalid(frame.data, s)) {
                        own_lines(lines, invalid_lines(host));
                    }
                } else if pattern.is_some() && !panel {
                    own_lines(lines, vec![translate(host, "gui.advanced_ae.PatternInventory", "Pattern Input")]);
                } else {
                    own_lines(lines, tooltip(host, frame.data, frame.at, panel));
                }
            }),
    )
}

// ---- The pattern config screen

const CFG_SIZE: [f32; 2] = [176.0, 141.0];
const CFG_BACKGROUND: &str = "advanced_ae:gui/pattern_config";
const CFG_BACK: [f32; 4] = [153.0, 3.0, 16.0, 16.0];
const LIST_TOP: f32 = 22.0;
const ROW_HEIGHT: f32 = 20.0;
const VISIBLE_ROWS: usize = 4;
const TRACK: [f32; 4] = [10.0, 26.0, 7.0, 76.0];
const FIELD_X: f32 = 108.0;
const FIELD_WIDTH: f32 = 56.0;
const NAME_X: f32 = 40.0;
const OUTPUT_TOP: f32 = 109.0;
const FIELD_BORDER: u32 = 0xFFA0_A0A0;
const FIELD_BORDER_FOCUS: u32 = 0xFFFF_FFFF;
const FIELD_FILL: u32 = 0xFF00_0000;
const HANDLE: u32 = 0xFFC6_C6C6;

fn clamp_scroll(scroll: usize, rows: usize) -> usize {
    scroll.min(rows.saturating_sub(VISIBLE_ROWS))
}

fn row_top(row: usize) -> f32 {
    LIST_TOP + ROW_HEIGHT * row as f32
}

/// The field's box when it is on screen.
fn field_rect(field: Field, scroll: usize) -> Option<[f32; 4]> {
    match field {
        Field::Keep(i) => {
            let row = i.checked_sub(scroll).filter(|r| *r < VISIBLE_ROWS)?;
            Some([FIELD_X, row_top(row) + 2.0, FIELD_WIDTH, 16.0])
        }
        Field::Limit => Some([FIELD_X, OUTPUT_TOP + 2.0, FIELD_WIDTH, 16.0]),
    }
}

fn field_at(rows: usize, scroll: usize, at: [f32; 2]) -> Option<Field> {
    (scroll..rows.min(scroll + VISIBLE_ROWS))
        .map(Field::Keep)
        .chain([Field::Limit])
        .find(|f| field_rect(*f, scroll).is_some_and(|r| inside(at, r)))
}

fn config_click(ui: &mut Ui, at: [f32; 2]) -> Option<i32> {
    if inside(at, CFG_BACK) {
        ui.focus = None;
        return Some(BTN_BACK);
    }
    match field_at(ui.rows.inputs.len(), ui.scroll, at) {
        Some(field) => {
            ui.focus(field);
            Some(CLIENT_ONLY)
        }
        None => {
            ui.focus = None;
            None
        }
    }
}

fn field_text(ui: &Ui, field: Field) -> String {
    if ui.focus == Some(field) { format!("{}_", ui.typed) } else { ui.value(field).to_string() }
}

fn draw_field(d: &mut dyn DrawContext, o: [f32; 2], ui: &Ui, field: Field) {
    let Some(rect) = field_rect(field, ui.scroll) else { return };
    let [x, y, w, h] = offset(o, rect);
    let focused = ui.focus == Some(field);
    d.fill([x, y, w, h], if focused { FIELD_BORDER_FOCUS } else { FIELD_BORDER });
    d.fill([x + 1.0, y + 1.0, w - 2.0, h - 2.0], FIELD_FILL);
    let text = fit_text(d, &field_text(ui, field), w - 6.0);
    d.text(&text, [x + 3.0, y + 4.0], 0xFFE0_E0E0, false);
}

fn draw_row(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], top: f32, key: &AeKey) {
    draw_key(host, d, key, [o[0] + 20.0, o[1] + top + 2.0], None);
    let name = fit_text(d, &key_name(host, key), FIELD_X - NAME_X - 4.0);
    d.text(&name, [o[0] + NAME_X, o[1] + top + 6.0], TEXT, false);
}

fn draw_config(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], ui: &Ui) {
    d.sprite(CFG_BACKGROUND, [0.0, 0.0, CFG_SIZE[0], CFG_SIZE[1]], offset(o, [0.0, 0.0, CFG_SIZE[0], CFG_SIZE[1]]), None);
    d.text(&translate(host, "gui.advanced_ae.QuantumCrafterPatternConfig", "Pattern Configuration"), [o[0] + 8.0, o[1] + 7.0], TEXT, false);
    d.sprite(AE2_ICONS, BUTTON_FRAME, offset(o, CFG_BACK), None);
    if let Some(crafter) = crafter_item(host) {
        d.item(crafter, [o[0] + CFG_BACK[0] + 2.0, o[1] + CFG_BACK[1] + 2.0], 12.0);
    }
    let total = ui.rows.inputs.len();
    let scroll = clamp_scroll(ui.scroll, total);
    for (row, (key, _)) in ui.rows.inputs.iter().enumerate().skip(scroll).take(VISIBLE_ROWS) {
        draw_row(host, d, o, row_top(row - scroll), key);
        draw_field(d, o, ui, Field::Keep(row));
    }
    if total > VISIBLE_ROWS {
        let [x, y, w, h] = TRACK;
        let handle = h * VISIBLE_ROWS as f32 / total as f32;
        let span = (total - VISIBLE_ROWS) as f32;
        d.fill([o[0] + x, o[1] + y + (h - handle) * scroll as f32 / span, w, handle], HANDLE);
    }
    if let Some(key) = &ui.rows.output {
        draw_row(host, d, o, OUTPUT_TOP, key);
        draw_field(d, o, ui, Field::Limit);
    }
}

fn config_tooltip(host: &dyn ClientHost, ui: &Ui, at: [f32; 2]) -> Vec<String> {
    let t = |key: &str, fallback: &str| translate(host, key, fallback);
    if inside(at, CFG_BACK) {
        return vec![t("gui.advanced_ae.QuantumCrafter", "Quantum Crafter")];
    }
    let hint = match field_at(ui.rows.inputs.len(), clamp_scroll(ui.scroll, ui.rows.inputs.len()), at) {
        Some(Field::Keep(_)) => t("gui.tooltips.advanced_ae.NumberTextFieldInputHint", "Confirm the input using the %s key."),
        Some(Field::Limit) => t("gui.tooltips.advanced_ae.NumberTextFieldOutputHint", "Confirm the input using the %s key.\nSetting the value to 0 removes the limit."),
        None => return Vec::new(),
    };
    hint.replacen("%s", "Enter", 1).split('\n').map(str::to_owned).collect()
}

fn config_screen(_host: &dyn ClientHost, _open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    with_ui(|u| {
        u.scroll = 0;
        u.focus = None;
        u.typed.clear();
    });
    Some(
        MenuScreen::new(plain_layout(CFG_SIZE))
            .with_draw(|host, frame, d| with_ui(|u| {
                u.scroll = clamp_scroll(u.scroll, u.rows.inputs.len());
                draw_config(host, d, frame.origin, u);
            }))
            .with_click(|_host, frame, _right| with_ui(|u| config_click(u, frame.at)))
            .with_tooltip(|host, frame, _slot, lines| {
                if lines.is_empty() {
                    let own = with_ui(|u| config_tooltip(host, u, frame.at));
                    own_lines(lines, own);
                }
            }),
    )
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let screens: [(&'static str, fn(&dyn ClientHost, MenuScreenOpen<'_>) -> Option<MenuScreen>); 2] = [(CRAFTER_MENU, menu_screen), (PATTERN_CONFIG_MENU, config_screen)];
    for (menu, factory) in screens {
        if let Err(e) = r.register_menu_screen(menu, Arc::new(factory)) {
            panic!("advanced_ae: register_menu_screen {menu}: {e}");
        }
    }
    register_screen_input(PATTERN_CONFIG_MENU, on_key, on_char, None);
    register_screen_scroll(PATTERN_CONFIG_MENU, on_scroll);
    let mut payloads = r.payload_handlers();
    let mut reg = payloads.registrar(crate::api::menu::PROTOCOL);
    reg.play_to_client(PayloadId(NET_ROWS.into()), Some(Arc::new(FromServer)));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn centre(r: [f32; 4]) -> [f32; 2] {
        [r[0] + r[2] / 2.0, r[1] + r[3] / 2.0]
    }

    fn data(enabled: i32, invalid: i32, flags: i32) -> [i32; DATA_SLOTS] {
        let mut data = [0; DATA_SLOTS];
        data[D_ENABLED] = enabled;
        data[D_INVALID] = invalid;
        data[D_FLAGS] = flags;
        data
    }

    fn stick() -> AeKey {
        AeKey::item("minecraft:stick", "", 0, 0)
    }

    fn planks() -> AeKey {
        AeKey::item("minecraft:oak_planks", "", 0, 0)
    }

    fn rows(slot: usize) -> Rows {
        Rows { slot, limit: 100, output: Some(stick()), inputs: vec![(planks(), 32), (stick(), 0)] }
    }

    /// Serialises the tests that use the client's one `UI`.
    static GUARD: Mutex<()> = Mutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        GUARD.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn the_layout_has_the_crafters_slots_on_the_texture() {
        let layout = layout();
        assert_eq!((layout.width, layout.height), (176.0, 219.0));
        assert_eq!((layout.inventory_x, layout.inventory_y), (8.0, 137.0));
        assert_eq!(layout.slots.len(), 32);
        let at = |i: usize| layout.slots[i].as_ref().unwrap().position;
        assert_eq!(at(0), [8.0, 42.0]);
        assert_eq!(at(8), [152.0, 42.0]);
        assert_eq!(at(OUTPUTS), [8.0, 87.0]);
        assert_eq!(at(OUTPUTS + 9), [8.0, 105.0]);
        assert_eq!(at(UPGRADES - 1), [152.0, 105.0]);
        assert_eq!(at(UPGRADES), [186.0, 8.0]);
        assert_eq!(at(SLOTS - 1), [186.0, 80.0]);
        assert_eq!(slot_position(SLOTS), [8.0, 137.0]);
        assert_eq!(slot_position(SLOTS + 27), [8.0, 195.0]);
    }

    #[test]
    fn the_slot_counts_match_the_menu_json() {
        assert_eq!((PATTERN_SLOTS, OUTPUT_SLOTS, UPGRADE_SLOTS, SLOTS), (9, 18, 5, 32));
        assert_eq!(DATA_SLOTS, 6);
        let menu = include_str!("../../../../data/advanced_ae/sunrise/menu/quantum_crafter.json");
        assert!(menu.contains("\"slots\": 32") && menu.contains("\"data_slots\": 6"));
        let config = include_str!("../../../../data/advanced_ae/sunrise/menu/quantum_crafter_pattern_config.json");
        assert!(config.contains("\"slots\": 0"));
    }

    #[test]
    fn no_two_slots_overlap() {
        let all: Vec<[f32; 2]> = (0..SLOTS + PLAYER_SLOTS).map(slot_position).collect();
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!((a[0] - b[0]).abs() >= 18.0 || (a[1] - b[1]).abs() >= 18.0, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn the_per_pattern_buttons_sit_in_the_free_bands_around_their_slot() {
        for i in 0..PATTERN_SLOTS {
            let [sx, sy] = pattern_slot(i);
            for r in [config_button(i), toggle_button(i)] {
                assert!(r[0] >= sx - 1.0 && r[0] + r[2] <= sx + 17.0, "{r:?} leaves slot {i}'s column");
            }
            assert!(config_button(i)[1] + config_button(i)[3] <= sy - 1.0);
            assert!(toggle_button(i)[1] >= sy + 17.0 && toggle_button(i)[1] + toggle_button(i)[3] <= 76.0);
        }
        let (a, b) = (config_button(0), config_button(1));
        assert!(a[0] + a[2] <= b[0], "neighbouring config buttons overlap");
    }

    #[test]
    fn config_and_toggle_presses_name_their_pattern() {
        let open = AtomicBool::new(false);
        let d = data(0, 0, FLAG_ME_EXPORT);
        for i in 0..PATTERN_SLOTS {
            assert_eq!(click(&d, centre(config_button(i)), &open), Some(BTN_CONFIG + i as i32));
            assert_eq!(click(&d, centre(toggle_button(i)), &open), Some(BTN_TOGGLE + i as i32));
        }
        assert_eq!(click(&d, [4.0, 4.0], &open), None);
        assert_eq!(click(&d, [pattern_slot(0)[0] + 8.0, 50.0], &open), None);
    }

    #[test]
    fn the_enable_bits_and_alert_follow_the_masks() {
        let d = data(0b1_0000_0101, 0b10, 0);
        let on: Vec<usize> = (0..PATTERN_SLOTS).filter(|&i| enabled(&d, i)).collect();
        assert_eq!(on, [0, 2, 8]);
        assert!(invalid(&d, 1) && !invalid(&d, 0));
        assert!(any_invalid(&d));
        assert!(!any_invalid(&data(0b1, 0, 0)));
    }

    #[test]
    fn the_toolbar_follows_the_cards_and_the_export_mode() {
        let names = |flags| tools(&data(0, 0, flags));
        assert_eq!(names(FLAG_ME_EXPORT), [Tool::MeExport, Tool::Show]);
        assert_eq!(names(0), [Tool::MeExport, Tool::Show, Tool::Sides]);
        assert_eq!(names(FLAG_REDSTONE_CARD), [Tool::Redstone, Tool::MeExport, Tool::Show, Tool::Sides]);
        let open = AtomicBool::new(false);
        let with_card = data(0, 0, FLAG_ME_EXPORT | FLAG_REDSTONE_CARD);
        assert_eq!(click(&with_card, centre(tool_button(0)), &open), Some(BTN_REDSTONE));
        assert_eq!(click(&with_card, centre(tool_button(1)), &open), Some(BTN_ME_EXPORT));
        assert_eq!(click(&with_card, centre(tool_button(2)), &open), Some(BTN_SHOW));
        assert_eq!(click(&with_card, centre(tool_button(3)), &open), None);
        let plain = data(0, 0, FLAG_ME_EXPORT);
        assert_eq!(click(&plain, centre(tool_button(0)), &open), Some(BTN_ME_EXPORT));
        assert_eq!(click(&plain, centre(tool_button(1)), &open), Some(BTN_SHOW));
    }

    #[test]
    fn the_toolbar_icons_follow_the_settings() {
        let d = |flags, redstone| {
            let mut d = data(0, 0, flags);
            d[D_REDSTONE] = redstone;
            d
        };
        assert_eq!(tool_icon(&d(0, 0), Tool::Redstone).1, [48.0, 0.0]);
        assert_eq!(tool_icon(&d(0, 1), Tool::Redstone).1, [0.0, 0.0]);
        assert_eq!(tool_icon(&d(0, 2), Tool::Redstone).1, [16.0, 0.0]);
        assert_eq!(tool_icon(&d(0, 9), Tool::Redstone).1, [16.0, 0.0]);
        assert_ne!(tool_icon(&d(FLAG_ME_EXPORT, 0), Tool::MeExport), tool_icon(&d(0, 0), Tool::MeExport));
        assert_ne!(tool_icon(&d(FLAG_SHOW_ON_TERMINAL, 0), Tool::Show), tool_icon(&d(0, 0), Tool::Show));
    }

    #[test]
    fn the_side_panel_follows_the_export_mode() {
        let open = AtomicBool::new(false);
        let outside = data(0, 0, 0);
        let front = centre(sides::button(0));
        let button = centre(tool_button(2));
        assert_eq!(click(&outside, front, &open), None);
        assert_eq!(click(&outside, button, &open), Some(CLIENT_ONLY));
        assert!(panel_open(&open, &outside));
        assert_eq!(click(&outside, front, &open), Some(BTN_SIDE));
        assert!(!panel_open(&open, &data(0, 0, FLAG_ME_EXPORT)));
        assert!(!panel_open(&open, &outside));
        click(&outside, button, &open);
        click(&outside, button, &open);
        assert!(!panel_open(&open, &outside));
    }

    #[test]
    fn the_open_panel_takes_the_presses_under_it() {
        let open = AtomicBool::new(true);
        let d = data(0, 0, 0);
        let under_toggle = centre(toggle_button(3));
        assert_eq!(sides::press(under_toggle), Some(sides::Press::Blank));
        assert_eq!(click(&d, under_toggle, &open), Some(CLIENT_ONLY));
        assert_eq!(click(&d, centre(sides::button(4)), &open), Some(BTN_SIDE + 4));
        assert_eq!(click(&d, centre(sides::CLEAR_BUTTON), &open), Some(BTN_CLEAR_SIDES));
        assert_eq!(click(&d, centre(config_button(0)), &open), Some(BTN_CONFIG));
        assert_eq!(click(&d, centre(sides::BACK_BUTTON), &open), Some(CLIENT_ONLY));
        assert!(!open.load(Ordering::Relaxed));
    }

    #[test]
    fn the_panel_covers_the_slots_it_is_drawn_under() {
        assert!(sides::covers(pattern_slot(4)));
        assert!(sides::covers(slot_position(OUTPUTS + 5)));
        assert!(!sides::covers(pattern_slot(0)));
        assert!(!sides::covers(pattern_slot(8)));
        assert!(!sides::covers(slot_position(SLOTS + 9)));
        assert!(!sides::covers(slot_position(UPGRADES)));
    }

    #[test]
    fn side_buttons_are_lit_by_their_own_bit_and_do_not_overlap() {
        let mut d = data(0, 0, 0);
        d[D_SIDES] = 0b10_0001;
        let lit: Vec<String> = (0..RELATIVE.len()).filter(|&i| sides::allowed(&d, i)).map(sides::side_name).collect();
        assert_eq!(lit, ["Front", "Right"]);
        let all: Vec<[f32; 4]> = (0..RELATIVE.len()).map(sides::button).chain([sides::BACK_BUTTON, sides::CLEAR_BUTTON]).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(a[0] >= sides::PANEL[0] && a[0] + a[2] <= sides::PANEL[0] + sides::PANEL[2], "{a:?} leaves the panel");
            assert!(a[1] >= sides::PANEL[1] && a[1] + a[3] <= sides::PANEL[1] + sides::PANEL[3], "{a:?} leaves the panel");
            for b in &all[i + 1..] {
                let apart = a[0] + a[2] <= b[0] || b[0] + b[2] <= a[0] || a[1] + a[3] <= b[1] || b[1] + b[3] <= a[1];
                assert!(apart, "{a:?} overlaps {b:?}");
            }
        }
    }

    #[test]
    fn the_button_ids_are_distinct() {
        let mut ids: Vec<i32> = (0..PATTERN_SLOTS as i32).flat_map(|i| [BTN_TOGGLE + i, BTN_CONFIG + i]).collect();
        ids.extend((0..RELATIVE.len() as i32).map(|i| BTN_SIDE + i));
        ids.extend([BTN_BACK, BTN_ME_EXPORT, BTN_SHOW, BTN_REDSTONE, BTN_CLEAR_SIDES]);
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), ids.len());
        assert!(ids.iter().all(|id| *id >= 0));
    }

    #[test]
    fn rows_survive_the_wire() {
        let full = rows(3);
        assert_eq!(decode_rows(&encode_rows(&full)), Some(full));
        let empty = Rows { slot: 8, limit: 0, output: None, inputs: Vec::new() };
        assert_eq!(decode_rows(&encode_rows(&empty)), Some(empty));
        for bad in ["", "9\t0\t-", "0\t-1\t-", "0\t0", "0\t0\t-\t1", "0\t0\t-\nx\tminecraft:stick|0|0|", "0\t0\t-\n1"] {
            assert_eq!(decode_rows(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn edits_survive_the_wire() {
        for edit in [Edit::Keep { slot: 2, input: 4, amount: 1024 }, Edit::Limit { slot: 8, amount: 0 }] {
            assert_eq!(decode_edit(&encode_edit(&edit)), Some(edit));
        }
        assert_eq!(encode_edit(&Edit::Keep { slot: 1, input: 0, amount: 32 }), "keep\t1\t0\t32");
        assert_eq!(encode_edit(&Edit::Limit { slot: 1, amount: 100 }), "limit\t1\t100");
        for bad in ["", "keep", "keep\t9\t0\t1", "keep\t0\t0\t-1", "keep\t0\t0\t1\t2", "limit\t0", "limit\t0\tx", "stock\t0\t1"] {
            assert_eq!(decode_edit(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_number_field_takes_digits_and_confirms_with_enter() {
        let mut ui = Ui { rows: rows(2), ..Ui::default() };
        assert!(!ui.typed('5'));
        assert_eq!(ui.key("key.keyboard.enter"), (false, None));
        ui.focus(Field::Keep(0));
        assert_eq!(ui.typed, "32");
        assert!(ui.typed('x'));
        assert_eq!(ui.typed, "32");
        assert_eq!(ui.key("key.keyboard.backspace"), (true, None));
        assert!(ui.typed('7'));
        assert!(ui.typed('0'));
        assert_eq!(ui.key("key.keyboard.enter"), (true, Some(Edit::Keep { slot: 2, input: 0, amount: 370 })));
        assert_eq!(ui.rows.inputs[0].1, 370);
        assert_eq!(ui.focus, None);
        ui.focus(Field::Limit);
        for _ in 0..4 {
            ui.key("key.keyboard.backspace");
        }
        assert_eq!(ui.key("key.keyboard.keypad.enter"), (true, Some(Edit::Limit { slot: 2, amount: 0 })));
        assert_eq!(ui.rows.limit, 0);
    }

    #[test]
    fn the_first_digit_replaces_the_old_value_and_backspace_edits_it() {
        let mut ui = Ui { rows: rows(0), ..Ui::default() };
        ui.focus(Field::Limit);
        assert_eq!(field_text(&ui, Field::Limit), "100_");
        ui.typed('5');
        ui.typed('0');
        assert_eq!(ui.typed, "50");
        ui.focus(Field::Limit);
        assert_eq!(ui.typed, "50", "focusing the focused field keeps what was typed");
        ui.key("key.keyboard.escape");
        ui.focus(Field::Limit);
        ui.key("key.keyboard.backspace");
        ui.typed('9');
        assert_eq!(ui.typed, "109");
        assert_eq!(field_text(&Ui { focus: None, ..Ui { rows: rows(0), ..Ui::default() } }, Field::Limit), "100");
    }

    #[test]
    fn escape_drops_the_edit_and_a_field_is_capped_at_15_digits() {
        let mut ui = Ui { rows: rows(0), ..Ui::default() };
        ui.focus(Field::Limit);
        for _ in 0..30 {
            ui.typed('9');
        }
        assert_eq!(ui.typed.len(), MAX_DIGITS);
        assert_eq!(ui.key("key.keyboard.escape"), (true, None));
        assert_eq!(ui.focus, None);
        assert_eq!(ui.rows.limit, 100);
        assert_eq!(ui.key("key.keyboard.escape"), (false, None));
        ui.focus(Field::Limit);
        for _ in 0..30 {
            ui.typed('9');
        }
        let Some(Edit::Limit { amount, .. }) = ui.key("key.keyboard.enter").1 else { panic!("no edit") };
        assert_eq!(amount, 999_999_999_999_999);
    }

    #[test]
    fn the_config_screen_hit_tests_fields_scroll_and_back() {
        let mut ui = Ui { rows: Rows { inputs: (0..6).map(|i| (planks(), i)).collect(), ..rows(1) }, ..Ui::default() };
        let at = |ui: &Ui, f| centre(field_rect(f, ui.scroll).unwrap());
        let press = at(&ui, Field::Keep(2));
        assert_eq!(config_click(&mut ui, press), Some(CLIENT_ONLY));
        assert_eq!(ui.focus, Some(Field::Keep(2)));
        assert_eq!(ui.typed, "2");
        let press = at(&ui, Field::Limit);
        assert_eq!(config_click(&mut ui, press), Some(CLIENT_ONLY));
        assert_eq!(ui.focus, Some(Field::Limit));
        assert_eq!(config_click(&mut ui, [30.0, 60.0]), None);
        assert_eq!(ui.focus, None);
        assert_eq!(field_rect(Field::Keep(4), 0), None);
        ui.scroll = clamp_scroll(9, ui.rows.inputs.len());
        assert_eq!(ui.scroll, 2);
        assert_eq!(field_rect(Field::Keep(1), ui.scroll), None);
        assert_eq!(field_rect(Field::Keep(2), ui.scroll), Some([FIELD_X, LIST_TOP + 2.0, FIELD_WIDTH, 16.0]));
        let press = at(&ui, Field::Keep(5));
        assert_eq!(config_click(&mut ui, press), Some(CLIENT_ONLY));
        assert_eq!(ui.focus, Some(Field::Keep(5)));
        assert_eq!(config_click(&mut ui, centre(CFG_BACK)), Some(BTN_BACK));
        assert_eq!(ui.focus, None);
        assert_eq!(clamp_scroll(3, 3), 0);
    }

    #[test]
    fn the_config_fields_fit_the_texture_panel() {
        for f in (0..VISIBLE_ROWS).map(Field::Keep).chain([Field::Limit]) {
            let r = field_rect(f, 0).unwrap();
            assert!(r[0] + r[2] <= CFG_SIZE[0] - 8.0 && r[1] + r[3] <= CFG_SIZE[1] - 8.0, "{r:?} leaves the panel");
        }
        let last = field_rect(Field::Keep(VISIBLE_ROWS - 1), 0).unwrap();
        assert!(last[1] + last[3] <= 102.0, "the list runs into the footer");
        assert!(field_rect(Field::Limit, 0).unwrap()[1] >= 107.0);
        assert!(CFG_BACK[0] + CFG_BACK[2] <= CFG_SIZE[0] - 4.0 && CFG_BACK[1] + CFG_BACK[3] <= 21.0);
    }

    #[test]
    fn the_rows_payload_feeds_the_screen_state_and_client_forget_clears_it() {
        let _guard = serial();
        client_forget();
        receive_rows(encode_rows(&rows(4)).as_bytes()).expect("decodes");
        assert_eq!(with_ui(|u| u.rows.clone()), rows(4));
        with_ui(|u| {
            u.scroll = 1;
            u.focus = Some(Field::Keep(1));
            u.typed = "12".to_owned();
        });
        let shorter = Rows { inputs: vec![(planks(), 5)], ..rows(4) };
        receive_rows(encode_rows(&shorter).as_bytes()).expect("decodes");
        with_ui(|u| {
            assert_eq!(u.focus, None, "the focused row is gone");
            assert_eq!(u.scroll, 0);
        });
        assert!(receive_rows(b"garbage").is_err());
        assert!(receive_rows(&[0xFF]).is_err());
        assert_eq!(with_ui(|u| u.rows.clone()), shorter);
        with_ui(|u| {
            u.scroll = 2;
            u.focus = Some(Field::Limit);
            u.typed = "7".to_owned();
        });
        client_forget();
        with_ui(|u| {
            assert_eq!(u.rows, Rows::default());
            assert_eq!((u.scroll, u.focus, u.typed.as_str()), (0, None, ""));
        });
    }

    #[test]
    fn the_wheel_and_keys_act_only_on_the_config_screen_state() {
        let _guard = serial();
        client_forget();
        let many = Rows { inputs: (0..7).map(|i| (planks(), i)).collect(), ..rows(0) };
        receive_rows(encode_rows(&many).as_bytes()).expect("decodes");
        assert_eq!(with_ui(|u| u.key("key.keyboard.enter")), (false, None));
        let scroll = |dy: f64| {
            with_ui(|u| {
                u.scroll_by(dy);
                u.scroll
            })
        };
        assert_eq!([scroll(-1.0), scroll(-1.0), scroll(-1.0), scroll(-1.0), scroll(1.0)], [1, 2, 3, 3, 2]);
        client_forget();
    }
}
