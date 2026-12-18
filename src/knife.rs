//! AE2's cutting knives (QuartzCuttingKnifeItem, QuartzKnifeObj, QuartzKnifeMenu, QuartzKnifeScreen): a use opens the
//! knife's menu (quartzknife.png, AE2's quartz_knife.json layout): a name box (32 characters), an input slot for one
//! metal ingot (`ae2:metal_ingots`), the output slot showing a Name Press of the typed name (`InscribeName`, which the
//! inscriber prints), and the inventory. Taking the press uses the ingot and wears the knife one point; what is left in
//! the input comes back on close (QuartzKnifeMenu.removed).
//!
//! The menu is a blockless mod menu (`ae2:quartzknife`, `PlayerRef::open_mod_menu` as Java's item locator) with two
//! owned slots: the input (the game's own slot clicks, the rules taking one metal ingot) and the output, which holds
//! nothing: as QuartzKniveSlot.getItem works the press out when asked, the screen draws it and a click on it is taken
//! here (`menu_clicked`). Each edit of the screen's box is a menu button (`NameEdit`), in order with that click.
//! The knife's slot is locked while the menu is open (ItemMenuHost); moved or broken, the menu closes.

use crate::cells::*;
use crate::screens::{spr, tr};
use crate::util::*;
use crate::wireless::give_back;
use mod_api::*;
use std::collections::HashMap;
use std::sync::Mutex;

pub(crate) const KNIVES: [&str; 2] = [
    "ae2:certus_quartz_cutting_knife",
    "ae2:nether_quartz_cutting_knife",
];
/// The menu type (`data/ae2/sunrise/menu/quartzknife.json`, Java's `quartzknife`).
pub(crate) const MENU: &str = "ae2:quartzknife";
const NAME_PRESS: &str = "ae2:name_press";
/// QuartzKnifeScreen: `name.setMaxLength(32)`.
pub(crate) const NAME_MAX: usize = 32;
const TEXT: u32 = 0xFF40_4040;
/// quartz_knife.json: the window, the name box, the slots, the inventory's top.
const SIZE: [f32; 2] = [176.0, 184.0];
const NAME_BOX: [f32; 4] = [21.0, 30.0, 90.0, 12.0];
const INPUT: [f32; 2] = [94.0, 44.0];
const OUTPUT: [f32; 2] = [134.0, 44.0];
const INV_Y: f32 = 102.0;
/// The menu's slots: the ingot, the press.
const IN_SLOT: usize = 0;
const OUT_SLOT: usize = 1;
/// ClickType's ordinals as `menu_clicked` gives them.
const PICKUP: i32 = 0;
const QUICK_MOVE: i32 = 1;
const OFF_HAND_SLOT: i32 = -106;

/// One edit of the name box. A mod payload can be overtaken by the output's click; a menu button cannot.
#[derive(Clone, Copy, Debug, PartialEq)]
enum NameEdit {
    Clear,
    Pop,
    Push(char),
}

impl NameEdit {
    /// The button id: a character is its code point, so 0 and 1 (control characters) are free.
    fn id(self) -> i32 {
        match self {
            NameEdit::Clear => 0,
            NameEdit::Pop => 1,
            NameEdit::Push(c) => u32::from(c) as i32,
        }
    }

    fn from_id(id: i32) -> Option<Self> {
        match id {
            0 => Some(NameEdit::Clear),
            1 => Some(NameEdit::Pop),
            _ => u32::try_from(id).ok().and_then(char::from_u32).filter(|c| !c.is_control()).map(NameEdit::Push),
        }
    }

    fn apply(self, name: &mut String) {
        match self {
            NameEdit::Clear => name.clear(),
            NameEdit::Pop => {
                name.pop();
            }
            NameEdit::Push(c) => {
                if name.chars().count() < NAME_MAX {
                    name.push(c);
                }
            }
        }
    }
}

/// QuartzKniveSlot.getItem's rule (pure): a press only with an ingot in and a name typed.
pub(crate) fn makes_press(has_ingot: bool, name: &str) -> bool {
    has_ingot && !name.is_empty()
}

// ---- Server

#[derive(Clone)]
struct Session {
    hand: Hand,
    slot: i32,
    item: &'static str,
    name: String,
    window: Option<i32>,
}

static SESSIONS: Mutex<Option<HashMap<u128, Session>>> = Mutex::new(None);

fn with_sessions<R>(f: impl FnOnce(&mut HashMap<u128, Session>) -> R) -> R {
    let mut g = SESSIONS.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(HashMap::new))
}

fn session(player: u128) -> Option<Session> {
    with_sessions(|m| m.get(&player).cloned())
}

pub(crate) fn forget_all() {
    *SESSIONS.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub(crate) fn logged_out(player: u128) {
    with_sessions(|s| s.remove(&player));
}

fn is_metal_ingot(host: &dyn Host, stack: &ItemStack) -> bool {
    let tags = host.tags();
    Identifier::parse("ae2:metal_ingots")
        .ok()
        .and_then(|id| tags.key(&id))
        .is_some_and(|t| tags.is_in_tag(stack.item(), t.typed::<ItemKey>()) == Some(true))
}

fn press(host: &dyn Host, name: &str) -> Option<ItemStack> {
    let mut s = new_stack(host, NAME_PRESS, 1)?;
    edit_custom_data(&mut s, |d| {
        d.insert(java("InscribeName"), Tag::String(java(name)));
    });
    Some(s)
}

/// The knife still in the slot it opened from.
fn knife_there(host: &mut dyn ServerHost, player: u128, slot: i32, item: &str) -> bool {
    ItemPlace::PlayerSlot { player, slot }
        .stack_owned(host)
        .is_some_and(|s| sid(&s) == item)
}

/// The player's open menu, if it is the knife's.
fn open_menu(host: &dyn Host, player: u128, s: &Session) -> Option<MenuRef> {
    let menu = host.player(player)?.container_menu(host)?;
    if menu.kind(host).flatten().as_deref() != Some(MENU) {
        return None;
    }
    let id = menu.container_id(host)?;
    s.window.is_none_or(|w| w == id).then_some(menu)
}

/// QuartzCuttingKnifeItem.use: the knife's menu opens (a menu open before closes first).
pub(crate) fn open(host: &mut dyn ServerHost, player: u128, hand: Hand) {
    let slot = match hand {
        Hand::Main => host
            .player(player)
            .and_then(|p| p.selected_slot(&*host))
            .unwrap_or(0) as i32,
        Hand::Off => OFF_HAND_SLOT,
    };
    let Some(stack) = ItemPlace::PlayerSlot { player, slot }.stack_owned(host) else {
        return;
    };
    let item = sid(&stack);
    if !KNIVES.contains(&item) {
        return;
    }
    let Some(key) = host.menu_keys().into_iter().find(|k| k.id(&*host).is_some_and(|n| n.as_str() == MENU)) else {
        debug("knife: no menu type");
        return;
    };
    let index: u32 = if slot == OFF_HAND_SLOT { 40 } else { slot as u32 };
    let mut request = ModMenuOpen::new(key, Text::translate("gui.ae2.QuartzCuttingKnife", Vec::new()));
    request.opening_hand = Some(hand);
    request.extra = index.to_le_bytes().to_vec();
    with_sessions(|s| s.insert(player, Session { hand, slot, item, name: String::new(), window: None }));
    let Some(p) = host.player(player) else { return };
    match p.open_mod_menu(host, request) {
        Ok(Some(menu)) => {
            let window = menu.container_id(&*host).filter(|w| *w >= 0);
            with_sessions(|m| {
                if let Some(s) = m.get_mut(&player) {
                    s.window = window;
                }
            });
        }
        _ => {
            with_sessions(|m| m.remove(&player));
        }
    }
}

/// QuartzKnifeMenu.removed: the input back to the player (the game returns the cursor).
fn removed(host: &mut dyn ServerHost, player: u128, window: i32, owned: &[Option<ItemStack>]) {
    let Some(s) = session(player) else { return };
    if s.window.is_some_and(|w| w != window) {
        return;
    }
    with_sessions(|m| m.remove(&player));
    if let Some(Some(input)) = owned.get(IN_SLOT) {
        give_back(host, player, input.clone());
    }
}

/// Every tick (QuartzKnifeObj's broadcastChanges): the knife still where it was, else the menu closes.
pub(crate) fn tick(host: &mut dyn ServerHost, player: u128) {
    let Some(s) = session(player) else { return };
    if s.window.is_none()
        && let Some(id) = host.player(player).and_then(|p| p.container_menu(&*host)).filter(|m| m.kind(&*host).flatten().as_deref() == Some(MENU)).and_then(|m| m.container_id(&*host))
    {
        with_sessions(|m| {
            if let Some(x) = m.get_mut(&player) {
                x.window = Some(id);
            }
        });
    }
    if !knife_there(host, player, s.slot, s.item) {
        close(host, player, &s);
    }
}

fn close(host: &mut dyn ServerHost, player: u128, s: &Session) {
    if let Some(menu) = open_menu(&*host, player, s)
        && menu.close_container(host)
    {
        return;
    }
    with_sessions(|m| m.remove(&player));
}

fn edit_name(player: u128, edit: NameEdit) {
    with_sessions(|m| {
        if let Some(s) = m.get_mut(&player) {
            edit.apply(&mut s.name);
        }
    });
}

/// QuartzKniveSlot's take: the press onto the cursor (or with shift into the inventory); the ingot goes and the knife
/// wears (makePlate). Any other click on the output does nothing.
fn clicked(host: &mut dyn ServerHost, event: &MenuClickedEvent<'_>) -> Flow {
    let player = event.uuid;
    let Some(s) = session(player) else { return Flow::Continue };
    if !knife_there(host, player, s.slot, s.item) {
        close(host, player, &s);
        return Flow::Cancel;
    }
    if event.slot != OUT_SLOT as i32 {
        return Flow::Continue;
    }
    if event.mode != PICKUP && event.mode != QUICK_MOVE {
        return Flow::Cancel;
    }
    let Some(menu) = open_menu(&*host, player, &s) else { return Flow::Cancel };
    let Some(input) = menu.slot(&*host, IN_SLOT).flatten() else { return Flow::Cancel };
    if !makes_press(is_metal_ingot(&*host, &input), &s.name) {
        return Flow::Cancel;
    }
    let Some(out) = press(&*host, &s.name) else { return Flow::Cancel };
    let shift = event.mode == QUICK_MOVE;
    let cursor = menu.cursor();
    let ingot = ItemPlace::MenuSlot { menu, slot: IN_SLOT };
    let taken = host.transaction(|host, tx| {
        if ingot.extract(host, tx, &ItemResource::of(&input), 1).unwrap_or(0) != 1 {
            return Err(());
        }
        if !shift && cursor.insert(host, tx, &ItemResource::of(&out), 1).unwrap_or(0) != 1 {
            return Err(());
        }
        Ok(())
    });
    if taken.is_err() {
        return Flow::Cancel;
    }
    if shift {
        give_back(host, player, out);
    }
    if let Some(p) = host.player(player) {
        let slot = if s.hand == Hand::Main { EquipmentSlot::MainHand } else { EquipmentSlot::OffHand };
        let _ = LivingRef::new(p.entity()).hurt_and_break(host, slot, 1);
    }
    Flow::Cancel
}

/// The knife's slot is locked; the input takes one metal ingot; the output takes nothing and gives nothing by the
/// game's own click (its take is `clicked`).
fn slot_rules(host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
    match event.container {
        MenuContainer::Player => {
            if locked_slot(event.context.player) == Some(event.slot) {
                event.may_place = false;
                event.may_pickup = false;
            }
        }
        MenuContainer::Main => match event.slot {
            IN_SLOT => {
                if !is_metal_ingot(host, event.stack) {
                    event.may_place = false;
                }
                event.max_stack = event.max_stack.min(1);
            }
            _ => {
                event.may_place = false;
                event.may_pickup = false;
            }
        },
        _ => {}
    }
}

fn locked_slot(player: Option<u128>) -> Option<usize> {
    if let Some(s) = player.and_then(session) {
        return Some(if s.slot == OFF_HAND_SLOT { 40 } else { s.slot as usize });
    }
    *CLIENT_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The knives' Part: a use (in the air, or on a block that lets it through) opens the menu.
pub(crate) struct Knife;

#[mod_api::sunrise_part]
impl ItemPart for Knife {
    fn use_item(&self, host: HostSide, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        if let HostSide::Server(host) = host {
            crate::cells::ids(&*host);
            open(host, event.player, event.hand);
        }
        Some(InteractionResult::Success)
    }
}

/// The knife menu's Part (QuartzKnifeMenu).
pub(crate) struct KnifeMenu;

#[mod_api::sunrise_part]
impl MenuPart for KnifeMenu {
    fn menu_button_valid(&self, _host: &dyn Host, event: &mut MenuButtonValidEvent<'_>) -> Flow {
        if NameEdit::from_id(event.id).is_some() { Flow::Cancel } else { Flow::Continue }
    }

    fn menu_button(&self, event: &mut MenuButtonEvent<'_>) {
        if let Some(edit) = NameEdit::from_id(event.context.id) {
            edit_name(event.context.player, edit);
        }
    }

    fn menu_clicked(&self, host: &mut dyn ServerHost, event: &mut MenuClickedEvent<'_>) -> Flow {
        clicked(host, event)
    }

    fn menu_removed(&self, host: &mut dyn ServerHost, event: &mut MenuRemovedEvent<'_>) {
        removed(host, event.uuid, event.window, event.owned_slots);
    }

    fn menu_slot_rules(&self, host: &dyn Host, event: &mut MenuSlotRulesEvent<'_>) {
        slot_rules(host, event);
    }

    fn menu_still_valid(&self, _cx: &dyn LoopContext, event: &mut MenuStillValidEvent<'_>) {
        event.valid = session(event.player).is_some();
    }
}

pub(crate) fn register(r: &mut dyn Registrar) {
    for knife in KNIVES {
        let k = r.item_key(knife);
        r.item_part(k, Knife);
    }
    r.menu_part(MENU, KnifeMenu);
    if let Err(e) = r.register_menu_screen(MENU, std::sync::Arc::new(menu_screen)) {
        debug(&format!("screens: {MENU}: {e}"));
    }
}

// ---- Client

#[derive(Default)]
struct Ui {
    name: String,
    focus: bool,
}

static UI: Mutex<Option<Ui>> = Mutex::new(None);
/// The knife's slot, as the server said (the client's slot rules predict with it).
static CLIENT_LOCK: Mutex<Option<usize>> = Mutex::new(None);

fn with_ui<R>(f: impl FnOnce(&mut Ui) -> R) -> R {
    let mut g = UI.lock().unwrap_or_else(|e| e.into_inner());
    f(g.get_or_insert_with(Ui::default))
}

/// Whether the knife's menu is the open screen.
pub(crate) fn is_open(host: &dyn ClientHost) -> bool {
    host.local_player().and_then(|p| p.container_menu(host)).and_then(|m| m.kind(host)).flatten().as_deref() == Some(MENU)
}

fn inside(at: [f32; 2], r: [f32; 4]) -> bool {
    at[0] >= r[0] && at[0] < r[0] + r[2] && at[1] >= r[1] && at[1] < r[1] + r[3]
}

fn layout() -> MenuScreenLayout {
    MenuScreenLayout {
        width: SIZE[0],
        height: SIZE[1],
        slots: vec![Some(slot_at(INPUT)), Some(slot_at(OUTPUT))],
        inventory_y: INV_Y,
        inventory_x: 8.0,
        own_labels: true,
        own_background: true,
        ..MenuScreenLayout::default()
    }
}

fn menu_screen(_host: &dyn ClientHost, open: MenuScreenOpen<'_>) -> Option<MenuScreen> {
    if open.menu != MENU {
        return None;
    }
    let locked = <[u8; 4]>::try_from(open.extra).ok().map(|b| u32::from_le_bytes(b) as usize);
    *CLIENT_LOCK.lock().unwrap_or_else(|e| e.into_inner()) = locked;
    with_ui(|u| *u = Ui { focus: true, ..Ui::default() });
    Some(
        MenuScreen::new(layout())
            .with_draw(move |host, frame, d| draw(host, d, frame.origin, locked))
            .with_click(|_host, frame, right| pressed(frame.at, right))
            .with_tooltip(|host, frame, _slot, lines| {
                if !lines.is_empty() || !inside(frame.at, [OUTPUT[0], OUTPUT[1], 16.0, 16.0]) {
                    return;
                }
                let name = with_ui(|u| u.name.clone());
                let input = host.local_player().and_then(|p| p.container_menu(host)).and_then(|m| m.slot(host, IN_SLOT)).flatten();
                if makes_press(input.is_some(), &name)
                    && let Some(p) = press(host, &name)
                {
                    let tips = ItemResource::of(&p).tooltip(host, false, false).unwrap_or_default();
                    lines.extend(tips.into_iter().filter_map(|l| match l {
                        TooltipElement::Text(t, c) => Some((t, c)),
                        _ => None,
                    }));
                }
            }),
    )
}

/// QuartzKnifeScreen: the window, the name box, the press the output would give (its tooltip is the screen's), the
/// knife's slot dimmed.
fn draw(host: &dyn ClientHost, d: &mut dyn DrawContext, o: [f32; 2], locked: Option<usize>) {
    spr(d, "ae2:gui/quartzknife", o, [0.0, 0.0], [0.0, 0.0, SIZE[0], SIZE[1]]);
    d.text(&tr(host, "gui.ae2.QuartzCuttingKnife", "Quartz Cutting Knife"), [o[0] + 8.0, o[1] + 6.0], TEXT, false);
    d.text(&tr(host, "container.inventory", "Inventory"), [o[0] + 8.0, o[1] + INV_Y - 11.0], TEXT, false);
    let (name, focus) = with_ui(|u| (u.name.clone(), u.focus));
    // The name box (an AE2 text field: white on black, the caret while focused).
    let [bx, by, bw, bh] = NAME_BOX;
    d.fill([o[0] + bx - 1.0, o[1] + by - 1.0, bw + 2.0, bh + 2.0], if focus { 0xFFFF_FFFF } else { 0xFFA0_A0A0 });
    d.fill([o[0] + bx, o[1] + by, bw, bh], 0xFF00_0000);
    let shown = if focus { format!("{name}_") } else { name.clone() };
    d.text(&shown, [o[0] + bx + 2.0, o[1] + by + 2.0], 0xFFE0_E0E0, true);
    // QuartzKniveSlot.getItem: the press, while an ingot is in and a name typed.
    let input = host.local_player().and_then(|p| p.container_menu(host)).and_then(|m| m.slot(host, IN_SLOT)).flatten();
    if makes_press(input.is_some(), &name)
        && let Some(p) = press(host, &name)
    {
        d.gui_draw_item_with(&p, [o[0] + OUTPUT[0], o[1] + OUTPUT[1]], None);
    }
    if let Some(i) = locked.filter(|i| *i < 36) {
        let p = if i < 9 { [8.0 + 18.0 * i as f32, INV_Y + 58.0] } else { [8.0 + 18.0 * ((i - 9) % 9) as f32, INV_Y + 18.0 * ((i - 9) / 9) as f32] };
        d.fill([o[0] + p[0], o[1] + p[1], 16.0, 16.0], 0x80_202020);
    }
}

/// A press off the slots: the name box takes the focus (a right click clears it, as AE2's text fields do).
fn pressed(at: [f32; 2], right: bool) -> Option<i32> {
    let in_box = inside(at, NAME_BOX);
    with_ui(|u| u.focus = in_box);
    if !in_box {
        return None;
    }
    if right {
        with_ui(|u| NameEdit::Clear.apply(&mut u.name));
        return Some(NameEdit::Clear.id());
    }
    Some(crate::screens::CLIENT_ONLY)
}

/// The edit to the server now, ahead of any later click, and into the box.
fn send_edit(host: &mut dyn ClientHost, edit: NameEdit) {
    let Some(menu) = host.local_player().and_then(|p| p.container_menu(&*host)) else { return };
    if menu.click_button(host, edit.id()) {
        with_ui(|u| edit.apply(&mut u.name));
    }
}

/// Keys while the name box has the focus (Escape still closes).
pub(crate) fn key(host: &mut dyn ClientHost, key: &str) -> bool {
    if !with_ui(|u| u.focus) || key == "key.keyboard.escape" {
        return false;
    }
    match key {
        "key.keyboard.backspace" => send_edit(host, NameEdit::Pop),
        "key.keyboard.enter" | "key.keyboard.tab" => with_ui(|u| u.focus = false),
        _ => {}
    }
    true
}

pub(crate) fn typed(host: &mut dyn ClientHost, c: char) -> bool {
    if !with_ui(|u| u.focus) {
        return false;
    }
    if !c.is_control() {
        send_edit(host, NameEdit::Push(c));
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert!(makes_press(true, "x") && !makes_press(true, "") && !makes_press(false, "x"));
    }

    #[test]
    fn name_edits_round_trip_as_button_ids() {
        for edit in [NameEdit::Clear, NameEdit::Pop, NameEdit::Push(' '), NameEdit::Push('é'), NameEdit::Push('\u{10FFFD}')] {
            assert_eq!(NameEdit::from_id(edit.id()), Some(edit));
        }
        for id in [crate::screens::CLIENT_ONLY, i32::from(b'\n'), 0xD800, 0x11_0000] {
            assert_eq!(NameEdit::from_id(id), None);
        }
    }

    #[test]
    fn the_session_has_every_typed_character_as_soon_as_its_button_arrives() {
        let player = 0x6B6E_6966_65;
        let name = || session(player).map(|s| s.name).unwrap_or_default();
        with_sessions(|m| m.insert(player, Session { hand: Hand::Main, slot: 0, item: KNIVES[0], name: String::new(), window: None }));
        let mut typed = String::new();
        for c in "Sparky".chars() {
            edit_name(player, NameEdit::Push(c));
            typed.push(c);
            assert_eq!(name(), typed);
        }
        edit_name(player, NameEdit::Pop);
        assert_eq!(name(), "Spark");
        edit_name(player, NameEdit::Clear);
        assert_eq!(name(), "");
        for _ in 0..40 {
            edit_name(player, NameEdit::Push('a'));
        }
        assert_eq!(name().len(), NAME_MAX);
        logged_out(player);
    }

    #[test]
    fn knives_wear_fifty_times() {
        for json in [
            include_str!("../data/ae2/sunrise/item/certus_quartz_cutting_knife.json"),
            include_str!("../data/ae2/sunrise/item/nether_quartz_cutting_knife.json"),
        ] {
            let item: mod_api::serde_json::Value = mod_api::serde_json::from_str(json).unwrap();
            assert_eq!(item["max_stack_size"], 1);
            assert_eq!(item["components"]["minecraft:max_damage"], 50);
            assert_eq!(item["components"]["minecraft:damage"], 0);
        }
    }

    #[test]
    fn knife_menu_layout() {
        let l = layout();
        assert_eq!(l.slots.len(), 2);
        assert_eq!(l.inventory_y, INV_Y);
        assert!(inside([NAME_BOX[0], NAME_BOX[1]], NAME_BOX) && !inside([INPUT[0], INPUT[1]], NAME_BOX));
    }
}
