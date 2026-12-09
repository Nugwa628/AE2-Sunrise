//! The three advanced buses' screen: AE2's bus screen with a 63-cell grid, amounts and Set Amount on the stock buses, and the Advanced IO bus's Regulate button.

use super::logic::{REGULATE_STOCK, regulates};
use crate::addons::advanced_ae::crafter::wire::{AIO_BUS, IE_BUS, STOCK_BUS};
use crate::api::AmountFormat;
use crate::api::menu::{
    CONFIG_CELL, PART_BACK, PART_CRAFT_ONLY, PART_FUZZY, PART_REDSTONE, PART_SCHEDULE, PartScreen, client_config, client_part_setting, client_screen_data,
    draw_key, key_name, open_set_amount, register_part_screen, register_screen_pointer, send_part_setting, side_panel, translate,
};
use mod_api::*;
use std::sync::{Mutex, MutexGuard, PoisonError};

const WIDTH: f32 = 176.0;
const HEIGHT: f32 = 251.0;
const CELLS: usize = 63;
const DEFAULT_OPEN: usize = 18;
const TEXT: u32 = 0xFF40_4040;
/// A button the server ignores: the press only had a client side.
const CLIENT_ONLY: i32 = -1;
/// Frames a pressed Regulate shows before the server's value is taken again.
const SHOW_PRESSED_FRAMES: u32 = 40;
const STATES: &str = "ae2:gui/states";

type Words = (&'static str, &'static str);

struct Screen {
    menu: &'static str,
    title: Words,
    cards: usize,
    amounts: bool,
    regulate: bool,
}

const STOCK: usize = 0;
const IMPORT_EXPORT: usize = 1;
const ADVANCED_IO: usize = 2;

const SCREENS: [Screen; 3] = [
    Screen { menu: STOCK_BUS, title: ("gui.advanced_ae.StockExportBus", "ME Stock Export Bus"), cards: 6, amounts: true, regulate: false },
    Screen { menu: IE_BUS, title: ("gui.advanced_ae.ImportExportBus", "ME Import Export Bus"), cards: 5, amounts: false, regulate: false },
    Screen { menu: AIO_BUS, title: ("gui.advanced_ae.AdvancedIOBus", "ME Advanced IO Bus"), cards: 8, amounts: true, regulate: true },
];

const SET_AMOUNT_HINT: Words = ("gui.advanced_ae.SetAmountButtonHint", "Middle click to set the amount to keep in stock");
const REGULATE_TITLE: Words = ("gui.tooltips.advanced_ae.RegulateCategory", "Regulate");
const REGULATE_ON: Words = ("gui.tooltips.advanced_ae.RegulateOn", "Attempt to import what exceeds the filters");
const REGULATE_OFF: Words = ("gui.tooltips.advanced_ae.RegulateOff", "Keep exported items even if over the filters");

const REDSTONE_MODES: [&str; 3] = ["Active with signal", "Active without signal", "Active once per pulse"];
const SCHEDULING_MODES: [&str; 3] = [
    "Export the first item until the network is empty, then try the next ones.",
    "Export using round robin mode.",
    "Export items in random mode.",
];
/// The fuzzy mode's icons in states.png and AE2's words.
const FUZZY_MODES: [([f32; 2], &str); 5] = [
    ([64.0, 96.0], "Match Any"),
    ([48.0, 96.0], "Split Damaged Items"),
    ([32.0, 96.0], "Split Damage at 75%"),
    ([16.0, 96.0], "Split Damage at 50%"),
    ([0.0, 96.0], "Split Damage at 25%"),
];

pub(super) fn register() {
    for (menu, screen) in [
        (SCREENS[STOCK].menu, PartScreen { layout: layout::<STOCK>, draw: draw::<STOCK>, click: click::<STOCK>, tooltip: tooltip::<STOCK> }),
        (SCREENS[IMPORT_EXPORT].menu, PartScreen { layout: layout::<IMPORT_EXPORT>, draw: draw::<IMPORT_EXPORT>, click: click::<IMPORT_EXPORT>, tooltip: tooltip::<IMPORT_EXPORT> }),
        (SCREENS[ADVANCED_IO].menu, PartScreen { layout: layout::<ADVANCED_IO>, draw: draw::<ADVANCED_IO>, click: click::<ADVANCED_IO>, tooltip: tooltip::<ADVANCED_IO> }),
    ] {
        register_part_screen(menu, screen);
    }
    register_screen_pointer(SCREENS[STOCK].menu, on_scroll, on_drag, on_release, on_middle::<STOCK>);
    register_screen_pointer(SCREENS[IMPORT_EXPORT].menu, on_scroll, on_drag, on_release, on_middle::<IMPORT_EXPORT>);
    register_screen_pointer(SCREENS[ADVANCED_IO].menu, on_scroll, on_drag, on_release, on_middle::<ADVANCED_IO>);
}

// ---- Geometry

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn cell_position(i: usize) -> [f32; 2] {
    [8.0 + 18.0 * (i % 9) as f32, 29.0 + 18.0 * (i / 9) as f32]
}

fn square(at: [f32; 2]) -> [f32; 4] {
    [at[0], at[1], 16.0, 16.0]
}

fn cell_under(at: [f32; 2]) -> Option<usize> {
    (0..CELLS).find(|&i| inside(at, square(cell_position(i))))
}

fn toolbar_place(n: usize) -> [f32; 2] {
    [-20.0, 8.0 + 20.0 * n as f32]
}

fn card_slots(cards: usize) -> Vec<Option<ScreenSlot>> {
    (0..cards).map(|i| Some(ScreenSlot { position: [WIDTH + 10.0, 8.0 + 18.0 * i as f32], no_item_icon: None })).collect()
}

/// Menu data 0 is the open cells.
fn open_cells(data: &[i32]) -> usize {
    data.first().map_or(DEFAULT_OPEN, |&n| n.clamp(0, CELLS as i32) as usize)
}

// ---- The toolbar

#[derive(Debug, PartialEq)]
enum Action {
    Button(i32),
    Regulate(bool),
}

#[derive(Debug, PartialEq)]
enum Icon {
    State([f32; 2]),
    Glyph(&'static str),
}

enum Text {
    Plain(&'static str),
    Lang(Words),
}

struct Item {
    action: Action,
    icon: Icon,
    title: Text,
    value: Text,
}

/// IOBusScreen's buttons that show with these menu data (redstone, fuzzy, crafting, scheduling), then Regulate on the Advanced IO bus.
fn toolbar(screen: &Screen, data: &[i32], regulating: bool) -> Vec<Item> {
    let at = |i: usize| data.get(i).copied().unwrap_or(-1);
    let mut items = Vec::new();
    if at(1) >= 0 {
        let v = at(1).clamp(0, 2) as usize;
        items.push(Item {
            action: Action::Button(PART_REDSTONE),
            icon: Icon::State([[16.0, 0.0], [0.0, 0.0], [32.0, 0.0]][v]),
            title: Text::Plain("Redstone Mode"),
            value: Text::Plain(REDSTONE_MODES[v]),
        });
    }
    if at(5) >= 0 {
        let (icon, word) = FUZZY_MODES[at(5).clamp(0, 4) as usize];
        items.push(Item { action: Action::Button(PART_FUZZY), icon: Icon::State(icon), title: Text::Plain("Fuzzy Comparison"), value: Text::Plain(word) });
    }
    if at(4) >= 0 {
        let only = at(4) != 0;
        items.push(Item {
            action: Action::Button(PART_CRAFT_ONLY),
            icon: Icon::State(if only { [48.0, 16.0] } else { [32.0, 16.0] }),
            title: Text::Plain("Crafting Behavior"),
            value: Text::Plain(if only { "Do not use stocked items, only craft items while exporting." } else { "Use stocked items, or craft items while exporting." }),
        });
    }
    let v = at(2).clamp(0, 2) as usize;
    items.push(Item {
        action: Action::Button(PART_SCHEDULE),
        icon: Icon::State([[0.0, 240.0], [16.0, 240.0], [32.0, 240.0]][v]),
        title: Text::Plain("Scheduling Mode"),
        value: Text::Plain(SCHEDULING_MODES[v]),
    });
    if screen.regulate {
        items.push(Item {
            action: Action::Regulate(!regulating),
            icon: Icon::Glyph(if regulating { "Y" } else { "N" }),
            title: Text::Lang(REGULATE_TITLE),
            value: Text::Lang(if regulating { REGULATE_ON } else { REGULATE_OFF }),
        });
    }
    items
}

fn toolbar_hit(items: &[Item], at: [f32; 2]) -> Option<&Item> {
    items.iter().enumerate().find(|(n, _)| inside(at, square(toolbar_place(*n)))).map(|(_, item)| item)
}

fn words(host: &dyn ClientHost, text: &Text) -> String {
    match text {
        Text::Plain(s) => (*s).to_owned(),
        Text::Lang(w) => translate(host, w.0, w.1),
    }
}

// ---- Regulate as the player last pressed it

struct Pressed {
    value: bool,
    frames: u32,
}

static PRESSED: Mutex<Option<Pressed>> = Mutex::new(None);

fn pressed() -> MutexGuard<'static, Option<Pressed>> {
    PRESSED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn client_forget() {
    *pressed() = None;
}

/// The value to show: the player's press until the server's value agrees with it or the press is old.
fn shown_regulate(streamed: bool, pressed: &mut Option<Pressed>, frame: bool) -> bool {
    if let Some(p) = pressed.as_mut() {
        if streamed == p.value || p.frames == 0 {
            *pressed = None;
        } else if frame {
            p.frames -= 1;
        }
    }
    pressed.as_ref().map_or(streamed, |p| p.value)
}

fn current_regulate(frame: bool) -> bool {
    shown_regulate(regulates(client_part_setting(REGULATE_STOCK).as_deref()), &mut pressed(), frame)
}

// ---- The screen

fn layout<const K: usize>() -> MenuScreenLayout {
    *pressed() = None;
    MenuScreenLayout {
        width: WIDTH,
        height: HEIGHT,
        slots: card_slots(SCREENS[K].cards),
        inventory_x: 8.0,
        inventory_y: HEIGHT - 82.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn draw_slot(d: &mut dyn DrawContext, [x, y]: [f32; 2]) {
    d.fill([x - 1.0, y - 1.0, 18.0, 18.0], 0xFF37_3737);
    d.fill([x, y, 17.0, 17.0], 0xFFFF_FFFF);
    d.fill([x, y, 16.0, 16.0], 0xFF8B_8B8B);
}

fn amount(key: &crate::api::AeKey, n: i64) -> String {
    key.format_amount(n, AmountFormat::SlotLargeFont)
}

fn draw<const K: usize>(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2]) {
    let screen = &SCREENS[K];
    let data = client_screen_data();
    let point = |p: [f32; 2]| [o[0] + p[0], o[1] + p[1]];
    d.sprite("ae2:gui/storagebus", [0.0, 0.0, WIDTH, HEIGHT], [o[0], o[1], WIDTH, HEIGHT], None);
    for i in DEFAULT_OPEN..CELLS {
        draw_slot(d, point(cell_position(i)));
    }
    for i in open_cells(&data)..CELLS {
        let at = point(cell_position(i));
        d.fill([at[0], at[1], 16.0, 16.0], 0x8040_4040);
    }
    side_panel(d, o, WIDTH, screen.cards);
    d.text(&translate(host, screen.title.0, screen.title.1), point([8.0, 6.0]), TEXT, false);
    if screen.amounts {
        let hint = translate(host, SET_AMOUNT_HINT.0, SET_AMOUNT_HINT.1);
        let scale = (WIDTH - 20.0) / d.text_width(&hint).max(1.0);
        d.text_scaled(&hint, point([10.0, 17.0]), scale.min(0.6), TEXT, false);
    }
    d.text(&translate(host, "container.inventory", "Inventory"), point([8.0, HEIGHT - 93.0]), TEXT, false);
    for i in 0..CELLS {
        if let Some((key, n)) = client_config(i) {
            let held = amount(&key, n);
            draw_key(host, d, &key, point(cell_position(i)), screen.amounts.then_some(held.as_str()));
        }
    }
    for (n, item) in toolbar(screen, &data, current_regulate(true)).iter().enumerate() {
        let place = toolbar_place(n);
        match item.icon {
            Icon::State(icon) => crate::api::menu::state_button(d, o, place, icon),
            Icon::Glyph(glyph) => {
                d.sprite(STATES, [240.0, 240.0, 16.0, 16.0], [o[0] + place[0], o[1] + place[1], 16.0, 16.0], None);
                d.text(glyph, [o[0] + place[0] + (16.0 - d.text_width(glyph)) / 2.0, o[1] + place[1] + 4.0], TEXT, false);
            }
        }
    }
}

fn click<const K: usize>(_host: &dyn ClientHost, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    press::<K>(&client_screen_data(), current_regulate(false), at, right)
}

/// A press at `at`: a button for the server, `Some(None)` for one only the client acts on, `None` for one it passes.
fn press<const K: usize>(data: &[i32], regulating: bool, at: [f32; 2], right: bool) -> Option<Option<i32>> {
    if let Some(item) = toolbar_hit(&toolbar(&SCREENS[K], data, regulating), at) {
        return Some(match item.action {
            Action::Button(id) => Some(if right { id | PART_BACK } else { id }),
            Action::Regulate(next) => {
                *pressed() = Some(Pressed { value: next, frames: SHOW_PRESSED_FRAMES });
                send_part_setting(REGULATE_STOCK, if next { "YES" } else { "NO" });
                None
            }
        });
    }
    let cell = cell_under(at)?;
    Some((cell < open_cells(data)).then_some(CONFIG_CELL | ((cell as i32) << 3) | i32::from(right)))
}

fn tooltip<const K: usize>(host: &dyn ClientHost, at: [f32; 2], lines: &mut Vec<String>) -> bool {
    let screen = &SCREENS[K];
    let data = client_screen_data();
    if let Some(item) = toolbar_hit(&toolbar(screen, &data, current_regulate(false)), at) {
        lines.extend([words(host, &item.title), format!("§7{}", words(host, &item.value))]);
        return true;
    }
    let Some(cell) = cell_under(at).filter(|&i| i < open_cells(&data)) else { return false };
    let Some((key, n)) = client_config(cell) else { return false };
    lines.push(key_name(host, &key));
    if screen.amounts {
        lines.extend([format!("§7{}", key.format_amount(n, AmountFormat::Full)), format!("§7{}", translate(host, SET_AMOUNT_HINT.0, SET_AMOUNT_HINT.1))]);
    }
    true
}

// ---- Pointer input

fn on_scroll(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>, _dy: f64) -> bool {
    false
}

fn on_drag(_host: &mut dyn ClientHost, _screen: &ScreenView<'_>) -> bool {
    false
}

fn on_release() {}

/// The open cell at `at` whose amount the player may set: only the stock buses keep amounts.
fn amount_cell<const K: usize>(data: &[i32], at: [f32; 2]) -> Option<usize> {
    cell_under(at).filter(|&i| SCREENS[K].amounts && i < open_cells(data))
}

/// The middle button over a configured cell opens the set-amount screen, as upstream's pick-item hotkey does.
fn on_middle<const K: usize>(_host: &mut dyn ClientHost, screen: &ScreenView<'_>) -> Option<i32> {
    let at = [screen.mouse[0] - screen.rect[0], screen.mouse[1] - screen.rect[1]];
    let cell = amount_cell::<K>(&client_screen_data(), at).filter(|&i| client_config(i).is_some())?;
    open_set_amount(cell);
    Some(CLIENT_ONLY)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn centre(p: [f32; 2]) -> [f32; 2] {
        [p[0] + 8.0, p[1] + 8.0]
    }

    /// Menu data of an export bus with a Redstone, a Fuzzy and a Crafting Card, 27 cells open.
    const FULL: [i32; 9] = [27, 1, 2, 0, 1, 0, 0, 0, 0];
    /// Menu data of an export bus with no card but its 18 cells.
    const BARE: [i32; 9] = [18, -1, 0, 0, -1, -1, 0, 0, 0];

    fn serial() -> MutexGuard<'static, ()> {
        static GUARD: Mutex<()> = Mutex::new(());
        GUARD.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn actions(screen: usize, data: &[i32], regulating: bool) -> Vec<Action> {
        toolbar(&SCREENS[screen], data, regulating).into_iter().map(|i| i.action).collect()
    }

    #[test]
    fn the_screens_are_the_three_buses_menus() {
        assert_eq!(
            SCREENS.iter().map(|s| (s.menu, s.cards, s.amounts, s.regulate)).collect::<Vec<_>>(),
            [
                ("advanced_ae:stock_export_bus_part", 6, true, false),
                ("advanced_ae:import_export_bus_part", 5, false, false),
                ("advanced_ae:advanced_io_bus_part", 8, true, true),
            ]
        );
    }

    #[test]
    fn the_layout_is_ae2s_251_pixel_bus_screen_with_the_buses_card_slots() {
        let _serial = serial();
        for (k, cards) in [(layout::<STOCK>(), 6), (layout::<IMPORT_EXPORT>(), 5), (layout::<ADVANCED_IO>(), 8)] {
            assert_eq!((k.width, k.height, k.inventory_y, k.inventory_x), (176.0, 251.0, 169.0, 8.0));
            assert_eq!(k.slots.len(), cards);
            assert_eq!(k.slots[0].as_ref().unwrap().position, [186.0, 8.0]);
            assert_eq!(k.slots[cards - 1].as_ref().unwrap().position, [186.0, 8.0 + 18.0 * (cards - 1) as f32]);
        }
    }

    #[test]
    fn the_layouts_slots_match_the_menu_files_backing_slots() {
        let _serial = serial();
        let file = |menu: &str| {
            let path = format!("{}/data/advanced_ae/sunrise/menu/{menu}_part.json", env!("CARGO_MANIFEST_DIR"));
            std::fs::read_to_string(path).unwrap().split_whitespace().collect::<String>()
        };
        for (menu, k) in [("stock_export_bus", layout::<STOCK>()), ("import_export_bus", layout::<IMPORT_EXPORT>()), ("advanced_io_bus", layout::<ADVANCED_IO>())] {
            assert_eq!(file(menu), format!("{{\"slots\":{},\"data_slots\":9}}", k.slots.len()), "{menu}");
        }
    }

    #[test]
    fn cells_sit_in_nine_columns_from_8_29() {
        assert_eq!((cell_position(0), cell_position(8), cell_position(9), cell_position(62)), ([8.0, 29.0], [152.0, 29.0], [8.0, 47.0], [152.0, 137.0]));
        for i in 0..CELLS {
            assert_eq!(cell_under(centre(cell_position(i))), Some(i));
        }
        assert_eq!((cell_under([7.0, 29.0]), cell_under([24.0, 29.0]), cell_under([8.0, 154.0])), (None, None, None));
    }

    #[test]
    fn open_cells_come_from_menu_data_zero() {
        assert_eq!((open_cells(&[]), open_cells(&[27]), open_cells(&[63]), open_cells(&[99]), open_cells(&[-4])), (18, 27, 63, 63, 0));
    }

    #[test]
    fn the_toolbar_shows_a_button_only_with_its_card() {
        assert_eq!(actions(STOCK, &FULL, true), [Action::Button(PART_REDSTONE), Action::Button(PART_FUZZY), Action::Button(PART_CRAFT_ONLY), Action::Button(PART_SCHEDULE)]);
        assert_eq!(actions(STOCK, &BARE, true), [Action::Button(PART_SCHEDULE)]);
        assert_eq!(actions(STOCK, &[], true), [Action::Button(PART_SCHEDULE)]);
        assert_eq!(actions(IMPORT_EXPORT, &[18, 0, 0, 0, -1], true)[0], Action::Button(PART_REDSTONE));
    }

    #[test]
    fn regulate_is_the_advanced_io_buss_last_button() {
        assert_eq!(actions(ADVANCED_IO, &BARE, true), [Action::Button(PART_SCHEDULE), Action::Regulate(false)]);
        assert_eq!(actions(ADVANCED_IO, &BARE, false), [Action::Button(PART_SCHEDULE), Action::Regulate(true)]);
        assert_eq!(actions(ADVANCED_IO, &FULL, true).len(), 5);
        assert_eq!(actions(STOCK, &FULL, true).len(), 4);
        assert_eq!(actions(IMPORT_EXPORT, &FULL, true).len(), 4);
    }

    #[test]
    fn toolbar_icons_follow_ae2s_settings() {
        let icons = |data: &[i32]| toolbar(&SCREENS[STOCK], data, true).into_iter().map(|i| i.icon).collect::<Vec<_>>();
        assert_eq!(icons(&FULL), [Icon::State([0.0, 0.0]), Icon::State([64.0, 96.0]), Icon::State([48.0, 16.0]), Icon::State([32.0, 240.0])]);
        assert_eq!(icons(&[18, 0, 1, 0, 0, 3]), [Icon::State([16.0, 0.0]), Icon::State([16.0, 96.0]), Icon::State([32.0, 16.0]), Icon::State([16.0, 240.0])]);
    }

    #[test]
    fn the_regulate_button_shows_the_state_and_writes_the_other() {
        let button = |regulating: bool| {
            let item = toolbar(&SCREENS[ADVANCED_IO], &BARE, regulating).pop().unwrap();
            let (Text::Lang(title), Text::Lang(value)) = (item.title, item.value) else { panic!("worded by the lang") };
            (item.icon, item.action, title.1, value.1)
        };
        assert_eq!(button(true), (Icon::Glyph("Y"), Action::Regulate(false), "Regulate", "Attempt to import what exceeds the filters"));
        assert_eq!(button(false), (Icon::Glyph("N"), Action::Regulate(true), "Regulate", "Keep exported items even if over the filters"));
    }

    #[test]
    fn regulate_writes_the_setting_the_advanced_io_logic_declares() {
        use crate::api::hosts::BusLogic;
        assert_eq!([REGULATE_STOCK], crate::addons::advanced_ae::bus::logic::Variant::AdvancedIo.settings());
    }

    #[test]
    fn presses_on_the_toolbar_send_ae2s_buttons_and_right_presses_the_one_before() {
        let _serial = serial();
        let at = |n: usize| centre(toolbar_place(n));
        assert_eq!(press::<STOCK>(&FULL, true, at(0), false), Some(Some(PART_REDSTONE)));
        assert_eq!(press::<STOCK>(&FULL, true, at(0), true), Some(Some(PART_REDSTONE | PART_BACK)));
        assert_eq!(press::<STOCK>(&FULL, true, at(1), false), Some(Some(PART_FUZZY)));
        assert_eq!(press::<STOCK>(&FULL, true, at(2), false), Some(Some(PART_CRAFT_ONLY)));
        assert_eq!(press::<STOCK>(&FULL, true, at(3), true), Some(Some(PART_SCHEDULE | PART_BACK)));
        assert_eq!(press::<STOCK>(&BARE, true, at(0), false), Some(Some(PART_SCHEDULE)));
        assert_eq!(press::<STOCK>(&BARE, true, at(1), false), None);
        assert_eq!(press::<STOCK>(&BARE, true, [-21.0, 8.0], false), None);
        assert_eq!(press::<STOCK>(&BARE, true, [-20.0, 28.0 + 16.0], false), None);
    }

    #[test]
    fn the_regulate_press_is_the_clients_and_shows_at_once() {
        let _serial = serial();
        layout::<ADVANCED_IO>();
        assert_eq!(press::<ADVANCED_IO>(&BARE, true, centre(toolbar_place(1)), false), Some(None));
        assert_eq!(pressed().as_ref().map(|p| p.value), Some(false));
        assert!(!shown_regulate(true, &mut pressed(), false));
        assert!(!shown_regulate(false, &mut pressed(), false));
        assert!(pressed().is_none());
        assert!(shown_regulate(true, &mut pressed(), false));
    }

    #[test]
    fn a_press_the_server_never_took_expires() {
        let mut held = Some(Pressed { value: false, frames: 2 });
        assert!(!shown_regulate(true, &mut held, true));
        assert!(!shown_regulate(true, &mut held, true));
        assert!(shown_regulate(true, &mut held, true));
        assert!(held.is_none());
    }

    #[test]
    fn client_forget_drops_a_pressed_regulate() {
        let _serial = serial();
        *pressed() = Some(Pressed { value: false, frames: SHOW_PRESSED_FRAMES });
        client_forget();
        assert!(pressed().is_none());
    }

    #[test]
    fn a_press_on_an_open_cell_is_ae2s_config_cell_button() {
        let _serial = serial();
        let cell = |i: usize| centre(cell_position(i));
        assert_eq!(press::<STOCK>(&FULL, true, cell(0), false), Some(Some(CONFIG_CELL)));
        assert_eq!(press::<STOCK>(&FULL, true, cell(26), true), Some(Some(CONFIG_CELL | 26 << 3 | 1)));
        assert_eq!(press::<STOCK>(&FULL, true, cell(27), false), Some(None));
        assert_eq!(press::<IMPORT_EXPORT>(&FULL, true, cell(62), false), Some(None));
        assert_eq!(press::<STOCK>(&FULL, true, [100.0, 200.0], false), None);
        assert_eq!(press::<ADVANCED_IO>(&[63], true, cell(62), false), Some(Some(CONFIG_CELL | 62 << 3)));
    }

    #[test]
    fn middle_click_sets_the_amount_of_an_open_cell_on_the_stock_buses_only() {
        let cell = |i: usize| centre(cell_position(i));
        for found in [amount_cell::<STOCK>, amount_cell::<ADVANCED_IO>] {
            assert_eq!([0, 26, 27, 62].map(|i| found(&FULL, cell(i))), [Some(0), Some(26), None, None]);
        }
        assert_eq!(amount_cell::<IMPORT_EXPORT>(&FULL, cell(0)), None);
        assert_eq!(amount_cell::<STOCK>(&FULL, [-5.0, -5.0]), None);
    }
}
