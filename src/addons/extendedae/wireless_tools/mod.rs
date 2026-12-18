//! The ME Wireless Setup Kit and Advanced Setup Kit (upstream `wireless_tool`, `wireless_advanced_tool`): bind two wireless
//! connectors or hubs by a shared frequency, one click each or from a queue. The blocks let the kits' clicks through.

mod data;
mod logic;

use crate::addons::extendedae::wireless::{self, SetFreq};
use crate::api::Pos;
use data::Queue;
use logic::{Device, Msg, Wires};
use mod_api::*;

const TOOL: &str = "extendedae:wireless_tool";
const ADVANCED_TOOL: &str = "extendedae:wireless_advanced_tool";
const HUB: &str = "extendedae:wireless_hub";
const CUSTOM_DATA: &str = "minecraft:custom_data";
const GRAY: u32 = 0xFFAA_AAAA;
/// Queued positions the tooltip lists.
const LISTED: usize = 10;

fn key(s: &str) -> JavaString {
    JavaString::from(s)
}

fn sneaking(host: &dyn Host, player: u128) -> bool {
    host.player(player).is_some_and(|p| {
        let e = p.entity();
        e.is_shift_key_down(host).unwrap_or(false) || e.is_crouching(host).unwrap_or(false)
    })
}

fn is_wireless_at(host: &dyn Host, pos: Pos) -> bool {
    host.level(host.dimension()).and_then(|level| level.block(host, pos)).and_then(|b| b.id(host)).is_some_and(wireless::is_wireless_block)
}

// ---- The stack's data

/// The stack's `minecraft:custom_data`.
fn custom_data(stack: &ItemStack) -> Compound {
    match stack.components().and_then(|c| c.as_nbt().get(&key(CUSTOM_DATA))) {
        Some(Tag::Compound(tag)) => tag.clone(),
        _ => Compound::new(),
    }
}

/// `stack` with `tag` as its custom data (none when empty).
fn with_custom_data(stack: &ItemStack, tag: Compound) -> Option<ItemStack> {
    let mut patch = stack.components().map(|c| c.as_nbt().clone()).unwrap_or_default();
    if tag.is_empty() {
        patch.remove(&key(CUSTOM_DATA));
    } else {
        patch.insert(key(CUSTOM_DATA), Tag::Compound(tag));
    }
    let mut out = stack.clone();
    out.set_components(patch).ok()?;
    Some(out)
}

/// Puts `tag` into the held stack when it changed.
fn store(host: &mut dyn ServerHost, player: u128, hand: Hand, stack: &ItemStack, tag: Compound) {
    if tag == custom_data(stack) {
        return;
    }
    let (Some(new), Some(p)) = (with_custom_data(stack, tag), host.player(player)) else { return };
    let _ = LivingRef::new(p.entity()).set_hand_item(host, hand, Some(new));
}

// ---- The level

struct Live<'a> {
    host: &'a mut dyn ServerHost,
    level: LevelRef,
    dimension: String,
}

impl<'a> Live<'a> {
    fn new(host: &'a mut dyn ServerHost) -> Option<Self> {
        let dimension = host.dimension().to_owned();
        let level = host.level(host.dimension())?;
        Some(Self { host, level, dimension })
    }
}

impl Wires for Live<'_> {
    fn dimension(&self) -> String {
        self.dimension.clone()
    }

    fn device(&self, pos: Pos) -> Option<Device> {
        let id = self.level.block(&*self.host, pos)?.id(&*self.host)?;
        wireless::is_wireless_block(id).then(|| if id == HUB { Device::Hub } else { Device::Connector })
    }

    fn loaded(&self, pos: Pos) -> bool {
        self.level.is_loaded(&*self.host, pos)
    }

    fn check(&self, pos: Pos) -> SetFreq {
        wireless::check_frequency(&*self.host, pos)
    }

    fn set(&mut self, pos: Pos, freq: i64) -> SetFreq {
        wireless::set_frequency(self.host, pos, freq)
    }

    fn new_frequency(&mut self) -> i64 {
        wireless::new_frequency()
    }
}

// ---- Messages

fn number(n: i32) -> Text {
    Text::literal(n.to_string())
}

fn coords(key: &str, pos: Pos) -> Text {
    Text::translate(key, pos.map(number).to_vec())
}

fn text(msg: Msg) -> Text {
    match msg {
        Msg::Bound(pos) => coords("chat.wireless_bind", pos),
        Msg::Connected(pos) => coords("chat.wireless_connect", pos),
        Msg::Added(pos) => coords("chat.wireless_added", pos),
        Msg::Failed(fail) => Text::translate(fail.key(), Vec::new()),
        Msg::Cleared => Text::translate("chat.wireless_connect.clear", Vec::new()),
        Msg::QueueLimit => Text::translate("chat.wireless_advanced_queue_limit", vec![number(logic::MAX_QUEUE as i32)]),
        Msg::Duplicate => Text::translate("chat.wireless_advanced_duplicate", Vec::new()),
        Msg::Mode(add) => Text::translate("wireless_advanced.mode.swapped", vec![mode_name(add)]),
        Msg::QueueCleared => Text::translate("wireless_advanced.cleared", Vec::new()),
    }
}

fn mode_name(add: bool) -> Text {
    Text::translate(if add { "wireless_advanced.mode.add" } else { "wireless_advanced.mode.use" }, Vec::new())
}

fn say(host: &mut dyn ServerHost, player: u128, msg: Msg) {
    if let Some(p) = host.player(player) {
        let _ = p.action_bar(host, text(msg));
    }
}

// ---- The items

struct Kit;

#[mod_api::sunrise_part]
impl ItemPart for Kit {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let host = match side {
            HostSide::Server(host) => host,
            // A consuming answer stops the client asking `use_item` after a click on a connector.
            HostSide::Client(host) => return is_wireless_at(&*host, event.pos).then_some(InteractionResult::Success),
        };
        if !is_wireless_at(&*host, event.pos) {
            return None;
        }
        let mut tag = custom_data(event.stack);
        let mut link = data::read_link(&tag);
        let before = link.clone();
        let msg = logic::kit_click(&mut Live::new(host)?, &mut link, event.pos);
        if link != before {
            match &link {
                Some(link) => data::write_link(&mut tag, link),
                None => data::clear_link(&mut tag),
            }
            store(host, event.player, event.hand, event.stack, tag);
        }
        say(host, event.player, msg);
        Some(InteractionResult::SuccessServer)
    }

    /// Sneaking in the air clears the kit.
    fn use_item(&self, side: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        match side {
            HostSide::Client(host) => sneaking(&*host, event.player).then_some(InteractionResult::Success),
            HostSide::Server(host) => {
                if !sneaking(&*host, event.player) {
                    return None;
                }
                let mut tag = custom_data(event.stack);
                data::clear_link(&mut tag);
                store(host, event.player, event.hand, event.stack, tag);
                say(host, event.player, Msg::Cleared);
                Some(InteractionResult::SuccessServer)
            }
        }
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let lines = match data::read_link(&custom_data(event.stack)) {
            Some(link) => vec![coords("wireless.tooltip", link.bind.pos)],
            None => ["wireless.use.tooltip.01", "wireless.use.tooltip.02"].map(|k| Text::translate(k, Vec::new())).to_vec(),
        };
        for line in lines {
            let _ = event.lines.push((line, GRAY));
        }
    }
}

struct Advanced;

#[mod_api::sunrise_part]
impl ItemPart for Advanced {
    fn use_on(&self, side: HostSide<'_>, event: &mut UseOnEvent<'_>) -> Option<InteractionResult> {
        let host = match side {
            HostSide::Server(host) => host,
            HostSide::Client(host) => return is_wireless_at(&*host, event.pos).then_some(InteractionResult::Success),
        };
        if !is_wireless_at(&*host, event.pos) {
            return None;
        }
        let mut tag = custom_data(event.stack);
        let mut queue = data::read_queue(&tag);
        let before = queue.clone();
        let msg = logic::advanced_click(&mut Live::new(host)?, &mut queue, event.pos);
        if queue != before {
            data::write_queue(&mut tag, &queue);
            store(host, event.player, event.hand, event.stack, tag);
        }
        if let Some(msg) = msg {
            say(host, event.player, msg);
        }
        Some(InteractionResult::SuccessServer)
    }

    /// In the air: sneaking clears the queue, else the mode swaps.
    fn use_item(&self, side: HostSide<'_>, event: &mut UseItemEvent<'_>) -> Option<InteractionResult> {
        let HostSide::Server(host) = side else { return Some(InteractionResult::Success) };
        let mut tag = custom_data(event.stack);
        let mut queue = data::read_queue(&tag);
        let msg = if sneaking(&*host, event.player) {
            queue.entries.clear();
            Msg::QueueCleared
        } else {
            queue.add_mode = !queue.add_mode;
            Msg::Mode(queue.add_mode)
        };
        data::write_queue(&mut tag, &queue);
        store(host, event.player, event.hand, event.stack, tag);
        say(host, event.player, msg);
        Some(InteractionResult::SuccessServer)
    }

    fn tooltip(&self, _host: &dyn ClientHost, event: &mut TooltipEvent<'_, '_>) {
        let Queue { add_mode, entries } = data::read_queue(&custom_data(event.stack));
        let mut lines = vec![
            Text::translate("wireless_advanced.mode", vec![mode_name(add_mode)]),
            Text::translate("wireless_advanced.port_list", vec![number(entries.len() as i32), number(logic::MAX_QUEUE as i32)]),
        ];
        lines.extend(entries.iter().take(LISTED).map(|e| Text::literal(format!("{}, {}, {}", e.bind.pos[0], e.bind.pos[1], e.bind.pos[2]))));
        for line in lines {
            let _ = event.lines.push((line, GRAY));
        }
    }
}

pub(crate) fn register(r: &mut dyn Registrar, _cx: &RegistrationContext) {
    let tool = r.item_key(TOOL);
    r.item_part(tool, Kit);
    let advanced = r.item_key(ADVANCED_TOOL);
    r.item_part(advanced, Advanced);
}
